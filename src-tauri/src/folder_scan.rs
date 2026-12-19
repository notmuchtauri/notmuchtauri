use serde::{Deserialize, Serialize};
use std::error::Error;
use std::fs;
use std::path::Path;

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct FolderNode {
    pub name: String,
    pub path: String,
    pub is_maildir: bool,
    pub children: Vec<FolderNode>,
}

/// Nom affiché d'une racine scannée : le chemin relatif à la racine notmuch
/// (« Gmail », « Gmail/Archive »), ou le dernier segment quand le dossier est
/// ailleurs (un chemin absolu aplati ne serait pas lisible comme un nom).
/// La racine notmuch elle-même garde son nom de dossier.
pub fn root_name(root_path: &str, notmuch_root: &str) -> String {
    let last_segment = |p: &str| {
        p.trim_end_matches('/')
            .rsplit('/')
            .find(|s| !s.is_empty())
            .unwrap_or(p)
            .to_string()
    };
    let prefix = notmuch_root.trim_end_matches('/');
    let relative = if prefix.is_empty() { None } else { root_path.strip_prefix(prefix) };
    let relative = relative.map(|rel| rel.trim_matches('/')).filter(|rel| !rel.is_empty());
    match relative {
        Some(rel) => rel.to_string(),
        None => last_segment(root_path),
    }
}

pub struct FolderScanner;

impl FolderScanner {
    /// Recursively scans a directory to find Maildirs.
    /// A directory is a Maildir if it contains 'cur', 'new', and 'tmp' subdirectories.
    pub fn scan(root: &Path) -> Result<Vec<FolderNode>, Box<dyn Error>> {
        let mut nodes = Vec::new();
        if let Ok(entries) = fs::read_dir(root) {
            for entry in entries {
                let entry = entry?;
                let path = entry.path();

                if path.is_dir() {
                    let name = entry.file_name().to_str().unwrap_or("Unknown").to_string();

                    if Self::is_maildir(&path) {
                        nodes.push(FolderNode {
                            name,
                            path: path.to_string_lossy().to_string(),
                            is_maildir: true,
                            children: vec![],
                        });
                    } else {
                        // Not a maildir, but might contain maildirs, so we recurse

                        let hidden = path
                            .file_name()
                            .is_none_or(|n| n.to_string_lossy().starts_with('.'));
                        if !hidden {
                            let children = Self::scan(&path).unwrap_or_default();
                            nodes.push(FolderNode {
                                name,
                                path: path.to_string_lossy().to_string(),
                                is_maildir: false,
                                children,
                            });
                        }
                    }
                }
            }
        }

        Ok(nodes)
    }

    fn is_maildir(path: &Path) -> bool {
        let has_cur = path.join("cur").is_dir();
        let has_new = path.join("new").is_dir();
        let has_tmp = path.join("tmp").is_dir();
        has_cur && has_new && has_tmp
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{isolated_home, IsolatedHome};

    #[test]
    fn root_names_are_relative_or_last_segment() {
        // Sous la racine : chemin relatif, hiérarchie conservée.
        assert_eq!(root_name("/mail/Gmail", "/mail"), "Gmail");
        assert_eq!(root_name("/mail/Gmail/Archive", "/mail"), "Gmail/Archive");
        assert_eq!(root_name("/mail/Gmail", "/mail/"), "Gmail");
        // Racine notmuch elle-même : nom du dossier, pas une chaîne vide.
        assert_eq!(root_name("/mail", "/mail"), "mail");
        assert_eq!(root_name("/mail/", "/mail"), "mail");
        // Hors de la racine : dernier segment lisible, pas le chemin aplati.
        assert_eq!(root_name("/data/other", "/mail"), "other");
        // Préfixe accidentel (« /mail » dans « /home/mail ») : seul un vrai
        // préfixe est retiré, jamais une occurrence au milieu du chemin.
        assert_eq!(root_name("/home/mail/Gmail", "/mail"), "Gmail");
        // Racine notmuch non renseignée : dernier segment.
        assert_eq!(root_name("/home/mail/Gmail", ""), "Gmail");
    }

    /// Fresh directory, under the environment lock: another test may point
    /// TMPDIR at its own folder and delete it afterwards.
    fn temp_tree(name: &str) -> IsolatedHome {
        isolated_home(&format!("scan-{name}"))
    }

    fn maildir(path: &Path) {
        for sub in ["cur", "new", "tmp"] {
            fs::create_dir_all(path.join(sub)).unwrap();
        }
    }

    #[test]
    fn is_maildir_requires_cur_new_and_tmp() {
        let env = temp_tree("ismaildir");
        let d = env.dir.clone();
        assert!(!FolderScanner::is_maildir(&d));
        fs::create_dir_all(d.join("cur")).unwrap();
        fs::create_dir_all(d.join("new")).unwrap();
        assert!(!FolderScanner::is_maildir(&d));
        fs::create_dir_all(d.join("tmp")).unwrap();
        assert!(FolderScanner::is_maildir(&d));
    }

    #[test]
    fn scan_builds_tree_and_skips_hidden_dirs() {
        let env = temp_tree("scan");
        let d = env.dir.clone();
        maildir(&d.join("Work/INBOX"));
        maildir(&d.join("Work/Sent"));
        maildir(&d.join("Perso"));
        fs::create_dir_all(d.join(".notmuch/xapian")).unwrap();
        fs::write(d.join("file.txt"), "x").unwrap();

        let mut nodes = FolderScanner::scan(&d).unwrap();
        nodes.sort_by(|a, b| a.name.cmp(&b.name));
        let names: Vec<_> = nodes.iter().map(|n| (n.name.as_str(), n.is_maildir)).collect();
        assert_eq!(names, vec![("Perso", true), ("Work", false)]);

        let mut work: Vec<_> = nodes[1].children.iter().map(|n| n.name.as_str()).collect();
        work.sort();
        assert_eq!(work, vec!["INBOX", "Sent"]);
        assert!(nodes[1].children.iter().all(|n| n.is_maildir && n.children.is_empty()));
    }

    #[test]
    fn scan_of_missing_dir_is_empty() {
        assert!(FolderScanner::scan(Path::new("/nonexistent/notmuchtauri")).unwrap().is_empty());
    }
}
