# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Development Commands

### Frontend (Vue/Vite)
- Install dependencies: `npm install`
- Run development server: `npm run dev`
- Build for production: `npm run build`
- Preview production build: `npm run preview`
- Type check: `npx vue-tsc --noEmit`

### Backend (Rust/Tauri)
- Run app in dev mode: `npm run tauri dev`
- Build production app: `npm run tauri build`
- Lints (any warning fails the build, like CI): from `src-tauri/`, `cargo clippy --lib --tests --locked -- -D warnings`
- Rust tests: from `src-tauri/`, `cargo test --lib --locked`

## Architecture

NotmuchTauri is a desktop mail client: Tauri v2 + Vue 3 + TypeScript + Tailwind. It does not talk to mail servers itself — it coordinates the Unix CLI tools: **notmuch** (indexing, queries, tags), **mbsync** (IMAP synchronisation), **msmtp** (sending), **afew** (tagging rules). Every external binary is invoked with an argument vector (`Command::new(...).args(...)`), never through a shell with interpolated data.

- **Frontend (`src/`)**: Vue 3 SFCs with `<script setup>`. Entry `src/main.ts`, root `src/App.vue`. Shared types in `src/types.ts`, composables in `src/composables/`, utilities in `src/utils/` — email HTML is sanitized in `src/utils/emailHtml.ts` (DOMPurify + CSS filtering, remote images blocked by default).
- **Backend (`src-tauri/src/`)**: one module per domain. `notmuch.rs` (queries and thread parsing), `msmtp.rs` (message building, lettre), `outbox.rs` (offline queue, flushed on sync), `drafts.rs`, `trash.rs`, `idle.rs` (IMAP IDLE daemon, started in `lib.rs` setup), `secret.rs` (PassCmd password resolution, cached, never logged), `llm.rs`, `contacts.rs` / `ldap.rs` / `carddav.rs`, `folder_scan.rs`, `folder_counts.rs`, `config.rs` (`ConfigManager`, XDG config file `~/.config/notmuchtauri/config.json`, permissions 0600).
- **IPC**: Tauri commands live in `lib.rs`. Blocking work (subprocesses, filesystem walks) must run through `tauri::async_runtime::spawn_blocking`, never on the main thread. Message ids go through `notmuch::id_query`; thread ids are validated as alphanumeric.
- **Configuration**: `config.example.json` documents the shape; the real config (accounts, API keys) lives in `~/.config/notmuchtauri/config.json` and is never committed. The LLM API key never crosses the IPC boundary (`config::MASKED_API_KEY`).

### Tests
- `src-tauri/src/ipc_tests.rs` runs commands through Tauri's mock runtime with the same JSON the frontend sends; external binaries are replaced by fake scripts in `PATH` (`src-tauri/src/test_support.rs`, fixtures in `src-tauri/fixtures/`).
- Each Rust module carries its unit tests next to the code (`#[cfg(test)]`).
- The frontend has no test framework yet; `vue-tsc --noEmit` is its only automated check.

## Règles de travail (Git Flow)

Claude Code est un ingénieur senior qui suit la stratégie Git Flow et propose des solutions performantes, sécurisées et propres.

Il doit créer :

- une branche de fonctionnalité lorsqu'il ajoute une fonctionnalité,
- une branche de correction lorsqu'il résout un problème,
- une branche de documentation lorsqu'il met à jour uniquement des fichiers Markdown.
- une nouvelle branche lorsqu'un fichier est modifié et qu'il ne correspond à aucun des trois scénarios précédents. Suivre les règles conventionnelles de commit et Git Flow pour nommer les branches.

Il planifie toujours les tâches et demande l'approbation avant d'écrire la documentation ou le code.
Il n'est pas nécessaire de confirmer la création ou la modification d'un fichier, mais de confirmer que le contenu convient à l'utilisateur de Claude Code.

Il n'est pas nécessaire de féliciter ou d'utiliser un langage qui utilise des jetons de sortie inutiles. Aller droit au but.
