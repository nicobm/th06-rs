//! `ReplayManager.hpp` + `ReplayManager.cpp` (1.02h).
//!
//! The original works with raw pointers into a large preallocated stage-input
//! buffer. This port keeps the same layout and checksum/obfuscation arithmetic,
//! but bounds every byte slice to the allocation it came from.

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
use std::cell::UnsafeCell;
use std::ffi::{c_char, CStr};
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
    pub const fn get_mode(&self) -> i32 {
        self.replay_mode
    }
}

struct ManagerPtr(UnsafeCell<*mut ReplayManager>);
// SAFETY: th06 is single-threaded; all callers hold the logical mutable
// ownership of the manager while it is in use, as in the C++ global.
unsafe impl Sync for ManagerPtr {}

static G_REPLAY_MANAGER: ManagerPtr = ManagerPtr(UnsafeCell::new(std::ptr::null_mut()));

/// The real game manager; the replay manager records/plays back its state.
fn game_manager() -> &'static mut crate::system::game_manager::GameManager {
    crate::system::game_manager::game_manager()
}
/// The real supervisor; the replay manager reads its frame pacing for the
/// slowdown estimate.
fn supervisor() -> &'static mut crate::system::supervisor::Supervisor {
    crate::system::supervisor::supervisor()
}

#[must_use]
pub fn replay_manager() -> *mut ReplayManager {
    // SAFETY: see the `Sync` impl on `ManagerPtr`.
    unsafe { *G_REPLAY_MANAGER.0.get() }
}

fn set_replay_manager(value: *mut ReplayManager) {
    // SAFETY: see the `Sync` impl on `ManagerPtr`.
    unsafe {
        *G_REPLAY_MANAGER.0.get() = value;
    }
}

fn new_manager() -> *mut ReplayManager {
    let mgr = Box::new(ReplayManager {
        frame_num: 0,
        replay_data: std::ptr::null_mut(),
        replay_mode: 0,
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
    });
    Box::into_raw(mgr)
}

fn alloc_replay_data() -> *mut ReplayData {
    // SAFETY: `ReplayData` is a plain-old-data struct; zeroed bytes are valid.
    unsafe {
        let layout = std::alloc::Layout::new::<ReplayData>();
        let ptr = std::alloc::alloc_zeroed(layout) as *mut ReplayData;
        if ptr.is_null() {
            return std::ptr::null_mut();
        }
        std::ptr::write(ptr, ReplayData::default());
        ptr
    }
}

fn alloc_stage_buffer() -> *mut ReplayStageData {
    // SAFETY: the buffer is raw bytes and the game only writes POD records
    // into it; alignment 4 matches `ReplayStageData`.
    unsafe {
        let layout = std::alloc::Layout::from_size_align_unchecked(STAGE_REPLAY_BUFFER_SIZE, 4);
        std::alloc::alloc_zeroed(layout) as *mut ReplayStageData
    }
}

/// `REPLAY_STAGE_DATA_SIZE(mgr, stage)`
fn replay_stage_data_size(mgr: &ReplayManager, stage: usize) -> isize {
    if mgr.replay_data.is_null() {
        return 0;
    }
    // SAFETY: `stage` is bounded by STAGE_COUNT and the bookmark belongs to
    // this manager's replay data.
    unsafe {
        let data = &*mgr.replay_data;
        let end = mgr.replay_input_stage_bookmarks[stage] as isize;
        let start = data.stage_replay_data[stage] as isize;
        end - start
    }
}

fn free_stage_buffer(ptr: *mut u8) {
    if ptr.is_null() {
        return;
    }
    // SAFETY: stage buffers are allocated by `alloc_stage_buffer` with this
    // exact layout.
    unsafe {
        let layout = std::alloc::Layout::from_size_align_unchecked(STAGE_REPLAY_BUFFER_SIZE, 4);
        std::alloc::dealloc(ptr, layout);
    }
}

/// `ValidateReplayData` — magic, de-obfuscation, checksum and version.
///
/// Operates on the fixed 0x50-byte on-disk layout, so validation is identical
/// on 32-bit and 64-bit hosts.
pub fn validate_replay_data(data: *mut ReplayData, file_size: i32) -> ZunResult {
    if data.is_null() || file_size < REPLAY_HEADER_SIZE as i32 {
        return ZunResult::ZunError;
    }
    // SAFETY: caller owns `file_size` bytes at `data`.
    unsafe {
        let bytes = std::slice::from_raw_parts_mut(data as *mut u8, file_size as usize);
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
    }
    ZunResult::ZunSuccess
}

/// `ReplayManager_OnUpdateRecord`
extern "C" fn on_update_record(arg: *mut c_void) -> ChainCallbackResult {
    // SAFETY: the chain element's `arg` is the manager, see `register_chain`.
    unsafe {
        let mgr = &mut *(arg as *mut ReplayManager);
        if game_manager().is_in_gameplay == 0 {
            return ChainCallbackResult::Continue;
        }
        // `IS_PRESSED` is a bitmask expression in C++, not a boolean.
        let inputs = crate::core::cur_frame_input() & button::TH_BUTTON_REPLAY_CAPTURE;
        if !mgr.replay_inputs.is_null() && inputs != (*mgr.replay_inputs).input_key {
            mgr.replay_inputs = mgr.replay_inputs.add(1);
            let stage = stage_index_from_current();
            mgr.replay_input_stage_bookmarks[stage] = mgr.replay_inputs.add(1);
            (*mgr.replay_inputs).frame_num = mgr.frame_num;
            (*mgr.replay_inputs).input_key = inputs;
        }
        mgr.frame_num += 1;
    }
    ChainCallbackResult::Continue
}

extern "C" fn on_update_playback_fast_forward(arg: *mut c_void) -> ChainCallbackResult {
    // SAFETY: see `on_update_record`.
    unsafe {
        let mgr = &mut *(arg as *mut ReplayManager);
        if game_manager().is_in_gameplay == 0 {
            return ChainCallbackResult::Continue;
        }
        let gui = crate::ui::gui::gui();
        if gui.is_msg_active() != 0 && gui.is_dialogue_skippable() != 0 && mgr.frame_num % 3 != 2 {
            return ChainCallbackResult::RestartFromFirstJob;
        }
    }
    ChainCallbackResult::Continue
}

extern "C" fn on_update_playback(arg: *mut c_void) -> ChainCallbackResult {
    // SAFETY: see `on_update_record`.
    unsafe {
        let mgr = &mut *(arg as *mut ReplayManager);
        if game_manager().is_in_gameplay == 0 {
            return ChainCallbackResult::Continue;
        }
        while !mgr.replay_inputs.is_null() && mgr.frame_num >= (*mgr.replay_inputs.add(1)).frame_num
        {
            mgr.replay_inputs = mgr.replay_inputs.add(1);
        }
        let captured =
            crate::core::cur_frame_input() & (0xffff & !button::TH_BUTTON_REPLAY_CAPTURE);
        let replayed = if mgr.replay_inputs.is_null() {
            0
        } else {
            (*mgr.replay_inputs).input_key
        };
        let current = captured | replayed;
        let previous = crate::core::previous_frame_keys();
        let held = crate::core::count_frames_inputs_were_held();
        let mut eighth = 0u16;
        if current == previous {
            if held >= 30 {
                if held % 8 == 0 {
                    eighth = 1;
                }
                if held >= 38 {
                    set_count_frames_inputs_were_held(30);
                }
            }
            set_count_frames_inputs_were_held(held.wrapping_add(1));
        } else {
            set_count_frames_inputs_were_held(0);
        }
        set_frame_input(previous, current, eighth);
        mgr.frame_num += 1;
    }
    ChainCallbackResult::Continue
}

extern "C" fn on_draw(_arg: *mut c_void) -> ChainCallbackResult {
    ChainCallbackResult::Continue
}

fn stage_index_from_current() -> usize {
    let stage = game_manager().current_stage;
    stage_index(StageNumber::try_from(stage).unwrap_or(StageNumber::DummyStage))
}

extern "C" fn added_callback_record(arg: *mut c_void) -> ZunResult {
    // SAFETY: see `on_update_record`.
    unsafe {
        let mgr = &mut *(arg as *mut ReplayManager);
        mgr.frame_num = 0;
        if mgr.replay_data.is_null() {
            mgr.replay_data = alloc_replay_data();
            if mgr.replay_data.is_null() {
                return ZunResult::ZunError;
            }
            let data = &mut *mgr.replay_data;
            data.magic[0..4].copy_from_slice(&[
                b'T' as c_char,
                b'6' as c_char,
                b'R' as c_char,
                b'P' as c_char,
            ]);
            let (ch, shot) = {
                let g = game_manager();
                (g.character as i32, g.shot_type as i32)
            };
            data.shottype_id = shottype_id(ch, shot) as u8;
            data.version = crate::core::GAME_VERSION as u16;
            data.difficulty = game_manager().difficulty as u8;
            data.name[0..4].copy_from_slice(&[
                b'N' as c_char,
                b'O' as c_char,
                b' ' as c_char,
                b'N' as c_char,
            ]);
            for slot in data.stage_replay_data.iter_mut() {
                *slot = std::ptr::null_mut();
            }
        } else {
            let stage = stage_index_from_current();
            if stage == 0 || stage > STAGE_COUNT {
                return ZunResult::ZunError;
            }
            let old = (*mgr.replay_data).stage_replay_data[stage - 1];
            if old.is_null() {
                return ZunResult::ZunError;
            }
            (*old).score = game_manager().score as i32;
        }
        let stage = stage_index_from_current();
        if !(*mgr.replay_data).stage_replay_data[stage].is_null() {
            crate::debug_print!("error : replay.cpp");
        }
        let buffer = alloc_stage_buffer();
        if buffer.is_null() {
            return ZunResult::ZunError;
        }
        (*mgr.replay_data).stage_replay_data[stage] = buffer;
        let mgr_state = game_manager();
        {
            let s = &mut *buffer;
            s.bombs_remaining = mgr_state.bombs_remaining;
            s.lives_remaining = mgr_state.lives_remaining;
            s.power = mgr_state.current_power as u8;
            s.rank = mgr_state.rank as u8;
            s.point_items_collected = mgr_state.point_items_collected as i16;
            s.random_seed = mgr_state.random_seed as i16;
            s.full_power_score_idx = mgr_state.full_power_score_idx;
            mgr.replay_inputs = s.replay_inputs.as_mut_ptr();
        }
        (*mgr.replay_inputs).frame_num = 0;
        (*mgr.replay_inputs).input_key = 0;
        mgr.unk44 = 0;
    }
    ZunResult::ZunSuccess
}

extern "C" fn added_callback_playback(arg: *mut c_void) -> ZunResult {
    // SAFETY: see `on_update_record`.
    unsafe {
        let mgr = &mut *(arg as *mut ReplayManager);
        mgr.frame_num = 0;
        if mgr.replay_data.is_null() {
            let path = CStr::from_ptr(mgr.replay_path).to_str().unwrap_or("");
            let bytes = match crate::core::file_system::open_path(path, 1) {
                Some(bytes) => bytes,
                None => return ZunResult::ZunError,
            };
            let file_size = bytes.len();
            if file_size < REPLAY_HEADER_SIZE {
                return ZunResult::ZunError;
            }
            // Keep the raw (de-obfuscated) file image in its own allocation:
            // the 32-bit `.rpy` layout stores stage records at u32 offsets,
            // while the host `ReplayData` header is larger than 0x50 bytes.
            let image_layout = std::alloc::Layout::from_size_align_unchecked(file_size, 4);
            let image = std::alloc::alloc_zeroed(image_layout);
            if image.is_null() {
                return ZunResult::ZunError;
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), image, file_size);
            crate::core::set_read_file_size(file_size as i32);
            if validate_replay_data(image as *mut ReplayData, file_size as i32)
                != ZunResult::ZunSuccess
            {
                std::alloc::dealloc(image, image_layout);
                return ZunResult::ZunError;
            }
            let file = std::slice::from_raw_parts(image, file_size);
            let header = match ReplayFileHeader::from_bytes(file) {
                Some(header) => header,
                None => {
                    std::alloc::dealloc(image, image_layout);
                    return ZunResult::ZunError;
                }
            };
            let ptr = alloc_replay_data();
            if ptr.is_null() {
                std::alloc::dealloc(image, image_layout);
                return ZunResult::ZunError;
            }
            let data = &mut *ptr;
            data.magic = header.magic.map(|b| b as c_char);
            data.version = header.version;
            data.shottype_id = header.shottype_id;
            data.difficulty = header.difficulty;
            data.checksum = header.checksum;
            data.rng_value_1 = header.rng_value_1;
            data.rng_value_2 = header.rng_value_2;
            data.key = header.key as i8;
            data.rng_value_3 = header.rng_value_3 as i8;
            data.date = header.date.map(|b| b as c_char);
            data.name = header.name.map(|b| b as c_char);
            data.score = header.score;
            data.slowdown_rate_2 = header.slowdown_rate_2;
            data.slowdown_rate = header.slowdown_rate;
            data.slowdown_rate_3 = header.slowdown_rate_3;
            let base = image as usize;
            for (slot, offset) in header.stage_replay_data.iter().enumerate() {
                let start = *offset as usize;
                data.stage_replay_data[slot] = if start == 0
                    || start.saturating_add(ReplayStageData::HEADER_SIZE) > file_size
                {
                    std::ptr::null_mut()
                } else {
                    (base + start) as *mut ReplayStageData
                };
            }
            mgr.replay_data = ptr;
            mgr.replay_file_image = image;
            mgr.replay_file_image_len = file_size;
        }
        let stage = stage_index_from_current();
        if stage >= STAGE_COUNT || (*mgr.replay_data).stage_replay_data[stage].is_null() {
            return ZunResult::ZunError;
        }
        let data = &*mgr.replay_data;
        let replay_data = &*data.stage_replay_data[stage];
        {
            let g = game_manager();
            g.character = (data.shottype_id as i32 / 2) as u8;
            g.shot_type = (data.shottype_id as i32 % 2) as u8;
            g.difficulty = data.difficulty as i32;
            g.point_items_collected = replay_data.point_items_collected as u16;
            g.random_seed = replay_data.random_seed as u16;
            g.rank = replay_data.rank as i32;
            g.lives_remaining = replay_data.lives_remaining;
            g.bombs_remaining = replay_data.bombs_remaining;
            g.current_power = replay_data.power as u16;
            g.full_power_score_idx = replay_data.full_power_score_idx;
            if g.current_stage >= StageNumber::Stage2 as i32
                && !data.stage_replay_data[stage.wrapping_sub(1)].is_null()
            {
                g.score = (*data.stage_replay_data[stage - 1]).score as u32;
                g.gui_score = g.score;
            }
        }
        mgr.replay_inputs = replay_data.replay_inputs.as_ptr() as *mut ReplayInputData;
        crate::core::init_rng(replay_data.random_seed as u16);
    }
    ZunResult::ZunSuccess
}

extern "C" fn deleted_callback(arg: *mut c_void) -> ZunResult {
    // SAFETY: see `on_update_record`.
    unsafe {
        let mgr = &mut *(arg as *mut ReplayManager);
        func_chain().cut(mgr.draw_chain);
        mgr.draw_chain = std::ptr::null_mut();
        if !mgr.calc_chain_playback_skip_dialog.is_null() {
            func_chain().cut(mgr.calc_chain_playback_skip_dialog);
            mgr.calc_chain_playback_skip_dialog = std::ptr::null_mut();
        }
        let old = replay_manager();
        if !old.is_null() {
            if !(*old).replay_data.is_null() {
                std::alloc::dealloc(
                    (*old).replay_data as *mut u8,
                    std::alloc::Layout::new::<ReplayData>(),
                );
                (*old).replay_data = std::ptr::null_mut();
            }
            if !(*old).replay_file_image.is_null() {
                let image_layout =
                    std::alloc::Layout::from_size_align_unchecked((*old).replay_file_image_len, 4);
                std::alloc::dealloc((*old).replay_file_image, image_layout);
                (*old).replay_file_image = std::ptr::null_mut();
                (*old).replay_file_image_len = 0;
            }
            drop(Box::from_raw(old));
            set_replay_manager(std::ptr::null_mut());
        }
    }
    ZunResult::ZunSuccess
}

/// `ReplayManager_RegisterChain`
pub fn register_chain(replay_mode: i32, replay_path: *const c_char) -> ZunResult {
    let sup = supervisor();
    if sup.framerate_multiplier < 0.99 && replay_mode == 0 {
        return ZunResult::ZunSuccess;
    }
    sup.framerate_multiplier = 1.0;

    if replay_manager().is_null() {
        let mgr = new_manager();
        set_replay_manager(mgr);
        // SAFETY: the manager was just allocated and is exclusively ours.
        unsafe {
            (*mgr).replay_mode = replay_mode;
            (*mgr).replay_path = replay_path;
            let chain = func_chain();
            match replay_mode {
                0 => {
                    (*mgr).calc_chain = chain.create_elem(on_update_record);
                    (*(*mgr).calc_chain).added_callback = Some(added_callback_record);
                    (*(*mgr).calc_chain).deleted_callback = Some(deleted_callback);
                    (*mgr).draw_chain = chain.create_elem(on_draw);
                    (*(*mgr).calc_chain).arg = mgr as *mut c_void;
                    if chain
                        .add_to_calc_chain(
                            (*mgr).calc_chain,
                            TH_CHAIN_PRIO_CALC_REPLAYMANAGER_RECORD,
                        )
                        .is_error()
                    {
                        return ZunResult::ZunError;
                    }
                    (*mgr).calc_chain_playback_skip_dialog = std::ptr::null_mut();
                }
                1 => {
                    (*mgr).calc_chain = chain.create_elem(on_update_playback);
                    (*(*mgr).calc_chain).added_callback = Some(added_callback_playback);
                    (*(*mgr).calc_chain).deleted_callback = Some(deleted_callback);
                    (*mgr).draw_chain = chain.create_elem(on_draw);
                    (*(*mgr).calc_chain).arg = mgr as *mut c_void;
                    if chain
                        .add_to_calc_chain(
                            (*mgr).calc_chain,
                            TH_CHAIN_PRIO_CALC_REPLAYMANAGER_PLAYBACK,
                        )
                        .is_error()
                    {
                        return ZunResult::ZunError;
                    }
                    (*mgr).calc_chain_playback_skip_dialog =
                        chain.create_elem(on_update_playback_fast_forward);
                    (*(*mgr).calc_chain_playback_skip_dialog).arg = mgr as *mut c_void;
                    let _ = chain.add_to_calc_chain(
                        (*mgr).calc_chain_playback_skip_dialog,
                        TH_CHAIN_PRIO_CALC_REPLAYMANAGER_PLAYBACK_FAST_FORWARD,
                    );
                }
                _ => return ZunResult::ZunError,
            }
            (*(*mgr).draw_chain).arg = mgr as *mut c_void;
            let _ = chain.add_to_draw_chain((*mgr).draw_chain, TH_CHAIN_PRIO_DRAW_REPLAYMANAGER);
        }
    } else if replay_mode == 0 {
        return added_callback_record(replay_manager() as *mut c_void);
    } else if replay_mode == 1 {
        return added_callback_playback(replay_manager() as *mut c_void);
    }
    ZunResult::ZunSuccess
}

/// `StopRecordingReplay`
pub fn stop_recording_replay() {
    let mgr = replay_manager();
    if mgr.is_null() {
        return;
    }
    // SAFETY: the manager is alive for the duration of the call.
    unsafe {
        let mgr = &mut *mgr;
        if !mgr.replay_inputs.is_null() {
            mgr.replay_inputs = mgr.replay_inputs.add(1);
            (*mgr.replay_inputs).frame_num = mgr.frame_num;
            (*mgr.replay_inputs).input_key = 0;
            mgr.replay_inputs = mgr.replay_inputs.add(1);
            (*mgr.replay_inputs).frame_num = 9_999_999;
            (*mgr.replay_inputs).input_key = 0;
            let stage = stage_index_from_current();
            mgr.replay_input_stage_bookmarks[stage] = mgr.replay_inputs.add(1);
        }
    }
}

/// `SaveReplay`: writes the same obfuscated/checksummed file layout.
pub fn save_replay(replay_path: &str, replay_name: &str) {
    let mgr = replay_manager();
    if mgr.is_null() {
        return;
    }
    // SAFETY: the manager is alive for the duration of the call.
    unsafe {
        if (*mgr).get_mode() == 0 {
            let data = (*mgr).replay_data;
            if !data.is_null() {
                if !replay_path.is_empty() {
                    let mut copy: ReplayData = *data;
                    stop_recording_replay();
                    let mut stage_pos = REPLAY_HEADER_SIZE as u32;
                    for (i, slot) in copy.stage_replay_data.iter_mut().enumerate() {
                        if !(*data).stage_replay_data[i].is_null() {
                            *slot = stage_pos as *mut ReplayStageData;
                            stage_pos =
                                stage_pos.wrapping_add(replay_stage_data_size(&*mgr, i) as u32);
                        }
                    }
                    let mgr_state = game_manager();
                    copy.score = mgr_state.gui_score as i32;
                    let sup = supervisor();
                    let mut slow_down =
                        (sup.effective_total_frame_time / sup.target_total_frame_time - 0.5) * 2.0;
                    slow_down = slow_down.clamp(0.0, 1.0);
                    copy.slowdown_rate = (1.0 - slow_down) * 100.0;
                    copy.slowdown_rate_2 = copy.slowdown_rate + 1.12;
                    copy.slowdown_rate_3 = copy.slowdown_rate + 2.34;

                    let stage = stage_index_from_current();
                    if !(*data).stage_replay_data[stage].is_null() {
                        (*(*data).stage_replay_data[stage]).score = mgr_state.score as i32;
                    }
                    for (dst, src) in copy.name.iter_mut().zip(replay_name.as_bytes().iter()) {
                        *dst = *src as c_char;
                    }
                    crate::core::with_rng(|rng| {
                        copy.key = (rng.get_random_u16_in_range(128) as i8).wrapping_add(64);
                        copy.rng_value_3 = rng.get_random_u16_in_range(256) as i8;
                        copy.rng_value_1 = rng.get_random_u16_in_range(256) as u8;
                        copy.rng_value_2 = rng.get_random_u16_in_range(256) as u8;
                    });

                    let mut header = ReplayFileHeader {
                        magic: *REPLAY_MAGIC,
                        version: copy.version,
                        shottype_id: copy.shottype_id,
                        difficulty: copy.difficulty,
                        checksum: copy.checksum,
                        rng_value_1: copy.rng_value_1,
                        rng_value_2: copy.rng_value_2,
                        key: copy.key as u8,
                        rng_value_3: copy.rng_value_3 as u8,
                        date: copy.date.map(|c| c as u8),
                        name: copy.name.map(|c| c as u8),
                        score: copy.score,
                        slowdown_rate_2: copy.slowdown_rate_2,
                        slowdown_rate: copy.slowdown_rate,
                        slowdown_rate_3: copy.slowdown_rate_3,
                        stage_replay_data: copy.stage_replay_data.map(|ptr| ptr as usize as u32),
                    };
                    let mut image: Vec<u8> = header.to_bytes().to_vec();
                    for i in 0..STAGE_COUNT {
                        if !(*data).stage_replay_data[i].is_null() {
                            let size = replay_stage_data_size(&*mgr, i);
                            if size > 0 {
                                let bytes = std::slice::from_raw_parts(
                                    (*data).stage_replay_data[i] as *const u8,
                                    size as usize,
                                );
                                image.extend_from_slice(bytes);
                            }
                        }
                    }
                    let checksum = replay_checksum(&image);
                    header.checksum = checksum as i32;
                    image[OFF_CHECKSUM..OFF_CHECKSUM + 4].copy_from_slice(&checksum.to_le_bytes());
                    replay_obfuscate(&mut image, header.key, false);

                    if let Ok(mut file) = std::fs::File::create(replay_path) {
                        let _ = file.write_all(&image);
                    }
                }
                for i in 0..STAGE_COUNT {
                    if !(*data).stage_replay_data[i].is_null() {
                        free_stage_buffer((*data).stage_replay_data[i] as *mut u8);
                        (*data).stage_replay_data[i] = std::ptr::null_mut();
                    }
                }
            }
        }
        // Matches `ReplayManager.cpp`: always cut the replay chain (both
        // recording and demo/replay playback) so a subsequent normal run never
        // inherits a leftover playback chain.
        func_chain().cut((*mgr).calc_chain);
    }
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

    fn make_valid_image() -> Vec<u8> {
        let mut header = ReplayFileHeader::default();
        header.key = 90;
        header.rng_value_3 = 3;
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
        let file_size = image.len() as i32;
        assert_eq!(
            validate_replay_data(image.as_mut_ptr() as *mut ReplayData, file_size),
            ZunResult::ZunSuccess
        );
    }

    #[test]
    fn tampered_replay_image_is_rejected() {
        let mut image = make_valid_image();
        image[REPLAY_HEADER_SIZE + 2] ^= 0xff;
        let file_size = image.len() as i32;
        assert_eq!(
            validate_replay_data(image.as_mut_ptr() as *mut ReplayData, file_size),
            ZunResult::ZunError
        );
    }
}
