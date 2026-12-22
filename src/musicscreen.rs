//! `musicscreen.h` / `musicscreen.cpp` — the music room menu and the
//! `data/musiccmt.txt` parser.

#![allow(non_snake_case)]

use std::ptr;

use crate::compat::{BOOL, FALSE, TRUE};
use crate::core::{button, func_chain, was_pressed, ChainCallbackResult, ChainElem, ZunResult};
use crate::core::{
    COLOR_GREY, COLOR_MUSIC_ROOM_SONG_DESC_SHADOW, COLOR_MUSIC_ROOM_SONG_DESC_TEXT,
    COLOR_MUSIC_ROOM_SONG_TITLE_SHADOW, COLOR_MUSIC_ROOM_SONG_TITLE_TEXT, COLOR_WHITE,
};

use crate::spriteengine::anm_idx::{
    AnmFileIdx, AnmScriptText, ANM_OFFSET_MUSIC00, ANM_OFFSET_MUSIC01, ANM_OFFSET_MUSIC02,
};
use crate::spriteengine::anm_vm::{AnmVm, AnmVmAnchor};
use crate::game::shims::{SUPERVISOR_STATE_MAINMENU, TEXT_RIGHT_ARROW};
use crate::spriteengine::anm_manager;
use crate::system::supervisor::with_supervisor as supervisor;
use crate::ascii::with_ascii_manager as ascii_manager;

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

/// `struct MusicScreen` (0x3434 bytes on the original 32-bit build).
#[repr(C)]
pub struct MusicScreen {
    pub calc_chain: *mut ChainElem,
    pub draw_chain: *mut ChainElem,
    pub wait_frames_count: i32,
    pub enable_input: BOOL,
    pub cursor: i32,
    pub selected_song_index: i32,
    pub listing_offset: i32,
    pub num_descriptors: i32,
    pub track_descriptors: Option<Box<[TrackDescriptor; 32]>>,
    pub main_vm: [AnmVm; 1],
    pub title_sprites: [AnmVm; 32],
    pub description_sprites: [AnmVm; 16],
}

impl Default for MusicScreen {
    /// `MusicScreen()` — `ZERO_MEMORY(this)`.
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
            track_descriptors: None,
            main_vm: [AnmVm::ZERO; 1],
            title_sprites: [AnmVm::ZERO; 32],
            description_sprites: [AnmVm::ZERO; 16],
        }
    }
}

/// Gensokyo-era name for the Cirno `MusicScreen` type.
pub type MusicRoom = MusicScreen;

// `static MusicScreen g_MusicScreen;`
thread_local! {
    static G_MUSIC_ROOM: std::cell::RefCell<MusicScreen> =
        std::cell::RefCell::new(MusicScreen::default());
}

fn with_music_screen<R>(f: impl FnOnce(&mut MusicScreen) -> R) -> R {
    G_MUSIC_ROOM.with(|m| f(&mut m.borrow_mut()))
}

/// `int MusicScreen::UpdateIntro()`
#[must_use]
pub fn UpdateIntro(music_room: &mut MusicScreen) -> ZunResult {
    if music_room.wait_frames_count >= 8 {
        music_room.enable_input = TRUE;
    }
    ZunResult::ZunSuccess
}

/// Shared implementation of the description refresh used by both
/// `ProcessInput` and `MusicRoom_AddedCallback`.
///
/// The C++ `AddedCallback` quirk tests line length on the selected track but
/// copies bytes from `trackDescriptors[0]`; `ProcessInput` uses one track for
/// both. Passing them separately preserves both paths.
fn refresh_description_lines(
    music_room: &mut MusicScreen,
    length_descriptor: &TrackDescriptor,
    source_descriptor: &TrackDescriptor,
) {
    for i in 0..music_room.description_sprites.len() {
        let mut line_char_buffer = [0u8; LINE_BUFFER_LENGTH];
        let line = i / 2;

        if i % 2 == 0 || length_descriptor.description_line_len(line) > DESCRIPTION_LINE_LENGTH {
            let source = &source_descriptor.description[line];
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
            let text = crate::compat::decode_shift_jis(&line_char_buffer);
            anm_manager(|m| {
                m.draw_text_to_texture_left(
                    vm,
                    COLOR_MUSIC_ROOM_SONG_DESC_TEXT,
                    COLOR_MUSIC_ROOM_SONG_DESC_SHADOW,
                    &text,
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

/// `int MusicScreen::UpdateList()`
#[must_use]
pub fn UpdateList(music_room: &mut MusicScreen) -> BOOL {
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
        let descriptor = music_room
            .track_descriptors
            .as_deref()
            .and_then(|descs| usize::try_from(music_room.selected_song_index).ok().and_then(|idx| descs.get(idx)))
            .copied();
        if let Some(descriptor) = descriptor {
            let len = descriptor
                .path
                .iter()
                .position(|&b| b == 0)
                .unwrap_or(descriptor.path.len());
            let path = crate::compat::decode_shift_jis(&descriptor.path[..len]);
            let _ = crate::system::supervisor::play_audio(&path);
            refresh_description_lines(music_room, &descriptor, &descriptor);
        }
    }

    if was_pressed(button::TH_BUTTON_RETURNMENU) {
        supervisor(|s| s.cur_state = SUPERVISOR_STATE_MAINMENU);
        return TRUE;
    }

    FALSE
}

/// `int MusicScreen::OnUpdate(MusicScreen *screen)`
#[must_use]
pub fn OnUpdate(music_room: &mut MusicScreen) -> ChainCallbackResult {
    let old_input_setting = music_room.enable_input;
    loop {
        if music_room.enable_input == FALSE {
            if UpdateIntro(music_room) == ZunResult::ZunSuccess {
                break;
            }
            continue;
        }

        if UpdateList(music_room) != FALSE {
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

extern "C" fn music_room_on_update_chain(_arg: *mut crate::compat::c_void) -> ChainCallbackResult {
    with_music_screen(OnUpdate)
}

/// `int MusicScreen::OnDraw(MusicScreen *screen)`
#[must_use]
pub fn OnDraw(music_room: &mut MusicScreen) -> ChainCallbackResult {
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
            ascii_manager(|m| m.add_bytes(&text_pos, &right_arrow_str));
        }

        text_pos.x += 15.0;
        ascii_manager(|m| {
            m.add_format_text(
                &text_pos,
                "%2d.",
                &[crate::ui::shims::FormatArg::from(i + 1)],
            )
        });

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

extern "C" fn music_room_on_draw_chain(_arg: *mut crate::compat::c_void) -> ChainCallbackResult {
    with_music_screen(OnDraw)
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

        for desc_line in &mut descriptor.description {
            if offset >= data.len() || data[offset] == b'@' {
                break;
            }

            *desc_line = [0; DESCRIPTION_SLOT_LENGTH];
            char_index = 0;
            while offset < data.len() && data[offset] != b'\n' && data[offset] != b'\r' {
                write_byte(desc_line, char_index, data[offset]);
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

/// `int MusicScreen::AddedCallback(MusicScreen *screen)`
#[must_use]
pub fn AddedCallback(music_room: &mut MusicScreen) -> ZunResult {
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

    let mut descriptors = Box::new([TrackDescriptor::default(); 32]);
    let num_descriptors = parse_musiccmt(&data, descriptors.as_mut_slice());
    music_room.num_descriptors = num_descriptors;

    for i in 0..music_room.num_descriptors.max(0) as usize {
        let Some(vm) = music_room.title_sprites.get_mut(i) else {
            break;
        };
        let Some(descriptor) = descriptors.get(i) else {
            break;
        };
        let sprite = ANM_OFFSET_MUSIC01 + i as i32;
        anm_manager(|m| m.set_new_sprite(vm, sprite));
        let title_len = c_str_len(&descriptor.title);
        let title = crate::compat::decode_shift_jis(&descriptor.title[..title_len]);
        anm_manager(|m| {
            m.draw_text_to_texture_left(
                vm,
                COLOR_MUSIC_ROOM_SONG_TITLE_TEXT,
                COLOR_MUSIC_ROOM_SONG_TITLE_SHADOW,
                &title,
            )
        });
        vm.pos.x = 93.0;
        vm.pos.y = 104.0 + ((i as i32 + 1) * 18) as f32 - 20.0;
        vm.pos.z = 0.0;
        vm.flags.set_anchor(AnmVmAnchor::AnmVmAnchorTopLeft);
    }

    // Two sprites are used for each line, with a split at the 32nd byte.
    for (i, vm) in music_room.description_sprites.iter_mut().enumerate() {
        let sprite = AnmScriptText::MUSIC_ROOM_DESC + i as i32;
        anm_manager(|m| m.set_new_sprite(vm, sprite));
    }
    let selected_idx = usize::try_from(music_room.selected_song_index)
        .ok()
        .filter(|&idx| idx < music_room.num_descriptors.max(0) as usize)
        .unwrap_or(0);
    if let (Some(length_descriptor), Some(source_descriptor)) =
        (descriptors.get(selected_idx), descriptors.first())
    {
        refresh_description_lines(music_room, length_descriptor, source_descriptor);
    }
    music_room.track_descriptors = Some(descriptors);

    // `data` is dropped here, matching the C++ `ZUN_FREE(fileBase)`.
    ZunResult::ZunSuccess
}

extern "C" fn music_room_added_callback_chain(_arg: *mut crate::compat::c_void) -> ZunResult {
    with_music_screen(AddedCallback)
}

/// `int MusicScreen::DeletedCallback(MusicScreen *screen)`
#[must_use]
pub fn DeletedCallback(music_room: &mut MusicScreen) -> ZunResult {
    music_room.track_descriptors = None;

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

extern "C" fn music_room_deleted_callback_chain(_arg: *mut crate::compat::c_void) -> ZunResult {
    with_music_screen(DeletedCallback)
}

/// `int MusicScreen::RegisterChain()`
#[must_use]
pub fn RegisterChain() -> ZunResult {
    // `ZERO_MEMORY(musicRoom)` before creating the chain elements.
    with_music_screen(|room| {
        *room = MusicScreen::default();
    });

    let calc = func_chain().create_elem_with(
        music_room_on_update_chain,
        std::ptr::null_mut(),
        Some(music_room_added_callback_chain),
        Some(music_room_deleted_callback_chain),
    );
    let draw = func_chain().create_elem(music_room_on_draw_chain);
    with_music_screen(|room| {
        room.calc_chain = calc;
    });

    if func_chain().add_to_calc_chain(calc, crate::core::TH_CHAIN_PRIO_CALC_MAINMENU)
        != ZunResult::ZunSuccess
    {
        return ZunResult::ZunError;
    }

    with_music_screen(|room| {
        room.draw_chain = draw;
    });
    func_chain().add_to_draw_chain(draw, crate::core::TH_CHAIN_PRIO_DRAW_MAINMENU);

    ZunResult::ZunSuccess
}

/// Gensokyo-era function names kept as compatibility aliases.
pub fn check_input_enable(music_room: &mut MusicScreen) -> ZunResult {
    UpdateIntro(music_room)
}

pub fn process_input(music_room: &mut MusicScreen) -> BOOL {
    UpdateList(music_room)
}

pub fn music_room_on_update(music_room: &mut MusicScreen) -> ChainCallbackResult {
    OnUpdate(music_room)
}

pub fn music_room_on_draw(music_room: &mut MusicScreen) -> ChainCallbackResult {
    OnDraw(music_room)
}

pub fn music_room_added_callback(music_room: &mut MusicScreen) -> ZunResult {
    AddedCallback(music_room)
}

pub fn music_room_deleted_callback(music_room: &mut MusicScreen) -> ZunResult {
    DeletedCallback(music_room)
}

pub fn music_room_register_chain() -> ZunResult {
    RegisterChain()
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
        assert_eq!(c_str_len(b"ab"), 2);
    }

    #[test]
    fn field_order() {
        assert_eq!(offset_of!(TrackDescriptor, path), 0);
        assert!(offset_of!(TrackDescriptor, path) < offset_of!(TrackDescriptor, title));
        assert!(offset_of!(TrackDescriptor, title) < offset_of!(TrackDescriptor, description));
        assert_eq!(offset_of!(MusicScreen, calc_chain), 0);
        assert!(offset_of!(MusicScreen, calc_chain) < offset_of!(MusicScreen, draw_chain));
        assert!(offset_of!(MusicScreen, draw_chain) < offset_of!(MusicScreen, wait_frames_count));
        assert!(offset_of!(MusicScreen, wait_frames_count) < offset_of!(MusicScreen, enable_input));
        assert!(offset_of!(MusicScreen, enable_input) < offset_of!(MusicScreen, cursor));
        assert!(offset_of!(MusicScreen, cursor) < offset_of!(MusicScreen, selected_song_index));
        assert!(offset_of!(MusicScreen, selected_song_index) < offset_of!(MusicScreen, listing_offset));
        assert!(offset_of!(MusicScreen, listing_offset) < offset_of!(MusicScreen, num_descriptors));
        assert!(offset_of!(MusicScreen, num_descriptors) < offset_of!(MusicScreen, track_descriptors));
        assert!(offset_of!(MusicScreen, track_descriptors) < offset_of!(MusicScreen, main_vm));
        assert!(offset_of!(MusicScreen, main_vm) < offset_of!(MusicScreen, title_sprites));
        assert!(offset_of!(MusicScreen, title_sprites) < offset_of!(MusicScreen, description_sprites));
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
        let mut room = MusicScreen::default();
        assert_eq!(UpdateIntro(&mut room), ZunResult::ZunSuccess);
        assert_eq!(room.enable_input, FALSE);
        room.wait_frames_count = 8;
        let _ = UpdateIntro(&mut room);
        assert_eq!(room.enable_input, TRUE);
    }

    #[test]
    fn music_room_on_update_makes_progress_without_hanging() {
        let mut room = MusicScreen::default();
        assert_eq!(
            OnUpdate(&mut room),
            ChainCallbackResult::Continue
        );
        assert_eq!(room.enable_input, FALSE);
        assert_eq!(room.wait_frames_count, 1);

        for _ in 0..7 {
            assert_eq!(
                OnUpdate(&mut room),
                ChainCallbackResult::Continue
            );
        }
        assert_eq!(room.wait_frames_count, 8);
        assert_eq!(
            OnUpdate(&mut room),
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
