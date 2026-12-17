//! One-line previews of threads for the message list: the start of the latest
//! message, without quoted text or signature. Cached per thread and version
//! (message count and date), so revisiting a folder does not run notmuch again.

use std::collections::HashMap;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::{llm, notmuch};

/// Longest preview sent to the list.
const MAX_CHARS: usize = 160;
/// Threads per call: the list asks for the rows it shows.
const MAX_THREADS: usize = 60;
/// notmuch processes run at once.
const WORKERS: usize = 6;
/// Entries kept before the cache is emptied.
const CACHE_LIMIT: usize = 5000;

static CACHE: Mutex<Option<HashMap<String, (String, String)>>> = Mutex::new(None);

#[derive(Debug, Deserialize)]
pub struct PreviewRequest {
    pub id: String,
    /// Changes when the thread changes (message count and latest date).
    pub version: String,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct Preview {
    pub id: String,
    pub text: String,
}

/// Start of a message body for the list: quoted lines, attribution lines
/// ("On … wrote:", "Le … a écrit :") and the signature are dropped.
pub fn preview_text(body: &str, max_chars: usize) -> String {
    let mut kept = Vec::new();
    for line in body.lines() {
        let trimmed = line.trim();
        if trimmed == "--" || line == "-- " || trimmed.starts_with("-----Original Message") {
            break;
        }
        if trimmed.starts_with('>') {
            continue;
        }
        let lower = trimmed.to_lowercase();
        if lower.ends_with("wrote:") || lower.ends_with("a écrit :") || lower.ends_with("a écrit:") {
            continue;
        }
        kept.push(trimmed);
    }
    llm::shorten(&kept.join(" "), max_chars)
}

fn latest(messages: &[notmuch::MessageDto]) -> Option<&notmuch::MessageDto> {
    let mut best: Option<&notmuch::MessageDto> = None;
    for m in messages {
        if best.is_none_or(|b| m.timestamp > b.timestamp) {
            best = Some(m);
        }
        if let Some(r) = latest(&m.replies) {
            if best.is_none_or(|b| r.timestamp > b.timestamp) {
                best = Some(r);
            }
        }
    }
    best
}

/// Preview of the latest message of `notmuch show --format=json` output.
pub fn preview_from_show(raw_json: &str) -> Option<String> {
    let threads = notmuch::parse_to_dtos(raw_json).ok()?;
    let roots: Vec<notmuch::MessageDto> = threads.into_iter().flat_map(|t| t.roots).collect();
    let m = latest(&roots)?;
    let text = m
        .text_body
        .clone()
        .filter(|t| !t.trim().is_empty())
        .or_else(|| m.html_body.as_deref().map(html_lines))
        .unwrap_or_default();
    Some(preview_text(&text, MAX_CHARS))
}

/// HTML to text, keeping block boundaries as line breaks so quotes and
/// signatures can still be recognised line by line.
fn html_lines(html: &str) -> String {
    let mut marked = String::with_capacity(html.len());
    let lower = html.to_lowercase();
    let mut last = 0;
    for (i, _) in lower.match_indices('<') {
        let tag = &lower[i + 1..];
        let block = ["br", "p", "/p", "div", "/div", "li", "tr", "blockquote", "/blockquote"]
            .iter()
            .any(|t| tag.starts_with(t) && tag[t.len()..].starts_with([' ', '>', '/']));
        if block {
            marked.push_str(&html[last..i]);
            marked.push('\u{1}');
            last = i;
        }
    }
    marked.push_str(&html[last..]);
    marked
        .split('\u{1}')
        .map(llm::html_to_text)
        .collect::<Vec<_>>()
        .join("\n")
}

fn show_thread(id: &str) -> Option<String> {
    let out = std::process::Command::new("notmuch")
        .args(["show", "--format=json", "--include-html", "--exclude=false"])
        .arg(format!("thread:{id}"))
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    preview_from_show(&String::from_utf8_lossy(&out.stdout))
}

/// Previews of the requested threads; unknown or invalid ids are skipped.
pub fn thread_previews(requests: Vec<PreviewRequest>) -> Vec<Preview> {
    let requests: Vec<PreviewRequest> = requests
        .into_iter()
        .filter(|r| !r.id.is_empty() && r.id.chars().all(|c| c.is_ascii_alphanumeric()))
        .take(MAX_THREADS)
        .collect();

    let mut found = Vec::new();
    let mut missing = Vec::new();
    {
        let guard = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        for r in requests {
            match guard.as_ref().and_then(|c| c.get(&r.id)) {
                Some((version, text)) if *version == r.version => {
                    found.push(Preview { id: r.id, text: text.clone() })
                }
                _ => missing.push(r),
            }
        }
    }

    let chunk = missing.len().div_ceil(WORKERS).max(1);
    let texts: Vec<Option<String>> = std::thread::scope(|s| {
        let handles: Vec<_> = missing
            .chunks(chunk)
            .map(|part| s.spawn(move || part.iter().map(|r| show_thread(&r.id)).collect::<Vec<_>>()))
            .collect();
        handles.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
    });
    let computed: Vec<(PreviewRequest, String)> =
        missing.into_iter().zip(texts).filter_map(|(r, t)| t.map(|t| (r, t))).collect();

    let mut guard = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let cache = guard.get_or_insert_with(HashMap::new);
    if cache.len() + computed.len() > CACHE_LIMIT {
        cache.clear();
    }
    for (r, text) in computed {
        cache.insert(r.id.clone(), (r.version, text.clone()));
        found.push(Preview { id: r.id, text });
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_drops_quotes_attribution_and_signature() {
        let body = "Merci pour le document.\n\nJe regarde demain.\n\nLe lun. 15 déc. 2026, Alice a écrit :\n> Voici le budget\n> Alice\n-- \nBob\nTél. 01 02";
        assert_eq!(preview_text(body, 160), "Merci pour le document. Je regarde demain.");
        assert_eq!(preview_text("On Mon, Bob wrote:\n> hi\nOk", 160), "Ok");
    }

    #[test]
    fn preview_is_shortened() {
        let body = "mot ".repeat(100);
        let p = preview_text(&body, 20);
        assert!(p.ends_with('…'));
        assert_eq!(p.chars().count(), 21);
    }

    #[test]
    fn html_preview_keeps_line_structure() {
        let html = "<html><head><style>p{color:red}</style></head><body><p>Bonjour&nbsp;Bob</p><div>Ça marche.</div><blockquote><div>&gt; ancien</div></blockquote><p>--</p><p>Alice</p></body></html>";
        let text = html_lines(html);
        assert_eq!(preview_text(&text, 160), "Bonjour Bob Ça marche.");
    }

    #[test]
    fn preview_takes_the_latest_message() {
        let json = r#"[[[
          {"id":"a@x","match":true,"excluded":false,"filename":[],"timestamp":100,"date_relative":"","tags":[],"duplicate":1,
           "body":[{"id":1,"content-type":"text/plain","content":"Premier message"}],
           "headers":{"Subject":"S","From":"A","To":"B","Date":"d"}},
          [[{"id":"b@x","match":true,"excluded":false,"filename":[],"timestamp":200,"date_relative":"","tags":[],"duplicate":1,
             "body":[{"id":1,"content-type":"text/plain","content":"Réponse récente\n> Premier message"}],
             "headers":{"Subject":"Re: S","From":"B","To":"A","Date":"d"}}, []]]
        ]]]"#;
        assert_eq!(preview_from_show(json).as_deref(), Some("Réponse récente"));
    }

    #[cfg(unix)]
    #[test]
    fn previews_are_cached_by_version_and_skip_bad_ids() {
        use crate::test_support::{fake_notmuch, isolated_home};
        let mut env = isolated_home("previews");
        let calls = env.dir.join("calls");
        fake_notmuch(
            &mut env,
            &format!(
                r#"echo "$@" >> '{}'
echo '[[[{{"id":"m@x","match":true,"excluded":false,"filename":[],"timestamp":1,"date_relative":"","tags":[],"duplicate":1,"body":[{{"id":1,"content-type":"text/plain","content":"Texte du fil"}}],"headers":{{"Subject":"S","From":"A","To":"B","Date":"d"}}}}, []]]]'"#,
                calls.display()
            ),
        );
        let ask = |v: &str| {
            thread_previews(vec![
                PreviewRequest { id: "00000000000abc01".into(), version: v.into() },
                PreviewRequest { id: "bad id; rm".into(), version: v.into() },
            ])
        };
        assert_eq!(ask("1-1"), vec![Preview { id: "00000000000abc01".into(), text: "Texte du fil".into() }]);
        assert_eq!(ask("1-1").len(), 1);
        let count = || std::fs::read_to_string(&calls).unwrap().lines().count();
        assert_eq!(count(), 1, "second call served from the cache");
        ask("2-5");
        assert_eq!(count(), 2, "new version runs notmuch again");
    }
}
