//! Mots de passe obtenus par une commande (comme `PassCmd` de mbsync), par
//! exemple `gpg2 -q --for-your-eyes-only --no-tty -d ~/mail/compte.gpg`.
//!
//! La commande est lancée par `sh -c` (pour `~` et les variables), sans entrée
//! standard ; le mot de passe est la première ligne de sa sortie. Il est gardé
//! en mémoire pour la session, et oublié quand le serveur le refuse.
//! Le mot de passe n'apparaît jamais dans les messages d'erreur ni les journaux.

use std::collections::HashMap;
use std::process::Stdio;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

/// Le temps de déverrouiller la clé dans la fenêtre de gpg-agent.
const TIMEOUT: Duration = Duration::from_secs(120);

fn cache() -> &'static Mutex<HashMap<String, String>> {
    static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Commande renseignée, ou None.
pub fn command_of(command: Option<&str>) -> Option<&str> {
    command.map(str::trim).filter(|c| !c.is_empty())
}

async fn run(command: &str, timeout: Duration) -> Result<String, String> {
    let child = tokio::process::Command::new("sh")
        .arg("-c")
        .arg(command)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("Commande du mot de passe impossible à lancer : {e}"))?;
    let output = tokio::time::timeout(timeout, child.wait_with_output())
        .await
        .map_err(|_| format!("La commande du mot de passe n'a pas répondu en {} s.", timeout.as_secs()))?
        .map_err(|e| format!("Commande du mot de passe : {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let detail: String = stderr.trim().chars().take(300).collect();
        let code = output.status.code().map(|c| c.to_string()).unwrap_or_else(|| "signal".into());
        return Err(if detail.is_empty() {
            format!("La commande du mot de passe a échoué (code {code}).")
        } else {
            format!("La commande du mot de passe a échoué (code {code}) : {detail}")
        });
    }
    let stdout = String::from_utf8(output.stdout).map_err(|_| "La commande du mot de passe n'a pas renvoyé de texte UTF-8.".to_string())?;
    let password = stdout.lines().next().unwrap_or("").trim_end_matches('\r').to_string();
    if password.is_empty() {
        return Err("La commande du mot de passe n'a rien renvoyé.".into());
    }
    Ok(password)
}

/// Le mot de passe : celui de la commande s'il y en a une (gardé en mémoire),
/// sinon celui enregistré.
pub async fn resolve(stored: Option<&str>, command: Option<&str>) -> Result<String, String> {
    let Some(command) = command_of(command) else {
        return Ok(stored.unwrap_or("").to_string());
    };
    if let Some(p) = cache().lock().unwrap_or_else(|e| e.into_inner()).get(command) {
        return Ok(p.clone());
    }
    let password = run(command, TIMEOUT).await?;
    cache().lock().unwrap_or_else(|e| e.into_inner()).insert(command.to_string(), password.clone());
    Ok(password)
}

/// Oublie le mot de passe d'une commande (refusé par le serveur) ; vrai s'il y
/// avait une commande, donc qu'un nouvel essai a un sens.
pub fn forget(command: Option<&str>) -> bool {
    match command_of(command) {
        Some(c) => {
            cache().lock().unwrap_or_else(|e| e.into_inner()).remove(c);
            true
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn first_line_of_the_output_is_the_password() {
        assert_eq!(run("printf 'secr et\\r\\nautre\\n'", TIMEOUT).await.unwrap(), "secr et");
        assert_eq!(run("echo \"$HOME\" >/dev/null; printf 'x'", TIMEOUT).await.unwrap(), "x");
    }

    #[tokio::test]
    async fn failures_are_explained_without_the_output() {
        let err = run("printf 'fuite'; echo 'clé introuvable' >&2; exit 2", TIMEOUT).await.unwrap_err();
        assert!(err.contains("code 2") && err.contains("clé introuvable"), "{err}");
        assert!(!err.contains("fuite"), "{err}");
        assert!(run("true", TIMEOUT).await.unwrap_err().contains("rien renvoyé"));
        let err = run("sleep 5; printf x", Duration::from_millis(200)).await.unwrap_err();
        assert!(err.contains("pas répondu"), "{err}");
    }

    #[tokio::test]
    async fn the_password_is_cached_until_forgotten() {
        let env = crate::test_support::isolated_home("secret-cache");
        let counter = env.dir.join("calls");
        let command = format!("echo x >> '{}'; printf 'pw'", counter.display());
        let calls = || std::fs::read_to_string(&counter).unwrap_or_default().lines().count();

        assert_eq!(resolve(Some("stocké"), None).await.unwrap(), "stocké");
        assert_eq!(resolve(None, Some("  ")).await.unwrap(), "");
        assert_eq!(resolve(Some("ignoré"), Some(&command)).await.unwrap(), "pw");
        assert_eq!(resolve(None, Some(&command)).await.unwrap(), "pw");
        assert_eq!(calls(), 1);
        assert!(forget(Some(&command)));
        assert_eq!(resolve(None, Some(&command)).await.unwrap(), "pw");
        assert_eq!(calls(), 2);
        assert!(!forget(None));
    }
}
