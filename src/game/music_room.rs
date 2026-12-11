//! `MusicRoom.hpp` / `MusicRoom.cpp` — the music room menu and the
//! `data/musiccmt.txt` parser.

use std::ptr;

use crate::compat::{BOOL, FALSE, TRUE};
use crate::core::{button, func_chain, was_pressed, ChainCallbackResult, ChainElem, ZunResult};
use crate::core::{
    COLOR_GREY, COLOR_MUSIC_ROOM_SONG_DESC_SHADOW, COLOR_MUSIC_ROOM_SONG_DESC_TEXT,
    COLOR_MUSIC_ROOM_SONG_TITLE_SHADOW, COLOR_MUSIC_ROOM_SONG_TITLE_TEXT, COLOR_WHITE,
};

use super::anm_idx::{AnmFileIdx, ANM_OFFSET_MUSIC00, ANM_OFFSET_MUSIC01, ANM_OFFSET_MUSIC02};
use super::anm_vm::{AnmVm, AnmVmAnchor};
use super::shims::{
    anm_manager, ascii_manager, supervisor, SUPERVISOR_STATE_MAINMENU, TEXT_RIGHT_ARROW,
};

use crate::core::color_set_alpha;

/// `DESCRIPTION_LINE_LENGTH`
pub const DESCRIPTION_LINE_LENGTH: usize = 32;
const DESCRIPTION_SLOT_LENGTH: usize = (DESCRIPTION_LINE_LENGTH + 1) * 2;
const LINE_BUFFER_LENGTH: usize = DESCRIPTION_LINE_LENGTH * 2;
const DESCRIPTION_COLUMN_WIDTH: f32 = 248.0;

/// Length of a C string stored in a fixed-size C++ `char[]`.
fn c_str_len(bytes: &[u8]) -> usize {
    bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len())
}

/// C++ writes into fixed arrays without a bounds check; ignore an
/// out-of-range index instead of panicking on malformed files.
fn write_byte(buf: &mut [u8], index: usize, byte: u8) {
    if let Some(slot) = buf.get_mut(index) {
        *slot = byte;
    }
}

/// `struct TrackDescriptor` (0x272 bytes on the original 32-bit build).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct TrackDescriptor {
    pub path: [u8; 64],
    pub title: [u8; 34],
    pub description: [[u8; DESCRIPTION_SLOT_LENGTH]; 8],
}

impl Default for TrackDescriptor {
    /// `TrackDescriptor()` — `ZERO_MEMORY(this)`.
    fn default() -> Self {
        Self {
            path: [0; 64],
            title: [0; 34],
            description: [[0; DESCRIPTION_SLOT_LENGTH]; 8],
        }
    }
}

impl TrackDescriptor {
    #[must_use]
    pub fn title_len(&self) -> usize {
        c_str_len(&self.title)
    }

    #[must_use]
    pub fn description_line_len(&self, line: usize) -> usize {
        self.description
            .get(line)
            .map_or(0, |bytes| c_str_len(bytes))
    }
}

/// `struct MusicRoom` (0x3434 bytes on the original 32-bit build).
#[repr(C)]
pub struct MusicRoom {
    pub calc_chain: *mut ChainElem,
    pub draw_chain: *mut ChainElem,
    pub wait_frames_count: i32,
    pub enable_input: BOOL,
    pub cursor: i32,
    pub selected_song_index: i32,
    pub listing_offset: i32,
    pub num_descriptors: i32,
    pub track_descriptors: *mut TrackDescriptor,
    pub main_vm: [AnmVm; 1],
    pub title_sprites: [AnmVm; 32],
    pub description_sprites: [AnmVm; 16],
}

impl Default for MusicRoom {
    /// `MusicRoom()` — `ZERO_MEMORY(this)`.
    fn default() -> Self {
        Self {
            calc_chain: ptr::null_mut(),
            draw_chain: ptr::null_mut(),
            wait_frames_count: 0,
            enable_input: FALSE,
            cursor: 0,
            selected_song_index: 0,
            listing_offset: 0,
            num_descriptors: 0,
            track_descriptors: ptr::null_mut(),
            main_vm: std::array::from_fn(|_| AnmVm::default()),
            title_sprites: std::array::from_fn(|_| AnmVm::default()),
            description_sprites: std::array::from_fn(|_| AnmVm::default()),
        }
    }
}

// `static MusicRoom g_MusicRoom;`
thread_local! {
    static G_MUSIC_ROOM: std::cell::UnsafeCell<MusicRoom> =
        std::cell::UnsafeCell::new(MusicRoom::default());
}

/// `ZunResult MusicRoom::CheckInputEnable()`
#[must_use]
pub fn check_input_enable(music_room: &mut MusicRoom) -> ZunResult {
    if music_room.wait_frames_count >= 8 {
        music_room.enable_input = TRUE;
    }
    ZunResult::ZunSuccess
}

/// Shared implementation of the description refresh used by both
/// `ProcessInput` and `MusicRoom_AddedCallback`.
fn refresh_description_lines(music_room: &mut MusicRoom, descriptor: &TrackDescriptor) {
    for i in 0..music_room.description_sprites.len() {
        let mut line_char_buffer = [0u8; LINE_BUFFER_LENGTH];
        let line = i / 2;

        if i % 2 == 0 || descriptor.description_line_len(line) > DESCRIPTION_LINE_LENGTH {
            let source = &descriptor.description[line];
            let offset = (i % 2) * DESCRIPTION_LINE_LENGTH;
            let count = DESCRIPTION_LINE_LENGTH.min(LINE_BUFFER_LENGTH);
            for n in 0..count {
                write_byte(
                    &mut line_char_buffer,
                    n,
                    source.get(offset + n).copied().unwrap_or(0),
                );
            }
        }

        let vm = &mut music_room.description_sprites[i];
        if line_char_buffer[0] != 0 {
            vm.flags.set_is_visible_override(true);
            anm_manager(|m| {
                m.draw_text_to_texture_left(
                    vm,
                    COLOR_MUSIC_ROOM_SONG_DESC_TEXT,
                    COLOR_MUSIC_ROOM_SONG_DESC_SHADOW,
                    &line_char_buffer,
                )
            });
        } else {
            vm.flags.set_is_visible_override(false);
        }

        vm.pos.x = (i % 2) as f32 * DESCRIPTION_COLUMN_WIDTH + 96.0;
        vm.pos.y = 320.0 + ((i / 2) << 4) as f32;
        vm.pos.z = 0.0;
        vm.flags.set_anchor(AnmVmAnchor::AnmVmAnchorTopLeft);
    }
}

/// `BOOL MusicRoom::ProcessInput()`
#[must_use]
pub fn process_input(music_room: &mut MusicRoom) -> BOOL {
    // This variable is never used after this in the original either.
    let _list_pos = music_room.listing_offset;

    if was_pressed(button::TH_BUTTON_UP) {
        // Vertical wrap-around
        music_room.cursor -= 1;
        if music_room.cursor < 0 {
            // !TRIALBUILD
            music_room.cursor = music_room.num_descriptors - 1;
            music_room.listing_offset = music_room.num_descriptors - 10;
        } else if music_room.listing_offset > music_room.cursor {
            // Scroll list up
            music_room.listing_offset = music_room.cursor;
        }
    }

    if was_pressed(button::TH_BUTTON_DOWN) {
        // Vertical wrap-around
        music_room.cursor += 1;
        if music_room.cursor >= music_room.num_descriptors {
            music_room.cursor = 0;
            music_room.listing_offset = 0;
        } else if music_room.listing_offset <= music_room.cursor - 10 {
            // Scroll list down
            music_room.listing_offset = music_room.cursor - 9;
        }
    }

    if was_pressed(button::TH_BUTTON_SELECTMENU) {
        music_room.selected_song_index = music_room.cursor;
        // SAFETY: `selected_song_index` is kept within `num_descriptors` by
        // the cursor handling above; the array owns `numDescriptors` entries.
        let descriptor = if music_room.track_descriptors.is_null() {
            None
        } else {
            unsafe {
                music_room
                    .track_descriptors
                    .add(music_room.selected_song_index as usize)
                    .as_ref()
            }
        };
        if let Some(descriptor) = descriptor {
            supervisor(|s| s.play_audio(&descriptor.path));
            refresh_description_lines(music_room, descriptor);
        }
    }

    if was_pressed(button::TH_BUTTON_RETURNMENU) {
        supervisor(|s| s.cur_state = SUPERVISOR_STATE_MAINMENU);
        return TRUE;
    }

    FALSE
}

/// `static ChainCallbackResult MusicRoom_OnUpdate(MusicRoom *musicRoom)`
#[must_use]
pub fn music_room_on_update(music_room: &mut MusicRoom) -> ChainCallbackResult {
    let old_input_setting = music_room.enable_input;
    loop {
        if music_room.enable_input == FALSE {
            if check_input_enable(music_room) == ZunResult::ZunSuccess {
                break;
            }
            continue;
        }

        if process_input(music_room) != FALSE {
            return ChainCallbackResult::ContinueAndRemoveJob;
        }
        break;
    }

    if old_input_setting != music_room.enable_input {
        music_room.wait_frames_count = 0;
    } else {
        music_room.wait_frames_count += 1;
    }
    anm_manager(|m| m.run_anm(&mut music_room.main_vm[0]));
    ChainCallbackResult::Continue
}

extern "C" fn music_room_on_update_chain(arg: *mut crate::compat::c_void) -> ChainCallbackResult {
    // SAFETY: `arg` is the `MusicRoom` owned by the chain element below.
    music_room_on_update(unsafe { &mut *(arg as *mut MusicRoom) })
}

/// `static ChainCallbackResult MusicRoom_OnDraw(MusicRoom *musicRoom)`
#[must_use]
pub fn music_room_on_draw(music_room: &mut MusicRoom) -> ChainCallbackResult {
    let right_arrow_str = [TEXT_RIGHT_ARROW, 0u8];

    anm_manager(|anm| {
        anm.clear_texture();
        anm.copy_surface_to_back_buffer(0, 0, 0, 0, 0);
        anm.draw_2d(&music_room.main_vm[0]);
    });

    // Draw the 10 songs in the song select window, and list indices.
    let mut i = music_room.listing_offset;
    while i < music_room.listing_offset + 10 {
        let Some(vm) = music_room.title_sprites.get_mut(i as usize) else {
            // The C++ code indexes without a check; skip an out-of-range row.
            break;
        };

        if music_room.cursor != i {
            vm.color = color_set_alpha(COLOR_GREY, 0xe0);
            ascii_manager(|m| m.set_color(color_set_alpha(COLOR_GREY, 0xe0)));
        } else {
            vm.color = COLOR_WHITE;
            ascii_manager(|m| m.set_color(COLOR_WHITE));
        }

        vm.pos.x = 93.0;
        vm.pos.y = 104.0 + (((i + 1) - music_room.listing_offset) * 18) as f32 - 20.0;
        vm.pos.z = 0.0;
        anm_manager(|m| m.draw_2d(vm));

        let mut text_pos = vm.pos;
        text_pos.x -= 60.0;

        if music_room.cursor == i {
            ascii_manager(|m| m.add_string(&text_pos, &right_arrow_str));
        }

        text_pos.x += 15.0;
        ascii_manager(|m| m.add_format_text(&text_pos, "%2d.", i + 1));

        i += 1;
    }

    i += 1; // ??? (the C++ code increments `i` here after the loop)
    let _ = i;

    for vm in &music_room.description_sprites {
        anm_manager(|m| m.draw_2d(vm));
    }

    ascii_manager(|m| m.set_color(COLOR_WHITE));
    ChainCallbackResult::Continue
}

extern "C" fn music_room_on_draw_chain(arg: *mut crate::compat::c_void) -> ChainCallbackResult {
    // SAFETY: `arg` is the `MusicRoom` owned by the chain element below.
    music_room_on_draw(unsafe { &mut *(arg as *mut MusicRoom) })
}

/// Parses `musiccmt.txt` into up to 32 track descriptors.
///
/// `#pragma var_order(i, lineIndex, currChar, charIndex, fileBase)` — the
/// `currChar`/`fileBase` pointer arithmetic of the C++ version is represented
/// by the `offset` index. Returned value is `numDescriptors` (`i + 1`).
#[must_use]
pub fn parse_musiccmt(data: &[u8], descriptors: &mut [TrackDescriptor]) -> i32 {
    let mut offset = 0usize;
    let mut i = -1i32;

    while offset < data.len() {
        if data[offset] != b'@' {
            offset += 1;
            continue;
        }

        offset += 1;
        i += 1;
        let Some(descriptor) = descriptors.get_mut(i as usize) else {
            // ZUN_NEW_ARRAY allocated exactly 32 descriptors; writing past
            // that in C++ is undefined. Stop rather than panic here.
            break;
        };
        *descriptor = TrackDescriptor::default();

        let mut char_index = 0usize;
        while offset < data.len() && data[offset] != b'\n' && data[offset] != b'\r' {
            write_byte(&mut descriptor.path, char_index, data[offset]);
            offset += 1;
            char_index += 1;
        }
        while offset < data.len() && (data[offset] == b'\n' || data[offset] == b'\r') {
            offset += 1;
            if offset >= data.len() {
                return i + 1; // goto finishMusiccmtRead
            }
        }

        char_index = 0;
        while offset < data.len() && data[offset] != b'\n' && data[offset] != b'\r' {
            write_byte(&mut descriptor.title, char_index, data[offset]);
            offset += 1;
            char_index += 1;
            if offset >= data.len() {
                return i + 1;
            }
        }

        // Dead code in the original: `&&` means this loop cannot run.
        while data.get(offset).copied().unwrap_or(0) == b'\n'
            && data.get(offset).copied().unwrap_or(0) == b'\r'
        {
            offset += 1;
            if offset >= data.len() {
                return i + 1;
            }
        }

        for line_index in 0..8 {
            if offset >= data.len() || data[offset] == b'@' {
                break;
            }

            descriptor.description[line_index] = [0; DESCRIPTION_SLOT_LENGTH];
            char_index = 0;
            while offset < data.len() && data[offset] != b'\n' && data[offset] != b'\r' {
                write_byte(
                    &mut descriptor.description[line_index],
                    char_index,
                    data[offset],
                );
                offset += 1;
                char_index += 1;
                if offset >= data.len() {
                    return i + 1;
                }
            }

            while offset < data.len() && (data[offset] == b'\n' || data[offset] == b'\r') {
                offset += 1;
                if offset >= data.len() {
                    return i + 1;
                }
            }
        }
    }

    i + 1
}

/// `static ZunResult MusicRoom_AddedCallback(MusicRoom *musicRoom)`
#[must_use]
pub fn music_room_added_callback(music_room: &mut MusicRoom) -> ZunResult {
    let load_result = anm_manager(|anm| {
        if anm.load_surface(0, "data/result/music.jpg") != ZunResult::ZunSuccess {
            return ZunResult::ZunError;
        }
        if anm.load_anm(
            AnmFileIdx::AnmFileMusic00 as i32,
            "data/music00.anm",
            ANM_OFFSET_MUSIC00,
        ) != ZunResult::ZunSuccess
        {
            return ZunResult::ZunError;
        }
        if anm.load_anm(
            AnmFileIdx::AnmFileMusic01 as i32,
            "data/music01.anm",
            ANM_OFFSET_MUSIC01,
        ) != ZunResult::ZunSuccess
        {
            return ZunResult::ZunError;
        }
        if anm.load_anm(
            AnmFileIdx::AnmFileMusic02 as i32,
            "data/music02.anm",
            ANM_OFFSET_MUSIC02,
        ) != ZunResult::ZunSuccess
        {
            return ZunResult::ZunError;
        }

        anm.set_script(&mut music_room.main_vm[0], ANM_OFFSET_MUSIC00);
        ZunResult::ZunSuccess
    });
    if load_result != ZunResult::ZunSuccess {
        return ZunResult::ZunError;
    }
    music_room.wait_frames_count = 0;

    let data = match crate::core::file_system::open_path("data/musiccmt.txt", FALSE) {
        Some(data) => data,
        None => return ZunResult::ZunError,
    };

    let mut descriptors = vec![TrackDescriptor::default(); music_room.title_sprites.len()];
    let num_descriptors = parse_musiccmt(&data, &mut descriptors);
    let boxed = descriptors.into_boxed_slice();
    music_room.track_descriptors = Box::into_raw(boxed) as *mut TrackDescriptor;
    music_room.num_descriptors = num_descriptors;

    // SAFETY: `numDescriptors` entries are initialised and the allocation
    // holds `titleSprites.len()` slots (32), as in the original.
    unsafe {
        for i in 0..music_room.num_descriptors.max(0) as usize {
            let Some(vm) = music_room.title_sprites.get_mut(i) else {
                break;
            };
            let sprite = ANM_OFFSET_MUSIC01 + i as i32;
            anm_manager(|m| m.set_new_sprite(vm, sprite));
            let descriptor = &*music_room.track_descriptors.add(i);
            anm_manager(|m| {
                m.draw_text_to_texture_left(
                    vm,
                    COLOR_MUSIC_ROOM_SONG_TITLE_TEXT,
                    COLOR_MUSIC_ROOM_SONG_TITLE_SHADOW,
                    &descriptor.title,
                )
            });
            vm.pos.x = 93.0;
            vm.pos.y = 104.0 + ((i as i32 + 1) * 18) as f32 - 20.0;
            vm.pos.z = 0.0;
            vm.flags.set_anchor(AnmVmAnchor::AnmVmAnchorTopLeft);
        }
    }

    // Two sprites are used for each line, with a split at the 32nd byte.
    for (i, vm) in music_room.description_sprites.iter_mut().enumerate() {
        let sprite = ANM_OFFSET_MUSIC02 + i as i32;
        anm_manager(|m| m.set_new_sprite(vm, sprite));
    }
    // SAFETY: the descriptor array has at least one entry when
    // `selectedSongIndex` is 0 (its initial value); otherwise skip the refresh.
    unsafe {
        if !music_room.track_descriptors.is_null()
            && music_room.selected_song_index >= 0
            && music_room.selected_song_index < music_room.num_descriptors
        {
            let descriptor = &*music_room
                .track_descriptors
                .add(music_room.selected_song_index as usize);
            refresh_description_lines(music_room, descriptor);
        }
    }

    // `data` is dropped here, matching the C++ `ZUN_FREE(fileBase)`.
    ZunResult::ZunSuccess
}

extern "C" fn music_room_added_callback_chain(arg: *mut crate::compat::c_void) -> ZunResult {
    // SAFETY: `arg` is the `MusicRoom` owned by the chain element below.
    music_room_added_callback(unsafe { &mut *(arg as *mut MusicRoom) })
}

/// `static ZunResult MusicRoom_DeletedCallback(MusicRoom *musicRoom)`
#[must_use]
pub fn music_room_deleted_callback(music_room: &mut MusicRoom) -> ZunResult {
    // The original uses `ZUN_DELETE` here (a known bug: it should be
    // `ZUN_DELETE_ARRAY`); freeing the full slice is the safe equivalent.
    if !music_room.track_descriptors.is_null() {
        // SAFETY: the pointer came from `Box::into_raw` of a 32-element slice.
        unsafe {
            drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(
                music_room.track_descriptors,
                32,
            )));
        }
        music_room.track_descriptors = ptr::null_mut();
    }

    anm_manager(|anm| {
        anm.unload_surface(0);
        anm.unload_anm(AnmFileIdx::AnmFileMusic00 as i32);
        anm.unload_anm(AnmFileIdx::AnmFileMusic01 as i32);
        anm.unload_anm(AnmFileIdx::AnmFileMusic02 as i32);
    });

    func_chain().cut(music_room.draw_chain);
    music_room.draw_chain = ptr::null_mut();

    ZunResult::ZunSuccess
}

extern "C" fn music_room_deleted_callback_chain(arg: *mut crate::compat::c_void) -> ZunResult {
    // SAFETY: `arg` is the `MusicRoom` owned by the chain element below.
    music_room_deleted_callback(unsafe { &mut *(arg as *mut MusicRoom) })
}

/// `ZunResult MusicRoom_RegisterChain()`
#[must_use]
pub fn music_room_register_chain() -> ZunResult {
    let room_ptr = G_MUSIC_ROOM.with(|m| m.get());

    // `ZERO_MEMORY(musicRoom)` before creating the chain elements.
    // SAFETY: `room_ptr` points at a thread-local static that outlives the
    // chain jobs; the chain never owns it.
    unsafe {
        *room_ptr = MusicRoom::default();
    }

    let calc = func_chain().create_elem(music_room_on_update_chain);
    let draw = func_chain().create_elem(music_room_on_draw_chain);

    // SAFETY: `calc`/`draw` are freshly allocated and uniquely owned here.
    unsafe {
        (*calc).arg = room_ptr as *mut crate::compat::c_void;
        (*calc).added_callback = Some(music_room_added_callback_chain);
        (*calc).deleted_callback = Some(music_room_deleted_callback_chain);
        (*room_ptr).calc_chain = calc;

        (*draw).arg = room_ptr as *mut crate::compat::c_void;
    }

    if func_chain().add_to_calc_chain(calc, crate::core::TH_CHAIN_PRIO_CALC_MAINMENU)
        != ZunResult::ZunSuccess
    {
        return ZunResult::ZunError;
    }

    // SAFETY: `draw` is still live and owned here.
    unsafe {
        (*room_ptr).draw_chain = draw;
    }
    func_chain().add_to_draw_chain(draw, crate::core::TH_CHAIN_PRIO_DRAW_MAINMENU);

    ZunResult::ZunSuccess
}

#[cfg(test)]
mod tests {
    use std::mem::offset_of;
    #[cfg(target_pointer_width = "32")]
    use std::mem::size_of;

    use super::*;

    #[test]
    fn constants_and_c_strings() {
        assert_eq!(DESCRIPTION_LINE_LENGTH, 32);
        assert_eq!(DESCRIPTION_SLOT_LENGTH, 66);
        assert_eq!(TEXT_RIGHT_ARROW, 0x7f);
        assert_eq!(c_str_len(&[b'a', b'b', 0, b'c']), 2);
        assert_eq!(c_str_len(&[b'a', b'b']), 2);
    }

    #[test]
    fn field_order() {
        assert_eq!(offset_of!(TrackDescriptor, path), 0);
        assert!(offset_of!(TrackDescriptor, path) < offset_of!(TrackDescriptor, title));
        assert!(offset_of!(TrackDescriptor, title) < offset_of!(TrackDescriptor, description));
        assert_eq!(offset_of!(MusicRoom, calc_chain), 0);
        assert!(offset_of!(MusicRoom, calc_chain) < offset_of!(MusicRoom, draw_chain));
        assert!(offset_of!(MusicRoom, draw_chain) < offset_of!(MusicRoom, wait_frames_count));
        assert!(offset_of!(MusicRoom, wait_frames_count) < offset_of!(MusicRoom, enable_input));
        assert!(offset_of!(MusicRoom, enable_input) < offset_of!(MusicRoom, cursor));
        assert!(offset_of!(MusicRoom, cursor) < offset_of!(MusicRoom, selected_song_index));
        assert!(offset_of!(MusicRoom, selected_song_index) < offset_of!(MusicRoom, listing_offset));
        assert!(offset_of!(MusicRoom, listing_offset) < offset_of!(MusicRoom, num_descriptors));
        assert!(offset_of!(MusicRoom, num_descriptors) < offset_of!(MusicRoom, track_descriptors));
        assert!(offset_of!(MusicRoom, track_descriptors) < offset_of!(MusicRoom, main_vm));
        assert!(offset_of!(MusicRoom, main_vm) < offset_of!(MusicRoom, title_sprites));
        assert!(offset_of!(MusicRoom, title_sprites) < offset_of!(MusicRoom, description_sprites));
    }

    #[test]
    fn parse_musiccmt_reads_paths_titles_and_lines() {
        let data = b"@a.ogg\nATitle\nLine A1\nLine A2\n@b.ogg\nBTitle\nLine B1\nLine B2\n";
        let mut descriptors = vec![TrackDescriptor::default(); 32];
        let count = parse_musiccmt(data, &mut descriptors);
        assert_eq!(count, 2);
        assert_eq!(c_str_len(&descriptors[0].path), 5);
        assert_eq!(&descriptors[0].path[..5], b"a.ogg");
        assert_eq!(&descriptors[0].title[..6], b"ATitle");
        // The dead `while (*c == '\n' && *c == '\r')` in the original leaves
        // the first description line empty and shifts the text down a line.
        assert_eq!(descriptors[0].description_line_len(0), 0);
        assert_eq!(&descriptors[0].description[1][..7], b"Line A1");
        assert_eq!(&descriptors[0].description[2][..7], b"Line A2");
        assert_eq!(&descriptors[1].path[..5], b"b.ogg");
        assert_eq!(&descriptors[1].title[..6], b"BTitle");
        assert_eq!(descriptors[1].description_line_len(0), 0);
        assert_eq!(&descriptors[1].description[1][..7], b"Line B1");
    }

    #[test]
    fn input_enable_opens_after_eight_frames() {
        let mut room = MusicRoom::default();
        assert_eq!(check_input_enable(&mut room), ZunResult::ZunSuccess);
        assert_eq!(room.enable_input, FALSE);
        room.wait_frames_count = 8;
        let _ = check_input_enable(&mut room);
        assert_eq!(room.enable_input, TRUE);
    }

    #[test]
    fn music_room_on_update_makes_progress_without_hanging() {
        let mut room = MusicRoom::default();
        assert_eq!(
            music_room_on_update(&mut room),
            ChainCallbackResult::Continue
        );
        assert_eq!(room.enable_input, FALSE);
        assert_eq!(room.wait_frames_count, 1);

        for _ in 0..7 {
            assert_eq!(
                music_room_on_update(&mut room),
                ChainCallbackResult::Continue
            );
        }
        assert_eq!(room.wait_frames_count, 8);
        assert_eq!(
            music_room_on_update(&mut room),
            ChainCallbackResult::Continue
        );
        assert_eq!(room.enable_input, TRUE);
    }

    #[cfg(target_pointer_width = "32")]
    #[test]
    fn original_sizes() {
        assert_eq!(size_of::<TrackDescriptor>(), 0x272);
        assert_eq!(size_of::<MusicRoom>(), 0x3434);
    }
}
