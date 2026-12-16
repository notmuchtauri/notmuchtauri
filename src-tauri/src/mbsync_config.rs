//! Single parser for `~/.mbsyncrc` (isync), shared by the settings loader
//! (`config.rs`, MaildirStore list) and the IMAP IDLE daemon (`idle.rs`, IMAPS accounts).

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use crate::config::MaildirStoreConfig;

/// An `IMAPAccount` block using implicit TLS (`SSLType IMAPS` / `TLSType IMAPS`).
#[derive(Debug, Clone, PartialEq)]
pub struct ImapAccount {
    pub name: String,
    pub host: String,
    pub user: String,
    pub pass_cmd: Option<String>,
    pub pass: Option<String>,
}

#[derive(Debug, Default, PartialEq)]
pub struct MbsyncConfig {
    /// IMAPS accounts only: the IDLE daemon connects on port 993.
    pub imap_accounts: Vec<ImapAccount>,
    /// MaildirStores, resolved to their IMAPAccount through Channel -> IMAPStore.
    pub maildir_stores: Vec<MaildirStoreConfig>,
}

#[derive(Default)]
struct RawMaildir {
    name: String,
    path: String,
    inbox: String,
}

#[derive(Default)]
struct RawChannel {
    far: String,
    near: String,
}

enum Block {
    None,
    Account { acc: ImapAccount, imaps: bool },
    ImapStore { name: String, account: String },
    Maildir(RawMaildir),
    Channel(RawChannel),
}

#[derive(Default)]
struct Collected {
    accounts: Vec<ImapAccount>,
    imap_stores: HashMap<String, String>, // IMAPStore name -> IMAPAccount name
    maildirs: Vec<RawMaildir>,
    channels: Vec<RawChannel>,
}

impl Collected {
    fn close(&mut self, block: Block) {
        match block {
            Block::Account { acc, imaps } if imaps => self.accounts.push(acc),
            Block::ImapStore { name, account } if !name.is_empty() && !account.is_empty() => {
                self.imap_stores.insert(name, account);
            }
            Block::Maildir(m) if !m.name.is_empty() => self.maildirs.push(m),
            Block::Channel(c) if !c.near.is_empty() && !c.far.is_empty() => self.channels.push(c),
            _ => {}
        }
    }
}

/// Strips quotes; for store references also strips the `:store:` colons.
fn unquote(val: &str) -> String {
    val.trim().trim_matches('"').to_string()
}

fn store_ref(val: &str) -> String {
    unquote(val).trim_matches(':').to_string()
}

/// Parses the content of an `.mbsyncrc` file.
pub fn parse(content: &str) -> MbsyncConfig {
    let mut out = Collected::default();
    let mut block = Block::None;

    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        // Key is the first token, value is the rest of the line (PassCmd contains spaces).
        let Some((key, val)) = line.split_once(char::is_whitespace) else {
            continue;
        };
        let val = val.trim();

        match key {
            "IMAPAccount" => {
                out.close(std::mem::replace(
                    &mut block,
                    Block::Account {
                        acc: ImapAccount {
                            name: unquote(val),
                            host: String::new(),
                            user: String::new(),
                            pass_cmd: None,
                            pass: None,
                        },
                        imaps: false,
                    },
                ));
            }
            "IMAPStore" => {
                let name = unquote(val);
                out.close(std::mem::replace(&mut block, Block::ImapStore { name, account: String::new() }));
            }
            "MaildirStore" => {
                let m = RawMaildir { name: unquote(val), ..Default::default() };
                out.close(std::mem::replace(&mut block, Block::Maildir(m)));
            }
            "Channel" => {
                out.close(std::mem::replace(&mut block, Block::Channel(RawChannel::default())));
            }
            "Group" => out.close(std::mem::replace(&mut block, Block::None)),
            _ => match &mut block {
                Block::Account { acc, imaps } => match key {
                    "Host" => acc.host = unquote(val),
                    "User" => acc.user = unquote(val),
                    "PassCmd" => acc.pass_cmd = Some(unquote(val)),
                    "Pass" => acc.pass = Some(unquote(val)),
                    "SSLType" | "TLSType" => *imaps = unquote(val) == "IMAPS",
                    _ => {}
                },
                Block::ImapStore { account, .. } if key == "Account" => *account = unquote(val),
                Block::Maildir(m) => match key {
                    "Path" => m.path = unquote(val),
                    "Inbox" => m.inbox = unquote(val),
                    _ => {}
                },
                // Old (Master/Slave) and new (Far/Near) syntax.
                Block::Channel(c) => match key {
                    "Far" | "Master" => c.far = store_ref(val),
                    "Near" | "Slave" => c.near = store_ref(val),
                    _ => {}
                },
                _ => {}
            },
        }
    }
    out.close(block);

    // Resolve MaildirStore -> Channel(Near) -> Far IMAPStore -> IMAPAccount.
    let maildir_stores = out
        .maildirs
        .into_iter()
        .map(|m| {
            let accountname = out
                .channels
                .iter()
                .find(|ch| ch.near == m.name)
                .and_then(|ch| out.imap_stores.get(&ch.far).cloned());
            MaildirStoreConfig { name: m.name, path: m.path, inbox: m.inbox, accountname }
        })
        .collect();

    MbsyncConfig { imap_accounts: out.accounts, maildir_stores }
}

/// Reads and parses an `.mbsyncrc`; a missing or unreadable file yields an empty config.
pub fn load(path: Option<&Path>) -> MbsyncConfig {
    path.and_then(|p| fs::read_to_string(p).ok())
        .map(|c| parse(&c))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
# Work account
IMAPAccount work
Host imap.example.org
User "jdoe"
PassCmd "pass show mail/work | head -n1"
SSLType IMAPS

IMAPStore work-remote
Account work

MaildirStore work-local
Path ~/Mail/work/
Inbox ~/Mail/work/INBOX

Channel work
Far :work-remote:
Near :work-local:
Patterns *

IMAPAccount legacy
Host imap.legacy.org
User old
Pass secret
SSLType STARTTLS

IMAPStore legacy-remote
Account legacy

MaildirStore legacy-local
Path ~/Mail/legacy/
Inbox ~/Mail/legacy/INBOX

Channel legacy
Master :legacy-remote:
Slave :legacy-local:
"#;

    #[test]
    fn keeps_only_imaps_accounts_with_full_passcmd() {
        let cfg = parse(SAMPLE);
        assert_eq!(
            cfg.imap_accounts,
            vec![ImapAccount {
                name: "work".into(),
                host: "imap.example.org".into(),
                user: "jdoe".into(),
                pass_cmd: Some("pass show mail/work | head -n1".into()),
                pass: None,
            }]
        );
    }

    #[test]
    fn resolves_maildir_accounts_with_new_and_old_syntax() {
        let cfg = parse(SAMPLE);
        let stores: Vec<_> = cfg
            .maildir_stores
            .iter()
            .map(|s| (s.name.as_str(), s.path.as_str(), s.inbox.as_str(), s.accountname.as_deref()))
            .collect();
        assert_eq!(
            stores,
            vec![
                ("work-local", "~/Mail/work/", "~/Mail/work/INBOX", Some("work")),
                ("legacy-local", "~/Mail/legacy/", "~/Mail/legacy/INBOX", Some("legacy")),
            ]
        );
    }

    #[test]
    fn accepts_tlstype_and_last_block() {
        let cfg = parse("IMAPAccount a\nHost h\nUser u\nTLSType IMAPS");
        assert_eq!(cfg.imap_accounts.len(), 1);
    }

    #[test]
    fn missing_file_is_empty() {
        assert_eq!(load(Some(Path::new("/nonexistent/.mbsyncrc"))), MbsyncConfig::default());
        assert_eq!(load(None), MbsyncConfig::default());
    }
}
