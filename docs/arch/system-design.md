# System Design — NotMuchTauri
*Mis à jour : 2026-12-16 (analyse du code source)*

---

## 1. Vue d'Ensemble

NotMuchTauri est un client mail de bureau construit avec **Tauri v2** (backend Rust) + **Vue 3** (frontend TypeScript). L'application délègue entièrement la gestion du courrier aux outils CLI Unix classiques (`notmuch`, `msmtp`, `mbsync`) et les orchestre via un pont IPC sécurisé.

### Architecture en couches

```
┌──────────────────────────────────────────────────────────────┐
│                     Frontend (Vue 3 / TS)                    │
│  App.vue ─ FolderTree ─ ThreadView ─ MailDetail ─ Compose   │
│  AiCopilot ─ SettingsModal ─ IcsEventModal ─ RtmTaskModal   │
└───────────────────────────┬──────────────────────────────────┘
                            │  Tauri IPC (invoke / events)
┌───────────────────────────▼──────────────────────────────────┐
│                    Backend Rust (lib.rs)                      │
│  Commandes Tauri exposées :                                   │
│  search_messages · get_message_details · get_message_part    │
│  save_message_part · modify_message_tag · modify_thread_tag  │
│  get_reply_data · lookup_address · send_email                │
│  send_ics_email · ask_llm · get_config · save_config        │
│  scan_mail_folders                                            │
└──┬──────────────┬────────────────┬──────────┬────────────────┘
   │              │                │          │
   ▼              ▼                ▼          ▼
notmuch        msmtp            LLM API    IMAP IDLE
(CLI)          (CLI)         (OpenAI-compat)  (async-imap)
```

---

## 2. Modules Backend Rust

| Module | Fichier | Rôle |
|--------|---------|------|
| `notmuch` | `notmuch.rs` | Wrapper autour du binaire `notmuch`. Parse le JSON de sortie en structs typés Rust. Gestion des threads, pièces jointes, tags, adresses. |
| `msmtp` | `msmtp.rs` | Construction du message RFC MIME via la crate `lettre`, envoi via le binaire `msmtp`, file d'attente Outbox (daemon tokio), insertion dans notmuch après envoi. |
| `config` | `config.rs` | Lecture/écriture de `~/.config/notmuchtauri/config.json`. Expansion `~/`. Structures : `AppConfig`, `AccountConfig`, `MaildirStoreConfig`, `LlmConfig`, `ShortcutConfig`. |
| `folder_scan` | `folder_scan.rs` | Détection récursive des répertoires Maildir (présence de `cur/`, `new/`, `tmp/`). Produit un arbre `FolderNode`. |
| `llm` | `llm.rs` | Appel HTTP vers une API compatible OpenAI (`/chat/completions`). Utilise `tauri_plugin_http::reqwest`. Modèle, URL, clé API configurables par l'utilisateur. |
| `idle` | `idle.rs` | Démon IMAP IDLE par compte. **Parse directement `~/.mbsyncrc`** (indépendamment de `ConfigManager`). Lance `mbsync` + `notmuch new` à chaque notification, puis émet l'événement Tauri `mail-sync-done`. |
| `notmuch_ext` | `notmuch_ext.rs` | Fichier prototype non exposé — contient une ébauche de `get_thread_messages`. **Non utilisé en production.** À nettoyer (voir T-07). |

---

## 3. Flux de Données Détaillés

### 3.1 Lecture & Navigation (`notmuch search`)

```
Vue: search() --invoke("search_messages", {query, limit, sort, offset})--> Rust
  Rust: NotMuchWrapper::search()
    ├─ notmuch count <query>              → total pour la pagination
    └─ notmuch search --format=json ...  → Vec<MessageElement>
  Rust: map MessageElement → Message (struct simplifié)
  Rust: SearchResult { messages, total } --> Vue
Vue: affiche liste paginée (pageSize configurable, défaut 1000)
```

Construction de la requête côté Vue :
```
path:"<relativePath>/**"  [+ query utilisateur]
```
La recherche applique toujours un filtre `path:` sur le dossier courant sélectionné.

> ⚠️ **Dette T-01/T-02** : `is_read` et `has_attachments` sont actuellement codés en dur à `false`. `is_read` doit être dérivé de l'absence du tag `unread` dans `MessageElement.tags`. `has_attachments` nécessite un appel `notmuch show` supplémentaire ou l'analyse des parts MIME.

### 3.2 Affichage du Thread (`notmuch show`)

```
Vue: openThread(id) --invoke("get_message_details", {id, exclude})--> Rust
  Rust: NotMuchWrapper::get_thread_details()
    └─ notmuch show --format=json --include-html thread:<id>
    └─ parse_to_dtos() : NotmuchOutputShow → Vec<ThreadDto>
       Chaque ThreadDto.roots[] est un arbre récursif de MessageDto
  Rust: Vec<ThreadDto> --> Vue
Vue: ThreadView / MailDetail affichent le thread imbriqué
```

Les images inline (`cid:`) sont résolues via `get_message_part` (renvoie du Base64).

### 3.3 Envoi d'Email (`msmtp`)

```
Vue: ComposeView --invoke("send_email", EmailPayload)--> Rust
  Rust: MSMTPWrapper::send_email()
    ├─ Construit le message MIME via `lettre` (multipart HTML, pièces jointes)
    ├─ Sérialise en bytes bruts RFC
    ├─ Tente l'envoi via msmtp (stdin pipe)
    │   ├─ Succès : NotMuchWrapper::insert_to_notmuch() → dossier Sent
    │   └─ Échec  : stocke dans la file Outbox (fichiers .eml temporaires)
    └─ Daemon Outbox (tokio interval) : retraite les mails en attente
```

Le `sent_folder` est configurable par compte (`AccountConfig.sent_folder`).

### 3.4 Synchronisation IMAP (IDLE daemon)

```
Au démarrage Tauri : start_imap_idle_daemons(app_handle)
  idle.rs parse ~/.mbsyncrc directement (indépendant de ConfigManager)
  Pour chaque IMAPAccount (uniquement SSL/TLS) :
    tokio::spawn → connexion IMAP TLS (async-imap + async-tls)
    IDLE loop :
      Attend notification serveur (timeout ~29min)
      → tokio::spawn("mbsync <account>")
      → tokio::spawn("notmuch new")
      → app.emit("mail-sync-done", account_name)
      Reconnexion automatique si timeout ou déconnexion
```

> ⚠️ **Dette T-05** : Le parsing de `.mbsyncrc` est dupliqué entre `idle.rs` et (anciennement) `config.rs`. Il doit être factorisé dans un module partagé.

Le frontend écoute `mail-sync-done` via `listen()` pour rafraîchir la liste automatiquement.

### 3.5 Intégration LLM (Copilote IA)

```
Vue: AiCopilot --invoke("ask_llm", {prompt, context, api_url, api_key, model})--> Rust
  Rust: LLMWrapper::ask_llm()
    └─ POST <api_url> (compatible OpenAI /chat/completions)
       Body: { model, messages: [system_prompt, user_msg], temperature: 0.7 }
    └─ Extrait choices[0].message.content
  Rust: String (réponse IA) --> Vue
Vue: AiCopilot affiche la réponse dans un historique de conversation
```

**Sécurité** : la clé API transite et est utilisée côté backend Rust uniquement. Elle ne touche jamais le DOM.

> ⚠️ **Dette** : Pas de streaming — la réponse arrive en un seul bloc. L'historique multi-tour est géré uniquement côté Vue (pas de contexte Rust persistant).

---

## 4. Configuration Applicative

La configuration est lue/écrite dans `~/.config/notmuchtauri/config.json` via `ConfigManager`.

| Champ | Type | Défaut | Description |
|-------|------|--------|-------------|
| `root_mail_dir` | `String?` | `~/mail` | Racine du répertoire mail |
| `maildir_stores` | `MaildirStoreConfig[]?` | `[]` | Comptes avec chemin, inbox, nom |
| `accounts` | `AccountConfig[]?` | `[]` | Profils d'envoi (email, sent_folder) |
| `limit` | `u16?` | `1000` | Nb max de messages par page |
| `default_sent_folder` | `String?` | `"Sent"` | Dossier d'envoi par défaut |
| `llm` | `LlmConfig?` | `null` | URL API, clé, modèle LLM |
| `mbsyncrc_path` | `String?` | `~/.mbsyncrc` | Chemin mbsyncrc (pour config UI) |
| `msmtprc_path` | `String?` | `~/.msmtprc` | Chemin msmtprc |
| `notmuch_config_path` | `String?` | `~/.notmuch-config` | Chemin config notmuch |
| `lthostport` | `String?` | `null` | Hôte:port LanguageTool local |
| `calendaremail` | `String?` | *(à corriger — voir T-06)* | Email pour invitations ICS |
| `shortcuts` | `ShortcutConfig[]?` | `null` | Raccourcis clavier → texte |
| `rmtmmail` | `String?` | `null` | Adresse email RTM (Remember The Milk) |

---

## 5. Stack Technique

| Couche | Technologie | Version |
|--------|-------------|---------|
| Framework desktop | Tauri | v2 |
| Backend | Rust | 2021 edition |
| Frontend framework | Vue | 3.5 |
| Langage frontend | TypeScript | ~6.0 |
| Build tool | Vite | 8.x |
| CSS | Tailwind CSS | 4.x |
| Éditeur HTML | TipTap | 3.x (+ Quill legacy, voir T-08) |
| HTTP client (Rust) | tauri-plugin-http (reqwest) | 2.x |
| MIME builder | lettre | 0.11 |
| IMAP IDLE | async-imap + async-tls | 0.11 / 0.13 |
| Async runtime | tokio | 1.52 |
| Sérialisation | serde / serde_json | 1.x |

---

## 6. Plugins Tauri Utilisés

| Plugin | Rôle |
|--------|------|
| `tauri-plugin-http` | Requêtes HTTP (LLM API) depuis Rust |
| `tauri-plugin-global-shortcut` | Raccourcis clavier globaux |
| `tauri-plugin-window-state` | Mémorisation position/taille fenêtre |
| `tauri-plugin-single-instance` | Instance unique |
| `tauri-plugin-dialog` | Boîtes de dialogue natif (save file, open) |
| `tauri-plugin-opener` | Ouverture de fichiers avec app système |

---

## 7. Dépendances Système Requises

Les binaires suivants doivent être installés sur l'hôte :

| Binaire | Rôle |
|---------|------|
| `notmuch` | Indexation et recherche mail (Xapian) |
| `msmtp` | Envoi SMTP |
| `mbsync` (isync) | Synchronisation IMAP → Maildir, invoqué par le daemon IDLE |

Ces outils ne sont pas embarqués dans le bundle — c'est un choix architectural délibéré (voir ADR-001).
