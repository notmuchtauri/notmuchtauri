# Project Task List - NotMuchTauri

Ce fichier suit l'avancement du développement. Chaque tâche doit être validée par rapport aux spécifications dans `/docs`.

## Phase 1 : Fondations et Connectivité (Le "Pont")
- [x] **Tâche 1 : Créer le wrapper Rust pour `notmuch`**
  - Implémenter l'exécution de `notmuch search --format=json`.
  - Parser le JSON vers les structures Rust.
  - Gérer les erreurs de binaire manquant.
- [x] **Tâche 2 : Implémenter la commande Tauri `search_messages`**
  - Exposer le wrapper via un `#[tauri::command]`.
  - Mapper les données brutes vers le type `Message` du frontend.
- [x] **Tâche 3 : Créer la liste de messages dans le frontend Vue**
  - Interface de recherche et affichage des résultats.
  - Gestion de la sélection d'un message.
- [x] **Tâche 4 : Implémenter la récupération des détails du message**
  - Commande `get_message_details` utilisant `notmuch show`.
  - Affichage du corps du mail dans `MailDetail.vue`.

## Phase 2 : Interaction et Gestion (Le "Client Mail")
- [x] **Tâche 5 : Implémenter la vue Conversation/Thread**
  - Créer la commande Rust `get_thread`.
  - Interface de rendu chronologique des messages.
- [x] **Tâche 6 : Implémenter la gestion des tags**
  - Commande `toggle_tag` (appel à `notmuch tag`).
  - UI pour ajouter/supprimer des tags.
- [x] **Tâche 7 : Implémenter l'envoi de mail via `msmtp`**
  - Interface de rédaction (Draft).
  - Construction du message RFC822 et pipe vers `msmtp`.
  - [x] Supporter les pièces jointes
  - [x] Supporter la complétion dans les adresses mails
  - [x] Supporter le reply/replyall/forward (Modifier le composant pour pouvoir injecter les paramètres sous forme de props)
  - [x] Agrandir la largeur de la modal

## Phase 3 : Intelligence Artificielle (L'"Assistant")
- [x] **Tâche 8 : Configurer le client API LLM dans Rust**
  - Gestion sécurisée des clés API (côté backend uniquement).
  - Client HTTP compatible OpenAI pour les requêtes vers le LLM.
- [x] **Tâche 9 : Implémenter l'analyse et la suggestion de réponse**
  - Analyse du contexte d'un mail.
  - Génération de brouillons de réponse intelligents.
  - [x] Insertion d'une zone sélectionnée à la fois pour le contexte et la réponse (#25)

## Phase 4 : Polissage et UX (La "Finition")
- [x] **Tâche 10 : Gestion des pièces jointes**
  - [x] Ouverture des fichiers via l'OS. (#22)
  - [x] Inline PDF avec pdfjs dans une modal (#23)
- [x] **Tâche 11 : Polissage UX et optimisations**
  - [x] Raccourcis clavier. (#26)
  - [x] Suppression de plusieurs threads sélectionnés (déjà en place : Ctrl/Maj+clic puis bouton Supprimer)
  - [x] Spam de plusieurs threads sélectionnés (déjà en place : Ctrl/Maj+clic puis bouton Spam)
  - [x] Expand du dossier par défaut sélectionné (#21)
  - [x] Design final.
- [x] **Tâche 12 : Transformer en ICS un message**
- [x] **Tâche 13 : Transformer en tâche un message** https://www.rememberthemilk.com/services/email/
- [x] **Tâche 14 : Instance unique**
- [x] **Tâche 15 : Refresh automatique des nouveaux mails (daemon IMAP IDLE)**
- [x] **Tâche 16 : Dossier par défaut des téléchargements et pièces jointes** — `feat/default-download-dir`
  - Ouvrir par défaut dans le dossier de téléchargement de l'utilisateur, celui que le système déclare
    (XDG `XDG_DOWNLOAD_DIR` sous Linux : `~/Téléchargements`, `~/Downloads`… selon la langue),
    via `downloadDir()` de `@tauri-apps/api/path`, sans deviner d'après la langue.
  - « Enregistrer sous » d'une pièce jointe : `defaultPath` = `<dossier de téléchargement>/<nom du fichier>`.
  - « Joindre un fichier » : `defaultPath` = dossier de téléchargement.
  - Repli si le dossier n'existe pas : dossier personnel (`homeDir()`).

## Phase 5 : Dette Technique & Sécurité

> Branche de référence pour chaque tâche indiquée. Créer la branche depuis `main`.

### Priorité haute

- [x] **T-01 : Calculer `is_read` depuis le tag `unread`** — `fix/is-read-flag` (#6)
  - Dans `lib.rs` > `search_messages` : remplacer `is_read: false` par `is_read: !elem.tags.contains(&"unread".to_string())`.
  - Mettre à jour `types.ts` si nécessaire.
  - Tester sur des messages avec et sans le tag `unread`.

- [x] **T-02 : Calculer `has_attachments`** — `fix/has-attachments-flag` (#7)
  - Évaluer l'option la moins coûteuse :
    - Option A : heuristique — `total > 1` (threads multi-messages).
    - Option B : appel `notmuch show --format=json` léger par thread (coûteux sur grande liste).
    - Option C : exploiter le champ `query` de `MessagElement` si disponible.
  - Implémenter l'option retenue, documenter le choix dans `docs/decisions/decisions.md` (ADR-013).

- [x] **T-03 : Activer une CSP stricte** — `fix/security-csp` (#8)
  - Dans `src-tauri/tauri.conf.json`, remplacer `"csp": null` par une politique restrictive.
  - Politique de départ : `"default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:;"`.
  - Vérifier que les images `cid:` (data URI) et les styles Tailwind restent fonctionnels.
  - Ajuster selon les erreurs CSP remontées en console.

- [x] **T-04 : Supprimer la commande `greet` de la production** — `fix/remove-greet-command` (#9)
  - Supprimer la fonction `greet()` dans `lib.rs`.
  - Supprimer `greet` du `invoke_handler!`.
  - Vérifier qu'aucun appel frontend ne référence `greet`.

### Priorité moyenne

- [x] **T-05 : Factoriser le parsing `.mbsyncrc`** — `fix/dedup-mbsyncrc-parser` (#10)
  - Créer un module `mbsync_config.rs` avec une fonction `parse_mbsyncrc() -> Vec<ImapAccount>`.
  - Remplacer les deux implémentations dans `idle.rs` et `config.rs` par des appels à ce module.
  - Exporter uniquement ce qui est nécessaire.

- [x] **T-06 : Supprimer l'email hardcodé `barais@irisa.fr`** — `fix/remove-hardcoded-email` (#11)
  - Dans `config.rs` > `impl Default for AppConfig` : remplacer `calendaremail: Some("barais@irisa.fr".to_string())` par `calendaremail: None`.
  - Mettre à jour la logique frontend pour gérer le cas `None` (champ vide dans les settings).

- [x] **T-07 : Nettoyer `notmuch_ext.rs`** — `fix/cleanup-notmuch-ext` (#12)
  - Évaluer si `get_thread_messages` mérite d'être intégré dans `notmuch.rs` ou supprimé.
  - Si supprimé : retirer le fichier et son référence dans `lib.rs`.
  - Si intégré : corriger les appels (`Self::search` a changé de signature), exposer en commande Tauri si utile.

- [x] **T-08 : Supprimer Quill, conserver TipTap uniquement** — `fix/editor-cleanup` (#13)
  - Vérifier qu'aucun composant Vue n'importe `@vueup/vue-quill`.
  - Supprimer `@vueup/vue-quill` de `package.json`.
  - Relancer `npm install` pour mettre à jour `package-lock.json`.

### Priorité basse

- [x] **T-09 : Corriger les fautes de frappe dans les noms de structs** — `fix/typos-struct-names` (#16)
  - `MessagElement` → `MessageElement` (dans `notmuch.rs`, `lib.rs`, `types.ts`)
  - `ShortcuConfig` → `ShortcutConfig` (dans `config.rs`, `types.ts`, `lib.rs`)
  - Migration en deux étapes : d'abord Rust (sans casser le frontend), puis TypeScript.
  - ⚠️ Breaking change sur l'API Tauri si les noms sérialisés changent — vérifier que `serde` utilise `rename_all` et non des noms explicites.

- [x] **T-10 : Ajouter des tests unitaires Rust** — `feat/rust-unit-tests` (#17)
  - Priorité sur `notmuch.rs` : tester `parse_to_dtos()` avec des fixtures JSON.
  - Tester `FolderScanner::is_maildir()`.
  - Tester `ConfigManager::load()` / `save()` sur un fichier temporaire.
  - Framework : tests inline Rust (`#[cfg(test)]`).

- [x] **T-11 : Ajouter des tests d'intégration Tauri** — `feat/integration-tests` (#18)
  - Utiliser `tauri::test` (disponible en Tauri v2).
  - Tester le contrat IPC : `get_config`, `save_config`, `search_messages` (avec un notmuch mock).
  - Documenter la stratégie de mock des binaires CLI.

## Phase 6 : Productivité et IA

> Ordre conseillé : 17 → 18 → socle IA + 19 → 20 → 21. Les fonctions IA ne s'exécutent que sur clic, jamais automatiquement.

- [x] **Tâche 17 : Autocomplétion d'adresses fiable** — `feat/address-autocomplete`
  - Carnet d'adresses en cache : destinataires de mes envois avec leur fréquence (`notmuch address` sur mes messages envoyés, ~20 s une fois), dans `~/.cache/notmuchtauri/addresses.json` (0600), reconstruit en tâche de fond une fois par jour. Recherche en mémoire, instantanée, sans casse ni accents ; début de mot d'abord, puis fréquence.
  - Complément par `notmuch-addrlookup` à partir de 3 caractères (personnes qui m'ont écrit). `notmuch address` sur toute la base est écarté : plus d'une minute pour « ma » sur 640 k messages.
  - Suggestions dès 2 caractères ; minuterie par champ (À / Cc / Cci) ; gestion d'erreur (plus d'indicateur bloqué).
  - Plusieurs adresses par virgule, point-virgule ou collage ; adresse complète conservée en quittant le champ ; retirer une pastille la retire aussi de l'envoi.
  - Tests Rust avec un faux notmuch.
- [x] **Tâche 18 : Répondre aux invitations d'agenda** — `feat/ics-reply`
  - Détecter une invitation reçue (`text/calendar`, `METHOD:REQUEST`) et afficher une carte : titre, date, lieu, organisateur.
  - Boutons Accepter / Peut-être / Refuser : envoi d'un `METHOD:REPLY` (même `UID`, `PARTSTAT`) à l'organisateur via msmtp.
  - Parsing ICS en Rust, testé (fuseaux horaires, journées entières).
- [x] **Tâche 19 : Réponses rapides suggérées par l'IA** — `feat/ai-quick-replies`
  - Socle commun : helper Rust de réponse structurée (JSON) du LLM, avec parsing robuste et tests.
  - Bouton « Suggérer des réponses » sous le dernier message : 3 réponses courtes ; un clic ouvre une réponse pré-remplie, jamais d'envoi automatique.
- [x] **Tâche 20 : Tags et actions suggérés par l'IA** — `feat/ai-suggestions`
  - Sur un fil : tags proposés (application en un clic), tâche RTM et événement ICS pré-remplis dans leurs modales. Chaque suggestion est confirmée.
- [x] **Tâche 21 : Résumé de la boîte de réception par l'IA** — `feat/ai-inbox-summary`
  - Bouton dans la liste : une ligne par fil non lu (~30 max), triée par priorité (haute / normale / basse) ; clic sur une ligne pour ouvrir le fil.

## Phase 7 : Tri du courrier et confort

> Ordre conseillé : 22 → 23 → 24 (la sourdine s'appuie sur le moteur de règles) ; 25 à 28 sont indépendantes. Toute action de masse (marquer lu, appliquer une règle à l'existant, se désabonner) est confirmée avant exécution.

- [x] **Tâche 22 : Vue des listes de diffusion** — `feat/mailing-lists-view`
  - Section « Listes » dans la barre latérale : une entrée par tag `lists/…` avec son nombre de non-lus (un seul appel `notmuch count --batch`), rafraîchie après chaque synchronisation.
  - Un clic affiche la liste ; « Tout marquer lu » par liste, après confirmation.
  - Désabonnement via l'en-tête `List-Unsubscribe` : en un clic si la liste le permet (RFC 8058, `List-Unsubscribe-Post`), sinon message de désinscription pré-rempli à vérifier et envoyer soi-même ; toujours après confirmation.
- [x] **Tâche 23 : Règles de tri** — `feat/tagging-rules`
  - Règles « requête notmuch → tags à ajouter / retirer » (ex. `from:x@y` → `+projet -inbox`), éditées dans les paramètres et stockées dans la configuration.
  - Appliquées automatiquement après chaque synchronisation (après `notmuch new`) aux nouveaux messages ; bouton pour les appliquer à l'existant, avec le nombre de messages concernés avant confirmation.
- [x] **Tâche 24 : Mettre un fil en sourdine** — `feat/mute-thread`
  - Action « Mettre en sourdine » sur un fil (tag `muted`) ; après chaque synchronisation, les nouvelles réponses d'un fil en sourdine quittent la boîte de réception (via le moteur de règles de la tâche 23).
- [x] **Tâche 25 : Notifications de bureau** — `feat/notifications`
  - Après synchronisation, une notification par nouveau message non lu de la boîte de réception (expéditeur, objet ; regroupées au-delà de 3), hors listes de diffusion et fils en sourdine.
  - Un clic met la fenêtre au premier plan et ouvre le fil ; désactivable dans les paramètres.
- [x] **Tâche 26 : Boîte d'envoi** — `feat/outbox`
  - Si l'envoi msmtp échoue (hors ligne, serveur indisponible), le message est conservé dans `~/.local/share/notmuchtauri/outbox/` (0600) au lieu d'être perdu.
  - Renvoi automatique toutes les quelques minutes et après chaque synchronisation ; vue « Envoi en attente » pour envoyer tout de suite ou annuler.
- [x] **Tâche 27 : Recherche en langage naturel** — `feat/ai-search`
  - Mode ✨ dans la barre de recherche : « PDF d'Alice le mois dernier » → `from:alice and attachment:pdf and date:1M..`.
  - La requête générée est affichée et modifiable avant exécution ; rien ne s'exécute sans être vu.
- [ ] **Tâche 28 : Traduire un message** — `feat/ai-translate`
  - Bouton « Traduire » sur un message : traduction affichée sous l'original (français par défaut, langue configurable), retour à l'original possible.
  - Messages longs découpés en morceaux, comme pour le résumé.
