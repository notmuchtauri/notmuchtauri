//! Desktop notifications for the mail a sync just indexed: unread, in the inbox,
//! not from a mailing list, not in a muted thread. Clicking one opens its thread.

use serde::Deserialize;
use std::collections::VecDeque;
use std::process::Command;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};

/// Above this many threads, a single grouped notification is shown.
const MAX_SEPARATE: usize = 3;
const MAX_REMEMBERED: usize = 500;

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct NewThread {
    #[serde(rename = "thread")]
    pub thread_id: String,
    #[serde(default)]
    pub authors: String,
    #[serde(default)]
    pub subject: String,
    #[serde(default)]
    pub timestamp: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    pub summary: String,
    pub body: String,
    /// Thread opened on click (none for a grouped notification).
    pub thread_id: Option<String>,
}

/// New mail worth a notification among what changed since `revision`.
pub fn new_mail_query(revision: u64) -> String {
    format!("lastmod:{revision}.. and tag:unread and tag:inbox and not tag:muted and not tag:lists")
}

pub fn parse_search(json: &str) -> Result<Vec<NewThread>, String> {
    serde_json::from_str(json).map_err(|e| format!("Réponse de notmuch search illisible : {e}"))
}

/// Notification servers read a small markup subset in the body: escape it.
pub fn escape_markup(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn shorten(text: &str, max: usize) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= max { text } else { text.chars().take(max).collect::<String>() + "…" }
}

fn subject_of(t: &NewThread) -> String {
    if t.subject.trim().is_empty() { "(sans objet)".to_string() } else { shorten(&t.subject, 120) }
}

/// One notification per thread, or a single grouped one beyond MAX_SEPARATE.
pub fn plan(threads: &[NewThread]) -> Vec<Note> {
    if threads.len() <= MAX_SEPARATE {
        return threads
            .iter()
            .map(|t| Note {
                summary: shorten(if t.authors.trim().is_empty() { "Nouveau message" } else { &t.authors }, 80),
                body: escape_markup(&subject_of(t)),
                thread_id: Some(t.thread_id.clone()),
            })
            .collect();
    }
    let mut lines: Vec<String> = threads
        .iter()
        .take(MAX_SEPARATE)
        .map(|t| escape_markup(&format!("{} — {}", shorten(&t.authors, 40), subject_of(t))))
        .collect();
    lines.push(format!("… et {} autre(s)", threads.len() - MAX_SEPARATE));
    vec![Note { summary: format!("{} nouveaux fils", threads.len()), body: lines.join("\n"), thread_id: None }]
}

/// Threads already notified (thread id + newest timestamp): overlapping syncs of
/// two accounts must not notify twice, but a later reply must notify again.
static NOTIFIED: Mutex<VecDeque<(String, i64)>> = Mutex::new(VecDeque::new());

pub fn keep_unnotified(threads: Vec<NewThread>) -> Vec<NewThread> {
    let mut seen = NOTIFIED.lock().unwrap_or_else(|e| e.into_inner());
    let fresh: Vec<NewThread> = threads
        .into_iter()
        .filter(|t| !seen.iter().any(|(id, ts)| id == &t.thread_id && *ts >= t.timestamp))
        .collect();
    for t in &fresh {
        seen.push_back((t.thread_id.clone(), t.timestamp));
        if seen.len() > MAX_REMEMBERED {
            seen.pop_front();
        }
    }
    fresh
}

/// New threads since `revision`, newest first (at most 50).
pub fn new_threads(revision: u64) -> Result<Vec<NewThread>, String> {
    let output = Command::new("notmuch")
        .args(["search", "--format=json", "--sort=newest-first", "--limit=50", "--"])
        .arg(new_mail_query(revision))
        .output()
        .map_err(|e| format!("Impossible de lancer notmuch : {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    parse_search(&String::from_utf8_lossy(&output.stdout))
}

fn bring_to_front(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn show(app: &AppHandle, note: Note) {
    let mut notification = notify_rust::Notification::new();
    notification.appname("notmuchtauri").summary(&note.summary).body(&note.body).icon("mail-unread");
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        notification.action("default", "Ouvrir");
        let app = app.clone();
        std::thread::spawn(move || match notification.show() {
            // Blocks until the notification is clicked or closed.
            Ok(handle) => handle.wait_for_action(|action| {
                if action == "default" {
                    bring_to_front(&app);
                    if let Some(thread_id) = &note.thread_id {
                        let _ = app.emit("open-thread", thread_id);
                    }
                }
            }),
            Err(e) => eprintln!("[notifications] ❌ {e}"),
        });
    }
    #[cfg(not(all(unix, not(target_os = "macos"))))]
    {
        let _ = app;
        if let Err(e) = notification.show() {
            eprintln!("[notifications] ❌ {e}");
        }
    }
}

/// Notifies the new mail indexed since `revision` (blocking: run it off the async runtime).
pub fn notify_new_mail(app: &AppHandle, revision: u64) {
    match new_threads(revision) {
        Ok(threads) => {
            for note in plan(&keep_unnotified(threads)) {
                show(app, note);
            }
        }
        Err(e) => eprintln!("[notifications] ⚠️ Recherche des nouveaux messages : {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn thread(id: &str, authors: &str, subject: &str, ts: i64) -> NewThread {
        NewThread { thread_id: id.into(), authors: authors.into(), subject: subject.into(), timestamp: ts }
    }

    #[test]
    fn query_excludes_lists_and_muted_threads() {
        assert_eq!(new_mail_query(12), "lastmod:12.. and tag:unread and tag:inbox and not tag:muted and not tag:lists");
        let json = r#"[{"thread":"0001","timestamp":5,"date_relative":"x","matched":1,"total":2,"authors":"Alice","subject":"Hi","query":[],"tags":["inbox"]}]"#;
        assert_eq!(parse_search(json).unwrap(), [thread("0001", "Alice", "Hi", 5)]);
        assert!(parse_search("nope").is_err());
    }

    #[test]
    fn notes_are_separate_then_grouped_and_escaped() {
        let few = [thread("1", "Alice", "Budget <2027> & co", 1), thread("2", "", "  ", 1)];
        let notes = plan(&few);
        assert_eq!(notes[0], Note { summary: "Alice".into(), body: "Budget &lt;2027&gt; &amp; co".into(), thread_id: Some("1".into()) });
        assert_eq!((notes[1].summary.as_str(), notes[1].body.as_str()), ("Nouveau message", "(sans objet)"));

        let many: Vec<_> = (0..5).map(|i| thread(&i.to_string(), "Bob", &format!("S{i}"), 1)).collect();
        let notes = plan(&many);
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].summary, "5 nouveaux fils");
        assert_eq!(notes[0].body, "Bob — S0\nBob — S1\nBob — S2\n… et 2 autre(s)");
        assert_eq!(notes[0].thread_id, None);
    }

    #[test]
    fn a_thread_is_notified_once_per_new_message() {
        assert_eq!(keep_unnotified(vec![thread("dedupe-a", "A", "S", 10)]).len(), 1);
        assert!(keep_unnotified(vec![thread("dedupe-a", "A", "S", 10)]).is_empty());
        assert_eq!(keep_unnotified(vec![thread("dedupe-a", "A", "S", 11)]).len(), 1);
    }
}
