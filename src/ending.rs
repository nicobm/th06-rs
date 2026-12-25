//! `Ending.hpp` / `Ending.cpp` — the staff-roll script interpreter, fade
//! effects, ending selection and chain registration.
//!
//! The 0x1170-byte struct is mirrored with `#[repr(C)]`. Opcode values and
//! control flow (including skips and `z` errors) are preserved; ANM/D3D/audio
//! calls use the no-op shims in [`crate::screens::shims`].
//! TODO(port): real `SpriteEngine`, `SoundPlayer`, `GameManager`, `Supervisor`
//! and `ScreenEffect` implementations.

#![allow(non_snake_case)]

use std::ffi::c_void;
use std::ptr;

use crate::common::{BOOL, D3DCOLOR, FALSE, TRUE};
use crate::core::{
    button, func_chain, is_pressed, was_pressed, ChainCallbackResult, ChainElem, Float2,
    FloatRect, ZunResult, Timer, COLOR_BLACK, COLOR_END_TEXT_SHADOW,
    COLOR_TRANSPARENT, COLOR_WHITE, TH_CHAIN_PRIO_CALC_ENDING, TH_CHAIN_PRIO_DRAW_ENDING,
};
use crate::game::{AnmFileIdx, AnmScriptText, AnmVm, ANM_OFFSET_STAFF01};

use crate::screens::shims::{
    self, anm_manager, with_game_manager, with_supervisor, ALL_CLEARED, ED_PBG3_INDEX,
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

/// `struct Ending`
#[repr(C)]
#[derive(Debug)]
pub struct Ending {
    pub calc_chain: *mut ChainElem,
    pub draw_chain: *mut ChainElem,
    pub background_pos: Float2,
    pub background_scroll_speed: f32,
    pub vms: [AnmVm; END_VM_COUNT],
    pub end_file_data: Vec<u8>,
    pub has_seen_ending: BOOL,
    pub script_time: Timer,
    pub pause_timer: Timer,
    pub clear_timer: Timer,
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
    pub end_file_data_ptr: usize,
}

impl Default for Ending {
    fn default() -> Self {
        Self {
            calc_chain: ptr::null_mut(),
            draw_chain: ptr::null_mut(),
            background_pos: Float2 { x: 0.0, y: 0.0 },
            background_scroll_speed: 0.0,
            vms: std::array::from_fn(|_| AnmVm::new()),
            end_file_data: Vec::new(),
            has_seen_ending: FALSE,
            script_time: Timer::new(),
            pause_timer: Timer::new(),
            clear_timer: Timer::new(),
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
            end_file_data_ptr: 0,
        }
    }
}

thread_local! {
    static ENDING_STATE: std::cell::RefCell<Option<Box<Ending>>> =
        const { std::cell::RefCell::new(None) };
}

fn with_ending<R>(f: impl FnOnce(&mut Ending) -> R) -> R {
    ENDING_STATE.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let ending = borrow.as_deref_mut().expect("Ending state not initialized");
        f(ending)
    })
}

// ---------------------------------------------------------------------------
// Script-reading helpers.
// ---------------------------------------------------------------------------

/// `atoi` over a byte slice up to the first NUL byte.
fn atoi_bytes(bytes: &[u8]) -> i32 {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    let bytes = &bytes[..end];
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

fn cstr_slice(data: &[u8], start: usize) -> &[u8] {
    let Some(tail) = data.get(start..) else {
        return &[];
    };
    let len = tail
        .iter()
        .take(0x10_0000)
        .position(|&b| b == 0)
        .unwrap_or_else(|| tail.len().min(0x10_0000));
    &tail[..len]
}

fn byte_at(data: &[u8], cursor: usize) -> u8 {
    data.get(cursor).copied().unwrap_or(0)
}

fn advance_while_line_end(ending: &mut Ending) {
    // C++ line-break loop in the text/end-of-file case also skips NULs.
    while ending.end_file_data_ptr < ending.end_file_data.len()
        && matches!(
            byte_at(&ending.end_file_data, ending.end_file_data_ptr),
            b'\n' | b'\r' | 0
        )
    {
        ending.end_file_data_ptr += 1;
    }
}

fn skip_to_next_line(ending: &mut Ending) {
    while ending.end_file_data_ptr < ending.end_file_data.len()
        && !matches!(
            byte_at(&ending.end_file_data, ending.end_file_data_ptr),
            b'\n' | b'\r'
        )
    {
        ending.end_file_data_ptr += 1;
    }
    while ending.end_file_data_ptr < ending.end_file_data.len()
        && matches!(
            byte_at(&ending.end_file_data, ending.end_file_data_ptr),
            b'\n' | b'\r'
        )
    {
        ending.end_file_data_ptr += 1;
    }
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
    with_game_manager(|gm| {
        for clrd in &gm.clrd[..4] {
            for difficulty in 0..4 {
                if clrd.stages_cleared_without_continues[difficulty] == ALL_CLEARED as u8
                    || clrd.stages_cleared[difficulty] == ALL_CLEARED as u8
                {
                    return TRUE;
                }
            }
        }
        FALSE
    })
}

impl Ending {
    /// `int Ending::ReadInt()` — `atoi`, then skip the string and its NULs.
    pub fn ReadInt(&mut self) -> i32 {
        let tail = self.end_file_data.get(self.end_file_data_ptr..).unwrap_or(&[]);
        let result = atoi_bytes(tail);
        while byte_at(&self.end_file_data, self.end_file_data_ptr) != 0 {
            self.end_file_data_ptr += 1;
        }
        while self.end_file_data_ptr < self.end_file_data.len()
            && byte_at(&self.end_file_data, self.end_file_data_ptr) == 0
        {
            self.end_file_data_ptr += 1;
        }
        result
    }

    /// `void Ending::DrawFade()`
    pub fn DrawFade(&mut self) {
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
                    // C++ `RAMP_DOWN(255, fadeTimer, fadeDuration)` uses integer
                    // arithmetic: 255 - (time * 255 / duration).
                    let alpha =
                        (255 - self.fade_timer * 255 / self.fade_duration) as u32;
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
                    let alpha = (self.fade_timer * 255 / self.fade_duration) as u32;
                    self.fade_color = crate::core::color_set_alpha(color, alpha);
                    self.fade_timer += 1;
                }
            }
            EndingFadeType::NoFade => self.fade_color = COLOR_TRANSPARENT,
        }
        if self.fade_color & crate::core::COLOR_ALPHA_MASK != COLOR_TRANSPARENT {
            shims::DrawColorRect(&rect, self.fade_color);
        }
    }

    /// `int Ending::RunScript()` — the ending script VM.
    pub fn RunScript(&mut self) -> ZunResult {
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
                self.clear_timer.set(0);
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
                self.pause_timer.set(0);
            }
            return self.break_parser();
        }

        'parser: loop {
            match byte_at(&self.end_file_data, self.end_file_data_ptr) {
                END_READ_OPCODE => {
                    self.end_file_data_ptr += 1;
                    let opcode = byte_at(&self.end_file_data, self.end_file_data_ptr);
                    match EndOpcode::try_from_byte(opcode) {
                        Some(EndOpcode::Background) => {
                            let path = String::from_utf8_lossy(cstr_slice(
                                &self.end_file_data,
                                self.end_file_data_ptr + 1,
                            ))
                            .into_owned();
                            if anm_manager().LoadSurface(0, &path) != ZunResult::ZunSuccess {
                                return ZunResult::ZunError;
                            }
                        }
                        Some(EndOpcode::AnmSetSlot) => {
                            self.end_file_data_ptr += 1;
                            let vm_index = self.ReadInt() as usize;
                            let script_id = self.ReadInt();
                            let sprite_id = self.ReadInt();
                            if vm_index < END_VM_COUNT {
                                let anm = anm_manager();
                                anm.SetNewScript(
                                    &mut self.vms[vm_index],
                                    ANM_OFFSET_STAFF01 + script_id,
                                );
                                anm.SetSprite(
                                    &mut self.vms[vm_index],
                                    ANM_OFFSET_STAFF01 + sprite_id,
                                );
                            }
                        }
                        Some(EndOpcode::BackgroundScroll) => {
                            self.end_file_data_ptr += 1;
                            let distance = self.ReadInt() as f32;
                            let duration = self.ReadInt() as f32;
                            self.background_scroll_speed = distance / duration;
                        }
                        Some(EndOpcode::BackgroundScrollSet) => {
                            self.end_file_data_ptr += 1;
                            self.background_pos.y = self.ReadInt() as f32;
                        }
                        Some(EndOpcode::EndSwitch) => {
                            let path = String::from_utf8_lossy(cstr_slice(
                                &self.end_file_data,
                                self.end_file_data_ptr + 1,
                            ))
                            .into_owned();
                            if self.Load(&path) != ZunResult::ZunSuccess {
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
                            let path = String::from_utf8_lossy(cstr_slice(
                                &self.end_file_data,
                                self.end_file_data_ptr + 1,
                            ))
                            .into_owned();
                            let _ = crate::system::supervisor::play_audio(&path);
                        }
                        Some(EndOpcode::MusicFadeOut) => {
                            self.end_file_data_ptr += 1;
                            let frames = self.ReadInt() as f32;
                            let _ = crate::system::supervisor::fade_out_music(frames);
                        }
                        Some(EndOpcode::SetDelay) => {
                            self.end_file_data_ptr += 1;
                            self.long_delay = self.ReadInt();
                            self.short_delay = self.ReadInt();
                        }
                        Some(EndOpcode::TextColor) => {
                            self.end_file_data_ptr += 1;
                            self.text_color = self.ReadInt() as u32;
                        }
                        Some(EndOpcode::WaitClear) => {
                            self.end_file_data_ptr += 1;
                            let clear = self.ReadInt();
                            self.clear_timer.set(clear);
                            self.min_wait_clear_frames = self.ReadInt();
                            skip_to_next_line(self);
                            return self.break_parser();
                        }
                        Some(EndOpcode::Wait) => {
                            self.end_file_data_ptr += 1;
                            let pause = self.ReadInt();
                            self.pause_timer.set(pause);
                            self.min_wait_pause_frames = self.ReadInt();
                            skip_to_next_line(self);
                            return self.break_parser();
                        }
                        Some(EndOpcode::FadeInBlack) => {
                            self.end_file_data_ptr += 1;
                            self.fade_type = EndingFadeType::FadeInBlack;
                            self.fade_timer = 0;
                            self.fade_duration = self.ReadInt();
                        }
                        Some(EndOpcode::FadeOutBlack) => {
                            self.end_file_data_ptr += 1;
                            self.fade_type = EndingFadeType::FadeOutBlack;
                            self.fade_timer = 0;
                            self.fade_duration = self.ReadInt();
                        }
                        Some(EndOpcode::FadeInWhite) => {
                            self.end_file_data_ptr += 1;
                            self.fade_type = EndingFadeType::FadeInWhite;
                            self.fade_timer = 0;
                            self.fade_duration = self.ReadInt();
                        }
                        Some(EndOpcode::FadeOutWhite) => {
                            self.end_file_data_ptr += 1;
                            self.fade_type = EndingFadeType::FadeOutWhite;
                            self.fade_timer = 0;
                            self.fade_duration = self.ReadInt();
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
                            anm.SetScript(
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
                        self.pause_timer.set(self.short_delay);
                        self.min_wait_pause_frames = self.short_delay;
                    } else {
                        self.pause_timer.set(self.long_delay);
                        self.min_wait_pause_frames = self.long_delay;
                    }
                    self.text_line += 1;
                    return self.break_parser();
                }
                _ => {
                    text_buffer[characters_read as usize] =
                        byte_at(&self.end_file_data, self.end_file_data_ptr);
                    text_buffer[characters_read as usize + 1] =
                        byte_at(&self.end_file_data, self.end_file_data_ptr + 1);
                    self.end_file_data_ptr += 2;
                    characters_read += 2;
                    if characters_read >= 32 {
                        let index = first_line_displayed as usize
                            + self.text_line as usize * SPRITES_PER_LINE_GROUP;
                        if index < END_VM_COUNT {
                            let anm = anm_manager();
                            anm.SetScript(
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

    /// `int Ending::Load(char *path)`
    pub fn Load(&mut self, end_file_path: &str) -> ZunResult {
        let mut bytes = match crate::core::file_system::open_path(end_file_path, FALSE) {
            Some(bytes) => bytes,
            None => {
                // TODO(port): real `g_GameErrorContext.Log`.
                crate::core::GAME_ERROR_CONTEXT.with(|ctx| {
                    ctx.borrow_mut().log(
                        "error : エンディングファイルが読み込めない、ファイルが破壊されています\n",
                    )
                });
                return ZunResult::ZunError;
            }
        };
        // Two trailing NULs let `int Ending::ReadInt()` skip past parameters.
        bytes.push(0);
        bytes.push(0);
        self.end_file_data = bytes;
        self.end_file_data_ptr = 0;
        self.long_delay = 8;
        self.pause_timer.set(0);
        self.script_time.set(0);
        ZunResult::ZunSuccess
    }
}

// ---------------------------------------------------------------------------
// Chain callbacks and registration.
// ---------------------------------------------------------------------------

fn OnUpdate(ending: &mut Ending) -> ChainCallbackResult {
    let mut frames_skipped = 0i32;
    loop {
        if ending.RunScript() != ZunResult::ZunSuccess {
            return ChainCallbackResult::ContinueAndRemoveJob;
        }
        for vm in ending.vms.iter_mut() {
            // NOTE: normally 0 is a valid script ID.
            if vm.script_id != 0 {
                let _ = anm_manager().RunAnm(vm);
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

fn OnDraw(ending: &mut Ending) -> ChainCallbackResult {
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
            anm_manager().Draw2D(vm);
        }
    }
    ending.DrawFade();
    ChainCallbackResult::Continue
}

fn AddedCallback(ending: &mut Ending) -> ZunResult {
    with_game_manager(|gm| {
        let _unused_shottype = gm.current_shottype();
        gm.is_game_completed = 1;
    });
    with_supervisor(|s| {
        s.is_in_ending = TRUE;
        s.load_pbg3(ED_PBG3_INDEX, TH_ED_DAT_FILE);
    });
    let anm = anm_manager();
    anm.LoadAnm(
        AnmFileIdx::AnmFileStaff01 as i32,
        "data/staff01.anm",
        ANM_OFFSET_STAFF01,
    );
    anm.LoadAnm(
        AnmFileIdx::AnmFileStaff02 as i32,
        "data/staff02.anm",
        crate::game::ANM_OFFSET_STAFF02,
    );
    anm.LoadAnm(
        AnmFileIdx::AnmFileStaff03 as i32,
        "data/staff03.anm",
        crate::game::ANM_OFFSET_STAFF03,
    );
    anm.ClearTexture();
    anm.ClearSpriteData();
    anm.ClearBlendMode();
    anm.ClearVertexFormat();

    ending.has_seen_ending = FALSE;
    let (character, shot_type, difficulty, continues_used) = with_game_manager(|gm| {
        let shottype = gm.current_shottype() as usize;
        if gm.continues_used == 0 {
            if gm.clrd[shottype].stages_cleared_without_continues[gm.difficulty as usize]
                == ALL_CLEARED as u8
            {
                ending.has_seen_ending = TRUE;
            }
            gm.clrd[shottype].stages_cleared_without_continues[gm.difficulty as usize] =
                ALL_CLEARED as u8;
        } else if gm.clrd[shottype].stages_cleared[gm.difficulty as usize] == ALL_CLEARED as u8 {
            ending.has_seen_ending = TRUE;
        }
        gm.clrd[shottype].stages_cleared[gm.difficulty as usize] = ALL_CLEARED as u8;
        (gm.character, gm.shot_type, gm.difficulty, gm.continues_used)
    });

    if difficulty == 0 || continues_used != 0 {
        let path = if character == 0 {
            "data/end00b.end"
        } else {
            "data/end10b.end"
        };
        if ending.Load(path) != ZunResult::ZunSuccess {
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
        if ending.Load(path) != ZunResult::ZunSuccess {
            return ZunResult::ZunError;
        }
    }
    ZunResult::ZunSuccess
}

fn DeletedCallback(ending: &mut Ending) -> ZunResult {
    let anm = anm_manager();
    anm.ReleaseAnm(AnmFileIdx::AnmFileStaff01 as i32);
    anm.ReleaseAnm(AnmFileIdx::AnmFileStaff02 as i32);
    anm.ReleaseAnm(AnmFileIdx::AnmFileStaff03 as i32);
    with_supervisor(|s| s.cur_state = shims::SUPERVISOR_STATE_RESULTSCREEN_FROMGAME);
    anm.ReleaseSurface(0);
    ending.end_file_data.clear();
    ending.end_file_data_ptr = 0;
    func_chain().remove(ending.draw_chain);
    ending.draw_chain = ptr::null_mut();
    with_supervisor(|s| {
        s.is_in_ending = FALSE;
        s.release_pbg3(ED_PBG3_INDEX);
    });
    ZunResult::ZunSuccess
}

extern "C" fn on_update_cb(_arg: *mut c_void) -> ChainCallbackResult {
    with_ending(OnUpdate)
}
extern "C" fn on_draw_cb(_arg: *mut c_void) -> ChainCallbackResult {
    with_ending(OnDraw)
}
extern "C" fn added_cb(_arg: *mut c_void) -> ZunResult {
    with_ending(AddedCallback)
}
extern "C" fn deleted_cb(_arg: *mut c_void) -> ZunResult {
    let result = with_ending(DeletedCallback);
    // `ZUN_DELETE(ending)` runs after the chain cut in the original.
    ENDING_STATE.with(|cell| {
        let _ = cell.borrow_mut().take();
    });
    result
}

/// `int Ending::RegisterChain()`
impl Ending {
    pub fn RegisterChain() -> ZunResult {
        ENDING_STATE.with(|cell| {
            *cell.borrow_mut() = Some(Box::new(Ending::default()));
        });
        let calc_chain = func_chain().create_elem_with(
            on_update_cb,
            std::ptr::null_mut(),
            Some(added_cb),
            Some(deleted_cb),
        );
        with_ending(|ending| {
            ending.calc_chain = calc_chain;
        });
        if func_chain().add_to_calc_chain(calc_chain, TH_CHAIN_PRIO_CALC_ENDING)
            != ZunResult::ZunSuccess
        {
            ENDING_STATE.with(|cell| {
                let _ = cell.borrow_mut().take();
            });
            return ZunResult::ZunError;
        }
        let draw_chain = func_chain().create_elem(on_draw_cb);
        with_ending(|ending| {
            ending.draw_chain = draw_chain;
        });
        let _ = func_chain().add_to_draw_chain(draw_chain, TH_CHAIN_PRIO_DRAW_ENDING);
        ZunResult::ZunSuccess
    }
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
        assert!(offset_of!(Ending, has_seen_ending) < offset_of!(Ending, script_time));
        assert!(offset_of!(Ending, script_time) < offset_of!(Ending, pause_timer));
        assert!(offset_of!(Ending, pause_timer) < offset_of!(Ending, clear_timer));
        assert!(offset_of!(Ending, long_delay) < offset_of!(Ending, short_delay));
        assert!(offset_of!(Ending, text_line) < offset_of!(Ending, text_color));
        assert!(offset_of!(Ending, text_color) < offset_of!(Ending, fade_color));
        assert!(offset_of!(Ending, fade_timer) < offset_of!(Ending, fade_duration));
    }

    #[test]
    fn fade_ramps() {
        let mut ending = Ending {
            fade_type: EndingFadeType::FadeInBlack,
            fade_duration: 8,
            ..Ending::default()
        };
        ending.DrawFade();
        assert_eq!(ending.fade_color, crate::core::color_set_alpha(COLOR_BLACK, 255));
        assert_eq!(ending.fade_timer, 1);
        ending.fade_timer = 8;
        ending.DrawFade();
        assert_eq!(ending.fade_type, EndingFadeType::NoFade);
        assert_eq!(ending.fade_color, COLOR_TRANSPARENT);

        ending.fade_type = EndingFadeType::FadeOutWhite;
        ending.fade_timer = 0;
        ending.fade_duration = 8;
        ending.DrawFade();
        assert_eq!(ending.fade_color, crate::core::color_set_alpha(COLOR_WHITE, 0));
        ending.fade_timer = 4;
        ending.DrawFade();
        assert_eq!(ending.fade_color, crate::core::color_set_alpha(COLOR_WHITE, 127));
        ending.fade_timer = 8;
        ending.DrawFade();
        assert_eq!(ending.fade_color, COLOR_WHITE);
    }

    #[test]
    fn atoi_prefix() {
        assert_eq!(atoi_bytes(b"42 7\0\0"), 42);
        assert_eq!(atoi_bytes(b"-15\0"), -15);
    }

    #[test]
    fn skip_to_next_line_ignores_embedded_nul_and_preserves_leading_nul() {
        let mut ending = Ending {
            end_file_data: b"@x\0rest\r\n\0next".to_vec(),
            end_file_data_ptr: 0,
            ..Ending::default()
        };
        skip_to_next_line(&mut ending);
        assert_eq!(ending.end_file_data_ptr, 9);
        assert_eq!(ending.end_file_data[ending.end_file_data_ptr], 0);
    }
}
