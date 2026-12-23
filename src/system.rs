//! The few things that depend on the operating system.

use std::path::{Path, PathBuf};

/// Where to put what the app exports.
pub fn downloads_dir() -> Option<PathBuf> {
    if cfg!(target_os = "android") {
        return Some("/storage/emulated/0/Download".into());
    }
    if cfg!(target_os = "ios") {
        // The folder that the Files app shows.
        return Some(PathBuf::from(std::env::var_os("HOME")?).join("Documents"));
    }
    let home = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    let home = PathBuf::from(std::env::var_os(home)?);
    // On Linux the folder name depends on the language ("Transferências" in Portuguese).
    if cfg!(all(unix, not(target_os = "macos"))) {
        let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
        let file = config
            .unwrap_or_else(|| home.join(".config"))
            .join("user-dirs.dirs");
        if let Some(dir) = std::fs::read_to_string(file)
            .ok()
            .and_then(|text| xdg_downloads(&text, &home))
            .filter(|d| d.is_dir())
        {
            return Some(dir);
        }
    }
    let downloads = home.join("Downloads");
    Some(if downloads.is_dir() { downloads } else { home })
}

fn xdg_downloads(text: &str, home: &Path) -> Option<PathBuf> {
    let value = text
        .lines()
        .find_map(|l| l.trim().strip_prefix("XDG_DOWNLOAD_DIR="))?
        .trim_matches('"');
    Some(match value.strip_prefix("$HOME/") {
        Some(rest) => home.join(rest),
        None => value.into(),
    })
}

/// Where to look for files to import. On Android, the only folder the app can read
/// without asking for permissions is its own one under Android/media.
pub fn import_dir() -> Option<PathBuf> {
    if cfg!(target_os = "android") {
        let dir = PathBuf::from("/storage/emulated/0/Android/media/app.calma.todo");
        let _ = std::fs::create_dir_all(&dir);
        return Some(dir);
    }
    downloads_dir()
}

/// The .ics and .json files of a folder, newest first.
pub fn importable(dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let ext = path.extension()?.to_str()?.to_ascii_lowercase();
            let meta = std::fs::metadata(&path).ok()?;
            (meta.is_file() && matches!(ext.as_str(), "ics" | "json"))
                .then(|| (meta.modified().unwrap_or(std::time::UNIX_EPOCH), path))
        })
        .collect();
    found.sort_by(|a, b| b.cmp(a));
    found.into_iter().take(30).map(|(_, p)| p).collect()
}

/// Returns to the system the memory that is not needed while the app is idle.
/// The pages come back by themselves, in an instant, when the window is used again.
pub fn release_memory() {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentProcess() -> *mut core::ffi::c_void;
            fn K32EmptyWorkingSet(process: *mut core::ffi::c_void) -> i32;
        }
        // SAFETY: the pseudo-handle of the current process is always valid.
        unsafe { K32EmptyWorkingSet(GetCurrentProcess()) };
    }
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        unsafe extern "C" {
            fn malloc_trim(pad: usize) -> i32;
        }
        // SAFETY: glibc function with no preconditions.
        unsafe { malloc_trim(0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_translated_downloads_folder() {
        let home = Path::new("/home/ana");
        let text = "# note\nXDG_DOWNLOAD_DIR=\"$HOME/Transferências\"\n";
        assert_eq!(xdg_downloads(text, home), Some(home.join("Transferências")));
        assert_eq!(xdg_downloads("XDG_MUSIC_DIR=\"/m\"", home), None);
    }
}
