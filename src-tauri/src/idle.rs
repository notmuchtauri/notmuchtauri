use async_imap::extensions::idle::IdleResponse::*;
use async_tls::TlsConnector; // <-- IMPORT CRUCIAL
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio::process::Command;
use tokio::time;

use async_std::{net::TcpStream};

use crate::config::ConfigManager;
use crate::mbsync_config::{self, ImapAccount};

// ---------------------------------------------------------
// FONCTIONS ASYNCHRONES (MOT DE PASSE ET SYNCHRO)
// ---------------------------------------------------------

async fn get_password(account: &ImapAccount) -> Result<String, String> {
    let password = crate::secret::resolve(account.pass.as_deref(), account.pass_cmd.as_deref()).await?;
    if password.is_empty() {
        return Err("Aucune directive Pass ou PassCmd configurée.".into());
    }
    Ok(password)
}

/// GNU parallel est là ? (`sem` sérialise les synchronisations, même file que
/// `trash::reindex` pour notmuch).
async fn has_sem() -> bool {
    Command::new("sh")
        .args(["-c", "command -v sem"])
        .status()
        .await
        .map(|s| s.success())
        .unwrap_or(false)
}

async fn trigger_sync(account_name: &str, app_handle: &AppHandle) {
    println!("[IDLE: {}] ⚡ Lancement de la synchronisation mbsync + notmuch...", account_name);

    // Revision before indexing: the rules then only see what this sync adds.
    let revision = tauri::async_runtime::spawn_blocking(crate::rules::current_revision)
        .await
        .map_err(|e| e.to_string())
        .and_then(|r| r);

    // Pas de shell : le nom du compte est un argument, jamais interpolé dans
    // une commande. mbsync d'abord, puis notmuch new même si mbsync échoue
    // (réseau coupé), comme avec l'ancienne commande `sh -c "… ; …"`.
    let sem = has_sem().await;
    let mbsync_status = if sem {
        Command::new("sem")
            .args(["--fg", "-j", "1", "--id", "mbsync", "mbsync", "-L", account_name])
            .status()
            .await
    } else {
        Command::new("mbsync").arg("-L").arg(account_name).status().await
    };
    match mbsync_status {
        Ok(s) if s.success() => {}
        Ok(s) => eprintln!(
            "[IDLE: {}] ❌ mbsync a échoué (code {}).",
            account_name,
            s.code().map(|c| c.to_string()).unwrap_or_else(|| "signal".into())
        ),
        Err(e) => eprintln!("[IDLE: {}] ❌ mbsync impossible à lancer : {}", account_name, e),
    }
    let index_status = if sem {
        Command::new("sem")
            .args(["--fg", "-j", "1", "--id", "notmuch", "notmuch", "new", "--quiet"])
            .status()
            .await
    } else {
        Command::new("notmuch").args(["new", "--quiet"]).status().await
    };

    match index_status {
        Ok(s) if s.success() => {
            match revision {
                Ok(rev) => {
                    apply_rules(account_name, rev).await;
                    notify_new_mail(app_handle, rev).await;
                }
                Err(e) => eprintln!("[IDLE: {}] ⚠️ Règles et notifications ignorées : {}", account_name, e),
            }
            // The network works again: send what is waiting in the outbox.
            crate::outbox_daemon::flush(app_handle).await;
            println!("[IDLE: {}] ✅ Synchro terminée. Émission de l'événement Vue.js.", account_name);
            let _ = app_handle.emit("mail-synced", account_name);
        }
        Ok(s) => eprintln!(
            "[IDLE: {}] ❌ notmuch new a échoué (code {}).",
            account_name,
            s.code().map(|c| c.to_string()).unwrap_or_else(|| "signal".into())
        ),
        Err(e) => eprintln!("[IDLE: {}] ❌ notmuch impossible à lancer : {}", account_name, e),
    }
}

/// Desktop notifications for what this sync brought (after the rules, so that
/// muted threads and mail sorted out of the inbox are skipped).
async fn notify_new_mail(app_handle: &AppHandle, revision: u64) {
    let enabled = ConfigManager::load().map(|c| c.notifications.unwrap_or(true)).unwrap_or(true);
    if !enabled {
        return;
    }
    let app = app_handle.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || crate::notifications::notify_new_mail(&app, revision)).await;
}

/// Enabled tagging rules on the messages indexed since `revision`.
async fn apply_rules(account_name: &str, revision: u64) {
    let mut rules = match ConfigManager::load() {
        Ok(config) => config.rules.unwrap_or_default(),
        Err(e) => {
            eprintln!("[IDLE: {}] ⚠️ Configuration illisible, règles personnelles non appliquées : {}", account_name, e);
            Vec::new()
        }
    };
    // Last, so that a muted thread stays out of the inbox whatever the other rules do.
    rules.push(crate::rules::mute_rule());
    let outcomes = tauri::async_runtime::spawn_blocking(move || crate::rules::apply_all(&rules, Some(revision))).await;
    for outcome in outcomes.unwrap_or_default() {
        match outcome.result {
            Ok(0) => {}
            Ok(n) => println!("[IDLE: {}] 🏷️ Règle « {} » : {} message(s)", account_name, outcome.name, n),
            Err(e) => eprintln!("[IDLE: {}] ❌ Règle « {} » : {}", account_name, outcome.name, e),
        }
    }
}

// ---------------------------------------------------------
// LE WORKER IDLE PRINCIPAL
// ---------------------------------------------------------

async fn start_idle_worker(account: ImapAccount, app_handle: AppHandle) {
    let acc_name = account.name.clone();
    println!("[IDLE: {}] 🚀 Démarrage du worker (Tokio Task) avec async-imap 0.11", acc_name);

    loop {
        println!("[IDLE: {}] 🔄 Connexion en cours...", acc_name);

        let password = match get_password(&account).await {
            Ok(p) => p,
            Err(e) => {
                eprintln!("[IDLE: {}] ❌ Erreur mdp: {}. Pause 60s.", acc_name, e);
                time::sleep(Duration::from_secs(60)).await;
                continue;
            }
        };

        // =========================================================
        // CONNEXION TCP + TLS (Séquence manuelle stricte)
        // =========================================================
        let imap_addr = (account.host.as_str(), 993);
        
        // 1. Établissement du tunnel TCP pur
        println!("[IDLE: {}] 🌐 Connexion TCP à {}:993...", acc_name, account.host);
        let tcp_stream = match TcpStream::connect(imap_addr).await {
            Ok(s) => s,
            Err(e) => {
                eprintln!("[IDLE: {}] ❌ Erreur connexion TCP: {}. Pause 30s.", acc_name, e);
                time::sleep(Duration::from_secs(30)).await;
                continue;
            }
        };

        // 2. Négociation TLS par-dessus le tunnel TCP
        println!("[IDLE: {}] 🔒 Négociation de la couche TLS...", acc_name);
        let tls  = TlsConnector::default();
        let tls_stream = match tls.connect(&account.host, tcp_stream).await {
            Ok(s) => s,
            Err(e) => {
                eprintln!("[IDLE: {}] ❌ Erreur handshake TLS: {}. Pause 30s.", acc_name, e);
                time::sleep(Duration::from_secs(30)).await;
                continue;
            }
        };

        // 3. Création du client IMAP
        let client = async_imap::Client::new(tls_stream);

        // =========================================================
        // LOGIN ET SÉLECTION DU DOSSIER
        // =========================================================
        println!("[IDLE: {}] 🔐 Tentative de Login...", acc_name);
        let mut session = match client.login(&account.user, &password).await {
            Ok(s) => {
                println!("[IDLE: {}] ✅ Login réussi.", acc_name);
                s
            },
            Err((e, _unauth_client)) => {
                eprintln!("[IDLE: {}] ❌ Erreur Login: {}. Pause 60s.", acc_name, e);
                // Mot de passe refusé : la prochaine tentative redemande
                // à la commande (PassCmd) plutôt que de réutiliser le cache.
                crate::secret::forget(account.pass_cmd.as_deref());
                time::sleep(Duration::from_secs(60)).await;
                continue;
            }
        };

        if let Err(e) = session.select("INBOX").await {
            eprintln!("[IDLE: {}] ❌ Erreur sélection INBOX: {}. Pause 30s.", acc_name, e);
            let _ = session.logout().await;
            time::sleep(Duration::from_secs(30)).await;
            continue;
        }

        // =========================================================
        // BOUCLE D'IDLE (Écoute continue)
        // =========================================================
        loop {
            println!("[IDLE: {}] -- initializing idle", acc_name);
            let mut idle = session.idle();
            
            if let Err(e) = idle.init().await {
                eprintln!("[IDLE: {}] ❌ Erreur lors de l'initialisation IDLE: {}", acc_name, e);
                break; // Force la reconnexion globale
            }

            println!("[IDLE: {}] -- idle async wait", acc_name);
            let (idle_wait, _interrupt) = idle.wait();

            // On englobe l'attente dans un timeout absolu (35 min) par sécurité réseau
            let idle_result = match time::timeout(Duration::from_secs(35 * 60), idle_wait).await {
                Ok(Ok(res)) => res,
                Ok(Err(e)) => {
                    eprintln!("[IDLE: {}] ❌ Erreur de flux pendant IDLE: {}", acc_name, e);
                    break;
                }
                Err(_) => {
                    eprintln!("[IDLE: {}] ⏲️ Timeout réseau (35 min). Reconnexion TCP...", acc_name);
                    break;
                }
            };

            // Analyse de la réponse exacte de l'API
            match idle_result {
                ManualInterrupt => {
                    println!("[IDLE: {}] -- IDLE manually interrupted", acc_name);
                    session = match idle.done().await {
                        Ok(s) => s,
                        Err(_) => break,
                    };
                }
                Timeout => {
                    println!("[IDLE: {}] -- IDLE timed out (KeepAlive 29m). Envoi du DONE pour reset.", acc_name);
                    session = match idle.done().await {
                        Ok(s) => s,
                        Err(e) => {
                            eprintln!("[IDLE: {}] ❌ Erreur lors du DONE: {}", acc_name, e);
                            break;
                        }
                    };
                }
                NewData(data) => {
                    let s = String::from_utf8_lossy(data.borrow_owner());
                    println!("[IDLE: {}] -- IDLE data reçue:\n{}", acc_name, s.trim());
                    
                    // ON SORT DE L'IDLE
                    session = match idle.done().await {
                        Ok(s) => s,
                        Err(e) => {
                            eprintln!("[IDLE: {}] ❌ Erreur lors du DONE après data: {}", acc_name, e);
                            break;
                        }
                    };

                    // ON SYNCHRONISE
                    trigger_sync(&acc_name, &app_handle).await;
                }
            }
        }

        println!("[IDLE: {}] -- logging out", acc_name);
        // let _ = session.logout().await;
        
        println!("[IDLE: {}] 💤 Pause 10s avant reconnexion globale...", acc_name);
        time::sleep(Duration::from_secs(10)).await;
    }
}


// ---------------------------------------------------------
// POINT D'ENTRÉE TAUXI
// ---------------------------------------------------------

pub fn start_imap_idle_daemons(app_handle: AppHandle) {
    // Same .mbsyncrc as the settings (honours a custom `mbsyncrc_path`).
    let custom_path = ConfigManager::load().ok().and_then(|c| c.mbsyncrc_path);
    let path = ConfigManager::resolve_config_path(&custom_path, ".mbsyncrc");
    let accounts = mbsync_config::load(path.as_deref()).imap_accounts;
    println!("[IDLE-MANAGER] Lancement des tâches Tokio pour {} comptes.", accounts.len());

    for account in accounts {
        let handle_clone = app_handle.clone();
        
        tauri::async_runtime::spawn(async move {
            start_idle_worker(account, handle_clone).await;
        });
    }
}