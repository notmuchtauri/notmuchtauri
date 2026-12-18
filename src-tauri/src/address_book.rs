//! Address book for recipient autocomplete.
//!
//! Built from the recipients of the user's own sent mail (`notmuch address`, with a
//! count per address), cached in `$XDG_CACHE_HOME/notmuchtauri/addresses.json`
//! (owner-only) and refreshed in the background once a day. Lookups then run in
//! memory. Scanning the whole database on each keystroke is far too slow on large
//! mailboxes (over a minute for a two-letter prefix on 640k messages).

use serde::{Deserialize, Serialize};
use std::error::Error;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{OnceLock, RwLock};
use std::time::{Duration, SystemTime};

use crate::notmuch::AddressMatch;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub name: String,
    pub email: String,
    /// Number of sent messages addressed to this address.
    pub count: u64,
}

const MAX_AGE: Duration = Duration::from_secs(24 * 3600);

fn book() -> &'static RwLock<Option<Vec<Entry>>> {
    static BOOK: OnceLock<RwLock<Option<Vec<Entry>>>> = OnceLock::new();
    BOOK.get_or_init(|| RwLock::new(None))
}

pub fn cache_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
    Some(base.join("notmuchtauri").join("addresses.json"))
}

/// The user's own addresses, from notmuch's configuration.
pub(crate) fn own_addresses() -> Vec<String> {
    ["user.primary_email", "user.other_email"]
        .iter()
        .filter_map(|key| Command::new("notmuch").args(["config", "get", key]).output().ok())
        .filter(|o| o.status.success())
        .flat_map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .split(['\n', ';'])
                .map(|s| s.trim().to_lowercase())
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
        })
        .collect()
}

#[derive(Deserialize)]
struct NotmuchAddress {
    #[serde(default)]
    name: String,
    address: String,
    #[serde(default)]
    count: u64,
}

/// Scans the user's sent mail (about 20 s on 50k sent messages).
pub fn build() -> Result<Vec<Entry>, Box<dyn Error>> {
    let own = own_addresses();
    if own.is_empty() {
        return Err("notmuch user.primary_email is not set".into());
    }
    let query = own.iter().map(|a| format!("from:\"{a}\"")).collect::<Vec<_>>().join(" or ");
    let output = Command::new("notmuch")
        .args(["address", "--format=json", "--output=recipients", "--output=count", "--deduplicate=address"])
        .arg(&query)
        .output()?;
    if !output.status.success() {
        return Err(format!("notmuch address a échoué : {}", String::from_utf8_lossy(&output.stderr)).into());
    }
    let raw: Vec<NotmuchAddress> = serde_json::from_slice(&output.stdout)?;
    let mut entries: Vec<Entry> = raw
        .into_iter()
        .filter(|a| a.address.contains('@') && !own.contains(&a.address.to_lowercase()))
        .map(|a| Entry { name: a.name.trim().trim_matches('"').to_string(), email: a.address, count: a.count })
        .collect();
    entries.sort_by_key(|e| std::cmp::Reverse(e.count));
    Ok(entries)
}

fn load_cache() -> Option<(Vec<Entry>, SystemTime)> {
    let path = cache_path()?;
    let modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok()?;
    let entries = serde_json::from_str(&std::fs::read_to_string(&path).ok()?).ok()?;
    Some((entries, modified))
}

fn save_cache(entries: &[Entry]) -> Result<(), Box<dyn Error>> {
    let path = cache_path().ok_or("no cache directory")?;
    crate::config::write_private(&path, &serde_json::to_string(entries)?)
}

/// Loads the cache, then rebuilds it when missing or older than a day.
pub fn refresh_if_stale() {
    let fresh = match load_cache() {
        Some((entries, modified)) => {
            *book().write().unwrap_or_else(|e| e.into_inner()) = Some(entries);
            modified.elapsed().map(|age| age < MAX_AGE).unwrap_or(false)
        }
        None => false,
    };
    if fresh {
        return;
    }
    match build() {
        Ok(entries) => {
            if let Err(e) = save_cache(&entries) {
                eprintln!("address book: cannot write cache: {e}");
            }
            *book().write().unwrap_or_else(|e| e.into_inner()) = Some(entries);
        }
        Err(e) => eprintln!("address book: cannot build: {e}"),
    }
}

/// Background thread: load or build now, then check hourly.
pub fn start_background_refresh() {
    std::thread::spawn(|| loop {
        refresh_if_stale();
        std::thread::sleep(Duration::from_secs(3600));
    });
}

/// Lowercase and strip common Latin accents, so "helene" finds "Hélène".
pub(crate) fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars().flat_map(char::to_lowercase) {
        match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => out.push('a'),
            'ç' => out.push('c'),
            'è' | 'é' | 'ê' | 'ë' => out.push('e'),
            'ì' | 'í' | 'î' | 'ï' => out.push('i'),
            'ñ' => out.push('n'),
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' => out.push('o'),
            'ù' | 'ú' | 'û' | 'ü' => out.push('u'),
            'ý' | 'ÿ' => out.push('y'),
            'œ' => out.push_str("oe"),
            'æ' => out.push_str("ae"),
            _ => out.push(c),
        }
    }
    out
}

/// Matches on name or address: words starting with the query first, then
/// substring matches; within each group, most-written-to first.
pub fn search(entries: &[Entry], query: &str, limit: usize) -> Vec<AddressMatch> {
    let q = fold(query.trim());
    if q.is_empty() {
        return vec![];
    }
    let mut hits: Vec<(u8, &Entry)> = entries
        .iter()
        .filter_map(|e| {
            let hay = fold(&format!("{} {}", e.name, e.email));
            if !hay.contains(&q) {
                return None;
            }
            let word_start = hay.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(&q));
            Some((if word_start { 0 } else { 1 }, e))
        })
        .collect();
    hits.sort_by(|(ra, a), (rb, b)| ra.cmp(rb).then(b.count.cmp(&a.count)));
    hits.into_iter()
        .take(limit)
        .map(|(_, e)| AddressMatch { name: display_name(&e.name, &e.email), email: e.email.clone() })
        .collect()
}

/// The name to show for an address: the address itself when it has none
/// (mailing lists and role addresses often have no display name).
pub(crate) fn display_name(name: &str, email: &str) -> String {
    let name = name.trim();
    if name.is_empty() { email.to_string() } else { name.to_string() }
}

/// Searches the in-memory book; `None` until it has been loaded or built.
pub fn lookup(query: &str, limit: usize) -> Option<Vec<AddressMatch>> {
    book().read().unwrap_or_else(|e| e.into_inner()).as_ref().map(|entries| search(entries, query, limit))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, email: &str, count: u64) -> Entry {
        Entry { name: name.into(), email: email.into(), count }
    }

    #[test]
    fn search_ranks_word_prefix_then_frequency_and_ignores_accents() {
        let book = vec![
            entry("Anne Dumas", "anne@example.org", 3),
            entry("Hélène Martin", "helene.martin@example.org", 10),
            entry("Marc Lemartin", "marc@example.org", 50),
            entry("", "martine@example.org", 1),
        ];
        let emails = |q: &str| search(&book, q, 10).into_iter().map(|m| m.email).collect::<Vec<_>>();
        // "mar": every hit starts a word (Marc, Martin, martine): most written-to first.
        assert_eq!(emails("mar"), ["marc@example.org", "helene.martin@example.org", "martine@example.org"]);
        // "artin" starts no word: substring matches, still by frequency.
        assert_eq!(emails("artin"), ["marc@example.org", "helene.martin@example.org", "martine@example.org"]);
        assert_eq!(emails("HELENE"), ["helene.martin@example.org"]);
        assert_eq!(emails("hél"), ["helene.martin@example.org"]);
        assert!(emails("  ").is_empty());
        assert_eq!(search(&book, "a", 2).len(), 2);
    }

    #[test]
    fn search_shows_the_address_when_the_name_is_empty() {
        let book = vec![entry("", "resp-teams@example.org", 5), entry("  ", "list-x@example.org", 1)];
        let hits = search(&book, "resp", 10);
        assert_eq!(hits[0].name, "resp-teams@example.org");
        assert_eq!(search(&book, "list", 10)[0].name, "list-x@example.org");
        assert_eq!(display_name(" Anne ", "anne@example.org"), "Anne");
    }

    #[cfg(unix)]
    #[test]
    fn build_reads_sent_recipients_skips_own_addresses_and_caches_privately() {
        use crate::test_support::{fake_notmuch, isolated_home};
        let mut env = isolated_home("address-book");
        fake_notmuch(
            &mut env,
            r#"case "$1 $2" in
  "config get") [ "$3" = user.primary_email ] && echo me@example.org || echo "me@work.example.org" ;;
  "address --format=json") echo '[{"name":"Bob","address":"bob@example.org","count":2},{"name":"\"Alice A\"","address":"alice@example.org","count":7},{"name":"Me","address":"Me@Work.example.org","count":9}]' ;;
  *) exit 1 ;;
esac"#,
        );
        let entries = build().unwrap();
        assert_eq!(
            entries,
            vec![entry("Alice A", "alice@example.org", 7), entry("Bob", "bob@example.org", 2)]
        );

        save_cache(&entries).unwrap();
        let path = cache_path().unwrap();
        assert!(path.starts_with(&env.dir), "cache must stay in the isolated home");
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(load_cache().unwrap().0, entries);
    }
}
