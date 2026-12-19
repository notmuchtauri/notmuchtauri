//! Brouillons enregistrés dans notmuch, dans le dossier Drafts du compte.
//!
//! Un brouillon est un vrai message MIME (construit comme un envoi), inséré par
//! `notmuch insert --folder=<Drafts> +draft` : avec `maildir.synchronize_flags`,
//! son fichier porte le drapeau `D` et mbsync le range dans les brouillons IMAP.
//! L'état de la fenêtre de rédaction (compte, format, réponse en cours, Cci…)
//! voyage dans l'en-tête `X-NotmuchTauri-Draft` (JSON en base64) pour une reprise
//! exacte ; un brouillon venu d'un autre client se rouvre d'après ses en-têtes.
//!
//! Chaque enregistrement insère une nouvelle version puis retire la précédente :
//! elle est marquée `deleted` (et perd `draft`) et son fichier est supprimé ; le
//! prochain `notmuch new` l'enlève de la base.

use crate::notmuch::{id_query, parse_to_dtos, MessageDto};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::process::{Command, Stdio};

pub const DRAFT_HEADER: &str = "X-NotmuchTauri-Draft";
/// Requête des brouillons en cours.
pub const DRAFTS_QUERY: &str = "tag:draft and not tag:deleted";
/// Étiquettes d'un brouillon inséré.
const DRAFT_TAGS: [&str; 4] = ["+draft", "-inbox", "-unread", "-new"];

/// Pièce jointe qui est un message entier (transfert en pièce jointe).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MessageRef {
    pub message_id: String,
    pub name: String,
}

/// État de la fenêtre de rédaction, que le message lui-même ne dit pas.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct DraftState {
    pub account: Option<String>,
    pub is_html: bool,
    /// Mode d'origine : new, reply, reply-all, forward, forward-attachment, editasnew.
    pub mode: String,
    /// Message répondu ou transféré (marqué à l'envoi).
    pub original_id: Option<String>,
    pub in_reply_to: Option<String>,
    pub references: Option<String>,
    /// Le Cci n'est pas dans les en-têtes du message.
    pub bcc: Vec<String>,
    pub message_attachments: Vec<MessageRef>,
}

/// Brouillon enregistré : son Message-ID et ce qu'en lit l'application (les
/// pièces jointes y ont de nouveaux numéros de partie).
#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SavedDraft {
    pub id: String,
    pub message: MessageDto,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LoadedDraft {
    pub message: MessageDto,
    /// Absent pour un brouillon écrit par un autre client.
    pub state: Option<DraftState>,
}

/// Valeur de l'en-tête : JSON en base64, en morceaux séparés par des espaces
/// pour que la ligne puisse être repliée.
pub fn encode_state(state: &DraftState) -> String {
    use base64::Engine as _;
    let json = serde_json::to_vec(state).unwrap_or_default();
    let b64 = base64::engine::general_purpose::STANDARD.encode(json);
    b64.as_bytes().chunks(64).map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>().join(" ")
}

pub fn decode_state(value: &str) -> Option<DraftState> {
    use base64::Engine as _;
    let compact: String = value.chars().filter(|c| !c.is_whitespace()).collect();
    let json = base64::engine::general_purpose::STANDARD.decode(compact).ok()?;
    serde_json::from_slice(&json).ok()
}

/// Valeur (dépliée) d'un en-tête d'un message brut, quelle que soit sa casse.
pub fn header_value(raw: &[u8], name: &str) -> Option<String> {
    let text = String::from_utf8_lossy(raw);
    let mut current: Option<String> = None;
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.is_empty() {
            break; // fin des en-têtes
        }
        if line.starts_with([' ', '\t']) {
            if let Some(v) = current.as_mut() {
                v.push(' ');
                v.push_str(line.trim());
            }
            continue;
        }
        if current.is_some() {
            return current;
        }
        if let Some((n, v)) = line.split_once(':') {
            if n.trim().eq_ignore_ascii_case(name) {
                current = Some(v.trim().to_string());
            }
        }
    }
    current
}

/// Message-ID d'une nouvelle version de brouillon (sans chevrons).
pub fn new_message_id() -> String {
    use std::hash::{BuildHasher, Hasher};
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(nanos);
    format!("draft-{nanos:x}-{:x}@notmuchtauri", h.finish())
}

/// Dossier relatif à la racine notmuch, sans remontée ni chemin absolu.
pub fn validate_folder(folder: &str) -> Result<(), String> {
    let ok = !folder.is_empty()
        && !folder.starts_with('/')
        && !folder.chars().any(|c| c.is_control())
        && folder.split('/').all(|part| !part.is_empty() && part != "." && part != "..");
    if ok { Ok(()) } else { Err(format!("Dossier de brouillons invalide : {folder}")) }
}

fn notmuch(args: &[&str]) -> Result<Vec<u8>, String> {
    let out = Command::new("notmuch")
        .args(args)
        .output()
        .map_err(|e| format!("Impossible de lancer notmuch : {e}"))?;
    if out.status.success() {
        Ok(out.stdout)
    } else {
        Err(format!("notmuch {} a échoué : {}", args[0], String::from_utf8_lossy(&out.stderr).trim()))
    }
}

/// Range un brouillon dans `folder` (créé au besoin).
pub fn insert(raw: &[u8], folder: &str) -> Result<(), String> {
    validate_folder(folder)?;
    let mut child = Command::new("notmuch")
        .arg("insert")
        .arg(format!("--folder={folder}"))
        .arg("--create-folder")
        .args(DRAFT_TAGS)
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Impossible de lancer notmuch insert : {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(raw).map_err(|e| e.to_string())?;
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!("Brouillon non enregistré : {}", String::from_utf8_lossy(&out.stderr).trim()))
    }
}

/// Vrai si `message_id` est un brouillon en cours (seuls ceux-là sont supprimés).
fn is_draft(message_id: &str) -> Result<bool, String> {
    let query = format!("{} and tag:draft", id_query(message_id));
    let out = notmuch(&["count", "--exclude=false", "--", &query])?;
    Ok(String::from_utf8_lossy(&out).trim().parse::<u64>().unwrap_or(0) > 0)
}

/// Retire un brouillon : marqué `deleted` (sans `draft`), fichiers supprimés.
/// Refusé pour un message qui n'est pas un brouillon.
pub fn remove(message_id: &str) -> Result<(), String> {
    if !is_draft(message_id)? {
        return Err(format!("{message_id} n'est pas un brouillon."));
    }
    let query = id_query(message_id);
    // D'abord les étiquettes : avec synchronize_flags, notmuch renomme les fichiers.
    notmuch(&["tag", "+deleted", "-draft", "--", &query])?;
    let files = notmuch(&["search", "--output=files", "--exclude=false", "--", &query])?;
    for file in String::from_utf8_lossy(&files).lines().filter(|l| !l.trim().is_empty()) {
        if let Err(e) = std::fs::remove_file(file) {
            if e.kind() != std::io::ErrorKind::NotFound {
                return Err(format!("Ancien brouillon non supprimé ({file}) : {e}"));
            }
        }
    }
    Ok(())
}

fn find(messages: Vec<MessageDto>, id: &str) -> Option<MessageDto> {
    for m in messages {
        if m.id == id {
            return Some(m);
        }
        if let Some(found) = find(m.replies, id) {
            return Some(found);
        }
    }
    None
}

/// Le brouillon tel que l'affiche l'application (corps, pièces jointes, images).
pub fn show(message_id: &str) -> Result<MessageDto, String> {
    let query = id_query(message_id);
    let out = notmuch(&["show", "--format=json", "--entire-thread=false", "--include-html", "--exclude=false", "--", &query])?;
    let threads = parse_to_dtos(&String::from_utf8_lossy(&out)).map_err(|e| e.to_string())?;
    let id = message_id.trim().trim_matches(['<', '>']);
    find(threads.into_iter().flat_map(|t| t.roots).collect(), id)
        .ok_or_else(|| format!("Brouillon introuvable : {message_id}"))
}

/// Brouillon à rouvrir : le message et l'état de la fenêtre, s'il en a un.
pub fn load(message_id: &str) -> Result<LoadedDraft, String> {
    let message = show(message_id)?;
    let raw = notmuch(&["show", "--format=raw", "--exclude=false", "--", &id_query(message_id)])?;
    let state = header_value(&raw, DRAFT_HEADER).and_then(|v| decode_state(&v));
    Ok(LoadedDraft { message, state })
}

/// Nombre de brouillons en cours.
pub fn count() -> Result<u64, String> {
    let out = notmuch(&["count", "--", DRAFTS_QUERY])?;
    Ok(String::from_utf8_lossy(&out).trim().parse().unwrap_or(0))
}

// --- Nettoyage des vieux brouillons ----------------------------------------------

/// Brouillons non modifiés depuis `days` jours (au moins 1) avant `now`.
/// La date d'un brouillon est celle de son dernier enregistrement.
pub fn old_query(days: u32, now: i64) -> Result<String, String> {
    if days == 0 {
        return Err("Indiquez au moins 1 jour.".into());
    }
    let limit = now - i64::from(days) * 86_400;
    Ok(format!("{DRAFTS_QUERY} and date:..@{limit}"))
}

#[derive(serde::Serialize, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct OldDrafts {
    pub count: u32,
    /// Date (secondes Unix) du plus ancien.
    pub oldest: Option<i64>,
}

/// Requête des vieux brouillons, sauf ceux de `keep` (ouverts dans un onglet).
fn old_query_keeping(days: u32, keep: &[String]) -> Result<String, String> {
    let mut query = format!("({})", old_query(days, crate::outbox::now())?);
    if !keep.is_empty() {
        let open = keep.iter().map(|id| id_query(id)).collect::<Vec<_>>().join(" or ");
        query = format!("{query} and not ({open})");
    }
    Ok(query)
}

fn count_of(query: &str) -> Result<u32, String> {
    let out = notmuch(&["count", "--", query])?;
    Ok(String::from_utf8_lossy(&out).trim().parse().unwrap_or(0))
}

/// Combien de brouillons seraient retirés, et la date du plus ancien.
pub fn preview_old(days: u32, keep: &[String]) -> Result<OldDrafts, String> {
    let query = old_query_keeping(days, keep)?;
    let count = count_of(&query)?;
    if count == 0 {
        return Ok(OldDrafts::default());
    }
    #[derive(serde::Deserialize)]
    struct Summary {
        timestamp: i64,
    }
    let out = notmuch(&["search", "--format=json", "--output=summary", "--sort=oldest-first", "--limit=1", "--", &query])?;
    let oldest = serde_json::from_slice::<Vec<Summary>>(&out).ok().and_then(|v| v.first().map(|s| s.timestamp));
    Ok(OldDrafts { count, oldest })
}

/// Met les vieux brouillons à la corbeille (`+deleted -draft`, fichiers gardés :
/// ils restent récupérables depuis la corbeille), en une seule commande même
/// pour des milliers de brouillons. Renvoie leur nombre.
pub fn trash_old(days: u32, keep: &[String]) -> Result<u32, String> {
    let query = old_query_keeping(days, keep)?;
    let count = count_of(&query)?;
    if count > 0 {
        notmuch(&["tag", "+deleted", "-draft", "--", &query])?;
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::msmtp::{build_message, DraftMeta, EmailPayload};
    use crate::test_support::{fake_notmuch, isolated_home};

    fn state() -> DraftState {
        DraftState {
            account: Some("w".into()),
            is_html: true,
            mode: "reply".into(),
            original_id: Some("orig@example.org".into()),
            in_reply_to: Some("<orig@example.org>".into()),
            references: Some("<a@example.org> <orig@example.org>".into()),
            bcc: vec!["hidden@example.org".into()],
            message_attachments: vec![MessageRef { message_id: "fw@example.org".into(), name: "Réunion.eml".into() }],
        }
    }

    fn payload(to: &[&str]) -> EmailPayload {
        serde_json::from_value(serde_json::json!({
            "from": "me@example.org",
            "to": to, "cc": [], "bcc": ["hidden@example.org"],
            "subject": "Re: Réunion",
            "body": "<p>Bonjour</p>",
            "isHtml": true,
            "attachments": [],
            "account": "w",
            "sentFolder": "Sent",
            "inReplyTo": "<orig@example.org>",
            "references": "<a@example.org> <orig@example.org>"
        }))
        .unwrap()
    }

    #[test]
    fn state_round_trips_through_the_message_header() {
        let meta = DraftMeta { message_id: "draft-1@notmuchtauri".into(), state: encode_state(&state()) };
        let raw = build_message(payload(&["bob@example.org", "inco"]), Some(&meta)).unwrap().formatted();
        let text = String::from_utf8_lossy(&raw);
        assert!(text.contains("Message-ID: <draft-1@notmuchtauri>"), "{text}");
        assert!(text.contains("In-Reply-To: <orig@example.org>"), "{text}");
        // Adresse incomplète ignorée, Cci absent des en-têtes (gardé dans l'état).
        assert!(text.contains("To: bob@example.org"), "{text}");
        assert!(!text.contains("inco"), "{text}");
        assert!(!text.to_ascii_lowercase().contains("bcc:"), "{text}");
        let headers = text.split("\r\n\r\n").next().unwrap();
        assert!(headers.split("\r\n").all(|l| l.len() <= 998), "{headers}");
        assert_eq!(header_value(&raw, "x-notmuchtauri-draft").and_then(|v| decode_state(&v)), Some(state()));
    }

    #[test]
    fn a_draft_needs_no_recipient_but_a_sent_message_does() {
        let meta = DraftMeta { message_id: "draft-2@notmuchtauri".into(), state: encode_state(&DraftState::default()) };
        assert!(build_message(payload(&[]), Some(&meta)).is_ok());
        assert!(build_message(payload(&["inco"]), None).is_err());
    }

    #[test]
    fn header_value_unfolds_and_stops_at_the_body() {
        let raw = b"Subject: x\r\nX-NotmuchTauri-Draft: abc\r\n def\r\n\tghi\r\nTo: y\r\n\r\nX-NotmuchTauri-Draft: body\r\n";
        assert_eq!(header_value(raw, DRAFT_HEADER).as_deref(), Some("abc def ghi"));
        assert_eq!(header_value(b"Subject: x\r\n\r\nX-NotmuchTauri-Draft: body", DRAFT_HEADER), None);
        assert_eq!(decode_state("not base64 !"), None);
    }

    #[test]
    fn folders_must_stay_under_the_mail_root() {
        for ok in ["Drafts", "Work/Drafts", "INBOX.Drafts"] {
            assert!(validate_folder(ok).is_ok(), "{ok}");
        }
        for bad in ["", "/tmp/x", "../x", "Work/../../x", "Work//Drafts", "a\nb"] {
            assert!(validate_folder(bad).is_err(), "{bad:?}");
        }
        assert_ne!(new_message_id(), new_message_id());
    }

    #[cfg(unix)]
    #[test]
    fn insert_tags_the_draft_and_remove_only_touches_drafts() {
        let mut env = isolated_home("drafts-notmuch");
        let log = env.dir.join("notmuch.log");
        let mail = env.dir.join("mail-old");
        std::fs::write(&mail, "old").unwrap();
        // count: 1 pour draft-old, 0 sinon ; search: le fichier de draft-old.
        let script = format!(
            r#"echo "$@" >> '{log}'
case "$1" in
  insert) cat > '{dir}/inserted.eml' ;;
  count) case "$*" in *draft-old*) echo 1 ;; *) echo 0 ;; esac ;;
  search) echo '{mail}' ;;
esac"#,
            log = log.display(),
            dir = env.dir.display(),
            mail = mail.display()
        );
        fake_notmuch(&mut env, &script);

        insert(b"Subject: x\r\n\r\nbody", "Work/Drafts").unwrap();
        assert!(insert(b"x", "../etc").is_err());
        assert_eq!(std::fs::read_to_string(env.dir.join("inserted.eml")).unwrap(), "Subject: x\r\n\r\nbody");

        assert!(remove("someone-else@example.org").is_err());
        assert!(mail.exists());
        remove("draft-old@notmuchtauri").unwrap();
        assert!(!mail.exists());

        let calls = std::fs::read_to_string(&log).unwrap();
        assert!(calls.contains("insert --folder=Work/Drafts --create-folder +draft -inbox -unread -new"), "{calls}");
        assert!(calls.contains("tag +deleted -draft -- id:\"draft-old@notmuchtauri\""), "{calls}");
        assert!(!calls.contains("tag +deleted -draft -- id:\"someone-else"), "{calls}");
    }

    #[test]
    fn old_drafts_query_uses_the_last_save_date() {
        assert_eq!(old_query(30, 10_000_000).unwrap(), format!("{DRAFTS_QUERY} and date:..@{}", 10_000_000 - 30 * 86_400));
        assert!(old_query(0, 10_000_000).is_err());
    }

    #[test]
    fn old_drafts_go_to_the_trash_except_open_ones() {
        let mut env = isolated_home("drafts-cleanup");
        let log = env.dir.join("notmuch.log");
        let script = format!(
            r#"echo "$@" >> '{log}'
case "$*" in
  count*) echo 2 ;;
  *--output=summary*) echo '[{{"timestamp": 1700000000}}]' ;;
esac"#,
            log = log.display()
        );
        fake_notmuch(&mut env, &script);
        let keep = vec!["open@x".to_string()];

        assert_eq!(preview_old(30, &keep).unwrap(), OldDrafts { count: 2, oldest: Some(1_700_000_000) });
        assert_eq!(trash_old(30, &keep).unwrap(), 2);
        let calls = std::fs::read_to_string(&log).unwrap();
        assert!(calls.contains("count -- (tag:draft and not tag:deleted and date:..@"), "{calls}");
        let tag = calls.lines().find(|l| l.starts_with("tag ")).unwrap();
        assert!(tag.starts_with("tag +deleted -draft -- (tag:draft and not tag:deleted and date:..@"), "{tag}");
        assert!(tag.ends_with(") and not (id:\"open@x\")"), "brouillon ouvert touché : {tag}");
        assert_eq!(calls.lines().filter(|l| l.starts_with("tag ")).count(), 1);
        assert!(!calls.contains("rm ") && !calls.contains("insert"), "{calls}");
        assert!(trash_old(0, &keep).is_err());
    }
}
