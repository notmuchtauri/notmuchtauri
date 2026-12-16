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

                        let pathname = path.file_name();
                        if pathname.is_some()
                            && !pathname
                                .unwrap()
                                .to_string_lossy()
                                .to_string()
                                .starts_with(".")
                        {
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
    use std::path::PathBuf;

    fn temp_tree(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("notmuchtauri-scan-{}-{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn maildir(path: &Path) {
        for sub in ["cur", "new", "tmp"] {
            fs::create_dir_all(path.join(sub)).unwrap();
        }
    }

    #[test]
    fn is_maildir_requires_cur_new_and_tmp() {
        let d = temp_tree("ismaildir");
        assert!(!FolderScanner::is_maildir(&d));
        fs::create_dir_all(d.join("cur")).unwrap();
        fs::create_dir_all(d.join("new")).unwrap();
        assert!(!FolderScanner::is_maildir(&d));
        fs::create_dir_all(d.join("tmp")).unwrap();
        assert!(FolderScanner::is_maildir(&d));
    }

    #[test]
    fn scan_builds_tree_and_skips_hidden_dirs() {
        let d = temp_tree("scan");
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
