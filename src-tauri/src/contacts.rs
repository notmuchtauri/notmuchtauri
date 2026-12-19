//! Carnet d'adresses : un dossier de vCards, un fichier `.vcf` par contact
//! (format « vdir », celui de khard et vdirsyncer : pointer ce dossier sur un
//! carnet vdirsyncer le synchronise en CardDAV).
//!
//! Les propriétés connues (FN, N, EMAIL, TEL, ORG, TITLE, NOTE, UID) sont
//! éditables ; les autres (photo, adresse, anniversaire…) sont gardées telles
//! quelles quand on modifie un contact, pour ne pas abîmer un fichier venu
//! d'ailleurs. Écriture atomique, fichiers en 0600.

use crate::notmuch::AddressMatch;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};
use std::time::SystemTime;

/// Taille maximale d'un fichier importé.
const MAX_IMPORT_BYTES: u64 = 20 * 1024 * 1024;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct Contact {
    /// Nom du fichier dans le dossier (vide pour une fiche pas encore enregistrée).
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub uid: String,
    #[serde(default)]
    pub full_name: String,
    #[serde(default)]
    pub emails: Vec<String>,
    #[serde(default)]
    pub phones: Vec<String>,
    #[serde(default)]
    pub org: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub note: String,
}

/// Une fiche lue : le contact et ce qu'on ne sait pas éditer.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Card {
    pub contact: Contact,
    pub version: String,
    /// Valeur brute de N (structurée), gardée tant que le nom ne change pas.
    pub n: Option<String>,
    /// Lignes (dépliées) des autres propriétés.
    pub extra: Vec<String>,
}

#[derive(Serialize, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub added: u32,
    pub updated: u32,
    pub skipped: u32,
}

// --- Format vCard ------------------------------------------------------------

/// Lignes logiques : repli (CRLF + espace ou tabulation) défait.
fn unfold(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for raw in text.split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if let Some(rest) = line.strip_prefix([' ', '\t']) {
            if let Some(last) = lines.last_mut() {
                last.push_str(rest);
                continue;
            }
        }
        if !line.is_empty() {
            lines.push(line.to_string());
        }
    }
    lines
}

/// `item1.EMAIL;TYPE=work:valeur` → ("EMAIL", "valeur"). Les `:` entre guillemets
/// (valeurs de paramètres) ne coupent pas.
fn split_line(line: &str) -> Option<(String, &str)> {
    let mut quoted = false;
    for (i, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            ':' if !quoted => {
                let head = &line[..i];
                let name = head.split(';').next().unwrap_or(head);
                let name = name.rsplit('.').next().unwrap_or(name);
                return Some((name.trim().to_ascii_uppercase(), &line[i + 1..]));
            }
            _ => {}
        }
    }
    None
}

fn unescape(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    let mut chars = v.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') | Some('N') => out.push('\n'),
                Some(other) => out.push(other),
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn escape(v: &str) -> String {
    v.replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\\', "\\\\")
        .replace(',', "\\,")
        .replace(';', "\\;")
        .replace('\n', "\\n")
}

/// Composantes d'une valeur structurée (N, ORG), `;` échappés compris.
fn components(v: &str) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut chars = v.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let Some(next) = chars.next() {
                    parts.last_mut().unwrap().push('\\');
                    parts.last_mut().unwrap().push(next);
                }
            }
            ';' => parts.push(String::new()),
            _ => parts.last_mut().unwrap().push(c),
        }
    }
    parts.into_iter().map(|p| unescape(&p).trim().to_string()).collect()
}

/// Une ligne de champ simple : sans retour à la ligne, espaces aux bords retirés.
fn one_line(v: &str) -> String {
    v.split(['\r', '\n']).map(str::trim).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ")
}

/// Lit toutes les fiches d'un texte vCard (un fichier peut en contenir plusieurs).
pub fn parse(text: &str) -> Vec<Card> {
    let mut cards = Vec::new();
    let mut current: Option<Card> = None;
    for line in unfold(text) {
        let Some((name, value)) = split_line(&line) else { continue };
        match (name.as_str(), current.as_mut()) {
            ("BEGIN", _) if value.trim().eq_ignore_ascii_case("VCARD") => current = Some(Card::default()),
            ("END", Some(_)) if value.trim().eq_ignore_ascii_case("VCARD") => {
                let mut card = current.take().unwrap();
                let c = &mut card.contact;
                if c.full_name.is_empty() {
                    // Pas de FN : depuis N (Prénom Nom), sinon la première adresse.
                    let n = card.n.as_deref().map(components).unwrap_or_default();
                    let given = n.get(1).cloned().unwrap_or_default();
                    let family = n.first().cloned().unwrap_or_default();
                    c.full_name = one_line(&format!("{given} {family}"));
                }
                if !c.full_name.is_empty() || !c.emails.is_empty() {
                    cards.push(card);
                }
            }
            (_, None) => {}
            (prop, Some(card)) => {
                let c = &mut card.contact;
                match prop {
                    "VERSION" => card.version = value.trim().to_string(),
                    "FN" => c.full_name = one_line(&unescape(value)),
                    "N" => card.n = Some(value.to_string()),
                    "EMAIL" => {
                        let email = one_line(&unescape(value)).trim_start_matches("mailto:").to_string();
                        if email.contains('@') && !c.emails.iter().any(|e| e.eq_ignore_ascii_case(&email)) {
                            c.emails.push(email);
                        }
                    }
                    "TEL" => {
                        let tel = one_line(&unescape(value)).trim_start_matches("tel:").to_string();
                        if !tel.is_empty() {
                            c.phones.push(tel);
                        }
                    }
                    "ORG" => c.org = components(value).into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", "),
                    "TITLE" => c.title = one_line(&unescape(value)),
                    "NOTE" => c.note = unescape(value),
                    "UID" => c.uid = value.trim().to_string(),
                    "PRODID" | "REV" => {}
                    _ => card.extra.push(line.clone()),
                }
            }
        }
    }
    cards
}

/// N déduit d'un nom complet : dernier mot = nom de famille.
fn derived_n(full_name: &str) -> String {
    let words: Vec<&str> = full_name.split_whitespace().collect();
    match words.split_last() {
        Some((family, given)) if !given.is_empty() => format!("{};{};;;", escape(family), escape(&given.join(" "))),
        Some((single, _)) => format!("{};;;;", escape(single)),
        None => ";;;;".into(),
    }
}

/// Écrit une fiche (CRLF, lignes repliées à 75 octets).
pub fn serialize(card: &Card) -> String {
    let c = &card.contact;
    let version = if card.version == "4.0" { "4.0" } else { "3.0" };
    let mut lines = vec![
        "BEGIN:VCARD".to_string(),
        format!("VERSION:{version}"),
        "PRODID:-//NotmuchTauri//Contacts//FR".to_string(),
        format!("UID:{}", one_line(&c.uid)),
        format!("FN:{}", escape(&one_line(&c.full_name))),
        format!("N:{}", card.n.clone().unwrap_or_else(|| derived_n(&c.full_name))),
    ];
    lines.extend(c.emails.iter().map(|e| format!("EMAIL:{}", escape(&one_line(e)))));
    lines.extend(c.phones.iter().map(|t| format!("TEL:{}", escape(&one_line(t)))));
    if !c.org.trim().is_empty() {
        lines.push(format!("ORG:{}", escape(&one_line(&c.org))));
    }
    if !c.title.trim().is_empty() {
        lines.push(format!("TITLE:{}", escape(&one_line(&c.title))));
    }
    if !c.note.trim().is_empty() {
        lines.push(format!("NOTE:{}", escape(c.note.trim())));
    }
    lines.extend(card.extra.iter().cloned());
    lines.push("END:VCARD".into());
    lines.iter().map(|l| crate::ics::fold(l)).collect::<Vec<_>>().join("\r\n") + "\r\n"
}

// --- Dossier -----------------------------------------------------------------

/// Dossier des contacts : celui des réglages, sinon `<données>/notmuchtauri/contacts`.
pub fn dir() -> Result<PathBuf, String> {
    let configured = crate::config::ConfigManager::load()
        .ok()
        .and_then(|c| c.contacts_dir)
        .map(|d| d.trim().to_string())
        .filter(|d| !d.is_empty());
    match configured {
        Some(d) => {
            let path = match d.strip_prefix("~/") {
                Some(rest) => dirs::home_dir().ok_or("HOME introuvable")?.join(rest),
                None => PathBuf::from(d),
            };
            if !path.is_absolute() {
                return Err(format!("Dossier des contacts : chemin absolu attendu ({})", path.display()));
            }
            Ok(path)
        }
        None => Ok(dirs::data_dir().ok_or("Dossier de données introuvable (XDG_DATA_HOME / HOME).")?.join("notmuchtauri").join("contacts")),
    }
}

/// Nom de fichier sûr d'une fiche (pas de séparateur, `.vcf`).
pub(crate) fn valid_id(id: &str) -> Result<&str, String> {
    let ok = id.ends_with(".vcf")
        && id.len() <= 200
        && !id.starts_with('.')
        && !id.contains(['/', '\\'])
        && !id.chars().any(|c| c.is_control());
    if ok { Ok(id) } else { Err(format!("Identifiant de contact invalide : {id}")) }
}

fn new_uid() -> String {
    use std::hash::{BuildHasher, Hasher};
    let nanos = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(nanos);
    format!("{:016x}-{:08x}", h.finish(), (nanos & 0xffff_ffff) as u32)
}

/// Nom de fichier pour un UID : ses caractères sûrs, sinon un nouvel identifiant.
pub(crate) fn file_for(uid: &str, dir: &Path) -> String {
    let safe: String = uid.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '@' | '.')).take(120).collect();
    let safe = safe.trim_start_matches('.');
    let base = if safe.is_empty() { new_uid() } else { safe.to_string() };
    let mut name = format!("{base}.vcf");
    let mut n = 1;
    while dir.join(&name).exists() {
        n += 1;
        name = format!("{base}-{n}.vcf");
    }
    name
}

/// Fiches du dossier (la première de chaque fichier), triées par nom.
pub fn load_all() -> Result<Vec<Card>, String> {
    let dir = dir()?;
    let entries = match std::fs::read_dir(&dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(format!("Lecture de {} : {e}", dir.display())),
    };
    let mut cards = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if valid_id(&name).is_err() {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(entry.path()) else { continue };
        if let Some(mut card) = parse(&text).into_iter().next() {
            card.contact.id = name;
            cards.push(card);
        }
    }
    cards.sort_by_key(|c| crate::address_book::fold(&c.contact.full_name));
    Ok(cards)
}

fn write_card(dir: &Path, card: &Card) -> Result<(), String> {
    crate::outbox::private_dir(dir)?;
    crate::outbox::write_private(&dir.join(&card.contact.id), serialize(card).as_bytes())?;
    invalidate();
    Ok(())
}

/// Champs saisis : nettoyés, adresses validées, doublons retirés.
fn clean(input: &Contact) -> Result<Contact, String> {
    let mut c = input.clone();
    c.full_name = one_line(&c.full_name);
    c.org = one_line(&c.org);
    c.title = one_line(&c.title);
    c.note = c.note.trim().to_string();
    let mut emails: Vec<String> = Vec::new();
    for e in c.emails.iter().map(|e| one_line(e)).filter(|e| !e.is_empty()) {
        let valid = e.split_once('@').is_some_and(|(u, d)| !u.is_empty() && !d.is_empty())
            && !e.contains(|ch: char| ch.is_whitespace() || "<>,;\"".contains(ch));
        if !valid {
            return Err(format!("Adresse invalide : {e}"));
        }
        if !emails.iter().any(|x| x.eq_ignore_ascii_case(&e)) {
            emails.push(e);
        }
    }
    c.emails = emails;
    c.phones = c.phones.iter().map(|p| one_line(p)).filter(|p| !p.is_empty()).collect();
    if c.full_name.is_empty() && c.emails.is_empty() {
        return Err("Un contact a besoin d'un nom ou d'une adresse.".into());
    }
    Ok(c)
}

/// Crée ou met à jour un contact ; les propriétés non éditables sont gardées.
pub fn save(input: &Contact) -> Result<Contact, String> {
    let dir = dir()?;
    let mut contact = clean(input)?;
    let mut card = Card { version: "3.0".into(), ..Default::default() };
    if contact.id.is_empty() {
        contact.uid = new_uid();
        contact.id = file_for(&contact.uid, &dir);
    } else {
        valid_id(&contact.id)?;
        let text = std::fs::read_to_string(dir.join(&contact.id)).map_err(|e| format!("Contact introuvable ({}) : {e}", contact.id))?;
        if let Some(old) = parse(&text).into_iter().next() {
            contact.uid = if old.contact.uid.is_empty() { new_uid() } else { old.contact.uid.clone() };
            card.version = old.version.clone();
            card.extra = old.extra;
            // N d'origine gardé tant que le nom complet ne change pas.
            if old.contact.full_name == contact.full_name {
                card.n = old.n;
            }
        }
    }
    card.contact = contact;
    write_card(&dir, &card)?;
    Ok(card.contact)
}

pub fn delete(id: &str) -> Result<(), String> {
    let path = dir()?.join(valid_id(id)?);
    std::fs::remove_file(&path).map_err(|e| format!("Suppression de {} : {e}", path.display()))?;
    invalidate();
    Ok(())
}

/// Ajoute à `into` ce que `from` apporte : adresses et téléphones en plus,
/// champs remplis s'ils étaient vides, propriétés inconnues nouvelles.
fn merge(into: &mut Card, from: Card) {
    let (a, b) = (&mut into.contact, from.contact);
    for e in b.emails {
        if !a.emails.iter().any(|x| x.eq_ignore_ascii_case(&e)) {
            a.emails.push(e);
        }
    }
    for p in b.phones {
        if !a.phones.contains(&p) {
            a.phones.push(p);
        }
    }
    for (field, value) in [(&mut a.full_name, b.full_name), (&mut a.org, b.org), (&mut a.title, b.title), (&mut a.note, b.note)] {
        if field.trim().is_empty() && !value.trim().is_empty() {
            *field = value;
        }
    }
    if into.n.is_none() {
        into.n = from.n;
    }
    for line in from.extra {
        if !into.extra.contains(&line) {
            into.extra.push(line);
        }
    }
}

/// Importe les fiches d'un fichier vCard : une fiche déjà connue (même UID ou
/// une adresse en commun) est complétée, les autres sont ajoutées.
pub fn import(path: &Path) -> Result<ImportReport, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("{} : {e}", path.display()))?;
    if meta.len() > MAX_IMPORT_BYTES {
        return Err("Fichier trop volumineux (20 Mo maximum).".into());
    }
    let bytes = std::fs::read(path).map_err(|e| format!("{} : {e}", path.display()))?;
    let text = String::from_utf8_lossy(&bytes);
    let incoming = parse(&text);
    if incoming.is_empty() {
        return Err("Aucune fiche vCard dans ce fichier.".into());
    }
    let dir = dir()?;
    let mut existing = load_all()?;
    let mut report = ImportReport::default();
    for card in incoming {
        let known = existing.iter().position(|old| {
            (!card.contact.uid.is_empty() && old.contact.uid == card.contact.uid)
                || old.contact.emails.iter().any(|e| card.contact.emails.iter().any(|x| x.eq_ignore_ascii_case(e)))
        });
        match known {
            Some(i) => {
                let before = existing[i].clone();
                merge(&mut existing[i], card);
                if existing[i] != before {
                    write_card(&dir, &existing[i])?;
                    report.updated += 1;
                } else {
                    report.skipped += 1;
                }
            }
            None => {
                let mut card = card;
                if card.contact.uid.is_empty() {
                    card.contact.uid = new_uid();
                }
                match clean(&card.contact) {
                    Ok(mut c) => {
                        c.id = file_for(&c.uid, &dir);
                        card.contact = c;
                        write_card(&dir, &card)?;
                        existing.push(card);
                        report.added += 1;
                    }
                    Err(_) => report.skipped += 1,
                }
            }
        }
    }
    Ok(report)
}

/// Écrit les fiches choisies (toutes si `ids` est vide) dans un fichier .vcf.
pub fn export(path: &Path, ids: &[String]) -> Result<u32, String> {
    let cards: Vec<Card> = load_all()?
        .into_iter()
        .filter(|c| ids.is_empty() || ids.contains(&c.contact.id))
        .collect();
    let text: String = cards.iter().map(serialize).collect();
    std::fs::write(path, text).map_err(|e| format!("Écriture de {} : {e}", path.display()))?;
    Ok(cards.len() as u32)
}

// --- Complétion -----------------------------------------------------------------

/// Contacts en mémoire, relus quand le dossier change (ajout, suppression ou
/// écriture atomique, y compris par vdirsyncer).
/// Dossier lu, sa date de modification, et ses contacts.
type Cached = Option<(PathBuf, Option<SystemTime>, Vec<Contact>)>;

fn cache() -> &'static RwLock<Cached> {
    static CACHE: OnceLock<RwLock<Cached>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(None))
}

pub(crate) fn invalidate() {
    *cache().write().unwrap_or_else(|e| e.into_inner()) = None;
}

fn current() -> Vec<Contact> {
    let Ok(dir) = dir() else { return vec![] };
    let mtime = std::fs::metadata(&dir).and_then(|m| m.modified()).ok();
    if let Some((d, m, contacts)) = cache().read().unwrap_or_else(|e| e.into_inner()).as_ref() {
        if *d == dir && *m == mtime {
            return contacts.clone();
        }
    }
    let contacts: Vec<Contact> = load_all().unwrap_or_default().into_iter().map(|c| c.contact).collect();
    *cache().write().unwrap_or_else(|e| e.into_inner()) = Some((dir, mtime, contacts.clone()));
    contacts
}

/// Adresses des contacts qui correspondent : début de mot d'abord, puis le reste.
pub fn search(contacts: &[Contact], query: &str, limit: usize) -> Vec<AddressMatch> {
    use crate::address_book::fold;
    let q = fold(query.trim());
    if q.is_empty() {
        return vec![];
    }
    let mut hits: Vec<(u8, AddressMatch)> = Vec::new();
    for c in contacts {
        for email in &c.emails {
            let hay = fold(&format!("{} {} {}", c.full_name, email, c.org));
            if !hay.contains(&q) {
                continue;
            }
            let word_start = hay.split(|ch: char| !ch.is_alphanumeric()).any(|w| w.starts_with(&q));
            let name = crate::address_book::display_name(&c.full_name, email);
            hits.push((if word_start { 0 } else { 1 }, AddressMatch { name, email: email.clone() }));
        }
    }
    hits.sort_by_key(|(rank, _)| *rank);
    hits.into_iter().take(limit).map(|(_, m)| m).collect()
}

pub fn lookup(query: &str, limit: usize) -> Vec<AddressMatch> {
    search(&current(), query, limit)
}

/// Vrai si l'adresse est celle d'un contact.
pub fn has_email(email: &str) -> bool {
    current().iter().any(|c| c.emails.iter().any(|e| e.eq_ignore_ascii_case(email.trim())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::isolated_home;

    const KHARD: &str = "BEGIN:VCARD\r\nVERSION:3.0\r\nUID:abc-123\r\nFN:Hélène Martin\r\nN:Martin;Hélène;;;\r\n\
item1.EMAIL;TYPE=INTERNET,WORK:helene@example.org\r\nEMAIL;TYPE=HOME:h.martin@perso.example\r\nTEL;TYPE=CELL:+33 6 12 34 56 78\r\n\
ORG:Exemple\\, SA;Recherche\r\nTITLE:Ingénieure\r\nNOTE:Rencontrée au colloque\\nSalle B\\; 2e étage\r\n\
ADR;TYPE=WORK:;;1 rue de l'Exemple;Rennes;;35000;France\r\nPHOTO;ENCODING=b;TYPE=JPEG:AAAA\r\n BBBB\r\nEND:VCARD\r\n";

    #[test]
    fn parses_khard_cards_with_folding_escapes_and_unknown_properties() {
        let cards = parse(KHARD);
        assert_eq!(cards.len(), 1);
        let c = &cards[0].contact;
        assert_eq!(c.uid, "abc-123");
        assert_eq!(c.full_name, "Hélène Martin");
        assert_eq!(c.emails, ["helene@example.org", "h.martin@perso.example"]);
        assert_eq!(c.phones, ["+33 6 12 34 56 78"]);
        assert_eq!(c.org, "Exemple, SA, Recherche");
        assert_eq!(c.title, "Ingénieure");
        assert_eq!(c.note, "Rencontrée au colloque\nSalle B; 2e étage");
        assert_eq!(cards[0].extra.len(), 2, "{:?}", cards[0].extra);
        assert!(cards[0].extra[1].starts_with("PHOTO;ENCODING=b;TYPE=JPEG:AAAABBBB"));
    }

    #[test]
    fn serialize_round_trips_and_keeps_unknown_properties() {
        let mut card = parse(KHARD).remove(0);
        card.contact.note = "Ligne 1\nLigne 2, avec ; et \\".into();
        let text = serialize(&card);
        assert!(text.starts_with("BEGIN:VCARD\r\nVERSION:3.0\r\n"));
        assert!(text.ends_with("END:VCARD\r\n"));
        assert!(text.split("\r\n").all(|l| l.len() <= 75), "{text}");
        assert!(text.contains("N:Martin;Hélène;;;\r\n"));
        assert!(text.contains("ADR;TYPE=WORK:;;1 rue de l'Exemple;Rennes;;35000;France"));
        let back = parse(&text).remove(0);
        assert_eq!(back.contact, card.contact);
        assert_eq!(back.extra, card.extra);
    }

    #[test]
    fn several_cards_and_missing_fn_or_n() {
        let text = "BEGIN:VCARD\nVERSION:4.0\nN:Dupont;Jean;;;\nEMAIL:jean@example.org\nEND:VCARD\n\
BEGIN:VCARD\nVERSION:3.0\nEMAIL:mailto:role@example.org\nEND:VCARD\nBEGIN:VCARD\nVERSION:3.0\nNOTE:vide\nEND:VCARD\n";
        let cards = parse(text);
        assert_eq!(cards.len(), 2);
        assert_eq!(cards[0].contact.full_name, "Jean Dupont");
        assert_eq!(cards[0].version, "4.0");
        assert_eq!(cards[1].contact.emails, ["role@example.org"]);
        assert_eq!(derived_n("Anne Marie Dumas"), "Dumas;Anne Marie;;;");
        assert_eq!(derived_n("Cher"), "Cher;;;;");
    }

    #[test]
    fn ids_cannot_leave_the_folder() {
        for bad in ["../x.vcf", "a/b.vcf", ".hidden.vcf", "x.txt", "", "a\nb.vcf"] {
            assert!(valid_id(bad).is_err(), "{bad:?}");
        }
        assert!(valid_id("abc-123.vcf").is_ok());
    }

    #[test]
    fn save_import_export_and_search_in_an_isolated_home() {
        let env = isolated_home("contacts");
        let dir = env.dir.join(".local/share/notmuchtauri/contacts");

        // Création, puis modification qui garde ADR et PHOTO d'un fichier khard.
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("abc-123.vcf"), KHARD).unwrap();
        let mut helene = load_all().unwrap().remove(0).contact;
        helene.title = "Directrice".into();
        helene.emails.push("HELENE@example.org".into()); // doublon, ignoré
        let saved = save(&helene).unwrap();
        assert_eq!(saved.emails.len(), 2);
        let text = std::fs::read_to_string(dir.join("abc-123.vcf")).unwrap();
        assert!(text.contains("TITLE:Directrice") && text.contains("ADR;TYPE=WORK") && text.contains("PHOTO;"), "{text}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(dir.join("abc-123.vcf")).unwrap().permissions().mode() & 0o777, 0o600);
        }

        let bob = save(&Contact { full_name: "Bob Leroy".into(), emails: vec!["bob@example.org".into()], ..Default::default() }).unwrap();
        assert!(bob.id.ends_with(".vcf") && !bob.uid.is_empty());
        assert!(save(&Contact { emails: vec!["pas une adresse".into()], ..Default::default() }).is_err());
        assert!(save(&Contact::default()).is_err());
        assert!(save(&Contact { id: "../evil.vcf".into(), full_name: "x".into(), ..Default::default() }).is_err());

        // Complétion : contacts relus après écriture, accents ignorés.
        let emails = |q: &str| lookup(q, 10).into_iter().map(|m| m.email).collect::<Vec<_>>();
        assert_eq!(emails("hel"), ["helene@example.org", "h.martin@perso.example"]);
        assert_eq!(emails("lero"), ["bob@example.org"]);
        assert!(has_email("BOB@example.org") && !has_email("nobody@example.org"));

        // Import : Bob complété (même adresse), Carole ajoutée, fiche vide ignorée.
        let import_file = env.dir.join("import.vcf");
        std::fs::write(&import_file, "BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Robert Leroy\r\nEMAIL:bob@example.org\r\nTEL:0102030405\r\nEND:VCARD\r\n\
BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Carole\r\nEMAIL:carole@example.org\r\nEND:VCARD\r\n\
BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Bob Leroy\r\nEMAIL:bob@example.org\r\nEND:VCARD\r\n").unwrap();
        let report = import(&import_file).unwrap();
        assert_eq!(report, ImportReport { added: 1, updated: 1, skipped: 1 });
        let all = load_all().unwrap();
        assert_eq!(all.len(), 3);
        let bob_now = all.iter().find(|c| c.contact.uid == bob.uid).unwrap();
        assert_eq!(bob_now.contact.full_name, "Bob Leroy", "le nom existant est gardé");
        assert_eq!(bob_now.contact.phones, ["0102030405"]);
        assert!(import(&env.dir.join("absent.vcf")).is_err());

        // Export : tout, ou la sélection.
        let out = env.dir.join("export.vcf");
        assert_eq!(export(&out, &[]).unwrap(), 3);
        assert_eq!(parse(&std::fs::read_to_string(&out).unwrap()).len(), 3);
        assert_eq!(export(&out, std::slice::from_ref(&bob.id)).unwrap(), 1);

        delete(&bob.id).unwrap();
        assert!(!has_email("bob@example.org"));
        assert!(delete("../x.vcf").is_err());
    }
}
