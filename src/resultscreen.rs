//! `ResultScreen.hpp` / `ResultScreen.cpp` — high-score tables, the name-entry
//! keyboards, replay saving and the final statistics screen.
//!
//! Structs are `#[repr(C)]` and keep the original field order. Score/ranking
//! arithmetic and every menu transition are preserved; text rendering, audio
//! and asset loading go through the documented no-op shims in [`crate::screens::shims`].
//! TODO(port): real `AnmManager`, `AsciiManager`, `SoundPlayer`, `GameManager`
//! and `Supervisor` implementations.

#![allow(non_snake_case)]

use std::ffi::c_char;
use std::mem::size_of;
use std::ptr;

use crate::compat::{c_void, BOOL, D3DXVECTOR3, FALSE, TRUE};
use crate::core::{
    button, color_set_alpha, func_chain, is_pressed, shottype_id, was_pressed,
    was_pressed_repeating, ChainCallbackResult, ChainElem, ZunResult, COLOR_ASHEN_GREY,
    COLOR_BARELY_BLUE, COLOR_BARELY_RED, COLOR_BLACK, COLOR_DIRTY_PALE_RED, COLOR_GREY,
    COLOR_LIGHT_GREY, COLOR_LIGHT_RED, COLOR_PASTEL_BLUE, COLOR_PASTEL_RED, COLOR_PASTEL_YELLOW,
    COLOR_TRANSPARENT_WHITE, COLOR_WHITE, TH_CHAIN_PRIO_CALC_RESULTSCREEN,
    TH_CHAIN_PRIO_DRAW_RESULTSCREEN,
};
use crate::game::{AnmFileIdx, AnmVm, NO_SPRITE};
use crate::replay::{save_replay, REPLAY_MAGIC};

use crate::screens::shims::{
    self, anm_manager, ascii_manager, sound_player, with_game_manager, with_supervisor,
    FormatArg, ALL_CLEARED, CATK_COUNT, CHARACTER_NAMES, CLRD_NUM_DIFFICULTIES,
    DEFAULT_HIGH_SCORE_NAME, GAME_WINDOW_HEIGHT, GAME_WINDOW_WIDTH, HSCR_NUM_DIFFICULTIES,
    HSCR_NUM_SCORES_SLOTS, PSCR_NUM_DIFFICULTIES, PSCR_NUM_STAGES, RESULT_FONT_SIZE,
    RESULT_KEYBOARD, RESULT_KEYBOARD_CHARACTERS, RESULT_KEYBOARD_COLUMNS, RESULT_KEYBOARD_END,
    RESULT_KEYBOARD_ROWS, RESULT_KEYBOARD_SPACE, SOUND_EXTEND, SOUND_MENU_CANCEL,
    SOUND_MENU_SELECT, SOUND_MOVE_CURSOR, TH6K_VERSION, TH_UNKNOWN_SPELLCARD,
};

// ---------------------------------------------------------------------------
// Result-screen states. Discriminants match the C++ enums exactly.
// ---------------------------------------------------------------------------

/// `enum ResultScreenState`
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultScreenState {
    Init = 0,
    ChoosingDifficulty = 1,
    Exiting = 2,
    BestScoresEasy = 3,
    BestScoresNormal = 4,
    BestScoresHard = 5,
    BestScoresLunatic = 6,
    BestScoresExtra = 7,
    Spellcards = 8,
    WritingHighscoreName = 9,
    SaveReplayQuestion = 10,
    CantSaveReplay = 11,
    ChoosingReplayFile = 12,
    WritingReplayName = 13,
    OverwriteReplayFile = 14,
    StatsScreen = 15,
    StatsToSaveTransition = 16,
    Exit = 17,
}

/// `enum ResultScreenMainMenuCursor`
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultScreenMainMenuCursor {
    Easy = 0,
    Normal = 1,
    Hard = 2,
    Lunatic = 3,
    Extra = 4,
    Spellcards = 5,
    Exit = 6,
}

// ---------------------------------------------------------------------------
// score.dat records.
// ---------------------------------------------------------------------------

/// C++ multi-character literal (`'K6HT'`) helper: GCC/MSVC pack the four
/// characters most-significant first, so the integer's little-endian memory
/// bytes are the reversed string (`"TH6K"`).
#[must_use]
pub const fn fourcc(bytes: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*bytes)
}

/// `*(u32 *)"DMYS"`: a C string literal, so the bytes are read in memory
/// order (`"DMYS"`), not with the multi-character-literal packing.
pub const DEFAULT_MAGIC: u32 = u32::from_le_bytes(*b"DMYS");
pub const TH6K_MAGIC: u32 = fourcc(b"K6HT");
pub const HSCR_MAGIC: u32 = fourcc(b"RCSH");
/// `*(i32 *)"HSCR"` in `HandleResultKeyboard`; equals `HSCR_MAGIC` on disk.
pub const HSCR_NAME_MAGIC: u32 = u32::from_le_bytes(*b"HSCR");
pub const CLRD_MAGIC: u32 = fourcc(b"DRLC");
pub const PSCR_MAGIC: u32 = fourcc(b"RCSP");
pub const CATK_MAGIC: u32 = fourcc(b"KTAC");

pub const SPELLS_PER_PAGE: usize = 10;
pub const TOTAL_SPELL_PAGES: usize = CATK_COUNT / SPELLS_PER_PAGE
    + if !CATK_COUNT.is_multiple_of(SPELLS_PER_PAGE) {
        1
    } else {
        0
    };
pub const MAX_SPELL_ATTEMPTS: u16 = 9999;
/// `sizeof(ScoreDat)` on the original 32-bit target; `ScoreDat` contains a
/// host-sized pointer in Rust, so use the fixed on-disk header size.
pub const SCORE_DAT_HEADER_SIZE: u32 = 0x14;

/// `struct Th6k` (0xc bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Th6k {
    pub magic: u32,
    pub length: u16,
    pub unk_len: u16,
    pub version: u8,
    pub flag_9: u8,
    /// `alignment_padding(0x2)` in the C++ struct.
    pub alignment_padding: [u8; 2],
}

impl Th6k {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            magic: 0,
            length: 0,
            unk_len: 0,
            version: 0,
            flag_9: 0,
            alignment_padding: [0; 2],
        }
    }
}
impl Default for Th6k {
    fn default() -> Self {
        Self::new()
    }
}

/// `struct Catk` (0x40 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Catk {
    pub base: Th6k,
    pub capture_score: i32,
    pub idx: u16,
    pub name_csum: u8,
    pub recent_shot_types: [u8; 5],
    pub name: [c_char; 34],
    /// `unreferenced_fields(0x2)` in the C++ struct.
    pub unreferenced: [u8; 2],
    pub attempts: u16,
    pub captures: u16,
}

impl Catk {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            base: Th6k::new(),
            capture_score: 0,
            idx: 0,
            name_csum: 0,
            recent_shot_types: [0; 5],
            name: [0; 34],
            unreferenced: [0; 2],
            attempts: 0,
            captures: 0,
        }
    }

    /// Randomizes all 32 `u16` words of the `#[repr(C)]` `Catk` record in layout
    /// order, matching `GameManager::InitCatk`.
    pub fn randomize_words(&mut self, mut next_u16: impl FnMut() -> u16) {
        let lo_hi = |w: u16| -> [u8; 2] { w.to_le_bytes() };
        let w0 = next_u16();
        let w1 = next_u16();
        self.base.magic = u32::from(w0) | (u32::from(w1) << 16);
        self.base.length = next_u16();
        self.base.unk_len = next_u16();
        let [v, f] = lo_hi(next_u16());
        self.base.version = v;
        self.base.flag_9 = f;
        self.base.alignment_padding = lo_hi(next_u16());

        let c0 = next_u16();
        let c1 = next_u16();
        self.capture_score = (u32::from(c0) | (u32::from(c1) << 16)) as i32;
        self.idx = next_u16();

        let [nc, r0] = lo_hi(next_u16());
        self.name_csum = nc;
        let [r1, r2] = lo_hi(next_u16());
        let [r3, r4] = lo_hi(next_u16());
        self.recent_shot_types = [r0, r1, r2, r3, r4];

        for chunk in self.name.as_chunks_mut::<2>().0 {
            let [a, b] = lo_hi(next_u16());
            chunk[0] = a as c_char;
            chunk[1] = b as c_char;
        }
        self.unreferenced = lo_hi(next_u16());
        self.attempts = next_u16();
        self.captures = next_u16();
    }
}
impl Default for Catk {
    fn default() -> Self {
        Self::new()
    }
}

/// `struct Clrd` (0x18 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Clrd {
    pub base: Th6k,
    pub stages_cleared_without_continues: [u8; CLRD_NUM_DIFFICULTIES],
    pub stages_cleared: [u8; CLRD_NUM_DIFFICULTIES],
    pub shottype_id: u8,
    /// `alignment_padding(0x1)` in the C++ struct.
    pub alignment_padding: [u8; 1],
}

impl Clrd {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            base: Th6k::new(),
            stages_cleared_without_continues: [0; CLRD_NUM_DIFFICULTIES],
            stages_cleared: [0; CLRD_NUM_DIFFICULTIES],
            shottype_id: 0,
            alignment_padding: [0; 1],
        }
    }
}
impl Default for Clrd {
    fn default() -> Self {
        Self::new()
    }
}

/// `struct Pscr` (0x14 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Pscr {
    pub base: Th6k,
    pub score: i32,
    pub shottype_id: u8,
    pub difficulty: u8,
    pub stage: u8,
    /// `alignment_padding(0x1)` in the C++ struct.
    pub alignment_padding: [u8; 1],
}

impl Pscr {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            base: Th6k::new(),
            score: 0,
            shottype_id: 0,
            difficulty: 0,
            stage: 0,
            alignment_padding: [0; 1],
        }
    }
}
impl Default for Pscr {
    fn default() -> Self {
        Self::new()
    }
}

/// `struct Hscr` (0x1c bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Hscr {
    pub base: Th6k,
    pub score: u32,
    pub shottype_id: u8,
    pub difficulty: u8,
    pub stage: u8,
    pub name: [c_char; 9],
}

impl Hscr {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            base: Th6k::new(),
            score: 0,
            shottype_id: 0,
            difficulty: 0,
            stage: 0,
            name: [0; 9],
        }
    }

    /// `strcpy(name, text)`
    pub fn set_name(&mut self, text: &str) {
        for (slot, byte) in self.name.iter_mut().zip(text.as_bytes()) {
            *slot = *byte as c_char;
        }
        if text.len() < self.name.len() {
            self.name[text.len()] = 0;
        }
    }
}
impl Default for Hscr {
    fn default() -> Self {
        Self::new()
    }
}

// C++ `ZUN_ASSERT_TYPE(...)` values for the score.dat records.
#[cfg(target_pointer_width = "32")]
const _: () = {
    assert!(size_of::<Th6k>() == 0xc);
    assert!(size_of::<Catk>() == 0x40);
    assert!(size_of::<Clrd>() == 0x18);
    assert!(size_of::<Pscr>() == 0x14);
    assert!(size_of::<Hscr>() == 0x1c);
};

/// `struct ScoreListNode` (0xc bytes on the original 32-bit build).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct ScoreListNode {
    pub prev: usize,
    pub next: usize,
    pub data: usize,
}

impl ScoreListNode {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            prev: 0,
            next: 0,
            data: 0,
        }
    }
}
impl Default for ScoreListNode {
    fn default() -> Self {
        Self::new()
    }
}

/// `struct ScoreDat` (0x14 bytes on the original 32-bit build).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct ScoreDat {
    pub xorseed: [u8; 2],
    pub csum: u16,
    pub unk_8: u16,
    pub unk_9: u8,
    /// `alignment_padding(0x1)` in the C++ struct.
    pub alignment_padding: [u8; 1],
    pub data_offset: u32,
    pub scores: usize,
    pub file_len: u32,
}

impl ScoreDat {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            xorseed: [0; 2],
            csum: 0,
            unk_8: 0,
            unk_9: 0,
            alignment_padding: [0; 1],
            data_offset: 0,
            scores: 0,
            file_len: 0,
        }
    }
}
impl Default for ScoreDat {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(target_pointer_width = "32")]
const _: () = {
    assert!(size_of::<ScoreListNode>() == 0xc);
    assert!(size_of::<ScoreDat>() == 0x14);
};

#[derive(Clone, Copy, Debug)]
enum ScoreEntry {
    Stored(Hscr),
    ActiveHscr,
}

impl ScoreEntry {
    fn resolve<'a>(&'a self, active: &'a Hscr) -> &'a Hscr {
        match self {
            ScoreEntry::Stored(h) => h,
            ScoreEntry::ActiveHscr => active,
        }
    }
}

// score.dat's decrypted bytes and parsed score lists are retained safely.
struct ScoreDatStorage {
    bytes: Vec<u8>,
    dat_scores: Vec<Hscr>,
    screen_scores: [[Vec<ScoreEntry>; 4]; HSCR_NUM_DIFFICULTIES],
}

impl ScoreDatStorage {
    fn new() -> Self {
        Self {
            bytes: Vec::new(),
            dat_scores: Vec::new(),
            screen_scores: std::array::from_fn(|_| std::array::from_fn(|_| Vec::new())),
        }
    }
}

thread_local! {
    static SCORE_DAT_STORAGE: std::cell::RefCell<ScoreDatStorage> =
        std::cell::RefCell::new(ScoreDatStorage::new());
}

fn with_storage<R>(f: impl FnOnce(&mut ScoreDatStorage) -> R) -> R {
    SCORE_DAT_STORAGE.with(|cell| f(&mut cell.borrow_mut()))
}

fn read_u16(bytes: &[u8], at: usize) -> u16 {
    if at + 2 > bytes.len() {
        return 0;
    }
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

fn read_u32(bytes: &[u8], at: usize) -> u32 {
    if at + 4 > bytes.len() {
        return 0;
    }
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

// ---------------------------------------------------------------------------
// score.dat helpers (`OpenScore`, `GetHighScore`, parsers, `WriteScore`).
// ---------------------------------------------------------------------------

/// `LinkScore` — inserts a score before the first entry that beats `new_score`.
fn link_score_entry(list: &mut Vec<ScoreEntry>, entry: ScoreEntry, active: &Hscr) -> i32 {
    let new_score = entry.resolve(active).score;
    let mut amount = 0usize;
    while amount < list.len() {
        if list[amount].resolve(active).score <= new_score {
            break;
        }
        amount += 1;
    }
    list.insert(amount, entry);
    amount as i32
}

fn link_dat_score(list: &mut Vec<Hscr>, entry: Hscr) {
    let mut amount = 0usize;
    while amount < list.len() {
        if list[amount].score <= entry.score {
            break;
        }
        amount += 1;
    }
    list.insert(amount, entry);
}

fn read_hscr(bytes: &[u8], at: usize) -> Hscr {
    let mut name = [0 as c_char; 9];
    for (dst, &b) in name.iter_mut().zip(bytes[at + 19..at + 28].iter()) {
        *dst = b as c_char;
    }
    Hscr {
        base: read_th6k(bytes, at),
        score: read_u32(bytes, at + 12),
        shottype_id: bytes[at + 16],
        difficulty: bytes[at + 17],
        stage: bytes[at + 18],
        name,
    }
}

/// `OpenScore` — reads, decrypts and validates `score.dat`.
pub fn LoadScoreDat(path: &str) -> Box<ScoreDat> {
    let bytes = shims::file_bytes(path);
    let file_size = bytes.as_ref().map_or(0, |b| b.len());
    crate::core::set_read_file_size(file_size as i32);

    let mut dat = ScoreDat::new();
    let mut found = false;
    if let Some(bytes) = bytes.as_ref()
        && bytes.len() >= SCORE_DAT_HEADER_SIZE as usize {
            let mut buf = bytes.clone();
            let mut xor_value = 0u8;
            let mut checksum = 0u16;
            for (shifted, i) in (0..file_size.saturating_sub(2)).enumerate() {
                xor_value = xor_value.wrapping_add(buf[i + 1]);
                xor_value = (xor_value & 0xe0) >> 5 | (xor_value & 0x1f) << 3;
                buf[i + 2] ^= xor_value;
                if shifted >= 2 {
                    checksum = checksum.wrapping_add(u16::from(buf[i + 2]));
                }
            }
            let stored_checksum = read_u16(&buf, 2);
            dat.xorseed = [buf[0], buf[1]];
            dat.csum = stored_checksum;
            dat.unk_8 = read_u16(&buf, 4);
            dat.unk_9 = buf[6];
            dat.alignment_padding[0] = buf[7];
            dat.data_offset = read_u32(&buf, 8);
            dat.file_len = read_u32(&buf, 16);
            if stored_checksum == checksum {
                let mut at = dat.data_offset as usize;
                let mut remaining = dat.file_len as i32 - dat.data_offset as i32;
                while remaining > 0 && at + 4 <= buf.len() {
                    if read_u32(&buf, at) == TH6K_MAGIC {
                        found = true;
                        break;
                    }
                    // Th6k::length is at offset 4 (after the 4-byte magic).
                    let length = read_u16(&buf, at + 4) as i32;
                    if length == 0 {
                        break;
                    }
                    let Some(next_at) = at.checked_add(length as usize) else {
                        break;
                    };
                    at = next_at;
                    if at + 4 > buf.len() {
                        break;
                    }
                    // Mirror the C++ order exactly: it advances the pointer
                    // before subtracting the *next* record's length.
                    remaining -= read_u16(&buf, at + 4) as i32;
                }
                if found {
                    with_storage(|store| {
                        store.bytes = buf;
                    });
                }
            }
        }
    if !found {
        dat.data_offset = SCORE_DAT_HEADER_SIZE;
        dat.file_len = SCORE_DAT_HEADER_SIZE;
    }
    with_storage(|store| {
        if !found {
            store.bytes.clear();
        }
        store.dat_scores.clear();
    });
    Box::new(dat)
}

/// `ReleaseScoreDat` — frees the list, the header and its backing bytes.
pub fn ReleaseScoreDat(_score_dat: Option<Box<ScoreDat>>) {
    with_storage(|store| {
        store.bytes.clear();
        store.dat_scores.clear();
    });
}

/// `GetHighScore` — links every matching `Hscr` and clamps the minimum to 1M.
pub fn LoadHighScores(
    score_dat: &ScoreDat,
    target: Option<(usize, usize)>,
    shottype_id: u32,
    difficulty: u32,
) -> u32 {
    with_storage(|store| {
        if target.is_none() {
            store.dat_scores.clear();
        }
        let data_offset = score_dat.data_offset as usize;
        let file_len = score_dat.file_len as usize;
        let mut at = data_offset;
        let mut remaining = file_len.saturating_sub(data_offset) as i32;
        let dummy = Hscr::new();
        while remaining > 0 && at + size_of::<Hscr>() <= store.bytes.len() {
            let magic = read_u32(&store.bytes, at);
            let version = store.bytes[at + 8];
            // Hscr: Th6k (0x0c) + score (4) -> shottypeId at +0x10,
            // difficulty at +0x11.
            let shot = store.bytes[at + 16];
            let diff = store.bytes[at + 17];
            if magic == HSCR_MAGIC
                && version == TH6K_VERSION
                && shot == shottype_id as u8
                && diff == difficulty as u8
            {
                let hscr = read_hscr(&store.bytes, at);
                if let Some((d, s)) = target {
                    link_score_entry(&mut store.screen_scores[d][s], ScoreEntry::Stored(hscr), &dummy);
                } else {
                    link_dat_score(&mut store.dat_scores, hscr);
                }
            }
            let length = read_u16(&store.bytes, at + 4) as i32;
            at = at.wrapping_add(length.max(0) as usize);
            remaining -= length;
        }
        store
            .dat_scores
            .first()
            .map_or(1_000_000, |h| h.score.max(1_000_000))
    })
}

fn read_th6k(bytes: &[u8], at: usize) -> Th6k {
    Th6k {
        magic: read_u32(bytes, at),
        length: read_u16(bytes, at + 4),
        unk_len: read_u16(bytes, at + 6),
        version: bytes[at + 8],
        flag_9: bytes[at + 9],
        alignment_padding: [bytes[at + 10], bytes[at + 11]],
    }
}

fn read_catk(bytes: &[u8], at: usize) -> Catk {
    let mut recent_shot_types = [0u8; 5];
    recent_shot_types.copy_from_slice(&bytes[at + 19..at + 24]);
    let mut name = [0 as c_char; 34];
    for (dst, &b) in name.iter_mut().zip(&bytes[at + 24..at + 58]) {
        *dst = b as c_char;
    }
    Catk {
        base: read_th6k(bytes, at),
        capture_score: i32::from_le_bytes([
            bytes[at + 12],
            bytes[at + 13],
            bytes[at + 14],
            bytes[at + 15],
        ]),
        idx: read_u16(bytes, at + 16),
        name_csum: bytes[at + 18],
        recent_shot_types,
        name,
        unreferenced: [bytes[at + 58], bytes[at + 59]],
        attempts: read_u16(bytes, at + 60),
        captures: read_u16(bytes, at + 62),
    }
}

fn read_clrd(bytes: &[u8], at: usize) -> Clrd {
    let mut stages_cleared_without_continues = [0u8; CLRD_NUM_DIFFICULTIES];
    stages_cleared_without_continues.copy_from_slice(&bytes[at + 12..at + 17]);
    let mut stages_cleared = [0u8; CLRD_NUM_DIFFICULTIES];
    stages_cleared.copy_from_slice(&bytes[at + 17..at + 22]);
    Clrd {
        base: read_th6k(bytes, at),
        stages_cleared_without_continues,
        stages_cleared,
        shottype_id: bytes[at + 22],
        alignment_padding: [bytes[at + 23]],
    }
}

fn read_pscr(bytes: &[u8], at: usize) -> Pscr {
    Pscr {
        base: read_th6k(bytes, at),
        score: i32::from_le_bytes([
            bytes[at + 12],
            bytes[at + 13],
            bytes[at + 14],
            bytes[at + 15],
        ]),
        shottype_id: bytes[at + 16],
        difficulty: bytes[at + 17],
        stage: bytes[at + 18],
        alignment_padding: [bytes[at + 19]],
    }
}

/// `ParseCatk`
pub fn LoadSpellCards(score_dat: &ScoreDat, out: &mut [Catk]) -> ZunResult {
    let data_offset = score_dat.data_offset as usize;
    let file_len = score_dat.file_len as usize;
    with_storage(|store| {
        let bytes: &[u8] = &store.bytes;
        let mut at = data_offset;
        let mut remaining = file_len.saturating_sub(data_offset) as i32;
        while remaining > 0 && at + size_of::<Catk>() <= bytes.len() {
            if read_u32(bytes, at) == CATK_MAGIC && bytes[at + 8] == TH6K_VERSION {
                let idx = read_u16(bytes, at + 0x10) as usize;
                if idx >= CATK_COUNT || idx >= out.len() {
                    break;
                }
                out[idx] = read_catk(bytes, at);
            }
            let length = read_u16(bytes, at + 4) as i32;
            at = at.wrapping_add(length.max(0) as usize);
            remaining -= length;
        }
    });
    ZunResult::ZunSuccess
}

/// `ParseClrd` — fills defaults first, then overlays records from score.dat.
pub fn LoadClears(score_dat: &ScoreDat, out: &mut [Clrd]) -> ZunResult {
    if out.len() < 4 {
        return ZunResult::ZunError;
    }
    for (shottype, slot) in out.iter_mut().take(4).enumerate() {
        *slot = Clrd::new();
        slot.base.magic = CLRD_MAGIC;
        slot.base.unk_len = size_of::<Clrd>() as u16;
        slot.base.length = size_of::<Clrd>() as u16;
        slot.base.version = TH6K_VERSION;
        slot.shottype_id = shottype as u8;
        for difficulty in 0..CLRD_NUM_DIFFICULTIES {
            slot.stages_cleared_without_continues[difficulty] = 1;
            slot.stages_cleared[difficulty] = 1;
        }
    }
    let data_offset = score_dat.data_offset as usize;
    let file_len = score_dat.file_len as usize;
    with_storage(|store| {
        let bytes: &[u8] = &store.bytes;
        let mut at = data_offset;
        let mut remaining = file_len.saturating_sub(data_offset) as i32;
        while remaining > 0 && at + size_of::<Clrd>() <= bytes.len() {
            if read_u32(bytes, at) == CLRD_MAGIC && bytes[at + 8] == TH6K_VERSION {
                let shottype = bytes[at + 0x16] as usize;
                if shottype >= 4 {
                    break;
                }
                out[shottype] = read_clrd(bytes, at);
            }
            let length = read_u16(bytes, at + 4) as i32;
            at = at.wrapping_add(length.max(0) as usize);
            remaining -= length;
        }
    });
    ZunResult::ZunSuccess
}

/// `ParsePscr` — fills defaults first, then overlays records from score.dat.
pub fn LoadPracticeScores(
    score_dat: &ScoreDat,
    out: &mut [[[Pscr; PSCR_NUM_DIFFICULTIES]; PSCR_NUM_STAGES]; 4],
) -> ZunResult {
    for (shottype, stages) in out.iter_mut().enumerate() {
        for (stage, diffs) in stages.iter_mut().enumerate() {
            for (difficulty, slot) in diffs.iter_mut().enumerate() {
                *slot = Pscr::new();
                slot.base.magic = PSCR_MAGIC;
                slot.base.unk_len = size_of::<Pscr>() as u16;
                slot.base.length = size_of::<Pscr>() as u16;
                slot.base.version = TH6K_VERSION;
                slot.shottype_id = shottype as u8;
                slot.difficulty = difficulty as u8;
                slot.stage = stage as u8;
            }
        }
    }
    let data_offset = score_dat.data_offset as usize;
    let file_len = score_dat.file_len as usize;
    with_storage(|store| {
        let bytes: &[u8] = &store.bytes;
        let mut at = data_offset;
        let mut remaining = file_len.saturating_sub(data_offset) as i32;
        while remaining > 0 && at + size_of::<Pscr>() <= bytes.len() {
            if read_u32(bytes, at) == PSCR_MAGIC && bytes[at + 8] == TH6K_VERSION {
                let shottype = bytes[at + 0x10] as usize;
                let difficulty = bytes[at + 0x11] as usize;
                let stage = bytes[at + 0x12] as usize;
                // Original bounds check allows the extra difficulty (4) and a
                // seventh stage (6); both are stored through the flat C array
                // offset, spilling into the following stage/shottype slot.
                if shottype >= 4
                    || difficulty > PSCR_NUM_DIFFICULTIES
                    || stage > PSCR_NUM_STAGES
                {
                    break;
                }
                let flat_idx = shottype * PSCR_NUM_STAGES * PSCR_NUM_DIFFICULTIES
                    + stage * PSCR_NUM_DIFFICULTIES
                    + difficulty;
                let mut remaining = flat_idx;
                let mut placed = false;
                'place: for stages in out.iter_mut() {
                    for diffs in stages.iter_mut() {
                        if remaining < diffs.len() {
                            diffs[remaining] = read_pscr(bytes, at);
                            placed = true;
                            break 'place;
                        }
                        remaining -= diffs.len();
                    }
                }
                if !placed {
                    break;
                }
            }
            let length = read_u16(bytes, at + 4) as i32;
            at = at.wrapping_add(length.max(0) as usize);
            remaining -= length;
        }
    });
    ZunResult::ZunSuccess
}

// Byte-exact serializers for score.dat records (no 64-bit pointer padding).
fn push_th6k(out: &mut Vec<u8>, base: &Th6k) {
    out.extend_from_slice(&base.magic.to_le_bytes());
    out.extend_from_slice(&base.length.to_le_bytes());
    out.extend_from_slice(&base.unk_len.to_le_bytes());
    out.push(base.version);
    out.push(base.flag_9);
    out.extend_from_slice(&base.alignment_padding);
}

fn push_hscr(out: &mut Vec<u8>, score: &Hscr) {
    push_th6k(out, &score.base);
    out.extend_from_slice(&score.score.to_le_bytes());
    out.push(score.shottype_id);
    out.push(score.difficulty);
    out.push(score.stage);
    out.extend_from_slice(&score.name.map(|c| c as u8));
}

fn push_clrd(out: &mut Vec<u8>, clrd: &Clrd) {
    push_th6k(out, &clrd.base);
    out.extend_from_slice(&clrd.stages_cleared_without_continues);
    out.extend_from_slice(&clrd.stages_cleared);
    out.push(clrd.shottype_id);
    out.extend_from_slice(&clrd.alignment_padding);
}

fn push_catk(out: &mut Vec<u8>, catk: &Catk) {
    push_th6k(out, &catk.base);
    out.extend_from_slice(&catk.capture_score.to_le_bytes());
    out.extend_from_slice(&catk.idx.to_le_bytes());
    out.push(catk.name_csum);
    out.extend_from_slice(&catk.recent_shot_types);
    out.extend_from_slice(&catk.name.map(|c| c as u8));
    out.extend_from_slice(&catk.unreferenced);
    out.extend_from_slice(&catk.attempts.to_le_bytes());
    out.extend_from_slice(&catk.captures.to_le_bytes());
}

fn push_pscr(out: &mut Vec<u8>, pscr: &Pscr) {
    push_th6k(out, &pscr.base);
    out.extend_from_slice(&pscr.score.to_le_bytes());
    out.push(pscr.shottype_id);
    out.push(pscr.difficulty);
    out.push(pscr.stage);
    out.extend_from_slice(&pscr.alignment_padding);
}

/// TODO(port): real `Rng` seeding; kept as the ported RNG for byte parity.
fn random_byte() -> u8 {
    crate::core::with_rng(|rng| rng.get_random_u16_in_range(0x100) as u8)
}

/// `WriteScore` — serializes the score table back to `score.dat`.
pub fn SaveScoreDat(result: &ResultScreen) {
    if let Some(file) = build_score_file(result) {
        shims::write_file("score.dat", &file);
    }
}

/// Pure serializer used by [`SaveScoreDat`]; returns the obfuscated on-disk
/// `score.dat` image.
fn build_score_file(result: &ResultScreen) -> Option<Vec<u8>> {
    let mut file = Vec::with_capacity(shims::SCORE_DAT_FILE_BUFFER_SIZE);
    let dat = result.score_dat.as_deref()?;
    file.extend_from_slice(&dat.xorseed);
    file.extend_from_slice(&dat.csum.to_le_bytes());
    file.extend_from_slice(&dat.unk_8.to_le_bytes());
    file.push(dat.unk_9);
    file.push(dat.alignment_padding[0]);
    file.extend_from_slice(&dat.data_offset.to_le_bytes());
    file.extend_from_slice(&[0u8; 4]); // scores pointer slot
    file.extend_from_slice(&0u32.to_le_bytes()); // file_len slot

    let mut header = result.file_header;
    header.magic = TH6K_MAGIC;
    header.unk_len = size_of::<Th6k>() as u16;
    header.length = size_of::<Th6k>() as u16;
    header.version = TH6K_VERSION;
    push_th6k(&mut file, &header);

    with_storage(|store| {
        for (difficulty, diff_scores) in store.screen_scores.iter().enumerate() {
            for (shottype, entries) in diff_scores.iter().enumerate() {
                for entry in entries.iter().take(HSCR_NUM_SCORES_SLOTS) {
                    let mut score = *entry.resolve(&result.hscr);
                    if score.base.magic == HSCR_MAGIC {
                        score.shottype_id = shottype as u8;
                        score.difficulty = difficulty as u8;
                        score.base.unk_len = size_of::<Hscr>() as u16;
                        score.base.length = size_of::<Hscr>() as u16;
                        score.base.version = TH6K_VERSION;
                        score.base.flag_9 = 0;
                        push_hscr(&mut file, &score);
                    }
                }
            }
        }
    });

    with_game_manager(|gm| {
        for clrd in gm.clrd.iter_mut().take(4) {
            clrd.base.magic = CLRD_MAGIC;
            clrd.base.unk_len = size_of::<Clrd>() as u16;
            clrd.base.length = size_of::<Clrd>() as u16;
            clrd.base.version = TH6K_VERSION;
            push_clrd(&mut file, clrd);
        }
        for (idx, catk) in gm.catk.iter_mut().enumerate() {
            if catk.base.magic == CATK_MAGIC {
                catk.idx = idx as u16;
                catk.base.unk_len = size_of::<Catk>() as u16;
                catk.base.length = size_of::<Catk>() as u16;
                catk.base.version = TH6K_VERSION;
                push_catk(&mut file, catk);
            }
        }
        // The C++ walks the `pscr[shottype][stage][difficulty]` array with a
        // flat pointer, so the on-disk order is shottype, then stage, then
        // difficulty (the loop variable names in C++ are misleading).
        for stages in &gm.pscr {
            for difficulties in stages {
                for pscr in difficulties {
                    if pscr.score != 0 {
                        push_pscr(&mut file, pscr);
                    }
                }
            }
        }
    });

    let size = file.len();
    file[8..12].copy_from_slice(&(size_of::<Pscr>() as u32).to_le_bytes());
    file[16..20].copy_from_slice(&(size as u32).to_le_bytes());
    file[2..4].copy_from_slice(&0u16.to_le_bytes());
    file[1] = random_byte(); // xorseed[1]
    file[6] = random_byte(); // unk_9 (byte 7 is alignment padding)
    file[4..6].copy_from_slice(&0x10u16.to_le_bytes());
    let mut checksum = 0u16;
    for byte in file.iter().skip(4) {
        checksum = checksum.wrapping_add(u16::from(*byte));
    }
    file[2..4].copy_from_slice(&checksum.to_le_bytes());

    let mut xor_value = file[1];
    let mut original_byte;
    for byte in &mut file[2..size] {
        original_byte = *byte;
        xor_value = (xor_value & 0xe0) >> 5 | (xor_value & 0x1f) << 3;
        *byte ^= xor_value;
        xor_value = xor_value.wrapping_add(original_byte);
    }
    Some(file)
}

// ---------------------------------------------------------------------------
// ResultScreen itself.
// ---------------------------------------------------------------------------

/// `struct ResultScreen` (0x56b0 bytes on the original 32-bit build).
#[repr(C)]
#[derive(Debug)]
pub struct ResultScreen {
    pub score_dat: Option<Box<ScoreDat>>,
    pub state_timer: i32,
    pub state: i32,
    pub last_result_screen_state: i32,
    pub cursor: i32,
    pub saved_cursor_scores: i32,
    pub saved_cursor_spellcards: i32,
    pub replay_number: i32,
    pub keyboard_cursor: i32,
    pub character: i32,
    pub spell_page_num: i32,
    pub difficulty: i32,
    pub cheat_code_step: i32,
    pub replay_name: [c_char; 9],
    /// `alignment_padding(0x3)` in the C++ struct.
    pub alignment_padding: [u8; 3],
    pub vms: [AnmVm; 38],
    pub text_line_vms: [AnmVm; 16],
    pub unk_39a0: AnmVm,
    pub scores: [[ScoreListNode; 4]; HSCR_NUM_DIFFICULTIES],
    pub default_score: [[[Hscr; HSCR_NUM_SCORES_SLOTS]; 4]; HSCR_NUM_DIFFICULTIES],
    pub hscr: Hscr,
    pub file_header: Th6k,
    pub calc_chain: *mut ChainElem,
    pub draw_chain: *mut ChainElem,
    pub replays: [crate::game::ReplayData; NORMAL_REPLAY_COUNT],
    pub default_replay: crate::game::ReplayData,
}

use crate::screens::shims::NORMAL_REPLAY_COUNT;

// C++ `ZUN_ASSERT_TYPE(ResultScreen, 0x56b0, 4)`.
#[cfg(target_pointer_width = "32")]
const _: () = assert!(size_of::<ResultScreen>() == 0x56b0);

impl Default for ResultScreen {
    fn default() -> Self {
        Self::new()
    }
}

impl ResultScreen {
    /// `ResultScreen::ResultScreen()` — zeroed, then `cursor = NORMAL`.
    #[must_use]
    pub fn new() -> Self {
        // `ZERO_MEMORY(this)` in the C++ constructor clears the per-screen
        // score lists; they live in thread-local storage here.
        with_storage(|store| {
            for diff in &mut store.screen_scores {
                for list in diff {
                    list.clear();
                }
            }
        });
        Self {
            score_dat: None,
            state_timer: 0,
            state: 0,
            last_result_screen_state: 0,
            cursor: ResultScreenMainMenuCursor::Normal as i32,
            saved_cursor_scores: 0,
            saved_cursor_spellcards: 0,
            replay_number: 0,
            keyboard_cursor: 0,
            character: 0,
            spell_page_num: 0,
            difficulty: 0,
            cheat_code_step: 0,
            replay_name: [0; 9],
            alignment_padding: [0; 3],
            vms: [AnmVm::ZERO; 38],
            text_line_vms: [AnmVm::ZERO; 16],
            unk_39a0: AnmVm::ZERO,
            scores: std::array::from_fn(|_| std::array::from_fn(|_| ScoreListNode::new())),
            default_score: std::array::from_fn(|_| {
                std::array::from_fn(|_| std::array::from_fn(|_| Hscr::new()))
            }),
            hscr: Hscr::new(),
            file_header: Th6k::new(),
            calc_chain: ptr::null_mut(),
            draw_chain: ptr::null_mut(),
            replays: std::array::from_fn(|_| crate::game::ReplayData::default()),
            default_replay: crate::game::ReplayData::default(),
        }
    }

    /// `LinkScoreEx`
    pub fn AddScore(&mut self, out: Hscr, difficulty: i32, shottype: i32) -> i32 {
        with_storage(|store| {
            link_score_entry(
                &mut store.screen_scores[difficulty as usize][shottype as usize],
                ScoreEntry::Stored(out),
                &self.hscr,
            )
        })
    }

    /// `FreeScore`
    pub fn ReleaseScores(&mut self, difficulty: i32, shottype: i32) {
        with_storage(|store| {
            store.screen_scores[difficulty as usize][shottype as usize].clear();
        });
    }

    /// `GET_NAME_CURSOR`
    #[must_use]
    pub fn name_cursor(&self) -> usize {
        // Negative cursors never occur in normal play; clamp them so the
        // translated code cannot index out of bounds like the C++ macro could.
        if self.cursor < 0 {
            0
        } else if self.cursor >= 8 {
            7
        } else {
            self.cursor as usize
        }
    }

    /// The keyboard movement shared by both name-entry states.
    fn move_keyboard_cursor(&mut self) {
        let alphabet = RESULT_KEYBOARD;
        if was_pressed_repeating(button::TH_BUTTON_UP) {
            loop {
                self.keyboard_cursor -= RESULT_KEYBOARD_COLUMNS as i32;
                if self.keyboard_cursor < 0 {
                    self.keyboard_cursor += RESULT_KEYBOARD_CHARACTERS as i32;
                }
                if alphabet[self.keyboard_cursor as usize] != b' ' {
                    break;
                }
            }
            sound_player().play_sound_id(SOUND_MOVE_CURSOR);
        }
        if was_pressed_repeating(button::TH_BUTTON_DOWN) {
            loop {
                self.keyboard_cursor += RESULT_KEYBOARD_COLUMNS as i32;
                if self.keyboard_cursor >= RESULT_KEYBOARD_CHARACTERS as i32 {
                    self.keyboard_cursor -= RESULT_KEYBOARD_CHARACTERS as i32;
                }
                if alphabet[self.keyboard_cursor as usize] != b' ' {
                    break;
                }
            }
            sound_player().play_sound_id(SOUND_MOVE_CURSOR);
        }
        if was_pressed_repeating(button::TH_BUTTON_LEFT) {
            loop {
                self.keyboard_cursor -= 1;
                if self
                    .keyboard_cursor
                    .rem_euclid(RESULT_KEYBOARD_COLUMNS as i32)
                    == RESULT_KEYBOARD_COLUMNS as i32 - 1
                {
                    self.keyboard_cursor += RESULT_KEYBOARD_COLUMNS as i32;
                }
                if self.keyboard_cursor < 0 {
                    self.keyboard_cursor = RESULT_KEYBOARD_COLUMNS as i32 - 1;
                }
                if alphabet[self.keyboard_cursor as usize] != b' ' {
                    break;
                }
            }
            sound_player().play_sound_id(SOUND_MOVE_CURSOR);
        }
        if was_pressed_repeating(button::TH_BUTTON_RIGHT) {
            loop {
                self.keyboard_cursor += 1;
                if self.keyboard_cursor % RESULT_KEYBOARD_COLUMNS as i32 == 0 {
                    self.keyboard_cursor -= RESULT_KEYBOARD_COLUMNS as i32;
                }
                if alphabet[self.keyboard_cursor as usize] != b' ' {
                    break;
                }
            }
            sound_player().play_sound_id(SOUND_MOVE_CURSOR);
        }
    }

    /// `HandleResultKeyboard`
    pub fn HandleNameEntry(&mut self) -> i32 {
        if self.state_timer == 0 {
            let (character, difficulty, shot_type, score, is_game_completed, current_stage) =
                with_game_manager(|gm| {
                    (
                        gm.character as i32,
                        gm.difficulty,
                        gm.shot_type as i32,
                        gm.score,
                        gm.is_game_completed,
                        gm.current_stage,
                    )
                });
            self.character = character;
            self.difficulty = difficulty;
            for vm in self.vms.iter_mut() {
                vm.pending_interrupt = (self.difficulty + 3) as i16;
            }
            let shot_a = shottype_id(self.character, 0) as usize;
            let shot_b = shottype_id(self.character, 1) as usize;
            anm_manager().draw_text_to_texture_center(
                &mut self.text_line_vms[0],
                crate::core::color_rgb(COLOR_WHITE),
                crate::core::color_rgb(COLOR_BLACK),
                CHARACTER_NAMES[shot_a],
            );
            if shot_type != 0 {
                self.text_line_vms[0].color = COLOR_TRANSPARENT_WHITE;
            }
            anm_manager().draw_text_to_texture_center(
                &mut self.text_line_vms[1],
                crate::core::color_rgb(COLOR_WHITE),
                crate::core::color_rgb(COLOR_BLACK),
                CHARACTER_NAMES[shot_b],
            );
            if shot_type != 1 {
                self.text_line_vms[1].color = COLOR_TRANSPARENT_WHITE;
            }
            self.hscr.shottype_id = shottype_id(self.character, shot_type) as u8;
            self.hscr.difficulty = self.difficulty as u8;
            self.hscr.score = score;
            self.hscr.base.version = TH6K_VERSION;
            self.hscr.base.magic = HSCR_NAME_MAGIC;
            self.hscr.stage = if is_game_completed == 0 {
                current_stage as u8
            } else {
                ALL_CLEARED as u8
            };
            self.hscr.base.flag_9 = 1;
            self.hscr.set_name("        ");
            let shot = shottype_id(self.character, shot_type);
            let rank = with_storage(|store| {
                link_score_entry(
                    &mut store.screen_scores[self.difficulty as usize][shot as usize],
                    ScoreEntry::ActiveHscr,
                    &self.hscr,
                )
            });
            if rank >= HSCR_NUM_SCORES_SLOTS as i32 {
                self.return_to_stats_without_sound();
                return 0;
            }
            self.cursor = 0;
            self.replay_name[0] = 0;
        }
        if self.state_timer < 30 {
            return 0;
        }
        self.move_keyboard_cursor();

        if was_pressed_repeating(button::TH_BUTTON_SELECTMENU) {
            let idx = self.name_cursor();
            if self.keyboard_cursor < RESULT_KEYBOARD_SPACE as i32 {
                self.hscr.name[idx] = RESULT_KEYBOARD[self.keyboard_cursor as usize] as c_char;
            } else if self.keyboard_cursor == RESULT_KEYBOARD_SPACE as i32 {
                self.hscr.name[idx] = b' ' as c_char;
            } else {
                sound_player().play_sound_id(SOUND_MENU_CANCEL);
                self.return_to_stats_without_sound();
                return 0;
            }
            if self.cursor < 8 {
                self.cursor += 1;
                if self.cursor == 8 {
                    self.keyboard_cursor = RESULT_KEYBOARD_END as i32;
                }
            }
            sound_player().play_sound_id(SOUND_MENU_SELECT);
        }
        if was_pressed_repeating(button::TH_BUTTON_RETURNMENU) {
            let idx = self.name_cursor();
            if self.cursor > 0 {
                self.cursor -= 1;
                self.hscr.name[idx] = b' ' as c_char;
            }
            sound_player().play_sound_id(SOUND_MENU_CANCEL);
        }
        if was_pressed(button::TH_BUTTON_MENU) {
            sound_player().play_sound_id(SOUND_MENU_CANCEL);
            self.return_to_stats_without_sound();
        }
        0
    }

    fn return_to_stats_without_sound(&mut self) {
        self.state = ResultScreenState::StatsScreen as i32;
        self.state_timer = 0;
        for vm in self.vms.iter_mut() {
            vm.pending_interrupt = 2;
        }
        let name = self.hscr.name;
        for (slot, byte) in self.replay_name.iter_mut().zip(name.iter()) {
            *slot = *byte;
        }
    }

    /// `CheckConfirmButton`
    pub fn check_confirm_button(&mut self) -> ZunResult {
        match self.state {
            s if s == ResultScreenState::StatsScreen as i32 => {
                if self.state_timer <= 30 {
                    self.vms[37].pending_interrupt = 16;
                }
                if self.state_timer >= 90 && was_pressed(button::TH_BUTTON_SELECTMENU) {
                    self.vms[37].pending_interrupt = 2;
                    self.state_timer = 0;
                    self.state = ResultScreenState::StatsToSaveTransition as i32;
                }
            }
            s if s == ResultScreenState::StatsToSaveTransition as i32
                && self.state_timer >= 30 => {
                    self.state_timer = 59;
                    self.state = ResultScreenState::SaveReplayQuestion as i32;
                }
            _ => {}
        }
        ZunResult::ZunSuccess
    }

    /// `DrawFinalStats` — keeps the exact rating formula from C++.
    pub fn DrawStatistics(&mut self) -> u32 {
        const DIFFICULTY_LIST: [&str; 5] = [
            "     Easy",
            "   Normal",
            "     Hard",
            "  Lunatic",
            "    Extra",
        ];
        const DIFFICULTY_WEIGHTS: [f32; 5] = [-30.0, -10.0, 20.0, 30.0, 30.0];
        const SPELLCARD_WEIGHTS: [f32; 5] = [1.0, 1.5, 1.5, 2.0, 2.5];
        const FULL_GAME_DURATION_NORMAL: f32 = 89500.0;
        const FULL_GAME_DURATION_EXTRA: f32 = 39600.0;

        match self.state {
            s if s == ResultScreenState::StatsScreen as i32
                || s == ResultScreenState::StatsToSaveTransition as i32 =>
            {
                let vm_color = self.vms[37].color;
                ascii_manager().set_color(vm_color);
                let (
                    difficulty,
                    gameplay_ticks,
                    gui_score,
                    is_game_completed,
                    continues_used,
                    deaths,
                    bombs_used,
                    spellcards_captured,
                    point_items_collected,
                    graze_in_total,
                ) = with_game_manager(|gm| {
                    (
                        gm.difficulty,
                        gm.gameplay_ticks,
                        gm.gui_score,
                        gm.is_game_completed,
                        gm.continues_used,
                        gm.deaths,
                        gm.bombs_used,
                        gm.spellcards_captured,
                        gm.point_items_collected,
                        gm.graze_in_total,
                    )
                });
                let mut rating = 0.0f32;
                let completion = if difficulty < 4 {
                    gameplay_ticks as f32 / FULL_GAME_DURATION_NORMAL
                } else {
                    gameplay_ticks as f32 / FULL_GAME_DURATION_EXTRA
                };
                let mut str_pos = self.vms[37].pos;
                str_pos.x += 224.0;
                str_pos.y += 32.0;
                ascii_manager().add_format_text(&str_pos, "%9d", &[FormatArg::Uint(gui_score)]);
                if gui_score < 2_000_000 {
                    rating -= 20.0;
                } else if gui_score < 200_000_000 {
                    rating += (gui_score as f32 - 2_000_000.0) / 198_000_000.0 * 60.0 - 20.0;
                } else {
                    rating += 40.0;
                }
                str_pos.y += 22.0;
                ascii_manager()
                    .add_string(&str_pos, DIFFICULTY_LIST[difficulty as usize].as_bytes());
                rating += DIFFICULTY_WEIGHTS[difficulty as usize];
                str_pos.y += 22.0;
                if difficulty == 0 || is_game_completed == 0 {
                    ascii_manager().add_format_text(
                        &str_pos,
                        "    %3.2f%%",
                        &[FormatArg::Float(completion * 100.0)],
                    );
                    rating += completion * 70.0;
                } else {
                    ascii_manager().add_format_text(&str_pos, "      100%%", &[]);
                    rating += 70.0;
                }
                str_pos.y += 22.0;
                ascii_manager().add_format_text(
                    &str_pos,
                    "%9d",
                    &[FormatArg::Uint(continues_used as u32)],
                );
                rating -= continues_used as f32 * 10.0;
                str_pos.y += 22.0;
                ascii_manager().add_format_text(&str_pos, "%9d", &[FormatArg::Int(deaths)]);
                rating -= deaths as f32 * 5.0 - 10.0;
                str_pos.y += 22.0;
                ascii_manager().add_format_text(&str_pos, "%9d", &[FormatArg::Int(bombs_used)]);
                rating -= bombs_used as f32 * 2.0 - 10.0;
                str_pos.y += 22.0;
                ascii_manager().add_format_text(
                    &str_pos,
                    "%9d",
                    &[FormatArg::Int(spellcards_captured)],
                );
                rating += spellcards_captured as f32 * SPELLCARD_WEIGHTS[difficulty as usize];
                let (eff, target) = with_supervisor(|sup| {
                    (sup.effective_total_frame_time, sup.target_total_frame_time)
                });
                let mut slowdown_rate = (eff / target - 0.5) * 2.0;
                slowdown_rate = slowdown_rate.clamp(0.0, 1.0);
                slowdown_rate = (1.0 - slowdown_rate) * 100.0;
                str_pos.y += 22.0;
                ascii_manager().add_format_text(
                    &str_pos,
                    "    %3.2f%%",
                    &[FormatArg::Float(slowdown_rate)],
                );
                if slowdown_rate < 50.0 {
                    rating -= 70.0 * slowdown_rate / 100.0;
                } else {
                    rating = -999.0;
                }
                if point_items_collected < 800 {
                    rating += 0.01 * point_items_collected as f32;
                } else {
                    rating += 8.0;
                }
                if graze_in_total < 5000 {
                    rating += 0.0025 * graze_in_total as f32;
                } else {
                    rating += 12.5;
                }
                ascii_manager().set_color(COLOR_WHITE);
                let _ = rating;
            }
            _ => {}
        }
        0
    }

    /// `HandleReplaySaveKeyboard`
    pub fn HandleReplaySaving(&mut self) -> i32 {
        match self.state {
            s if s == ResultScreenState::SaveReplayQuestion as i32 => {
                let save_interrupt = if with_game_manager(|gm| gm.continues_used) != 0 {
                    12
                } else if with_supervisor(|s| s.framerate_multiplier) < 0.99 {
                    13
                } else {
                    9
                };
                if self.state_timer == 60 {
                    for vm in self.vms.iter_mut().skip(1) {
                        vm.pending_interrupt = save_interrupt;
                    }
                    if save_interrupt != 9 {
                        self.state = ResultScreenState::CantSaveReplay as i32;
                    }
                    self.cursor = 0;
                }
                self.color_replay_buttons();
                if self.state_timer < 80 {
                    return 0;
                }
                self.MoveCursorHorizontal(2);
                if was_pressed(button::TH_BUTTON_RETURNMENU) || was_pressed(button::TH_BUTTON_MENU)
                {
                    self.exit_with_sound();
                    return 0;
                }
                if was_pressed(button::TH_BUTTON_SELECTMENU) {
                    if self.cursor == 0 {
                        self.go_to_choose_replay_file();
                        self.choosing_replay_file_case();
                    } else {
                        self.exit_with_sound();
                    }
                }
            }
            s if s == ResultScreenState::CantSaveReplay as i32 => {
                if self.state_timer < 20 {
                    return 0;
                }
                if was_pressed(button::TH_BUTTON_SELECTMENU)
                    || was_pressed(button::TH_BUTTON_RETURNMENU)
                {
                    self.exit_with_sound();
                }
            }
            s if s == ResultScreenState::ChoosingReplayFile as i32 => {
                self.choosing_replay_file_case();
            }
            s if s == ResultScreenState::WritingReplayName as i32 => {
                if self.state_timer < 30 {
                    return 0;
                }
                self.move_keyboard_cursor();
                if was_pressed_repeating(button::TH_BUTTON_SELECTMENU) {
                    let idx = self.name_cursor();
                    if self.keyboard_cursor < RESULT_KEYBOARD_SPACE as i32 {
                        self.replay_name[idx] =
                            RESULT_KEYBOARD[self.keyboard_cursor as usize] as c_char;
                    } else if self.keyboard_cursor == RESULT_KEYBOARD_SPACE as i32 {
                        self.replay_name[idx] = b' ' as c_char;
                    } else {
                        let path = format!("./replay/th6_{:02}.rpy", self.replay_number + 1);
                        let name = shims::c_char_bytes(&self.replay_name);
                        save_replay(&path, &name);
                        self.state_timer = 0;
                        self.state = ResultScreenState::Exiting as i32;
                        for vm in self.vms.iter_mut() {
                            vm.pending_interrupt = 2;
                        }
                    }
                    if self.cursor < 8 {
                        self.cursor += 1;
                        if self.cursor == 8 {
                            self.keyboard_cursor = RESULT_KEYBOARD_END as i32;
                        }
                    }
                    sound_player().play_sound_id(SOUND_MENU_SELECT);
                }
                if was_pressed_repeating(button::TH_BUTTON_RETURNMENU) {
                    let idx = self.name_cursor();
                    if self.cursor > 0 {
                        self.cursor -= 1;
                        self.replay_name[idx] = b' ' as c_char;
                    }
                    sound_player().play_sound_id(SOUND_MENU_CANCEL);
                }
                if was_pressed(button::TH_BUTTON_MENU) {
                    self.go_to_choose_replay_file();
                    self.choosing_replay_file_case();
                }
            }
            s if s == ResultScreenState::OverwriteReplayFile as i32 => {
                self.color_replay_buttons();
                if self.state_timer < 20 {
                    return 0;
                }
                self.MoveCursorHorizontal(2);
                if was_pressed(button::TH_BUTTON_RETURNMENU) || was_pressed(button::TH_BUTTON_MENU)
                {
                    self.go_to_choose_replay_file();
                    self.choosing_replay_file_case();
                    return 0;
                }
                if was_pressed(button::TH_BUTTON_SELECTMENU) {
                    self.state_timer = 0;
                    if self.cursor == 0 {
                        for vm in self.vms.iter_mut() {
                            vm.pending_interrupt = 15;
                        }
                        self.vms[self.replay_number as usize + 22].pending_interrupt = 14;
                        self.state = ResultScreenState::WritingReplayName as i32;
                        return 0;
                    }
                    self.go_to_choose_replay_file();
                    self.choosing_replay_file_case();
                }
            }
            _ => {}
        }
        0
    }

    fn color_replay_buttons(&mut self) {
        if self.cursor == 0 {
            self.vms[16].color =
                crate::core::color_combine_alpha(COLOR_PASTEL_RED, self.vms[16].color);
            self.vms[17].color =
                crate::core::color_combine_alpha(COLOR_ASHEN_GREY, self.vms[17].color);
        } else {
            self.vms[16].color =
                crate::core::color_combine_alpha(COLOR_ASHEN_GREY, self.vms[16].color);
            self.vms[17].color =
                crate::core::color_combine_alpha(COLOR_PASTEL_RED, self.vms[17].color);
        }
    }

    fn exit_with_sound(&mut self) {
        self.state_timer = 0;
        sound_player().play_sound_id(SOUND_MENU_CANCEL);
        self.state = ResultScreenState::Exiting as i32;
        for vm in self.vms.iter_mut() {
            vm.pending_interrupt = 2;
        }
    }

    fn go_to_choose_replay_file(&mut self) {
        sound_player().play_sound_id(SOUND_MENU_SELECT);
        self.state = ResultScreenState::ChoosingReplayFile as i32;
        for vm in self.vms.iter_mut() {
            vm.pending_interrupt = 10;
        }
        self.state_timer = 0;
    }

    fn choosing_replay_file_case(&mut self) {
        if self.state_timer == 0 {
            let _ = std::fs::create_dir("replay");
            for (i, replay) in self.replays.iter_mut().enumerate() {
                let path = format!("./replay/th6_{:02}.rpy", i + 1);
                if let Some(mut buffer) = shims::ReplayFileBuffer::open(&path)
                    && buffer.validate() == ZunResult::ZunSuccess
                        && let Some(data) = buffer.to_replay_data() {
                            *replay = data;
                        }
            }
        }
        if self.state_timer < 20 {
            return;
        }
        self.MoveCursorVertical(NORMAL_REPLAY_COUNT as i32);
        self.replay_number = self.cursor;
        if was_pressed(button::TH_BUTTON_SELECTMENU) {
            sound_player().play_sound_id(SOUND_MENU_SELECT);
            self.replay_number = self.cursor;
            self.state_timer = 0;
            self.default_replay.date = shims::format_date();
            self.default_replay.score = with_game_manager(|gm| gm.score as i32);
            let valid = self.replays[self.cursor as usize].magic[..4]
                == REPLAY_MAGIC.map(|b| b as c_char)
                && self.replays[self.cursor as usize].version == shims::REPLAY_VERSION;
            if !valid {
                for vm in self.vms.iter_mut() {
                    vm.pending_interrupt = 15;
                }
                self.vms[self.replay_number as usize + 22].pending_interrupt = 14;
                self.state = ResultScreenState::WritingReplayName as i32;
            } else {
                for vm in self.vms.iter_mut() {
                    vm.pending_interrupt = 11;
                }
                self.vms[self.replay_number as usize + 22].pending_interrupt = 14;
                self.state = ResultScreenState::OverwriteReplayFile as i32;
            }
            self.cursor = 0;
            self.keyboard_cursor = 0;
        }
        if was_pressed(button::TH_BUTTON_RETURNMENU) {
            sound_player().play_sound_id(SOUND_MENU_CANCEL);
            self.state = ResultScreenState::SaveReplayQuestion as i32;
            for vm in self.vms.iter_mut() {
                vm.pending_interrupt = 2;
            }
            self.state_timer = 0;
        }
    }

    /// `MoveResultCursor`
    pub fn MoveCursorVertical(&mut self, length: i32) {
        if was_pressed_repeating(button::TH_BUTTON_UP) {
            self.cursor -= 1;
            if self.cursor < 0 {
                self.cursor += length;
            }
            sound_player().play_sound_id(SOUND_MOVE_CURSOR);
        }
        if was_pressed_repeating(button::TH_BUTTON_DOWN) {
            self.cursor += 1;
            if self.cursor >= length {
                self.cursor -= length;
            }
            sound_player().play_sound_id(SOUND_MOVE_CURSOR);
        }
    }

    /// `MoveResultCursorHorizontally`
    pub fn MoveCursorHorizontal(&mut self, length: i32) -> BOOL {
        if was_pressed_repeating(button::TH_BUTTON_LEFT) {
            self.cursor -= 1;
            if self.cursor < 0 {
                self.cursor += length;
            }
            sound_player().play_sound_id(SOUND_MOVE_CURSOR);
            TRUE
        } else if was_pressed_repeating(button::TH_BUTTON_RIGHT) {
            self.cursor += 1;
            if self.cursor >= length {
                self.cursor -= length;
            }
            sound_player().play_sound_id(SOUND_MOVE_CURSOR);
            TRUE
        } else {
            FALSE
        }
    }
}

/// Gensokyo-era method names kept as compatibility aliases.
impl ResultScreen {
    pub fn link_score_ex(&mut self, out: Hscr, difficulty: i32, shottype: i32) -> i32 {
        self.AddScore(out, difficulty, shottype)
    }

    pub fn free_score(&mut self, difficulty: i32, shottype: i32) {
        self.ReleaseScores(difficulty, shottype);
    }

    pub fn handle_result_keyboard(&mut self) -> i32 {
        self.HandleNameEntry()
    }

    pub fn handle_replay_save_keyboard(&mut self) -> i32 {
        self.HandleReplaySaving()
    }

    pub fn draw_final_stats(&mut self) -> u32 {
        self.DrawStatistics()
    }

    pub fn move_result_cursor(&mut self, length: i32) {
        self.MoveCursorVertical(length);
    }

    pub fn move_result_cursor_horizontally(&mut self, length: i32) -> BOOL {
        self.MoveCursorHorizontal(length)
    }
}

// ---------------------------------------------------------------------------
// Chain callbacks and registration.
// ---------------------------------------------------------------------------

fn set_menu_item_colors(result: &mut ResultScreen, count: usize) {
    let hw_blending_disabled = with_supervisor(|s| s.is_hardware_blending_disabled() != FALSE);
    for i in 0..count {
        let vm = &mut result.vms[i + 1];
        if i == result.cursor as usize {
            vm.color = if !hw_blending_disabled {
                crate::core::COLOR_DARK_GREY
            } else {
                COLOR_WHITE
            };
            vm.offset = D3DXVECTOR3::new(-4.0, -4.0, 0.0);
        } else {
            vm.color = if !hw_blending_disabled {
                color_set_alpha(COLOR_BLACK, 0xb0)
            } else {
                color_set_alpha(COLOR_WHITE, 0xb0)
            };
            vm.offset = D3DXVECTOR3::new(0.0, 0.0, 0.0);
        }
    }
}

fn set_all_interrupts(result: &mut ResultScreen, interrupt: i16) {
    for vm in result.vms.iter_mut() {
        vm.pending_interrupt = interrupt;
    }
}

fn choosing_difficulty_case(result: &mut ResultScreen) {
    result.MoveCursorVertical(7);
    set_menu_item_colors(result, 7);
    if was_pressed(button::TH_BUTTON_SELECTMENU) {
        match ResultScreenMainMenuCursor::try_from_i32(result.cursor) {
            Some(
                ResultScreenMainMenuCursor::Easy
                | ResultScreenMainMenuCursor::Normal
                | ResultScreenMainMenuCursor::Hard
                | ResultScreenMainMenuCursor::Lunatic
                | ResultScreenMainMenuCursor::Extra,
            ) => {
                set_all_interrupts(result, (result.cursor + 3) as i16);
                result.difficulty = result.cursor;
                result.state = result.cursor + ResultScreenState::BestScoresEasy as i32;
                result.last_result_screen_state = result.state;
                result.state_timer = 0;
                result.cursor = result.saved_cursor_scores;
                result.character = -1;
                result.spell_page_num = -1;
            }
            Some(ResultScreenMainMenuCursor::Spellcards) => {
                set_all_interrupts(result, (result.cursor + 3) as i16);
                result.difficulty = result.cursor;
                result.state = ResultScreenState::Spellcards as i32;
                result.last_result_screen_state = result.state;
                result.state_timer = 0;
                result.character = -1;
                result.cursor = result.saved_cursor_spellcards;
                result.spell_page_num = -1;
            }
            Some(ResultScreenMainMenuCursor::Exit) => {
                set_all_interrupts(result, 2);
                result.state = ResultScreenState::Exiting as i32;
                sound_player().play_sound_id(SOUND_MENU_CANCEL);
            }
            None => {}
        }
    }
    if was_pressed(button::TH_BUTTON_RETURNMENU) {
        result.cursor = ResultScreenMainMenuCursor::Exit as i32;
        sound_player().play_sound_id(SOUND_MENU_CANCEL);
    }
}

fn OnUpdate(result: &mut ResultScreen) -> ChainCallbackResult {
    match ResultScreenState::try_from_i32(result.state) {
        Some(ResultScreenState::Exit) => {
            with_supervisor(|s| s.cur_state = shims::SUPERVISOR_STATE_MAINMENU);
            return ChainCallbackResult::ContinueAndRemoveJob;
        }
        Some(ResultScreenState::Init) => {
            if result.state_timer == 0 {
                let hw_blending_disabled =
                    with_supervisor(|s| s.is_hardware_blending_disabled() != FALSE);
                for vm in result.vms.iter_mut() {
                    vm.pending_interrupt = 1;
                    vm.base.flags.set_color_op_bit(true);
                    if !hw_blending_disabled {
                        vm.color &= COLOR_BLACK;
                    } else {
                        vm.color &= COLOR_WHITE;
                    }
                }
                set_menu_item_colors(result, 7);
            }
            if result.state_timer >= 20 {
                // C++ falls through from INIT into CHOOSING_DIFFICULTY.
                result.state += 1;
                result.state_timer = 0;
                choosing_difficulty_case(result);
            }
        }
        Some(ResultScreenState::ChoosingDifficulty) => choosing_difficulty_case(result),
        Some(ResultScreenState::Exiting) => {
            if result.state_timer >= 60 {
                with_supervisor(|s| s.cur_state = shims::SUPERVISOR_STATE_MAINMENU);
                return ChainCallbackResult::ContinueAndRemoveJob;
            }
        }
        Some(ResultScreenState::BestScoresExtra) => {
            update_cheat_code(result);
            update_score_browser(result, true);
        }
        Some(
            ResultScreenState::BestScoresEasy
            | ResultScreenState::BestScoresNormal
            | ResultScreenState::BestScoresHard
            | ResultScreenState::BestScoresLunatic,
        ) => update_score_browser(result, false),
        Some(ResultScreenState::Spellcards) => {
            if result.spell_page_num != result.cursor && result.state_timer == 20 {
                result.spell_page_num = result.cursor;
                let page_entries: Vec<(usize, Vec<u8>)> = with_game_manager(|gm| {
                    let mut out = Vec::with_capacity(SPELLS_PER_PAGE);
                    let start = (result.spell_page_num.max(0) as usize)
                        .saturating_mul(SPELLS_PER_PAGE)
                        .min(CATK_COUNT);
                    let end = (start + SPELLS_PER_PAGE).min(CATK_COUNT);
                    for (i, catk) in gm.catk[start..end].iter().enumerate() {
                        let text = if catk.attempts == 0 {
                            TH_UNKNOWN_SPELLCARD.to_vec()
                        } else {
                            shims::c_char_bytes(&catk.name)
                        };
                        out.push(((start + i) % SPELLS_PER_PAGE, text));
                    }
                    out
                });
                for (slot, text) in page_entries {
                    anm_manager().draw_text_to_texture_left(
                        &mut result.text_line_vms[slot],
                        crate::core::color_rgb(COLOR_WHITE),
                        crate::core::color_rgb(COLOR_BLACK),
                        &text,
                    );
                }
            }
            if result.state_timer >= 30 {
                if result.MoveCursorHorizontal(TOTAL_SPELL_PAGES as i32) != FALSE {
                    result.state_timer = 0;
                    set_all_interrupts(result, (result.difficulty + 3) as i16);
                }
                if was_pressed(button::TH_BUTTON_RETURNMENU) {
                    sound_player().play_sound_id(SOUND_MENU_CANCEL);
                    result.state = ResultScreenState::Init as i32;
                    result.state_timer = 1;
                    set_all_interrupts(result, 1);
                    result.saved_cursor_spellcards = result.cursor;
                    result.cursor = result.difficulty;
                }
            }
        }
        Some(ResultScreenState::WritingHighscoreName) => {
            result.HandleNameEntry();
        }
        Some(
            ResultScreenState::SaveReplayQuestion
            | ResultScreenState::CantSaveReplay
            | ResultScreenState::ChoosingReplayFile
            | ResultScreenState::WritingReplayName
            | ResultScreenState::OverwriteReplayFile,
        ) => {
            result.HandleReplaySaving();
        }
        Some(ResultScreenState::StatsScreen | ResultScreenState::StatsToSaveTransition) => {
            let _ = result.check_confirm_button();
        }
        None => {}
    }
    for vm in result.vms.iter_mut() {
        let _ = anm_manager().run_anm(vm);
    }
    result.state_timer += 1;
    ChainCallbackResult::Continue
}

fn update_cheat_code(result: &mut ResultScreen) {
    if !(is_pressed(button::TH_BUTTON_FOCUS) || is_pressed(button::TH_BUTTON_SKIP)) {
        result.cheat_code_step = 0;
        return;
    }
    if result.cheat_code_step < 5 {
        if was_pressed(button::TH_BUTTON_HOME) {
            result.cheat_code_step += 1;
        } else if was_pressed(button::TH_BUTTON_WRONG_CHEATCODE) {
            result.cheat_code_step = 0;
        }
    } else if result.cheat_code_step < 7 {
        if was_pressed(button::TH_BUTTON_Q) {
            result.cheat_code_step += 1;
        } else if was_pressed(button::TH_BUTTON_WRONG_CHEATCODE) {
            result.cheat_code_step = 0;
        }
    } else if result.cheat_code_step < 10 {
        if was_pressed(button::TH_BUTTON_S) {
            result.cheat_code_step += 1;
        } else if was_pressed(button::TH_BUTTON_WRONG_CHEATCODE) {
            result.cheat_code_step = 0;
        }
    } else {
        with_game_manager(|gm| {
            for clrd in gm.clrd.iter_mut() {
                for slot in clrd.stages_cleared_without_continues.iter_mut() {
                    *slot = ALL_CLEARED as u8;
                }
                for slot in clrd.stages_cleared.iter_mut() {
                    *slot = ALL_CLEARED as u8;
                }
            }
        });
        result.cheat_code_step = 0;
        sound_player().play_sound_id(SOUND_EXTEND);
    }
}

fn update_score_browser(result: &mut ResultScreen, extra: bool) {
    if result.character != result.cursor && result.state_timer == 20 {
        result.character = result.cursor;
        let a = shottype_id(result.character, 0) as usize;
        let b = shottype_id(result.character, 1) as usize;
        let anm = anm_manager();
        anm.draw_text_to_texture_center(
            &mut result.text_line_vms[0],
            crate::core::color_rgb(COLOR_WHITE),
            crate::core::color_rgb(COLOR_BLACK),
            CHARACTER_NAMES[a],
        );
        anm.draw_text_to_texture_center(
            &mut result.text_line_vms[1],
            crate::core::color_rgb(COLOR_WHITE),
            crate::core::color_rgb(COLOR_BLACK),
            CHARACTER_NAMES[b],
        );
    }
    if result.state_timer < 30 {
        return;
    }
    if result.MoveCursorHorizontal(2) != FALSE {
        result.state_timer = 0;
        set_all_interrupts(result, (result.difficulty + 3) as i16);
    }
    if was_pressed(button::TH_BUTTON_RETURNMENU) {
        sound_player().play_sound_id(SOUND_MENU_CANCEL);
        result.state = ResultScreenState::Init as i32;
        result.state_timer = 1;
        set_all_interrupts(result, 1);
        result.saved_cursor_scores = result.cursor;
        result.cursor = result.difficulty;
    }
    let _ = extra;
}

impl ResultScreenState {
    fn try_from_i32(value: i32) -> Option<Self> {
        let all: [ResultScreenState; 18] = [
            Self::Init,
            Self::ChoosingDifficulty,
            Self::Exiting,
            Self::BestScoresEasy,
            Self::BestScoresNormal,
            Self::BestScoresHard,
            Self::BestScoresLunatic,
            Self::BestScoresExtra,
            Self::Spellcards,
            Self::WritingHighscoreName,
            Self::SaveReplayQuestion,
            Self::CantSaveReplay,
            Self::ChoosingReplayFile,
            Self::WritingReplayName,
            Self::OverwriteReplayFile,
            Self::StatsScreen,
            Self::StatsToSaveTransition,
            Self::Exit,
        ];
        all.into_iter().find(|state| *state as i32 == value)
    }
}

impl ResultScreenMainMenuCursor {
    fn try_from_i32(value: i32) -> Option<Self> {
        let all: [ResultScreenMainMenuCursor; 7] = [
            Self::Easy,
            Self::Normal,
            Self::Hard,
            Self::Lunatic,
            Self::Extra,
            Self::Spellcards,
            Self::Exit,
        ];
        all.into_iter().find(|state| *state as i32 == value)
    }
}

fn OnDraw(result: &mut ResultScreen) -> ChainCallbackResult {
    const SHORT_CHARACTER_LIST: [&str; 4] = ["ReimuA ", "ReimuB ", "MarisaA", "MarisaB"];
    with_supervisor(|sup| {
        sup.viewport.x = 0;
        sup.viewport.y = 0;
        sup.viewport.width = GAME_WINDOW_WIDTH as u32;
        sup.viewport.height = GAME_WINDOW_HEIGHT as u32;
        let vp = sup.viewport;
        if let Some(dev) = sup.d3d_device.as_deref_mut() {
            dev.set_viewport(&vp);
        }
    });
    anm_manager().copy_surface_to_back_buffer(0, 0, 0, 0, 0);
    for vm in result.vms.iter_mut() {
        let pos = vm.pos;
        let offset = vm.offset;
        vm.pos = pos + offset;
        anm_manager().draw_2d(vm);
        vm.pos = pos;
    }
    let vm_pos = result.vms[14].pos;
    if vm_pos.x < 640.0 {
        if result.last_result_screen_state != ResultScreenState::Spellcards as i32 {
            let mut pos = vm_pos;
            result.text_line_vms[0].pos = pos;
            anm_manager().draw_2d(&mut result.text_line_vms[0]);
            pos.x += 320.0;
            result.text_line_vms[1].pos = pos;
            anm_manager().draw_2d(&mut result.text_line_vms[1]);
            pos.x -= 320.0;
            pos.y += 36.0;
            let shot_a = shottype_id(result.character, 0) as usize;
            let shot_b = shottype_id(result.character, 1) as usize;
            let pairs: Vec<(Hscr, Hscr)> = with_storage(|store| {
                let list_a = &store.screen_scores[result.difficulty as usize][shot_a];
                let list_b = &store.screen_scores[result.difficulty as usize][shot_b];
                list_a
                    .iter()
                    .zip(list_b.iter())
                    .take(HSCR_NUM_SCORES_SLOTS)
                    .map(|(a, b)| (*a.resolve(&result.hscr), *b.resolve(&result.hscr)))
                    .collect()
            });
            let shot_type = with_game_manager(|gm| gm.shot_type);
            for (i, (score_a, score_b)) in pairs.iter().enumerate() {
                if result.state == ResultScreenState::WritingHighscoreName as i32 {
                    if shot_type == 0 {
                        if score_a.base.flag_9 != 0 {
                            ascii_manager().set_color(COLOR_BARELY_BLUE);
                            let mut name = [b' '; 9];
                            name[8] = 0;
                            name[result.name_cursor()] = b'_';
                            ascii_manager().add_format_text(
                                &pos,
                                "   %8s",
                                &[FormatArg::Str(name[..8].to_vec())],
                            );
                        } else {
                            ascii_manager()
                                .set_color(color_set_alpha(COLOR_PASTEL_YELLOW, 0x80));
                        }
                    } else {
                        ascii_manager().set_color(0x80ffc0c0);
                    }
                } else {
                    ascii_manager().set_color(0xffffc0c0);
                }
                ascii_manager().add_format_text(&pos, "%2d", &[FormatArg::Int(i as i32 + 1)]);
                pos.x += 36.0;
                if score_a.stage <= 6 {
                    ascii_manager().add_format_text(
                        &pos,
                        "%8s %9d(%d)",
                        &[
                            FormatArg::Str(shims::c_char_bytes(&score_a.name)),
                            FormatArg::Uint(score_a.score),
                            FormatArg::Int(score_a.stage as i32),
                        ],
                    );
                } else if score_a.stage == 7 {
                    ascii_manager().add_format_text(
                        &pos,
                        "%8s %9d(1)",
                        &[
                            FormatArg::Str(shims::c_char_bytes(&score_a.name)),
                            FormatArg::Uint(score_a.score),
                        ],
                    );
                } else {
                    ascii_manager().add_format_text(
                        &pos,
                        "%8s %9d(C)",
                        &[
                            FormatArg::Str(shims::c_char_bytes(&score_a.name)),
                            FormatArg::Uint(score_a.score),
                        ],
                    );
                }
                pos.x += 300.0;
                if result.state == ResultScreenState::WritingHighscoreName as i32 {
                    if shot_type == 1 {
                        if score_b.base.flag_9 != 0 {
                            ascii_manager().set_color(COLOR_BARELY_RED);
                            let mut name = [b' '; 9];
                            name[8] = 0;
                            name[result.name_cursor()] = b'_';
                            ascii_manager().add_format_text(
                                &pos,
                                "%8s",
                                &[FormatArg::Str(name[..8].to_vec())],
                            );
                        } else {
                            ascii_manager().set_color(color_set_alpha(COLOR_PASTEL_BLUE, 0xc0));
                        }
                    } else {
                        ascii_manager().set_color(color_set_alpha(COLOR_PASTEL_BLUE, 0x80));
                    }
                } else {
                    ascii_manager().set_color(COLOR_PASTEL_BLUE);
                }
                if score_b.stage <= 6 {
                    ascii_manager().add_format_text(
                        &pos,
                        "%8s %9d(%d)",
                        &[
                            FormatArg::Str(shims::c_char_bytes(&score_b.name)),
                            FormatArg::Uint(score_b.score),
                            FormatArg::Int(score_b.stage as i32),
                        ],
                    );
                } else if score_b.stage == 7 {
                    ascii_manager().add_format_text(
                        &pos,
                        "%8s %9d(1)",
                        &[
                            FormatArg::Str(shims::c_char_bytes(&score_b.name)),
                            FormatArg::Uint(score_b.score),
                        ],
                    );
                } else {
                    ascii_manager().add_format_text(
                        &pos,
                        "%8s %9d(C)",
                        &[
                            FormatArg::Str(shims::c_char_bytes(&score_b.name)),
                            FormatArg::Uint(score_b.score),
                        ],
                    );
                }
                pos.x -= 336.0;
                pos.y += 18.0;
            }
        } else {
            let mut pos = vm_pos;
            pos.y += 16.0;
            let page_stats: Vec<(usize, u16, u16)> = with_game_manager(|gm| {
                let mut out = Vec::with_capacity(SPELLS_PER_PAGE);
                let page_start = (result.spell_page_num.max(0) as usize)
                    .saturating_mul(SPELLS_PER_PAGE);
                for i in 0..SPELLS_PER_PAGE {
                    let spellcard_id = page_start.saturating_add(i);
                    if spellcard_id >= CATK_COUNT {
                        break;
                    }
                    out.push((
                        spellcard_id,
                        gm.catk[spellcard_id].attempts,
                        gm.catk[spellcard_id].captures,
                    ));
                }
                out
            });
            for (i, (spellcard_id, attempts, captures)) in page_stats.into_iter().enumerate() {
                result.text_line_vms[i].pos = pos;
                if attempts == 0 {
                    ascii_manager().set_color(color_set_alpha(COLOR_PASTEL_BLUE, 0x80));
                } else if captures == 0 {
                    ascii_manager().set_color(COLOR_DIRTY_PALE_RED);
                } else {
                    ascii_manager().set_color(COLOR_BARELY_BLUE - i as u32 * 0x080800);
                }
                ascii_manager().add_format_text(
                    &pos,
                    "No.%.2d",
                    &[FormatArg::Int(spellcard_id as i32 + 1)],
                );
                result.text_line_vms[i].pos.x += 96.0;
                anm_manager().draw_2d(&mut result.text_line_vms[i]);
                pos.x += 368.0;
                ascii_manager().add_format_text(
                    &pos,
                    "%3d/%3d",
                    &[
                        FormatArg::Int(captures as i32),
                        FormatArg::Int(attempts as i32),
                    ],
                );
                pos.x -= 368.0;
                pos.y += 30.0;
            }
        }
    }
    if result.state == ResultScreenState::WritingHighscoreName as i32
        || result.state == ResultScreenState::WritingReplayName as i32
    {
        let mut pos = D3DXVECTOR3::new(160.0, 356.0, 0.0);
        for row in 0..RESULT_KEYBOARD_ROWS {
            for column in 0..RESULT_KEYBOARD_COLUMNS {
                let mut char_x = 0.0f32;
                let mut char_y = 0.0f32;
                if result.keyboard_cursor == (row * RESULT_KEYBOARD_COLUMNS + column) as i32 {
                    ascii_manager().set_color(COLOR_PASTEL_YELLOW);
                    if result.state_timer % 64 < 32 {
                        char_y = 1.2 + 0.8 * (result.state_timer % 32) as f32 / 32.0;
                    } else {
                        char_y = 2.0 - 0.8 * (result.state_timer % 32) as f32 / 32.0;
                    }
                    ascii_manager().set_scale(char_y, char_y);
                    char_y = -(char_y - 1.0) * 8.0;
                    char_x = char_y;
                } else {
                    ascii_manager().set_color(color_set_alpha(COLOR_LIGHT_GREY, 0x60));
                    ascii_manager().set_scale(1.0, 1.0);
                }
                let mut str_pos = pos;
                str_pos.x += char_y;
                str_pos.y += char_x;
                let mut character = [RESULT_KEYBOARD[row * RESULT_KEYBOARD_COLUMNS + column], 0];
                if row == 5 && column == 14 {
                    character[0] = 128;
                } else if row == 5 && column == 15 {
                    character[0] = 129;
                }
                ascii_manager().add_string(&str_pos, &character);
                pos.x += 20.0;
            }
            pos.x -= (RESULT_KEYBOARD_COLUMNS as f32) * 20.0;
            pos.y += 18.0;
        }
    }
    ascii_manager().set_scale(1.0, 1.0);
    if result.state >= ResultScreenState::SaveReplayQuestion as i32
        && result.state <= ResultScreenState::OverwriteReplayFile as i32
    {
        for vm in result.vms.iter_mut().skip(15).take(6) {
            anm_manager().draw_2d(vm);
        }
        let mut pos = result.vms[21].pos;
        ascii_manager().add_format_text(&pos, "No.   Name     Date     Player Score", &[]);
        let replay_name = result.replay_name;
        let default_replay = result.default_replay;
        let replay_number = result.replay_number;
        let writing = result.state == ResultScreenState::WritingReplayName as i32;
        let current_shottype = with_game_manager(|gm| gm.current_shottype() as usize);
        for i in 0..NORMAL_REPLAY_COUNT {
            pos = result.vms[22 + i].pos;
            if i as i32 == replay_number {
                ascii_manager().set_color(COLOR_LIGHT_RED);
            } else {
                ascii_manager().set_color(COLOR_GREY);
            }
            if writing {
                ascii_manager().add_format_text(
                    &pos,
                    "No.%.2d %8s %8s %7s %9d",
                    &[
                        FormatArg::Int(i as i32 + 1),
                        FormatArg::Str(shims::c_char_bytes(&replay_name)),
                        FormatArg::Str(shims::c_char_bytes(&default_replay.date)),
                        FormatArg::Str(SHORT_CHARACTER_LIST[current_shottype].as_bytes().to_vec()),
                        FormatArg::Int(default_replay.score),
                    ],
                );
                ascii_manager().set_color(COLOR_BARELY_BLUE);
                let mut name = [b' '; 9];
                name[8] = 0;
                name[result.name_cursor()] = b'_';
                ascii_manager().add_format_text(
                    &pos,
                    "      %8s",
                    &[FormatArg::Str(name[..8].to_vec())],
                );
            } else if result.replays[i].magic[..4] != REPLAY_MAGIC.map(|b| b as c_char)
                || result.replays[i].version != shims::REPLAY_VERSION
            {
                ascii_manager().add_format_text(
                    &pos,
                    "No.%.2d -------- --/--/-- -------         0",
                    &[FormatArg::Int(i as i32 + 1)],
                );
            } else {
                ascii_manager().add_format_text(
                    &pos,
                    "No.%.2d %8s %8s %7s %9d",
                    &[
                        FormatArg::Int(i as i32 + 1),
                        FormatArg::Str(shims::c_char_bytes(&result.replays[i].name)),
                        FormatArg::Str(shims::c_char_bytes(&result.replays[i].date)),
                        FormatArg::Str(
                            SHORT_CHARACTER_LIST
                                [usize::from(result.replays[i].shottype_id).min(SHORT_CHARACTER_LIST.len() - 1)]
                                .as_bytes()
                                .to_vec(),
                        ),
                        FormatArg::Int(result.replays[i].score),
                    ],
                );
            }
        }
    }
    ascii_manager().set_color(COLOR_WHITE);
    result.DrawStatistics();
    ChainCallbackResult::Continue
}

fn AddedCallback(result: &mut ResultScreen) -> ZunResult {
    if result.state != ResultScreenState::Exit as i32 {
        let anm = anm_manager();
        if anm.load_surface(0, "data/result/result.jpg") != ZunResult::ZunSuccess {
            return ZunResult::ZunError;
        }
        if anm.load_anm(
            AnmFileIdx::AnmFileResult00 as i32,
            "data/result00.anm",
            crate::game::ANM_OFFSET_RESULT00,
        ) != ZunResult::ZunSuccess
        {
            return ZunResult::ZunError;
        }
        if anm.load_anm(
            AnmFileIdx::AnmFileResult01 as i32,
            "data/result01.anm",
            crate::game::ANM_OFFSET_RESULT01,
        ) != ZunResult::ZunSuccess
        {
            return ZunResult::ZunError;
        }
        if anm.load_anm(
            AnmFileIdx::AnmFileResult02 as i32,
            "data/result02.anm",
            crate::game::ANM_OFFSET_RESULT02,
        ) != ZunResult::ZunSuccess
        {
            return ZunResult::ZunError;
        }
        if anm.load_anm(
            AnmFileIdx::AnmFileResult03 as i32,
            "data/result03.anm",
            crate::game::ANM_OFFSET_RESULT03,
        ) != ZunResult::ZunSuccess
        {
            return ZunResult::ZunError;
        }
        for (i, vm) in result.vms.iter_mut().enumerate() {
            vm.pos = D3DXVECTOR3::new(0.0, 0.0, 0.0);
            vm.offset = D3DXVECTOR3::new(0.0, 0.0, 0.0);
            anm.set_script(vm, crate::game::ANM_SCRIPT_RESULT00_START + i as i32);
        }
        for (i, vm) in result.text_line_vms.iter_mut().enumerate() {
            anm.set_new_sprite(
                vm,
                shims::ANM_SCRIPT_TEXT_RESULTSCREEN_CHARACTER_NAME + i as i32,
            );
            vm.pos = D3DXVECTOR3::new(0.0, 0.0, 0.0);
            vm.base
                .flags
                .set_anchor(crate::game::AnmVmAnchor::AnmVmAnchorTopLeft);
            vm.font_width = RESULT_FONT_SIZE;
            vm.font_height = RESULT_FONT_SIZE;
        }
    }
    for difficulty in 0..HSCR_NUM_DIFFICULTIES {
        for shottype in 0..4 {
            for slot in 0..HSCR_NUM_SCORES_SLOTS {
                let score = &mut result.default_score[difficulty][shottype][slot];
                score.score = (1_000_000 - slot * 100_000) as u32;
                score.base.magic = DEFAULT_MAGIC;
                score.difficulty = difficulty as u8;
                score.base.version = TH6K_VERSION;
                score.base.unk_len = size_of::<Hscr>() as u16;
                score.base.length = size_of::<Hscr>() as u16;
                score.stage = 1;
                score.base.flag_9 = 0;
                score.set_name(DEFAULT_HIGH_SCORE_NAME);
                let copy = *score;
                result.AddScore(copy, difficulty as i32, shottype as i32);
            }
        }
    }
    result.saved_cursor_scores = 0;
    let score_dat = LoadScoreDat("score.dat");
    for difficulty in 0..HSCR_NUM_DIFFICULTIES {
        for shottype in 0..4 {
            LoadHighScores(
                &score_dat,
                Some((difficulty, shottype)),
                shottype as u32,
                difficulty as u32,
            );
        }
    }
    if result.state != ResultScreenState::WritingHighscoreName as i32
        && result.state != ResultScreenState::Exit as i32
    {
        with_game_manager(|gm| {
            LoadSpellCards(&score_dat, &mut gm.catk);
            LoadClears(&score_dat, &mut gm.clrd);
            LoadPracticeScores(&score_dat, &mut gm.pscr);
        });
    }
    result.score_dat = Some(score_dat);
    if result.state == ResultScreenState::Exit as i32 {
        with_game_manager(|gm| {
            let current = gm.current_shottype();
            let stage = (gm.current_stage - 1).clamp(0, PSCR_NUM_STAGES as i32 - 1) as usize;
            let score = gm.pscr[current as usize][stage][gm.difficulty as usize].score;
            // C++ compares `i32` against `u32`, promoting the signed score to
            // unsigned before the comparison.
            if (score as u32) < gm.score {
                gm.pscr[current as usize][stage][gm.difficulty as usize].score =
                    gm.score as i32;
            }
        });
    }
    result.unk_39a0.sprite_id = NO_SPRITE as i16;
    ZunResult::ZunSuccess
}

fn DeletedCallback(result: &mut ResultScreen) -> ZunResult {
    if result.score_dat.is_some() {
        SaveScoreDat(result);
        ReleaseScoreDat(result.score_dat.take());
    }
    for difficulty in 0..HSCR_NUM_DIFFICULTIES {
        for shottype in 0..4 {
            result.ReleaseScores(difficulty as i32, shottype);
        }
    }
    let anm = anm_manager();
    anm.unload_anm(AnmFileIdx::AnmFileResult00 as i32);
    anm.unload_anm(AnmFileIdx::AnmFileResult01 as i32);
    anm.unload_anm(AnmFileIdx::AnmFileResult02 as i32);
    anm.unload_anm(AnmFileIdx::AnmFileResult03 as i32);
    anm.unload_surface(0);
    func_chain().cut(result.draw_chain);
    result.draw_chain = ptr::null_mut();
    ZunResult::ZunSuccess
}

thread_local! {
    static RESULT_SCREEN_STATE: std::cell::RefCell<Option<Box<ResultScreen>>> =
        const { std::cell::RefCell::new(None) };
}

fn with_result_screen<R>(f: impl FnOnce(&mut ResultScreen) -> R) -> R {
    RESULT_SCREEN_STATE.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let screen = borrow.as_deref_mut().expect("ResultScreen not initialized");
        f(screen)
    })
}

extern "C" fn on_update_cb(_arg: *mut c_void) -> ChainCallbackResult {
    with_result_screen(OnUpdate)
}
extern "C" fn on_draw_cb(_arg: *mut c_void) -> ChainCallbackResult {
    with_result_screen(OnDraw)
}
extern "C" fn added_cb(_arg: *mut c_void) -> ZunResult {
    with_result_screen(AddedCallback)
}
extern "C" fn deleted_cb(_arg: *mut c_void) -> ZunResult {
    let result = with_result_screen(DeletedCallback);
    RESULT_SCREEN_STATE.with(|cell| {
        let _ = cell.borrow_mut().take();
    });
    result
}

/// `int ResultScreen::RegisterChain(int unk)`
impl ResultScreen {
    pub fn RegisterChain(unk: BOOL) -> ZunResult {
        shims::clear_replay_stage_cache();
        let mut screen = Box::new(ResultScreen::new());
        crate::debug_print!("counat = {}", with_game_manager(|gm| gm.gameplay_ticks));
        let calc_chain = func_chain().create_elem_with(
            on_update_cb,
            ptr::null_mut(),
            Some(added_cb),
            Some(deleted_cb),
        );
        screen.calc_chain = calc_chain;
        if unk != FALSE {
            if with_game_manager(|gm| gm.is_in_practice_mode) == 0 {
                screen.state = ResultScreenState::WritingHighscoreName as i32;
            } else {
                screen.state = ResultScreenState::Exit as i32;
            }
        }
        RESULT_SCREEN_STATE.with(|cell| {
            *cell.borrow_mut() = Some(screen);
        });
        if func_chain().add_to_calc_chain(calc_chain, TH_CHAIN_PRIO_CALC_RESULTSCREEN)
            != ZunResult::ZunSuccess
        {
            RESULT_SCREEN_STATE.with(|cell| {
                let _ = cell.borrow_mut().take();
            });
            return ZunResult::ZunError;
        }
        let draw_chain = func_chain().create_elem(on_draw_cb);
        with_result_screen(|s| {
            s.draw_chain = draw_chain;
        });
        let _ = func_chain().add_to_draw_chain(draw_chain, TH_CHAIN_PRIO_DRAW_RESULTSCREEN);
        ZunResult::ZunSuccess
    }
}

/// Gensokyo-era free-function names kept as compatibility aliases.
pub fn open_score(path: &str) -> Box<ScoreDat> {
    LoadScoreDat(path)
}

pub fn release_score_dat(score_dat: Option<Box<ScoreDat>>) {
    ReleaseScoreDat(score_dat);
}

pub fn get_high_score(
    score_dat: &ScoreDat,
    target: Option<(usize, usize)>,
    shottype_id: u32,
    difficulty: u32,
) -> u32 {
    LoadHighScores(score_dat, target, shottype_id, difficulty)
}

pub fn parse_catk(score_dat: &ScoreDat, out: &mut [Catk]) -> ZunResult {
    LoadSpellCards(score_dat, out)
}

pub fn parse_clrd(score_dat: &ScoreDat, out: &mut [Clrd]) -> ZunResult {
    LoadClears(score_dat, out)
}

pub fn parse_pscr(
    score_dat: &ScoreDat,
    out: &mut [[[Pscr; PSCR_NUM_DIFFICULTIES]; PSCR_NUM_STAGES]; 4],
) -> ZunResult {
    LoadPracticeScores(score_dat, out)
}

pub fn write_score(result: &ResultScreen) {
    SaveScoreDat(result);
}

pub fn result_screen_register_chain(unk: BOOL) -> ZunResult {
    ResultScreen::RegisterChain(unk)
}

#[cfg(test)]
mod tests {
    use std::mem::offset_of;

    use super::*;

    #[test]
    fn enum_discriminants() {
        assert_eq!(ResultScreenState::Init as i32, 0);
        assert_eq!(ResultScreenState::BestScoresEasy as i32, 3);
        assert_eq!(ResultScreenState::Spellcards as i32, 8);
        assert_eq!(ResultScreenState::StatsScreen as i32, 15);
        assert_eq!(ResultScreenState::Exit as i32, 17);
        assert_eq!(ResultScreenMainMenuCursor::Normal as i32, 1);
        assert_eq!(ResultScreenMainMenuCursor::Exit as i32, 6);
        assert_eq!(
            ResultScreenState::try_from_i32(17),
            Some(ResultScreenState::Exit)
        );
        assert_eq!(ResultScreenState::try_from_i32(18), None);
        assert_eq!(
            ResultScreenMainMenuCursor::try_from_i32(5),
            Some(ResultScreenMainMenuCursor::Spellcards)
        );
    }

    #[test]
    fn magics_and_page_count() {
        assert_eq!(fourcc(b"RCSH"), 0x5243_5348);
        assert_eq!(HSCR_MAGIC, HSCR_NAME_MAGIC);
        assert_eq!(DEFAULT_MAGIC, 0x5359_4d44);
        assert_eq!(TH6K_MAGIC.to_le_bytes(), *b"TH6K");
        assert_eq!(HSCR_MAGIC.to_le_bytes(), *b"HSCR");
        assert_eq!(CLRD_MAGIC.to_le_bytes(), *b"CLRD");
        assert_eq!(PSCR_MAGIC.to_le_bytes(), *b"PSCR");
        assert_eq!(CATK_MAGIC.to_le_bytes(), *b"CATK");
        assert_eq!(TOTAL_SPELL_PAGES, 7);
    }

    #[test]
    fn name_cursor_is_clamped() {
        let mut result = ResultScreen::new();
        assert_eq!(result.cursor, ResultScreenMainMenuCursor::Normal as i32);
        assert_eq!(result.name_cursor(), 1);
        result.cursor = 99;
        assert_eq!(result.name_cursor(), 7);
        result.cursor = -3;
        assert_eq!(result.name_cursor(), 0);
    }

    #[test]
    fn field_order() {
        assert_eq!(offset_of!(Th6k, magic), 0);
        assert!(offset_of!(Th6k, version) < offset_of!(Th6k, alignment_padding));
        assert_eq!(offset_of!(Catk, base), 0);
        assert!(offset_of!(Catk, idx) < offset_of!(Catk, recent_shot_types));
        assert!(offset_of!(Catk, recent_shot_types) < offset_of!(Catk, name));
        assert!(offset_of!(Catk, name) < offset_of!(Catk, attempts));
        assert!(offset_of!(Clrd, stages_cleared) < offset_of!(Clrd, shottype_id));
        assert!(offset_of!(Pscr, score) < offset_of!(Pscr, shottype_id));
        assert!(offset_of!(Hscr, score) < offset_of!(Hscr, shottype_id));
        assert!(offset_of!(Hscr, stage) < offset_of!(Hscr, name));
        assert_eq!(offset_of!(ScoreListNode, prev), 0);
        assert!(offset_of!(ScoreListNode, next) < offset_of!(ScoreListNode, data));
        assert_eq!(offset_of!(ScoreDat, xorseed), 0);
        assert!(offset_of!(ScoreDat, data_offset) < offset_of!(ScoreDat, scores));
        assert!(offset_of!(ScoreDat, scores) < offset_of!(ScoreDat, file_len));
        assert_eq!(offset_of!(ResultScreen, score_dat), 0);
        assert!(offset_of!(ResultScreen, vms) < offset_of!(ResultScreen, text_line_vms));
        assert!(offset_of!(ResultScreen, text_line_vms) < offset_of!(ResultScreen, unk_39a0));
        assert!(offset_of!(ResultScreen, unk_39a0) < offset_of!(ResultScreen, scores));
        assert!(offset_of!(ResultScreen, scores) < offset_of!(ResultScreen, default_score));
        assert!(offset_of!(ResultScreen, default_score) < offset_of!(ResultScreen, hscr));
        assert!(offset_of!(ResultScreen, hscr) < offset_of!(ResultScreen, file_header));
        assert!(offset_of!(ResultScreen, file_header) < offset_of!(ResultScreen, calc_chain));
        assert!(offset_of!(ResultScreen, replays) < offset_of!(ResultScreen, default_replay));
    }

    #[cfg(target_pointer_width = "32")]
    #[test]
    fn original_sizes() {
        assert_eq!(size_of::<Th6k>(), 0xc);
        assert_eq!(size_of::<Catk>(), 0x40);
        assert_eq!(size_of::<Clrd>(), 0x18);
        assert_eq!(size_of::<Pscr>(), 0x14);
        assert_eq!(size_of::<Hscr>(), 0x1c);
        assert_eq!(size_of::<ScoreListNode>(), 0xc);
        assert_eq!(size_of::<ScoreDat>(), 0x14);
        assert_eq!(size_of::<ResultScreen>(), 0x56b0);
    }

    #[test]
    fn new_result_screen_starts_with_empty_score_lists() {
        with_storage(|store| {
            store.screen_scores[0][0].push(ScoreEntry::Stored(Hscr::new()));
        });
        let _result = ResultScreen::new();
        with_storage(|store| {
            assert!(store.screen_scores.iter().all(|diff| {
                diff.iter().all(Vec::is_empty)
            }));
        });
    }

    #[test]
    fn score_dat_header_size_is_32bit_on_disk_layout() {
        assert_eq!(SCORE_DAT_HEADER_SIZE, 0x14);
    }

    #[test]
    fn rating_constants() {
        // Guards the 1.02h values used by `DrawFinalStats`.
        assert_eq!(crate::core::ramp_up(255.0, 30.0, 60.0), 127.5);
        assert_eq!(HSCR_NUM_DIFFICULTIES, 5);
        assert_eq!(PSCR_NUM_STAGES, 6);
    }

    fn hscr_record(magic: u32, score: u32, shot: u8, diff: u8, stage: u8) -> Vec<u8> {
        let mut rec = vec![0u8; size_of::<Hscr>()];
        rec[0..4].copy_from_slice(&magic.to_le_bytes());
        rec[4..6].copy_from_slice(&(size_of::<Hscr>() as u16).to_le_bytes());
        rec[6..8].copy_from_slice(&(size_of::<Hscr>() as u16).to_le_bytes());
        rec[8] = TH6K_VERSION;
        rec[12..16].copy_from_slice(&score.to_le_bytes());
        rec[16] = shot;
        rec[17] = diff;
        rec[18] = stage;
        rec
    }

    #[test]
    fn get_high_score_filters_by_shottype_and_difficulty() {
        let mut plain = vec![0u8; SCORE_DAT_HEADER_SIZE as usize];
        plain[0] = 0x12;
        plain[1] = 0x34;
        let mut file_header = vec![0u8; size_of::<Th6k>()];
        file_header[0..4].copy_from_slice(&TH6K_MAGIC.to_le_bytes());
        file_header[4..6].copy_from_slice(&(size_of::<Th6k>() as u16).to_le_bytes());
        file_header[8] = TH6K_VERSION;
        plain.extend_from_slice(&file_header);
        plain.extend_from_slice(&hscr_record(HSCR_MAGIC, 1_500_000, 0, 1, 1));
        plain.extend_from_slice(&hscr_record(HSCR_MAGIC, 900_000, 0, 1, 2));
        plain.extend_from_slice(&hscr_record(HSCR_MAGIC, 950_000, 0, 2, 1));

        let score_dat = ScoreDat {
            xorseed: [0x12, 0x34],
            csum: 0,
            unk_8: 0,
            unk_9: 0,
            alignment_padding: [0],
            data_offset: SCORE_DAT_HEADER_SIZE,
            scores: 0,
            file_len: plain.len() as u32,
        };
        with_storage(|store| {
            store.bytes = plain;
            store.dat_scores.clear();
            for diff in &mut store.screen_scores {
                for list in diff {
                    list.clear();
                }
            }
        });

        assert_eq!(LoadHighScores(&score_dat, None, 0, 1), 1_500_000);
        assert_eq!(LoadHighScores(&score_dat, None, 1, 1), 1_000_000);

        // Same filter again, but populated into the UI score list for
        // Normal/Reimu-A (difficulty 1, shottype 0).
        let _ = LoadHighScores(&score_dat, Some((1, 0)), 0, 1);
        with_storage(|store| {
            let list = &store.screen_scores[1][0];
            assert_eq!(list.len(), 2);
            let active = Hscr::new();
            assert_eq!(list[0].resolve(&active).score, 1_500_000);
            assert_eq!(list[1].resolve(&active).score, 900_000);
        });
    }

    fn decrypt_score_file(encrypted: &[u8]) -> Vec<u8> {
        let mut buf = encrypted.to_vec();
        let mut xor_value = 0u8;
        for i in 0..buf.len().saturating_sub(2) {
            xor_value = xor_value.wrapping_add(buf[i + 1]);
            xor_value = (xor_value & 0xe0) >> 5 | (xor_value & 0x1f) << 3;
            buf[i + 2] ^= xor_value;
        }
        buf
    }

    #[test]
    fn parse_pscr_matches_cpp_flat_boundary_indexing() {
        fn pscr_record(score: i32, shot: u8, difficulty: u8, stage: u8) -> Vec<u8> {
            let mut rec = vec![0u8; size_of::<Pscr>()];
            rec[0..4].copy_from_slice(&PSCR_MAGIC.to_le_bytes());
            rec[4..6].copy_from_slice(&(size_of::<Pscr>() as u16).to_le_bytes());
            rec[6..8].copy_from_slice(&(size_of::<Pscr>() as u16).to_le_bytes());
            rec[8] = TH6K_VERSION;
            rec[12..16].copy_from_slice(&score.to_le_bytes());
            rec[16] = shot;
            rec[17] = difficulty;
            rec[18] = stage;
            rec
        }

        let mut bytes = Vec::new();
        // Difficulty 4 is allowed by C++ and lands in the next stage's
        // difficulty 0 slot through pointer arithmetic.
        bytes.extend_from_slice(&pscr_record(111, 0, PSCR_NUM_DIFFICULTIES as u8, 0));
        // Stage 6 is allowed and lands in the next shottype's first slot.
        bytes.extend_from_slice(&pscr_record(222, 0, 0, PSCR_NUM_STAGES as u8));
        // Out-of-range difficulty aborts parsing, as in C++.
        bytes.extend_from_slice(&pscr_record(333, 2, PSCR_NUM_DIFFICULTIES as u8 + 1, 0));
        bytes.extend_from_slice(&pscr_record(444, 3, 3, 5));

        let score_dat = ScoreDat {
            xorseed: [0; 2],
            csum: 0,
            unk_8: 0,
            unk_9: 0,
            alignment_padding: [0],
            data_offset: 0,
            scores: 0,
            file_len: bytes.len() as u32,
        };
        with_storage(|store| {
            store.bytes = bytes;
        });
        let mut out =
            [[[Pscr::new(); PSCR_NUM_DIFFICULTIES]; PSCR_NUM_STAGES]; 4];
        assert_eq!(LoadPracticeScores(&score_dat, &mut out), ZunResult::ZunSuccess);
        assert_eq!(out[0][1][0].score, 111);
        assert_eq!(out[0][1][0].difficulty, PSCR_NUM_DIFFICULTIES as u8);
        assert_eq!(out[1][0][0].score, 222);
        assert_eq!(out[1][0][0].stage, PSCR_NUM_STAGES as u8);
        assert_eq!(out[3][5][3].score, 0);
        assert_eq!(out[3][5][3].base.magic, PSCR_MAGIC);
    }

    #[test]
    fn write_score_layout_and_pscr_order_match_cpp() {
        crate::core::init_rng(0x1234);
        let mut reference_rng = crate::core::Rng::new(0x1234);
        let expected_xorseed1 = reference_rng.get_random_u16_in_range(0x100) as u8;
        let expected_unk9 = reference_rng.get_random_u16_in_range(0x100) as u8;

        let mut result = ResultScreen::new();
        result.score_dat = Some(Box::new(ScoreDat {
            xorseed: [0xaa, 0xbb],
            csum: 0,
            unk_8: 0,
            unk_9: 0x77,
            alignment_padding: [0],
            data_offset: SCORE_DAT_HEADER_SIZE,
            scores: 0,
            file_len: 0,
        }));
        with_storage(|store| {
            store.bytes.clear();
            for diff in &mut store.screen_scores {
                for list in diff {
                    list.clear();
                }
            }
        });
        with_game_manager(|gm| {
            for catk in &mut gm.catk {
                catk.base.magic = 0;
            }
            for shot in &mut gm.pscr {
                for stage in shot {
                    for pscr in stage {
                        pscr.score = 0;
                    }
                }
            }
            gm.pscr[0][0][1].base.magic = PSCR_MAGIC;
            gm.pscr[0][0][1].score = 111;
            gm.pscr[0][0][1].shottype_id = 0;
            gm.pscr[0][0][1].difficulty = 1;
            gm.pscr[0][0][1].stage = 0;
            gm.pscr[1][0][0].base.magic = PSCR_MAGIC;
            gm.pscr[1][0][0].score = 222;
            gm.pscr[1][0][0].shottype_id = 1;
            gm.pscr[1][0][0].difficulty = 0;
            gm.pscr[1][0][0].stage = 0;
        });

        let file = build_score_file(&result).unwrap_or_default();
        assert_eq!(file.len(), 20 + 12 + 4 * 24 + 2 * 20);
        assert_eq!(file[0], 0xaa);
        assert_eq!(file[1], expected_xorseed1);

        let plain = decrypt_score_file(&file);
        assert_eq!(plain[6], expected_unk9);
        assert_eq!(plain[7], 0, "byte 7 is alignment padding, not unk_9");
        assert_eq!(&plain[4..6], &0x10u16.to_le_bytes());
        let mut checksum = 0u16;
        for &byte in &plain[4..] {
            checksum = checksum.wrapping_add(u16::from(byte));
        }
        assert_eq!(&plain[2..4], &checksum.to_le_bytes());
        assert_eq!(read_u32(&plain, 8), size_of::<Pscr>() as u32);
        assert_eq!(read_u32(&plain, 16), plain.len() as u32);
        assert_eq!(&plain[20..24], b"TH6K");
        assert_eq!(&plain[32..36], b"CLRD");

        // Memory order is pscr[shottype][stage][difficulty].
        let first = 32 + 4 * 24;
        assert_eq!(&plain[first..first + 4], b"PSCR");
        assert_eq!(read_u32(&plain, first + 12), 111);
        assert_eq!(plain[first + 16], 0);
        assert_eq!(plain[first + 17], 1);
        let second = first + 20;
        assert_eq!(read_u32(&plain, second + 12), 222);
        assert_eq!(plain[second + 16], 1);
        assert_eq!(plain[second + 17], 0);
    }
}
