//! A single JSON file, written atomically.

use crate::model::Store;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::PathBuf;

pub struct Storage {
    path: PathBuf,
    /// Keeps the file locked while the app runs (a single instance).
    _lock: Option<File>,
    /// False if the file exists but could not be read: it is never overwritten.
    writable: bool,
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

pub fn open(private: Option<PathBuf>) -> Open {
    let path = data_file(private);
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        let _ = fs::create_dir_all(dir);
    }
    let lock = File::create(path.with_extension("lock")).ok();
    if let Some(f) = &lock
        && matches!(f.try_lock(), Err(fs::TryLockError::WouldBlock))
    {
        return Open::AlreadyRunning;
    }

    let mut writable = true;
    let mut warning = None;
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
    };
    Open::Ready(storage, store, warning)
}

impl Storage {
    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    pub fn save(&self, store: &Store) -> io::Result<()> {
        if !self.writable {
            return Err(io::Error::other(
                "the file is protected during this session",
            ));
        }
        let tmp = self.path.with_extension("tmp");
        let mut f = create_private(&tmp)?;
        f.write_all(&serde_json::to_vec(store)?)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, &self.path)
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
        };
        storage.save(&Store::default()).unwrap();
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        fs::remove_dir_all(dir).unwrap();
    }
}
