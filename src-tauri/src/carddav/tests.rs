use super::*;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::Arc;

// --- Faux serveur CardDAV (HTTP/1.1, une requête par connexion) -----------------

const BOOK: &str = "/dav/addressbooks/alice/contacts/";
const AUTH: &str = "Basic YWxpY2U6c2VjcmV0"; // alice:secret

#[derive(Default)]
struct Server {
    cards: BTreeMap<String, (String, String)>, // chemin → (etag, vCard)
    next: u32,
    fail_put_once: bool,
    no_report: bool,
    requests: Vec<String>,
}

impl Server {
    fn put(&mut self, path: &str, body: &str) -> String {
        self.next += 1;
        let etag = format!("\"e{}\"", self.next);
        self.cards.insert(path.to_string(), (etag.clone(), body.to_string()));
        etag
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn multistatus(responses: &str) -> String {
    format!(r#"<?xml version="1.0"?><D:multistatus xmlns:D="DAV:" xmlns:C="urn:ietf:params:xml:ns:carddav">{responses}</D:multistatus>"#)
}

fn ok_props(href: &str, props: &str) -> String {
    format!("<D:response><D:href>{href}</D:href><D:propstat><D:prop>{props}</D:prop><D:status>HTTP/1.1 200 OK</D:status></D:propstat></D:response>")
}

fn handle(server: &mut Server, method: &str, path: &str, headers: &HashMap<String, String>, body: &str) -> (u16, Vec<(String, String)>, String) {
    server.requests.push(format!("{method} {path}"));
    if headers.get("authorization").map(String::as_str) != Some(AUTH) {
        return (401, vec![], String::new());
    }
    let header = |k: &str| headers.get(k).cloned();
    match (method, path) {
        (_, "/.well-known/carddav") => (301, vec![("Location".into(), "/dav/".into())], String::new()),
        ("PROPFIND", "/dav/") => (207, vec![], multistatus(&ok_props("/dav/", "<D:current-user-principal><D:href>/dav/principals/alice/</D:href></D:current-user-principal><D:resourcetype><D:collection/></D:resourcetype>"))),
        ("PROPFIND", "/dav/principals/alice/") => (207, vec![], multistatus(&ok_props("/dav/principals/alice/", "<C:addressbook-home-set><D:href>/dav/addressbooks/alice/</D:href></C:addressbook-home-set>"))),
        ("PROPFIND", "/dav/addressbooks/alice/") => (207, vec![], multistatus(&[
            ok_props("/dav/addressbooks/alice/", "<D:resourcetype><D:collection/></D:resourcetype>"),
            ok_props(BOOK, "<D:resourcetype><D:collection/><C:addressbook/></D:resourcetype><D:displayname>Contacts &amp; amis</D:displayname>"),
            ok_props("/dav/addressbooks/alice/agenda/", "<D:resourcetype><D:collection/></D:resourcetype>"),
        ].concat())),
        ("PROPFIND", BOOK) => {
            let mut r = ok_props(BOOK, "<D:resourcetype><D:collection/><C:addressbook/></D:resourcetype><D:getetag>\"col\"</D:getetag>");
            for (p, (etag, _)) in &server.cards {
                r.push_str(&ok_props(p, &format!("<D:getetag>{}</D:getetag><D:resourcetype/>", esc(etag))));
            }
            (207, vec![], multistatus(&r))
        }
        ("REPORT", BOOK) => {
            if server.no_report {
                return (501, vec![], String::new());
            }
            let mut r = String::new();
            for href in body.split("<d:href>").skip(1).filter_map(|s| s.split("</d:href>").next()) {
                if let Some((etag, card)) = server.cards.get(href) {
                    r.push_str(&ok_props(href, &format!("<D:getetag>{}</D:getetag><C:address-data>{}</C:address-data>", esc(etag), esc(card))));
                }
            }
            (207, vec![], multistatus(&r))
        }
        ("GET" | "HEAD", p) => match server.cards.get(p) {
            Some((etag, card)) => (200, vec![("ETag".into(), etag.clone())], if method == "GET" { card.clone() } else { String::new() }),
            None => (404, vec![], String::new()),
        },
        ("PUT", p) => {
            let current = server.cards.get(p).map(|c| c.0.clone());
            let refused = std::mem::take(&mut server.fail_put_once)
                || header("if-none-match").is_some() && current.is_some()
                || header("if-match").is_some_and(|m| Some(m) != current);
            if refused {
                return (412, vec![], String::new());
            }
            let etag = server.put(p, body);
            (201, vec![("ETag".into(), etag)], String::new())
        }
        ("DELETE", p) => {
            let current = server.cards.get(p).map(|c| c.0.clone());
            if header("if-match").is_some_and(|m| Some(m) != current) {
                return (412, vec![], String::new());
            }
            server.cards.remove(p);
            (204, vec![], String::new())
        }
        _ => (405, vec![], String::new()),
    }
}

fn start() -> (String, Arc<Mutex<Server>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let server = Arc::new(Mutex::new(Server::default()));
    let shared = server.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                continue;
            }
            let mut parts = line.split_whitespace();
            let (method, path) = (parts.next().unwrap_or("").to_string(), parts.next().unwrap_or("").to_string());
            let mut headers = HashMap::new();
            loop {
                let mut h = String::new();
                reader.read_line(&mut h).unwrap();
                let h = h.trim_end();
                if h.is_empty() {
                    break;
                }
                if let Some((k, v)) = h.split_once(':') {
                    headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
                }
            }
            let len: usize = headers.get("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
            let mut body = vec![0u8; len];
            reader.read_exact(&mut body).unwrap();
            let (status, extra, body) = handle(&mut shared.lock().unwrap(), &method, &path, &headers, &String::from_utf8_lossy(&body));
            let mut resp = format!("HTTP/1.1 {status} X\r\nConnection: close\r\nContent-Length: {}\r\n", body.len());
            for (k, v) in extra {
                resp.push_str(&format!("{k}: {v}\r\n"));
            }
            resp.push_str("\r\n");
            if method != "HEAD" {
                resp.push_str(&body);
            }
            let _ = stream.write_all(resp.as_bytes());
        }
    });
    (url, server)
}

fn card(uid: &str, name: &str) -> String {
    format!("BEGIN:VCARD\r\nVERSION:3.0\r\nUID:{uid}\r\nFN:{name}\r\nEMAIL:{uid}@exemple.test\r\nEND:VCARD\r\n")
}

fn config(url: &str) -> CardDavConfig {
    CardDavConfig {
        enabled: Some(true),
        url: url.into(),
        username: "alice".into(),
        password: Some("secret".into()),
        password_command: None,
        addressbook_url: Some(format!("{url}{BOOK}")),
    }
}

fn read(dir: &Path, file: &str) -> String {
    std::fs::read_to_string(dir.join(file)).unwrap_or_default()
}

// --- Tests -------------------------------------------------------------------------

#[tokio::test]
async fn discovers_the_address_books_through_well_known() {
    let (url, server) = start();
    let books = discover(&CardDavConfig { url: format!("{url}/"), ..config(&url) }).await.unwrap();
    assert_eq!(books, [AddressBook { url: format!("{url}{BOOK}"), name: "Contacts & amis".into() }]);
    // Directement l'adresse d'un carnet : il est reconnu tel quel.
    let books = discover(&CardDavConfig { url: format!("{url}{BOOK}"), ..config(&url) }).await.unwrap();
    assert_eq!(books.len(), 1);
    assert!(server.lock().unwrap().requests.iter().any(|r| r == "PROPFIND /.well-known/carddav"));

    let err = discover(&CardDavConfig { password: Some("faux".into()), ..config(&url) }).await.unwrap_err();
    assert!(err.contains("refusé"), "{err}");
    assert!(discover(&CardDavConfig { url: "http://exemple.test/".into(), ..config(&url) }).await.is_err());
}

#[tokio::test]
async fn two_way_sync_with_conflicts_and_deletions() {
    let env = crate::test_support::isolated_home("carddav-sync");
    let dir = env.dir.join("contacts");
    std::fs::create_dir_all(&dir).unwrap();
    let (url, server) = start();
    let cfg = config(&url);
    let path = |f: &str| format!("{BOOK}{f}");
    {
        let mut s = server.lock().unwrap();
        s.put(&path("anne.vcf"), &card("anne", "Anne Dumas"));
        s.put(&path("carole.vcf"), &card("carole", "Carole (serveur)"));
    }
    std::fs::write(dir.join("bob.vcf"), card("bob", "Bob Leroy")).unwrap();
    std::fs::write(dir.join("c-local.vcf"), card("carole", "Carole (local)")).unwrap();

    // 1. Premier passage : Anne et Carole reçues, Bob envoyé, Carole reliée par UID (conflit gardé).
    let r = sync_dir(&cfg, &dir).await.unwrap();
    assert_eq!((r.received, r.sent, r.conflicts), (2, 1, 1), "{r:?}");
    assert!(read(&dir, "anne.vcf").contains("Anne Dumas"));
    assert!(read(&dir, "c-local.vcf").contains("Carole (serveur)"));
    assert!(!dir.join("carole.vcf").exists());
    assert_eq!(std::fs::read_dir(dir.join(CONFLICTS_DIR)).unwrap().count(), 1);
    assert!(server.lock().unwrap().cards.contains_key(&path("bob.vcf")));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(dir.join(STATE_FILE)).unwrap().permissions().mode() & 0o777, 0o600);
    }

    // 2. Rien n'a changé : rien à faire.
    assert_eq!(sync_dir(&cfg, &dir).await.unwrap(), SyncReport::default());

    // 3. Modification locale envoyée (If-Match), modification distante reçue.
    std::fs::write(dir.join("anne.vcf"), card("anne", "Anne Dumas-Martin")).unwrap();
    server.lock().unwrap().put(&path("bob.vcf"), &card("bob", "Robert Leroy"));
    let r = sync_dir(&cfg, &dir).await.unwrap();
    assert_eq!((r.sent, r.received, r.conflicts), (1, 1, 0), "{r:?}");
    assert!(server.lock().unwrap().cards[&path("anne.vcf")].1.contains("Anne Dumas-Martin"));
    assert!(read(&dir, "bob.vcf").contains("Robert Leroy"));

    // 4. Modifiée des deux côtés : version du serveur, version locale gardée à part.
    std::fs::write(dir.join("anne.vcf"), card("anne", "Anne (ici)")).unwrap();
    server.lock().unwrap().put(&path("anne.vcf"), &card("anne", "Anne (là-bas)"));
    let r = sync_dir(&cfg, &dir).await.unwrap();
    assert_eq!((r.conflicts, r.received, r.sent), (1, 1, 0), "{r:?}");
    assert!(read(&dir, "anne.vcf").contains("Anne (là-bas)"));

    // 5. Refus 412 à l'envoi (modifiée ailleurs entre-temps) : conflit, rien d'écrasé.
    std::fs::write(dir.join("anne.vcf"), card("anne", "Anne (refusée)")).unwrap();
    server.lock().unwrap().fail_put_once = true;
    let r = sync_dir(&cfg, &dir).await.unwrap();
    assert_eq!((r.conflicts, r.sent), (1, 0), "{r:?}");
    assert!(read(&dir, "anne.vcf").contains("Anne (là-bas)"));

    // 6. Suppressions dans les deux sens.
    std::fs::remove_file(dir.join("anne.vcf")).unwrap();
    server.lock().unwrap().cards.remove(&path("bob.vcf"));
    let r = sync_dir(&cfg, &dir).await.unwrap();
    assert_eq!((r.deleted_remote, r.deleted_local), (1, 1), "{r:?}");
    assert!(!server.lock().unwrap().cards.contains_key(&path("anne.vcf")));
    assert!(!dir.join("bob.vcf").exists());

    // 7. Serveur sans REPORT : téléchargement par GET.
    {
        let mut s = server.lock().unwrap();
        s.no_report = true;
        s.put(&path("dan%20b.vcf"), &card("dan", "Dan"));
    }
    let r = sync_dir(&cfg, &dir).await.unwrap();
    assert_eq!(r.received, 1, "{r:?}");
    assert!(read(&dir, "dan b.vcf").contains("FN:Dan"));
    assert_eq!(sync_dir(&cfg, &dir).await.unwrap(), SyncReport::default());
}

#[tokio::test]
async fn password_from_a_command_is_retried_once_when_refused() {
    let env = crate::test_support::isolated_home("carddav-passcmd");
    let (url, server) = start();
    // Premier appel : mauvais mot de passe (gardé en cache) ; le suivant, le bon.
    let marker = env.dir.join("deja");
    let command = format!("if [ -f '{0}' ]; then printf 'secret\\n'; else touch '{0}'; printf 'faux'; fi", marker.display());
    let cfg = CardDavConfig { password: Some("ignoré".into()), password_command: Some(command), ..config(&url) };
    let books = discover(&cfg).await.unwrap();
    assert_eq!(books.len(), 1);
    let unauthorized = server.lock().unwrap().requests.len();
    // Le bon mot de passe est maintenant en mémoire : plus de nouvel essai.
    sync_dir(&cfg, &env.dir.join("contacts")).await.unwrap();
    assert!(server.lock().unwrap().requests.len() > unauthorized);

    let failing = CardDavConfig { password_command: Some("exit 1".into()), ..config(&url) };
    let err = discover(&failing).await.unwrap_err();
    assert!(err.contains("commande du mot de passe a échoué"), "{err}");
}

#[test]
fn card_urls_stay_inside_the_address_book() {
    let book = Url::parse("https://dav.exemple.test/books/alice/").unwrap();
    assert!(card_url(&book, "/books/alice/a.vcf").is_ok());
    assert!(card_url(&book, "a.vcf").is_ok());
    assert!(card_url(&book, "../bob/a.vcf").is_err());
    assert!(card_url(&book, "https://ailleurs.test/books/alice/a.vcf").is_err());
    assert!(card_url(&book, "/books/alice/").is_err());
    assert!(check_url("http://localhost:5232/").is_ok());
    assert!(check_url("http://dav.exemple.test/").is_err());
    assert!(check_url("ftp://dav.exemple.test/").is_err());
}

#[test]
fn multistatus_ignores_prefixes_and_failed_propstats() {
    let xml = br#"<?xml version="1.0"?>
<multistatus xmlns="DAV:" xmlns:card="urn:ietf:params:xml:ns:carddav">
  <response><href>/b/a.vcf</href>
    <propstat><prop><getetag>"1"</getetag><card:address-data><![CDATA[BEGIN:VCARD
FN:A &amp; B
END:VCARD]]></card:address-data></prop><status>HTTP/1.1 200 OK</status></propstat>
    <propstat><prop><displayname/></prop><status>HTTP/1.1 404 Not Found</status></propstat>
  </response>
  <response><href>/b/c.vcf</href><propstat><prop><getetag>&quot;2&quot;</getetag></prop><status>HTTP/1.1 200 OK</status></propstat></response>
</multistatus>"#;
    let rs = parse_multistatus(xml).unwrap();
    assert_eq!(rs.len(), 2);
    assert_eq!(rs[0].href, "/b/a.vcf");
    assert_eq!(rs[0].props["getetag"].text, "\"1\"");
    assert!(rs[0].props["address-data"].text.contains("FN:A &amp; B"), "CDATA gardé tel quel");
    assert!(!rs[0].props.contains_key("displayname"));
    assert_eq!(rs[1].props["getetag"].text, "\"2\"");
    assert_eq!(percent_decode("dan%20b.vcf"), "dan b.vcf");
    assert_eq!(percent_decode("100%"), "100%");
}
