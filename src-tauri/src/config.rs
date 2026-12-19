use serde::{Deserialize, Serialize};
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use crate::mbsync_config;

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct AccountConfig {
    pub id: String,
    pub label: String,
    pub email: String,
    pub sent_folder: Option<String>,
    /// Brouillons (relatif à la racine notmuch) ; à défaut, `Drafts` à côté
    /// du dossier d'envoi.
    #[serde(default)]
    pub drafts_folder: Option<String>,
    /// Signature (texte) ajoutée aux messages écrits depuis ce compte.
    #[serde(default)]
    pub signature: Option<String>,
    #[serde(default)]
    pub is_default: Option<bool>, // <-- NOUVEAU: Permet au frontend de savoir lequel sélectionner par défaut
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ShortcutConfig {
    pub shortcut: String,
    pub text: String
}


#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct AppConfig {
//    pub root_mail_dir: Option<String>,
//    pub default_path: Option<String>,
    pub root_mail_dir: Option<String>,
    pub mbsyncrc_path: Option<String>,
    pub msmtprc_path: Option<String>,
    pub notmuch_config_path: Option<String>,
    pub maildir_stores: Option<Vec<MaildirStoreConfig>>,
        

    pub limit: Option<u16>,
    pub accounts: Option<Vec<AccountConfig>>,
    pub default_sent_folder: Option<String>,
    pub rmtmmail: Option<String>,
    pub lthostport: Option<String>,
    pub calendaremail: Option<String>,
    pub llm: Option<LlmConfig>,
    pub shortcuts: Option<Vec<ShortcutConfig>>,
    /// Tagging rules applied after each sync.
    #[serde(default)]
    pub rules: Option<Vec<crate::rules::TagRule>>,
    /// Desktop notifications for new mail (on when absent).
    #[serde(default)]
    pub notifications: Option<bool>,
    /// Language messages are translated into (French when absent).
    #[serde(default)]
    pub translate_language: Option<String>,
    /// Mailing lists (`lists/…` tags) pinned at the top of the Listes panel.
    #[serde(default)]
    pub favorite_lists: Option<Vec<String>>,
    /// Dark-theme rendering of HTML mail: "auto" (when absent), "dark" or "light".
    #[serde(default)]
    pub html_dark_mode: Option<String>,
    /// Remote images in HTML mail: "block" (when absent) or "allow".
    #[serde(default)]
    pub remote_images: Option<String>,
    /// Signature sous la citation d'une réponse au lieu d'au-dessus (faux quand absent).
    #[serde(default)]
    pub signature_below_quote: Option<bool>,
    /// Dossier des contacts (vCards, un fichier par contact). Vide : dossier par défaut.
    #[serde(default)]
    pub contacts_dir: Option<String>,
    /// Annuaire LDAP consulté par la complétion et l'onglet Contacts.
    #[serde(default)]
    pub ldap: Option<crate::ldap::LdapConfig>,
    /// Synchronisation CardDAV du dossier des contacts.
    #[serde(default)]
    pub carddav: Option<crate::carddav::CardDavConfig>,
    /// Brouillons non modifiés depuis ce nombre de jours mis à la corbeille chaque jour.
    #[serde(default)]
    pub drafts_max_age_days: Option<u32>,
    /// Senders whose remote images are always loaded (lower-case addresses).
    #[serde(default)]
    pub trusted_image_senders: Option<Vec<String>>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct LlmConfig {
    pub api_url: Option<String>,
    pub api_key: Option<String>,
    pub model: Option<String>,
}

/// Ce que `get_config` renvoie à la place de la clé : elle ne quitte jamais le
/// backend. `save_config` remplace ce marqueur par la clé enregistrée.
pub const MASKED_API_KEY: &str = "••••••••";

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct MaildirStoreConfig {
    pub name: String,
    pub path: String,
    pub inbox: String,
    pub accountname: Option<String>, 
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
//            root_mail_dir: Some("~/mail".to_string()),
//            default_path: Some("".to_string()),
            root_mail_dir: Some("~/mail".to_string()),

            mbsyncrc_path: None,
            msmtprc_path: None,   
            notmuch_config_path: None, 
            maildir_stores:Some(vec![]),
            limit: Some(1000),
            accounts: Some(vec![]),
            default_sent_folder: Some("Sent".to_string()),
            rmtmmail: None,
            lthostport: None,
            calendaremail: None,
            llm: None,
            shortcuts:None,
            rules: None,
            notifications: None,
            translate_language: None,
            favorite_lists: None,
            html_dark_mode: None,
            remote_images: None,
            signature_below_quote: None,
            contacts_dir: None,
            ldap: None,
            carddav: None,
            drafts_max_age_days: None,
            trusted_image_senders: None,
        }
    }
}

const APP_DIR: &str = "notmuchtauri";
const CONFIG_FILE: &str = "config.json";

/// Writes atomically (temp file + rename), owner-only on Unix: the file holds API keys.
pub(crate) fn write_private(path: &Path, content: &str) -> Result<(), Box<dyn Error>> {
    let dir = path.parent().ok_or("Invalid config path")?;
    fs::create_dir_all(dir)?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, content)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600))?;
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

pub struct ConfigManager;

impl ConfigManager {

pub(crate) fn resolve_config_path(custom_path: &Option<String>, default_filename: &str) -> Option<PathBuf> {
        if let Some(path_str) = custom_path {
            if !path_str.trim().is_empty() {
                // Gère l'expansion du tilde "~/"
                if let Some(rest) = path_str.strip_prefix("~/") {
                    if let Some(mut home) = dirs::home_dir() {
                        home.push(rest);
                        return Some(home);
                    }
                }
                return Some(PathBuf::from(path_str));
            }
        }
        
        // Fallback: dossier home + nom par défaut
        if let Some(mut home) = dirs::home_dir() {
            home.push(default_filename);
            return Some(home);
        }
        
        None
    }

    /// Parse le fichier .notmuch-config pour extraire le path de la database
    fn parse_notmuch_config(file_path: Option<PathBuf>) -> Option<String> {
        if let Some(path) = file_path {
            if let Ok(content) = fs::read_to_string(path) {
                let mut in_database_section = false;

                for line in content.lines() {
                    let line = line.trim();
                    if line.is_empty() || line.starts_with('#') {
                        continue;
                    }

                    // Détection des sections [nom_de_section]
                    if line.starts_with('[') && line.ends_with(']') {
                        in_database_section = line == "[database]";
                        continue;
                    }

                    // Si on est dans [database] et qu'on trouve "path="
                    if in_database_section && line.starts_with("path=") {
                        // On extrait la valeur après le '=' et on nettoie les potentiels guillemets/espaces
                        let val = line.trim_start_matches("path=").trim().trim_matches('"');
                        return Some(val.to_string());
                    }
                }
            }
        }
        None
    }

    /// Lit et parse le fichier ~/.msmtprc pour extraire les comptes et le compte par défaut
   /*  fn parse_msmtprc() -> (Vec<AccountConfig>, Option<String>) {
        let mut accounts = Vec::new();
        let mut default_account = None;

        if let Some(mut home) = dirs::home_dir() {
            home.push(".msmtprc");

            if let Ok(content) = fs::read_to_string(home) {
                let mut current_id = String::new();
                let mut current_email = String::new();

                // Fonction utilitaire pour sauvegarder le compte en cours de lecture
                let mut save_current_account = |id: &mut String, email: &mut String| {
                    if !id.is_empty() && !email.is_empty() {
                        accounts.push(AccountConfig {
                            id: id.clone(),
                            label: id.clone(), // Le label est l'ID par défaut
                            email: email.clone(),
                            sent_folder: None, drafts_folder: None, signature: None,
                            is_default: None,
                        });
                        *id = String::new();
                        *email = String::new();
                    }
                };

                for line in content.lines() {
                    let line = line.trim();
                    if line.is_empty() || line.starts_with('#') {
                        continue;
                    }

                    // Cherche la déclaration du compte par défaut "account default : irisa"
                    if line.starts_with("account default") {
                        if let Some(idx) = line.find(':') {
                            default_account = Some(line[idx + 1..].trim().to_string());
                        }
                    } 
                    // Cherche un nouveau compte "account irisa"
                    else if line.starts_with("account ") {
                        let parts: Vec<&str> = line.split_whitespace().collect();
                        if parts.len() >= 2 {
                            save_current_account(&mut current_id, &mut current_email);
                            current_id = parts[1].to_string();
                        }
                    } 
                    // Cherche l'adresse email d'expédition "from user@example.org"
                    else if line.starts_with("from ") {
                        let parts: Vec<&str> = line.split_whitespace().collect();
                        if parts.len() >= 2 {
                            current_email = parts[1].to_string();
                        }
                    }
                }
                // N'oublie pas d'enregistrer le tout dernier bloc de compte lu
                save_current_account(&mut current_id, &mut current_email);
            }
        }

        (accounts, default_account)
    }*/
       /// Parse le fichier .msmtprc pour extraire les comptes
    fn parse_msmtprc(file_path: Option<PathBuf>) -> (Vec<AccountConfig>, Option<String>) {
        let mut accounts = Vec::new();
        let mut default_account = None;

        if let Some(path) = file_path {
            if let Ok(content) = fs::read_to_string(path) {
                let mut current_id = String::new();
                let mut current_email = String::new();

                let mut save_current_account = |id: &mut String, email: &mut String| {
                    if !id.is_empty() && !email.is_empty() {
                        accounts.push(AccountConfig {
                            id: id.clone(),
                            label: id.clone(),
                            email: email.clone(),
                            sent_folder: None, drafts_folder: None, signature: None,
                            is_default: None,
                        });
                        *id = String::new();
                        *email = String::new();
                    }
                };

                for line in content.lines() {
                    let line = line.trim();
                    if line.is_empty() || line.starts_with('#') {
                        continue;
                    }

                    if line.starts_with("account default") {
                        if let Some(idx) = line.find(':') {
                            default_account = Some(line[idx + 1..].trim().to_string());
                        }
                    } else if line.starts_with("account ") {
                        let parts: Vec<&str> = line.split_whitespace().collect();
                        if parts.len() >= 2 {
                            save_current_account(&mut current_id, &mut current_email);
                            current_id = parts[1].to_string();
                        }
                    } else if line.starts_with("from ") {
                        let parts: Vec<&str> = line.split_whitespace().collect();
                        if parts.len() >= 2 {
                            current_email = parts[1].to_string();
                        }
                    }
                }
                save_current_account(&mut current_id, &mut current_email);
            }
        }
        (accounts, default_account)
    }

    /// `~/.config/notmuchtauri/config.json` on Linux (platform config dir elsewhere).
    pub fn config_file_path() -> Result<PathBuf, Box<dyn Error>> {
        dirs::config_dir()
            .map(|d| d.join(APP_DIR).join(CONFIG_FILE))
            .ok_or_else(|| "No user configuration directory available".into())
    }

    /// Reads `path`; if absent, migrates the legacy `config.json` from the working
    /// directory (copied, never deleted); otherwise returns the defaults.
    fn read_or_migrate(path: &Path, legacy: &Path) -> Result<AppConfig, Box<dyn Error>> {
        let read = |p: &Path| -> Result<AppConfig, Box<dyn Error>> {
            let content = fs::read_to_string(p)
                .map_err(|e| format!("Impossible de lire le fichier de configuration {} : {}", p.display(), e))?;
            Ok(serde_json::from_str(&content)?)
        };
        if path.exists() {
            return read(path);
        }
        if legacy.exists() {
            let config = read(legacy)?;
            write_private(path, &serde_json::to_string_pretty(&config)?)?;
            eprintln!(
                "[CONFIG] Migrated {} to {}. The old file can be deleted.",
                legacy.display(),
                path.display()
            );
            return Ok(config);
        }
        Ok(AppConfig::default())
    }

    pub fn load() -> Result<AppConfig, Box<dyn Error>> {
        // 1. Charger la config JSON de base
        let mut config = Self::read_or_migrate(&Self::config_file_path()?, Path::new(CONFIG_FILE))?;

        // 2. Résoudre les chemins des fichiers rc
        let mbsync_path = Self::resolve_config_path(&config.mbsyncrc_path, ".mbsyncrc");
        let msmtp_path = Self::resolve_config_path(&config.msmtprc_path, ".msmtprc");
        let notmuch_path = Self::resolve_config_path(&config.notmuch_config_path, ".notmuch-config");

          // 1. Lire .notmuch-config
        if let Some(db_path) = Self::parse_notmuch_config(notmuch_path) {
            config.root_mail_dir = Some(db_path);
        }
        // 3. Charger les MaildirStore depuis .mbsyncrc
        let stores = mbsync_config::load(mbsync_path.as_deref()).maildir_stores;
        config.maildir_stores = Some(stores);

        // 4. Charger et fusionner les comptes depuis .msmtprc
        let (msmtp_accounts, default_id) = Self::parse_msmtprc(msmtp_path);
        let mut existing_accounts = config.accounts.unwrap_or_default();

        for msmtp_acc in msmtp_accounts {
            let is_this_default = default_id.as_ref() == Some(&msmtp_acc.id);

            if let Some(existing) = existing_accounts.iter_mut().find(|a| a.id == msmtp_acc.id) {
                existing.email = msmtp_acc.email;
                existing.is_default = Some(is_this_default);
            } else {
                let mut new_acc = msmtp_acc.clone();
                new_acc.is_default = Some(is_this_default);
                existing_accounts.push(new_acc);
            }
        }

        if !existing_accounts.is_empty() && !existing_accounts.iter().any(|a| a.is_default == Some(true)) {
            existing_accounts[0].is_default = Some(true);
        }

        config.accounts = Some(existing_accounts);

        Ok(config)
    }

    /// Changes the stored file only (not what `load` derives from the rc files),
    /// one change at a time.
    pub fn update(change: impl FnOnce(&mut AppConfig)) -> Result<AppConfig, Box<dyn Error>> {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let path = Self::config_file_path()?;
        let mut config = Self::read_or_migrate(&path, Path::new(CONFIG_FILE))?;
        change(&mut config);
        Self::save(&config)?;
        Ok(config)
    }

    pub fn save(config: &AppConfig) -> Result<(), Box<dyn Error>> {
        let content = serde_json::to_string_pretty(config)?;
        write_private(&Self::config_file_path()?, &content)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{isolated_home, IsolatedHome};

    /// Fresh directory, under the environment lock: another test may point
    /// TMPDIR at its own folder and delete it afterwards.
    fn temp_dir(name: &str) -> IsolatedHome {
        isolated_home(&format!("config-{name}"))
    }

    #[test]
    fn defaults_when_no_file() {
        let env = temp_dir("defaults");
        let d = env.dir.clone();
        let cfg = ConfigManager::read_or_migrate(&d.join("cfg/config.json"), &d.join("legacy.json")).unwrap();
        assert_eq!(cfg.calendaremail, None);
        assert!(!d.join("cfg/config.json").exists());
    }

    #[test]
    fn migrates_legacy_without_deleting_it() {
        let env = temp_dir("migrate");
        let d = env.dir.clone();
        let legacy = d.join("legacy.json");
        fs::write(&legacy, r#"{"rmtmmail":"x@example.org"}"#).unwrap();
        let target = d.join("cfg/config.json");
        let cfg = ConfigManager::read_or_migrate(&target, &legacy).unwrap();
        assert_eq!(cfg.rmtmmail.as_deref(), Some("x@example.org"));
        assert!(target.exists() && legacy.exists());
        // New location wins once it exists.
        fs::write(&legacy, r#"{"rmtmmail":"old@example.org"}"#).unwrap();
        let cfg = ConfigManager::read_or_migrate(&target, &legacy).unwrap();
        assert_eq!(cfg.rmtmmail.as_deref(), Some("x@example.org"));
    }

    #[cfg(unix)]
    #[test]
    fn written_file_is_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let env = temp_dir("perms");
        let d = env.dir.clone();
        let p = d.join("sub/config.json");
        write_private(&p, "{}").unwrap();
        assert_eq!(fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o600);
        assert!(!p.with_extension("json.tmp").exists());
    }

    #[test]
    fn save_then_load_round_trip_in_isolated_home() {
        let _env = crate::test_support::isolated_home("config-roundtrip");
        let cfg = AppConfig {
            rmtmmail: Some("tasks@example.org".into()),
            calendaremail: Some("cal@example.org".into()),
            accounts: Some(vec![AccountConfig {
                id: "work".into(),
                label: "Work".into(),
                email: "me@example.org".into(),
                sent_folder: Some("Sent".into()), drafts_folder: None, signature: None,
                is_default: None,
            }]),
            ..Default::default()
        };
        ConfigManager::save(&cfg).unwrap();

        let path = ConfigManager::config_file_path().unwrap();
        assert!(path.ends_with("notmuchtauri/config.json"), "{}", path.display());
        assert!(path.starts_with(std::env::var("XDG_CONFIG_HOME").unwrap()));

        let loaded = ConfigManager::load().unwrap();
        assert_eq!(loaded.rmtmmail.as_deref(), Some("tasks@example.org"));
        assert_eq!(loaded.calendaremail.as_deref(), Some("cal@example.org"));
        let accounts = loaded.accounts.unwrap();
        assert_eq!(accounts.len(), 1);
        // The only account becomes the default one.
        assert_eq!(accounts[0].is_default, Some(true));
    }
}
