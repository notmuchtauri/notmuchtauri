# Stratégie de tests

```bash
cd src-tauri && cargo test --lib
```

Aucun test n'a besoin de notmuch, msmtp, mbsync ni du réseau. Les tests sont inline (`#[cfg(test)]`) pour accéder aux fonctions et commandes privées.

## Tests unitaires

| Module | Ce qui est testé | Données |
|---|---|---|
| `notmuch.rs` | `parse_to_dtos`, `find_text_parts`, `prepare_reply_body` | `fixtures/notmuch/show_thread.json` |
| `folder_scan.rs` | `is_maildir`, `scan` | arborescence créée dans un dossier temporaire |
| `config.rs` | chemin XDG, migration de l'ancien `config.json`, permissions 0600, `save` → `load` | dossier temporaire |
| `mbsync_config.rs` | parsing `.mbsyncrc` (IMAPS, Far/Near, Master/Slave) | chaîne inline |

## Tests de contrat IPC (`ipc_tests.rs`)

Les commandes sont appelées via `tauri::test::mock_builder()` (feature `test`, en `dev-dependencies`) avec **le JSON exact qu'envoie le frontend** (`invoke('save_config', { config })`), et la réponse JSON est vérifiée champ par champ. Un renommage de champ côté Rust casse donc un test.

## Isolation de l'environnement

`test_support::isolated_home(name)` renvoie un garde qui, pendant sa durée de vie :
- pointe `HOME`, `XDG_CONFIG_HOME` **et le répertoire courant** vers un dossier temporaire ;
- tient un verrou global : les tests tournent en parallèle et l'environnement est partagé par tout le processus ;
- restaure tout et supprime le dossier à la fin.

Tout test qui lit la config, `~/.mbsyncrc`, `~/.msmtprc` ou modifie `PATH` **doit** le tenir.

## Mock des binaires CLI

Le code appelle `Command::new("notmuch")` : on place un faux exécutable en tête de `PATH`, sans aucune abstraction dans le code de production.

```rust
let mut env = isolated_home("mon-test");
fake_notmuch(&mut env, r#"case "$1" in count) echo 2 ;; search) cat fixture.json ;; esac"#);
```

Le script peut aussi enregistrer ses arguments (`echo "$@" > args`) pour vérifier la ligne de commande construite. Limite : Unix uniquement (scripts `sh`), les tests correspondants sont en `#[cfg(unix)]`. Même approche pour `msmtp` ou `notmuch-addrlookup`.
