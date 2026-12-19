//! Synchronisation CardDAV (RFC 6352) du dossier des contacts, dans les deux sens.
//!
//! - Découverte (RFC 6764) : `/.well-known/carddav`, `current-user-principal`,
//!   `addressbook-home-set`, puis les carnets du compte.
//! - Synchronisation : ETag de chaque fiche (`PROPFIND`), téléchargement groupé
//!   (`addressbook-multiget`), envoi conditionnel (`If-Match` / `If-None-Match`)
//!   pour ne jamais écraser une modification faite ailleurs.
//! - L'état (URL, ETag et empreinte de chaque fiche) est dans
//!   `.carddav-state.json` du dossier des contacts. Une fiche modifiée des deux
//!   côtés garde la version du serveur ; la version locale est copiée dans
//!   `conflicts/`.
//!
//! HTTPS obligatoire (sauf `localhost`), réponses de taille limitée, et les URL
//! de fiches doivent rester sous le carnet choisi.

use quick_xml::events::Event;
use quick_xml::Reader;
use reqwest::{Method, StatusCode, Url};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

const MAX_RESPONSE: usize = 50 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(30);
const MULTIGET_BATCH: usize = 100;
const STATE_FILE: &str = ".carddav-state.json";
pub const CONFLICTS_DIR: &str = "conflicts";

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct CardDavConfig {
    #[serde(default)]
    pub enabled: Option<bool>,
    /// Adresse du serveur (ou directement du carnet).
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: Option<String>,
    /// Commande qui affiche le mot de passe (remplace `password`).
    #[serde(default)]
    pub password_command: Option<String>,
    /// Carnet choisi après « Découvrir ».
    #[serde(default)]
    pub addressbook_url: Option<String>,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AddressBook {
    pub url: String,
    pub name: String,
}

#[derive(Serialize, Debug, Clone, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SyncReport {
    pub received: u32,
    pub sent: u32,
    pub deleted_local: u32,
    pub deleted_remote: u32,
    pub conflicts: u32,
    pub errors: Vec<String>,
}

#[derive(Serialize, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct SyncStatus {
    /// Secondes depuis l'époque Unix.
    pub last_sync: Option<i64>,
    pub report: Option<SyncReport>,
    pub error: Option<String>,
    pub running: bool,
    /// Vrai si une synchronisation est configurée et active.
    pub configured: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
struct Item {
    href: String,
    etag: String,
    hash: String,
}

#[derive(Serialize, Deserialize, Debug, Default)]
struct State {
    addressbook: String,
    /// Fichier local → fiche distante.
    items: BTreeMap<String, Item>,
}

// --- Configuration -----------------------------------------------------------

pub fn configured() -> Option<CardDavConfig> {
    let cfg = crate::config::ConfigManager::load().ok()?.carddav?;
    (cfg.enabled == Some(true) && cfg.addressbook_url.as_deref().is_some_and(|u| !u.trim().is_empty())).then_some(cfg)
}

/// URL vérifiée : HTTPS, ou HTTP vers la machine locale.
fn check_url(url: &str) -> Result<Url, String> {
    let url = Url::parse(url.trim()).map_err(|e| format!("URL CardDAV invalide ({url}) : {e}"))?;
    let local = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]" | "::1"));
    match url.scheme() {
        "https" => Ok(url),
        "http" if local => Ok(url),
        _ => Err("URL CardDAV : https:// attendu (http:// seulement pour localhost).".into()),
    }
}

/// Collection : l'URL finit par `/`.
fn as_collection(mut url: Url) -> Url {
    if !url.path().ends_with('/') {
        let path = format!("{}/", url.path());
        url.set_path(&path);
    }
    url
}

// --- HTTP ---------------------------------------------------------------------

struct Dav {
    client: reqwest::Client,
    username: String,
    password: String,
}

struct Reply {
    status: StatusCode,
    etag: Option<String>,
    location: Option<String>,
    body: Vec<u8>,
}

impl Dav {
    fn new(cfg: &CardDavConfig, password: String) -> Result<Self, String> {
        let client = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .connect_timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .user_agent("NotmuchTauri-CardDAV")
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Dav { client, username: cfg.username.trim().to_string(), password })
    }

    async fn send(&self, method: &str, url: &Url, headers: &[(&str, &str)], body: Option<Vec<u8>>) -> Result<Reply, String> {
        check_url(url.as_str())?;
        let method = Method::from_bytes(method.as_bytes()).map_err(|e| e.to_string())?;
        let mut req = self.client.request(method, url.clone());
        if !self.username.is_empty() {
            req = req.basic_auth(&self.username, Some(&self.password));
        }
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        if let Some(body) = body {
            req = req.body(body);
        }
        let mut resp = req.send().await.map_err(|e| format!("{} : {e}", url))?;
        let header = |name: &str| resp.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_string);
        let (status, etag, location) = (resp.status(), header("etag"), header("location"));
        let mut body = Vec::new();
        while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
            if body.len() + chunk.len() > MAX_RESPONSE {
                return Err(format!("{url} : réponse trop volumineuse"));
            }
            body.extend_from_slice(&chunk);
        }
        if status == StatusCode::UNAUTHORIZED {
            return Err(AUTH_REFUSED.into());
        }
        Ok(Reply { status, etag, location, body })
    }

    /// PROPFIND, en suivant quelques redirections (découverte `.well-known`).
    async fn propfind(&self, url: &Url, depth: &str, props: &str) -> Result<(Url, Vec<DavResponse>), String> {
        let body = format!(
            r#"<?xml version="1.0" encoding="utf-8"?><d:propfind xmlns:d="DAV:" xmlns:card="urn:ietf:params:xml:ns:carddav"><d:prop>{props}</d:prop></d:propfind>"#
        );
        let mut url = url.clone();
        for _ in 0..5 {
            let reply = self
                .send("PROPFIND", &url, &[("Depth", depth), ("Content-Type", "application/xml; charset=utf-8")], Some(body.clone().into_bytes()))
                .await?;
            if reply.status.is_redirection() {
                let next = reply.location.ok_or("Redirection sans destination")?;
                url = check_url(url.join(&next).map_err(|e| e.to_string())?.as_str())?;
                continue;
            }
            if reply.status.as_u16() != 207 {
                return Err(format!("{url} : PROPFIND refusé ({})", reply.status));
            }
            return Ok((url, parse_multistatus(&reply.body)?));
        }
        Err("Trop de redirections".into())
    }
}

// --- XML ----------------------------------------------------------------------

#[derive(Debug, Default, Clone)]
struct PropValue {
    text: String,
    hrefs: Vec<String>,
    children: Vec<String>,
}

#[derive(Debug, Default, Clone)]
struct DavResponse {
    href: String,
    /// Propriétés trouvées (statut 200), par nom local.
    props: HashMap<String, PropValue>,
}

fn local(name: &[u8]) -> String {
    let name = String::from_utf8_lossy(name);
    name.rsplit(':').next().unwrap_or(&name).to_string()
}

/// `multistatus` → réponses ; les espaces de noms sont ignorés (noms locaux).
fn parse_multistatus(xml: &[u8]) -> Result<Vec<DavResponse>, String> {
    let mut reader = Reader::from_reader(xml);
    let mut buf = Vec::new();
    let mut stack: Vec<String> = Vec::new();
    let mut out = Vec::new();
    let mut resp: Option<DavResponse> = None;
    let mut propstat: Vec<(String, PropValue)> = Vec::new();
    let mut status_ok = true;
    let mut text = String::new();
    loop {
        let ev = reader.read_event_into(&mut buf).map_err(|e| format!("Réponse XML illisible : {e}"))?;
        match ev {
            Event::Start(e) => {
                let name = local(e.local_name().as_ref());
                match (stack.last().map(String::as_str), name.as_str()) {
                    (_, "response") => resp = Some(DavResponse::default()),
                    (_, "propstat") => {
                        propstat.clear();
                        status_ok = true;
                    }
                    (Some("prop"), _) => propstat.push((name.clone(), PropValue::default())),
                    _ => {}
                }
                // Enfant direct d'une propriété (ex. <addressbook/> dans resourcetype).
                if stack.len() >= 2 && stack[stack.len() - 2] == "prop" {
                    if let Some((_, v)) = propstat.last_mut() {
                        v.children.push(name.clone());
                    }
                }
                stack.push(name);
                text.clear();
            }
            Event::Empty(e) => {
                let name = local(e.local_name().as_ref());
                if stack.last().map(String::as_str) == Some("prop") {
                    propstat.push((name, PropValue::default()));
                } else if stack.len() >= 2 && stack[stack.len() - 2] == "prop" {
                    if let Some((_, v)) = propstat.last_mut() {
                        v.children.push(name);
                    }
                }
            }
            Event::Text(t) => text.push_str(&t.decode().map_err(|e| e.to_string())?),
            Event::CData(t) => text.push_str(&String::from_utf8_lossy(&t.into_inner())),
            Event::GeneralRef(r) => {
                if r.is_char_ref() {
                    if let Ok(Some(c)) = r.resolve_char_ref() {
                        text.push(c);
                    }
                } else {
                    let name = r.decode().map_err(|e| e.to_string())?;
                    text.push_str(match name.as_ref() {
                        "lt" => "<",
                        "gt" => ">",
                        "amp" => "&",
                        "apos" => "'",
                        "quot" => "\"",
                        _ => "",
                    });
                }
            }
            Event::End(_) => {
                let name = stack.pop().unwrap_or_default();
                let parent = stack.last().map(String::as_str);
                match (parent, name.as_str()) {
                    (Some("response"), "href") => {
                        if let Some(r) = resp.as_mut() {
                            r.href = text.trim().to_string();
                        }
                    }
                    (Some("propstat"), "status") => status_ok = text.contains(" 200"),
                    (_, "propstat") => {
                        if status_ok {
                            if let Some(r) = resp.as_mut() {
                                r.props.extend(propstat.drain(..));
                            }
                        }
                    }
                    (_, "response") => out.extend(resp.take()),
                    (Some(_), "href") if stack.iter().any(|s| s == "prop") => {
                        if let Some((_, v)) = propstat.last_mut() {
                            v.hrefs.push(text.trim().to_string());
                        }
                    }
                    (Some("prop"), _) => {
                        if let Some((_, v)) = propstat.last_mut() {
                            if v.text.is_empty() {
                                v.text = text.clone();
                            }
                        }
                    }
                    _ => {}
                }
                text.clear();
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    Ok(out)
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

// --- Découverte ------------------------------------------------------------------

fn is_addressbook(r: &DavResponse) -> bool {
    r.props.get("resourcetype").is_some_and(|v| v.children.iter().any(|c| c == "addressbook"))
}

fn first_href(r: &[DavResponse], prop: &str) -> Option<String> {
    r.iter().find_map(|x| x.props.get(prop).and_then(|v| v.hrefs.first().cloned()))
}

const AUTH_REFUSED: &str = "Identifiant ou mot de passe refusé par le serveur CardDAV.";

/// Mot de passe (enregistré ou donné par la commande) puis `f` ; si le serveur
/// le refuse et qu'il vient d'une commande, elle est relancée une fois.
async fn with_password<T, F, Fut>(cfg: &CardDavConfig, f: F) -> Result<T, String>
where
    F: Fn(String) -> Fut,
    Fut: std::future::Future<Output = Result<T, String>>,
{
    let command = cfg.password_command.as_deref();
    let password = crate::secret::resolve(cfg.password.as_deref(), command).await?;
    match f(password).await {
        Err(e) if e == AUTH_REFUSED && crate::secret::forget(command) => {
            f(crate::secret::resolve(None, command).await?).await
        }
        other => other,
    }
}

/// Carnets du compte, à partir de l'adresse du serveur ou d'un carnet.
pub async fn discover(cfg: &CardDavConfig) -> Result<Vec<AddressBook>, String> {
    with_password(cfg, |password| discover_with(cfg, password)).await
}

async fn discover_with(cfg: &CardDavConfig, password: String) -> Result<Vec<AddressBook>, String> {
    let dav = Dav::new(cfg, password)?;
    let mut start = check_url(&cfg.url)?;
    const PROPS: &str = "<d:current-user-principal/><d:resourcetype/><d:displayname/><card:addressbook-home-set/>";
    if start.path() == "/" || start.path().is_empty() {
        start = start.join("/.well-known/carddav").map_err(|e| e.to_string())?;
    }
    let (base, rs) = dav.propfind(&start, "0", PROPS).await?;
    if let Some(r) = rs.iter().find(|r| is_addressbook(r)) {
        return Ok(vec![book(&base, r)?]);
    }
    let home = match first_href(&rs, "addressbook-home-set") {
        Some(h) => h,
        None => {
            let principal = first_href(&rs, "current-user-principal").ok_or("Le serveur n'indique ni carnet ni utilisateur (current-user-principal).")?;
            let url = base.join(&principal).map_err(|e| e.to_string())?;
            let (_, rs) = dav.propfind(&url, "0", PROPS).await?;
            first_href(&rs, "addressbook-home-set").ok_or("Le serveur n'indique pas où sont les carnets (addressbook-home-set).")?
        }
    };
    let home = as_collection(base.join(&home).map_err(|e| e.to_string())?);
    let (base, rs) = dav.propfind(&home, "1", "<d:resourcetype/><d:displayname/>").await?;
    let books: Vec<AddressBook> = rs.iter().filter(|r| is_addressbook(r)).filter_map(|r| book(&base, r).ok()).collect();
    if books.is_empty() {
        return Err("Aucun carnet d'adresses sur ce compte.".into());
    }
    Ok(books)
}

fn book(base: &Url, r: &DavResponse) -> Result<AddressBook, String> {
    let url = as_collection(base.join(&r.href).map_err(|e| e.to_string())?);
    let name = r.props.get("displayname").map(|v| v.text.trim().to_string()).filter(|s| !s.is_empty());
    let name = name.unwrap_or_else(|| url.path().trim_end_matches('/').rsplit('/').next().unwrap_or("").to_string());
    Ok(AddressBook { url: url.to_string(), name })
}

// --- Synchronisation ---------------------------------------------------------------

/// Empreinte FNV-1a 64 bits (stable d'une version à l'autre).
fn hash(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// URL d'une fiche du carnet, refusée si elle sort du carnet ou du serveur.
fn card_url(book: &Url, href: &str) -> Result<Url, String> {
    let url = book.join(href).map_err(|e| e.to_string())?;
    if url.origin() != book.origin() || !url.path().starts_with(book.path()) || url.path() == book.path() {
        return Err(format!("Fiche hors du carnet ignorée : {href}"));
    }
    Ok(url)
}

fn load_state(dir: &Path) -> State {
    std::fs::read_to_string(dir.join(STATE_FILE)).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn save_state(dir: &Path, state: &State) -> Result<(), String> {
    crate::outbox::write_private(&dir.join(STATE_FILE), serde_json::to_string_pretty(state).map_err(|e| e.to_string())?.as_bytes())
}

/// Fichiers `.vcf` du dossier (hors conflits) et leur contenu.
fn local_files(dir: &Path) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let mut files = BTreeMap::new();
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(files),
        Err(e) => return Err(format!("Lecture de {} : {e}", dir.display())),
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if crate::contacts::valid_id(&name).is_ok() && entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
            if let Ok(bytes) = std::fs::read(entry.path()) {
                files.insert(name, bytes);
            }
        }
    }
    Ok(files)
}

fn uid_of(bytes: &[u8]) -> Option<String> {
    crate::contacts::parse(&String::from_utf8_lossy(bytes)).into_iter().next().map(|c| c.contact.uid).filter(|u| !u.is_empty())
}

/// Nom de fichier local pour une fiche distante.
fn file_name_for(href: &str, bytes: &[u8], dir: &Path, taken: &HashSet<String>) -> String {
    let base = href.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    let base = percent_decode(base);
    if crate::contacts::valid_id(&base).is_ok() && !taken.contains(&base) && !dir.join(&base).exists() {
        return base;
    }
    crate::contacts::file_for(&uid_of(bytes).unwrap_or_default(), dir)
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Some(b) = std::str::from_utf8(&bytes[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

struct Sync<'a> {
    dav: Dav,
    book: Url,
    dir: &'a Path,
    state: State,
    report: SyncReport,
}

impl Sync<'_> {
    fn write_local(&mut self, file: &str, bytes: &[u8]) -> Result<(), String> {
        crate::outbox::private_dir(self.dir)?;
        crate::outbox::write_private(&self.dir.join(file), bytes)
    }

    /// Garde la version locale d'une fiche en conflit dans `conflicts/`.
    fn keep_conflict(&mut self, file: &str, bytes: &[u8]) -> Result<(), String> {
        let dir = self.dir.join(CONFLICTS_DIR);
        crate::outbox::private_dir(&dir)?;
        let stamp = crate::outbox::now();
        crate::outbox::write_private(&dir.join(format!("{}-{stamp}.vcf", file.trim_end_matches(".vcf"))), bytes)?;
        self.report.conflicts += 1;
        Ok(())
    }

    /// Télécharge des fiches : `addressbook-multiget`, sinon GET une par une.
    async fn fetch(&mut self, hrefs: &[String]) -> Result<HashMap<String, (String, Vec<u8>)>, String> {
        let mut out = HashMap::new();
        for chunk in hrefs.chunks(MULTIGET_BATCH) {
            let list: String = chunk
                .iter()
                .filter_map(|h| card_url(&self.book, h).ok())
                .map(|u| format!("<d:href>{}</d:href>", xml_escape(u.path())))
                .collect();
            let body = format!(
                r#"<?xml version="1.0" encoding="utf-8"?><card:addressbook-multiget xmlns:d="DAV:" xmlns:card="urn:ietf:params:xml:ns:carddav"><d:prop><d:getetag/><card:address-data/></d:prop>{list}</card:addressbook-multiget>"#
            );
            let reply = self
                .dav
                .send("REPORT", &self.book, &[("Depth", "1"), ("Content-Type", "application/xml; charset=utf-8")], Some(body.into_bytes()))
                .await?;
            if reply.status.as_u16() == 207 {
                for r in parse_multistatus(&reply.body)? {
                    let (Some(etag), Some(data)) = (r.props.get("getetag"), r.props.get("address-data")) else { continue };
                    if let Ok(url) = card_url(&self.book, &r.href) {
                        out.insert(url.path().to_string(), (etag.text.trim().to_string(), data.text.clone().into_bytes()));
                    }
                }
            }
            // Fiches absentes de la réponse (ou REPORT non pris en charge) : GET.
            for href in chunk {
                let Ok(url) = card_url(&self.book, href) else { continue };
                if out.contains_key(url.path()) {
                    continue;
                }
                let reply = self.dav.send("GET", &url, &[], None).await?;
                if reply.status.is_success() {
                    out.insert(url.path().to_string(), (reply.etag.unwrap_or_default(), reply.body));
                } else {
                    self.report.errors.push(format!("{} : {}", url.path(), reply.status));
                }
            }
        }
        Ok(out)
    }

    /// Envoie une fiche ; renvoie le nouvel ETag, ou None si le serveur a refusé
    /// la condition (412 : modifiée ou créée ailleurs entre-temps).
    async fn put(&mut self, url: &Url, bytes: &[u8], if_match: Option<&str>) -> Result<Option<String>, String> {
        let cond = match if_match {
            Some(etag) => ("If-Match", etag.to_string()),
            None => ("If-None-Match", "*".to_string()),
        };
        let reply = self
            .dav
            .send("PUT", url, &[("Content-Type", "text/vcard; charset=utf-8"), (cond.0, cond.1.as_str())], Some(bytes.to_vec()))
            .await?;
        if reply.status == StatusCode::PRECONDITION_FAILED {
            return Ok(None);
        }
        if !reply.status.is_success() {
            return Err(format!("Envoi de {} refusé ({})", url.path(), reply.status));
        }
        self.report.sent += 1;
        match reply.etag {
            Some(etag) => Ok(Some(etag)),
            // Pas d'ETag : le serveur a peut-être réécrit la fiche ; on la relit.
            None => Ok(Some(self.dav.send("HEAD", url, &[], None).await?.etag.unwrap_or_default())),
        }
    }

    async fn run(&mut self) -> Result<(), String> {
        let (_, listing) = self.dav.propfind(&self.book, "1", "<d:getetag/><d:resourcetype/>").await?;
        let mut remote: HashMap<String, String> = HashMap::new();
        for r in listing {
            let is_collection = r.props.get("resourcetype").is_some_and(|v| v.children.iter().any(|c| c == "collection"));
            let Some(etag) = r.props.get("getetag") else { continue };
            if is_collection {
                continue;
            }
            if let Ok(url) = card_url(&self.book, &r.href) {
                remote.insert(url.path().to_string(), etag.text.trim().to_string());
            }
        }
        let mut local = local_files(self.dir)?;
        let mut to_fetch: Vec<(String, Option<String>)> = Vec::new(); // (href, fichier existant)
        let mut next = State { addressbook: self.state.addressbook.clone(), items: BTreeMap::new() };
        let known_hrefs: HashSet<String> = self.state.items.values().map(|i| i.href.clone()).collect();

        // 1. Fiches déjà synchronisées.
        for (file, item) in std::mem::take(&mut self.state.items) {
            let local_bytes = local.remove(&file);
            let local_changed = local_bytes.as_ref().map(|b| hash(b) != item.hash);
            let remote_etag = remote.get(&item.href).cloned();
            let url = match card_url(&self.book, &item.href) {
                Ok(u) => u,
                Err(e) => {
                    self.report.errors.push(e);
                    continue;
                }
            };
            match (local_bytes, remote_etag) {
                (None, None) => {}
                (None, Some(etag)) if etag == item.etag => {
                    let reply = self.dav.send("DELETE", &url, &[("If-Match", &item.etag)], None).await?;
                    if reply.status.is_success() || reply.status == StatusCode::NOT_FOUND {
                        self.report.deleted_remote += 1;
                    } else {
                        // Modifiée ailleurs entre-temps : elle revient.
                        to_fetch.push((item.href.clone(), Some(file)));
                    }
                }
                (None, Some(_)) => to_fetch.push((item.href.clone(), Some(file))),
                (Some(bytes), None) => {
                    if local_changed == Some(true) {
                        // Supprimée sur le serveur mais modifiée ici : on la renvoie.
                        if let Some(etag) = self.put(&url, &bytes, None).await? {
                            next.items.insert(file, Item { href: item.href, etag, hash: hash(&bytes) });
                        }
                    } else {
                        let _ = std::fs::remove_file(self.dir.join(&file));
                        self.report.deleted_local += 1;
                    }
                }
                (Some(bytes), Some(etag)) => {
                    let remote_changed = etag != item.etag;
                    match (local_changed == Some(true), remote_changed) {
                        (false, false) => {
                            next.items.insert(file, item);
                        }
                        (true, false) => match self.put(&url, &bytes, Some(&item.etag)).await? {
                            Some(etag) => {
                                next.items.insert(file, Item { href: item.href, etag, hash: hash(&bytes) });
                            }
                            None => {
                                self.keep_conflict(&file, &bytes)?;
                                to_fetch.push((item.href, Some(file)));
                            }
                        },
                        (false, true) => to_fetch.push((item.href, Some(file))),
                        (true, true) => {
                            self.keep_conflict(&file, &bytes)?;
                            to_fetch.push((item.href, Some(file)));
                        }
                    }
                }
            }
        }

        // 2. Nouvelles fiches du serveur.
        for href in remote.keys() {
            if !known_hrefs.contains(href) {
                to_fetch.push((href.clone(), None));
            }
        }
        let hrefs: Vec<String> = to_fetch.iter().map(|(h, _)| h.clone()).collect();
        let fetched = self.fetch(&hrefs).await?;
        // Fichiers locaux jamais synchronisés, par UID (pour les relier au serveur).
        let mut by_uid: HashMap<String, String> =
            local.iter().filter_map(|(f, b)| uid_of(b).map(|u| (u, f.clone()))).collect();
        let mut taken: HashSet<String> = next.items.keys().cloned().collect();
        taken.extend(local.keys().cloned());
        for (href, existing) in to_fetch {
            let Some((etag, bytes)) = fetched.get(&href) else { continue };
            let file = match existing {
                Some(f) => f,
                None => match uid_of(bytes).and_then(|u| by_uid.remove(&u)) {
                    Some(f) => {
                        // Même contact des deux côtés au premier passage : le serveur gagne.
                        let mine = local.remove(&f).unwrap_or_default();
                        if mine != *bytes {
                            self.keep_conflict(&f, &mine)?;
                        }
                        f
                    }
                    None => file_name_for(&href, bytes, self.dir, &taken),
                },
            };
            taken.insert(file.clone());
            self.write_local(&file, bytes)?;
            self.report.received += 1;
            next.items.insert(file, Item { href, etag: etag.clone(), hash: hash(bytes) });
        }

        // 3. Fiches locales jamais envoyées.
        for (file, bytes) in local {
            if next.items.contains_key(&file) {
                continue;
            }
            let url = match self.book.join(&file) {
                Ok(u) => u,
                Err(e) => {
                    self.report.errors.push(e.to_string());
                    continue;
                }
            };
            match self.put(&url, &bytes, None).await {
                Ok(Some(etag)) => {
                    next.items.insert(file, Item { href: url.path().to_string(), etag, hash: hash(&bytes) });
                }
                Ok(None) => self.report.errors.push(format!("{file} : une fiche du même nom existe déjà sur le serveur")),
                Err(e) => self.report.errors.push(e),
            }
        }
        self.state = next;
        Ok(())
    }
}

/// Synchronise le dossier `dir` avec le carnet de `cfg`.
pub async fn sync_dir(cfg: &CardDavConfig, dir: &Path) -> Result<SyncReport, String> {
    with_password(cfg, |password| sync_once(cfg, dir, password)).await
}

async fn sync_once(cfg: &CardDavConfig, dir: &Path, password: String) -> Result<SyncReport, String> {
    let book_url = cfg.addressbook_url.as_deref().ok_or("Choisissez un carnet (« Découvrir »).")?;
    let book = as_collection(check_url(book_url)?);
    let mut state = load_state(dir);
    if state.addressbook != book.as_str() {
        // Autre carnet : on repart de zéro (les fiches sont reliées par UID).
        state = State { addressbook: book.to_string(), items: BTreeMap::new() };
    }
    let mut sync = Sync { dav: Dav::new(cfg, password)?, book, dir, state, report: SyncReport::default() };
    let result = sync.run().await;
    // L'état est enregistré même après une erreur : ce qui a été fait reste acquis.
    if result.is_ok() || !sync.state.items.is_empty() {
        crate::outbox::private_dir(dir)?;
        save_state(dir, &sync.state)?;
    }
    crate::contacts::invalidate();
    result.map(|_| sync.report)
}

// --- Synchronisation de l'application (une à la fois) --------------------------------

fn status() -> &'static Mutex<SyncStatus> {
    static STATUS: OnceLock<Mutex<SyncStatus>> = OnceLock::new();
    STATUS.get_or_init(|| Mutex::new(SyncStatus::default()))
}

pub fn current_status() -> SyncStatus {
    let mut s = status().lock().unwrap_or_else(|e| e.into_inner()).clone();
    s.configured = configured().is_some();
    s
}

/// Synchronise le carnet configuré ; `Ok(None)` si une synchronisation tourne déjà.
pub async fn sync_now() -> Result<Option<SyncReport>, String> {
    let cfg = configured().ok_or("Synchronisation CardDAV non configurée (réglages).")?;
    {
        let mut s = status().lock().unwrap_or_else(|e| e.into_inner());
        if s.running {
            return Ok(None);
        }
        s.running = true;
    }
    let result = match crate::contacts::dir() {
        Ok(dir) => sync_dir(&cfg, &dir).await,
        Err(e) => Err(e),
    };
    let mut s = status().lock().unwrap_or_else(|e| e.into_inner());
    s.running = false;
    s.last_sync = Some(crate::outbox::now());
    match &result {
        Ok(r) => {
            s.report = Some(r.clone());
            s.error = None;
        }
        Err(e) => s.error = Some(e.clone()),
    }
    result.map(Some)
}

#[cfg(test)]
mod tests;
