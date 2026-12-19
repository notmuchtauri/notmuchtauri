//! IPC contract tests: commands are invoked through Tauri's mock runtime with the
//! same JSON the frontend sends, and the JSON responses are checked.
//!
//! External binaries are mocked by putting a fake executable first in `PATH`
//! (see docs/arch/testing.md); the user's HOME and config are never touched.

use serde_json::{json, Value};
use std::fs;
use std::path::Path;
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{get_ipc_response, mock_builder, mock_context, noop_assets, MockRuntime, INVOKE_KEY};
use tauri::webview::InvokeRequest;
use tauri::{WebviewWindow, WebviewWindowBuilder};

use crate::test_support::{fake_notmuch, isolated_home};

const SEARCH_JSON: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/notmuch/search.json"));

fn webview() -> WebviewWindow<MockRuntime> {
    let app = mock_builder()
        .invoke_handler(tauri::generate_handler![
            crate::get_config,
            crate::save_config,
            crate::search_messages,
            crate::get_message_part_bytes,
            crate::send_ics_email,
            crate::set_list_favorite,
            crate::set_image_sender_trusted,
            crate::draft_save,
            crate::draft_load,
            crate::draft_delete
        ])
        .build(mock_context(noop_assets()))
        .expect("failed to build mock app");
    WebviewWindowBuilder::new(&app, "main", Default::default()).build().unwrap()
}

fn invoke(webview: &WebviewWindow<MockRuntime>, cmd: &str, args: Value) -> Result<Value, Value> {
    get_ipc_response(
        webview,
        InvokeRequest {
            cmd: cmd.into(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: "tauri://localhost".parse().unwrap(),
            body: InvokeBody::Json(args),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_string(),
        },
    )
    .map(|body| body.deserialize::<Value>().unwrap())
}

#[test]
fn get_config_returns_defaults_with_frontend_field_names() {
    let _env = isolated_home("ipc-get-config");
    let cfg = invoke(&webview(), "get_config", json!({})).unwrap();
    for key in ["limit", "accounts", "calendaremail", "maildir_stores", "shortcuts", "llm"] {
        assert!(cfg.get(key).is_some(), "missing field {key} in {cfg}");
    }
    assert_eq!(cfg["calendaremail"], Value::Null);
}

#[test]
fn save_config_then_get_config_round_trips() {
    let env = isolated_home("ipc-save-config");
    let wv = webview();
    let sent = json!({
        "limit": 50,
        "rmtmmail": "tasks@example.org",
        "accounts": [{"id": "w", "label": "Work", "email": "me@example.org", "sent_folder": "Sent"}],
        "shortcuts": [{"shortcut": "\\sumup", "text": "Résume"}]
    });
    invoke(&wv, "save_config", json!({ "config": sent })).unwrap();
    assert!(Path::new(&env.dir).join(".config/notmuchtauri/config.json").exists());

    let cfg = invoke(&wv, "get_config", json!({})).unwrap();
    assert_eq!(cfg["limit"], 50);
    assert_eq!(cfg["rmtmmail"], "tasks@example.org");
    assert_eq!(cfg["accounts"][0]["email"], "me@example.org");
    assert_eq!(cfg["accounts"][0]["is_default"], true);
    assert_eq!(cfg["shortcuts"][0]["shortcut"], "\\sumup");
}

#[test]
fn favorite_lists_are_stored_and_survive_a_settings_save() {
    let env = isolated_home("ipc-favorite-lists");
    let wv = webview();
    let file = Path::new(&env.dir).join(".config/notmuchtauri/config.json");
    // Written to a missing config file: only the favorites, nothing derived from rc files.
    let favs = invoke(&wv, "set_list_favorite", json!({ "tag": "lists/b.example.org", "favorite": true })).unwrap();
    assert_eq!(favs, json!(["lists/b.example.org"]));
    invoke(&wv, "set_list_favorite", json!({ "tag": "lists/a.example.org", "favorite": true })).unwrap();
    invoke(&wv, "set_list_favorite", json!({ "tag": "lists/a.example.org", "favorite": true })).unwrap();
    let favs = invoke(&wv, "set_list_favorite", json!({ "tag": "lists/c.example.org", "favorite": true })).unwrap();
    assert_eq!(favs, json!(["lists/a.example.org", "lists/b.example.org", "lists/c.example.org"]));
    let favs = invoke(&wv, "set_list_favorite", json!({ "tag": "lists/b.example.org", "favorite": false })).unwrap();
    assert_eq!(favs, json!(["lists/a.example.org", "lists/c.example.org"]));
    assert!(invoke(&wv, "set_list_favorite", json!({ "tag": "inbox", "favorite": true })).is_err());
    assert!(invoke(&wv, "set_list_favorite", json!({ "tag": "lists/x\" or tag:y", "favorite": true })).is_err());

    // The Settings window does not send them: they are kept.
    invoke(&wv, "save_config", json!({ "config": { "limit": 50, "accounts": [] } })).unwrap();
    let cfg = invoke(&wv, "get_config", json!({})).unwrap();
    assert_eq!(cfg["favorite_lists"], json!(["lists/a.example.org", "lists/c.example.org"]));
    assert_eq!(cfg["limit"], 50);
    let stored: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(stored["favorite_lists"], json!(["lists/a.example.org", "lists/c.example.org"]));
}

#[test]
fn trusted_image_senders_are_stored_and_survive_a_save_without_them() {
    let _env = isolated_home("ipc-trusted-images");
    let wv = webview();
    // Absent from an existing config: images blocked, nobody trusted.
    invoke(&wv, "save_config", json!({ "config": { "limit": 50, "accounts": [] } })).unwrap();
    let cfg = invoke(&wv, "get_config", json!({})).unwrap();
    assert_eq!(cfg["remote_images"], Value::Null);
    assert_eq!(cfg["trusted_image_senders"], Value::Null);

    let set = |email: &str, trusted: bool| invoke(&wv, "set_image_sender_trusted", json!({ "email": email, "trusted": trusted }));
    assert_eq!(set(" News@Shop.Example ", true).unwrap(), json!(["news@shop.example"]));
    set("alice@example.org", true).unwrap();
    assert_eq!(set("news@shop.example", true).unwrap(), json!(["alice@example.org", "news@shop.example"]));
    assert_eq!(set("alice@example.org", false).unwrap(), json!(["news@shop.example"]));
    for bad in ["", "nobody", "a b@example.org", "x@y.org>, z@w.org"] {
        assert!(set(bad, true).is_err(), "{bad:?}");
    }

    // A save that does not send them keeps them; one that does replaces them.
    invoke(&wv, "save_config", json!({ "config": { "limit": 50, "remote_images": "allow" } })).unwrap();
    let cfg = invoke(&wv, "get_config", json!({})).unwrap();
    assert_eq!(cfg["trusted_image_senders"], json!(["news@shop.example"]));
    assert_eq!(cfg["remote_images"], "allow");
    invoke(&wv, "save_config", json!({ "config": { "limit": 50, "trusted_image_senders": [] } })).unwrap();
    assert_eq!(invoke(&wv, "get_config", json!({})).unwrap()["trusted_image_senders"], json!([]));
}

#[test]
fn signatures_are_optional_and_survive_a_save() {
    let _env = isolated_home("ipc-signatures");
    let wv = webview();
    // Config d'avant : pas de signature, signature au-dessus de la citation.
    invoke(&wv, "save_config", json!({ "config": { "limit": 50,
        "accounts": [{ "id": "w", "label": "Work", "email": "me@example.org" }] } })).unwrap();
    let cfg = invoke(&wv, "get_config", json!({})).unwrap();
    assert_eq!(cfg["accounts"][0]["signature"], Value::Null);
    assert_eq!(cfg["signature_below_quote"], Value::Null);

    let signature = "Alice Martin\nÉquipe Projets — Exemple\n+33 1 23 45 67 89";
    invoke(&wv, "save_config", json!({ "config": { "limit": 50, "signature_below_quote": true,
        "accounts": [{ "id": "w", "label": "Work", "email": "me@example.org", "signature": signature }] } })).unwrap();
    let cfg = invoke(&wv, "get_config", json!({})).unwrap();
    assert_eq!(cfg["accounts"][0]["signature"], signature);
    assert_eq!(cfg["signature_below_quote"], true);
}

#[test]
fn save_config_rejects_malformed_payload() {
    let _env = isolated_home("ipc-save-bad");
    let err = invoke(&webview(), "save_config", json!({ "config": { "limit": "many" } })).unwrap_err();
    assert!(err.as_str().unwrap_or_default().contains("config"), "{err}");
}

#[test]
fn llm_api_key_never_reaches_the_frontend_and_survives_saves() {
    let env = isolated_home("ipc-llm-key");
    let wv = webview();
    let file = Path::new(&env.dir).join(".config/notmuchtauri/config.json");
    let llm = json!({ "api_url": "https://api.example.com/v1/chat/completions", "api_key": "sk-secret", "model": "gpt-test" });
    invoke(&wv, "save_config", json!({ "config": { "limit": 50, "llm": llm } })).unwrap();

    // get_config masks a non-empty key, the file keeps the real one.
    let cfg = invoke(&wv, "get_config", json!({})).unwrap();
    assert_eq!(cfg["llm"]["api_key"], crate::config::MASKED_API_KEY);
    let stored: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(stored["llm"]["api_key"], "sk-secret");

    // The Settings window saves the masked key back: the stored one is kept.
    invoke(&wv, "save_config", json!({ "config": cfg })).unwrap();
    let stored: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(stored["llm"]["api_key"], "sk-secret");

    // A new key replaces the stored one (and is masked on the way out).
    let llm = json!({ "api_url": "https://api.example.com/v1/chat/completions", "api_key": "sk-new", "model": "gpt-test" });
    invoke(&wv, "save_config", json!({ "config": { "limit": 50, "llm": llm } })).unwrap();
    let stored: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(stored["llm"]["api_key"], "sk-new");
    assert_eq!(invoke(&wv, "get_config", json!({})).unwrap()["llm"]["api_key"], crate::config::MASKED_API_KEY);
}

#[cfg(unix)]
#[test]
fn search_messages_maps_notmuch_output() {
    let mut env = isolated_home("ipc-search");
    let fixture = env.dir.join("search.json");
    fs::write(&fixture, SEARCH_JSON).unwrap();
    let script = format!(
        "case \"$1\" in count) echo 2 ;; search) echo \"$@\" > \"{args}\"; cat \"{fixture}\" ;; *) exit 2 ;; esac",
        args = env.dir.join("args").display(),
        fixture = fixture.display()
    );
    fake_notmuch(&mut env, &script);

    let res = invoke(
        &webview(),
        "search_messages",
        json!({ "query": "tag:inbox", "limit": 10, "sort": "newest-first", "offset": 20 }),
    )
    .unwrap();

    let args = fs::read_to_string(env.dir.join("args")).unwrap();
    assert_eq!(args.trim(), "search --format=json --limit 10 --sort newest-first --offset 20 tag:inbox");

    assert_eq!(res["total"], 2);
    let msgs = res["messages"].as_array().unwrap();
    assert_eq!(msgs.len(), 2);
    assert_eq!(msgs[0]["id"], "0000000000000001");
    assert_eq!(msgs[0]["from"], "Alice| Bob");
    assert_eq!(msgs[0]["date"], "Today 09:00");
    // T-01 / T-02: flags derived from notmuch tags.
    assert_eq!((msgs[0]["is_read"].as_bool(), msgs[0]["has_attachments"].as_bool()), (Some(true), Some(true)));
    assert_eq!((msgs[1]["is_read"].as_bool(), msgs[1]["has_attachments"].as_bool()), (Some(false), Some(false)));
}

#[cfg(unix)]
#[test]
fn search_messages_reports_notmuch_failure() {
    let mut env = isolated_home("ipc-search-fail");
    fake_notmuch(
        &mut env,
        "case \"$1\" in count) echo 0 ;; *) echo 'database locked' >&2; exit 1 ;; esac",
    );
    let err = invoke(&webview(), "search_messages", json!({ "query": "*" })).unwrap_err();
    let msg = err.as_str().unwrap();
    assert!(msg.contains("La recherche notmuch a échoué") && msg.contains("database locked"), "{msg}");
}

#[cfg(unix)]
#[test]
fn get_message_part_bytes_returns_raw_binary() {
    let mut env = isolated_home("ipc-part-bytes");
    // Non-UTF-8 bytes must survive the IPC round trip untouched.
    fake_notmuch(
        &mut env,
        r#"[ "$3" = "--part=3" ] && [ "$4" = "id:\"m@x\"" ] && printf '%%PDF-\377\000\001' || exit 1"#,
    );
    let body = get_ipc_response(
        &webview(),
        InvokeRequest {
            cmd: "get_message_part_bytes".into(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: "tauri://localhost".parse().unwrap(),
            body: InvokeBody::Json(json!({ "messageId": "m@x", "partId": 3 })),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_string(),
        },
    )
    .unwrap();
    match body {
        tauri::ipc::InvokeResponseBody::Raw(bytes) => assert_eq!(bytes, b"%PDF-\xff\x00\x01"),
        other => panic!("expected raw bytes, got {other:?}"),
    }
}

#[cfg(unix)]
#[test]
fn send_ics_email_uses_default_account_as_sender_and_organizer() {
    use std::os::unix::fs::PermissionsExt;
    let mut env = isolated_home("ipc-send-ics");
    let wv = webview();
    let config = json!({
        "limit": 50,
        "accounts": [
            {"id": "perso", "label": "Perso", "email": "me@home.example.org", "sent_folder": "Home/Sent"},
            {"id": "w", "label": "Work", "email": "me@example.org", "sent_folder": "Work/Sent", "is_default": true}
        ]
    });
    invoke(&wv, "save_config", json!({ "config": config })).unwrap();

    // Fake msmtp records its arguments and the message; fake notmuch accepts `insert`.
    let out = env.dir.join("msmtp-out");
    fake_notmuch(&mut env, "cat > /dev/null; exit 0");
    let exe = env.dir.join("bin").join("msmtp");
    fs::write(&exe, format!("#!/bin/sh\necho \"$@\" > {0}.args\ncat > {0}.eml\n", out.display())).unwrap();
    fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();

    let event = json!({
        "summary": "Point, suivi", "location": "", "description": "Bonjour",
        "start": "2026-12-22T13:00:00.000Z", "end": "2026-12-22T14:00:00.000Z"
    });
    invoke(&wv, "send_ics_email", json!({
        "toAddresses": ["cal@example.org"], "subject": "Invitation : Point", "body": "Bonjour",
        "event": event, "sentfolder": "Sent"
    }))
    .unwrap();

    let args = fs::read_to_string(out.with_extension("args")).unwrap();
    assert_eq!(args.trim(), "-a w -- cal@example.org");
    let eml = fs::read_to_string(out.with_extension("eml")).unwrap();
    assert!(eml.contains("From: me@example.org"), "{eml}");
    assert!(!eml.contains("votre_email"), "{eml}");
    let ics_b64: String = eml
        .split("text/calendar")
        .nth(1)
        .and_then(|part| part.split("\r\n\r\n").nth(1))
        .map(|b| b.split("\r\n--").next().unwrap().replace("\r\n", ""))
        .unwrap_or_default();
    use base64::Engine as _;
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(ics_b64.trim())
        .map(|b| String::from_utf8(b).unwrap())
        .unwrap_or_else(|_| eml.clone());
    assert!(decoded.contains("ORGANIZER:mailto:me@example.org\r\n"), "{decoded}");
    assert!(decoded.contains("SUMMARY:Point\\, suivi\r\n"), "{decoded}");
    assert!(decoded.contains("DTSTART:20261222T130000Z\r\n"), "{decoded}");
    assert!(!decoded.contains("LOCATION"), "{decoded}");
}

#[cfg(unix)]
#[test]
fn draft_save_inserts_a_new_version_removes_the_previous_one_and_reloads() {
    let mut env = isolated_home("ipc-drafts");
    let wv = webview();
    let dir = env.dir.clone();
    let show = concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/notmuch/show_thread.json");
    let old = dir.join("old-draft-file");
    fs::write(&old, "old").unwrap();
    // insert: garde le message ; show json : la fixture, avec le Message-ID inséré ;
    // show raw : le message inséré ; count : seuls les draft-* sont des brouillons.
    let script = format!(
        r#"echo "$@" >> '{d}/calls'
case "$1" in
  insert) cat > '{d}/draft.eml' ;;
  count) case "$*" in *draft-*) echo 1 ;; *) echo 0 ;; esac ;;
  search) echo '{old}' ;;
  show) case "$*" in
    *format=raw*) cat '{d}/draft.eml' ;;
    *) id=$(sed -n 's/^Message-ID: <\(.*\)>.*/\1/p' '{d}/draft.eml' | tr -d '\r'); sed "s/root@example.org/$id/" '{show}' ;;
  esac ;;
esac"#,
        d = dir.display(),
        old = old.display(),
        show = show
    );
    fake_notmuch(&mut env, &script);

    let payload = json!({
        "from": "me@example.org", "to": ["bob@example.org"], "cc": [], "bcc": ["hidden@example.org"],
        "subject": "Re: Rapport", "body": "<p>En cours</p>", "isHtml": true, "attachments": [],
        "account": "w", "sentFolder": "Sent", "inReplyTo": "<root@example.org>"
    });
    let state = json!({ "account": "w", "isHtml": true, "mode": "reply", "originalId": "root@example.org",
        "inReplyTo": "<root@example.org>", "bcc": ["hidden@example.org"] });
    let saved = invoke(&wv, "draft_save", json!({
        "payload": payload, "state": state, "folder": "Work/Drafts", "previousId": "draft-old@notmuchtauri"
    }))
    .unwrap();
    let id = saved["id"].as_str().unwrap().to_string();
    assert!(id.starts_with("draft-") && id.ends_with("@notmuchtauri"), "{id}");
    assert_eq!(saved["message"]["id"], id);
    assert!(!old.exists(), "previous version not removed");

    let calls = fs::read_to_string(dir.join("calls")).unwrap();
    assert!(calls.contains("insert --folder=Work/Drafts --create-folder +draft"), "{calls}");
    assert!(calls.contains("tag +deleted -draft -- id:\"draft-old@notmuchtauri\""), "{calls}");
    // Insérée avant que l'ancienne version soit retirée.
    assert!(calls.find("insert").unwrap() < calls.find("tag +deleted").unwrap(), "{calls}");

    let loaded = invoke(&wv, "draft_load", json!({ "id": id })).unwrap();
    assert_eq!(loaded["message"]["id"], id);
    assert_eq!(loaded["state"]["mode"], "reply");
    assert_eq!(loaded["state"]["bcc"], json!(["hidden@example.org"]));
    assert_eq!(loaded["state"]["originalId"], "root@example.org");

    assert!(invoke(&wv, "draft_save", json!({
        "payload": payload, "state": state, "folder": "../../etc", "previousId": null
    }))
    .is_err());
    // Seuls les brouillons sont supprimables.
    assert!(invoke(&wv, "draft_delete", json!({ "id": "root@example.org" })).is_err());
}
