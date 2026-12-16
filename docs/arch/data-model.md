# Data Model — NotMuchTauri
*Mis à jour : 2026-12-16 (analyse du code source)*

---

## 1. Modèles Raw — Sortie `notmuch search` (Backend)

Désérialisés depuis `notmuch search --format=json`.

### `MessagElement` *(note : typo dans le nom — voir T-09)*
```rust
pub struct MessagElement {
    pub thread: String,         // ID du thread (ex: "000000000001234a")
    pub timestamp: i64,
    pub date_relative: String,  // Ex: "2 hours ago"
    pub matched: i64,           // Messages matchés dans ce thread
    pub total: i64,             // Total messages dans ce thread
    pub authors: String,        // Auteurs concaténés
    pub subject: String,
    pub query: Vec<Option<String>>,
    pub tags: Vec<String>,      // Ex: ["inbox", "unread"]
}

pub type Messag = Vec<MessagElement>;
```

### `SearchResultMessagInternal`
```rust
pub struct SearchResultMessagInternal {
    pub messages: Vec<MessagElement>,
    pub total: usize,   // Via `notmuch count` (appel séparé)
}
```

---

## 2. Modèles Raw — Sortie `notmuch show` (Backend)

Format JSON imbriqué de `notmuch show --format=json --include-html`.

### `NotmuchOutputShow`
```rust
pub type NotmuchOutputShow = Vec<Vec<ThreadNode>>;
```

### `ThreadNode`
```rust
// Tuple Struct correspondant à : [MessageInternal, [Vec<ThreadNode>]]
pub struct ThreadNode(pub MessageInternal, pub Vec<ThreadNode>);
```

### `MessageInternal`
```rust
pub struct MessageInternal {
    pub id: String,
    pub is_match: bool,         // Renommé ("match" est réservé en Rust)
    pub excluded: bool,
    pub filename: Vec<String>,  // Chemin(s) fichier Maildir (peut être plusieurs)
    pub timestamp: u64,
    pub date_relative: String,
    pub tags: Vec<String>,
    pub duplicate: u32,
    pub headers: HeadersInternal,
    pub body: Option<Vec<Value>>, // Parts MIME (serde_json::Value générique)
}
```

### `HeadersInternal`
```rust
pub struct HeadersInternal {
    pub subject: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub cc: Option<String>,
    pub reply_to: Option<String>,
    pub date: Option<String>,
}
```

---

## 3. DTOs Frontend — Contrat API Tauri → Vue

Sérialisés en JSON camelCase (`#[serde(rename_all = "camelCase")]`).

### `SearchResult` — Résultat paginé
```rust
// Retourné par: search_messages
pub struct SearchResult {
    pub messages: Vec<Message>,
    pub total: usize,
}
```

### `Message` — Entrée de liste
```rust
pub struct Message {
    pub id: String,         // = thread ID (clé pour ouvrir le thread)
    pub subject: String,
    pub from: String,       // = MessagElement.authors
    pub to: String,         // "Unknown" (non disponible en mode search)
    pub date: String,       // = date_relative
    pub body: String,       // "" (non chargé à ce stade)
    pub tags: Vec<String>,
    pub is_read: bool,      // ⚠️ Toujours false — voir T-01
    pub has_attachments: bool, // ⚠️ Toujours false — voir T-02
}
```

> **T-01** : `is_read` doit être calculé comme `!tags.contains("unread")` depuis `MessagElement.tags`. Zéro appel CLI supplémentaire requis.
>
> **T-02** : `has_attachments` nécessite soit une colonne dédiée dans `notmuch search` (non disponible), soit un appel `notmuch show --format=json` léger par message, soit une heuristique sur le nombre de messages dans le thread (`total > matched`). À évaluer.

### `ThreadDto`
```rust
// Retourné par: get_message_details
pub struct ThreadDto {
    pub roots: Vec<MessageDto>,
}
```

### `MessageDto` — Message complet avec hiérarchie
```rust
pub struct MessageDto {
    pub id: String,
    pub subject: String,
    pub from: String,
    pub to: String,
    pub cc: String,
    pub date: String,
    pub timestamp: u64,
    pub tags: Vec<String>,
    pub html_body: Option<String>,          // Corps HTML (sanitisé par DOMPurify côté Vue)
    pub text_body: Option<String>,          // Fallback texte brut
    pub inline_images: Vec<AttachmentDto>,  // Images CID
    pub attachments: Vec<AttachmentDto>,    // Pièces jointes téléchargeables
    pub replies: Vec<MessageDto>,           // Récursion pour l'arbre du thread
}
```

### `AttachmentDto`
```rust
pub struct AttachmentDto {
    pub part_id: u32,           // Numéro de part (pour `notmuch show --part=N`)
    pub filename: String,
    pub content_type: String,
    pub content_id: Option<String>, // Pour résoudre `<img src="cid:XXX">`
}
```

### `ReplyData`
```rust
// Retourné par: get_reply_data
pub struct ReplyData {
    pub to: String,
    pub cc: String,
    pub subject: String,
    pub body: String,
    pub bodyhtml: String,
}
```

### `AddressMatch`
```rust
// Retourné par: lookup_address
pub struct AddressMatch {
    pub name: String,
    pub email: String,
}
```

---

## 4. DTOs de Commande — Frontend → Backend

### `EmailPayload`
```rust
// Reçu par: send_email
pub struct EmailPayload {
    pub from: String,
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub bcc: Vec<String>,
    pub subject: String,
    pub body: String,
    pub is_html: bool,
    pub attachments: Vec<AttachmentPayload>,
    pub account: Option<String>,    // Nom du compte msmtp (`-a <account>`)
    pub sent_folder: String,
}
```

### `AttachmentPayload`
```rust
pub struct AttachmentPayload {
    pub path: String,
    pub mime_type: Option<String>,
    pub is_part: bool,       // true = pièce jointe issue d'un message notmuch existant
    pub part_id: i16,        // Numéro de part notmuch (si is_part = true)
    pub message_id: String,  // Message source (si is_part = true)
}
```

---

## 5. Modèle de Configuration (`AppConfig`)

Stocké dans `~/.config/notmuchtauri/config.json`.

```rust
pub struct AppConfig {
    pub root_mail_dir: Option<String>,
    pub mbsyncrc_path: Option<String>,
    pub msmtprc_path: Option<String>,
    pub notmuch_config_path: Option<String>,
    pub maildir_stores: Option<Vec<MaildirStoreConfig>>,
    pub limit: Option<u16>,
    pub accounts: Option<Vec<AccountConfig>>,
    pub default_sent_folder: Option<String>,
    pub rmtmmail: Option<String>,       // Email RTM (Remember The Milk)
    pub lthostport: Option<String>,     // LanguageTool host:port
    pub calendaremail: Option<String>,  // ⚠️ Défaut hardcodé — voir T-06
    pub llm: Option<LlmConfig>,
    pub shortcuts: Option<Vec<ShortcuConfig>>, // ⚠️ Typo dans le nom — voir T-09
}
```

### Sous-structures

```rust
pub struct MaildirStoreConfig {
    pub name: String,
    pub path: String,
    pub inbox: String,
    pub accountname: Option<String>,
}

pub struct AccountConfig {
    pub id: String,
    pub label: String,
    pub email: String,
    pub sent_folder: Option<String>,
    pub is_default: Option<bool>,
}

pub struct LlmConfig {
    pub api_url: Option<String>,
    pub api_key: Option<String>,
    pub model: Option<String>,
}
```

---

## 6. Arbre de Dossiers

```rust
pub struct FolderNode {
    pub name: String,
    pub path: String,
    pub is_maildir: bool, // true si cur/ + new/ + tmp/ présents
    pub children: Vec<FolderNode>,
}
```

---

## 7. Structures TypeScript Spécifiques au Frontend

Ces interfaces n'ont pas d'équivalent Rust direct.

### `LTMatch` — Correction grammaticale (LanguageTool)
```typescript
interface LTMatch {
  message: string;
  shortMessage: string;
  replacements: { value: string }[];
  offset: number;
  length: number;
  context: { text: string; offset: number; length: number };
  rule: { id: string; description: string };
}
```

Utilisées dans `ComposeView` pour superposer les erreurs grammaticales sur l'éditeur. L'API LanguageTool est appelée directement depuis le frontend (pas de proxy Rust).
