//! Mailing lists tagged `lists/<list-id>` (afew's ListMailsFilter): unread counts,
//! marking a whole list as read, and unsubscribing through `List-Unsubscribe`.

use serde::Serialize;
use std::process::Command;

const PREFIX: &str = "lists/";

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MailingList {
    pub tag: String,
    /// The list id, without the `lists/` prefix.
    pub name: String,
    pub unread: u64,
    pub total: u64,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Mailto {
    pub to: String,
    pub subject: String,
    pub body: String,
}

/// How a list can be left, read from its latest message.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnsubscribeInfo {
    /// HTTPS URL accepting an RFC 8058 one-click POST.
    pub one_click: Option<String>,
    pub mailto: Option<Mailto>,
    /// Web page to open in the browser (http or https, no one-click).
    pub web: Option<String>,
}

/// A `lists/…` tag safe to put between quotes in a notmuch query.
pub fn validate_tag(tag: &str) -> Result<&str, String> {
    let ok = tag.starts_with(PREFIX)
        && tag.len() > PREFIX.len()
        && tag.len() <= 200
        && !tag.chars().any(|c| c == '"' || c.is_control());
    if ok { Ok(tag) } else { Err(format!("Tag de liste invalide : {tag}")) }
}

/// Adds or removes `tag` from the favorites (kept sorted, without duplicates).
pub fn set_favorite(favorites: &mut Vec<String>, tag: &str, favorite: bool) -> Result<(), String> {
    let tag = validate_tag(tag)?;
    favorites.retain(|t| t != tag);
    if favorite {
        favorites.push(tag.to_string());
        favorites.sort();
    }
    Ok(())
}

fn tag_query(tag: &str) -> String {
    format!("tag:\"{tag}\"")
}

/// `lists/…` tags among the output of `notmuch search --output=tags '*'`.
pub fn list_tags(all_tags: &str) -> Vec<String> {
    all_tags
        .lines()
        .map(str::trim)
        .filter(|t| validate_tag(t).is_ok())
        .map(str::to_string)
        .collect()
}

/// Input of `notmuch count --batch`: per tag, its unread then its total.
pub fn count_batch_input(tags: &[String]) -> String {
    tags.iter()
        .map(|t| format!("{} and tag:unread\n{}\n", tag_query(t), tag_query(t)))
        .collect()
}

/// Pairs the batch counts with their tags, most unread first, then by name.
pub fn build_lists(tags: &[String], counts: &str) -> Result<Vec<MailingList>, String> {
    let numbers: Vec<u64> = counts
        .lines()
        .map(|l| l.trim().parse::<u64>().map_err(|_| format!("Compte notmuch illisible : {l}")))
        .collect::<Result<_, _>>()?;
    if numbers.len() != tags.len() * 2 {
        return Err(format!("notmuch count a renvoyé {} valeurs pour {} listes.", numbers.len(), tags.len()));
    }
    let mut lists: Vec<MailingList> = tags
        .iter()
        .zip(numbers.chunks(2))
        .map(|(tag, n)| MailingList {
            tag: tag.clone(),
            name: tag[PREFIX.len()..].to_string(),
            unread: n[0],
            total: n[1],
        })
        .collect();
    lists.sort_by(|a, b| b.unread.cmp(&a.unread).then_with(|| a.name.cmp(&b.name)));
    Ok(lists)
}

fn notmuch(args: &[&str], stdin: Option<&str>) -> Result<String, String> {
    use std::io::Write;
    let mut child = Command::new("notmuch")
        .args(args)
        .stdin(if stdin.is_some() { std::process::Stdio::piped() } else { std::process::Stdio::null() })
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("Impossible de lancer notmuch : {e}"))?;
    if let Some(input) = stdin {
        // Written from a thread: notmuch may fill stdout before reading all its input.
        let mut pipe = child.stdin.take().expect("piped stdin");
        let input = input.to_string();
        std::thread::spawn(move || {
            let _ = pipe.write_all(input.as_bytes());
        });
    }
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(format!("notmuch {} : {}", args[0], String::from_utf8_lossy(&output.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Every list with its unread and total counts (two notmuch calls, ~0.1 s for 2,000 lists).
pub fn mailing_lists() -> Result<Vec<MailingList>, String> {
    let tags = list_tags(&notmuch(&["search", "--output=tags", "*"], None)?);
    if tags.is_empty() {
        return Ok(Vec::new());
    }
    let counts = notmuch(&["count", "--batch"], Some(&count_batch_input(&tags)))?;
    build_lists(&tags, &counts)
}

/// Removes `unread` from every message of the list; returns how many were unread.
pub fn mark_list_read(tag: &str) -> Result<u64, String> {
    let query = format!("{} and tag:unread", tag_query(validate_tag(tag)?));
    let count = notmuch(&["count", &query], None)?.trim().parse::<u64>().unwrap_or(0);
    if count > 0 {
        notmuch(&["tag", "-unread", "--", &query], None)?;
    }
    Ok(count)
}

/// Header block of a raw message, with folded lines joined.
pub fn header_block(raw: &str) -> String {
    let raw = raw.replace("\r\n", "\n");
    let head = raw.split("\n\n").next().unwrap_or("");
    let mut out = String::with_capacity(head.len());
    for line in head.lines() {
        if line.starts_with([' ', '\t']) {
            out.push(' ');
            out.push_str(line.trim());
        } else {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(line);
        }
    }
    out
}

fn header<'a>(headers: &'a str, name: &str) -> Option<&'a str> {
    headers.lines().find_map(|l| {
        let (key, value) = l.split_once(':')?;
        key.trim().eq_ignore_ascii_case(name).then(|| value.trim())
    })
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && bytes[i + 1].is_ascii_hexdigit()
            && bytes[i + 2].is_ascii_hexdigit()
        {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("00");
            out.push(u8::from_str_radix(hex, 16).unwrap_or(0));
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `mailto:a@b?subject=x&body=y` (RFC 6068).
pub fn parse_mailto(uri: &str) -> Option<Mailto> {
    let rest = uri.strip_prefix("mailto:").or_else(|| uri.strip_prefix("MAILTO:"))?;
    let (to, query) = rest.split_once('?').unwrap_or((rest, ""));
    let to = percent_decode(to).trim().to_string();
    if !to.contains('@') || to.chars().any(|c| c.is_whitespace() || c == '<' || c == '>') {
        return None;
    }
    let mut mailto = Mailto { to, ..Default::default() };
    for pair in query.split('&') {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        match key.to_ascii_lowercase().as_str() {
            "subject" => mailto.subject = percent_decode(value),
            "body" => mailto.body = percent_decode(value),
            _ => {}
        }
    }
    Some(mailto)
}

/// Reads `List-Unsubscribe` (and `List-Unsubscribe-Post`) from a header block.
pub fn parse_unsubscribe(headers: &str) -> UnsubscribeInfo {
    let mut info = UnsubscribeInfo::default();
    let Some(value) = header(headers, "List-Unsubscribe") else { return info };
    let one_click_allowed = header(headers, "List-Unsubscribe-Post")
        .is_some_and(|v| v.replace(' ', "").eq_ignore_ascii_case("List-Unsubscribe=One-Click"));
    for uri in value.split('<').filter_map(|part| part.split_once('>').map(|(u, _)| u.trim())) {
        let lower = uri.to_ascii_lowercase();
        if lower.starts_with("mailto:") {
            if info.mailto.is_none() {
                info.mailto = parse_mailto(uri);
            }
        } else if lower.starts_with("https://") {
            if one_click_allowed && info.one_click.is_none() {
                info.one_click = Some(uri.to_string());
            } else if info.web.is_none() {
                info.web = Some(uri.to_string());
            }
        } else if lower.starts_with("http://") && info.web.is_none() {
            info.web = Some(uri.to_string());
        }
    }
    info
}

/// Unsubscribe options from the latest message of the list.
pub fn unsubscribe_info(tag: &str) -> Result<UnsubscribeInfo, String> {
    let query = tag_query(validate_tag(tag)?);
    let id = notmuch(&["search", "--output=messages", "--sort=newest-first", "--limit=1", &query], None)?;
    let id = id.trim();
    if id.is_empty() {
        return Err("Aucun message dans cette liste.".to_string());
    }
    let raw = notmuch(&["show", "--format=raw", id], None)?;
    Ok(parse_unsubscribe(&header_block(&raw)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_are_paired_with_counts_and_sorted() {
        let tags = list_tags("inbox\nlists\nlists/b.example.org\nlists/a.example.org\nlists/bad\"tag\nunread\n");
        assert_eq!(tags, ["lists/b.example.org", "lists/a.example.org"]);
        assert_eq!(
            count_batch_input(&tags),
            "tag:\"lists/b.example.org\" and tag:unread\ntag:\"lists/b.example.org\"\ntag:\"lists/a.example.org\" and tag:unread\ntag:\"lists/a.example.org\"\n"
        );
        let lists = build_lists(&tags, "0\n10\n3\n7\n").unwrap();
        assert_eq!(lists[0], MailingList { tag: "lists/a.example.org".into(), name: "a.example.org".into(), unread: 3, total: 7 });
        assert_eq!(lists[1].unread, 0);
        assert!(build_lists(&tags, "1\n2\n").is_err());
        assert!(validate_tag("inbox").is_err() && validate_tag("lists/").is_err());
    }

    #[test]
    fn unsubscribe_headers_are_read() {
        let raw = "From: a@b\r\nList-Unsubscribe: <mailto:sympa@lists.example.org?subject=unsubscribe%20team>,\r\n <https://lists.example.org/u?t=1>\r\nList-Unsubscribe-Post: List-Unsubscribe=One-Click\r\nSubject: x\r\n\r\nList-Unsubscribe: <https://body.example.org>\r\n";
        let info = parse_unsubscribe(&header_block(raw));
        assert_eq!(info.one_click.as_deref(), Some("https://lists.example.org/u?t=1"));
        assert_eq!(info.mailto, Some(Mailto { to: "sympa@lists.example.org".into(), subject: "unsubscribe team".into(), body: String::new() }));
        assert_eq!(info.web, None);

        // No Post header: the https link is only a web page; http never becomes one-click.
        let info = parse_unsubscribe("list-unsubscribe: <http://x.example.org/u>, <https://y.example.org/u>");
        assert_eq!((info.one_click, info.web.as_deref()), (None, Some("http://x.example.org/u")));

        assert_eq!(parse_unsubscribe("Subject: none"), UnsubscribeInfo::default());
        assert_eq!(parse_mailto("mailto:not an address"), None);
        assert_eq!(parse_mailto("mailto:a@b?body=x%"), Some(Mailto { to: "a@b".into(), subject: String::new(), body: "x%".into() }));
    }

    #[test]
    fn mailing_lists_and_mark_read_use_notmuch() {
        let mut env = crate::test_support::isolated_home("mailing-lists");
        let log = env.dir.join("calls.log");
        crate::test_support::fake_notmuch(&mut env, &format!(r#"echo "$@" >> '{log}'
case "$1" in
  search) printf 'inbox\nlists/a.example.org\nlists/b.example.org\n' ;;
  count) if [ "$2" = "--batch" ]; then cat > /dev/null; printf '2\n5\n9\n9\n'; else echo 4; fi ;;
  tag) ;;
esac"#, log = log.display()));
        let lists = mailing_lists().unwrap();
        assert_eq!(lists.iter().map(|l| (l.name.as_str(), l.unread)).collect::<Vec<_>>(), [("b.example.org", 9), ("a.example.org", 2)]);
        assert_eq!(mark_list_read("lists/a.example.org").unwrap(), 4);
        assert!(mark_list_read("inbox").is_err());
        let calls = std::fs::read_to_string(&log).unwrap();
        assert!(calls.contains("tag -unread -- tag:\"lists/a.example.org\" and tag:unread"), "{calls}");
    }
}
