//! `ReplayManager.hpp` + `ReplayManager.cpp` (1.02h).
//!
//! The original works with raw pointers into a large preallocated stage-input
//! buffer. This port keeps the same layout and checksum/obfuscation arithmetic,
//! but bounds every byte slice to the allocation it came from.

#![allow(non_snake_case)]

use crate::compat::c_void;
use crate::core::{
    button, chain_priorities::*, func_chain, set_count_frames_inputs_were_held, set_frame_input,
    shottype_id, ChainCallbackResult, ChainElem, ZunResult,
};
use crate::game::{ReplayData, ReplayInputData, ReplayStageData};
use crate::replay::file_format::{
    replay_checksum, replay_obfuscate, ReplayFileHeader, OFF_CHECKSUM, OFF_KEY, REPLAY_HEADER_SIZE,
    REPLAY_MAGIC, STAGE_COUNT,
};
use crate::replay::shims::*;
use std::cell::RefCell;
use std::ffi::c_char;
use std::io::Write;

pub const STAGE_REPLAY_BUFFER_SIZE: usize = 0x69780;

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplayMode {
    Recording = 0,
    Playback = 1,
}

#[repr(C)]
pub struct ReplayManager {
    pub frame_num: i32,
    pub replay_data: *mut ReplayData,
    pub replay_mode: i32,
    pub replay_path: *const c_char,
    /// `unreferenced_fields(0x34)` in C++.
    pub unreferenced: [u8; 0x34],
    pub unk44: u16,
    /// `alignment_padding(0x2)`.
    pub padding: [u8; 2],
    pub replay_inputs: *mut ReplayInputData,
    pub replay_input_stage_bookmarks: [*mut ReplayInputData; STAGE_COUNT],
    pub calc_chain: *mut ChainElem,
    pub draw_chain: *mut ChainElem,
    pub calc_chain_playback_skip_dialog: *mut ChainElem,
    /// Raw file image backing the stage pointers during playback. Not part of
    /// the original layout: on a 64-bit host the in-memory `ReplayData` header
    /// is larger than the 0x50-byte on-disk one, so the stage records must
    /// live in a separate allocation.
    pub replay_file_image: *mut u8,
    pub replay_file_image_len: usize,
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<ReplayManager>() == 0x74);

impl ReplayManager {
    #[must_use]
    pub const fn GetMode(&self) -> i32 {
        self.replay_mode
    }
}

struct ReplayState {
    manager: ReplayManager,
    replay_path: String,
    has_data: bool,
    header: ReplayFileHeader,
    stage_records: [Option<StageRecord>; STAGE_COUNT],
    playback_image: Vec<u8>,
    playback_stage_offsets: [usize; STAGE_COUNT],
    current_stage: usize,
    current_input_idx: usize,
}

#[derive(Clone)]
struct StageRecord {
    header: ReplayStageData,
    inputs: Vec<ReplayInputData>,
}

impl StageRecord {
    fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(
            ReplayStageData::HEADER_SIZE + self.inputs.len() * std::mem::size_of::<ReplayInputData>(),
        );
        out.extend_from_slice(&self.header.score.to_le_bytes());
        out.extend_from_slice(&self.header.random_seed.to_le_bytes());
        out.extend_from_slice(&self.header.point_items_collected.to_le_bytes());
        out.push(self.header.power);
        out.push(self.header.lives_remaining as u8);
        out.push(self.header.bombs_remaining as u8);
        out.push(self.header.rank);
        out.push(self.header.full_power_score_idx as u8);
        out.extend_from_slice(&self.header.alignment_padding);
        for input in &self.inputs {
            out.extend_from_slice(&input.frame_num.to_le_bytes());
            out.extend_from_slice(&input.input_key.to_le_bytes());
            out.extend_from_slice(&input.alignment_padding);
        }
        out
    }
}

fn read_stage_header(bytes: &[u8], off: usize) -> Option<ReplayStageData> {
    let b = bytes.get(off..off + ReplayStageData::HEADER_SIZE)?;
    Some(ReplayStageData {
        score: i32::from_le_bytes([b[0], b[1], b[2], b[3]]),
        random_seed: i16::from_le_bytes([b[4], b[5]]),
        point_items_collected: i16::from_le_bytes([b[6], b[7]]),
        power: b[8],
        lives_remaining: b[9] as i8,
        bombs_remaining: b[10] as i8,
        rank: b[11],
        full_power_score_idx: b[12] as i8,
        alignment_padding: [b[13], b[14], b[15]],
        replay_inputs: [],
    })
}

fn read_input_at(bytes: &[u8], stage_off: usize, idx: usize) -> Option<ReplayInputData> {
    let off = stage_off
        .checked_add(ReplayStageData::HEADER_SIZE)?
        .checked_add(idx.checked_mul(8)?)?;
    let b = bytes.get(off..off + 8)?;
    Some(ReplayInputData {
        frame_num: i32::from_le_bytes([b[0], b[1], b[2], b[3]]),
        input_key: u16::from_le_bytes([b[4], b[5]]),
        alignment_padding: [b[6], b[7]],
    })
}

thread_local! {
    static G_REPLAY_STATE: RefCell<Option<ReplayState>> = const { RefCell::new(None) };
}

/// The real game manager; the replay manager records/plays back its state.
fn with_game_manager<R>(
    f: impl FnOnce(&mut crate::gamemanager::GameManager) -> R,
) -> R {
    crate::gamemanager::with_game_manager(f)
}
/// The real supervisor; the replay manager reads its frame pacing for the
/// slowdown estimate.
fn with_supervisor<R>(f: impl FnOnce(&mut crate::system::supervisor::Supervisor) -> R) -> R {
    crate::system::supervisor::with_supervisor(f)
}

fn with_replay_state<R>(f: impl FnOnce(&mut ReplayState) -> R) -> Option<R> {
    G_REPLAY_STATE.with(|cell| cell.borrow_mut().as_mut().map(f))
}

fn new_replay_state(replay_mode: i32, replay_path: String) -> ReplayState {
    ReplayState {
        manager: ReplayManager {
            frame_num: 0,
            replay_data: std::ptr::null_mut(),
            replay_mode,
            replay_path: std::ptr::null(),
            unreferenced: [0; 0x34],
            unk44: 0,
            padding: [0; 2],
            replay_inputs: std::ptr::null_mut(),
            replay_input_stage_bookmarks: [std::ptr::null_mut(); STAGE_COUNT],
            calc_chain: std::ptr::null_mut(),
            draw_chain: std::ptr::null_mut(),
            calc_chain_playback_skip_dialog: std::ptr::null_mut(),
            replay_file_image: std::ptr::null_mut(),
            replay_file_image_len: 0,
        },
        replay_path,
        has_data: false,
        header: ReplayFileHeader::default(),
        stage_records: std::array::from_fn(|_| None),
        playback_image: Vec::new(),
        playback_stage_offsets: [0; STAGE_COUNT],
        current_stage: 0,
        current_input_idx: 0,
    }
}

/// `ValidateReplayData` — magic, de-obfuscation, checksum and version.
///
/// Operates on the fixed 0x50-byte on-disk layout, so validation is identical
/// on 32-bit and 64-bit hosts.
pub fn ValidateReplay(bytes: &mut [u8]) -> ZunResult {
    if bytes.len() < REPLAY_HEADER_SIZE {
        return ZunResult::ZunError;
    }
    if &bytes[0..4] != REPLAY_MAGIC {
        return ZunResult::ZunError;
    }

    let key = bytes[OFF_KEY];
    replay_obfuscate(bytes, key, true);

    let expected = replay_checksum(bytes) as i32;
    let stored = i32::from_le_bytes([
        bytes[OFF_CHECKSUM],
        bytes[OFF_CHECKSUM + 1],
        bytes[OFF_CHECKSUM + 2],
        bytes[OFF_CHECKSUM + 3],
    ]);
    let version = u16::from_le_bytes([bytes[4], bytes[5]]);
    if expected != stored || version != crate::core::GAME_VERSION as u16 {
        return ZunResult::ZunError;
    }
    ZunResult::ZunSuccess
}

/// `ReplayManager_OnUpdateRecord`
extern "C" fn RecordOnUpdate(_arg: *mut c_void) -> ChainCallbackResult {
    with_replay_state(|state| {
        if with_game_manager(|g| g.is_in_gameplay) == 0 {
            return;
        }
        // `IS_PRESSED` is a bitmask expression in C++, not a boolean.
        let inputs = crate::core::cur_frame_input() & button::TH_BUTTON_REPLAY_CAPTURE;
        let stage = state.current_stage;
        if let Some(record) = state.stage_records.get_mut(stage).and_then(|s| s.as_mut()) {
            let last_key = record.inputs.last().map(|i| i.input_key);
            if last_key.is_some_and(|k| k != inputs) {
                record.inputs.push(ReplayInputData {
                    frame_num: state.manager.frame_num,
                    input_key: inputs,
                    alignment_padding: [0; 2],
                });
            }
        }
        state.manager.frame_num += 1;
    });
    ChainCallbackResult::Continue
}

extern "C" fn PlayOnUpdate2(_arg: *mut c_void) -> ChainCallbackResult {
    let restart = with_replay_state(|state| {
        if with_game_manager(|g| g.is_in_gameplay) == 0 {
            return false;
        }
        let skippable = crate::gui::with_gui(|gui| {
            gui.is_msg_active() != 0 && gui.is_dialogue_skippable() != 0
        });
        skippable && state.manager.frame_num % 3 != 2
    })
    .unwrap_or(false);
    if restart {
        ChainCallbackResult::RestartFromFirstJob
    } else {
        ChainCallbackResult::Continue
    }
}

extern "C" fn PlayOnUpdate(_arg: *mut c_void) -> ChainCallbackResult {
    with_replay_state(|state| {
        if with_game_manager(|g| g.is_in_gameplay) == 0 {
            return;
        }
        let stage_off = state.playback_stage_offsets[state.current_stage];
        if stage_off != 0 {
            while let Some(next_inp) =
                read_input_at(&state.playback_image, stage_off, state.current_input_idx + 1)
            {
                if state.manager.frame_num >= next_inp.frame_num {
                    state.current_input_idx += 1;
                } else {
                    break;
                }
            }
        }
        let captured =
            crate::core::cur_frame_input() & !button::TH_BUTTON_REPLAY_CAPTURE;
        let replayed = if stage_off != 0 {
            read_input_at(&state.playback_image, stage_off, state.current_input_idx)
                .map_or(0, |inp| inp.input_key)
        } else {
            0
        };
        let current = captured | replayed;
        let previous = crate::core::previous_frame_keys();
        let held = crate::core::count_frames_inputs_were_held();
        let mut eighth = 0u16;
        if current == previous {
            let mut base = held;
            if held >= 30 {
                if held.is_multiple_of(8) {
                    eighth = 1;
                }
                if held >= 38 {
                    base = 30;
                }
            }
            set_count_frames_inputs_were_held(base.wrapping_add(1));
        } else {
            set_count_frames_inputs_were_held(0);
        }
        set_frame_input(previous, current, eighth);
        state.manager.frame_num += 1;
    });
    ChainCallbackResult::Continue
}

extern "C" fn OnDraw(_arg: *mut c_void) -> ChainCallbackResult {
    ChainCallbackResult::Continue
}

fn stage_index_from_current() -> usize {
    let stage = with_game_manager(|g| g.current_stage);
    // `stage_index` subtracts one; clamp the dummy/invalid stage instead of
    // underflowing (the original indexes `stageReplayData[-1]` in that case).
    StageNumber::try_from(stage)
        .ok()
        .and_then(|n| (n as i32).checked_sub(1))
        .and_then(|v| usize::try_from(v).ok())
        .filter(|&idx| idx < STAGE_COUNT)
        .unwrap_or(0)
}

extern "C" fn RecordAddedCallback(_arg: *mut c_void) -> ZunResult {
    with_replay_state(|state| {
        state.manager.frame_num = 0;
        if !state.has_data {
            state.has_data = true;
            state.header = ReplayFileHeader::default();
            state.header.magic = *REPLAY_MAGIC;
            let (ch, shot, diff) = with_game_manager(|g| {
                (g.character as i32, g.shot_type as i32, g.difficulty as u8)
            });
            state.header.shottype_id = shottype_id(ch, shot) as u8;
            state.header.version = crate::core::GAME_VERSION as u16;
            state.header.difficulty = diff;
            state.header.name[0..4].copy_from_slice(b"NO N");
            state.stage_records = std::array::from_fn(|_| None);
        } else {
            let stage = stage_index_from_current();
            if stage == 0 || stage > STAGE_COUNT {
                return ZunResult::ZunError;
            }
            let Some(old) = state.stage_records[stage - 1].as_mut() else {
                return ZunResult::ZunError;
            };
            old.header.score = with_game_manager(|g| g.score as i32);
        }
        let stage = stage_index_from_current();
        if state.stage_records[stage].is_some() {
            crate::debug_print!("error : replay.cpp");
        }
        let header = with_game_manager(|mgr_state| ReplayStageData {
            bombs_remaining: mgr_state.bombs_remaining,
            lives_remaining: mgr_state.lives_remaining,
            power: mgr_state.current_power as u8,
            rank: mgr_state.rank as u8,
            point_items_collected: mgr_state.point_items_collected as i16,
            random_seed: mgr_state.random_seed as i16,
            full_power_score_idx: mgr_state.full_power_score_idx,
            ..Default::default()
        });
        state.stage_records[stage] = Some(StageRecord {
            header,
            inputs: vec![ReplayInputData {
                frame_num: 0,
                input_key: 0,
                alignment_padding: [0; 2],
            }],
        });
        state.current_stage = stage;
        state.manager.unk44 = 0;
        ZunResult::ZunSuccess
    })
    .unwrap_or(ZunResult::ZunError)
}

extern "C" fn PlayAddedCallback(_arg: *mut c_void) -> ZunResult {
    with_replay_state(|state| {
        state.manager.frame_num = 0;
        if !state.has_data {
            // C++ `OpenPath(mgr->replayPath, !g_GameManager.demoMode)`: demo
            // replays live inside the PBG3 archives, user replays on disk.
            let is_external = crate::gamemanager::with_game_manager(|g| g.demo_mode == 0);
            let bytes = match crate::core::file_system::open_path(
                &state.replay_path,
                if is_external { 1 } else { 0 },
            ) {
                Some(bytes) => bytes,
                None => return ZunResult::ZunError,
            };
            let file_size = bytes.len();
            if file_size < REPLAY_HEADER_SIZE {
                return ZunResult::ZunError;
            }
            let mut file_mut = bytes;
            crate::core::set_read_file_size(file_size as i32);
            if ValidateReplay(&mut file_mut) != ZunResult::ZunSuccess {
                return ZunResult::ZunError;
            }
            let Some(header) = ReplayFileHeader::from_bytes(&file_mut) else {
                return ZunResult::ZunError;
            };
            let mut stage_offsets = [0usize; STAGE_COUNT];
            for (slot, offset) in header.stage_replay_data.iter().enumerate() {
                let start = *offset as usize;
                stage_offsets[slot] = if start == 0
                    || start.saturating_add(ReplayStageData::HEADER_SIZE) > file_size
                {
                    0
                } else {
                    start
                };
            }
            state.header = header;
            state.playback_image = file_mut;
            state.playback_stage_offsets = stage_offsets;
            state.has_data = true;
        }
        let stage = stage_index_from_current();
        if stage >= STAGE_COUNT || state.playback_stage_offsets[stage] == 0 {
            return ZunResult::ZunError;
        }
        let stage_off = state.playback_stage_offsets[stage];
        let Some(replay_data) = read_stage_header(&state.playback_image, stage_off) else {
            return ZunResult::ZunError;
        };
        with_game_manager(|g| {
            g.character = (state.header.shottype_id as i32 / 2) as u8;
            g.shot_type = (state.header.shottype_id as i32 % 2) as u8;
            g.difficulty = state.header.difficulty as i32;
            g.point_items_collected = replay_data.point_items_collected as u16;
            g.random_seed = replay_data.random_seed as u16;
            g.rank = replay_data.rank as i32;
            g.lives_remaining = replay_data.lives_remaining;
            g.bombs_remaining = replay_data.bombs_remaining;
            g.current_power = replay_data.power as u16;
            g.full_power_score_idx = replay_data.full_power_score_idx;
            if g.current_stage >= StageNumber::Stage2 as i32 {
                let prev_off = state.playback_stage_offsets[stage.wrapping_sub(1)];
                if prev_off != 0
                    && let Some(prev_stage) = read_stage_header(&state.playback_image, prev_off) {
                        g.score = prev_stage.score as u32;
                        g.gui_score = g.score;
                    }
            }
        });
        state.current_stage = stage;
        state.current_input_idx = 0;
        crate::core::init_rng(replay_data.random_seed as u16);
        ZunResult::ZunSuccess
    })
    .unwrap_or(ZunResult::ZunError)
}

extern "C" fn DeletedCallback(_arg: *mut c_void) -> ZunResult {
    with_replay_state(|state| {
        func_chain().cut(state.manager.draw_chain);
        state.manager.draw_chain = std::ptr::null_mut();
        if !state.manager.calc_chain_playback_skip_dialog.is_null() {
            func_chain().cut(state.manager.calc_chain_playback_skip_dialog);
            state.manager.calc_chain_playback_skip_dialog = std::ptr::null_mut();
        }
    });
    G_REPLAY_STATE.with(|cell| *cell.borrow_mut() = None);
    ZunResult::ZunSuccess
}

impl ReplayManager {
    /// `int ReplayManager::RegisterChain(int mode, char *path)`
    pub fn RegisterChain(replay_mode: i32, replay_path: &str) -> ZunResult {
        let skip = with_supervisor(|sup| {
            if sup.framerate_multiplier < 0.99 && replay_mode == 0 {
                true
            } else {
                sup.framerate_multiplier = 1.0;
                false
            }
        });
        if skip {
            return ZunResult::ZunSuccess;
        }

        let exists = G_REPLAY_STATE.with(|cell| cell.borrow().is_some());
        if !exists {
            let mut new_state = new_replay_state(replay_mode, replay_path.to_owned());
            let chain = func_chain();
            let (calc_chain, draw_chain, calc_prio, skip_dialog) = match replay_mode {
                0 => (
                    chain.create_elem_with(
                        RecordOnUpdate,
                        std::ptr::null_mut(),
                        Some(RecordAddedCallback),
                        Some(DeletedCallback),
                    ),
                    chain.create_elem(OnDraw),
                    TH_CHAIN_PRIO_CALC_REPLAYMANAGER_RECORD,
                    std::ptr::null_mut(),
                ),
                1 => (
                    chain.create_elem_with(
                        PlayOnUpdate,
                        std::ptr::null_mut(),
                        Some(PlayAddedCallback),
                        Some(DeletedCallback),
                    ),
                    chain.create_elem(OnDraw),
                    TH_CHAIN_PRIO_CALC_REPLAYMANAGER_PLAYBACK,
                    chain.create_elem(PlayOnUpdate2),
                ),
                _ => return ZunResult::ZunError,
            };
            new_state.manager.calc_chain = calc_chain;
            new_state.manager.draw_chain = draw_chain;
            new_state.manager.calc_chain_playback_skip_dialog = skip_dialog;
            G_REPLAY_STATE.with(|cell| *cell.borrow_mut() = Some(new_state));

            if chain.add_to_calc_chain(calc_chain, calc_prio).is_error() {
                return ZunResult::ZunError;
            }
            if !skip_dialog.is_null() {
                let _ = chain.add_to_calc_chain(
                    skip_dialog,
                    TH_CHAIN_PRIO_CALC_REPLAYMANAGER_PLAYBACK_FAST_FORWARD,
                );
            }
            let _ = chain.add_to_draw_chain(draw_chain, TH_CHAIN_PRIO_DRAW_REPLAYMANAGER);
        } else if replay_mode == 0 {
            // C++ ignores the recording callback's return value here and always
            // returns ZUN_SUCCESS.
            let _ = RecordAddedCallback(std::ptr::null_mut());
        } else if replay_mode == 1 {
            return PlayAddedCallback(std::ptr::null_mut());
        }
        ZunResult::ZunSuccess
    }

    /// `void ReplayManager::EndStage()`
    pub fn EndStage() {
        with_replay_state(|state| {
            let stage = state.current_stage;
            if let Some(record) = state.stage_records.get_mut(stage).and_then(|s| s.as_mut()) {
                record.inputs.push(ReplayInputData {
                    frame_num: state.manager.frame_num,
                    input_key: 0,
                    alignment_padding: [0; 2],
                });
                record.inputs.push(ReplayInputData {
                    frame_num: 9_999_999,
                    input_key: 0,
                    alignment_padding: [0; 2],
                });
            }
        });
    }
}

/// Gensokyo-era replay function names kept as compatibility aliases.
pub fn register_chain(replay_mode: i32, replay_path: &str) -> ZunResult {
    ReplayManager::RegisterChain(replay_mode, replay_path)
}

pub fn stop_recording_replay() {
    ReplayManager::EndStage();
}

/// `SaveReplay`: writes the same obfuscated/checksummed file layout.
pub fn SaveReplay(replay_path: &str, replay_name: &[u8]) {
    let calc_chain = with_replay_state(|state| {
        if state.manager.GetMode() == 0 && state.has_data {
            if !replay_path.is_empty() {
                let stage = state.current_stage;
                if let Some(record) = state.stage_records.get_mut(stage).and_then(|s| s.as_mut()) {
                    record.inputs.push(ReplayInputData {
                        frame_num: state.manager.frame_num,
                        input_key: 0,
                        alignment_padding: [0; 2],
                    });
                    record.inputs.push(ReplayInputData {
                        frame_num: 9_999_999,
                        input_key: 0,
                        alignment_padding: [0; 2],
                    });
                }

                let mut header = state.header.clone();
                let mut stage_pos = REPLAY_HEADER_SIZE as u32;
                let mut stage_blobs: Vec<Vec<u8>> = Vec::new();
                for (i, slot) in header.stage_replay_data.iter_mut().enumerate() {
                    if let Some(record) = state.stage_records[i].as_mut() {
                        if i == stage_index_from_current() {
                            record.header.score = with_game_manager(|g| g.score as i32);
                        }
                        let blob = record.to_bytes();
                        *slot = stage_pos;
                        stage_pos = stage_pos.wrapping_add(blob.len() as u32);
                        stage_blobs.push(blob);
                    } else {
                        *slot = 0;
                    }
                }
                header.score = with_game_manager(|g| g.gui_score as i32);
                let (eff, target) = with_supervisor(|sup| {
                    (sup.effective_total_frame_time, sup.target_total_frame_time)
                });
                let mut slow_down = (eff / target - 0.5) * 2.0;
                slow_down = slow_down.clamp(0.0, 1.0);
                header.slowdown_rate = (1.0 - slow_down) * 100.0;
                header.slowdown_rate_2 = header.slowdown_rate + 1.12;
                header.slowdown_rate_3 = header.slowdown_rate + 2.34;

                // C++ `strcpy(replayCopy.name, replayName)`: write the name
                // and its NUL terminator, leaving bytes after the terminator
                // from the recorded `"NO N"` initial name untouched.
                header.date = crate::screens::shims::format_date().map(|c| c as u8);
                let c_len = replay_name
                    .iter()
                    .position(|&b| b == 0)
                    .unwrap_or(replay_name.len());
                let name_bytes = &replay_name[..c_len];
                let copy_len = name_bytes.len().min(header.name.len() - 1);
                header.name[..copy_len].copy_from_slice(&name_bytes[..copy_len]);
                header.name[copy_len] = 0;
                crate::core::with_rng(|rng| {
                    header.key = (rng.get_random_u16_in_range(128) as i8).wrapping_add(64) as u8;
                    header.rng_value_3 = rng.get_random_u16_in_range(256) as u8;
                    header.rng_value_1 = rng.get_random_u16_in_range(256) as u8;
                    header.rng_value_2 = rng.get_random_u16_in_range(256) as u8;
                });

                let mut image: Vec<u8> = header.to_bytes().to_vec();
                for blob in stage_blobs {
                    image.extend_from_slice(&blob);
                }
                let checksum = replay_checksum(&image);
                header.checksum = checksum as i32;
                image[OFF_CHECKSUM..OFF_CHECKSUM + 4].copy_from_slice(&checksum.to_le_bytes());
                replay_obfuscate(&mut image, header.key, false);

                if let Ok(mut file) = std::fs::File::create(replay_path) {
                    let _ = file.write_all(&image);
                }
            }
            state.stage_records = std::array::from_fn(|_| None);
        }
        state.manager.calc_chain
    });
    if let Some(calc_chain) = calc_chain {
        // Matches `ReplayManager.cpp`: always cut the replay chain (both
        // recording and demo/replay playback) so a subsequent normal run never
        // inherits a leftover playback chain.
        func_chain().cut(calc_chain);
    }
}

/// Gensokyo-era replay function names kept as compatibility aliases.
pub fn validate_replay_data(bytes: &mut [u8]) -> ZunResult {
    ValidateReplay(bytes)
}

impl ReplayManager {
    #[must_use]
    pub const fn get_mode(&self) -> i32 {
        self.GetMode()
    }
}

pub fn save_replay(replay_path: &str, replay_name: &[u8]) {
    SaveReplay(replay_path, replay_name);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_magic_and_version() {
        assert_eq!(REPLAY_MAGIC, b"T6RP");
        assert_eq!(crate::core::GAME_VERSION, 0x0102);
    }

    #[test]
    fn stage_index_matches_cpp_macro() {
        assert_eq!(stage_index(StageNumber::Stage1), 0);
        assert_eq!(stage_index(StageNumber::Stage6), 5);
    }

    #[test]
    fn dummy_stage_index_is_safe() {
        with_game_manager(|g| g.current_stage = 0);
        assert_eq!(stage_index_from_current(), 0);
        with_game_manager(|g| g.current_stage = 7);
        assert_eq!(stage_index_from_current(), STAGE_COUNT - 1);
    }

    fn make_valid_image() -> Vec<u8> {
        let mut header = ReplayFileHeader {
            key: 90,
            rng_value_3: 3,
            ..Default::default()
        };
        header.stage_replay_data[0] = REPLAY_HEADER_SIZE as u32;
        let mut image = header.to_bytes().to_vec();
        image.extend_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
        let checksum = replay_checksum(&image);
        header.checksum = checksum as i32;
        image[OFF_CHECKSUM..OFF_CHECKSUM + 4].copy_from_slice(&checksum.to_le_bytes());
        replay_obfuscate(&mut image, header.key, false);
        image
    }

    #[test]
    fn generated_replay_image_validates() {
        let mut image = make_valid_image();
        assert_eq!(ValidateReplay(&mut image), ZunResult::ZunSuccess);
    }

    #[test]
    fn tampered_replay_image_is_rejected() {
        let mut image = make_valid_image();
        image[REPLAY_HEADER_SIZE + 2] ^= 0xff;
        assert_eq!(ValidateReplay(&mut image), ZunResult::ZunError);
    }
}
