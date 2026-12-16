//! Helpers shared by tests that touch process-wide state (environment variables).

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

static ENV_LOCK: Mutex<()> = Mutex::new(());

/// Points `HOME`, `XDG_CONFIG_HOME`, `XDG_CACHE_HOME`, `XDG_DATA_HOME` and the working directory at a fresh temporary
/// directory for the lifetime of the guard, so tests never read or write the user's
/// real files (including a legacy `./config.json` that `ConfigManager` would migrate).
/// Tests run in parallel threads: every test that changes the environment must hold it.
pub struct IsolatedHome {
    pub dir: PathBuf,
    saved: Vec<(&'static str, Option<std::ffi::OsString>)>,
    saved_cwd: PathBuf,
    _lock: MutexGuard<'static, ()>,
}

pub fn isolated_home(name: &str) -> IsolatedHome {
    let lock = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("notmuchtauri-home-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".config")).unwrap();
    let mut saved = Vec::new();
    for (key, val) in [
        ("HOME", dir.clone()),
        ("XDG_CONFIG_HOME", dir.join(".config")),
        ("XDG_CACHE_HOME", dir.join(".cache")),
        ("XDG_DATA_HOME", dir.join(".local/share")),
    ] {
        saved.push((key, std::env::var_os(key)));
        std::env::set_var(key, val);
    }
    let saved_cwd = std::env::current_dir().unwrap();
    std::env::set_current_dir(&dir).unwrap();
    IsolatedHome { dir, saved, saved_cwd, _lock: lock }
}

impl IsolatedHome {
    /// Sets another variable, restored when the guard is dropped.
    pub fn set_var(&mut self, key: &'static str, val: impl AsRef<std::ffi::OsStr>) {
        self.saved.push((key, std::env::var_os(key)));
        std::env::set_var(key, val);
    }
}

impl Drop for IsolatedHome {
    fn drop(&mut self) {
        for (key, val) in self.saved.drain(..).rev() {
            match val {
                Some(v) => std::env::set_var(key, v),
                None => std::env::remove_var(key),
            }
        }
        let _ = std::env::set_current_dir(&self.saved_cwd);
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Installs a fake `notmuch` (a shell script) first in PATH for the guard's lifetime.
#[cfg(unix)]
pub fn fake_notmuch(env: &mut IsolatedHome, script: &str) {
    use std::os::unix::fs::PermissionsExt;
    let bin = env.dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let exe = bin.join("notmuch");
    std::fs::write(&exe, format!("#!/bin/sh\n{script}\n")).unwrap();
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut paths = vec![bin];
    paths.extend(std::env::split_paths(&path));
    env.set_var("PATH", std::env::join_paths(paths).unwrap());
}
