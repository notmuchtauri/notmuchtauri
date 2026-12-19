use base64::{engine::general_purpose, Engine as _};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::error::Error;
use std::fs;
use std::process::{Command, Stdio};
use tokio::io::AsyncBufReadExt;
// --- RAW NOTMUCH MODELS ---
#[derive(Serialize, Deserialize)]
pub struct AddressMatch {
    pub name: String,
    pub email: String,
}

/// Representation of a single result from `notmuch show --format=json`.
pub type NotmuchOutputShow = Vec<Vec<ThreadNode>>;

// --- 1. Les DTOs pour le Frontend (Tauri -> Vue/TS) ---

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")] // Automatiquement camelCase pour TypeScript
pub struct ThreadDto {
    pub roots: Vec<MessageDto>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InvitationDto {
    pub part_id: u32,
    #[serde(flatten)]
    pub invitation: crate::ics::Invitation,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageDto {
    pub id: String,
    pub subject: String,
    pub from: String,
    pub to: String,
    pub cc: String,
    pub date: String,
    pub timestamp: u64,
    pub tags: Vec<String>,

    // Le contenu
    pub html_body: Option<String>,
    pub text_body: Option<String>, // Utilisé comme fallback si html_body est None

    // Les pièces jointes et images
    pub inline_images: Vec<AttachmentDto>,
    pub attachments: Vec<AttachmentDto>,
    /// First calendar part (text/calendar), parsed for the invitation card.
    pub invitation: Option<InvitationDto>,

    // La hiérarchie (Récursion)
    pub replies: Vec<MessageDto>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentDto {
    pub part_id: u32, // Le numéro du part (pour requêter "notmuch show --part=X")
    pub filename: String,
    pub content_type: String,
    pub content_id: Option<String>, // Crucial pour faire correspondre <img src="cid:XXX" />
}

/// Le point magique : un Tuple Struct !
/// Serde va automatiquement désérialiser un tableau JSON `[ {message}, [réponses] ]` dans cette structure.
#[derive(Debug, Deserialize, Serialize)]
pub struct ThreadNode(pub MessageInternal, pub Vec<ThreadNode>);

#[derive(Debug, Deserialize, Serialize)]
pub struct MessageInternal {
    pub id: String,

    // "match" est un mot-clé réservé en Rust, on le renomme.
    #[serde(rename = "match")]
    pub is_match: bool,

    pub excluded: bool,

    #[serde(default)]
    pub filename: Vec<String>,

    pub timestamp: u64,
    pub date_relative: String,

    #[serde(default)]
    pub tags: Vec<String>,

    pub duplicate: u32,

    pub headers: HeadersInternal,

    // C'est ici que notmuch met les parts du mail (si vous utilisez --body=true).
    // On le capture sous forme de Value générique (ou de tableau de Value)
    // pour pouvoir facilement fouiller dedans ensuite pour chercher les content-type.
    #[serde(default)]
    pub body: Option<Vec<Value>>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct HeadersInternal {
    #[serde(rename = "Subject")]
    pub subject: Option<String>,
    #[serde(rename = "From")]
    pub from: Option<String>,
    #[serde(rename = "To")]
    pub to: Option<String>,
    #[serde(rename = "Cc")]
    pub cc: Option<String>,
    #[serde(rename = "Reply-To")]
    pub reply_to: Option<String>,
    #[serde(rename = "Date")]
    pub date: Option<String>,
}

/// Representation of a single result from `notmuch search --format=json`.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct MessageElement {
    pub thread: String,
    pub timestamp: i64,
    pub date_relative: String,
    pub matched: i64,
    pub total: i64,
    pub authors: String,
    pub subject: String,
    pub query: Vec<Option<String>>,
    pub tags: Vec<String>,
}

pub type Messages = Vec<MessageElement>;

/// Clean representation for the Frontend as defined in docs/arch/data-model.md.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Message {
    pub id: String,
    pub subject: String,
    pub from: String,
    pub to: String,
    pub date: String,
    pub body: String,
    pub tags: Vec<String>,
    pub is_read: bool,
    pub has_attachments: bool,
    /// Messages in the thread and date of the latest one: together they tell
    /// when the thread changed (used to refresh its preview).
    #[serde(default)]
    pub total: i64,
    #[serde(default)]
    pub timestamp: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplyData {
    pub to: String,
    pub cc: String,
    pub subject: String,
    pub body: String,
    pub bodyhtml: String,
    /// `In-Reply-To` and `References` of the reply (from `notmuch reply`), so
    /// the answer joins the thread. Empty for a forward.
    pub in_reply_to: String,
    pub references: String,
}

/// notmuch query for one message id, quoted (`"` doubled) so any id is one term.
pub fn id_query(message_id: &str) -> String {
    format!("id:\"{}\"", message_id.trim().trim_matches(['<', '>']).replace('"', "\"\""))
}

/// A header of `notmuch reply`'s `reply-headers`, whatever its case
/// (notmuch writes `In-reply-to`).
fn reply_header(headers: &Value, name: &str) -> String {
    headers
        .as_object()
        .and_then(|h| h.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)))
        .and_then(|(_, v)| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string()
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub messages: Vec<Message>,
    pub total: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResultInternal {
    pub messages: Vec<MessageElement>,
    pub total: usize,
}

pub struct NotMuchWrapper;

impl NotMuchWrapper {
    /// Returns the total number of messages matching a query using `notmuch count`
    pub fn count_messages(query: &str) -> Result<usize, Box<dyn Error>> {
        let output = Command::new("notmuch").arg("count").arg(query).output()?;

        if !output.status.success() {
            return Err("notmuch count a échoué".into());
        }

        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();

        // notmuch count returns a simple number as a string
        let count = stdout
            .parse::<usize>()
            .map_err(|_| "Résultat de notmuch count illisible")?;

        Ok(count)
    }

    pub fn search(
        query: &str,
        limit: Option<u32>,
        sort: Option<&str>,
        offset: Option<i32>,
    ) -> Result<SearchResultInternal, Box<dyn Error>> {
        let total = Self::count_messages(query)?;
        let mut cmd = Command::new("notmuch");
        cmd.arg("search").arg("--format=json");

        if let Some(l) = limit {
            cmd.arg("--limit").arg(l.to_string());
        }

        if let Some(s) = sort {
            cmd.arg("--sort").arg(s);
        }
        if let Some(offset1) = offset {
            if offset1 > 0 {
                cmd.arg("--offset").arg(offset1.to_string());
            }
        }

        cmd.arg(query);

        let output: std::process::Output = cmd.output()?;

        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr);
            return Err(format!("La recherche notmuch a échoué : {}", err).into());
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        if stdout.trim().is_empty() {
            return Ok(SearchResultInternal {
                messages: vec![],
                total: 0,
            });
        }

        let messages: Messages = serde_json::from_str(&stdout)?;
        Ok(SearchResultInternal { messages, total })
    }

    pub fn get_thread_details(thread_id: &str, showexcluded:bool) -> Result<Vec<ThreadDto>, Box<dyn Error>> {
        // notmuch thread ids are hexadecimal: nothing else may enter the query.
        if thread_id.is_empty() || !thread_id.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(format!("Identifiant de fil invalide : {thread_id}").into());
        }
        let mut cmd = Command::new("notmuch");

        cmd.arg("show").arg("--format=json");
        if showexcluded {
            cmd.arg("--exclude=false");
        }    
        cmd.arg("--sort=newest-first")
            .arg("--include-html")
            .arg(format!("thread:{}", thread_id));

        let out = cmd
            .output()
            .map_err(|e| format!("Impossible de lancer notmuch show : {e}"))?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            return Err(format!("notmuch show a échoué : {}", stderr.trim()).into());
        }

        let stdout = String::from_utf8_lossy(&out.stdout);
        parse_to_dtos(&stdout)
    }

    pub fn get_message_part(message_id: &str, part_id: u32) -> Result<String, String> {
        // Appel sécurisé à notmuch (pas de risque d'injection shell car on passe un tableau d'arguments)
        let output = Command::new("notmuch")
            .args([
                "show",
                "--format=raw",
                &format!("--part={}", part_id),
                &id_query(message_id),
            ])
            .output()
            .map_err(|e| format!("Erreur d'exécution notmuch: {}", e))?;

        if output.status.success() {
            // Encodage du binaire brut en chaîne Base64
            let b64 = general_purpose::STANDARD.encode(&output.stdout);
            Ok(b64)
        } else {
            let err = String::from_utf8_lossy(&output.stderr).into_owned();
            Err(format!("Erreur notmuch: {}", err))
        }
    }

    /// Raw bytes of one MIME part (`notmuch show --format=raw --part=N`).
    pub fn extract_part_bytes(message_id: &str, part_id: u32) -> Result<Vec<u8>, String> {
        let output = Command::new("notmuch")
            .args([
                "show",
                "--format=raw",
                &format!("--part={}", part_id),
                &id_query(message_id),
            ])
            .output()
            .map_err(|e| format!("Erreur lors de l'appel à notmuch: {}", e))?;

        if output.status.success() {
            Ok(output.stdout)
        } else {
            let err = String::from_utf8_lossy(&output.stderr).into_owned();
            Err(format!("Erreur notmuch: {}", err))
        }
    }

    pub fn save_message_part(
        message_id: &str,
        part_id: u32,
        output_path: &str,
    ) -> Result<(), String> {
        let bytes = Self::extract_part_bytes(message_id, part_id)?;
        fs::write(output_path, bytes)
            .map_err(|e| format!("Erreur d'écriture du fichier sur le disque: {}", e))
    }

    pub fn modify_thread_tag(thread_ids: Vec<&str>, tag: &str, action: &str) -> Result<(), String> {
        // action doit être "add" ou "remove"
        let prefix = match action {
            "add" => "+",
            "remove" => "-",
            _ => return Err("Action invalide, utilisez 'add' ou 'remove'".to_string()),
        };

        let tag_arg = format!("{}{}", prefix, tag);
        // `thread:a thread:b` (AND implicite) ne matche aucun message quand
        // deux fils sont sélectionnés : c'est bien « ou » qu'il faut, comme
        // pour la sourdine (rules::threads_query), qui valide aussi les ids.
        let ids: Vec<String> = thread_ids.iter().map(|id| id.to_string()).collect();
        let id_arg = crate::rules::threads_query(&ids)?;
        let output = Command::new("notmuch")
            .args(["tag", &tag_arg, "--", &id_arg])
            .output()
            .map_err(|e| format!("Erreur d'exécution notmuch: {}", e))?;

        if output.status.success() {
            Ok(())
        } else {
            let err = String::from_utf8_lossy(&output.stderr).into_owned();
            Err(format!("Erreur notmuch: {}", err))
        }
    }

    /// Tags the message that was answered (`replied`) or forwarded (`passed`).
    /// With `maildir.synchronize_flags`, notmuch turns them into the maildir
    /// flags R and P (R becomes IMAP `\Answered` through mbsync).
    pub fn mark_original(message_id: &str, tag: &str) -> Result<(), String> {
        let output = Command::new("notmuch")
            .args(["tag", &format!("+{tag}"), "--", &id_query(message_id)])
            .output()
            .map_err(|e| format!("Erreur d'exécution notmuch: {e}"))?;
        if output.status.success() {
            Ok(())
        } else {
            Err(format!("Erreur notmuch: {}", String::from_utf8_lossy(&output.stderr).trim()))
        }
    }

    pub fn modify_message_tag(message_id: &str, tag: &str, action: &str) -> Result<(), String> {
        // action doit être "add" ou "remove"
        let prefix = match action {
            "add" => "+",
            "remove" => "-",
            _ => return Err("Action invalide, utilisez 'add' ou 'remove'".to_string()),
        };

        let tag_arg = format!("{}{}", prefix, tag);
        let id_arg = id_query(message_id);

        // On exécute: notmuch tag +tag_name -- id:message_id
        // Le "--" sécurise la commande au cas où le tag ou l'ID commence par un tiret

        let output = Command::new("notmuch")
            .args(["tag", &tag_arg, "--", &id_arg])
            .output()
            .map_err(|e| format!("Erreur d'exécution notmuch: {}", e))?;

        if output.status.success() {
            Ok(())
        } else {
            let err = String::from_utf8_lossy(&output.stderr).into_owned();
            Err(format!("Erreur notmuch: {}", err))
        }
    }

    pub fn get_reply_data(
        message_id: String,
        reply_mode: String,
        messagehtml: Message,
    ) -> Result<ReplyData, String> {
        // Choix de l'argument reply-to (all ou sender)
        let reply_to_arg = match reply_mode.as_str() {
            "reply" => "--reply-to=sender",
            "reply-all" => "--reply-to=all",
            // Pour forward, on utilise reply mais on videra les destinataires
            "forward" => "--reply-to=sender",
            _ => "--reply-to=all",
        };

        // notmuch reply tourne deux fois : en JSON pour les en-têtes de la
        // réponse, en texte pour le corps cité. Les deux processus sont lancés
        // ensemble — les sorties et le parsing sont ceux du code séquentiel
        // d'avant, seule la latence change (le max des deux au lieu de la somme).
        let json_child = Command::new("notmuch")
            .args([
                "reply",
                "--format=json",
                reply_to_arg,
                &id_query(&message_id),
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Erreur d'exécution de notmuch: {}", e))?;
        let body_child = Command::new("notmuch")
            .args(["reply", reply_to_arg, &id_query(&message_id)])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Erreur d'exécution de notmuch: {}", e))?;
        let output = json_child
            .wait_with_output()
            .map_err(|e| format!("Erreur d'exécution de notmuch: {}", e))?;

        if !output.status.success() {
            return Err("La commande notmuch reply a échoué".into());
        }

        let json_str = String::from_utf8_lossy(&output.stdout);

        // Parsage grossier du JSON renvoyé par notmuch
        // notmuch renvoie un objet JSON avec { "reply-headers": { "Subject": "...", "To": "...", "Cc": "..." }, "original": { ... } }
        let parsed: serde_json::Value = serde_json::from_str(&json_str)
            .map_err(|e| format!("Erreur de parsing JSON: {}", e))?;

        let headers = &parsed["reply-headers"];

        let mut to = headers["To"].as_str().unwrap_or("").to_string();
        let mut cc = headers["Cc"].as_str().unwrap_or("").to_string();
        let mut subject = headers["Subject"].as_str().unwrap_or("").to_string();
        let mut in_reply_to = reply_header(headers, "In-Reply-To");
        let mut references = reply_header(headers, "References");

        // Comportement spécifique pour "forward"
        if reply_mode == "forward" {
            to = String::new();
            cc = String::new();
            // A forward starts a new thread for its recipients; References to
            // the original only files it in the original's thread locally.
            in_reply_to = String::new();
            references = format!("<{}>", message_id.trim_matches(['<', '>']));
            if subject.starts_with("Re:") {
                subject = subject.replacen("Re:", "Fwd:", 1);
            } else if !subject.starts_with("Fwd:") {
                subject = format!("Fwd: {}", subject);
            }
        }

        // Deuxième sortie lancée en même temps que la première : le texte cité
        // pré-généré par notmuch (attribution + lignes préfixées « > »), plus
        // fidèle à ce que notmuch produit qu'une réécriture depuis le JSON.
        let body_output = body_child
            .wait_with_output()
            .map_err(|e| e.to_string())?;

        let full_text = String::from_utf8_lossy(&body_output.stdout);

        // notmuch reply default sort les headers puis un saut de ligne vide puis le body.
        // On extrait juste le body (après la première double ligne vide).
        let body = full_text.split_once("\n\n").map(|x| x.1).unwrap_or("").to_string();
        let mut bodyhtml: String = String::from("");
        if messagehtml.id != "-1" {
            bodyhtml = prepare_reply_body(&messagehtml); // Simple wrapping, tu peux améliorer ça pour du HTML plus joli
        }

        Ok(ReplyData {
            to,
            cc,
            subject,
            body,
            bodyhtml,
            in_reply_to,
            references,
        })
    }

    pub async fn lookup_address_limited(
        query: &str,
        line_limit: usize,
    ) -> Result<Vec<AddressMatch>, Box<dyn Error>> {
        // 1. Spawn the process asynchronously and pipe stdout
        let mut child = tokio::process::Command::new("notmuch-addrlookup")
            .arg(query)
            .stdout(Stdio::piped())
            .spawn()?;

        // 2. Create an async buffered reader from the stdout handle
        let stdout_handle = child.stdout.take().ok_or("Impossible de lire la sortie de notmuch-addrlookup")?;
        let reader = tokio::io::BufReader::new(stdout_handle);
        let mut lines = reader.lines(); // Fourni par le trait AsyncBufReadExt

        let mut matches = Vec::new();
        let mut lines_processed = 0;

        // 3. Iterate through lines asynchronously
        // next_line() attend (await) sans bloquer le thread principal
        while let Some(line) = lines.next_line().await? {
            if lines_processed >= line_limit {
                break; // Stop reading after n lines
            }

            if line.trim().is_empty() {
                continue;
            }

            // Parse the line into AddressMatch
            if let Some(addr) = Self::parse_addr_line(&line) {
                matches.push(addr);
            }

            lines_processed += 1;
        }

        // 4. Kill the child process asynchronously
        // Note: Dans tokio, kill() est une méthode asynchrone qui nécessite .await
        let _ = child.kill().await;

        Ok(matches)
    }

    /// Helper to parse the notmuch-addrlookup format: "Name <email>" or "email"
    fn parse_addr_line(line: &str) -> Option<AddressMatch> {
        if let Some(start_bracket) = line.find('<') {
            if let Some(end_bracket) = line.rfind('>') {
                let email = line[start_bracket + 1..end_bracket].trim().to_string();
                let name = crate::address_book::display_name(line[..start_bracket].trim().trim_matches('"'), &email);
                return Some(AddressMatch { name, email });
            }
        }
        // Fallback if no brackets are found (just the email)
        Some(AddressMatch {
            name: line.trim().to_string(),
            email: line.trim().to_string(),
        })
    }
}

pub fn prepare_reply_body(original_message: &Message) -> String {
    // Les en-têtes du message d'origine sont du texte brut : sans échappement,
    // un objet contenant « < » ou « & » injecterait du HTML dans la réponse.
    // Le body, lui, est le HTML du message d'origine (bodyHtml côté frontend) :
    // il est intégré tel quel, c'est le contenu que l'utilisateur cite.
    format!(
        r#"<blockquote>
<b>De: </b>{}<br>
<b>À: </b>{}<br>
<b>Envoyé: </b>{}<br>
<b>Objet: </b>{}</blockquote>
<blockquote>
{}</blockquote>"#,
        escape_html(original_message.from.trim()),
        escape_html(original_message.to.trim()),
        escape_html(original_message.date.trim()),
        escape_html(original_message.subject.trim()),
        original_message.body.trim()
    )
}

/// Convertit le JSON brut de Notmuch en une liste de ThreadDto prêts pour Tauri/Vue
pub fn parse_to_dtos(raw_json: &str) -> Result<Vec<ThreadDto>, Box<dyn Error>> {
    let threads: NotmuchOutputShow = serde_json::from_str(raw_json)
        .map_err(|e| format!("Erreur parsing JSON notmuch : {}", e))?;

    let mut result = Vec::new();
    for thread_roots in threads {
        let mut root_dtos = Vec::new();
        for root_node in thread_roots {
            root_dtos.push(convert_node_to_dto(&root_node));
        }
        result.push(ThreadDto { roots: root_dtos });
    }

    Ok(result)
}

/// Convertit un nœud récursif interne en DTO
fn convert_node_to_dto(node: &ThreadNode) -> MessageDto {
    let msg = &node.0;
    let replies = &node.1;

    let mut inline_images = Vec::new();
    let mut attachments = Vec::new();
    let body_parts: &[Value] = msg.body.as_deref().unwrap_or(&[]);

    // Deux lectures du même arbre MIME : vue HTML (préfère text/html dans les
    // multipart/alternative) et vue texte (préfère text/plain). La première
    // collecte aussi images inline et pièces jointes.
    let mut invitations = Vec::new();
    let mut collect = Collect {
        inline_images: &mut inline_images,
        attachments: &mut attachments,
        invitations: &mut invitations,
    };
    let html_view = extract_body(body_parts, BodyView::Html, Some(&mut collect));
    let text_view = extract_body(body_parts, BodyView::Text, None);

    // Appel récursif pour les réponses
    let replies_dto = replies.iter().map(convert_node_to_dto).collect();

    MessageDto {
        id: msg.id.clone(),
        subject: msg.headers.subject.clone().unwrap_or_default(),
        from: msg.headers.from.clone().unwrap_or_default(),
        to: msg.headers.to.clone().unwrap_or_default(),
        cc: msg.headers.cc.clone().unwrap_or_default(),
        date: msg.headers.date.clone().unwrap_or_default(),
        timestamp: msg.timestamp,
        tags: msg.tags.clone(), // msg est le ThreadNode.0 (MessageInternal)

        html_body: render_html(&html_view),
        text_body: render_text(&text_view),

        inline_images,
        attachments,
        invitation: invitations.into_iter().next(),
        replies: replies_dto,
    }
}

/// Morceau du corps d'un message, dans l'ordre du MIME.
#[derive(Debug, Clone, PartialEq)]
enum Piece {
    Html(String),
    Text(String),
    /// En-têtes d'un message joint en ligne (message/rfc822), ex. message à modérer.
    Headers(Vec<(&'static str, String)>),
}

#[derive(Clone, Copy, PartialEq)]
enum BodyView {
    Html,
    Text,
}

struct Collect<'a> {
    inline_images: &'a mut Vec<AttachmentDto>,
    attachments: &'a mut Vec<AttachmentDto>,
    invitations: &'a mut Vec<InvitationDto>,
}

fn extract_body(parts: &[Value], view: BodyView, mut collect: Option<&mut Collect>) -> Vec<Piece> {
    let mut pieces = Vec::new();
    for part in parts {
        extract_parts(part, view, &mut pieces, collect.as_deref_mut());
    }
    pieces
}

fn str_field(part: &Value, key: &str) -> Option<String> {
    part.get(key).and_then(|v| v.as_str()).map(str::to_string)
}

/// Parcourt récursivement une part MIME. Types et dispositions sont comparés
/// sans tenir compte de la casse (Sympa envoie `TEXT/PLAIN`).
fn extract_parts(part: &Value, view: BodyView, pieces: &mut Vec<Piece>, mut collect: Option<&mut Collect>) {
    let content_type = str_field(part, "content-type").unwrap_or_default().to_ascii_lowercase();
    let disposition = str_field(part, "content-disposition").unwrap_or_default().to_ascii_lowercase();
    let part_id = part.get("id").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
    let filename = str_field(part, "filename");
    let content_id = str_field(part, "content-id");
    let is_attachment = filename.is_some() || disposition == "attachment";

    // 1. Texte du corps
    let text = part.get("content").and_then(|v| v.as_str());
    if content_type == "text/html" && !is_attachment {
        if let Some(content) = text {
            pieces.push(Piece::Html(content.to_string()));
        }
    } else if content_type == "text/plain" && !is_attachment {
        if let Some(content) = text {
            pieces.push(Piece::Text(content.to_string()));
        }
    }

    // 2. Image inline / 3. pièce jointe / invitation d'agenda
    if let Some(c) = collect.as_deref_mut() {
        if content_type == "text/calendar" {
            if let Some(invitation) = text.and_then(crate::ics::parse_invitation) {
                c.invitations.push(InvitationDto { part_id, invitation });
            }
        }
        if content_id.is_some() && content_type.starts_with("image/") {
            c.inline_images.push(AttachmentDto {
                part_id,
                filename: filename.clone().unwrap_or_else(|| "image".to_string()),
                content_type: content_type.clone(),
                content_id: content_id.clone(),
            });
        } else if is_attachment {
            c.attachments.push(AttachmentDto {
                part_id,
                filename: filename.clone().unwrap_or_else(|| "fichier_sans_nom".to_string()),
                content_type: content_type.clone(),
                content_id: content_id.clone(),
            });
        }
    }

    let Some(sub_parts) = part.get("content").and_then(|v| v.as_array()) else {
        return;
    };

    // 4. Message joint (message/rfc822) : notmuch donne [{headers, body}].
    //    Affiché dans le corps sauf s'il est une vraie pièce jointe.
    if content_type == "message/rfc822" {
        if is_attachment {
            return;
        }
        for embedded in sub_parts {
            let headers = embedded.get("headers");
            let header = |k: &str| headers.and_then(|h| str_field(h, k)).filter(|v| !v.is_empty());
            let fields: Vec<(&'static str, String)> = [("De", "From"), ("À", "To"), ("Cc", "Cc"), ("Date", "Date"), ("Objet", "Subject")]
                .into_iter()
                .filter_map(|(label, key)| header(key).map(|v| (label, v)))
                .collect();
            if !fields.is_empty() {
                pieces.push(Piece::Headers(fields));
            }
            if let Some(body) = embedded.get("body").and_then(|v| v.as_array()) {
                for p in body {
                    extract_parts(p, view, pieces, collect.as_deref_mut());
                }
            }
        }
        return;
    }

    // 5. multipart/alternative : une seule version, celle de la vue demandée
    //    (la dernière qui en contient, selon la RFC 2046), sinon la dernière non vide.
    if content_type == "multipart/alternative" {
        let mut best: Option<Vec<Piece>> = None;
        let mut best_matches = false;
        for sub in sub_parts {
            let mut sub_pieces = Vec::new();
            extract_parts(sub, view, &mut sub_pieces, collect.as_deref_mut());
            let matches = sub_pieces.iter().any(|p| match view {
                BodyView::Html => matches!(p, Piece::Html(_)),
                BodyView::Text => matches!(p, Piece::Text(_)),
            });
            if !sub_pieces.is_empty() && (matches || !best_matches) {
                best_matches = matches;
                best = Some(sub_pieces);
            }
        }
        pieces.extend(best.unwrap_or_default());
        return;
    }

    // 6. Autres multipart (mixed, related...) : tout, dans l'ordre
    for sub in sub_parts {
        extract_parts(sub, view, pieces, collect.as_deref_mut());
    }
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Corps HTML s'il existe au moins une part HTML ; les parts texte voisines
/// (ex. l'avis de modération Sympa) sont converties pour ne pas disparaître.
fn render_html(pieces: &[Piece]) -> Option<String> {
    if !pieces.iter().any(|p| matches!(p, Piece::Html(_))) {
        return None;
    }
    let mut out = String::new();
    let mut after_headers = false;
    for (i, piece) in pieces.iter().enumerate() {
        if i > 0 && !after_headers {
            out.push_str("<hr>");
        }
        after_headers = false;
        match piece {
            Piece::Html(h) => out.push_str(h),
            Piece::Text(t) => {
                out.push_str("<div style=\"white-space: pre-wrap\">");
                out.push_str(&escape_html(t));
                out.push_str("</div>");
            }
            Piece::Headers(fields) => {
                out.push_str("<div class=\"embedded-message-headers\">");
                for (label, value) in fields {
                    out.push_str(&format!("<div><strong>{} :</strong> {}</div>", label, escape_html(value)));
                }
                out.push_str("</div>");
                after_headers = true;
            }
        }
    }
    Some(out)
}

/// Corps texte (repli quand il n'y a pas de HTML).
fn render_text(pieces: &[Piece]) -> Option<String> {
    if !pieces.iter().any(|p| matches!(p, Piece::Text(_))) {
        return None;
    }
    let mut out = String::new();
    let mut after_headers = false;
    for piece in pieces {
        let chunk = match piece {
            Piece::Text(t) => t.clone(),
            Piece::Html(_) => continue,
            Piece::Headers(fields) => fields.iter().map(|(l, v)| format!("{} : {}", l, v)).collect::<Vec<_>>().join("\n"),
        };
        if !out.is_empty() {
            out.push_str(if after_headers { "\n\n" } else { "\n\n---\n\n" });
        }
        after_headers = matches!(piece, Piece::Headers(_));
        out.push_str(&chunk);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHOW_THREAD: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/fixtures/notmuch/show_thread.json"
    ));

    fn no_message() -> Message {
        serde_json::from_value(serde_json::json!({
            "id": "-1", "subject": "", "from": "", "to": "", "date": "", "body": "",
            "tags": [], "is_read": false, "has_attachments": false
        }))
        .unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn reply_data_keeps_thread_headers_except_for_forward() {
        use crate::test_support::{fake_notmuch, isolated_home};
        let mut env = isolated_home("reply-headers");
        fake_notmuch(
            &mut env,
            r#"if [ "$2" = "--format=json" ]; then
  echo '{"reply-headers":{"Subject":"Re: Rapport","To":"alice@example.org","Cc":"","In-reply-to":"<root@example.org>","References":"<a@example.org> <root@example.org>"},"original":{}}'
else
  printf 'Subject: Re: Rapport\n\n> Bonjour\n'
fi"#,
        );
        let reply = NotMuchWrapper::get_reply_data("root@example.org".into(), "reply".into(), no_message()).unwrap();
        assert_eq!(reply.in_reply_to, "<root@example.org>");
        assert_eq!(reply.references, "<a@example.org> <root@example.org>");
        assert_eq!(reply.to, "alice@example.org");

        let forward = NotMuchWrapper::get_reply_data("root@example.org".into(), "forward".into(), no_message()).unwrap();
        assert_eq!(forward.in_reply_to, "");
        assert_eq!(forward.references, "<root@example.org>");
        assert_eq!(forward.subject, "Fwd: Rapport");
        // Le corps cité vient bien du second notmuch reply (texte pré-généré).
        assert_eq!(reply.body, "> Bonjour\n");
        assert_eq!(forward.body, "> Bonjour\n");
    }

    #[test]
    fn id_query_is_one_quoted_term() {
        assert_eq!(id_query("root@example.org"), r#"id:"root@example.org""#);
        assert_eq!(id_query("<a b\"c@x>"), r#"id:"a b""c@x""#);
    }

    #[cfg(unix)]
    #[test]
    fn mark_original_tags_the_message() {
        use crate::test_support::{fake_notmuch, isolated_home};
        let mut env = isolated_home("mark-original");
        let log = env.dir.join("args.log");
        fake_notmuch(&mut env, &format!(r#"printf '%s|' "$@" > '{}'"#, log.display()));
        NotMuchWrapper::mark_original("root@example.org", "replied").unwrap();
        assert_eq!(std::fs::read_to_string(&log).unwrap(), r#"tag|+replied|--|id:"root@example.org"|"#);

        fake_notmuch(&mut env, "echo 'database locked' >&2; exit 1");
        assert!(NotMuchWrapper::mark_original("root@example.org", "passed").unwrap_err().contains("database locked"));
    }

    #[cfg(unix)]
    #[test]
    fn modify_thread_tag_tags_each_selected_thread() {
        use crate::test_support::{fake_notmuch, isolated_home};
        let mut env = isolated_home("thread-tag");
        let log = env.dir.join("args.log");
        fake_notmuch(&mut env, &format!(r#"printf '%s|' "$@" > '{}'"#, log.display()));
        NotMuchWrapper::modify_thread_tag(vec!["deadbeef", "cafe1234"], "deleted", "add").unwrap();
        // « or », pas d'AND implicite : deux fils sélectionnés sont bien tagués.
        assert_eq!(
            std::fs::read_to_string(&log).unwrap(),
            r#"tag|+deleted|--|thread:deadbeef or thread:cafe1234|"#
        );
    }

    #[cfg(unix)]
    #[test]
    fn modify_thread_tag_rejects_invalid_thread_ids() {
        use crate::test_support::{fake_notmuch, isolated_home};
        let mut env = isolated_home("thread-tag-invalid");
        let log = env.dir.join("args.log");
        fake_notmuch(&mut env, &format!(r#"printf '%s|' "$@" > '{}'"#, log.display()));
        assert!(NotMuchWrapper::modify_thread_tag(vec!["deadbeef", "a b"], "deleted", "add").is_err());
        assert!(NotMuchWrapper::modify_thread_tag(vec!["deadbeef", "thread:x or tag:inbox"], "deleted", "add").is_err());
        assert!(!log.exists(), "notmuch must not run for an invalid thread id");
    }

    #[test]
    fn addr_line_without_name_shows_the_address() {
        let named = NotMuchWrapper::parse_addr_line("Anne Dumas <anne@example.org>").unwrap();
        assert_eq!((named.name.as_str(), named.email.as_str()), ("Anne Dumas", "anne@example.org"));
        for line in ["<resp-teams@example.org>", "\"\" <resp-teams@example.org>"] {
            let m = NotMuchWrapper::parse_addr_line(line).unwrap();
            assert_eq!((m.name.as_str(), m.email.as_str()), ("resp-teams@example.org", "resp-teams@example.org"));
        }
    }

    #[test]
    fn parses_thread_tree_and_headers() {
        let threads = parse_to_dtos(SHOW_THREAD).unwrap();
        assert_eq!(threads.len(), 1);
        let root = &threads[0].roots[0];
        assert_eq!(root.id, "root@example.org");
        assert_eq!(root.subject, "Rapport");
        assert_eq!(root.from, "Alice <alice@example.org>");
        assert_eq!(root.cc, "carol@example.org");
        assert_eq!(root.timestamp, 1765900000);
        assert_eq!(root.replies.len(), 1);
        let reply = &root.replies[0];
        assert_eq!(reply.subject, "Re: Rapport");
        // Missing optional headers become empty strings.
        assert_eq!(reply.to, "");
        assert_eq!(reply.text_body.as_deref(), Some("Merci"));
        assert!(reply.html_body.is_none());
    }

    #[test]
    fn dispatches_bodies_inline_images_and_attachments() {
        let threads = parse_to_dtos(SHOW_THREAD).unwrap();
        let root = &threads[0].roots[0];
        assert_eq!(root.text_body.as_deref(), Some("Bonjour Bob"));
        assert_eq!(root.html_body.as_deref(), Some("<p>Bonjour <img src=\"cid:logo@x\"></p>"));

        assert_eq!(root.inline_images.len(), 1);
        assert_eq!(root.inline_images[0].part_id, 6);
        assert_eq!(root.inline_images[0].content_id.as_deref(), Some("logo@x"));

        // A text/plain attachment is an attachment, not body text.
        let names: Vec<_> = root.attachments.iter().map(|a| (a.part_id, a.filename.as_str())).collect();
        assert_eq!(names, vec![(7, "rapport.pdf"), (8, "notes.txt")]);
    }

    #[test]
    fn inline_rfc822_and_uppercase_text_plain_are_shown() {
        let threads = parse_to_dtos(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/fixtures/notmuch/show_moderation.json"
        )))
        .unwrap();
        let sympa = &threads[0].roots[0];
        let html = sympa.html_body.as_deref().expect("html body");
        // Sympa's TEXT/PLAIN notice is kept (escaped) before the moderated message.
        let notice = html.find("Pour distribuer le message &lt;ci-joint&gt;").expect("notice");
        let from = html.find("<strong>De :</strong> Alice &lt;alice@example.org&gt;").expect("headers");
        let body = html.find("<p>Bonjour à tous</p>").expect("embedded html");
        assert!(notice < from && from < body, "{html}");
        // Only the HTML alternative is in the HTML view.
        assert_eq!(html.matches("Bonjour à tous").count(), 1, "{html}");
        let text = sympa.text_body.as_deref().unwrap();
        assert!(text.contains("Objet : Séminaire") && text.ends_with("Bonjour à tous"), "{text}");
        assert!(sympa.attachments.is_empty());

        // A forwarded message attached as a file stays an attachment.
        let fwd = &threads[0].roots[1];
        assert_eq!(fwd.text_body.as_deref(), Some("Pour info"));
        assert!(fwd.html_body.is_none());
        assert_eq!(fwd.attachments.len(), 1);
        assert_eq!(fwd.attachments[0].content_type, "message/rfc822");
    }

    #[test]
    fn rejects_invalid_json() {
        let err = parse_to_dtos("{not json").unwrap_err().to_string();
        assert!(err.contains("Erreur parsing JSON notmuch"), "{err}");
    }

    #[test]
    fn reply_body_quotes_original_headers_and_content() {
        let original = Message {
            id: "t1".into(),
            subject: " Rapport ".into(),
            from: "Alice".into(),
            to: "Bob".into(),
            date: "hier".into(),
            body: "<p>Contenu</p>".into(),
            tags: vec![],
            is_read: true,
            has_attachments: false,
            total: 1,
            timestamp: 0,
        };
        let html = prepare_reply_body(&original);
        for expected in ["<b>De: </b>Alice", "<b>À: </b>Bob", "<b>Objet: </b>Rapport", "<p>Contenu</p>"] {
            assert!(html.contains(expected), "missing {expected:?} in {html}");
        }
        // Plus de balise <blockquote "> mal formée : deux blocs, tous fermés.
        assert!(!html.contains("blockquote \""), "{html}");
        assert_eq!(html.matches("<blockquote>").count(), 2);
        assert_eq!(html.matches("</blockquote>").count(), 2);
    }

    #[test]
    fn reply_body_escapes_header_text() {
        let original = Message {
            id: "t1".into(),
            subject: "Rapport <b>confidentiel</b> & suite".into(),
            from: "Alice <alice@example.org>".into(),
            to: "Bob <bob@example.org>".into(),
            date: "hier".into(),
            body: "<p>Contenu</p>".into(),
            tags: vec![],
            is_read: true,
            has_attachments: false,
            total: 1,
            timestamp: 0,
        };
        let html = prepare_reply_body(&original);
        assert!(html.contains("Rapport &lt;b&gt;confidentiel&lt;/b&gt; &amp; suite"), "{html}");
        assert!(html.contains("Alice &lt;alice@example.org&gt;"), "{html}");
        assert!(html.contains("Bob &lt;bob@example.org&gt;"), "{html}");
        // Aucun en-tête brut ne passe dans le HTML de la réponse.
        assert!(!html.contains("<alice@example.org>"), "{html}");
        assert!(!html.contains("<b>confidentiel</b>"), "{html}");
    }
}
