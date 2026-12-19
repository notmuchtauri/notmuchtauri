use lettre::message::{Attachment, Message, MultiPart, SinglePart};
use serde::Deserialize;
use std::fs;
use std::path::Path;
use std::process::Command;

// --- RAW NOTMUCH MODELS ---

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentPayload {
    pub path: String,              // Chemin absolu vers le fichier
    pub mime_type: Option<String>, // Optionnel: ex "application/pdf"
    pub is_part: bool,
    pub part_id: i16,
    pub message_id: String,
    /// Le message `message_id` entier, joint en `message/rfc822`
    /// (transfert en pièce jointe) ; `path` est alors le nom du fichier.
    #[serde(default)]
    pub is_message: bool,
}

/// Message complet tel que stocké (`notmuch show --format=raw`).
pub fn raw_message(message_id: &str) -> Result<Vec<u8>, String> {
    let output = Command::new("notmuch")
        .args(["show", "--format=raw", "--", &crate::notmuch::id_query(message_id)])
        .output()
        .map_err(|e| format!("Erreur lors de l'appel à notmuch: {e}"))?;
    if !output.status.success() || output.stdout.is_empty() {
        return Err(format!(
            "Message à transférer introuvable ({message_id}) : {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(output.stdout)
}

/// Nom de fichier sûr pour un message joint : sans séparateur de chemin ni
/// caractère de contrôle, 80 caractères au plus, terminé par `.eml`.
pub fn eml_file_name(name: &str) -> String {
    let stem = name.trim().trim_end_matches(".eml");
    let clean: String = stem
        .chars()
        .map(|c| if c.is_control() || matches!(c, '/' | '\\' | ':' | '"') { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(80)
        .collect();
    let clean = clean.trim_start_matches(['.', ' ']).trim();
    format!("{}.eml", if clean.is_empty() { "message" } else { clean })
}

/// Partie `message/rfc822` : 8bit comme le veut la RFC 2046, base64 en repli
/// si le message n'est pas en UTF-8, a des lignes trop longues ou du binaire.
pub fn forwarded_message_part(raw: Vec<u8>, name: &str) -> SinglePart {
    use lettre::message::header::{ContentDisposition, ContentTransferEncoding, ContentType};
    use lettre::message::Body;
    // lettre ne garde le 8bit que pour du texte : un message en UTF-8 (ou ASCII)
    // lui est donné comme String, tout autre contenu part en base64.
    let base64 = |raw: Vec<u8>| Body::new_with_encoding(raw, ContentTransferEncoding::Base64).expect("base64 accepte tout");
    let body = match String::from_utf8(raw) {
        Ok(text) => Body::new_with_encoding(text, ContentTransferEncoding::EightBit).unwrap_or_else(base64),
        Err(e) => base64(e.into_bytes()),
    };
    SinglePart::builder()
        .header(ContentType::parse("message/rfc822").expect("type valide"))
        .header(ContentDisposition::attachment(&eml_file_name(name)))
        .body(body)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmailPayload {
    pub from: String, // Adresse d'expédition
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub bcc: Vec<String>,
    pub subject: String,
    pub body: String,
    pub is_html: bool,
    pub attachments: Vec<AttachmentPayload>,
    pub account: Option<String>, // Optionnel: pour passer `-a <compte>` à msmtp
    pub sent_folder: String,
    /// Images insérées dans le corps HTML, référencées par `cid:`.
    #[serde(default)]
    pub inline_images: Vec<InlineImagePayload>,
    /// En-têtes de fil d'une réponse (`<id>` séparés par des espaces).
    #[serde(default)]
    pub in_reply_to: Option<String>,
    #[serde(default)]
    pub references: Option<String>,
    /// Message répondu ou transféré, à marquer après l'envoi.
    #[serde(default)]
    pub mark_original: Option<MarkOriginal>,
}

/// Tag posé sur le message d'origine une fois la réponse ou le transfert parti
/// (ou mis en boîte d'envoi).
#[derive(Debug, Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum OriginalMark {
    Replied,
    Passed,
}

impl OriginalMark {
    pub fn tag(self) -> &'static str {
        match self {
            OriginalMark::Replied => "replied",
            OriginalMark::Passed => "passed",
        }
    }
}

#[derive(Debug, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MarkOriginal {
    pub message_id: String,
    pub tag: OriginalMark,
}

/// Liste d'identifiants de message (`<a@b> <c@d>`) nettoyée : seuls les `<…>`
/// sans espace, chevron ni caractère de contrôle sont gardés (pas d'injection
/// d'en-tête). `None` s'il n'en reste aucun.
pub fn message_id_list(raw: Option<&str>) -> Option<String> {
    let ids: Vec<&str> = raw
        .unwrap_or("")
        .split_whitespace()
        .filter(|id| {
            id.len() > 2
                && id.len() <= 998
                && id.starts_with('<')
                && id.ends_with('>')
                && id[1..id.len() - 1].chars().all(|c| c.is_ascii_graphic() && c != '<' && c != '>')
        })
        .collect();
    (!ids.is_empty()).then(|| ids.join(" "))
}

/// Ajoute `In-Reply-To` et `References` valides au message en construction.
pub fn with_thread_headers(
    mut builder: lettre::message::MessageBuilder,
    in_reply_to: Option<&str>,
    references: Option<&str>,
) -> lettre::message::MessageBuilder {
    if let Some(ids) = message_id_list(in_reply_to) {
        builder = builder.in_reply_to(ids);
    }
    if let Some(ids) = message_id_list(references) {
        builder = builder.references(ids);
    }
    builder
}

/// Image collée ou insérée dans l'éditeur, envoyée en partie `inline` d'un
/// `multipart/related` et référencée dans le HTML par `src="cid:<cid>"`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InlineImagePayload {
    pub cid: String,
    pub mime_type: String,
    pub file_name: String,
    /// Contenu encodé en base64 (standard).
    pub data: String,
}

/// Taille maximale d'une image inline (décodée).
const MAX_INLINE_IMAGE_BYTES: usize = 5 * 1024 * 1024;
/// Taille maximale de l'ensemble des images inline d'un message.
const MAX_INLINE_TOTAL_BYTES: usize = 20 * 1024 * 1024;

fn valid_cid(cid: &str) -> bool {
    !cid.is_empty()
        && cid.len() <= 128
        && cid.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '@' | '-' | '_'))
}

/// Partie `inline` d'une image, après validation (type image, CID sûr, taille).
fn inline_image_part(img: InlineImagePayload, total: &mut usize) -> Result<SinglePart, String> {
    use base64::Engine as _;
    if !valid_cid(&img.cid) {
        return Err(format!("Identifiant d'image invalide : {}", img.cid));
    }
    let mime = img.mime_type.to_ascii_lowercase();
    if !mime.starts_with("image/") || mime.contains(['\r', '\n', ';']) {
        return Err(format!("Type d'image refusé : {}", img.mime_type));
    }
    let content_type = mime.parse().map_err(|_| format!("Type d'image invalide : {}", img.mime_type))?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(img.data.as_bytes())
        .map_err(|e| format!("Image {} illisible : {e}", img.file_name))?;
    if bytes.len() > MAX_INLINE_IMAGE_BYTES {
        return Err(format!("Image {} trop volumineuse (5 Mo maximum).", img.file_name));
    }
    *total += bytes.len();
    if *total > MAX_INLINE_TOTAL_BYTES {
        return Err("Images inline trop volumineuses (20 Mo maximum au total).".into());
    }
    let name: String = img.file_name.chars().filter(|c| !c.is_control()).collect();
    let name = if name.trim().is_empty() { "image".to_string() } else { name };
    Ok(Attachment::new_inline_with_name(img.cid, name).body(bytes, content_type))
}

/// Corps du message : texte ou HTML seul, ou `multipart/related` (HTML + images
/// inline) quand le HTML référence des images. Placé dans un `multipart/mixed`
/// auquel s'ajoutent les pièces jointes.
pub fn body_multipart(body: String, is_html: bool, inline_images: Vec<InlineImagePayload>) -> Result<MultiPart, String> {
    if !is_html {
        return Ok(MultiPart::mixed().singlepart(SinglePart::plain(body)));
    }
    // Seules les images encore référencées dans le HTML sont jointes.
    let used: Vec<InlineImagePayload> = inline_images
        .into_iter()
        .filter(|img| body.contains(&format!("cid:{}", img.cid)))
        .collect();
    if used.is_empty() {
        return Ok(MultiPart::mixed().singlepart(SinglePart::html(body)));
    }
    let mut total = 0;
    let mut related = MultiPart::related().singlepart(SinglePart::html(body));
    for img in used {
        related = related.singlepart(inline_image_part(img, &mut total)?);
    }
    Ok(MultiPart::mixed().multipart(related))
}

/// Brouillon : Message-ID choisi et état de la fenêtre de rédaction
/// (en-tête `X-NotmuchTauri-Draft`, voir `drafts`).
pub struct DraftMeta {
    pub message_id: String,
    pub state: String,
}

/// En-tête portant l'état d'un brouillon ; ignoré des autres clients.
#[derive(Clone)]
struct DraftStateHeader(String);

impl lettre::message::header::Header for DraftStateHeader {
    fn name() -> lettre::message::header::HeaderName {
        lettre::message::header::HeaderName::new_from_ascii_str(crate::drafts::DRAFT_HEADER)
    }
    fn parse(s: &str) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        Ok(Self(s.to_string()))
    }
    fn display(&self) -> lettre::message::header::HeaderValue {
        lettre::message::header::HeaderValue::new(Self::name(), self.0.clone())
    }
}

/// Construit le message MIME d'un envoi, ou d'un brouillon (`draft`) : celui-ci
/// a son Message-ID et l'en-tête d'état, garde les adresses encore incomplètes
/// hors de ses en-têtes (au lieu d'échouer) et peut n'avoir aucun destinataire.
pub fn build_message(payload: EmailPayload, draft: Option<&DraftMeta>) -> Result<Message, String> {
    let mut builder = with_thread_headers(
        Message::builder().subject(payload.subject),
        payload.in_reply_to.as_deref(),
        payload.references.as_deref(),
    );

    let from: Option<lettre::message::Mailbox> = if payload.from.is_empty() {
        None
    } else {
        Some(payload.from.parse().map_err(|e| format!("'From' invalide: {}", e))?)
    };
    if let Some(from) = &from {
        builder = builder.from(from.clone());
    }

    for (field, list) in [("To", payload.to), ("Cc", payload.cc), ("Bcc", payload.bcc)] {
        // Le Cci d'un brouillon est dans son état : lettre ne l'écrit pas dans les en-têtes.
        if draft.is_some() && field == "Bcc" {
            continue;
        }
        for addr in list {
            let mailbox = match addr.parse() {
                Ok(m) => m,
                Err(_) if draft.is_some() => continue,
                Err(e) => return Err(format!("'{field}' invalide: {e}")),
            };
            builder = match field {
                "To" => builder.to(mailbox),
                "Cc" => builder.cc(mailbox),
                _ => builder.bcc(mailbox),
            };
        }
    }

    if let Some(meta) = draft {
        let from = from.ok_or("Aucun compte d'expédition pour le brouillon.")?;
        // Pas de destinataire obligatoire pour un brouillon : enveloppe explicite.
        let envelope = lettre::address::Envelope::new(Some(from.email.clone()), vec![from.email])
            .map_err(|e| e.to_string())?;
        builder = builder
            .message_id(Some(format!("<{}>", meta.message_id)))
            .header(DraftStateHeader(meta.state.clone()))
            .envelope(envelope);
    }

    // Corps (HTML, éventuellement avec images inline, ou texte brut)
    let mut multipart = body_multipart(payload.body, payload.is_html, payload.inline_images)?;

    // Pièces jointes
    for att in payload.attachments {
        let path = Path::new(&att.path);
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("fichier_joint")
            .to_string();

        if att.is_message {
            // Transfert en pièce jointe : le message d'origine entier.
            let raw = raw_message(&att.message_id)?;
            multipart = multipart.singlepart(forwarded_message_part(raw, &att.path));
            continue;
        }

        let mime_type = |name: &str| -> Result<lettre::message::header::ContentType, String> {
            att.mime_type
                .clone()
                .unwrap_or_else(|| "application/octet-stream".to_string())
                .parse()
                .map_err(|_| format!("Type MIME invalide pour {}", name))
        };

        // std::fs directement : contourne les restrictions du frontend (Tauri fs scope).
        if !att.is_part {
            let content = fs::read(path)
                .map_err(|e| format!("Erreur de lecture de la PJ ({}): {}", file_name, e))?;
            multipart = multipart.singlepart(Attachment::new(file_name.clone()).body(content, mime_type(&file_name)?));
        } else {
            let output = Command::new("notmuch")
                .args([
                    "show",
                    "--format=raw",
                    &format!("--part={}", att.part_id),
                    &crate::notmuch::id_query(&att.message_id),
                ])
                .output()
                .map_err(|e| format!("Erreur lors de l'appel à notmuch: {}", e))?;

            if output.status.success() {
                multipart = multipart.singlepart(Attachment::new(file_name.clone()).body(output.stdout, mime_type(&file_name)?));
            } else {
                return Err(format!(
                    "Erreur d'extraction de la PJ {} depuis notmuch (part {})",
                    file_name, att.part_id
                ));
            }
        }
    }

    builder
        .multipart(multipart)
        .map_err(|e| format!("Erreur de construction du mail: {}", e))
}

pub struct MSMTPWrapper;

impl MSMTPWrapper {
    /// Builds the message and sends it, or queues it in the outbox when msmtp
    /// cannot reach the server.
    pub async fn send_email(payload: EmailPayload) -> Result<crate::outbox::Delivery, String> {
        let subject = payload.subject.clone();
        let account = payload.account.clone();
        let sent_folder = payload.sent_folder.clone();
        let email = build_message(payload, None)?;
        let recipients = crate::outbox::envelope_of(&email);
        crate::outbox::deliver(&email.formatted(), account.as_deref(), &recipients, &sent_folder, &subject)
    }

    /// iTIP reply to an invitation: multipart/alternative with a short text and an
    /// inline `text/calendar; method=REPLY` part (what Zimbra and Outlook send).
    // Every argument is a distinct part of the reply (headers, texts, account):
    // a struct would only rename them.
    #[allow(clippy::too_many_arguments)]
    pub fn send_ics_reply(
        from: &str,
        to: &str,
        in_reply_to: &str,
        subject: &str,
        body: &str,
        ics: &str,
        account: Option<String>,
        sent_folder: &str,
    ) -> Result<bool, String> {
        use lettre::message::header::ContentType;
        let email = Message::builder()
            .from(from.parse().map_err(|e| format!("'From' invalide ({from}): {e}"))?)
            .to(to.parse().map_err(|e| format!("Organisateur invalide ({to}): {e}"))?)
            .in_reply_to(format!("<{in_reply_to}>"))
            .subject(subject)
            .multipart(
                MultiPart::alternative()
                    .singlepart(SinglePart::plain(body.to_string()))
                    .singlepart(
                        SinglePart::builder()
                            .header(
                                ContentType::parse("text/calendar; method=REPLY; charset=UTF-8")
                                    .map_err(|e| e.to_string())?,
                            )
                            .body(ics.to_string()),
                    ),
            )
            .map_err(|e| format!("Erreur de construction de la réponse: {e}"))?;
        let recipients = crate::outbox::envelope_of(&email);
        let delivery = crate::outbox::deliver(&email.formatted(), account.as_deref(), &recipients, sent_folder, subject)?;
        Ok(delivery == crate::outbox::Delivery::Sent)
    }

    pub async fn send_ics_email(
        to_addresses: Vec<String>,
        subject: &str,
        body: &str,
        ics_content: &str,
        from: &str,
        account: Option<String>,
        sentfolder: &str,
    ) -> Result<(), String> {
        // 1. Démarrer la construction de l'e-mail
        let mut builder = Message::builder()
            .from(from.parse().map_err(|e| format!("'From' invalide ({from}): {e}"))?)
            .subject(subject);

        // Ajouter tous les destinataires (lettre gère "Nom <email@domaine.com>" ou juste "email@domaine.com")
        for addr in to_addresses {
            let parsed_addr = addr
                .parse()
                .map_err(|_| format!("Adresse invalide: {}", addr))?;
            builder = builder.to(parsed_addr);
        }

        // 2. Créer l'e-mail Multipart (Texte + Fichier ICS)
        // Le Content-Type text/calendar; method=REQUEST permet aux clients mail (Outlook/Gmail)
        // d'afficher directement les boutons "Accepter" ou "Refuser".
        let email = builder
            .multipart(
                MultiPart::mixed()
                    .singlepart(SinglePart::plain(body.to_string()))
                    .singlepart(Attachment::new(String::from("invite.ics")).body(
                        ics_content.to_string(),
                        "text/calendar; method=REQUEST".parse().unwrap(),
                    )),
            )
            .map_err(|e| format!("Erreur de construction de l'email: {}", e))?;

        let recipients = crate::outbox::envelope_of(&email);
        crate::outbox::deliver(&email.formatted(), account.as_deref(), &recipients, sentfolder, subject)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine as _;

    fn image(cid: &str, mime: &str, bytes: &[u8]) -> InlineImagePayload {
        InlineImagePayload {
            cid: cid.into(),
            mime_type: mime.into(),
            file_name: "photo.png".into(),
            data: base64::engine::general_purpose::STANDARD.encode(bytes),
        }
    }

    fn formatted(parts: MultiPart) -> String {
        let msg = Message::builder()
            .from("Alice <alice@example.test>".parse().unwrap())
            .to("bob@example.test".parse().unwrap())
            .subject("Essai")
            .multipart(parts)
            .unwrap();
        String::from_utf8(msg.formatted()).unwrap()
    }

    #[test]
    fn reply_carries_thread_headers() {
        let msg = with_thread_headers(
            Message::builder()
                .from("alice@example.test".parse().unwrap())
                .to("bob@example.test".parse().unwrap())
                .subject("Re: Essai"),
            Some("<root@example.test>"),
            Some(" <a@example.test>  <root@example.test> "),
        )
        .body("ok".to_string())
        .unwrap();
        let raw = String::from_utf8(msg.formatted()).unwrap();
        assert!(raw.contains("In-Reply-To: <root@example.test>"), "{raw}");
        assert!(raw.contains("References: <a@example.test> <root@example.test>"), "{raw}");
    }

    #[test]
    fn eml_names_are_safe() {
        assert_eq!(eml_file_name("Re: Rapport / v2"), "Re Rapport v2.eml");
        assert_eq!(eml_file_name("  "), "message.eml");
        assert_eq!(eml_file_name("../../etc/passwd"), "etc passwd.eml");
        assert_eq!(eml_file_name("Bilan.eml"), "Bilan.eml");
        assert_eq!(eml_file_name(&"x".repeat(200)).len(), 84);
    }

    #[test]
    fn forwarded_message_is_message_rfc822_attachment() {
        let raw = b"From: carole@example.test\r\nSubject: Bilan\r\nMessage-ID: <orig@example.test>\r\n\r\nBonjour \xc3\xa9t\xc3\xa9\r\n".to_vec();
        let parts = MultiPart::mixed()
            .singlepart(SinglePart::plain("Voir PJ".to_string()))
            .singlepart(forwarded_message_part(raw, "Bilan"));
        let out = formatted(parts);
        assert!(out.contains("Content-Type: message/rfc822"), "{out}");
        assert!(out.contains("Content-Transfer-Encoding: 8bit"), "{out}");
        assert!(out.contains("filename=\"Bilan.eml\""), "{out}");
        assert!(out.contains("Message-ID: <orig@example.test>"), "{out}");
    }

    #[test]
    fn forwarded_message_with_long_lines_falls_back_to_base64() {
        let mut raw = b"Subject: x\r\n\r\n".to_vec();
        raw.extend(vec![b'a'; 2000]);
        let out = formatted(MultiPart::mixed().singlepart(forwarded_message_part(raw, "x")));
        assert!(out.contains("Content-Type: message/rfc822"), "{out}");
        assert!(out.contains("Content-Transfer-Encoding: base64"), "{out}");
    }

    #[cfg(unix)]
    #[test]
    fn raw_message_reads_notmuch_and_reports_failure() {
        use crate::test_support::{fake_notmuch, isolated_home};
        let mut env = isolated_home("raw-message");
        let log = env.dir.join("args.log");
        fake_notmuch(&mut env, &format!(r#"printf '%s|' "$@" > '{}'; printf 'Subject: Bilan\n\nCorps\n'"#, log.display()));
        assert_eq!(raw_message("orig@example.test").unwrap(), b"Subject: Bilan\n\nCorps\n");
        assert_eq!(std::fs::read_to_string(&log).unwrap(), r#"show|--format=raw|--|id:"orig@example.test"|"#);

        fake_notmuch(&mut env, "echo 'no such message' >&2; exit 1");
        assert!(raw_message("absent@example.test").unwrap_err().contains("introuvable"));
    }

    #[test]
    fn mark_original_accepts_only_known_tags() {
        let ok: MarkOriginal = serde_json::from_str(r#"{"messageId":"a@b","tag":"passed"}"#).unwrap();
        assert_eq!(ok.tag.tag(), "passed");
        assert!(serde_json::from_str::<MarkOriginal>(r#"{"messageId":"a@b","tag":"spam"}"#).is_err());
    }

    #[test]
    fn thread_headers_drop_invalid_ids() {
        assert_eq!(message_id_list(None), None);
        assert_eq!(message_id_list(Some("")), None);
        assert_eq!(message_id_list(Some("root@example.test")), None);
        assert_eq!(message_id_list(Some("<a@b>\r\nBcc: evil@example.test")), Some("<a@b>".into()));
        assert_eq!(message_id_list(Some("<a<b@c> <ok@c>")), Some("<ok@c>".into()));
        assert_eq!(message_id_list(Some("<a\u{7}b@c>")), None);
    }

    #[test]
    fn html_with_inline_image_is_multipart_related() {
        let html = r#"<p>Bonjour</p><img src="cid:img-1@notmuchtauri">"#.to_string();
        let parts = body_multipart(html, true, vec![image("img-1@notmuchtauri", "image/png", b"\x89PNG fake")]).unwrap();
        let raw = formatted(parts);
        assert!(raw.contains("multipart/mixed"));
        assert!(raw.contains("multipart/related"));
        assert!(raw.contains("Content-ID: <img-1@notmuchtauri>"));
        assert!(raw.contains("Content-Disposition: inline"));
        assert!(raw.contains("Content-Type: image/png"));
    }

    #[test]
    fn unreferenced_images_are_dropped() {
        let parts = body_multipart("<p>Sans image</p>".into(), true, vec![image("img-2@notmuchtauri", "image/png", b"x")]).unwrap();
        let raw = formatted(parts);
        assert!(!raw.contains("multipart/related"));
        assert!(!raw.contains("img-2@notmuchtauri"));
        assert!(raw.contains("text/html"));
    }

    #[test]
    fn plain_text_ignores_images() {
        let parts = body_multipart("cid:img-3@notmuchtauri".into(), false, vec![image("img-3@notmuchtauri", "image/png", b"x")]).unwrap();
        let raw = formatted(parts);
        assert!(!raw.contains("multipart/related"));
        assert!(raw.contains("text/plain"));
    }

    #[test]
    fn rejects_non_image_and_unsafe_cid() {
        let html = |cid: &str| format!(r#"<img src="cid:{cid}">"#);
        assert!(body_multipart(html("a@b"), true, vec![image("a@b", "text/html", b"x")]).is_err());
        assert!(body_multipart(html("a@b"), true, vec![image("a@b", "image/png\r\nX-Evil: 1", b"x")]).is_err());
        assert!(body_multipart(html("a>b"), true, vec![image("a>b", "image/png", b"x")]).is_err());
        let mut bad = image("a@b", "image/png", b"x");
        bad.data = "%%%".into();
        assert!(body_multipart(html("a@b"), true, vec![bad]).is_err());
    }

    #[test]
    fn rejects_oversized_image() {
        let big = vec![0u8; MAX_INLINE_IMAGE_BYTES + 1];
        let err = body_multipart(r#"<img src="cid:a@b">"#.into(), true, vec![image("a@b", "image/png", &big)]).unwrap_err();
        assert!(err.contains("5 Mo"));
    }
}
