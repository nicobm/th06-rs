//! `Ending.hpp` / `Ending.cpp` — the staff-roll script interpreter, fade
//! effects, ending selection and chain registration.
//!
//! The 0x1170-byte struct is mirrored with `#[repr(C)]`. Opcode values and
//! control flow (including skips and `z` errors) are preserved; ANM/D3D/audio
//! calls use the no-op shims in [`super::shims`].
//! TODO(port): real `AnmManager`, `SoundPlayer`, `GameManager`, `Supervisor`
//! and `ScreenEffect` implementations.

use std::ffi::{c_char, c_void};
use std::ptr;

use crate::compat::{BOOL, D3DCOLOR, FALSE, TRUE};
use crate::core::{
    button, func_chain, is_pressed, ramp_down, ramp_up, was_pressed, ChainCallbackResult,
    ChainElem, Float2, FloatRect, ZunResult, ZunTimer, COLOR_BLACK, COLOR_END_TEXT_SHADOW,
    COLOR_TRANSPARENT, COLOR_WHITE, TH_CHAIN_PRIO_CALC_ENDING, TH_CHAIN_PRIO_DRAW_ENDING,
};
use crate::game::{AnmFileIdx, AnmScriptText, AnmVm, ANM_OFFSET_STAFF01};

use super::shims::{
    self, anm_manager, game_manager, global_mut, supervisor, Global, ALL_CLEARED, ED_PBG3_INDEX,
    GAME_WINDOW_HEIGHT, GAME_WINDOW_WIDTH, TH_ED_DAT_FILE,
};

// C++ `ZUN_ASSERT_TYPE(Ending, 0x1170, 4)`.
#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<Ending>() == 0x1170);

pub const END_READ_OPCODE: u8 = b'@';
pub const SPRITES_PER_LINE_GROUP: usize = 2;
pub const END_VM_COUNT: usize = 16;

/// `enum EndingFadeType`
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndingFadeType {
    NoFade = 0,
    FadeInBlack = 1,
    FadeOutBlack = 2,
    FadeInWhite = 3,
    FadeOutWhite = 4,
}

/// `enum EndOpcode` — values are ASCII character literals.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndOpcode {
    FadeInBlack = b'0' as i32,
    FadeOutBlack = b'1' as i32,
    FadeInWhite = b'2' as i32,
    FadeOutWhite = b'3' as i32,
    AnmSetSlot = b'a' as i32,
    Background = b'b' as i32,
    TextColor = b'c' as i32,
    Music = b'm' as i32,
    WaitClear = b'r' as i32,
    SetDelay = b's' as i32,
    BackgroundScrollSet = b'v' as i32,
    Wait = b'w' as i32,
    EndDelete = b'z' as i32,
    EndSwitch = b'F' as i32,
    MusicFadeOut = b'M' as i32,
    Clear = b'R' as i32,
    BackgroundScroll = b'V' as i32,
}

impl EndOpcode {
    fn try_from_byte(byte: u8) -> Option<Self> {
        let all: [EndOpcode; 17] = [
            Self::FadeInBlack,
            Self::FadeOutBlack,
            Self::FadeInWhite,
            Self::FadeOutWhite,
            Self::AnmSetSlot,
            Self::Background,
            Self::TextColor,
            Self::Music,
            Self::WaitClear,
            Self::SetDelay,
            Self::BackgroundScrollSet,
            Self::Wait,
            Self::EndDelete,
            Self::EndSwitch,
            Self::MusicFadeOut,
            Self::Clear,
            Self::BackgroundScroll,
        ];
        all.into_iter().find(|op| *op as u8 == byte)
    }
}

/// `struct Ending` (0x1170 bytes on the original 32-bit build).
#[repr(C)]
#[derive(Debug)]
pub struct Ending {
    pub calc_chain: *mut ChainElem,
    pub draw_chain: *mut ChainElem,
    pub background_pos: Float2,
    pub background_scroll_speed: f32,
    pub vms: [AnmVm; END_VM_COUNT],
    pub end_file_data: *mut u8,
    pub has_seen_ending: BOOL,
    pub script_time: ZunTimer,
    pub pause_timer: ZunTimer,
    pub clear_timer: ZunTimer,
    pub min_wait_clear_frames: i32,
    pub min_wait_pause_frames: i32,
    pub long_delay: i32,
    pub short_delay: i32,
    /// `unreferenced_fields(0x4)` in the C++ struct.
    pub unreferenced: [u8; 4],
    pub text_line: i32,
    pub text_color: D3DCOLOR,
    pub fade_color: D3DCOLOR,
    pub fade_timer: i32,
    pub fade_duration: i32,
    pub fade_type: EndingFadeType,
    pub end_file_data_ptr: *const c_char,
}

impl Default for Ending {
    fn default() -> Self {
        Self {
            calc_chain: ptr::null_mut(),
            draw_chain: ptr::null_mut(),
            background_pos: Float2 { x: 0.0, y: 0.0 },
            background_scroll_speed: 0.0,
            vms: std::array::from_fn(|_| AnmVm::new()),
            end_file_data: ptr::null_mut(),
            has_seen_ending: FALSE,
            script_time: ZunTimer::new(),
            pause_timer: ZunTimer::new(),
            clear_timer: ZunTimer::new(),
            min_wait_clear_frames: 0,
            min_wait_pause_frames: 0,
            long_delay: 8,
            short_delay: 0,
            unreferenced: [0; 4],
            text_line: 0,
            text_color: 0,
            fade_color: 0,
            fade_timer: 0,
            fade_duration: 0,
            fade_type: EndingFadeType::NoFade,
            end_file_data_ptr: ptr::null(),
        }
    }
}

struct EndingState {
    ending: Option<Box<Ending>>,
    /// Owns the bytes that `endFileData` / `endFileDataPtr` point into.
    end_file_buffer: Option<Box<[u8]>>,
}

impl EndingState {
    fn new() -> Self {
        Self {
            ending: None,
            end_file_buffer: None,
        }
    }
}

thread_local! {
    static ENDING_STATE: Global<EndingState> = Global::new(EndingState::new());
}

fn state() -> &'static mut EndingState {
    global_mut(&ENDING_STATE)
}

// ---------------------------------------------------------------------------
// Script-reading helpers.
// ---------------------------------------------------------------------------

/// `atoi` over a NUL-terminated parameter, bounded so a corrupt file cannot
/// walk off the end of its buffer.
fn atoi_ptr(ptr: *const c_char) -> i32 {
    let bytes = cstr_bytes(ptr);
    let mut i = 0usize;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    let mut sign = 1i32;
    if i < bytes.len() && (bytes[i] == b'-' || bytes[i] == b'+') {
        if bytes[i] == b'-' {
            sign = -1;
        }
        i += 1;
    }
    let mut value = 0i32;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        value = value
            .wrapping_mul(10)
            .wrapping_add((bytes[i] - b'0') as i32);
        i += 1;
    }
    sign * value
}

fn cstr_bytes(ptr: *const c_char) -> &'static [u8] {
    if ptr.is_null() {
        return &[];
    }
    // SAFETY: the pointer comes from the boxed end-file buffer, which is
    // NUL-terminated by `load_ending`; the 1 MiB bound stops runaway scans.
    unsafe {
        let mut len = 0usize;
        while len < 0x10_0000 && *ptr.add(len) != 0 {
            len += 1;
        }
        std::slice::from_raw_parts(ptr as *const u8, len)
    }
}

fn byte_at(ptr: *const c_char) -> u8 {
    if ptr.is_null() {
        0
    } else {
        // SAFETY: `ptr` comes from the NUL-terminated end-file buffer.
        unsafe { *ptr as u8 }
    }
}

fn advance_while_line_end(ending: &mut Ending) {
    while matches!(byte_at(ending.end_file_data_ptr), b'\n' | b'\r') {
        // SAFETY: pointer stays inside the NUL-terminated end-file buffer.
        unsafe {
            ending.end_file_data_ptr = ending.end_file_data_ptr.add(1);
        }
    }
}

fn skip_to_next_line(ending: &mut Ending) {
    while !matches!(byte_at(ending.end_file_data_ptr), b'\n' | b'\r' | 0) {
        // SAFETY: see `advance_while_line_end`.
        unsafe {
            ending.end_file_data_ptr = ending.end_file_data_ptr.add(1);
        }
    }
    advance_while_line_end(ending);
}

/// Clears every VM script id, as the `CLEAR` opcode does.
fn clear_all_scripts(ending: &mut Ending) {
    for vm in ending.vms.iter_mut() {
        // NOTE: normally 0 is a valid script ID; kept from C++.
        vm.script_id = 0;
    }
}

/// `hasSeenEnding` lookup shared by the `F` opcode and the added callback.
fn all_cleared() -> BOOL {
    let gm = game_manager();
    for shottype in 0..4 {
        for difficulty in 0..4 {
            let clrd = &gm.clrd[shottype];
            if clrd.stages_cleared_without_continues[difficulty] == ALL_CLEARED as u8
                || clrd.stages_cleared[difficulty] == ALL_CLEARED as u8
            {
                return TRUE;
            }
        }
    }
    FALSE
}

impl Ending {
    /// `ReadEndFileParameter` — `atoi`, then skip the string and its NULs.
    pub fn read_end_file_parameter(&mut self) -> i32 {
        let result = atoi_ptr(self.end_file_data_ptr);
        while byte_at(self.end_file_data_ptr) != 0 {
            // SAFETY: the pointer stays inside the NUL-terminated buffer.
            unsafe {
                self.end_file_data_ptr = self.end_file_data_ptr.add(1);
            }
        }
        while byte_at(self.end_file_data_ptr) == 0 {
            // SAFETY: see above; the buffer has two trailing NUL bytes.
            unsafe {
                self.end_file_data_ptr = self.end_file_data_ptr.add(1);
            }
        }
        result
    }

    /// `FadingEffect`
    pub fn fading_effect(&mut self) {
        let rect = FloatRect {
            left: 0.0,
            top: 0.0,
            right: GAME_WINDOW_WIDTH as f32,
            bottom: GAME_WINDOW_HEIGHT as f32,
        };
        match self.fade_type {
            EndingFadeType::FadeInBlack | EndingFadeType::FadeInWhite => {
                if self.fade_timer >= self.fade_duration {
                    self.fade_type = EndingFadeType::NoFade;
                    self.fade_color = COLOR_TRANSPARENT;
                } else {
                    let alpha =
                        ramp_down(255.0, self.fade_timer as f32, self.fade_duration as f32) as u32;
                    self.fade_color = crate::core::color_set_alpha(
                        if self.fade_type == EndingFadeType::FadeInBlack {
                            COLOR_BLACK
                        } else {
                            COLOR_WHITE
                        },
                        alpha,
                    );
                    self.fade_timer += 1;
                }
            }
            EndingFadeType::FadeOutBlack | EndingFadeType::FadeOutWhite => {
                let color = if self.fade_type == EndingFadeType::FadeOutBlack {
                    COLOR_BLACK
                } else {
                    COLOR_WHITE
                };
                if self.fade_timer >= self.fade_duration {
                    self.fade_color = color;
                } else {
                    let alpha =
                        ramp_up(255.0, self.fade_timer as f32, self.fade_duration as f32) as u32;
                    self.fade_color = crate::core::color_set_alpha(color, alpha);
                    self.fade_timer += 1;
                }
            }
            EndingFadeType::NoFade => self.fade_color = COLOR_TRANSPARENT,
        }
        if self.fade_color & crate::core::COLOR_ALPHA_MASK != COLOR_TRANSPARENT {
            shims::screen_effect_draw_rect(&rect, self.fade_color);
        }
    }

    /// `ParseEndFile` — the ending script VM.
    pub fn parse_end_file(&mut self) -> ZunResult {
        let mut text_buffer = [0u8; 38];
        let mut first_line_displayed = FALSE;
        let mut characters_read = 0i32;

        if self.clear_timer > 0 {
            self.clear_timer -= 1;
            if self.min_wait_clear_frames != 0 {
                self.min_wait_clear_frames -= 1;
            } else if was_pressed(button::TH_BUTTON_SELECTMENU)
                || (self.has_seen_ending != FALSE && is_pressed(button::TH_BUTTON_SKIP))
            {
                self.clear_timer.set_current(0);
            }
            if self.clear_timer <= 0 {
                for vm in self.vms.iter_mut() {
                    *vm = AnmVm::new();
                }
                self.text_line = 0;
            } else {
                return self.break_parser();
            }
        }
        if self.pause_timer > 0 {
            self.pause_timer -= 1;
            if self.min_wait_pause_frames != 0 {
                self.min_wait_pause_frames -= 1;
            } else if was_pressed(button::TH_BUTTON_SELECTMENU)
                || (self.has_seen_ending != FALSE && is_pressed(button::TH_BUTTON_SKIP))
            {
                self.pause_timer.set_current(0);
            }
            return self.break_parser();
        }

        'parser: loop {
            match byte_at(self.end_file_data_ptr) {
                END_READ_OPCODE => {
                    // SAFETY: inside the NUL-terminated end-file buffer.
                    unsafe {
                        self.end_file_data_ptr = self.end_file_data_ptr.add(1);
                    }
                    let opcode = byte_at(self.end_file_data_ptr);
                    match EndOpcode::try_from_byte(opcode) {
                        Some(EndOpcode::Background) => {
                            let path = cstr_bytes(unsafe { self.end_file_data_ptr.add(1) });
                            let path = String::from_utf8_lossy(path);
                            if anm_manager().load_surface(0, &path) != ZunResult::ZunSuccess {
                                return ZunResult::ZunError;
                            }
                        }
                        Some(EndOpcode::AnmSetSlot) => {
                            unsafe {
                                self.end_file_data_ptr = self.end_file_data_ptr.add(1);
                            }
                            let vm_index = self.read_end_file_parameter() as usize;
                            let script_id = self.read_end_file_parameter();
                            let sprite_id = self.read_end_file_parameter();
                            if vm_index < END_VM_COUNT {
                                let anm = anm_manager();
                                anm.set_new_script(
                                    &mut self.vms[vm_index],
                                    ANM_OFFSET_STAFF01 + script_id,
                                );
                                anm.set_sprite(
                                    &mut self.vms[vm_index],
                                    ANM_OFFSET_STAFF01 + sprite_id,
                                );
                            }
                        }
                        Some(EndOpcode::BackgroundScroll) => {
                            unsafe {
                                self.end_file_data_ptr = self.end_file_data_ptr.add(1);
                            }
                            let distance = self.read_end_file_parameter() as f32;
                            let duration = self.read_end_file_parameter() as f32;
                            self.background_scroll_speed = distance / duration;
                        }
                        Some(EndOpcode::BackgroundScrollSet) => {
                            unsafe {
                                self.end_file_data_ptr = self.end_file_data_ptr.add(1);
                            }
                            self.background_pos.y = self.read_end_file_parameter() as f32;
                        }
                        Some(EndOpcode::EndSwitch) => {
                            let path = cstr_bytes(unsafe { self.end_file_data_ptr.add(1) });
                            let path = String::from_utf8_lossy(path);
                            if self.load_ending(&path) != ZunResult::ZunSuccess {
                                return ZunResult::ZunError;
                            }
                            characters_read = 0;
                            first_line_displayed = FALSE;
                            if all_cleared() != FALSE {
                                self.has_seen_ending = TRUE;
                            }
                            // C++ falls through into `CLEAR`.
                            clear_all_scripts(self);
                            skip_to_next_line(self);
                            continue 'parser;
                        }
                        Some(EndOpcode::Clear) => clear_all_scripts(self),
                        Some(EndOpcode::Music) => {
                            let path = cstr_bytes(unsafe { self.end_file_data_ptr.add(1) });
                            let path = String::from_utf8_lossy(path);
                            supervisor().play_audio(&path);
                        }
                        Some(EndOpcode::MusicFadeOut) => {
                            unsafe {
                                self.end_file_data_ptr = self.end_file_data_ptr.add(1);
                            }
                            let frames = self.read_end_file_parameter() as f32;
                            supervisor().fade_out_music(frames);
                        }
                        Some(EndOpcode::SetDelay) => {
                            unsafe {
                                self.end_file_data_ptr = self.end_file_data_ptr.add(1);
                            }
                            self.long_delay = self.read_end_file_parameter();
                            self.short_delay = self.read_end_file_parameter();
                        }
                        Some(EndOpcode::TextColor) => {
                            unsafe {
                                self.end_file_data_ptr = self.end_file_data_ptr.add(1);
                            }
                            self.text_color = self.read_end_file_parameter() as u32;
                        }
                        Some(EndOpcode::WaitClear) => {
                            unsafe {
                                self.end_file_data_ptr = self.end_file_data_ptr.add(1);
                            }
                            let clear = self.read_end_file_parameter();
                            self.clear_timer.set_current(clear);
                            self.min_wait_clear_frames = self.read_end_file_parameter();
                            skip_to_next_line(self);
                            return self.break_parser();
                        }
                        Some(EndOpcode::Wait) => {
                            unsafe {
                                self.end_file_data_ptr = self.end_file_data_ptr.add(1);
                            }
                            let pause = self.read_end_file_parameter();
                            self.pause_timer.set_current(pause);
                            self.min_wait_pause_frames = self.read_end_file_parameter();
                            skip_to_next_line(self);
                            return self.break_parser();
                        }
                        Some(EndOpcode::FadeInBlack) => {
                            unsafe {
                                self.end_file_data_ptr = self.end_file_data_ptr.add(1);
                            }
                            self.fade_type = EndingFadeType::FadeInBlack;
                            self.fade_timer = 0;
                            self.fade_duration = self.read_end_file_parameter();
                        }
                        Some(EndOpcode::FadeOutBlack) => {
                            unsafe {
                                self.end_file_data_ptr = self.end_file_data_ptr.add(1);
                            }
                            self.fade_type = EndingFadeType::FadeOutBlack;
                            self.fade_timer = 0;
                            self.fade_duration = self.read_end_file_parameter();
                        }
                        Some(EndOpcode::FadeInWhite) => {
                            unsafe {
                                self.end_file_data_ptr = self.end_file_data_ptr.add(1);
                            }
                            self.fade_type = EndingFadeType::FadeInWhite;
                            self.fade_timer = 0;
                            self.fade_duration = self.read_end_file_parameter();
                        }
                        Some(EndOpcode::FadeOutWhite) => {
                            unsafe {
                                self.end_file_data_ptr = self.end_file_data_ptr.add(1);
                            }
                            self.fade_type = EndingFadeType::FadeOutWhite;
                            self.fade_timer = 0;
                            self.fade_duration = self.read_end_file_parameter();
                        }
                        Some(EndOpcode::EndDelete) => return ZunResult::ZunError,
                        None => {}
                    }
                    skip_to_next_line(self);
                }
                0 | b'\n' | b'\r' => {
                    if characters_read != 0 {
                        let index = first_line_displayed as usize
                            + self.text_line as usize * SPRITES_PER_LINE_GROUP;
                        if index < END_VM_COUNT {
                            let anm = anm_manager();
                            anm.set_script(
                                &mut self.vms[index],
                                AnmScriptText::ENDING_TEXT + index as i32,
                            );
                            anm.draw_text_to_texture_left(
                                &mut self.vms[index],
                                self.text_color,
                                COLOR_END_TEXT_SHADOW,
                                &text_buffer[..characters_read as usize],
                            );
                        }
                    }
                    advance_while_line_end(self);
                    if is_pressed(button::TH_BUTTON_SELECTMENU) {
                        self.pause_timer.set_current(self.short_delay);
                        self.min_wait_pause_frames = self.short_delay;
                    } else {
                        self.pause_timer.set_current(self.long_delay);
                        self.min_wait_pause_frames = self.long_delay;
                    }
                    self.text_line += 1;
                    return self.break_parser();
                }
                _ => {
                    // SAFETY: the pointer is inside the end-file buffer and
                    // two NUL bytes follow its last character.
                    unsafe {
                        text_buffer[characters_read as usize] = *self.end_file_data_ptr as u8;
                        text_buffer[characters_read as usize + 1] =
                            *self.end_file_data_ptr.add(1) as u8;
                        self.end_file_data_ptr = self.end_file_data_ptr.add(2);
                    }
                    characters_read += 2;
                    if characters_read >= 32 {
                        let index = first_line_displayed as usize
                            + self.text_line as usize * SPRITES_PER_LINE_GROUP;
                        if index < END_VM_COUNT {
                            let anm = anm_manager();
                            anm.set_script(
                                &mut self.vms[index],
                                AnmScriptText::ENDING_TEXT + index as i32,
                            );
                            anm.draw_text_to_texture_left(
                                &mut self.vms[index],
                                self.text_color,
                                COLOR_END_TEXT_SHADOW,
                                &text_buffer[..characters_read as usize],
                            );
                        }
                        if first_line_displayed != FALSE {
                            return self.break_parser();
                        }
                        first_line_displayed = TRUE;
                        characters_read = 0;
                        text_buffer = [0u8; 38];
                    }
                }
            }
        }
    }

    fn break_parser(&mut self) -> ZunResult {
        self.script_time.tick();
        self.background_pos.y -= self.background_scroll_speed;
        if self.background_pos.y <= 0.0 {
            self.background_pos.y = 0.0;
            self.background_scroll_speed = 0.0;
        }
        ZunResult::ZunSuccess
    }

    /// `LoadEnding`
    pub fn load_ending(&mut self, end_file_path: &str) -> ZunResult {
        let mut bytes = match shims::file_bytes(end_file_path) {
            Some(bytes) => bytes,
            None => {
                // TODO(port): real `g_GameErrorContext.Log`.
                crate::core::GAME_ERROR_CONTEXT
                    .with(|ctx| ctx.borrow_mut().log("TH_ERR_ENDING_END_FILE_CORRUPTED"));
                return ZunResult::ZunError;
            }
        };
        // Two trailing NULs let `ReadEndFileParameter` skip past parameters.
        bytes.push(0);
        bytes.push(0);
        let boxed = bytes.into_boxed_slice();
        let ptr = boxed.as_ptr() as *mut u8;
        let store = state();
        let old = store.end_file_buffer.replace(boxed);
        drop(old);
        self.end_file_data = ptr;
        // `ptr` points into the freshly boxed NUL-terminated buffer.
        self.end_file_data_ptr = ptr as *const c_char;
        self.long_delay = 8;
        self.pause_timer.set_current(0);
        self.script_time.set_current(0);
        ZunResult::ZunSuccess
    }
}

// ---------------------------------------------------------------------------
// Chain callbacks and registration.
// ---------------------------------------------------------------------------

fn on_update(ending: &mut Ending) -> ChainCallbackResult {
    let mut frames_skipped = 0i32;
    loop {
        if ending.parse_end_file() != ZunResult::ZunSuccess {
            return ChainCallbackResult::ContinueAndRemoveJob;
        }
        for vm in ending.vms.iter_mut() {
            // NOTE: normally 0 is a valid script ID.
            if vm.script_id != 0 {
                let _ = anm_manager().run_anm(vm);
            }
        }
        if ending.has_seen_ending != FALSE
            && is_pressed(button::TH_BUTTON_SKIP)
            && frames_skipped < 4
        {
            frames_skipped += 1;
            continue;
        }
        return ChainCallbackResult::Continue;
    }
}

fn on_draw(ending: &mut Ending) -> ChainCallbackResult {
    anm_manager().copy_surface_to_back_buffer_rect(
        0,
        0,
        0,
        ending.background_pos.x,
        ending.background_pos.y,
        GAME_WINDOW_WIDTH,
        GAME_WINDOW_HEIGHT,
    );
    for vm in ending.vms.iter_mut() {
        // NOTE: normally 0 is a valid script ID.
        if vm.script_id != 0 {
            anm_manager().draw_2d(vm);
        }
    }
    ending.fading_effect();
    ChainCallbackResult::Continue
}

fn added(ending: &mut Ending) -> ZunResult {
    let _unused_shottype = game_manager().current_shottype();
    game_manager().is_game_completed = 1;
    supervisor().is_in_ending = TRUE;
    supervisor().load_pbg3(ED_PBG3_INDEX, TH_ED_DAT_FILE);
    let anm = anm_manager();
    anm.load_anm(
        AnmFileIdx::AnmFileStaff01 as i32,
        "data/staff01.anm",
        ANM_OFFSET_STAFF01,
    );
    anm.load_anm(
        AnmFileIdx::AnmFileStaff02 as i32,
        "data/staff02.anm",
        crate::game::ANM_OFFSET_STAFF02,
    );
    anm.load_anm(
        AnmFileIdx::AnmFileStaff03 as i32,
        "data/staff03.anm",
        crate::game::ANM_OFFSET_STAFF03,
    );
    anm.clear_texture();
    anm.clear_sprite();
    anm.clear_blend_mode();
    anm.clear_vertex_shader();

    let shottype = game_manager().current_shottype() as usize;
    ending.has_seen_ending = FALSE;
    let gm = game_manager();
    if gm.continues_used == 0 {
        if gm.clrd[shottype].stages_cleared_without_continues[gm.difficulty as usize]
            == ALL_CLEARED as u8
        {
            ending.has_seen_ending = TRUE;
        }
        gm.clrd[shottype].stages_cleared_without_continues[gm.difficulty as usize] =
            ALL_CLEARED as u8;
    } else {
        if gm.clrd[shottype].stages_cleared[gm.difficulty as usize] == ALL_CLEARED as u8 {
            ending.has_seen_ending = TRUE;
        }
    }
    gm.clrd[shottype].stages_cleared[gm.difficulty as usize] = ALL_CLEARED as u8;
    let character = gm.character;
    let shot_type = gm.shot_type;
    let difficulty = gm.difficulty;

    if difficulty == 0 || (game_manager().continues_used != 0) {
        let path = if character == 0 {
            "data/end00b.end"
        } else {
            "data/end10b.end"
        };
        if ending.load_ending(path) != ZunResult::ZunSuccess {
            return ZunResult::ZunError;
        }
    } else {
        let path = match (character, shot_type) {
            (0, 0) => "data/end00.end",
            (0, _) => "data/end01.end",
            (1, 0) => "data/end10.end",
            (1, _) => "data/end11.end",
            _ => "data/end00.end",
        };
        if ending.load_ending(path) != ZunResult::ZunSuccess {
            return ZunResult::ZunError;
        }
    }
    ZunResult::ZunSuccess
}

fn deleted(ending: &mut Ending) -> ZunResult {
    let anm = anm_manager();
    anm.unload_anm(AnmFileIdx::AnmFileStaff01 as i32);
    anm.unload_anm(AnmFileIdx::AnmFileStaff02 as i32);
    anm.unload_anm(AnmFileIdx::AnmFileStaff03 as i32);
    supervisor().cur_state = shims::SUPERVISOR_STATE_RESULTSCREEN_FROMGAME;
    anm.unload_surface(0);
    ending.end_file_data = ptr::null_mut();
    ending.end_file_data_ptr = ptr::null();
    state().end_file_buffer = None;
    func_chain().cut(ending.draw_chain);
    ending.draw_chain = ptr::null_mut();
    supervisor().is_in_ending = FALSE;
    supervisor().release_pbg3(ED_PBG3_INDEX);
    ZunResult::ZunSuccess
}

extern "C" fn on_update_cb(arg: *mut c_void) -> ChainCallbackResult {
    // SAFETY: `arg` was set to the boxed Ending in `ending_register_chain`.
    unsafe { on_update(&mut *(arg as *mut Ending)) }
}
extern "C" fn on_draw_cb(arg: *mut c_void) -> ChainCallbackResult {
    // SAFETY: see `on_update_cb`.
    unsafe { on_draw(&mut *(arg as *mut Ending)) }
}
extern "C" fn added_cb(arg: *mut c_void) -> ZunResult {
    // SAFETY: see `on_update_cb`.
    unsafe { added(&mut *(arg as *mut Ending)) }
}
extern "C" fn deleted_cb(arg: *mut c_void) -> ZunResult {
    // SAFETY: see `on_update_cb`.
    unsafe {
        let ending = &mut *(arg as *mut Ending);
        let result = deleted(ending);
        // `ZUN_DELETE(ending)` runs after the chain cut in the original.
        let _ = state().ending.take();
        result
    }
}

/// `Ending_RegisterChain`
pub fn ending_register_chain() -> ZunResult {
    let ending = Box::new(Ending::default());
    let ending = Box::into_raw(ending);
    state().ending = unsafe { Some(Box::from_raw(ending)) };
    // SAFETY: `state().ending` owns the boxed Ending; `ending` stays stable.
    unsafe {
        (*ending).calc_chain = func_chain().create_elem(on_update_cb);
        (*(*ending).calc_chain).arg = ending as *mut c_void;
        (*(*ending).calc_chain).added_callback = Some(added_cb);
        (*(*ending).calc_chain).deleted_callback = Some(deleted_cb);
        if func_chain().add_to_calc_chain((*ending).calc_chain, TH_CHAIN_PRIO_CALC_ENDING)
            != ZunResult::ZunSuccess
        {
            // `Box::from_raw` above would double-free if we kept the global
            // owner, so drop ownership here before returning the error.
            let _ = state().ending.take();
            return ZunResult::ZunError;
        }
        (*ending).draw_chain = func_chain().create_elem(on_draw_cb);
        (*(*ending).draw_chain).arg = ending as *mut c_void;
        let _ = func_chain().add_to_draw_chain((*ending).draw_chain, TH_CHAIN_PRIO_DRAW_ENDING);
    }
    ZunResult::ZunSuccess
}

#[cfg(test)]
mod tests {
    use std::mem::offset_of;

    use super::*;

    #[test]
    fn enum_values() {
        assert_eq!(EndingFadeType::NoFade as i32, 0);
        assert_eq!(EndingFadeType::FadeOutWhite as i32, 4);
        assert_eq!(EndOpcode::FadeInBlack as i32, b'0' as i32);
        assert_eq!(EndOpcode::EndDelete as i32, b'z' as i32);
        assert_eq!(EndOpcode::EndSwitch as i32, b'F' as i32);
        assert_eq!(EndOpcode::BackgroundScroll as i32, b'V' as i32);
        assert_eq!(EndOpcode::try_from_byte(b'a'), Some(EndOpcode::AnmSetSlot));
        assert_eq!(EndOpcode::try_from_byte(b'!'), None);
        assert_eq!(END_READ_OPCODE, b'@');
        assert_eq!(END_VM_COUNT, 16);
    }

    #[test]
    fn field_order() {
        assert_eq!(offset_of!(Ending, calc_chain), 0);
        assert!(offset_of!(Ending, background_pos) < offset_of!(Ending, background_scroll_speed));
        assert!(offset_of!(Ending, background_scroll_speed) < offset_of!(Ending, vms));
        assert!(offset_of!(Ending, vms) < offset_of!(Ending, end_file_data));
        assert!(offset_of!(Ending, end_file_data) < offset_of!(Ending, has_seen_ending));
        assert!(offset_of!(Ending, has_seen_ending) < offset_of!(Ending, script_time));
        assert!(offset_of!(Ending, script_time) < offset_of!(Ending, pause_timer));
        assert!(offset_of!(Ending, pause_timer) < offset_of!(Ending, clear_timer));
        assert!(offset_of!(Ending, long_delay) < offset_of!(Ending, short_delay));
        assert!(offset_of!(Ending, text_line) < offset_of!(Ending, text_color));
        assert!(offset_of!(Ending, text_color) < offset_of!(Ending, fade_color));
        assert!(offset_of!(Ending, fade_timer) < offset_of!(Ending, fade_duration));
        assert!(offset_of!(Ending, fade_type) < offset_of!(Ending, end_file_data_ptr));
    }

    #[cfg(target_pointer_width = "32")]
    #[test]
    fn original_size() {
        assert_eq!(std::mem::size_of::<Ending>(), 0x1170);
    }

    #[test]
    fn fade_ramps() {
        assert_eq!(ramp_down(255.0, 0.0, 8.0), 255.0);
        assert_eq!(ramp_down(255.0, 8.0, 8.0), 0.0);
        assert_eq!(ramp_up(255.0, 8.0, 8.0), 255.0);
    }

    #[test]
    fn atoi_prefix() {
        let bytes = b"42 7\0\0";
        assert_eq!(atoi_ptr(bytes.as_ptr() as *const c_char), 42);
        let bytes = b"-15\0";
        assert_eq!(atoi_ptr(bytes.as_ptr() as *const c_char), -15);
    }
}
