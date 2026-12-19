// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod folder_scan;
mod llm;
mod msmtp;
mod notmuch;
mod idle;
mod mbsync_config;
mod attachments;
mod address_book;
mod ics;
mod rules;
mod notifications;
mod outbox;
mod mailing_lists;
mod previews;
mod folder_counts;
mod drafts;
mod contacts;
mod ldap;
mod carddav;
mod secret;
mod trash;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod ipc_tests;
use config::{AppConfig, ConfigManager};
use folder_scan::{FolderNode,FolderScanner};
use msmtp::{EmailPayload, MSMTPWrapper};
use notmuch::{AddressMatch, Message, NotMuchWrapper, ReplyData};
use crate::{idle::start_imap_idle_daemons, llm::LLMWrapper, notmuch::{SearchResult, ThreadDto}};
use std::path::Path;

#[tauri::command]
fn get_config() -> Result<AppConfig, String> {
    let mut config = ConfigManager::load().map_err(|e| e.to_string())?;
    // The API key never reaches the frontend: a masked marker stands in for
    // it (non-empty, so "AI configured" checks keep working).
    if let Some(llm) = config.llm.as_mut() {
        if llm.api_key.as_deref().is_some_and(|k| !k.is_empty()) {
            llm.api_key = Some(config::MASKED_API_KEY.to_string());
        }
    }
    Ok(config)
}

#[tauri::command]
fn save_config(mut config: AppConfig) -> Result<(), String> {
    for rule in config.rules.iter().flatten() {
        rules::validate(rule)?;
    }
    // The Settings window sends the masked key back when it was not changed:
    // restore the stored one instead of overwriting it with the marker.
    if let Some(llm) = config.llm.as_mut() {
        if llm.api_key.as_deref() == Some(config::MASKED_API_KEY) {
            llm.api_key = ConfigManager::load().ok().and_then(|c| c.llm.and_then(|l| l.api_key));
        }
    }
    // Favorite lists are changed from the Listes panel: a config without them
    // (the Settings window) keeps the stored ones.
    if config.favorite_lists.is_none() {
        config.favorite_lists = ConfigManager::load().ok().and_then(|c| c.favorite_lists);
    }
    // Same for the trusted image senders when a caller does not send them.
    if config.trusted_image_senders.is_none() {
        config.trusted_image_senders = ConfigManager::load().ok().and_then(|c| c.trusted_image_senders);
    }
    ConfigManager::save(&config).map_err(|e| e.to_string())
}

/// Fonction principale pour scanner un ou plusieurs chemins racines
#[tauri::command]
async fn scan_mail_folders(notmuchroot: String, rootpaths: Vec<String>) -> Result<Vec<FolderNode>, String> {
    // Recursive walk of the maildir: never on the main thread.
    tauri::async_runtime::spawn_blocking(move || scan_mail_folders_blocking(&notmuchroot, rootpaths))
        .await
        .map_err(|e| e.to_string())?
}

fn scan_mail_folders_blocking(notmuchroot: &str, rootpaths: Vec<String>) -> Result<Vec<FolderNode>, String> {
    let mut roots = Vec::new();

    for root_path in rootpaths {
        let path = Path::new(&root_path);
        let mut root1= FolderNode {
            name: root_path.replace(notmuchroot, "").replace("/", ""),
            path: root_path.clone(),
            is_maildir: false,
            children: Vec::new(),
        };

        // On ignore les chemins invalides ou qui ne sont pas des dossiers
        if !path.exists() || !path.is_dir() {
            eprintln!("Dossier ignoré (introuvable) : {}", root_path);
            continue;
        }

        // On lance le parcours récursif
        match FolderScanner::scan(path) {
            Err(e) => {
                eprintln!("Erreur lors du scan de {}: {}", root_path, e);
                continue;
            }
            Ok(children) if children.is_empty() => eprintln!("Aucun sous-dossier trouvé dans {}", root_path),
            Ok(children) => root1.children.extend(children),
        }
        roots.push(root1);

    }

    Ok(roots)
}


#[tauri::command]
async fn search_messages(
    query: String,
    limit: Option<u32>,
    sort: Option<String>,
    offset: Option<i32>
) -> Result<SearchResult, String> {
    // Two notmuch subprocesses: never on the main thread.
    tauri::async_runtime::spawn_blocking(move || {
        let sort_ref = sort.as_deref();
        let raw_data = NotMuchWrapper::search(&query, limit, sort_ref,offset).map_err(|e| e.to_string())?;


     let flattened_messages = raw_data.messages
        .into_iter()
        .map(|elem| {
            let is_read = !elem.tags.iter().any(|t| t == "unread");
            // notmuch adds the `attachment` tag automatically at indexing time.
            let has_attachments = elem.tags.iter().any(|t| t == "attachment");
            Message {
            id: elem.thread,
            subject: elem.subject,
            from: elem.authors,
            to: "Unknown".to_string(),
            date: elem.date_relative,
            body: "".to_string(),
            tags: elem.tags,
            is_read,
            has_attachments,
            total: elem.total,
            timestamp: elem.timestamp,
            }
        })
        .collect();
        let res =         SearchResult { messages: flattened_messages, total: raw_data.total };
    Ok(res)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn get_message_details(id: String, exclude: bool) -> Result<Vec<ThreadDto>, String> {
    tauri::async_runtime::spawn_blocking(move || NotMuchWrapper::get_thread_details(&id, exclude).map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn get_message_part(message_id: String, part_id: u32) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || NotMuchWrapper::get_message_part(&message_id, part_id))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

/// Writes the attachment to a private temp dir and opens it with the default app.
#[tauri::command]
async fn open_message_part(app: tauri::AppHandle, message_id: String, part_id: u32, filename: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let path = tauri::async_runtime::spawn_blocking(move || attachments::materialize_part(&message_id, part_id, &filename))
        .await
        .map_err(|e| e.to_string())??;
    app.opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|e| format!("Impossible d'ouvrir {}: {}", path.display(), e))
}

/// Starting folder for the save / attach dialogs (download folder, else home).
#[tauri::command]
fn default_dialog_dir(app: tauri::AppHandle) -> Option<String> {
    use tauri::Manager;
    let paths = app.path();
    attachments::pick_dialog_dir(paths.download_dir().ok(), paths.home_dir().ok())
        .map(|p| p.to_string_lossy().into_owned())
}

/// Raw bytes of a MIME part, sent without base64 (the frontend gets an ArrayBuffer).
#[tauri::command]
async fn get_message_part_bytes(message_id: String, part_id: u32) -> Result<tauri::ipc::Response, String> {
    let bytes = tauri::async_runtime::spawn_blocking(move || NotMuchWrapper::extract_part_bytes(&message_id, part_id))
        .await
        .map_err(|e| e.to_string())??;
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
async fn save_message_part(message_id: String, part_id: u32, output_path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || NotMuchWrapper::save_message_part(&message_id, part_id, &output_path))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn modify_message_tag(message_id: String, tag: String, action: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || NotMuchWrapper::modify_message_tag(&message_id, &tag, &action))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}
#[tauri::command]
async fn modify_thread_tag(thread_ids: Vec<String>, tag: String, action: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let ids: Vec<&str> = thread_ids.iter().map(String::as_str).collect();
        NotMuchWrapper::modify_thread_tag(ids, &tag, &action)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct SendOutcome {
    /// Kept in the outbox (network or server unavailable), sent again later.
    queued: bool,
    reason: Option<String>,
}

#[tauri::command]
async fn send_email(app: tauri::AppHandle, mut payload: EmailPayload) -> Result<SendOutcome, String> {
    use tauri::Emitter;
    let mark = payload.mark_original.take();
    let outcome = match MSMTPWrapper::send_email(payload).await? {
        outbox::Delivery::Sent => SendOutcome { queued: false, reason: None },
        outbox::Delivery::Queued(reason) => {
            let _ = app.emit("outbox-changed", ());
            SendOutcome { queued: true, reason: Some(reason) }
        }
    };
    // Sent or queued: the original is marked answered / forwarded. A failure
    // here must not report the message as unsent.
    if let Some(mark) = mark {
        if let Err(e) = NotMuchWrapper::mark_original(&mark.message_id, mark.tag.tag()) {
            eprintln!("Tag {} non posé sur {} : {e}", mark.tag.tag(), mark.message_id);
        }
    }
    Ok(outcome)
}

/// Saves the compose window as a draft in notmuch (`folder`, the account's
/// Drafts), then removes the previous version; returns the new draft.
#[tauri::command]
async fn draft_save<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    payload: EmailPayload,
    state: drafts::DraftState,
    folder: String,
    previous_id: Option<String>,
) -> Result<drafts::SavedDraft, String> {
    use tauri::Emitter;
    let saved = tauri::async_runtime::spawn_blocking(move || -> Result<drafts::SavedDraft, String> {
        drafts::validate_folder(&folder)?;
        let meta = msmtp::DraftMeta { message_id: drafts::new_message_id(), state: drafts::encode_state(&state) };
        // Construit d'abord : les pièces jointes peuvent venir de la version précédente.
        let email = msmtp::build_message(payload, Some(&meta))?;
        drafts::insert(&email.formatted(), &folder)?;
        if let Some(previous) = previous_id.filter(|p| !p.is_empty()) {
            if let Err(e) = drafts::remove(&previous) {
                eprintln!("Ancien brouillon {previous} non retiré : {e}");
            }
        }
        Ok(drafts::SavedDraft { message: drafts::show(&meta.message_id)?, id: meta.message_id })
    })
    .await
    .map_err(|e| e.to_string())??;
    let _ = app.emit("drafts-changed", ());
    Ok(saved)
}

/// A draft to reopen: the message and the compose window state.
#[tauri::command]
async fn draft_load(id: String) -> Result<drafts::LoadedDraft, String> {
    tauri::async_runtime::spawn_blocking(move || drafts::load(&id)).await.map_err(|e| e.to_string())?
}

/// Deletes a draft (sent, or discarded by the user).
#[tauri::command]
async fn draft_delete<R: tauri::Runtime>(app: tauri::AppHandle<R>, id: String) -> Result<(), String> {
    use tauri::Emitter;
    tauri::async_runtime::spawn_blocking(move || drafts::remove(&id)).await.map_err(|e| e.to_string())??;
    let _ = app.emit("drafts-changed", ());
    Ok(())
}

/// Brouillons non modifiés depuis `days` jours (hors ceux ouverts) : nombre et plus ancien.
#[tauri::command]
async fn drafts_old_preview(days: u32, keep: Vec<String>) -> Result<drafts::OldDrafts, String> {
    tauri::async_runtime::spawn_blocking(move || drafts::preview_old(days, &keep)).await.map_err(|e| e.to_string())?
}

/// Met à la corbeille les brouillons non modifiés depuis `days` jours (hors ceux ouverts).
#[tauri::command]
async fn drafts_trash_old<R: tauri::Runtime>(app: tauri::AppHandle<R>, days: u32, keep: Vec<String>) -> Result<u32, String> {
    let n = tauri::async_runtime::spawn_blocking(move || drafts::trash_old(days, &keep)).await.map_err(|e| e.to_string())??;
    if n > 0 {
        let _ = tauri::Emitter::emit(&app, "drafts-changed", ());
        let _ = tauri::Emitter::emit(&app, "trash-changed", ());
    }
    Ok(n)
}

/// Nombre de messages dans la corbeille (barre latérale).
#[tauri::command]
async fn trash_count() -> Result<u32, String> {
    tauri::async_runtime::spawn_blocking(trash::count).await.map_err(|e| e.to_string())?
}

/// Vide la corbeille : suppression définitive des messages `deleted`.
#[tauri::command]
async fn trash_empty<R: tauri::Runtime>(app: tauri::AppHandle<R>) -> Result<trash::EmptyReport, String> {
    let report = tauri::async_runtime::spawn_blocking(trash::empty).await.map_err(|e| e.to_string())??;
    let _ = tauri::Emitter::emit(&app, "trash-changed", ());
    Ok(report)
}

/// Number of drafts (sidebar).
#[tauri::command]
async fn draft_count() -> Result<u64, String> {
    tauri::async_runtime::spawn_blocking(drafts::count).await.map_err(|e| e.to_string())?
}

/// Messages waiting in the outbox.
#[tauri::command]
async fn outbox_list() -> Result<Vec<outbox::OutboxEntry>, String> {
    tauri::async_runtime::spawn_blocking(outbox::list).await.map_err(|e| e.to_string())?
}

/// Tries to send now: one message (even one stopped after a permanent error) or all waiting ones.
#[tauri::command]
async fn outbox_send_now(app: tauri::AppHandle, id: Option<String>) -> Result<outbox::FlushReport, String> {
    use tauri::Emitter;
    let report = tauri::async_runtime::spawn_blocking(move || outbox::flush(id.as_deref()))
        .await
        .map_err(|e| e.to_string())??;
    let _ = app.emit("outbox-changed", ());
    Ok(report)
}

/// Deletes a message from the outbox without sending it.
#[tauri::command]
async fn outbox_cancel(app: tauri::AppHandle, id: String) -> Result<(), String> {
    use tauri::Emitter;
    tauri::async_runtime::spawn_blocking(move || outbox::cancel(&id)).await.map_err(|e| e.to_string())??;
    let _ = app.emit("outbox-changed", ());
    Ok(())
}

#[tauri::command]
async fn get_reply_data(
    message_id: String,
    reply_mode: String,
    message: Message,
) -> Result<ReplyData, String> {
    // notmuch reply runs twice: never on the main thread.
    tauri::async_runtime::spawn_blocking(move || NotMuchWrapper::get_reply_data(message_id, reply_mode, message))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}
#[tauri::command]
async fn lookup_address(query: String, limit: usize) -> Result<Vec<AddressMatch>, String> {
    let query = query.trim().to_string();
    // 1. The user's contacts, then the cached book (people the user writes to):
    // both touch the filesystem (and the book spawns notmuch), never the async runtime.
    let query_for_book = query.clone();
    let mut matches = tauri::async_runtime::spawn_blocking(move || {
        let mut matches = contacts::lookup(&query_for_book, limit);
        for m in address_book::lookup(&query_for_book, limit).unwrap_or_default() {
            if matches.len() >= limit {
                break;
            }
            if !matches.iter().any(|x| x.email.eq_ignore_ascii_case(&m.email)) {
                matches.push(m);
            }
        }
        matches
    })
    .await
    .map_err(|e| e.to_string())?;
    // 2. From 3 characters: the LDAP directory and notmuch-addrlookup (people who
    //    only wrote to the user), side by side; shorter prefixes are too slow.
    if matches.len() < limit && query.chars().count() >= 3 {
        let (directory, extra) =
            tokio::join!(ldap::lookup(&query, limit), async {
                NotMuchWrapper::lookup_address_limited(&query, limit).await.map_err(|e| e.to_string())
            });
        for m in directory {
            if matches.len() >= limit {
                break;
            }
            if !matches.iter().any(|x| x.email.eq_ignore_ascii_case(&m.email)) {
                matches.push(m);
            }
        }
        match extra {
            Ok(extra) => {
                for m in extra {
                    if matches.len() >= limit {
                        break;
                    }
                    if !matches.iter().any(|x| x.email.eq_ignore_ascii_case(&m.email)) {
                        matches.push(m);
                    }
                }
            }
            // Without the book, the lookup failure is the only answer we have.
            Err(e) if matches.is_empty() => return Err(e),
            Err(e) => eprintln!("notmuch-addrlookup: {e}"),
        }
    }
    Ok(matches)
}

#[tauri::command]
fn contacts_list() -> Result<Vec<contacts::Contact>, String> {
    Ok(contacts::load_all()?.into_iter().map(|c| c.contact).collect())
}

#[tauri::command]
fn contact_save(contact: contacts::Contact) -> Result<contacts::Contact, String> {
    contacts::save(&contact)
}

#[tauri::command]
fn contact_delete(id: String) -> Result<(), String> {
    contacts::delete(&id)
}

#[tauri::command]
fn contacts_import(path: String) -> Result<contacts::ImportReport, String> {
    contacts::import(std::path::Path::new(&path))
}

#[tauri::command]
fn contacts_export(path: String, ids: Vec<String>) -> Result<u32, String> {
    contacts::export(std::path::Path::new(&path), &ids)
}

#[tauri::command]
fn contact_has_email(email: String) -> bool {
    contacts::has_email(&email)
}

#[tauri::command]
async fn ldap_search(query: String) -> Result<Vec<ldap::DirectoryEntry>, String> {
    let cfg = ldap::configured().ok_or("Aucun annuaire LDAP actif dans les réglages.")?;
    ldap::search(&cfg, &query, ldap::MAX_RESULTS).await
}

/// Vérifie la configuration saisie dans les réglages, avant de l'enregistrer.
#[tauri::command]
async fn ldap_test(config: ldap::LdapConfig) -> Result<String, String> {
    ldap::test(&config).await
}

/// Carnets d'un compte CardDAV, avec la configuration saisie (pas forcément enregistrée).
#[tauri::command]
async fn carddav_discover(config: carddav::CardDavConfig) -> Result<Vec<carddav::AddressBook>, String> {
    carddav::discover(&config).await
}

/// Synchronise maintenant ; None si une synchronisation est déjà en cours.
#[tauri::command]
async fn carddav_sync<R: tauri::Runtime>(app: tauri::AppHandle<R>) -> Result<Option<carddav::SyncReport>, String> {
    let report = carddav::sync_now().await;
    let _ = tauri::Emitter::emit(&app, "contacts-synced", ());
    report
}

#[tauri::command]
fn carddav_status() -> carddav::SyncStatus {
    carddav::current_status()
}

#[tauri::command]
fn contacts_dir() -> Result<String, String> {
    Ok(contacts::dir()?.display().to_string())
}

/// Answers a calendar invitation (accept / tentative / decline): sends an iTIP
/// REPLY to the organizer from the invited account and tags the message.
/// Returns false when the reply was queued in the outbox (no network).
#[tauri::command]
async fn reply_to_invitation(message_id: String, part_id: u32, partstat: ics::PartStat) -> Result<bool, String> {
    let bytes = tauri::async_runtime::spawn_blocking({
        let message_id = message_id.clone();
        move || NotMuchWrapper::extract_part_bytes(&message_id, part_id)
    })
        .await
        .map_err(|e| e.to_string())??;
    let request = String::from_utf8_lossy(&bytes).into_owned();
    let inv = ics::parse_invitation(&request).ok_or("Invitation illisible")?;
    let organizer = inv.organizer.clone().ok_or("L'invitation n'indique pas d'organisateur")?;

    // The user's addresses: configured accounts (default first), then notmuch's.
    let config = config::ConfigManager::load().map_err(|e| e.to_string())?;
    let mut accounts = config.accounts.clone().unwrap_or_default();
    accounts.sort_by_key(|a| a.is_default != Some(true));
    let mut own: Vec<String> = accounts.iter().map(|a| a.email.clone()).filter(|e| !e.is_empty()).collect();
    own.extend(address_book::own_addresses());
    let attendee = ics::pick_attendee(&inv, &own).ok_or("Aucune adresse configurée pour répondre")?;
    let account = accounts
        .iter()
        .find(|a| a.email.eq_ignore_ascii_case(&attendee))
        .or_else(|| accounts.first());
    let name = inv
        .attendees
        .iter()
        .find(|a| a.email.eq_ignore_ascii_case(&attendee))
        .and_then(|a| a.name.clone());

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let reply = ics::build_reply(&request, &attendee, name.as_deref(), partstat, &ics::utc_stamp(now))?;
    let who = name.clone().unwrap_or_else(|| attendee.clone());
    let verb = match partstat {
        ics::PartStat::Accepted => "a accepté",
        ics::PartStat::Tentative => "a accepté provisoirement",
        ics::PartStat::Declined => "a refusé",
    };
    let from = match &name {
        Some(n) => format!("\"{}\" <{}>", n.replace('"', "'"), attendee),
        None => attendee.clone(),
    };
    let sent = MSMTPWrapper::send_ics_reply(
        &from,
        &organizer.email,
        &message_id,
        &format!("{}: {}", partstat.label(), inv.summary),
        &format!("{who} {verb} votre invitation : {}", inv.summary),
        &reply,
        account.map(|a| a.id.clone()),
        account.and_then(|a| a.sent_folder.as_deref()).unwrap_or("Sent"),
    )?;

    for p in [ics::PartStat::Accepted, ics::PartStat::Tentative, ics::PartStat::Declined] {
        let action = if p == partstat { "add" } else { "remove" };
        NotMuchWrapper::modify_message_tag(&message_id, p.tag(), action)?;
    }
    Ok(sent)
}

#[tauri::command]
async fn send_ics_email(
    to_addresses: Vec<String>,
    subject: &str,
    body: &str,
    event: ics::NewEvent,
    sentfolder: &str,
) -> Result<(), String> {
    // Sent from the default account (the From header was a placeholder before),
    // which is also the event's organizer.
    let config = config::ConfigManager::load().map_err(|e| e.to_string())?;
    let accounts = config.accounts.unwrap_or_default();
    let account = accounts
        .iter()
        .find(|a| a.is_default == Some(true))
        .or_else(|| accounts.first())
        .filter(|a| !a.email.is_empty())
        .ok_or("Aucun compte configuré pour envoyer l'invitation")?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?;
    let uid = format!("{:x}-{:x}@notmuchtauri", now.as_nanos(), {
        use std::hash::{BuildHasher, Hasher};
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u128(now.as_nanos());
        h.finish()
    });
    let ics = ics::build_request(&event, &account.email, &uid, &ics::utc_stamp(now.as_secs()))?;
    MSMTPWrapper::send_ics_email(
        to_addresses,
        subject,
        body,
        &ics,
        &account.email,
        Some(account.id.clone()),
        account.sent_folder.as_deref().unwrap_or(sentfolder),
    )
    .await
}


/// The prompt and its context come from the frontend; the URL, key and model
/// are read on the backend side and never sent by the frontend.
#[tauri::command]
async fn ask_llm(prompt: String, context: String) -> Result<String, String> {
    let (url, key, model) = llm_settings()?;
    LLMWrapper::ask_llm(prompt, context, url, key, model).await
}

/// URL, key and model of the configured LLM, read on the backend side.
fn llm_settings() -> Result<(String, String, String), String> {
    let config = config::ConfigManager::load().map_err(|e| e.to_string())?;
    let llm = config.llm.ok_or("Aucun modèle d'IA configuré (Paramètres).")?;
    let (Some(url), Some(model)) = (llm.api_url.filter(|u| !u.is_empty()), llm.model.filter(|m| !m.is_empty())) else {
        return Err("Configuration de l'IA incomplète (URL ou modèle).".to_string());
    };
    Ok((url, llm.api_key.unwrap_or_default(), model))
}

#[derive(serde::Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct TranslationProgress {
    message_id: String,
    done: usize,
    total: usize,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Translation {
    text: String,
    language: String,
    /// The message was longer than what is translated.
    truncated: bool,
}

/// Translates a message (on demand) into the configured language, French by
/// default. Long messages are split into pieces translated 3 at a time, in
/// order; `translation-progress` events report the pieces done.
#[tauri::command]
async fn translate_message(
    app: tauri::AppHandle,
    message_id: String,
    body: String,
    is_html: bool,
) -> Result<Translation, String> {
    use futures::stream::{self, StreamExt, TryStreamExt};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tauri::Emitter;
    const CHUNK: usize = 3000;
    const MAX_CHUNKS: usize = 12;

    let (url, key, model) = llm_settings()?;
    let language = config::ConfigManager::load()
        .ok()
        .and_then(|c| c.translate_language)
        .map(|l| l.trim().chars().filter(|c| !c.is_control()).take(40).collect::<String>())
        .filter(|l| !l.is_empty())
        .unwrap_or_else(|| "français".to_string());
    let text = if is_html { llm::html_to_paragraphs(&body) } else { body.replace("\r\n", "\n") };
    let mut chunks = llm::split_chunks(&text, CHUNK);
    if chunks.is_empty() {
        return Err("Ce message n'a pas de texte à traduire.".into());
    }
    let truncated = chunks.len() > MAX_CHUNKS;
    chunks.truncate(MAX_CHUNKS);
    let total = chunks.len();
    let done = std::sync::Arc::new(AtomicUsize::new(0));
    let system = llm::translate_system(&language);
    let _ = app.emit("translation-progress", TranslationProgress { message_id: message_id.clone(), done: 0, total });

    let parts: Vec<String> = stream::iter(chunks)
        .map(|chunk| {
            let (app, done, message_id) = (app.clone(), done.clone(), message_id.clone());
            let (system, url, key, model) = (system.clone(), url.clone(), key.clone(), model.clone());
            async move {
                let answer = llm::LLMWrapper::chat(&system, &chunk, &url, &key, model, 0.2).await?;
                let done = done.fetch_add(1, Ordering::SeqCst) + 1;
                let _ = app.emit("translation-progress", TranslationProgress { message_id, done, total });
                Ok::<String, String>(llm::clean_translation(&answer))
            }
        })
        .buffered(3)
        .try_collect()
        .await?;
    Ok(Translation { text: parts.join("\n\n"), language, truncated })
}

/// Three short replies to an email, suggested by the configured LLM (on demand).
/// The API key is read here, never sent by the frontend.
#[tauri::command]
async fn suggest_quick_replies(context: String) -> Result<Vec<String>, String> {
    let (url, key, model) = llm_settings()?;
    // Keep the request small: the latest message is enough for a short reply.
    let context: String = context.chars().take(8000).collect();
    let answer = llm::LLMWrapper::chat(
        llm::QUICK_REPLIES_SYSTEM,
        &format!("E-mail auquel répondre :\n---\n{context}\n---"),
        &url,
        &key,
        model,
        0.7,
    )
    .await?;
    llm::string_list(&llm::extract_json(&answer)?, "replies", 3)
}

/// The user's own tags (automatic `lists/…` tags excluded), at most 200.
fn user_tags() -> Vec<String> {
    std::process::Command::new("notmuch")
        .args(["search", "--output=tags", "*"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).lines().map(str::to_string).collect::<Vec<_>>())
        .unwrap_or_default()
        .into_iter()
        .filter(|t| !t.starts_with("lists/") && !t.is_empty())
        .take(200)
        .collect()
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct NaturalSearchResult {
    query: String,
    explanation: String,
    /// Matching messages, when notmuch accepts the query.
    count: Option<u64>,
    /// notmuch's error when it rejects the query.
    error: Option<String>,
}

/// Turns a request in plain words into a notmuch query, without running it:
/// the query is shown to the user, who edits or runs it. Only the request, the
/// date and the tag names are sent to the LLM, no message content.
#[tauri::command]
async fn natural_search(text: String, today: String) -> Result<NaturalSearchResult, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("Décrivez ce que vous cherchez.".into());
    }
    let text: String = text.chars().take(500).collect();
    let (url, key, model) = llm_settings()?;
    let known = tauri::async_runtime::spawn_blocking(user_tags).await.map_err(|e| e.to_string())?;
    let answer = llm::LLMWrapper::chat(
        &llm::natural_search_system(&today, &known),
        &format!("Demande : {text}"),
        &url,
        &key,
        model,
        0.0,
    )
    .await?;
    let found = llm::parse_natural_search(&llm::extract_json(&answer)?)?;
    let query = found.query.clone();
    // Checked by notmuch (count only): a syntax error is shown with the query.
    let output = tauri::async_runtime::spawn_blocking(move || {
        std::process::Command::new("notmuch").args(["count", "--"]).arg(&query).output()
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("Impossible de lancer notmuch : {e}"))?;
    let (count, error) = if output.status.success() {
        (String::from_utf8_lossy(&output.stdout).trim().parse().ok(), None)
    } else {
        (None, Some(String::from_utf8_lossy(&output.stderr).trim().to_string()))
    };
    Ok(NaturalSearchResult { query: found.query, explanation: found.explanation, count, error })
}

/// Tags, an RTM task and a calendar event suggested by the LLM for a thread
/// (on demand); each suggestion is applied only when the user confirms it.
#[tauri::command]
async fn suggest_thread_actions(
    context: String,
    today: String,
    current_tags: Vec<String>,
) -> Result<llm::ThreadSuggestions, String> {
    let (url, key, model) = llm_settings()?;
    let known = user_tags();
    let context: String = context.chars().take(12000).collect();
    let answer = llm::LLMWrapper::chat(
        &llm::thread_suggestions_system(&today, &known),
        &format!("Fil d'e-mails :\n---\n{context}\n---"),
        &url,
        &key,
        model,
        0.2,
    )
    .await?;
    Ok(llm::parse_thread_suggestions(&llm::extract_json(&answer)?, &known, &current_tags))
}

/// One-line summaries and priorities for unread threads of the current list
/// (on demand, 30 threads at most).
#[tauri::command]
async fn summarize_threads(thread_ids: Vec<String>, today: String) -> Result<Vec<llm::ThreadSummary>, String> {
    let (url, key, model) = llm_settings()?;
    // notmuch thread ids are hexadecimal: anything else would change the query.
    let ids: Vec<String> = thread_ids
        .into_iter()
        .filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric()))
        .take(30)
        .collect();
    if ids.is_empty() {
        return Err("Aucun fil non lu à résumer.".to_string());
    }
    let wanted = ids.clone();
    let digests = tauri::async_runtime::spawn_blocking(move || {
        wanted.iter().filter_map(|id| thread_digest(id)).collect::<Vec<_>>()
    })
    .await
    .map_err(|e| e.to_string())?;
    if digests.is_empty() {
        return Err("Impossible de lire les fils à résumer.".to_string());
    }
    let answer = llm::LLMWrapper::chat(
        llm::INBOX_SUMMARY_SYSTEM,
        &llm::inbox_summary_prompt(&today, &digests),
        &url,
        &key,
        model,
        0.2,
    )
    .await?;
    llm::parse_inbox_summary(&llm::extract_json(&answer)?, &ids)
}

/// Latest unread message of a thread (else its latest message), as a short digest.
fn thread_digest(thread_id: &str) -> Option<llm::ThreadDigest> {
    let output = std::process::Command::new("notmuch")
        .args(["show", "--format=json", "--entire-thread=false", "--include-html"])
        .arg(format!("thread:{thread_id} and tag:unread"))
        .output()
        .ok()?;
    let mut all = Vec::new();
    fn walk(m: &notmuch::MessageDto, out: &mut Vec<(u64, String, String, String, String)>) {
        let text = m
            .text_body
            .clone()
            .filter(|t| !t.trim().is_empty())
            .or_else(|| m.html_body.as_deref().map(llm::html_to_text))
            .unwrap_or_default();
        out.push((m.timestamp, m.subject.clone(), m.from.clone(), m.date.clone(), text));
        m.replies.iter().for_each(|r| walk(r, out));
    }
    for t in notmuch::parse_to_dtos(&String::from_utf8_lossy(&output.stdout)).ok()? {
        t.roots.iter().for_each(|r| walk(r, &mut all));
    }
    let (_, subject, from, date, text) = all.into_iter().max_by_key(|m| m.0)?;
    Some(llm::ThreadDigest { id: thread_id.to_string(), subject, from, date, excerpt: llm::shorten(&text, 400) })
}

/// One-line previews (start of the latest message) of the threads shown in the list.
#[tauri::command]
async fn thread_previews(threads: Vec<previews::PreviewRequest>) -> Result<Vec<previews::Preview>, String> {
    tauri::async_runtime::spawn_blocking(move || previews::thread_previews(threads))
        .await
        .map_err(|e| e.to_string())
}

/// Unread counts of maildir folders (paths relative to the notmuch root), in order.
#[tauri::command]
async fn folder_unread_counts(folders: Vec<String>) -> Result<Vec<Option<u64>>, String> {
    tauri::async_runtime::spawn_blocking(move || folder_counts::folder_unread_counts(&folders))
        .await
        .map_err(|e| e.to_string())?
}

/// Mailing lists (`lists/…` tags) with their unread and total counts.
#[tauri::command]
async fn mailing_lists() -> Result<Vec<mailing_lists::MailingList>, String> {
    tauri::async_runtime::spawn_blocking(mailing_lists::mailing_lists)
        .await
        .map_err(|e| e.to_string())?
}

/// Pins a list at the top of the Listes panel, or unpins it; returns the favorites.
#[tauri::command]
fn set_list_favorite(tag: String, favorite: bool) -> Result<Vec<String>, String> {
    mailing_lists::validate_tag(&tag)?;
    let mut result = Ok(());
    let config = ConfigManager::update(|c| {
        let mut favorites = c.favorite_lists.take().unwrap_or_default();
        result = mailing_lists::set_favorite(&mut favorites, &tag, favorite);
        c.favorite_lists = Some(favorites);
    })
    .map_err(|e| e.to_string())?;
    result?;
    Ok(config.favorite_lists.unwrap_or_default())
}

/// Always loads (or no longer loads) the remote images of a sender's mail;
/// returns the trusted senders.
#[tauri::command]
fn set_image_sender_trusted(email: String, trusted: bool) -> Result<Vec<String>, String> {
    let email = email.trim().to_lowercase();
    let valid = email.split_once('@').is_some_and(|(user, domain)| {
        !user.is_empty() && !domain.is_empty() && !email.contains(|c: char| c.is_whitespace() || "<>,;\"".contains(c))
    });
    if !valid {
        return Err(format!("Adresse invalide : {email}"));
    }
    let config = ConfigManager::update(|c| {
        let mut senders = c.trusted_image_senders.take().unwrap_or_default();
        senders.retain(|s| s != &email);
        if trusted {
            senders.push(email.clone());
            senders.sort();
        }
        c.trusted_image_senders = Some(senders);
    })
    .map_err(|e| e.to_string())?;
    Ok(config.trusted_image_senders.unwrap_or_default())
}

/// Marks every message of a list as read; returns how many were unread.
#[tauri::command]
async fn mark_list_read(tag: String) -> Result<u64, String> {
    tauri::async_runtime::spawn_blocking(move || mailing_lists::mark_list_read(&tag))
        .await
        .map_err(|e| e.to_string())?
}

/// How the list can be left, from its latest message's `List-Unsubscribe`.
#[tauri::command]
async fn list_unsubscribe_info(tag: String) -> Result<mailing_lists::UnsubscribeInfo, String> {
    tauri::async_runtime::spawn_blocking(move || mailing_lists::unsubscribe_info(&tag))
        .await
        .map_err(|e| e.to_string())?
}

/// RFC 8058 one-click unsubscribe. The URL is read again here, never taken from the frontend.
#[tauri::command]
async fn unsubscribe_one_click(tag: String) -> Result<(), String> {
    let info = tauri::async_runtime::spawn_blocking(move || mailing_lists::unsubscribe_info(&tag))
        .await
        .map_err(|e| e.to_string())??;
    let url = info.one_click.ok_or("Cette liste ne propose pas le désabonnement en un clic.")?;
    let resp = tauri_plugin_http::reqwest::Client::new()
        .post(&url)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body("List-Unsubscribe=One-Click")
        .timeout(std::time::Duration::from_secs(30))
        .send()
        .await
        .map_err(|e| format!("Désabonnement impossible : {e}"))?;
    if resp.status().is_success() {
        Ok(())
    } else {
        Err(format!("Le serveur de la liste a répondu HTTP {}.", resp.status().as_u16()))
    }
}

/// Opens the list's unsubscribe page in the browser (URL read here, http or https only).
#[tauri::command]
async fn open_unsubscribe_page(app: tauri::AppHandle, tag: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let info = tauri::async_runtime::spawn_blocking(move || mailing_lists::unsubscribe_info(&tag))
        .await
        .map_err(|e| e.to_string())??;
    let url = info.web.or(info.one_click).ok_or("Cette liste n'indique pas de page de désabonnement.")?;
    app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
}

/// How many messages a rule matches, and how many it would change.
#[tauri::command]
async fn preview_tag_rule(rule: rules::TagRule) -> Result<rules::RulePreview, String> {
    tauri::async_runtime::spawn_blocking(move || rules::preview(&rule))
        .await
        .map_err(|e| e.to_string())?
}

/// Applies a rule to every message of the database (after the user saw the preview).
#[tauri::command]
async fn apply_tag_rule(rule: rules::TagRule) -> Result<u64, String> {
    tauri::async_runtime::spawn_blocking(move || rules::apply(&rule, None))
        .await
        .map_err(|e| e.to_string())?
}

/// Mutes or unmutes threads (tag `muted`; muting also removes them from the inbox).
#[tauri::command]
async fn set_thread_muted(thread_ids: Vec<String>, muted: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || rules::set_muted(&thread_ids, muted))
        .await
        .map_err(|e| e.to_string())?
}

/// Synchronisation CardDAV : peu après le démarrage, puis toutes les 15 minutes.
mod carddav_daemon {
    use std::time::Duration;
    use tauri::{AppHandle, Emitter};

    pub fn start(app: AppHandle) {
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_secs(20)).await;
            let mut ticker = tokio::time::interval(Duration::from_secs(15 * 60));
            loop {
                ticker.tick().await;
                if crate::carddav::configured().is_none() {
                    continue;
                }
                match crate::carddav::sync_now().await {
                    Ok(Some(r)) if !r.errors.is_empty() => eprintln!("[carddav] {:?}", r.errors),
                    Err(e) => eprintln!("[carddav] ❌ {e}"),
                    _ => {}
                }
                let _ = app.emit("contacts-synced", ());
            }
        });
    }
}

mod outbox_daemon {
    use std::time::Duration;
    use tauri::{AppHandle, Emitter};

    /// Sends the waiting messages; tells the UI when something changed.
    pub async fn flush(app: &AppHandle) {
        let report = tauri::async_runtime::spawn_blocking(|| {
            if crate::outbox::list().map(|l| l.iter().any(|e| !e.stopped)).unwrap_or(false) {
                crate::outbox::flush(None).map(Some)
            } else {
                Ok(None)
            }
        })
        .await;
        match report {
            Ok(Ok(Some(r))) => {
                if r.sent > 0 {
                    println!("[outbox] 📤 {} message(s) envoyé(s), {} en attente", r.sent, r.waiting);
                }
                let _ = app.emit("outbox-changed", ());
            }
            Ok(Err(e)) => eprintln!("[outbox] ❌ {e}"),
            _ => {}
        }
    }

    pub fn start(app: AppHandle) {
        tauri::async_runtime::spawn(async move {
            let mut ticker = tokio::time::interval(Duration::from_secs(120));
            loop {
                ticker.tick().await;
                flush(&app).await;
            }
        });
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_http::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_window_state::Builder::new().build())
        .plugin(tauri_plugin_single_instance::init(|_app, _args, _cwd| {}))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|_app| {
            // Boîte d'envoi : nouvel essai toutes les 2 minutes (et après chaque synchronisation).
            outbox_daemon::start(_app.handle().clone());
            carddav_daemon::start(_app.handle().clone());
             address_book::start_background_refresh();
            let app_handle = _app.handle().clone();
            start_imap_idle_daemons(app_handle);

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            search_messages,
            thread_previews,
            folder_unread_counts,
            get_message_details,
            get_config,
            save_config,
            scan_mail_folders,
            get_message_part,
            save_message_part,
            open_message_part,
            get_message_part_bytes,
            default_dialog_dir,
            reply_to_invitation,
            suggest_quick_replies,
            suggest_thread_actions,
            summarize_threads,
            mailing_lists,
            set_list_favorite,
            set_image_sender_trusted,
            draft_save,
            draft_load,
            draft_delete,
            draft_count,
            drafts_old_preview,
            drafts_trash_old,
            trash_count,
            trash_empty,
            natural_search,
            translate_message,
            outbox_list,
            outbox_send_now,
            outbox_cancel,
            preview_tag_rule,
            apply_tag_rule,
            set_thread_muted,
            mark_list_read,
            list_unsubscribe_info,
            unsubscribe_one_click,
            open_unsubscribe_page,
            modify_message_tag,
            modify_thread_tag,
            send_email,
            get_reply_data,
            lookup_address,
            contacts_list,
            contact_save,
            contact_delete,
            contacts_import,
            contacts_export,
            contacts_dir,
            contact_has_email,
            ldap_search,
            ldap_test,
            carddav_discover,
            carddav_sync,
            carddav_status,
            send_ics_email,
            ask_llm
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
