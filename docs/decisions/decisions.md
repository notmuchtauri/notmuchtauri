# Décisions Architecturales (ADR) — NotMuchTauri
*Créé : 2026-12-16 (reconstruit depuis l'analyse du code source)*

---

## ADR-001 : Délégation totale aux outils CLI Unix

**Statut** : Adopté

**Contexte** : Besoin d'un moteur de recherche mail, d'un client IMAP et d'un agent SMTP. Les développer from scratch représenterait des mois de travail avec des risques de sécurité élevés.

**Décision** : Déléguer entièrement :
- Recherche/indexation → **notmuch** (CLI + JSON)
- Envoi → **msmtp** (stdin pipe)
- Synchronisation IMAP → **mbsync** (invoqué par le daemon IDLE)

**Conséquences** :
- ✅ Backend Rust minimal et maintenable
- ✅ Bénéfice immédiat des performances de notmuch (Xapian)
- ✅ Respect de l'écosystème Unix existant des utilisateurs
- ❌ Dépendances système obligatoires (binaires à installer séparément)
- ❌ Pas de portabilité Windows/macOS facile

---

## ADR-002 : Architecture Tauri v2 (Rust + WebView)

**Statut** : Adopté

**Contexte** : Besoin d'une application de bureau native capable d'appeler des processus système et de gérer des connexions réseau, avec une UI web moderne.

**Décision** : Utiliser **Tauri v2** avec backend Rust + frontend Vue 3 via WebView. Communication via `invoke()` / events (IPC sécurisé).

**Conséquences** :
- ✅ Bundle léger comparé à Electron
- ✅ Accès natif aux API système via Rust
- ✅ Clés API non exposées au DOM
- ❌ Complexité de la chaîne de build (Rust + Node)
- ❌ Courbe d'apprentissage Rust

---

## ADR-003 : Sérialisation JSON avec serde (camelCase)

**Statut** : Adopté

**Contexte** : Le pont Tauri échange du JSON entre Rust (snake_case) et TypeScript (camelCase).

**Décision** : Utiliser `#[serde(rename_all = "camelCase")]` sur toutes les structs exposées. Les types TypeScript dans `types.ts` sont maintenus à la main comme miroir.

**Conséquences** :
- ✅ Zéro friction côté frontend
- ❌ Duplication du modèle Rust/TypeScript à maintenir manuellement

---

## ADR-004 : LLM via API compatible OpenAI

**Statut** : Adopté

**Contexte** : Intégration d'un copilote IA. Choix entre SDK propriétaire, API directe, ou modèle local embarqué.

**Décision** : Utiliser le protocole **OpenAI Chat Completions** (`/v1/chat/completions`) via `tauri-plugin-http`. URL, clé et modèle configurables par l'utilisateur.

**Conséquences** :
- ✅ Compatible OpenAI, Anthropic (via proxy), Mistral, Ollama, LM Studio…
- ✅ Clé API côté backend Rust uniquement
- ❌ Pas de streaming (réponse en un bloc)
- ❌ Historique multi-tour géré uniquement côté Vue

---

## ADR-005 : Daemon IMAP IDLE natif (async-imap)

**Statut** : Adopté

**Contexte** : Besoin d'une synchronisation quasi-temps-réel sans polling lourd.

**Décision** : Implémenter un daemon IMAP IDLE par compte dans `idle.rs` (async-imap + async-tls). Le daemon parse `~/.mbsyncrc` directement et déclenche `mbsync` + `notmuch new` à chaque notification.

**Conséquences** :
- ✅ Réactivité quasi-temps-réel
- ✅ Réutilise la configuration mbsync existante
- ✅ Reconnexion automatique
- ❌ Parsing `.mbsyncrc` dupliqué entre `idle.rs` et `config.rs` → voir T-05

---

## ADR-006 : Construction MIME via `lettre`

**Statut** : Adopté

**Contexte** : msmtp envoie des messages mais ne les construit pas. L'envoi HTML avec pièces jointes nécessite une construction MIME correcte.

**Décision** : Utiliser la crate **`lettre`** pour construire le message MIME complet (multipart HTML/texte, pièces jointes) côté Rust, puis piper vers `msmtp -t`.

**Conséquences** :
- ✅ Construction MIME robuste
- ✅ Support natif HTML + pièces jointes + réutilisation de parts notmuch
- ❌ Dépendance supplémentaire (`lettre`)

---

## ADR-007 : File d'attente Outbox locale

**Statut** : Adopté

**Contexte** : Si msmtp échoue (réseau indisponible), l'email ne doit pas être perdu.

**Décision** : File d'attente basée sur des fichiers `.eml` temporaires. Un daemon tokio (`process_outbox_daemon`) retraite périodiquement les mails en attente.

**Conséquences** :
- ✅ Résilience aux coupures réseau
- ✅ Pas de base de données nécessaire
- ❌ Pas d'UI pour visualiser/gérer l'Outbox

---

## ADR-008 : Configuration JSON dans `~/.config/`

**Statut** : Adopté

**Contexte** : Besoin de persister les préférences utilisateur.

**Décision** : Stocker la configuration dans `~/.config/notmuchtauri/config.json` via `ConfigManager`. Toutes les valeurs sont `Option<T>` avec des défauts raisonnables.

**Conséquences** :
- ✅ Format lisible et éditable manuellement
- ✅ Respect des conventions XDG Linux
- ❌ Pas de validation de schéma JSON
- ❌ Valeur par défaut `calendaremail` hardcodée → voir T-06

---

## ADR-009 : TipTap comme éditeur HTML principal

**Statut** : Adopté (Quill à supprimer)

**Contexte** : La composition HTML nécessite un éditeur riche bien intégré Vue 3.

**Décision** : Utiliser **TipTap v3** (ProseMirror) comme éditeur principal. `@vueup/vue-quill` est présent comme artefact legacy.

**Conséquences** :
- ✅ Éditeur moderne, extensible, natif Vue 3
- ❌ Quill toujours dans les dépendances → bundle inutilement lourd → voir T-08

---

## ADR-010 : Pagination backend (`--limit` / `--offset`)

**Statut** : Adopté

**Contexte** : Les boîtes mail peuvent contenir des milliers de messages.

**Décision** : Utiliser `--limit` / `--offset` de `notmuch search` pour la pagination. Total obtenu séparément via `notmuch count`. Taille de page configurable (défaut 1000).

**Conséquences** :
- ✅ Performance constante quel que soit le volume
- ❌ Deux appels CLI par recherche (count + search)
- ❌ Défaut 1000 messages/page potentiellement élevé

---

## ADR-011 : Pas de streaming pour le LLM

**Statut** : Adopté (à reconsidérer)

**Contexte** : L'implémentation initiale du copilote IA attend la réponse complète avant de l'afficher.

**Décision** : Réponse LLM en un seul bloc. `tauri-plugin-http` supporte les streams SSE mais n'est pas utilisé pour cela.

**Conséquences** :
- ✅ Implémentation simple
- ❌ UX dégradée pour les réponses longues (attente sans feedback)
- → Évolution possible : SSE + events Tauri pour le streaming

---

## ADR-012 : Stratégie de tests automatisés

**Statut** : Adopté (remplace « Absence de tests automatisés » ; T-10, T-11)

**Contexte** : Le MVP a été livré sans aucun test. Les régressions sur le parsing notmuch et le contrat IPC n'étaient pas détectées.

**Décision** :
- Tests Rust inline (`#[cfg(test)]`) sur fixtures JSON, sans dépendance externe.
- Contrat IPC testé via `tauri::test::mock_builder()` avec le JSON du frontend.
- Binaires CLI mockés par un faux exécutable en tête de `PATH` (aucune abstraction ajoutée au code de production).
- Environnement isolé (`HOME`, `XDG_CONFIG_HOME`, répertoire courant) derrière un verrou global.
- Détail : `docs/arch/testing.md`.

**Conséquences** :
- ✅ Parsing notmuch, config et contrat IPC couverts, exécutables en CI
- ✅ La config réelle de l'utilisateur n'est jamais lue ni écrite par les tests
- ❌ Mocks CLI Unix uniquement
- ❌ Pas de tests frontend (Vitest) ni end-to-end pour l'instant

---

## ADR-013 : `has_attachments` dérivé du tag notmuch `attachment`

**Statut** : Adopté (T-02)

**Contexte** : `search_messages` renvoyait `has_attachments: false` en dur. `notmuch search --format=json` ne fournit pas d'information sur les pièces jointes, hormis les tags.

**Options évaluées** :
- A : heuristique `total > 1` — fausse (un thread multi-messages n'implique pas de pièce jointe).
- B : `notmuch show --format=json` par thread — exact mais un appel CLI par ligne, inacceptable sur 1000 résultats.
- C : champ `query` de la recherche — ne contient que des identifiants de messages.
- D : tag `attachment` — ajouté automatiquement par `notmuch new` lors de l'indexation.

**Décision** : Option D. `has_attachments = tags.contains("attachment")`.

**Conséquences** :
- ✅ Coût nul, exact pour tout message indexé
- ❌ Dépend du tag automatique : si l'utilisateur le retire manuellement, l'indicateur disparaît
- ❌ Granularité thread : vrai dès qu'un message du thread a une pièce jointe
