//! Tagging rules: "notmuch query → tags to add / remove", applied to the messages
//! a sync just indexed, or on demand to the whole database.

use serde::{Deserialize, Serialize};
use std::process::Command;
use std::time::Duration;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct TagRule {
    #[serde(default)]
    pub name: String,
    pub query: String,
    #[serde(default)]
    pub add: Vec<String>,
    #[serde(default)]
    pub remove: Vec<String>,
    #[serde(default = "enabled_by_default")]
    pub enabled: bool,
}

fn enabled_by_default() -> bool {
    true
}

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RulePreview {
    /// Messages matching the query.
    pub matching: u64,
    /// Of those, messages whose tags would change.
    pub to_change: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RuleOutcome {
    pub name: String,
    pub result: Result<u64, String>,
}

pub fn validate_tag(tag: &str) -> Result<(), String> {
    let ok = !tag.is_empty()
        && tag.len() <= 100
        && !tag.starts_with(['+', '-'])
        && !tag.chars().any(|c| c.is_whitespace() || c.is_control() || c == '"' || c == '(' || c == ')');
    if ok { Ok(()) } else { Err(format!("Tag invalide : « {tag} »")) }
}

fn label(rule: &TagRule) -> String {
    if rule.name.trim().is_empty() { rule.query.trim().to_string() } else { rule.name.trim().to_string() }
}

pub fn validate(rule: &TagRule) -> Result<(), String> {
    let query = rule.query.trim();
    let name = label(rule);
    if query.is_empty() {
        return Err(format!("Règle « {name} » : la requête est vide."));
    }
    if query.len() > 1000 || query.chars().any(char::is_control) {
        return Err(format!("Règle « {name} » : requête trop longue ou sur plusieurs lignes."));
    }
    if rule.add.is_empty() && rule.remove.is_empty() {
        return Err(format!("Règle « {name} » : aucun tag à ajouter ni à retirer."));
    }
    for tag in rule.add.iter().chain(&rule.remove) {
        validate_tag(tag).map_err(|e| format!("Règle « {name} » : {e}"))?;
    }
    if let Some(tag) = rule.add.iter().find(|t| rule.remove.contains(t)) {
        return Err(format!("Règle « {name} » : « {tag} » est à la fois ajouté et retiré."));
    }
    Ok(())
}

/// `+a -b` arguments for `notmuch tag`.
pub fn tag_args(rule: &TagRule) -> Vec<String> {
    rule.add.iter().map(|t| format!("+{t}")).chain(rule.remove.iter().map(|t| format!("-{t}"))).collect()
}

/// The rule's query, limited to messages changed since `since` (a notmuch revision).
pub fn scoped_query(rule: &TagRule, since: Option<u64>) -> String {
    match since {
        Some(rev) => format!("({}) and lastmod:{rev}..", rule.query.trim()),
        None => format!("({})", rule.query.trim()),
    }
}

/// Messages of `scope` whose tags the rule would change.
pub fn needs_change_query(rule: &TagRule, scope: &str) -> String {
    let missing = rule
        .add
        .iter()
        .map(|t| format!("not tag:\"{t}\""))
        .chain(rule.remove.iter().map(|t| format!("tag:\"{t}\"")))
        .collect::<Vec<_>>()
        .join(" or ");
    format!("{scope} and ({missing})")
}

/// Third field of `notmuch count --lastmod`: `count<TAB>uuid<TAB>revision`.
pub fn parse_revision(output: &str) -> Option<u64> {
    output.trim().split('\t').nth(2)?.trim().parse().ok()
}

fn notmuch(args: &[&str]) -> Result<String, String> {
    // A sync of another account may hold the write lock for a moment: retry.
    let mut last_error = String::new();
    for attempt in 0..4 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_secs(2));
        }
        let output = Command::new("notmuch").args(args).output().map_err(|e| format!("Impossible de lancer notmuch : {e}"))?;
        if output.status.success() {
            return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
        }
        last_error = String::from_utf8_lossy(&output.stderr).trim().to_string();
        if !last_error.to_lowercase().contains("lock") {
            break;
        }
    }
    Err(format!("notmuch {} : {last_error}", args[0]))
}

fn count(query: &str) -> Result<u64, String> {
    notmuch(&["count", "--", query])?.trim().parse().map_err(|_| "Réponse de notmuch count illisible.".to_string())
}

/// Current database revision, to scope rules to what a sync indexes next.
pub fn current_revision() -> Result<u64, String> {
    parse_revision(&notmuch(&["count", "--lastmod", "*"])?).ok_or_else(|| "Révision notmuch illisible.".to_string())
}

pub fn preview(rule: &TagRule) -> Result<RulePreview, String> {
    validate(rule)?;
    let scope = scoped_query(rule, None);
    Ok(RulePreview { matching: count(&scope)?, to_change: count(&needs_change_query(rule, &scope))? })
}

pub const MUTED_TAG: &str = "muted";

/// Built-in rule run after the user's: new messages of a muted thread are muted
/// too and leave the inbox.
pub fn mute_rule() -> TagRule {
    TagRule {
        name: "Fils en sourdine".to_string(),
        query: format!("thread:{{tag:{MUTED_TAG}}}"),
        add: vec![MUTED_TAG.to_string()],
        remove: vec!["inbox".to_string()],
        enabled: true,
    }
}

/// `thread:a or thread:b`, for notmuch thread ids (hexadecimal) only.
pub fn threads_query(thread_ids: &[String]) -> Result<String, String> {
    if thread_ids.is_empty() {
        return Err("Aucun fil sélectionné.".to_string());
    }
    if let Some(bad) = thread_ids.iter().find(|id| id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric())) {
        return Err(format!("Identifiant de fil invalide : {bad}"));
    }
    Ok(thread_ids.iter().map(|id| format!("thread:{id}")).collect::<Vec<_>>().join(" or "))
}

/// Mutes (`+muted -inbox`) or unmutes (`-muted`, the thread stays out of the inbox) threads.
pub fn set_muted(thread_ids: &[String], muted: bool) -> Result<(), String> {
    let query = threads_query(thread_ids)?;
    let mut args = vec!["tag"];
    if muted {
        args.extend(["+muted", "-inbox"]);
    } else {
        args.push("-muted");
    }
    args.extend(["--", &query]);
    notmuch(&args).map(|_| ())
}

/// Applies one rule; returns how many messages changed.
pub fn apply(rule: &TagRule, since: Option<u64>) -> Result<u64, String> {
    validate(rule)?;
    let scope = needs_change_query(rule, &scoped_query(rule, since));
    let changed = count(&scope)?;
    if changed > 0 {
        let mut args: Vec<String> = vec!["tag".into()];
        args.extend(tag_args(rule));
        args.push("--".into());
        args.push(scope);
        notmuch(&args.iter().map(String::as_str).collect::<Vec<_>>())?;
    }
    Ok(changed)
}

/// Enabled rules, in order, on the messages changed since `since`.
pub fn apply_all(rules: &[TagRule], since: Option<u64>) -> Vec<RuleOutcome> {
    rules
        .iter()
        .filter(|r| r.enabled)
        .map(|r| RuleOutcome { name: label(r), result: apply(r, since) })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(query: &str, add: &[&str], remove: &[&str]) -> TagRule {
        TagRule {
            name: String::new(),
            query: query.into(),
            add: add.iter().map(|s| s.to_string()).collect(),
            remove: remove.iter().map(|s| s.to_string()).collect(),
            enabled: true,
        }
    }

    #[test]
    fn rules_are_validated() {
        assert!(validate(&rule("from:a@b", &["projet"], &["inbox"])).is_ok());
        assert!(validate(&rule("  ", &["x"], &[])).unwrap_err().contains("vide"));
        assert!(validate(&rule("a\nb", &["x"], &[])).is_err());
        assert!(validate(&rule("from:a", &[], &[])).unwrap_err().contains("aucun tag"));
        for bad in ["", "+x", "-x", "a b", "a\"b", "a)"] {
            assert!(validate(&rule("from:a", &[bad], &[])).is_err(), "{bad:?}");
        }
        assert!(validate(&rule("from:a", &["x"], &["x"])).unwrap_err().contains("à la fois"));
        let json: TagRule = serde_json::from_str(r#"{"query":"from:a","add":["x"]}"#).unwrap();
        assert!(json.enabled && json.remove.is_empty());
    }

    #[test]
    fn queries_only_touch_messages_that_change() {
        let r = rule("from:a@b or to:list", &["projet"], &["inbox", "unread"]);
        assert_eq!(tag_args(&r), ["+projet", "-inbox", "-unread"]);
        let scope = scoped_query(&r, Some(42));
        assert_eq!(scope, "(from:a@b or to:list) and lastmod:42..");
        assert_eq!(
            needs_change_query(&r, &scope),
            "(from:a@b or to:list) and lastmod:42.. and (not tag:\"projet\" or tag:\"inbox\" or tag:\"unread\")"
        );
        assert_eq!(scoped_query(&r, None), "(from:a@b or to:list)");
        assert_eq!(parse_revision("640860\t17213987-42f5\t4625424\n"), Some(4625424));
        assert_eq!(parse_revision("640860\n"), None);
    }

    #[test]
    fn mute_rule_and_thread_queries() {
        let rule = mute_rule();
        assert!(validate(&rule).is_ok());
        assert_eq!(
            needs_change_query(&rule, &scoped_query(&rule, Some(5))),
            "(thread:{tag:muted}) and lastmod:5.. and (not tag:\"muted\" or tag:\"inbox\")"
        );
        assert_eq!(threads_query(&["00ab".into(), "00cd".into()]).unwrap(), "thread:00ab or thread:00cd");
        assert!(threads_query(&[]).is_err());
        assert!(threads_query(&["a or tag:x".into()]).is_err());
    }

    #[test]
    fn apply_tags_only_the_scoped_messages() {
        let mut env = crate::test_support::isolated_home("rules");
        let log = env.dir.join("calls.log");
        crate::test_support::fake_notmuch(&mut env, &format!(r#"printf '%s|' "$@" >> '{log}'; echo >> '{log}'
case "$1" in
  count) case "$2" in --lastmod) printf '10\tuuid\t77\n' ;; *) echo 3 ;; esac ;;
  tag) ;;
esac"#, log = log.display()));
        assert_eq!(current_revision().unwrap(), 77);
        let mut disabled = rule("from:z", &["z"], &[]);
        disabled.enabled = false;
        let outcomes = apply_all(&[rule("from:a", &["projet"], &["inbox"]), disabled], Some(77));
        assert_eq!(outcomes, [RuleOutcome { name: "from:a".into(), result: Ok(3) }]);
        let calls = std::fs::read_to_string(&log).unwrap();
        assert!(calls.contains("tag|+projet|-inbox|--|(from:a) and lastmod:77.. and (not tag:\"projet\" or tag:\"inbox\")|"), "{calls}");
        assert!(!calls.contains("from:z"));
    }
}
