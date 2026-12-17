# Product Vision — NotMuchTauri
*Mis à jour : 2026-12-16 (analyse du code source)*

---

## 1. Pitch

NotMuchTauri est un **client mail de bureau moderne et intelligent** pour Linux, servant d'interface graphique aux outils CLI `notmuch` (indexation/recherche), `msmtp` (envoi) et `mbsync` (synchronisation IMAP). Il intègre un copilote IA et des outils de productivité avancés tout en maintenant une gestion locale des données.

---

## 2. Le Problème

L'écosystème `notmuch`/`msmtp`/`mbsync` offre une puissance, une vitesse et une fiabilité exceptionnelles, mais impose une barrière d'entrée élevée. NotMuchTauri vise à :

- Fournir une interface graphique moderne sans sacrifier la performance des outils CLI.
- Automatiser la synchronisation IMAP en arrière-plan via un daemon IDLE natif.
- Intégrer nativement un assistant IA pour l'aide à la rédaction.
- Rester 100 % local — les mails ne transitent jamais par un serveur tiers.

---

## 3. Public Cible

- Utilisateurs Linux/Unix gérant leurs mails localement au format **Maildir**.
- Power users souhaitant la vitesse de `notmuch` avec le confort d'une UI moderne.
- Utilisateurs souhaitant booster leur productivité email avec l'IA, sans cloud propriétaire.

---

## 4. Fonctionnalités Implémentées

### 4.1 Lecture & Navigation
- Arbre de dossiers : scan récursif Maildir, panneau gauche redimensionnable.
- Liste de messages paginée via `notmuch search` (taille de page configurable).
- Recherche full-text avec filtre `path:` automatique sur le dossier courant.
- Tri par date (newest-first).
- Thread view : hiérarchie récursive des conversations.
- Corps HTML sandboxé via DOMPurify.
- Images inline `cid:` embarquées dans les mails HTML.
- Mode d'exclusion (`--exclude=false`).

### 4.2 Gestion des Messages
- Tags : ajout/suppression sur message ou thread entier.
- Pièces jointes : liste, téléchargement (Base64 → fichier local).
- Réutilisation de pièces jointes existantes lors de la composition.

### 4.3 Composition & Envoi
- Éditeur HTML riche : TipTap v3 (Quill présent en legacy, voir T-08).
- Multi-comptes : sélection du profil d'envoi.
- Champs CC, BCC.
- Pièces jointes : fichiers locaux et pièces jointes de messages existants.
- Envoi via `msmtp` (pipe MIME construit par `lettre`).
- Insertion automatique dans le dossier Sent via `notmuch insert`.
- File d'attente Outbox résiliente (daemon tokio, retraitement automatique).
- Pré-remplissage de réponse (To, Cc, Subject, citation du corps).
- Autocomplétion d'adresses via `notmuch address`.

### 4.4 Correction Grammaticale (LanguageTool)
- Intégration optionnelle à LanguageTool (local ou distant).
- Configuration via `lthostport` dans `AppConfig`.
- Superposition des erreurs dans l'éditeur.

### 4.5 Synchronisation IMAP (Daemon IDLE)
- Daemon IMAP IDLE par compte (async-imap + TLS).
- Lecture automatique de `~/.mbsyncrc` pour détecter les comptes SSL.
- À chaque notification : `mbsync <compte>` + `notmuch new`.
- Émission de l'événement Tauri `mail-sync-done` → rafraîchissement UI.
- Reconnexion automatique.

### 4.6 Copilote IA
- Panneau collapsible disponible en lecture et en composition.
- API compatible OpenAI (OpenAI, Anthropic, Ollama, LM Studio…).
- Historique de conversation en session.
- Clé API gérée côté backend Rust uniquement.

### 4.7 Calendrier & Tâches
- Envoi d'invitations ICS par email (`send_ics_email`).
- Intégration RTM (Remember The Milk) : création de tâches depuis un mail via `rmtmmail`.

### 4.8 UX & Configuration
- Modal de paramètres (chemins, comptes, LLM, raccourcis).
- Raccourcis clavier configurables (insertion rapide de texte).
- 3 panneaux redimensionnables par drag.
- Instance unique (tauri-plugin-single-instance).
- Position/taille de fenêtre mémorisées (tauri-plugin-window-state).
- Raccourci clavier global configurable.

---

## 5. Hors-Scope (choix délibérés)

| Élément | Raison |
|---------|--------|
| Protocoles IMAP/SMTP natifs | Délégués à mbsync/msmtp |
| Base de données propre | notmuch (Xapian) est la source de vérité |
| Chiffrement PGP/S/MIME | Hors MVP |
| Calendrier intégré complet | Couvert partiellement via ICS |
| Application mobile | Non ciblé (dépendances CLI Linux) |
| Multi-plateforme Windows/macOS | Dépendances CLI Linux-centric |

---

## 6. Contraintes Majeures

| Contrainte | Détail |
|-----------|--------|
| **Dépendances système** | `notmuch`, `msmtp`, `mbsync` doivent être installés sur l'hôte |
| **Performance** | Pagination + filtre `path:` critiques sur grands volumes |
| **Sécurité** | Clé API LLM côté backend uniquement. CSP actuellement `null` → voir T-03 |
| **Format Maildir** | Seul format supporté (pas mbox) |
| **Mono-utilisateur** | Un utilisateur par instance |

---

## 7. Dette Technique

### Priorité haute

| ID | Description | Impact |
|----|-------------|--------|
| T-01 | `is_read` toujours `false` — doit utiliser `!tags.contains("unread")` | UX : marquage lu/non-lu absent |
| T-02 | `has_attachments` toujours `false` — doit analyser les parts MIME | UX : indicateur pièces jointes absent |
| T-03 | CSP `null` dans `tauri.conf.json` | Sécurité : XSS non mitigé |
| T-04 | Commande `greet` exposée en production | Surface d'attaque inutile |

### Priorité moyenne

| ID | Description | Impact |
|----|-------------|--------|
| T-05 | Parsing `.mbsyncrc` dupliqué (`idle.rs` / `config.rs`) | Maintenabilité |
| T-06 | Email par défaut `barais@irisa.fr` hardcodé dans `config.rs` | Utilisabilité pour tout autre utilisateur |
| T-07 | `notmuch_ext.rs` prototype non exposé et obsolète | Confusion, code mort |
| T-08 | TipTap et Quill coexistent dans les dépendances | Bundle inutilement lourd |

### Priorité basse

| ID | Description | Impact |
|----|-------------|--------|
| T-09 | Fautes de frappe dans les noms de structs (`MessagElement`, `ShortcuConfig`) | Lisibilité du code |
| T-10 | Aucun test unitaire Rust | Régresssions non détectées |
| T-11 | Aucun test d'intégration Tauri | Régressions IPC non détectées |
