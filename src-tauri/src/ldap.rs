//! Annuaire LDAP : recherche de personnes pour la complétion des destinataires
//! et l'onglet Contacts.
//!
//! Client `ldap3` (TLS rustls) : `ldaps://`, ou `ldap://` avec StartTLS (par
//! défaut). Connexion anonyme, ou authentifiée avec un DN et un mot de passe.
//! La saisie est échappée (RFC 4515) avant d'entrer dans le filtre, les
//! résultats sont limités et gardés quelques minutes en mémoire, et chaque
//! recherche a un délai maximal : un annuaire lent ou injoignable ne bloque
//! pas la saisie.

use crate::notmuch::AddressMatch;
use ldap3::{LdapConnAsync, LdapConnSettings, Scope, SearchEntry, SearchOptions};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Filtre par défaut : personnes ayant une adresse, par nom, prénom ou adresse.
pub const DEFAULT_FILTER: &str =
    "(&(mail=*)(|(cn=*{q}*)(displayName=*{q}*)(givenName={q}*)(sn={q}*)(mail={q}*)))";
const ATTRS: [&str; 10] = ["cn", "displayName", "givenName", "sn", "mail", "telephoneNumber", "mobile", "o", "ou", "title"];
/// Délai maximal d'une recherche complète (connexion, authentification, requête).
const TIMEOUT: Duration = Duration::from_secs(3);
const CACHE_TTL: Duration = Duration::from_secs(300);
const CACHE_MAX: usize = 200;
pub const MAX_RESULTS: usize = 50;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct LdapConfig {
    #[serde(default)]
    pub enabled: Option<bool>,
    /// `ldaps://hote:636` ou `ldap://hote:389`.
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub base_dn: String,
    /// Vide : connexion anonyme.
    #[serde(default)]
    pub bind_dn: Option<String>,
    #[serde(default)]
    pub bind_password: Option<String>,
    /// Commande qui affiche le mot de passe (remplace `bind_password`).
    #[serde(default)]
    pub bind_password_command: Option<String>,
    /// Filtre avec `{q}` à la place de la saisie ; vide : `DEFAULT_FILTER`.
    #[serde(default)]
    pub filter: Option<String>,
    /// StartTLS pour une URL `ldap://` (vrai par défaut).
    #[serde(default)]
    pub starttls: Option<bool>,
}

/// Une personne de l'annuaire.
#[derive(Serialize, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct DirectoryEntry {
    pub dn: String,
    pub name: String,
    pub emails: Vec<String>,
    pub phones: Vec<String>,
    pub org: String,
    pub title: String,
}

fn is_enabled(cfg: &LdapConfig) -> bool {
    cfg.enabled.unwrap_or(false) && !cfg.url.trim().is_empty()
}

/// Configuration de l'annuaire, si elle est active.
pub fn configured() -> Option<LdapConfig> {
    crate::config::ConfigManager::load().ok()?.ldap.filter(is_enabled)
}

/// URL vérifiée : `ldap://` ou `ldaps://` seulement.
fn check_url(url: &str) -> Result<&str, String> {
    let url = url.trim();
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("ldaps://") || lower.starts_with("ldap://") {
        Ok(url)
    } else {
        Err("URL de l'annuaire : ldap://… ou ldaps://… attendu.".into())
    }
}

/// Filtre de recherche avec la saisie échappée (`*`, `(`, `)`, `\`, NUL).
pub fn build_filter(template: Option<&str>, query: &str) -> Result<String, String> {
    let template = template.map(str::trim).filter(|t| !t.is_empty()).unwrap_or(DEFAULT_FILTER);
    if !template.starts_with('(') || !template.ends_with(')') || !template.contains("{q}") {
        return Err("Filtre LDAP : il doit être entre parenthèses et contenir {q}.".into());
    }
    Ok(template.replace("{q}", &ldap3::ldap_escape(query.trim())))
}

fn first(entry: &SearchEntry, attr: &str) -> String {
    entry.attrs.get(attr).and_then(|v| v.first()).map(|s| s.trim().to_string()).unwrap_or_default()
}

/// Entrée LDAP → personne : nom affiché, sinon cn, sinon prénom + nom.
pub fn to_entry(entry: &SearchEntry) -> Option<DirectoryEntry> {
    let mut emails: Vec<String> = Vec::new();
    for mail in entry.attrs.get("mail").into_iter().flatten() {
        let mail = mail.trim();
        if mail.contains('@') && !emails.iter().any(|e| e.eq_ignore_ascii_case(mail)) {
            emails.push(mail.to_string());
        }
    }
    if emails.is_empty() {
        return None;
    }
    let mut name = first(entry, "displayName");
    if name.is_empty() {
        name = first(entry, "cn");
    }
    if name.is_empty() {
        name = format!("{} {}", first(entry, "givenName"), first(entry, "sn")).trim().to_string();
    }
    let phones = ["telephoneNumber", "mobile"]
        .iter()
        .flat_map(|a| entry.attrs.get(*a).cloned().unwrap_or_default())
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect();
    let org = [first(entry, "o"), first(entry, "ou")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
    Some(DirectoryEntry { dn: entry.dn.clone(), name, emails, phones, org, title: first(entry, "title") })
}

const AUTH_REFUSED: &str = "Authentification refusée par l'annuaire";

/// Mot de passe (enregistré ou donné par la commande, hors du délai de la
/// recherche : gpg peut demander de déverrouiller la clé) puis `f` ; si
/// l'annuaire le refuse et qu'il vient d'une commande, elle est relancée une fois.
async fn with_password<T, F, Fut>(cfg: &LdapConfig, f: F) -> Result<T, String>
where
    F: Fn(String) -> Fut,
    Fut: std::future::Future<Output = Result<T, String>>,
{
    let anonymous = cfg.bind_dn.as_deref().map(str::trim).unwrap_or("").is_empty();
    if anonymous {
        return f(String::new()).await;
    }
    let command = cfg.bind_password_command.as_deref();
    let password = crate::secret::resolve(cfg.bind_password.as_deref(), command).await?;
    match f(password).await {
        Err(e) if e.starts_with(AUTH_REFUSED) && crate::secret::forget(command) => {
            f(crate::secret::resolve(None, command).await?).await
        }
        other => other,
    }
}

async fn connect(cfg: &LdapConfig, password: &str) -> Result<ldap3::Ldap, String> {
    let url = check_url(&cfg.url)?;
    let plain = url.to_ascii_lowercase().starts_with("ldap://");
    let settings = LdapConnSettings::new()
        .set_conn_timeout(TIMEOUT)
        .set_starttls(plain && cfg.starttls.unwrap_or(true));
    let (conn, mut ldap) = LdapConnAsync::with_settings(settings, url)
        .await
        .map_err(|e| format!("Connexion à l'annuaire impossible : {e}"))?;
    ldap3::drive!(conn);
    let bind_dn = cfg.bind_dn.as_deref().map(str::trim).unwrap_or("");
    if !bind_dn.is_empty() {
        ldap.with_timeout(TIMEOUT)
            .simple_bind(bind_dn, password)
            .await
            .and_then(|r| r.success())
            .map_err(|e| format!("{AUTH_REFUSED} : {e}"))?;
    }
    Ok(ldap)
}

async fn search_uncached(cfg: &LdapConfig, query: &str, limit: usize, password: &str) -> Result<Vec<DirectoryEntry>, String> {
    let filter = build_filter(cfg.filter.as_deref(), query)?;
    let mut ldap = connect(cfg, password).await?;
    let limit = limit.clamp(1, MAX_RESULTS);
    let result = ldap
        .with_search_options(SearchOptions::new().sizelimit(limit as i32))
        .with_timeout(TIMEOUT)
        .search(cfg.base_dn.trim(), Scope::Subtree, &filter, ATTRS.to_vec())
        .await
        .map_err(|e| format!("Recherche dans l'annuaire impossible : {e}"))?;
    let _ = ldap.unbind().await;
    // 4 = sizeLimitExceeded : les premiers résultats suffisent.
    if !matches!(result.1.rc, 0 | 4) {
        return Err(format!("L'annuaire a refusé la recherche : {}", result.1));
    }
    let mut entries: Vec<DirectoryEntry> =
        result.0.into_iter().filter_map(|e| to_entry(&SearchEntry::construct(e))).take(limit).collect();
    entries.sort_by_key(|e| crate::address_book::fold(&e.name));
    Ok(entries)
}

type CacheMap = HashMap<(String, String), (Instant, Vec<DirectoryEntry>)>;

fn cache() -> &'static Mutex<CacheMap> {
    static CACHE: OnceLock<Mutex<CacheMap>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Recherche, avec un délai maximal et un cache de quelques minutes par requête.
pub async fn search(cfg: &LdapConfig, query: &str, limit: usize) -> Result<Vec<DirectoryEntry>, String> {
    let key = (format!("{}|{}|{:?}|{:?}", cfg.url, cfg.base_dn, cfg.bind_dn, cfg.filter), crate::address_book::fold(query.trim()));
    if let Some((at, hits)) = cache().lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
        if at.elapsed() < CACHE_TTL {
            return Ok(hits.clone());
        }
    }
    let hits = with_password(cfg, |password| async move {
        tokio::time::timeout(TIMEOUT + Duration::from_secs(1), search_uncached(cfg, query, limit, &password))
            .await
            .map_err(|_| "L'annuaire n'a pas répondu à temps.".to_string())?
    })
    .await?;
    let mut map = cache().lock().unwrap_or_else(|e| e.into_inner());
    map.retain(|_, (at, _)| at.elapsed() < CACHE_TTL);
    if map.len() >= CACHE_MAX {
        map.clear();
    }
    map.insert(key, (Instant::now(), hits.clone()));
    Ok(hits)
}

/// Complétion : adresses de l'annuaire, rien si l'annuaire est inactif ou en erreur.
pub async fn lookup(query: &str, limit: usize) -> Vec<AddressMatch> {
    let Some(cfg) = configured() else { return vec![] };
    if query.trim().chars().count() < 3 {
        return vec![];
    }
    match search(&cfg, query, limit).await {
        Ok(entries) => entries
            .into_iter()
            .flat_map(|e| {
                let name = e.name.clone();
                e.emails.into_iter().map(move |email| AddressMatch {
                    name: crate::address_book::display_name(&name, &email),
                    email,
                })
            })
            .take(limit)
            .collect(),
        Err(e) => {
            eprintln!("annuaire LDAP : {e}");
            vec![]
        }
    }
}

/// Vérifie une configuration (pas forcément enregistrée) : connexion,
/// authentification, puis lecture de la base.
pub async fn test(cfg: &LdapConfig) -> Result<String, String> {
    if cfg.base_dn.trim().is_empty() {
        return Err("Indiquez la base de recherche (base DN).".into());
    }
    build_filter(cfg.filter.as_deref(), "test")?;
    let run = |password: String| async move {
        let mut ldap = connect(cfg, &password).await?;
        let result = ldap
            .with_timeout(TIMEOUT)
            .search(cfg.base_dn.trim(), Scope::Base, "(objectClass=*)", vec!["1.1"])
            .await
            .map_err(|e| format!("Lecture de la base impossible : {e}"))?;
        let _ = ldap.unbind().await;
        if result.1.rc != 0 {
            return Err(format!("Base de recherche introuvable ou refusée : {}", result.1));
        }
        Ok(format!("Connexion réussie, base « {} » trouvée.", cfg.base_dn.trim()))
    };
    with_password(cfg, |password| async move {
        tokio::time::timeout(TIMEOUT + Duration::from_secs(1), run(password))
            .await
            .map_err(|_| "L'annuaire n'a pas répondu à temps.".to_string())?
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    #[test]
    fn filters_escape_the_query() {
        assert_eq!(
            build_filter(None, " dup ").unwrap(),
            "(&(mail=*)(|(cn=*dup*)(displayName=*dup*)(givenName=dup*)(sn=dup*)(mail=dup*)))"
        );
        assert_eq!(build_filter(Some("(uid={q})"), "*)(uid=*").unwrap(), r"(uid=\2a\29\28uid=\2a)");
        assert_eq!(build_filter(Some("(cn={q})"), r"a\b").unwrap(), r"(cn=a\5cb)");
        assert!(build_filter(Some("cn={q}"), "x").is_err());
        assert!(build_filter(Some("(cn=x)"), "x").is_err());
        assert_eq!(build_filter(Some("  "), "x").unwrap(), DEFAULT_FILTER.replace("{q}", "x"));
        assert!(check_url("http://x").is_err() && check_url(" LDAPS://x ").is_ok());
    }

    #[test]
    fn entries_need_an_address_and_get_a_name() {
        let entry = |attrs: &[(&str, &[&str])]| SearchEntry {
            dn: "uid=x,dc=test".into(),
            attrs: attrs.iter().map(|(k, v)| (k.to_string(), v.iter().map(|s| s.to_string()).collect())).collect(),
            bin_attrs: HashMap::new(),
        };
        assert!(to_entry(&entry(&[("cn", &["Sans adresse"])])).is_none());
        let e = to_entry(&entry(&[
            ("givenName", &["Anne"]),
            ("sn", &["Dumas"]),
            ("mail", &["anne@exemple.test", "ANNE@exemple.test", "pas-une-adresse"]),
            ("mobile", &["06"]),
            ("telephoneNumber", &["02"]),
            ("o", &["Exemple"]),
            ("ou", &["Recherche"]),
        ]))
        .unwrap();
        assert_eq!(e.name, "Anne Dumas");
        assert_eq!(e.emails, ["anne@exemple.test"]);
        assert_eq!(e.phones, ["02", "06"]);
        assert_eq!(e.org, "Exemple, Recherche");
        let e = to_entry(&entry(&[("cn", &["CN"]), ("displayName", &["Affiché"]), ("mail", &["a@b.test"])])).unwrap();
        assert_eq!(e.name, "Affiché");
    }

    // --- Faux serveur LDAP (BER minimal) ------------------------------------

    fn tlv(tag: u8, content: &[u8]) -> Vec<u8> {
        let mut out = vec![tag];
        let n = content.len();
        if n < 128 {
            out.push(n as u8);
        } else {
            let bytes: Vec<u8> = n.to_be_bytes().iter().copied().skip_while(|b| *b == 0).collect();
            out.push(0x80 | bytes.len() as u8);
            out.extend(bytes);
        }
        out.extend_from_slice(content);
        out
    }
    fn octets(s: &str) -> Vec<u8> {
        tlv(0x04, s.as_bytes())
    }
    fn message(id: &[u8], op: Vec<u8>) -> Vec<u8> {
        tlv(0x30, &[tlv(0x02, id), op].concat())
    }
    fn result(op: u8, code: u8) -> Vec<u8> {
        tlv(op, &[tlv(0x0a, &[code]), octets(""), octets("")].concat())
    }
    fn search_entry(dn: &str, attrs: &[(&str, &[&str])]) -> Vec<u8> {
        let list: Vec<u8> = attrs
            .iter()
            .flat_map(|(k, vals)| tlv(0x30, &[octets(k), tlv(0x31, &vals.iter().flat_map(|v| octets(v)).collect::<Vec<_>>())].concat()))
            .collect();
        tlv(0x64, &[octets(dn), tlv(0x30, &list)].concat())
    }

    /// Lit un message LDAP : (identifiant, code de l'opération, message brut).
    fn read_message(stream: &mut impl Read) -> Option<(Vec<u8>, u8, Vec<u8>)> {
        let mut head = [0u8; 2];
        stream.read_exact(&mut head).ok()?;
        let mut len = head[1] as usize;
        let mut raw = head.to_vec();
        if len & 0x80 != 0 {
            let mut bytes = vec![0u8; len & 0x7f];
            stream.read_exact(&mut bytes).ok()?;
            raw.extend(&bytes);
            len = bytes.iter().fold(0, |acc, b| acc << 8 | *b as usize);
        }
        let mut body = vec![0u8; len];
        stream.read_exact(&mut body).ok()?;
        raw.extend(&body);
        let id_len = body[1] as usize;
        Some((body[2..2 + id_len].to_vec(), body[2 + id_len], raw))
    }

    /// Serveur d'une connexion : accepte l'authentification `cn=lecteur` / `secret`,
    /// répond aux recherches avec deux personnes, et renvoie les requêtes reçues.
    fn fake_server() -> (String, std::thread::JoinHandle<Vec<Vec<u8>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("ldap://{}", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut seen = Vec::new();
            while let Some((id, op, raw)) = read_message(&mut stream) {
                seen.push(raw.clone());
                let reply = match op {
                    0x60 => {
                        let ok = raw.windows(10).any(|w| w == b"cn=lecteur") && raw.windows(6).any(|w| w == b"secret");
                        message(&id, result(0x61, if ok { 0 } else { 49 }))
                    }
                    0x63 => [
                        message(&id, search_entry("uid=anne,dc=test", &[("cn", &["Anne Dumas"]), ("mail", &["anne@exemple.test"]), ("o", &["Exemple"])])),
                        message(&id, search_entry("uid=bob,dc=test", &[("givenName", &["Bob"]), ("sn", &["Leroy"]), ("mail", &["bob@exemple.test", "b.leroy@exemple.test"])])),
                        message(&id, search_entry("uid=nomail,dc=test", &[("cn", &["Sans adresse"])])),
                        message(&id, result(0x65, 0)),
                    ]
                    .concat(),
                    _ => break, // unbind
                };
                stream.write_all(&reply).unwrap();
            }
            seen
        });
        (url, handle)
    }

    fn config(url: &str) -> LdapConfig {
        LdapConfig {
            enabled: Some(true),
            url: url.into(),
            base_dn: "dc=test".into(),
            bind_dn: Some("cn=lecteur,dc=test".into()),
            bind_password: Some("secret".into()),
            bind_password_command: None,
            filter: None,
            starttls: Some(false),
        }
    }

    #[tokio::test]
    async fn searches_a_directory_with_bind_and_escaped_filter() {
        let (url, server) = fake_server();
        let hits = search(&config(&url), "x*)(", 10).await.unwrap();
        assert_eq!(hits.iter().map(|h| h.name.as_str()).collect::<Vec<_>>(), ["Anne Dumas", "Bob Leroy"]);
        assert_eq!(hits[1].emails, ["bob@exemple.test", "b.leroy@exemple.test"]);
        assert_eq!(hits[0].org, "Exemple");
        let seen = server.join().unwrap();
        assert!(seen[0].windows(10).any(|w| w == b"cn=lecteur"), "bind d'abord");
        let request = &seen[1];
        // La saisie arrive comme une seule valeur littérale, pas comme du filtre.
        assert!(request.windows(4).any(|w| w == b"x*)("), "{request:?}");
        assert!(request.windows(7).any(|w| w == b"dc=test"));

        // Même requête : servie par le cache, sans nouvelle connexion.
        let again = search(&config(&url), "X*)(", 10).await.unwrap();
        assert_eq!(again, hits);
    }

    #[tokio::test]
    async fn bind_password_from_a_command() {
        let (url, server) = fake_server();
        let cfg = LdapConfig { bind_password: None, bind_password_command: Some("printf 'secret\\n'".into()), ..config(&url) };
        assert!(test(&cfg).await.unwrap().contains("Connexion réussie"));
        drop(server);
        let (url, _server) = fake_server();
        let cfg = LdapConfig { bind_password_command: Some("echo 'pas de clé' >&2; exit 2".into()), ..config(&url) };
        let err = test(&cfg).await.unwrap_err();
        assert!(err.contains("pas de clé"), "{err}");
    }

    #[tokio::test]
    async fn wrong_password_and_unreachable_server_are_errors() {
        let (url, server) = fake_server();
        let mut cfg = config(&url);
        cfg.bind_password = Some("faux".into());
        let err = test(&cfg).await.unwrap_err();
        assert!(err.contains("Authentification refusée"), "{err}");
        drop(server);

        let (url, _server) = fake_server();
        assert!(test(&config(&url)).await.unwrap().contains("Connexion réussie"));

        // Port fermé : erreur rapide, pas de blocage.
        let closed = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        let started = Instant::now();
        assert!(test(&config(&format!("ldap://{closed}"))).await.is_err());
        assert!(started.elapsed() < Duration::from_secs(5));
        assert!(test(&LdapConfig { url: "http://x".into(), base_dn: "dc=x".into(), ..Default::default() }).await.is_err());
    }
}
