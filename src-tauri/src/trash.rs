//! Corbeille : les messages étiquetés `deleted`. La vider les efface
//! définitivement : fichiers supprimés (seulement sous la racine du courrier),
//! puis `notmuch new` pour les retirer de la base. mbsync propage ensuite la
//! suppression au serveur.

use std::path::{Path, PathBuf};
use std::process::Command;

pub const TRASH_QUERY: &str = "tag:deleted";

#[derive(serde::Serialize, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EmptyReport {
    pub messages: u32,
    pub files: u32,
    /// Fichiers non supprimés, ou base pas encore mise à jour.
    pub errors: Vec<String>,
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

/// Nombre de messages dans la corbeille.
pub fn count() -> Result<u32, String> {
    let out = notmuch(&["count", "--exclude=false", "--", TRASH_QUERY])?;
    Ok(String::from_utf8_lossy(&out).trim().parse().unwrap_or(0))
}

/// Racine du courrier (`database.mail_root`, sinon `database.path`).
fn mail_root() -> Result<PathBuf, String> {
    for key in ["database.mail_root", "database.path"] {
        if let Ok(out) = notmuch(&["config", "get", key]) {
            let path = String::from_utf8_lossy(&out).trim().to_string();
            if !path.is_empty() {
                return std::fs::canonicalize(&path).map_err(|e| format!("Racine du courrier {path} : {e}"));
            }
        }
    }
    Err("Racine du courrier inconnue (notmuch config get database.mail_root).".into())
}

/// Supprime un fichier de message, seulement s'il est sous `root`.
fn remove_under(root: &Path, file: &str) -> Result<bool, String> {
    let path = match std::fs::canonicalize(file) {
        Ok(p) => p,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(format!("{file} : {e}")),
    };
    if !path.starts_with(root) || !path.is_file() {
        return Err(format!("{file} : hors de la racine du courrier, non supprimé"));
    }
    std::fs::remove_file(&path).map_err(|e| format!("{file} : {e}"))?;
    Ok(true)
}

/// `notmuch new`, sérialisé avec la synchronisation (`sem --id notmuch`) quand
/// GNU parallel est là.
fn reindex() -> Result<(), String> {
    // En test, jamais le vrai `sem` (il partagerait la file de la vraie synchronisation).
    let has_sem = !cfg!(test) && Command::new("sh").args(["-c", "command -v sem"]).output().map(|o| o.status.success()).unwrap_or(false);
    let out = if has_sem {
        Command::new("sem").args(["--fg", "-j", "1", "--id", "notmuch", "notmuch new --quiet"]).output()
    } else {
        Command::new("notmuch").args(["new", "--quiet"]).output()
    }
    .map_err(|e| format!("notmuch new : {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!("notmuch new a échoué : {}", String::from_utf8_lossy(&out.stderr).trim()))
    }
}

/// Vide la corbeille : efface les fichiers de tous les messages `deleted`.
pub fn empty() -> Result<EmptyReport, String> {
    let root = mail_root()?;
    let mut report = EmptyReport { messages: count()?, ..Default::default() };
    if report.messages == 0 {
        return Ok(report);
    }
    let out = notmuch(&["search", "--exclude=false", "--output=files", "--", TRASH_QUERY])?;
    for file in String::from_utf8_lossy(&out).lines().map(str::trim).filter(|l| !l.is_empty()) {
        match remove_under(&root, file) {
            Ok(true) => report.files += 1,
            Ok(false) => {}
            Err(e) => report.errors.push(e),
        }
    }
    if let Err(e) = reindex() {
        report.errors.push(format!("{e} (la base sera mise à jour à la prochaine synchronisation)"));
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{fake_notmuch, isolated_home};

    #[test]
    fn empty_deletes_only_files_under_the_mail_root_then_reindexes() {
        let mut env = isolated_home("trash-empty");
        let root = env.dir.join("mail");
        std::fs::create_dir_all(root.join("Trash/cur")).unwrap();
        let a = root.join("Trash/cur/a:2,ST");
        let b = root.join("INBOX-b:2,T");
        let outside = env.dir.join("ailleurs.eml");
        for f in [&a, &b, &outside] {
            std::fs::write(f, "x").unwrap();
        }
        let gone = root.join("deja-parti");
        let log = env.dir.join("notmuch.log");
        let script = format!(
            r#"echo "$@" >> '{log}'
case "$1" in
  config) echo '{root}' ;;
  count) echo 3 ;;
  search) printf '%s\n' '{a}' '{b}' '{outside}' '{gone}' '{root}/../ailleurs.eml' ;;
esac"#,
            log = log.display(),
            root = root.display(),
            a = a.display(),
            b = b.display(),
            outside = outside.display(),
            gone = gone.display(),
        );
        fake_notmuch(&mut env, &script);

        assert_eq!(count().unwrap(), 3);
        let r = empty().unwrap();
        assert_eq!((r.messages, r.files), (3, 2), "{r:?}");
        assert!(!a.exists() && !b.exists());
        assert!(outside.exists(), "fichier hors de la racine supprimé");
        assert_eq!(r.errors.iter().filter(|e| e.contains("hors de la racine")).count(), 2, "{r:?}");
        let calls = std::fs::read_to_string(&log).unwrap();
        assert!(calls.contains("search --exclude=false --output=files -- tag:deleted"), "{calls}");
        assert!(calls.lines().last().unwrap().starts_with("new"), "{calls}");
    }
}
