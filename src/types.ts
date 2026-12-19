export interface Message {
  id: string;
  subject: string;
  from: string;
  to: string;
  date: string;
  body: string;
  tags: string[];
  is_read: boolean;
  has_attachments: boolean;
  /** Messages du fil et date du dernier : changent quand le fil change. */
  total?: number;
  timestamp?: number;
}

export interface FolderNode {
  name: string;
  path: string;
  is_maildir: boolean;
  children: FolderNode[];
}

export interface AccountConfig{
  id:string,
  label: string,
  email: string,
  sent_folder?:string,
  drafts_folder?: string,
  /** Signature en texte, ajoutée aux messages écrits depuis ce compte. */
  signature?: string,
  is_default:boolean
}
export interface MaildirStoreConfig {
     name: string,
     path: string,
    inbox: string,
    accountname:string,
}

export interface LlmConfig {
  api_url: string;
  api_key: string;
  model: string;
}

export interface ShortcutConfig {
   shortcut: string,
   text: string
}

export interface AppConfig {
  
  notmuch_config_path?:string,
  mbsyncrc_path?: string,
  msmtprc_path?: string,
  maildir_stores?: MaildirStoreConfig[],

  root_mail_dir: string;
//  default_path: string;
  limit:number,
  accounts: AccountConfig[]
  default_sent_folder:string,
  rmtmmail?: string
  lthostport?: string
  calendaremail?: string | null
  llm: LlmConfig | null;  
  shortcuts: ShortcutConfig[];
  rules?: TagRule[];
  notifications?: boolean;
  translate_language?: string | null;
  html_dark_mode?: HtmlDarkPref | null;
  remote_images?: RemoteImagesPref | null;
  /** Signature sous la citation d'une réponse (au-dessus par défaut). */
  signature_below_quote?: boolean | null;
  /** Dossier des contacts (vCards) ; vide : dossier par défaut. */
  contacts_dir?: string | null;
  /** Annuaire LDAP consulté par la complétion et l'onglet Contacts. */
  ldap?: LdapConfig | null;
  /** Synchronisation CardDAV du dossier des contacts. */
  carddav?: CardDavConfig | null;
  /** Brouillons non modifiés depuis ce nombre de jours mis à la corbeille chaque jour (vide : jamais). */
  drafts_max_age_days?: number | null;
  trusted_image_senders?: string[] | null;
  favorite_lists?: string[] | null;
}

  export interface SearchResult {
       messages: Message[],
      total: number,
  }

export interface Thread {
  id: string;
  messages: string[];
  subject: string;
  last_message_date: string;
  participant_count: number;
}

export interface Attachment {
  filename: string;
  content_type: string;
  size: number;
  path: string;
}

/** Mode d'une fenêtre de rédaction ; « draft » rouvre un brouillon. */
export type ReplyMode = 'reply' | 'reply-all' | 'forward' | 'forward-attachment' | 'editasnew' | 'new' | 'none' | 'draft'

/** État de la fenêtre de rédaction enregistré avec un brouillon (en-tête X-NotmuchTauri-Draft). */
export interface DraftState {
  account: string | null;
  isHtml: boolean;
  mode: string;
  originalId: string | null;
  inReplyTo: string | null;
  references: string | null;
  bcc: string[];
  messageAttachments: { messageId: string; name: string }[];
}


export interface AttachmentDto {
  partId: number;
  filename: string;
  contentType: string;
  contentId: string | null;
}

export interface ThreadDto {
  roots: MessageDto[];
}

export interface MessageDto {
  id: string;
  subject: string;
  from: string;
  to: string;
  cc: string;
  date: string;
  timestamp: number;
  htmlBody: string | null;
  textBody: string | null;
  inlineImages: AttachmentDto[];
  attachments: AttachmentDto[];
  replies: MessageDto[];
    tags: string[];
  invitation?: InvitationDto | null;

}

export interface AddressMatch {
     name: string,
     email: string,
}



export interface AttachmentPayload {
  path: string;
  mimeType?: string;
}

export interface EmailPayload {
  from: string;
  to: string[];
  cc: string[];
  bcc: string[];
  subject: string;
  body: string;
  isHtml: boolean;
  attachments: AttachmentPayload[];
  account?: string;
  sentFolder:string
}

// --- Interfaces pour l'API LanguageTool ---
export  interface LTReplacement {
  value: string;
}

export interface LTContext {
  text: string;
  offset: number;
  length: number;
}

export interface ErrorOverlay {
  match: LTMatch;
  bounds: { top: number; left: number; width: number; height: number };
}


export interface LTMatch {
  message: string;
  shortMessage: string;
  replacements: LTReplacement[];
  offset: number;
  length: number;
  context: LTContext;
  rule: {
    id: string;
    description: string;
  };
}

/** Text selected by the user, sent to the AI copilot as context instead of the whole mail. */
export interface CopilotSelection {
  text: string
  /** Where the selection lives, for replacing it with the answer (owned by the parent). */
  target?: unknown
}

export interface IcsPerson {
  email: string;
  name: string | null;
  partstat: string | null;
}

export interface IcsTime {
  /** `2026-12-18` or `2026-12-18T16:00:00`, wall time in `tzid`. */
  local: string;
  allDay: boolean;
  utc: boolean;
  tzid: string | null;
}

/** Calendar part of a message (text/calendar), parsed by the backend. */
export interface InvitationDto {
  partId: number;
  method: string;
  uid: string;
  summary: string;
  location: string | null;
  description: string | null;
  start: IcsTime | null;
  end: IcsTime | null;
  organizer: IcsPerson | null;
  attendees: IcsPerson[];
  recurring: boolean;
  sequence: number;
  status: string | null;
}

/** Suggestions of the LLM for a thread (tags, RTM task, calendar event). */
export interface ThreadSuggestions {
  tags: { tag: string; existing: boolean }[];
  task: { title: string; due: string | null } | null;
  event: { summary: string; start: string; end: string | null; location: string | null } | null;
}

export interface MailingList {
  tag: string
  name: string
  unread: number
  total: number
}

export interface Mailto {
  to: string
  subject: string
  body: string
}

export interface UnsubscribeInfo {
  oneClick: string | null
  mailto: Mailto | null
  web: string | null
}

export interface TagRule {
  name: string
  query: string
  add: string[]
  remove: string[]
  enabled: boolean
}

export interface RulePreview {
  matching: number
  toChange: number
}

export interface OutboxEntry {
  id: string
  account: string | null
  recipients: string[]
  sentFolder: string
  subject: string
  created: number
  attempts: number
  lastAttempt: number | null
  lastError: string | null
  stopped: boolean
}

/** Rendu des mails HTML en thème sombre : auto (selon les couleurs du message), toujours sombre, toujours clair. */
export type HtmlDarkPref = 'auto' | 'dark' | 'light'
/** Images distantes des mails HTML : bloquées (défaut) ou chargées. */
export type RemoteImagesPref = 'block' | 'allow'

/** Contact du carnet d'adresses (une vCard du dossier des contacts). */
export interface Contact {
  /** Nom du fichier .vcf ; vide pour un contact pas encore enregistré. */
  id: string
  uid: string
  fullName: string
  emails: string[]
  phones: string[]
  org: string
  title: string
  note: string
}

export interface ContactImportReport {
  added: number
  updated: number
  skipped: number
}

export interface LdapConfig {
  enabled?: boolean | null
  url: string
  base_dn: string
  bind_dn?: string | null
  bind_password?: string | null
  /** Commande qui affiche le mot de passe (remplace bind_password). */
  bind_password_command?: string | null
  /** Filtre avec {q} à la place de la saisie ; vide : filtre par défaut. */
  filter?: string | null
  /** StartTLS pour une URL ldap:// (vrai par défaut). */
  starttls?: boolean | null
}

/** Personne trouvée dans l'annuaire LDAP. */
export interface DirectoryEntry {
  dn: string
  name: string
  emails: string[]
  phones: string[]
  org: string
  title: string
}

export interface CardDavConfig {
  enabled?: boolean | null
  url: string
  username: string
  password?: string | null
  /** Commande qui affiche le mot de passe (remplace password). */
  password_command?: string | null
  addressbook_url?: string | null
}

export interface CardDavAddressBook {
  url: string
  name: string
}

export interface CardDavReport {
  received: number
  sent: number
  deletedLocal: number
  deletedRemote: number
  conflicts: number
  errors: string[]
}

export interface CardDavStatus {
  lastSync: number | null
  report: CardDavReport | null
  error: string | null
  running: boolean
  configured: boolean
}

export interface OldDrafts {
  count: number
  /** Date (secondes Unix) du plus ancien. */
  oldest: number | null
}
