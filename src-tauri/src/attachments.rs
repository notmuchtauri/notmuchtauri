//! Opening mail attachments with the OS default application.
//!
//! Attachments are untrusted: the file name is chosen by the sender and the
//! content may be executable. Names are sanitized so the file cannot be written
//! outside its directory, and types that can run code are never opened.

use std::fs;
use std::path::{Path, PathBuf};

use crate::notmuch::NotMuchWrapper;

/// Extensions that may execute code when opened by the desktop environment.
const BLOCKED_EXTENSIONS: &[&str] = &[
    "appimage", "apk", "app", "bat", "bash", "cmd", "com", "cpl", "csh", "deb", "desktop",
    "dll", "dmg", "elf", "exe", "fish", "hta", "jar", "js", "jse", "ksh", "lnk", "mjs",
    "msi", "msp", "pif", "pkg", "pl", "ps1", "psm1", "py", "pyc", "pyw", "rb", "reg",
    "rpm", "run", "scr", "sh", "so", "url", "vb", "vbe", "vbs", "ws", "wsf", "zsh",
];

/// Keeps only the last path component and drops characters that are unsafe in
/// file names; never returns an empty, `.` or `..` name.
pub fn sanitize_filename(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("");
    let cleaned: String = base
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        .collect();
    let cleaned = cleaned.trim().trim_start_matches('.').trim();
    if cleaned.is_empty() {
        "piece-jointe".to_string()
    } else {
        cleaned.chars().take(200).collect()
    }
}

/// True when the file type could run code (checked on every extension, so
/// `rapport.pdf.exe` and `x.tar.sh` are blocked).
pub fn is_blocked(filename: &str) -> bool {
    let lower = filename.to_lowercase();
    lower.split('.').skip(1).any(|ext| BLOCKED_EXTENSIONS.contains(&ext.trim()))
}

/// Root of the per-user temporary attachment cache.
pub fn cache_root() -> PathBuf {
    std::env::temp_dir().join("notmuchtauri-attachments")
}

fn create_private_dir(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("Impossible de créer {}: {}", dir.display(), e))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for d in [cache_root().as_path(), dir] {
            let _ = fs::set_permissions(d, fs::Permissions::from_mode(0o700));
        }
    }
    Ok(())
}

/// Writes the part to `<cache>/<message>-<part>/<name>` and returns its path.
pub fn materialize_part(message_id: &str, part_id: u32, filename: &str) -> Result<PathBuf, String> {
    let name = sanitize_filename(filename);
    if is_blocked(&name) {
        return Err(format!(
            "« {} » peut exécuter du code : ouverture bloquée. Enregistrez-le si vous lui faites confiance.",
            name
        ));
    }
    let dir = cache_root().join(format!("{}-{}", sanitize_filename(message_id), part_id));
    create_private_dir(&dir)?;
    let path = dir.join(&name);
    let bytes = NotMuchWrapper::extract_part_bytes(message_id, part_id)?;
    fs::write(&path, bytes).map_err(|e| format!("Erreur d'écriture de {}: {}", path.display(), e))?;
    Ok(path)
}

/// Starting folder for the file dialogs: the user's download folder as the
/// system declares it (XDG_DOWNLOAD_DIR on Linux, e.g. ~/Téléchargements),
/// falling back to the home folder when it does not exist.
pub fn pick_dialog_dir(download: Option<PathBuf>, home: Option<PathBuf>) -> Option<PathBuf> {
    download.filter(|d| d.is_dir()).or_else(|| home.filter(|h| h.is_dir()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::isolated_home;

    #[test]
    fn sanitize_strips_paths_and_unsafe_chars() {
        assert_eq!(sanitize_filename("rapport.pdf"), "rapport.pdf");
        assert_eq!(sanitize_filename("../../.bashrc"), "bashrc");
        assert_eq!(sanitize_filename("C:\\Windows\\evil.pdf"), "evil.pdf");
        assert_eq!(sanitize_filename("a\u{0}b\n<c>?.txt"), "abc.txt");
        assert_eq!(sanitize_filename(".."), "piece-jointe");
        assert_eq!(sanitize_filename(""), "piece-jointe");
        assert_eq!(sanitize_filename(&"x".repeat(300)).len(), 200);
    }

    #[test]
    fn blocks_executable_types_including_double_extensions() {
        for name in ["run.sh", "SETUP.EXE", "rapport.pdf.exe", "app.desktop", "x.AppImage", "lib.tar.sh"] {
            assert!(is_blocked(name), "{name} should be blocked");
        }
        for name in ["rapport.pdf", "photo.JPG", "notes.txt", "archive.tar.gz", "Makefile", "data.json"] {
            assert!(!is_blocked(name), "{name} should be allowed");
        }
    }

    #[cfg(unix)]
    #[test]
    fn materialize_writes_part_in_private_cache_dir() {
        use std::os::unix::fs::PermissionsExt;
        let mut env = isolated_home("attachments");
        env.set_var("TMPDIR", env.dir.clone());
        let bin = env.dir.join("bin");
        fs::create_dir_all(&bin).unwrap();
        let exe = bin.join("notmuch");
        fs::write(&exe, "#!/bin/sh\n[ \"$3\" = \"--part=7\" ] && [ \"$4\" = \"id:\\\"m1@x\\\"\" ] && printf 'PDFDATA'\n").unwrap();
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
        let path = std::env::join_paths(
            std::iter::once(bin).chain(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())),
        )
        .unwrap();
        env.set_var("PATH", path);

        let file = materialize_part("m1@x", 7, "../rapport.pdf").unwrap();
        assert_eq!(file, env.dir.join("notmuchtauri-attachments/m1@x-7/rapport.pdf"));
        assert_eq!(fs::read(&file).unwrap(), b"PDFDATA");
        let mode = fs::metadata(file.parent().unwrap()).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700);

        let err = materialize_part("m1@x", 8, "facture.pdf.exe").unwrap_err();
        assert!(err.contains("bloquée"), "{err}");
    }

    #[test]
    fn dialog_dir_prefers_existing_download_dir() {
        // Sous le verrou d'environnement : un autre test peut changer TMPDIR.
        let env = isolated_home("dialog-dir");
        let home = env.dir.join("home");
        let dl = home.join("Téléchargements");
        fs::create_dir_all(&dl).unwrap();
        assert_eq!(pick_dialog_dir(Some(dl.clone()), Some(home.clone())), Some(dl));
        // Missing download folder: fall back to home.
        let missing = home.join("Downloads");
        assert_eq!(pick_dialog_dir(Some(missing.clone()), Some(home.clone())), Some(home.clone()));
        assert_eq!(pick_dialog_dir(None, Some(home.clone())), Some(home));
        assert_eq!(pick_dialog_dir(Some(missing), None), None);
    }
}
