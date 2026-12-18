//! Sending through msmtp, with an outbox for temporary failures.
//!
//! A message msmtp could not send because the network or the server is unavailable
//! is kept in `~/.local/share/notmuchtauri/outbox/` (`<id>.eml` + `<id>.json`, 0600)
//! and sent again later, with the same account and envelope recipients (Bcc
//! included: they are not in the message headers). Permanent failures (refused
//! recipient, authentication, configuration) are reported instead of queued.

use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// Tags of a sent message inserted into notmuch.
const SENT_TAGS: [&str; 3] = ["+sent", "-unread", "-new"];

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OutboxEntry {
    pub id: String,
    pub account: Option<String>,
    /// Envelope recipients (To, Cc and Bcc).
    pub recipients: Vec<String>,
    pub sent_folder: String,
    pub subject: String,
    /// Unix seconds.
    pub created: i64,
    pub attempts: u32,
    pub last_attempt: Option<i64>,
    pub last_error: Option<String>,
    /// A later attempt failed for good: no more automatic retries.
    pub stopped: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SendError {
    /// Network or server unavailable: worth retrying later.
    pub temporary: bool,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Delivery {
    Sent,
    /// Kept in the outbox, with the reason.
    Queued(String),
}

#[derive(Serialize, Debug, Clone, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FlushReport {
    pub sent: u32,
    pub waiting: u32,
    pub stopped: u32,
}

pub(crate) fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

pub fn outbox_dir() -> Result<PathBuf, String> {
    let base = dirs::data_dir().ok_or("Dossier de données introuvable (XDG_DATA_HOME / HOME).")?;
    Ok(base.join("notmuchtauri").join("outbox"))
}

pub(crate) fn private_dir(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Impossible de créer {} : {e}", dir.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
    Ok(())
}

/// Written to a temporary file (0600) then renamed, so a crash never leaves half a file.
pub(crate) fn write_private(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&tmp).map_err(|e| format!("Écriture de {} : {e}", tmp.display()))?;
    file.write_all(bytes).and_then(|_| file.sync_all()).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

fn valid_id(id: &str) -> Result<&str, String> {
    if !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        Ok(id)
    } else {
        Err(format!("Identifiant de boîte d'envoi invalide : {id}"))
    }
}

/// Exit codes of msmtp (sysexits.h) meaning "try again later".
pub fn is_temporary(code: Option<i32>) -> bool {
    // EX_NOHOST, EX_UNAVAILABLE, EX_IOERR, EX_TEMPFAIL
    matches!(code, Some(68) | Some(69) | Some(74) | Some(75))
}

/// `msmtp [-a account] -- recipients…`: recipients are given explicitly, so Bcc
/// (absent from the headers) is delivered too.
pub fn msmtp_args(account: Option<&str>, recipients: &[String]) -> Vec<String> {
    let mut args = Vec::new();
    if let Some(account) = account.filter(|a| !a.is_empty()) {
        args.extend(["-a".to_string(), account.to_string()]);
    }
    args.push("--".to_string());
    args.extend(recipients.iter().cloned());
    args
}

pub fn send_raw(raw: &[u8], account: Option<&str>, recipients: &[String]) -> Result<(), SendError> {
    if recipients.is_empty() {
        return Err(SendError { temporary: false, message: "Aucun destinataire.".into() });
    }
    let mut child = Command::new("msmtp")
        .args(msmtp_args(account, recipients))
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| SendError { temporary: false, message: format!("Impossible de lancer msmtp : {e}") })?;
    if let Some(mut stdin) = child.stdin.take() {
        // msmtp may exit early (e.g. no network): it then closes stdin.
        let _ = stdin.write_all(raw);
    }
    let output = child
        .wait_with_output()
        .map_err(|e| SendError { temporary: true, message: format!("msmtp : {e}") })?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    let message = if stderr.is_empty() {
        format!("msmtp a échoué (code {}).", output.status.code().map_or("?".into(), |c| c.to_string()))
    } else {
        stderr
    };
    Err(SendError { temporary: is_temporary(output.status.code()), message })
}

/// Saves a sent message in notmuch (the account's sent folder).
pub fn insert_sent(raw: &[u8], folder: &str) -> Result<(), String> {
    let mut child = Command::new("notmuch")
        .arg("insert")
        .arg(format!("--folder={folder}"))
        .arg("--create-folder")
        .args(SENT_TAGS)
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Impossible de lancer notmuch insert : {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(raw).map_err(|e| e.to_string())?;
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    if status.success() { Ok(()) } else { Err("notmuch insert a échoué.".into()) }
}

fn entry_paths(dir: &Path, id: &str) -> (PathBuf, PathBuf) {
    (dir.join(format!("{id}.eml")), dir.join(format!("{id}.json")))
}

fn save_entry(dir: &Path, entry: &OutboxEntry) -> Result<(), String> {
    let json = serde_json::to_vec_pretty(entry).map_err(|e| e.to_string())?;
    write_private(&entry_paths(dir, &entry.id).1, &json)
}

pub fn enqueue(
    raw: &[u8],
    account: Option<&str>,
    recipients: &[String],
    sent_folder: &str,
    subject: &str,
    reason: &str,
) -> Result<OutboxEntry, String> {
    let dir = outbox_dir()?;
    private_dir(&dir)?;
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let id = format!("{nanos}-{}", std::process::id());
    let entry = OutboxEntry {
        id: id.clone(),
        account: account.map(str::to_string),
        recipients: recipients.to_vec(),
        sent_folder: sent_folder.to_string(),
        subject: subject.to_string(),
        created: now(),
        attempts: 1,
        last_attempt: Some(now()),
        last_error: Some(reason.to_string()),
        stopped: false,
    };
    // Message first: an entry is only listed once its .json exists.
    write_private(&entry_paths(&dir, &id).0, raw)?;
    save_entry(&dir, &entry)?;
    Ok(entry)
}

/// Sends now, or queues on a temporary failure; a permanent failure is an error.
pub fn deliver(
    raw: &[u8],
    account: Option<&str>,
    recipients: &[String],
    sent_folder: &str,
    subject: &str,
) -> Result<Delivery, String> {
    match send_raw(raw, account, recipients) {
        Ok(()) => {
            if let Err(e) = insert_sent(raw, sent_folder) {
                eprintln!("[outbox] ⚠️ Message envoyé mais non enregistré dans {sent_folder} : {e}");
            }
            Ok(Delivery::Sent)
        }
        Err(e) if e.temporary => {
            enqueue(raw, account, recipients, sent_folder, subject, &e.message)?;
            Ok(Delivery::Queued(e.message))
        }
        Err(e) => Err(format!("Envoi refusé : {}", e.message)),
    }
}

/// Recipients and subject of a lettre message, for `deliver`.
pub fn envelope_of(email: &lettre::Message) -> Vec<String> {
    email.envelope().to().iter().map(|a| a.to_string()).collect()
}

pub fn list() -> Result<Vec<OutboxEntry>, String> {
    let dir = outbox_dir()?;
    let Ok(read) = std::fs::read_dir(&dir) else { return Ok(Vec::new()) };
    let mut entries: Vec<OutboxEntry> = read
        .filter_map(Result::ok)
        .filter(|f| f.path().extension().is_some_and(|e| e == "json"))
        .filter_map(|f| std::fs::read(f.path()).ok())
        .filter_map(|bytes| serde_json::from_slice::<OutboxEntry>(&bytes).ok())
        .filter(|e| valid_id(&e.id).is_ok() && entry_paths(&dir, &e.id).0.exists())
        .collect();
    entries.sort_by_key(|e| e.created);
    Ok(entries)
}

pub fn cancel(id: &str) -> Result<(), String> {
    let _guard = FLUSH.lock().unwrap_or_else(|e| e.into_inner());
    let dir = outbox_dir()?;
    let (eml, json) = entry_paths(&dir, valid_id(id)?);
    let _ = std::fs::remove_file(json);
    std::fs::remove_file(eml).map_err(|e| format!("Message introuvable dans la boîte d'envoi : {e}"))
}

/// One flush at a time: the timer, a sync and the "send now" button must not
/// send the same message twice.
static FLUSH: Mutex<()> = Mutex::new(());

/// Sends the waiting messages (or only `only`, even if stopped).
pub fn flush(only: Option<&str>) -> Result<FlushReport, String> {
    let _guard = FLUSH.lock().unwrap_or_else(|e| e.into_inner());
    let dir = outbox_dir()?;
    let mut report = FlushReport::default();
    for mut entry in list()? {
        let selected = match only {
            Some(id) => entry.id == id,
            None => !entry.stopped,
        };
        if !selected {
            if entry.stopped { report.stopped += 1 } else { report.waiting += 1 }
            continue;
        }
        let (eml, json) = entry_paths(&dir, &entry.id);
        let raw = std::fs::read(&eml).map_err(|e| e.to_string())?;
        entry.attempts += 1;
        entry.last_attempt = Some(now());
        match send_raw(&raw, entry.account.as_deref(), &entry.recipients) {
            Ok(()) => {
                if let Err(e) = insert_sent(&raw, &entry.sent_folder) {
                    eprintln!("[outbox] ⚠️ Message envoyé mais non enregistré dans {} : {e}", entry.sent_folder);
                }
                let _ = std::fs::remove_file(&json);
                let _ = std::fs::remove_file(&eml);
                report.sent += 1;
            }
            Err(e) => {
                entry.last_error = Some(e.message);
                entry.stopped = !e.temporary;
                save_entry(&dir, &entry)?;
                if entry.stopped { report.stopped += 1 } else { report.waiting += 1 }
            }
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{fake_notmuch, isolated_home};

    fn fake_msmtp(env: &mut crate::test_support::IsolatedHome, exit_code_file: &Path) {
        use std::os::unix::fs::PermissionsExt;
        let bin = env.dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let log = env.dir.join("msmtp.log");
        let exe = bin.join("msmtp");
        std::fs::write(
            &exe,
            format!(
                "#!/bin/sh\necho \"$@\" >> '{log}'\ncat > /dev/null\ncode=$(cat '{code}' 2>/dev/null || echo 0)\n[ \"$code\" = 0 ] || echo \"msmtp: cannot connect\" >&2\nexit $code\n",
                log = log.display(),
                code = exit_code_file.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn args_and_error_kinds() {
        let rcpt = vec!["a@x.org".to_string(), "hidden@x.org".to_string()];
        assert_eq!(msmtp_args(Some("w"), &rcpt), ["-a", "w", "--", "a@x.org", "hidden@x.org"]);
        assert_eq!(msmtp_args(None, &rcpt), ["--", "a@x.org", "hidden@x.org"]);
        assert!(is_temporary(Some(75)) && is_temporary(Some(69)) && is_temporary(Some(68)));
        assert!(!is_temporary(Some(65)) && !is_temporary(Some(77)) && !is_temporary(Some(78)) && !is_temporary(None));
        assert!(valid_id("123-45").is_ok() && valid_id("../x").is_err() && valid_id("").is_err());
    }

    #[test]
    fn bcc_recipients_are_in_the_envelope() {
        let email = lettre::Message::builder()
            .from("me@x.org".parse().unwrap())
            .to("a@x.org".parse().unwrap())
            .bcc("hidden@x.org".parse().unwrap())
            .subject("s")
            .body(String::from("x"))
            .unwrap();
        assert_eq!(envelope_of(&email), ["a@x.org", "hidden@x.org"]);
        assert!(!String::from_utf8(email.formatted()).unwrap().to_lowercase().contains("bcc:"));
    }

    #[test]
    fn temporary_failures_are_queued_then_sent() {
        let mut env = isolated_home("outbox");
        let data = env.dir.join(".local/share");
        env.set_var("XDG_DATA_HOME", &data);
        let code = env.dir.join("msmtp.code");
        fake_msmtp(&mut env, &code);
        let notmuch_log = env.dir.join("notmuch.log");
        fake_notmuch(&mut env, &format!("cat > /dev/null; echo \"$@\" >> '{}'", notmuch_log.display()));
        let rcpt = vec!["a@x.org".to_string(), "hidden@x.org".to_string()];

        // Network down: queued, with account, recipients and the reason.
        std::fs::write(&code, "75").unwrap();
        let d = deliver(b"Subject: s\r\n\r\nbody", Some("w"), &rcpt, "Work/Sent", "s").unwrap();
        assert_eq!(d, Delivery::Queued("msmtp: cannot connect".into()));
        let queued = list().unwrap();
        assert_eq!(queued.len(), 1);
        assert_eq!((queued[0].account.as_deref(), queued[0].recipients.clone(), queued[0].attempts), (Some("w"), rcpt.clone(), 1));
        let eml = data.join("notmuchtauri/outbox").join(format!("{}.eml", queued[0].id));
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&eml).unwrap().permissions().mode() & 0o777, 0o600);

        // Still down: stays, attempts counted.
        assert_eq!(flush(None).unwrap(), FlushReport { sent: 0, waiting: 1, stopped: 0 });
        assert_eq!(list().unwrap()[0].attempts, 2);

        // Back: sent with the same account and Bcc, saved in the sent folder, removed.
        std::fs::write(&code, "0").unwrap();
        assert_eq!(flush(None).unwrap(), FlushReport { sent: 1, waiting: 0, stopped: 0 });
        assert!(list().unwrap().is_empty() && !eml.exists());
        let log = std::fs::read_to_string(env.dir.join("msmtp.log")).unwrap();
        assert_eq!(log.lines().last(), Some("-a w -- a@x.org hidden@x.org"));
        assert!(std::fs::read_to_string(env.dir.join("notmuch.log")).unwrap().contains("insert --folder=Work/Sent --create-folder +sent -unread -new"));

        // Permanent failure: reported, not queued.
        std::fs::write(&code, "65").unwrap();
        assert!(deliver(b"x", None, &rcpt, "Sent", "s").unwrap_err().contains("Envoi refusé"));
        assert!(list().unwrap().is_empty());

        // A queued message failing for good later stops being retried, until sent on demand or cancelled.
        std::fs::write(&code, "75").unwrap();
        deliver(b"x", None, &rcpt, "Sent", "s2").unwrap();
        std::fs::write(&code, "77").unwrap();
        assert_eq!(flush(None).unwrap(), FlushReport { sent: 0, waiting: 0, stopped: 1 });
        assert_eq!(flush(None).unwrap(), FlushReport { sent: 0, waiting: 0, stopped: 1 });
        let id = list().unwrap()[0].id.clone();
        std::fs::write(&code, "0").unwrap();
        assert_eq!(flush(Some(&id)).unwrap().sent, 1);
        std::fs::write(&code, "75").unwrap();
        deliver(b"x", None, &rcpt, "Sent", "s3").unwrap();
        cancel(&list().unwrap()[0].id).unwrap();
        assert!(list().unwrap().is_empty());
        assert!(cancel("../../etc").is_err());
    }
}
