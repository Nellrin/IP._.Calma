//! A single JSON file, written atomically.

use crate::model::Store;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

pub struct Storage {
    path: PathBuf,
    /// Keeps the file locked while the app runs (a single instance).
    _lock: Option<File>,
    /// False if the file exists but could not be read: it is never overwritten.
    writable: bool,
    /// Date of the file when it was last read or written here.
    seen: Mutex<Option<SystemTime>>,
}

fn modified(path: &std::path::Path) -> Option<SystemTime> {
    fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// Only the user can read what is kept here (on Unix; on Windows this is already
/// the case inside %APPDATA%).
pub fn create_private(path: &std::path::Path) -> io::Result<File> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options.open(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // A leftover .tmp would keep its old permissions.
        let _ = file.set_permissions(fs::Permissions::from_mode(0o600));
    }
    Ok(file)
}

pub enum Open {
    Ready(Storage, Store, Option<String>),
    AlreadyRunning,
}

/// `private` is the app's own folder, when the system provides one (Android).
fn data_file(private: Option<PathBuf>) -> PathBuf {
    if let Some(p) = std::env::var_os("CALMA_FILE") {
        return p.into();
    }
    if let Some(dir) = private {
        return dir.join("tarefas.json");
    }
    let var = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let base = if cfg!(windows) {
        var("APPDATA")
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|h| h.join("Library/Application Support"))
    } else {
        var("XDG_DATA_HOME").or_else(|| var("HOME").map(|h| h.join(".local/share")))
    };
    base.unwrap_or_else(|| PathBuf::from("."))
        .join("calma")
        .join("tarefas.json")
}

/// The tasks of the app's own folder, for the widgets. It changes nothing on disk, so
/// that a damaged file is still reported by the app.
#[cfg(any(test, target_os = "android", target_os = "ios"))]
pub fn peek(private: PathBuf) -> Option<(Storage, Store)> {
    let path = data_file(Some(private));
    let seen = Mutex::new(modified(&path));
    let store = serde_json::from_slice(&fs::read(&path).ok()?).ok()?;
    let storage = Storage {
        path,
        _lock: None,
        writable: true,
        seen,
    };
    Some((storage, store))
}

pub fn open(private: Option<PathBuf>) -> Open {
    let (path, private) = (data_file(private.clone()), private.is_some());
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        let _ = fs::create_dir_all(dir);
    }
    // Phones run a single copy, and iOS closes an app that is suspended with a lock.
    let lock = if private {
        None
    } else {
        File::create(path.with_extension("lock")).ok()
    };
    if let Some(f) = &lock
        && matches!(f.try_lock(), Err(fs::TryLockError::WouldBlock))
    {
        return Open::AlreadyRunning;
    }

    let mut writable = true;
    let mut warning = None;
    let seen = Mutex::new(modified(&path));
    let store = match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|e| {
            let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
            let backup = path.with_extension(format!("damaged-{stamp}.json"));
            writable = fs::rename(&path, &backup).is_ok();
            warning = Some(format!(
                "The task file is damaged ({e}).\nA copy was kept at:\n{}",
                backup.display()
            ));
            Store::default()
        }),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Store::default(),
        Err(e) => {
            writable = false;
            warning = Some(format!(
                "The tasks could not be read: {e}\nNothing will be saved during this session."
            ));
            Store::default()
        }
    };
    let storage = Storage {
        path,
        _lock: lock,
        writable,
        seen,
    };
    Open::Ready(storage, store, warning)
}

impl Storage {
    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    /// The tasks, if something else (a widget) has written the file since it was last seen.
    #[cfg(any(test, target_os = "android", target_os = "ios"))]
    pub fn reload(&self) -> Option<Store> {
        let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        let date = modified(&self.path);
        if !self.writable || date.is_none() || date == *seen {
            return None;
        }
        let store = serde_json::from_slice(&fs::read(&self.path).ok()?).ok()?;
        *seen = date;
        Some(store)
    }

    pub fn save(&self, store: &Store) -> io::Result<()> {
        if !self.writable {
            return Err(io::Error::other(
                "the file is protected during this session",
            ));
        }
        // On Android the widgets run in the same process and use the same temporary file.
        static SAVING: Mutex<()> = Mutex::new(());
        let _saving = SAVING.lock().unwrap_or_else(PoisonError::into_inner);
        let tmp = self.path.with_extension("tmp");
        let mut f = create_private(&tmp)?;
        f.write_all(&serde_json::to_vec(store)?)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, &self.path)?;
        *self.seen.lock().unwrap_or_else(PoisonError::into_inner) = modified(&self.path);
        Ok(())
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn saved_data_is_only_for_its_owner() {
        let dir = std::env::temp_dir().join(format!("calma-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("tarefas.json");
        fs::write(path.with_extension("tmp"), "leftover").unwrap();
        let storage = Storage {
            path: path.clone(),
            _lock: None,
            writable: true,
            seen: Mutex::default(),
        };
        storage.save(&Store::default()).unwrap();
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        fs::remove_dir_all(dir).unwrap();
    }
}
