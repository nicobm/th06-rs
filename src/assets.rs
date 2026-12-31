//! Asset lookup for the Rust port.
//!
//! The original `FileSystem::OpenPath` tried the PBG3 archives first and then
//! loose files. The game's CD ships its resources inside `IN.DAT`, `MD.DAT`,
//! `ST.DAT`, `CM.DAT`, `ED.DAT` and `TL.DAT`, with names that omit the `data/`
//! prefix used by the code. This module bridges those two worlds.

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use crate::common::FALSE;
use crate::archive::DatArchive;

pub const ARCHIVES: &[&str] = &["IN.DAT", "MD.DAT", "ST.DAT", "CM.DAT", "ED.DAT", "TL.DAT"];
pub const ARCHIVE_SLOTS: &[&str] = &["IN", "MD", "ST", "CM", "ED", "TL"];
/// `Supervisor.hpp` slot order (`IN, MD, ST, TL, CM, ED`), used for the
/// original `pbg3Archives[]` lookup order in `FileSystem::OpenPath`.
pub const ARCHIVE_SEARCH_SLOTS: &[&str] = &["IN", "MD", "ST", "TL", "CM", "ED"];

/// Names used by the port mapped to the alias used on ASCII CD layouts.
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

/// Ranks a directory entry for a canonical slot (`IN`, `MD`, `ST`, `CM`, `ED`, `TL`).
/// Higher rank means cleaner/more-canonical Japanese original (`紅魔郷*.DAT` > `*.DAT` > `th06e_*.DAT`).
fn dat_slot_rank(file_name: &str, slot: &str) -> u8 {
    let lower = file_name.to_ascii_lowercase();
    let kanji = format!("紅魔郷{}.dat", slot.to_ascii_lowercase());
    if lower == kanji {
        return 3;
    }
    let ascii = format!("{}.dat", slot.to_ascii_lowercase());
    if lower == ascii {
        return 2;
    }
    if (slot.eq_ignore_ascii_case("TL") && lower == "koumakyo_tl.dat")
        || (slot.eq_ignore_ascii_case("ED") && lower == "koumakyo_ed.dat")
    {
        return 2;
    }
    let eng = format!("th06e_{}.dat", slot.to_ascii_lowercase());
    if lower == eng {
        return 1;
    }
    0
}

/// Finds the best matching `.DAT` file for `slot` directly inside `root`.
#[must_use]
pub fn find_dat_in_dir(root: &Path, slot: &str) -> Option<PathBuf> {
    let entries = std::fs::read_dir(root).ok()?;
    let mut best: Option<(u8, PathBuf)> = None;
    for entry in entries.flatten() {
        let Ok(ftype) = entry.file_type() else {
            continue;
        };
        if !ftype.is_file() {
            continue;
        }
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        let rank = dat_slot_rank(&name_str, slot);
        if rank > 0 && best.as_ref().is_none_or(|(best_rank, _)| rank > *best_rank) {
            best = Some((rank, entry.path()));
        }
    }
    best.map(|(_, path)| path)
}

/// Resolves a relative asset path inside `root`, matching components case-insensitively.
fn resolve_case_insensitive_rel(root: &Path, rel: &str) -> Option<PathBuf> {
    let mut cur = root.to_path_buf();
    for part in rel.split(['/', '\\']).filter(|p| !p.is_empty()) {
        let exact = cur.join(part);
        if exact.exists() {
            cur = exact;
            continue;
        }
        let target = part.to_ascii_lowercase();
        let mut found = None;
        if let Ok(entries) = std::fs::read_dir(&cur) {
            for entry in entries.flatten() {
                if entry.file_name().to_string_lossy().to_ascii_lowercase() == target {
                    found = Some(entry.path());
                    break;
                }
            }
        }
        cur = found?;
    }
    Some(cur)
}

#[derive(Default)]
pub struct AssetIndex {
    archives: Vec<(String, DatArchive)>,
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
        for slot in ARCHIVE_SEARCH_SLOTS {
            let Some(path) = find_dat_in_dir(root, slot) else {
                continue;
            };
            let mut archive = DatArchive::new();
            if archive.Load(&path.to_string_lossy()) != FALSE {
                self.archives.push((format!("{slot}.DAT"), archive));
            }
        }
    }

    #[must_use]
    pub fn archive_count(&self) -> usize {
        self.archives.len()
    }

    fn loose_path(&self, key: &str) -> PathBuf {
        if Path::new(key).is_absolute() {
            return PathBuf::from(key);
        }
        let search_base = if self.root.as_os_str().is_empty() {
            Path::new(".")
        } else {
            self.root.as_path()
        };
        if let Some(found) = resolve_case_insensitive_rel(search_base, key) {
            return found;
        }
        let alias = NAME_ALIASES
            .iter()
            .find(|(from, _)| *from == key)
            .map_or(key, |(_, to)| *to);
        if let Some(found) = resolve_case_insensitive_rel(search_base, alias) {
            return found;
        }
        // Some official/extracted layouts keep BGM/effect files flat in the
        // game directory even though the engine opens them under `bgm/` or
        // `data/wav/`. Fall back to the basename before reporting a miss.
        let base = alias.rsplit(['/', '\\']).next().unwrap_or(alias);
        if base != alias
            && let Some(found) = resolve_case_insensitive_rel(search_base, base)
        {
            return found;
        }
        for slot in ARCHIVE_SLOTS {
            if (dat_slot_rank(key, slot) > 0 || dat_slot_rank(alias, slot) > 0)
                && let Some(found) = find_dat_in_dir(search_base, slot)
            {
                return found;
            }
        }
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

    /// Returns the bytes for `path`: PBG3 archives first (in the original
    /// slot search order), then a loose file fallback kept for extracted
    /// Linux installs.
    #[must_use]
    pub fn open(&mut self, path: &str) -> Option<Vec<u8>> {
        let key = Self::archive_key(path);
        for (_, archive) in &mut self.archives {
            let idx = archive.FindEntry(key);
            if idx < 0 {
                continue;
            }
            let size = archive.GetEntrySize(idx as u32) as usize;
            if size == 0 {
                continue;
            }
            if let Some(bytes) = archive.ReadDecompressEntry(idx as u32, key) {
                return Some(bytes);
            }
        }

        if let Ok(bytes) = std::fs::read(self.loose_path(path)) {
            return Some(bytes);
        }
        None
    }

    /// Returns `true` when `path` resolves to an archive entry or loose file,
    /// without decompressing or reading the file contents.
    pub fn has_entry(&mut self, path: &str) -> bool {
        let key = Self::archive_key(path);
        for (_, archive) in &mut self.archives {
            if archive.FindEntry(key) >= 0 {
                return true;
            }
        }
        self.loose_path(path).is_file()
    }

    /// Returns `true` when the canonical archive slot (`IN`, `MD`, `ST`, `CM`,
    /// `ED`, `TL`) was loaded successfully by [`AssetIndex::load`].
    #[must_use]
    pub fn has_loaded_archive(&self, slot: &str) -> bool {
        let name = format!("{slot}.DAT");
        self.archives.iter().any(|(loaded, _)| loaded == &name)
    }

    /// Lists every entry name available in the loaded archives.
    #[must_use]
    pub fn entry_names(&self) -> Vec<String> {
        let mut names = Vec::new();
        for (_, archive) in &self.archives {
            for idx in 0..archive.GetNumFiles() {
                if let Some(name) = archive.GetFileID(idx) {
                    names.push(name.to_string_lossy().into_owned());
                }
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

/// Number of BGM WAV tracks shipped with the original game (`th06_01`..`17`).
pub const BGM_TRACK_COUNT: usize = 17;

/// Counts how many of the game's BGM WAV tracks are available either inside
/// the loaded PBG3 archives or as loose files in the asset root.
#[must_use]
pub fn available_bgm_track_count() -> usize {
    with_assets(|assets| {
        (1..=BGM_TRACK_COUNT)
            .filter(|idx| assets.has_entry(&format!("bgm/th06_{idx:02}.wav")))
            .count()
    })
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

/// Returns the alias-aware loose path for `path`, preferring an existing file
/// (`東方紅魔郷.cfg` or `cfg.cfg`) and otherwise the canonical alias path under
/// the active asset root.
#[must_use]
pub fn resolve_path_or_default(path: &str) -> PathBuf {
    with_assets(|assets| assets.loose_path(path))
}

/// User-level XDG data directory for installed assets (`$XDG_DATA_HOME/th06-rs`
/// or `$HOME/.local/share/th06-rs`).
#[must_use]
pub fn default_user_data_dir() -> Option<PathBuf> {
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME")
        && !xdg.is_empty()
    {
        return Some(PathBuf::from(xdg).join("th06-rs"));
    }
    let home = std::env::var_os("HOME")?;
    if home.is_empty() {
        return None;
    }
    Some(PathBuf::from(home).join(".local/share/th06-rs"))
}

/// Returns `true` if `root` contains all 6 required PBG3 `.DAT` archives
/// (Kanji `紅魔郷*.DAT`, ASCII `*.DAT`, or `th06e_*.DAT`).
#[must_use]
pub fn dir_has_required_dats(root: &Path) -> bool {
    ARCHIVE_SLOTS
        .iter()
        .all(|slot| find_dat_in_dir(root, slot).is_some())
}

thread_local! {
    static ASSET_ROOT_OVERRIDE: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// Records an explicit asset root chosen by the binary (`--assets`), avoiding
/// process-wide environment mutation.
pub fn set_assets_root_override(root: PathBuf) {
    ASSET_ROOT_OVERRIDE.with(|slot| *slot.borrow_mut() = Some(root));
}

/// Resolves the active asset root in priority order:
/// 1. Explicit path (`--assets`)
/// 2. Binary override (`set_assets_root_override`)
/// 3. `TH06_ASSETS_DIR` environment variable
/// 4. User XDG data directory (`~/.local/share/th06-rs`)
/// 5. Current working directory (`.`)
#[must_use]
pub fn resolve_assets_root(explicit: Option<&Path>) -> Option<PathBuf> {
    if let Some(dir) = explicit {
        return Some(dir.to_path_buf());
    }
    if let Some(override_dir) = ASSET_ROOT_OVERRIDE.with(|slot| slot.borrow().clone()) {
        return Some(override_dir);
    }
    if let Some(env_dir) = std::env::var_os("TH06_ASSETS_DIR")
        && !env_dir.is_empty()
    {
        return Some(PathBuf::from(env_dir));
    }
    if let Some(user_dir) = default_user_data_dir()
        && dir_has_required_dats(&user_dir)
    {
        return Some(user_dir);
    }
    let cwd = Path::new(".");
    if dir_has_required_dats(cwd) {
        return Some(cwd.to_path_buf());
    }
    None
}

/// Initializes asset lookup from an explicit root directory.
pub fn init_from_dir(root: &Path) {
    with_assets(|assets| assets.load(root));
}

/// Initializes asset lookup from `TH06_ASSETS_DIR`, `~/.local/share/th06-rs`,
/// or the current working directory.
pub fn init_from_current_dir() {
    let root = resolve_assets_root(None).unwrap_or_else(|| PathBuf::from("."));
    init_from_dir(&root);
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

    #[test]
    fn loose_path_handles_absolute_and_flat_bgm_layouts() {
        let dir = std::env::temp_dir().join(format!(
            "th06_assets_flat_bgm_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp test dir");
        let wav = dir.join("th06_01.wav");
        std::fs::write(&wav, b"RIFF").expect("write temp wav");

        let mut index = AssetIndex::new();
        index.root = dir.clone();
        assert_eq!(index.loose_path("bgm/th06_01.wav"), wav);
        assert_eq!(index.loose_path(&wav.to_string_lossy()), wav);
        assert_eq!(
            index.open("bgm/th06_01.wav").as_deref(),
            Some(&b"RIFF"[..])
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dat_ranking_prefers_kanji_then_ascii_then_patched() {
        let dir = std::env::temp_dir().join("th06_assets_rank_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp test dir");
        for slot in ARCHIVE_SLOTS {
            std::fs::write(dir.join(format!("th06e_{slot}.dat")), b"patched")
                .expect("write patched dat");
            std::fs::write(
                dir.join(format!("{}.dat", slot.to_ascii_lowercase())),
                b"ascii",
            )
            .expect("write ascii dat");
        }
        assert!(dir_has_required_dats(&dir));
        let in_ascii = find_dat_in_dir(&dir, "IN").expect("find ascii IN dat");
        assert_eq!(
            in_ascii
                .file_name()
                .expect("ascii file name")
                .to_str()
                .expect("utf-8 file name"),
            "in.dat"
        );

        std::fs::write(dir.join("紅魔郷IN.DAT"), b"kanji").expect("write kanji dat");
        let in_kanji = find_dat_in_dir(&dir, "IN").expect("find kanji IN dat");
        assert_eq!(
            in_kanji
                .file_name()
                .expect("kanji file name")
                .to_str()
                .expect("utf-8 file name"),
            "紅魔郷IN.DAT"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
