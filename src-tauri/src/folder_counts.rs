//! Unread message counts per maildir folder, for the folder tree. One
//! `notmuch count --batch` process answers every folder at once.

use std::io::Write;
use std::process::{Command, Stdio};

/// Folders counted per call.
const MAX_FOLDERS: usize = 5000;

/// A folder path relative to the notmuch root, usable inside `folder:"…"`.
fn valid_folder(path: &str) -> bool {
    path.len() <= 1024
        && !path.starts_with('/')
        && !path.split('/').any(|part| part == "..")
        && !path.chars().any(|c| c == '"' || c.is_control())
}

/// Unread counts for `folders` (relative to the notmuch root), in the same
/// order. `None` for a path that cannot be queried safely.
pub fn folder_unread_counts(folders: &[String]) -> Result<Vec<Option<u64>>, String> {
    if folders.len() > MAX_FOLDERS {
        return Err(format!("Trop de dossiers ({}, maximum {MAX_FOLDERS})", folders.len()));
    }
    let queried: Vec<usize> = (0..folders.len()).filter(|&i| valid_folder(&folders[i])).collect();
    let mut counts = vec![None; folders.len()];
    if queried.is_empty() {
        return Ok(counts);
    }
    let input: String = queried
        .iter()
        .map(|&i| format!("folder:\"{}\" and tag:unread\n", folders[i]))
        .collect();

    let mut child = Command::new("notmuch")
        .args(["count", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Impossible de lancer notmuch count : {e}"))?;
    let mut stdin = child.stdin.take().ok_or("Impossible d'écrire vers notmuch count")?;
    // Écrit dans un fil à part : notmuch peut remplir sa sortie avant d'avoir tout lu.
    let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    // Le statut d'abord : un notmuch qui échoue meurt souvent sans lire tout son
    // stdin, et l'écriture prend alors un « broken pipe » qui masquerait la vraie
    // erreur dans le fil d'écriture.
    if !output.status.success() {
        return Err(format!(
            "notmuch count a échoué : {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    writer
        .join()
        .map_err(|_| "Écriture vers notmuch count interrompue".to_string())?
        .map_err(|e| format!("Écriture vers notmuch count impossible : {e}"))?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let lines: Vec<&str> = stdout.lines().collect();
    if lines.len() != queried.len() {
        return Err("Réponse de notmuch count incomplète".into());
    }
    for (&i, line) in queried.iter().zip(lines) {
        counts[i] = Some(line.trim().parse().map_err(|_| "Résultat de notmuch count illisible")?);
    }
    Ok(counts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{fake_notmuch, isolated_home};

    #[test]
    fn rejects_unsafe_paths() {
        assert!(valid_folder("acc/INBOX"));
        assert!(valid_folder(""));
        assert!(!valid_folder("/etc"));
        assert!(!valid_folder("acc/../x"));
        assert!(!valid_folder("a\" or tag:x"));
        assert!(!valid_folder("a\nb"));
    }

    #[test]
    fn counts_in_order_and_skips_unsafe_paths() {
        let mut env = isolated_home("folder-counts");
        // Échoue si l'appel n'est pas « count --batch » ; garde les requêtes reçues.
        fake_notmuch(
            &mut env,
            r#"[ "$1 $2" = "count --batch" ] || exit 2
while IFS= read -r q; do
  printf '%s\n' "$q" >> "$HOME/queries"
  case "$q" in *Projets*) echo 3 ;; *) echo 0 ;; esac
done"#,
        );
        let folders = vec!["acc/INBOX".to_string(), "bad\"".to_string(), "acc/INBOX/Projets".to_string()];
        let counts = folder_unread_counts(&folders).unwrap();
        assert_eq!(counts, vec![Some(0), None, Some(3)]);
        let queries = std::fs::read_to_string(env.dir.join("queries")).unwrap();
        assert_eq!(
            queries,
            "folder:\"acc/INBOX\" and tag:unread\nfolder:\"acc/INBOX/Projets\" and tag:unread\n"
        );
    }

    #[test]
    fn reports_notmuch_failure() {
        let mut env = isolated_home("folder-counts-fail");
        fake_notmuch(&mut env, "echo 'database locked' >&2; exit 1");
        let err = folder_unread_counts(&["acc/INBOX".to_string()]).unwrap_err();
        assert!(err.contains("database locked"), "{err}");
    }

    #[test]
    fn no_process_for_only_unsafe_paths() {
        let mut env = isolated_home("folder-counts-none");
        fake_notmuch(&mut env, "exit 1");
        assert_eq!(folder_unread_counts(&["/abs".to_string()]).unwrap(), vec![None]);
    }
}
