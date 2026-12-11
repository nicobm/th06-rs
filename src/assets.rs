//! Asset lookup for the Rust port.
//!
//! The original `FileSystem::OpenPath` tried the PBG3 archives first and then
//! loose files. The game's CD ships its resources inside `IN.DAT`, `MD.DAT`,
//! `ST.DAT`, `CM.DAT`, `ED.DAT` and `TL.DAT`, with names that omit the `data/`
//! prefix used by the code. This module bridges those two worlds.

use std::cell::RefCell;
use std::ffi::{CStr, CString};
use std::path::{Path, PathBuf};

use crate::compat::FALSE;
use crate::pbg3::{zun_free, Pbg3Archive};

pub const ARCHIVES: &[&str] = &["IN.DAT", "MD.DAT", "ST.DAT", "CM.DAT", "ED.DAT", "TL.DAT"];

/// Names used by the port mapped to the names on the original CD.
const NAME_ALIASES: &[(&str, &str)] = &[
    ("紅魔郷IN.dat", "IN.DAT"),
    ("紅魔郷MD.dat", "MD.DAT"),
    ("紅魔郷ST.dat", "ST.DAT"),
    ("紅魔郷CM.dat", "CM.DAT"),
    ("紅魔郷ED.dat", "ED.DAT"),
    ("紅魔郷TL.dat", "TL.DAT"),
    ("東方紅魔郷.cfg", "cfg.cfg"),
    ("KOUMAKYO_TL.dat", "TL.DAT"),
    ("KOUMAKYO_ED.dat", "ED.DAT"),
];

#[derive(Default)]
pub struct AssetIndex {
    archives: Vec<(String, Pbg3Archive)>,
    root: PathBuf,
}

impl AssetIndex {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            archives: Vec::new(),
            root: PathBuf::new(),
        }
    }

    /// Opens every PBG3 archive found in `root`.
    pub fn load(&mut self, root: &Path) {
        self.root = root.to_path_buf();
        self.archives.clear();
        for name in ARCHIVES {
            let mut path = root.join(name);
            if !path.exists() {
                let eng_name = format!("th06e_{name}");
                let eng_path = root.join(&eng_name);
                if eng_path.exists() {
                    path = eng_path;
                }
            }
            let Ok(c_path) = CString::new(path.to_string_lossy().as_bytes()) else {
                continue;
            };
            let mut archive = Pbg3Archive::new();
            if archive.Load(c_path.as_ptr()) != FALSE {
                self.archives.push(((*name).to_owned(), archive));
            }
        }
    }

    #[must_use]
    pub fn archive_count(&self) -> usize {
        self.archives.len()
    }

    fn loose_path(&self, key: &str) -> PathBuf {
        let alias = NAME_ALIASES
            .iter()
            .find(|(from, _)| *from == key)
            .map_or(key, |(_, to)| *to);
        self.root.join(alias)
    }

    fn archive_key(key: &str) -> &str {
        let stripped = key
            .strip_prefix("data/wav/")
            .or_else(|| key.strip_prefix("data/"))
            .or_else(|| key.strip_prefix("bgm/"))
            .unwrap_or(key);
        stripped.rsplit('/').next().unwrap_or(stripped)
    }

    /// Returns the bytes for `path`, loose file first, then PBG3 archives.
    #[must_use]
    pub fn open(&mut self, path: &str) -> Option<Vec<u8>> {
        if let Ok(bytes) = std::fs::read(self.loose_path(path)) {
            return Some(bytes);
        }

        let key = Self::archive_key(path);
        let c_key = CString::new(key).ok()?;
        for (_, archive) in &mut self.archives {
            let idx = archive.FindEntry(c_key.as_ptr());
            if idx < 0 {
                continue;
            }
            let size = archive.GetEntrySize(idx as u32) as usize;
            if size == 0 {
                continue;
            }
            let ptr = archive.ReadDecompressEntry(idx as u32, c_key.as_ptr());
            if ptr.is_null() {
                continue;
            }
            // SAFETY: `ReadDecompressEntry` allocated `size` bytes and filled
            // them with the decompressed entry.
            let bytes = unsafe { std::slice::from_raw_parts(ptr, size) }.to_vec();
            // SAFETY: the buffer came from `zun_malloc` in the port.
            unsafe { zun_free(ptr) };
            return Some(bytes);
        }
        None
    }

    /// Lists every entry name available in the loaded archives.
    #[must_use]
    pub fn entry_names(&self) -> Vec<String> {
        let mut names = Vec::new();
        for (_, archive) in &self.archives {
            for idx in 0..archive.GetNumFiles() {
                let ptr = archive.GetFileID(idx);
                if ptr.is_null() {
                    continue;
                }
                // SAFETY: PBG3 entry names are NUL-terminated C strings.
                let name = unsafe { CStr::from_ptr(ptr) }
                    .to_string_lossy()
                    .into_owned();
                names.push(name);
            }
        }
        names.sort_unstable();
        names.dedup();
        names
    }
}

thread_local! {
    static ASSETS: RefCell<AssetIndex> = const { RefCell::new(AssetIndex::new()) };
}

pub fn with_assets<R>(f: impl FnOnce(&mut AssetIndex) -> R) -> R {
    ASSETS.with(|assets| f(&mut assets.borrow_mut()))
}

/// Resolves the game's internal file name to the name used on the original
/// CD, when that file exists in the asset root.
#[must_use]
pub fn resolve_path(path: &str) -> Option<PathBuf> {
    with_assets(|assets| {
        let resolved = assets.loose_path(path);
        resolved.exists().then_some(resolved)
    })
}

/// Initializes asset lookup from `TH06_ASSETS_DIR` (when set) or the current
/// working directory.
pub fn init_from_current_dir() {
    let root = std::env::var_os("TH06_ASSETS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    with_assets(|assets| assets.load(&root));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_paths_are_reduced_to_entry_names() {
        assert_eq!(AssetIndex::archive_key("data/msg1.dat"), "msg1.dat");
        assert_eq!(AssetIndex::archive_key("data/wav/plst00.wav"), "plst00.wav");
        assert_eq!(AssetIndex::archive_key("bgm/th06_01.mid"), "th06_01.mid");
        assert_eq!(AssetIndex::archive_key("text.anm"), "text.anm");
    }

    #[test]
    fn cd_names_are_aliased() {
        let index = AssetIndex::new();
        assert_eq!(index.loose_path("紅魔郷IN.dat"), PathBuf::from("IN.DAT"));
        assert_eq!(index.loose_path("東方紅魔郷.cfg"), PathBuf::from("cfg.cfg"));
        assert_eq!(index.loose_path("KOUMAKYO_TL.dat"), PathBuf::from("TL.DAT"));
    }
}
