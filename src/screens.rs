//! Compatibility facade for the old `screens` module grouping.
//!
//! Cirno's `/src` layout has top-level `mainmenu.cpp`, `resultscreen.cpp`
//! and `ending.cpp`; their implementations now live in the corresponding
//! crate-root modules. Shared screen shims remain in [`shims`].

pub mod shims {
//! No-op stand-ins and constants used by the three screen modules.
//!
//! Nothing in this file renders, plays audio or performs real asset I/O: every
//! such item is marked `// TODO(port):`. The surrounding menu, score and ending
//! logic is real and keeps the C++ control flow. Only the types that the
//! screens need are mirrored here; do not edit shims in other directories.

#![allow(non_snake_case)]

use std::cell::Cell;
use std::ffi::c_char;
use std::ptr;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::compat::{BOOL, D3DCOLOR, D3DXVECTOR3, TRUE};
use crate::core::{
    button, file_system, read_file_size, set_read_file_size, ControllerButton, ControllerMapping,
    FloatRect, ZunResult,
};
use crate::game::{AnmVm, AnmVmAnchor, ReplayData, ReplayStageData, DEFAULT_ANM_FONT_SIZE};
use crate::replay::{ValidateReplay, ReplayFileHeader};

// ---------------------------------------------------------------------------
// Constants from headers that are not ported yet (all values are 1.02h).
// ---------------------------------------------------------------------------

/// TODO(port): from `Supervisor.hpp`.
pub const GAME_WINDOW_WIDTH: i32 = 640;
/// TODO(port): from `Supervisor.hpp`.
pub const GAME_WINDOW_HEIGHT: i32 = 480;
/// TODO(port): from `Supervisor.hpp`.
pub const DEFAULT_LIFE_COUNT: i32 = 2;
/// TODO(port): from `Supervisor.hpp`.
pub const DEFAULT_BOMB_COUNT: i32 = 3;
/// TODO(port): from `Supervisor.hpp`.
pub const DEFAULT_HIGH_SCORE_NAME: &str = "Nanashi ";
/// TODO(port): from `Supervisor.hpp`.
pub const MUSIC_MODE_OFF: i32 = 0;
/// TODO(port): from `Supervisor.hpp`.
pub const MUSIC_MODE_WAV: i32 = 1;
/// TODO(port): from `Supervisor.hpp`.
pub const MUSIC_MODE_MIDI: i32 = 2;
/// TODO(port): from `Supervisor.hpp`.
pub const SUPERVISOR_STATE_INIT: i32 = 0;
/// TODO(port): from `Supervisor.hpp`.
pub const SUPERVISOR_STATE_MAINMENU: i32 = 1;
/// TODO(port): from `Supervisor.hpp`.
pub const SUPERVISOR_STATE_GAMEMANAGER: i32 = 2;
/// TODO(port): from `Supervisor.hpp`.
pub const SUPERVISOR_STATE_NEXT_STAGE: i32 = 3;
/// TODO(port): from `Supervisor.hpp`.
pub const SUPERVISOR_STATE_EXITSUCCESS: i32 = 4;
/// TODO(port): from `Supervisor.hpp`.
pub const SUPERVISOR_STATE_EXITERROR: i32 = 5;
/// TODO(port): from `Supervisor.hpp`.
pub const SUPERVISOR_STATE_RESULTSCREEN: i32 = 6;
/// TODO(port): from `Supervisor.hpp`.
pub const SUPERVISOR_STATE_RESULTSCREEN_FROMGAME: i32 = 7;
/// TODO(port): from `Supervisor.hpp`.
pub const SUPERVISOR_STATE_MUSICROOM: i32 = 9;
/// TODO(port): from `Supervisor.hpp`.
pub const TL_PBG3_INDEX: i32 = 3;
/// TODO(port): from `Supervisor.hpp`.
pub const ED_PBG3_INDEX: i32 = 5;
/// TODO(port): from `Supervisor.hpp`.
pub const REPLAY_VERSION: u16 = 0x0102;
/// TODO(port): from `ResultScreen.hpp`.
pub const ALL_CLEARED: i32 = 99;
/// TODO(port): from `ResultScreen.hpp`.
pub const CATK_COUNT: usize = 64;
/// TODO(port): from `ResultScreen.hpp`.
pub const HSCR_NUM_DIFFICULTIES: usize = 5;
/// TODO(port): from `ResultScreen.hpp`.
pub const HSCR_NUM_SCORES_SLOTS: usize = 10;
/// TODO(port): from `ResultScreen.hpp`.
pub const PSCR_NUM_STAGES: usize = 6;
/// TODO(port): from `ResultScreen.hpp`.
pub const PSCR_NUM_DIFFICULTIES: usize = 4;
/// TODO(port): from `ResultScreen.hpp`.
pub const CLRD_NUM_DIFFICULTIES: usize = 5;
/// TODO(port): from `ResultScreen.hpp`.
pub const TH6K_VERSION: u8 = 16;
/// TODO(port): from `ResultScreen.hpp`.
pub const SCORE_DAT_FILE_BUFFER_SIZE: usize = 0xa0000;
/// TODO(port): from `MainMenu.hpp`.
pub const REPLAYS_PER_PAGE: usize = 15;
/// TODO(port): from `MainMenu.hpp`.
pub const USER_REPLAY_PAGES: usize = 3;
/// TODO(port): from `MainMenu.hpp`.
pub const NORMAL_REPLAY_COUNT: usize = REPLAYS_PER_PAGE;
/// TODO(port): from `MainMenu.hpp`.
pub const USER_REPLAY_COUNT: usize = USER_REPLAY_PAGES * REPLAYS_PER_PAGE;
/// TODO(port): from `MainMenu.hpp`.
pub const TOTAL_REPLAY_COUNT: usize = NORMAL_REPLAY_COUNT + USER_REPLAY_COUNT;
/// TODO(port): from `SoundPlayer.hpp`.
pub const SOUND_MENU_SELECT: i32 = 10;
/// TODO(port): from `SoundPlayer.hpp`.
pub const SOUND_MENU_CANCEL: i32 = 11;
/// TODO(port): from `SoundPlayer.hpp`.
pub const SOUND_MOVE_CURSOR: i32 = 12;
/// TODO(port): from `SoundPlayer.hpp`.
pub const SOUND_EXTEND: i32 = 28;
/// `TH_JP_TL_DAT_FILE` from `i18n.tpl` (original Japanese build).
pub const TH_TL_DAT_FILE: &str = "紅魔郷TL.dat";
/// `TH_JP_ED_DAT_FILE` from `i18n.tpl` (original Japanese build).
pub const TH_ED_DAT_FILE: &str = "紅魔郷ED.dat";

// ---------------------------------------------------------------------------
// Small renderer/audio/asset shims.
// ---------------------------------------------------------------------------

/// TODO(port): replace with the real `SpriteEngine`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AnmManagerShim {
    /// `TRUE` so animation loops behave like the game's normal render path.
    pub should_draw_result: BOOL,
}

impl Default for AnmManagerShim {
    fn default() -> Self {
        Self {
            should_draw_result: TRUE,
        }
    }
}

fn with_real_anm<R>(f: impl FnOnce(&mut crate::spriteengine::SpriteEngine) -> R) -> R {
    crate::spriteengine::anm_manager(f)
}

impl AnmManagerShim {
    pub fn SetNewScript(&self, vm: &mut AnmVm, script: i32) {
        with_real_anm(|m| m.SetNewScript(vm, script))
    }
    pub fn SetScript(&self, vm: &mut AnmVm, script: i32) {
        with_real_anm(|m| m.SetScript(vm, script))
    }
    pub fn set_new_sprite(&self, vm: &mut AnmVm, sprite: i32) {
        with_real_anm(|m| m.set_new_sprite(vm, sprite))
    }
    pub fn SetSprite(&self, vm: &mut AnmVm, sprite: i32) {
        let _ = with_real_anm(|m| m.SetSprite(vm, sprite));
    }
    #[must_use]
    pub fn RunAnm(&self, vm: &mut AnmVm) -> i32 {
        with_real_anm(|m| m.RunAnm(vm))
    }
    #[must_use]
    pub fn should_draw(&self, vm: &AnmVm) -> BOOL {
        with_real_anm(|m| m.should_draw(vm))
    }
    pub fn Draw2D(&self, vm: &mut AnmVm) {
        let _ = with_real_anm(|m| m.Draw2D(vm));
    }
    pub fn Draw2DRotated(&self, vm: &mut AnmVm) {
        let _ = with_real_anm(|m| m.Draw2DRotated(vm));
    }
    pub fn draw_text_to_texture_center(
        &self,
        vm: &mut AnmVm,
        text_color: D3DCOLOR,
        shadow_color: D3DCOLOR,
        text: &[u8],
    ) {
        let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
        let text_str = crate::compat::decode_shift_jis(&text[..end]);
        with_real_anm(|m| m.draw_text_to_texture_center(vm, text_color, shadow_color, &text_str));
    }
    pub fn draw_text_to_texture_left(
        &self,
        vm: &mut AnmVm,
        text_color: D3DCOLOR,
        shadow_color: D3DCOLOR,
        text: &[u8],
    ) {
        let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
        let text_str = crate::compat::decode_shift_jis(&text[..end]);
        with_real_anm(|m| m.draw_text_to_texture_left(vm, text_color, shadow_color, &text_str));
    }
    pub fn LoadSurface(&self, surface: i32, path: &str) -> ZunResult {
        with_real_anm(|m| m.LoadSurface(surface, path))
    }
    pub fn ReleaseSurface(&self, surface: i32) {
        with_real_anm(|m| m.ReleaseSurface(surface))
    }
    pub fn LoadAnm(&self, file: i32, path: &str, offset: i32) -> ZunResult {
        with_real_anm(|m| m.LoadAnm(file, path, offset))
    }
    pub fn ReleaseAnm(&self, file: i32) {
        with_real_anm(|m| m.ReleaseAnm(file))
    }
    pub fn clear_script_range(&self, start: i32, count: i32) {
        with_real_anm(|m| m.clear_script_range(start, count))
    }
    pub fn ClearTexture(&self) {
        with_real_anm(|m| m.ClearTexture())
    }
    pub fn ClearSpriteData(&self) {
        with_real_anm(|m| m.ClearSpriteData())
    }
    pub fn ClearBlendMode(&self) {
        with_real_anm(|m| m.ClearBlendMode())
    }
    pub fn ClearVertexFormat(&self) {
        with_real_anm(|m| m.ClearVertexFormat())
    }
    pub fn CopySurfaceToBackBuffer(
        &self,
        file: i32,
        src_x: i32,
        src_y: i32,
        dst_x: i32,
        dst_y: i32,
    ) {
        with_real_anm(|m| m.CopySurfaceToBackBuffer(file, src_x, src_y, dst_x, dst_y))
    }
    #[allow(clippy::too_many_arguments)]
    pub fn copy_surface_to_back_buffer_rect(
        &self,
        file: i32,
        src_x: i32,
        src_y: i32,
        dst_x: f32,
        dst_y: f32,
        width: i32,
        height: i32,
    ) {
        with_real_anm(|m| {
            m.copy_surface_to_back_buffer_sized(
                file,
                dst_x as i32,
                dst_y as i32,
                src_x,
                src_y,
                width,
                height,
            )
        })
    }
}

/// TODO(port): replace with the real `SoundPlayer`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SoundPlayerShim {
    /// Last id requested, so the shim can be inspected in tests.
    pub last_sound_id: i32,
}

#[allow(non_snake_case)]
impl SoundPlayerShim {
    pub fn QueueSound(&self, id: i32, _unused: i32) {
        crate::sound::sound_player::with_sound_player(|p| p.QueueSound(id, 0));
    }
}

// The `supervisor` / `game_manager` / `d3d_device` stand-ins have been removed:
// `supervisor()` and `game_manager()` below now return the real singletons from
// `crate::system`. The screen modules call them with the same field names.

/// `ScreenEffect_DrawRect`.
pub fn DrawColorRect(rect: &FloatRect, color: D3DCOLOR) {
    crate::screeneffect::DrawColorRect(rect, color);
}

/// `SCREEN_EFFECT_FADE_IN`.
pub fn screen_effect_fade_in(duration: i32, color: D3DCOLOR) {
    let _ = crate::screeneffect::screen_effect_fade_in(duration.max(0) as u32, color);
}

/// TODO(port): replace with the real `AsciiText`.
#[repr(C)]
#[derive(Clone, Debug, Default)]
pub struct AsciiManagerShim {
    pub color: D3DCOLOR,
    pub is_selected: BOOL,
    pub scale_x: f32,
    pub scale_y: f32,
    /// Formatted strings, kept for tests until the real text renderer exists.
    pub rendered: Vec<String>,
}

/// Converts a C `char` buffer to bytes for the ASCII shim.
#[must_use]
pub fn c_char_bytes(buf: &[c_char]) -> Vec<u8> {
    buf.iter()
        .take_while(|&&c| c != 0)
        .map(|&c| c as u8)
        .collect()
}

/// TODO(port): real `AsciiText::AddFormatText` argument formatting.
#[derive(Clone, Debug)]
pub enum FormatArg {
    Int(i32),
    Uint(u32),
    Float(f32),
    Str(Vec<u8>),
}

impl FormatArg {
    fn bytes(&self, spec: &str) -> Vec<u8> {
        let spec_bytes = spec.as_bytes();
        let mut i = 0usize;
        let mut left_align = false;
        let mut zero_pad = false;
        while i < spec_bytes.len() {
            match spec_bytes[i] {
                b'-' => left_align = true,
                b'0' => zero_pad = true,
                _ => break,
            }
            i += 1;
        }
        let width_start = i;
        while i < spec_bytes.len() && spec_bytes[i].is_ascii_digit() {
            i += 1;
        }
        let width: usize = spec[width_start..i].parse().unwrap_or(0);
        let mut precision: Option<usize> = None;
        if i < spec_bytes.len() && spec_bytes[i] == b'.' {
            i += 1;
            let precision_start = i;
            while i < spec_bytes.len() && spec_bytes[i].is_ascii_digit() {
                i += 1;
            }
            precision = Some(if i > precision_start {
                spec[precision_start..i].parse().unwrap_or(0)
            } else {
                0
            });
        }
        match self {
            Self::Int(v) => format_int_bytes(
                &v.to_string(),
                width,
                precision,
                left_align,
                zero_pad,
            ),
            Self::Uint(v) => format_int_bytes(
                &v.to_string(),
                width,
                precision,
                left_align,
                zero_pad,
            ),
            Self::Float(v) => {
                let text = format!("{v:.*}", precision.unwrap_or(6));
                pad_number_bytes(text.into_bytes(), width, zero_pad, left_align)
            }
            Self::Str(bytes) => {
                let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
                let raw = &bytes[..end];
                let raw = precision.map_or(raw, |limit| &raw[..raw.len().min(limit)]);
                // `printf("%Ns", ...)` pads by byte count; the original
                // strings are raw Shift-JIS bytes.
                if width > raw.len() {
                    let mut out = Vec::with_capacity(width);
                    let pad = width - raw.len();
                    if left_align {
                        out.extend_from_slice(raw);
                        out.resize(width, b' ');
                    } else {
                        out.resize(pad, b' ');
                        out.extend_from_slice(raw);
                    }
                    out
                } else {
                    raw.to_vec()
                }
            }
        }
    }
}

fn format_int_bytes(
    raw: &str,
    width: usize,
    precision: Option<usize>,
    left_align: bool,
    zero_pad: bool,
) -> Vec<u8> {
    let (sign, digits) = match raw.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", raw),
    };
    let zero_digits = precision.unwrap_or(0).saturating_sub(digits.len());
    let content_len = sign.len() + zero_digits + digits.len();
    let pad = width.saturating_sub(content_len);
    let mut out = Vec::with_capacity(width.max(content_len));
    if left_align {
        out.extend_from_slice(sign.as_bytes());
        out.resize(out.len() + zero_digits, b'0');
        out.extend_from_slice(digits.as_bytes());
        out.resize(out.len() + pad, b' ');
    } else if zero_pad && precision.is_none() {
        out.extend_from_slice(sign.as_bytes());
        out.resize(out.len() + pad, b'0');
        out.extend_from_slice(digits.as_bytes());
    } else {
        out.resize(pad, b' ');
        out.extend_from_slice(sign.as_bytes());
        out.resize(out.len() + zero_digits, b'0');
        out.extend_from_slice(digits.as_bytes());
    }
    out
}

fn pad_number_bytes(raw: Vec<u8>, width: usize, zero_pad: bool, left_align: bool) -> Vec<u8> {
    if width <= raw.len() {
        return raw;
    }
    let pad = width - raw.len();
    let (sign, digits) = if raw.first() == Some(&b'-') {
        (&raw[..1], &raw[1..])
    } else {
        (&raw[..0], &raw[..])
    };
    let mut out = Vec::with_capacity(width);
    if left_align {
        out.extend_from_slice(&raw);
        out.resize(width, b' ');
    } else if zero_pad {
        out.extend_from_slice(sign);
        out.resize(out.len() + pad, b'0');
        out.extend_from_slice(digits);
    } else {
        out.resize(pad, b' ');
        out.extend_from_slice(&raw);
    }
    out
}

fn format_ascii_bytes(fmt: &str, args: &[FormatArg]) -> Vec<u8> {
    let bytes = fmt.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    let mut arg_idx = 0usize;
    while i < bytes.len() {
        if bytes[i] != b'%' {
            let ch = fmt[i..].chars().next();
            if let Some(ch) = ch {
                out.extend_from_slice(&bytes[i..i + ch.len_utf8()]);
                i += ch.len_utf8();
            } else {
                break;
            }
            continue;
        }
        i += 1;
        if i >= bytes.len() {
            out.push(b'%');
            break;
        }
        if bytes[i] == b'%' {
            out.push(b'%');
            i += 1;
            continue;
        }
        let spec_start = i;
        while i < bytes.len() && !matches!(bytes[i], b's' | b'd' | b'f' | b'u') {
            i += 1;
        }
        if i >= bytes.len() {
            out.extend_from_slice(&bytes[spec_start - 1..]);
            break;
        }
        let spec = std::str::from_utf8(&bytes[spec_start..i]).unwrap_or("");
        i += 1;
        if let Some(arg) = args.get(arg_idx) {
            out.extend_from_slice(&arg.bytes(spec));
            arg_idx += 1;
        }
    }
    out
}

impl AsciiManagerShim {
    pub fn set_color(&mut self, color: D3DCOLOR) {
        self.color = color;
        crate::ascii::with_ascii_manager(|am| am.SetColor(color));
    }
    pub fn AddString(&mut self, pos: &D3DXVECTOR3, text: &[u8]) {
        let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
        let text_str = crate::compat::decode_shift_jis(&text[..end]);
        self.rendered
            .push(format!("@({:.0},{:.0}) {}", pos.x, pos.y, text_str));
        crate::ascii::with_ascii_manager(|am| am.add_bytes(pos, &text[..end]));
    }
    pub fn AddFormat(&mut self, pos: &D3DXVECTOR3, fmt: &str, args: &[FormatArg]) {
        let out = format_ascii_bytes(fmt, args);
        let rendered = crate::compat::decode_shift_jis(&out);
        self.rendered
            .push(format!("@({:.0},{:.0}) {}", pos.x, pos.y, rendered));
        crate::ascii::with_ascii_manager(|am| am.add_bytes(pos, &out));
    }
    pub fn SetScale(&mut self, x: f32, y: f32) {
        self.scale_x = x;
        self.scale_y = y;
        crate::ascii::with_ascii_manager(|am| am.SetScale(x, y));
    }
    pub fn SetHighlight(&mut self, value: BOOL) {
        self.is_selected = value;
        crate::ascii::with_ascii_manager(|am| am.SetHighlight(value));
    }
}

/// Stateless handle forwarding screen text calls to the real `AsciiText`.
#[derive(Clone, Copy, Debug, Default)]
pub struct AsciiManagerHandle;

impl AsciiManagerHandle {
    pub fn SetColor(&self, color: D3DCOLOR) {
        crate::ascii::with_ascii_manager(|am| am.SetColor(color));
    }
    pub fn AddString(&self, pos: &D3DXVECTOR3, text: &[u8]) {
        let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
        crate::ascii::with_ascii_manager(|am| am.add_bytes(pos, &text[..end]));
    }
    pub fn AddFormat(&self, pos: &D3DXVECTOR3, fmt: &str, args: &[FormatArg]) {
        let out = format_ascii_bytes(fmt, args);
        crate::ascii::with_ascii_manager(|am| am.add_bytes(pos, &out));
    }
    pub fn SetScale(&self, x: f32, y: f32) {
        crate::ascii::with_ascii_manager(|am| am.SetScale(x, y));
    }
    pub fn SetHighlight(&self, value: BOOL) {
        crate::ascii::with_ascii_manager(|am| am.SetHighlight(value));
    }
}

// ---------------------------------------------------------------------------
// Controller / timer shims.
// ---------------------------------------------------------------------------

thread_local! {
    static CONTROLLER_STATE: Cell<[u8; 32]> = const { Cell::new([0; 32]) };
    /// The static key-config joystick latch (initialised to DOWN).
    static LAST_JOYSTICK_INPUT: Cell<ControllerButton> =
        const { Cell::new(button::TH_BUTTON_DOWN as ControllerButton) };
}

/// Returns live 32-button joystick state (`0x80` bit set when pressed), or the
/// test override when set via [`set_controller_state`].
pub fn controller_get_state() -> [u8; 32] {
    let override_state = CONTROLLER_STATE.with(Cell::get);
    if override_state.iter().any(|&b| b != 0) {
        return override_state;
    }
    crate::system::shims::controller_get_state()
}

/// Test hook for `Controller::GetControllerState`.
pub fn set_controller_state(state: [u8; 32]) {
    CONTROLLER_STATE.with(|c| c.set(state));
}

/// Reads the canonical `g_ControllerMapping` in `crate::system::shims`.
#[must_use]
pub fn controller_mapping() -> ControllerMapping {
    crate::system::shims::controller_mapping()
}

/// Mutates the canonical `g_ControllerMapping` in `crate::system::shims`.
pub fn with_controller_mapping<R>(f: impl FnOnce(&mut ControllerMapping) -> R) -> R {
    let mut mapping = crate::system::shims::controller_mapping();
    let res = f(&mut mapping);
    crate::system::shims::set_controller_mapping(mapping);
    res
}

/// Sets the canonical `g_ControllerMapping` in `crate::system::shims`.
pub fn set_controller_mapping(mapping: ControllerMapping) {
    crate::system::shims::set_controller_mapping(mapping);
}

/// Static key-config joystick latch (initialised to DOWN like the original).
#[must_use]
pub fn last_joystick_input() -> ControllerButton {
    LAST_JOYSTICK_INPUT.with(Cell::get)
}

/// Sets the static key-config joystick latch.
pub fn set_last_joystick_input(button: ControllerButton) {
    LAST_JOYSTICK_INPUT.with(|c| c.set(button));
}

/// Shared `timeGetTime` clock from [`crate::system::shims`] so menu timing,
/// tests and supervisor frame pacing observe the same monotonic source.
pub fn time_get_time() -> u32 {
    crate::system::shims::time_get_time()
}

/// `timeBeginPeriod` (no-op on Linux; kept for call parity).
pub fn time_begin_period(period: u32) {
    crate::system::shims::time_begin_period(period);
}
/// `timeEndPeriod` (no-op on Linux; kept for call parity).
pub fn time_end_period(period: u32) {
    crate::system::shims::time_end_period(period);
}

// ---------------------------------------------------------------------------
// Replay-file helpers.
// ---------------------------------------------------------------------------

thread_local! {
    static REPLAY_STAGE_CACHE: std::cell::RefCell<Vec<ReplayStageData>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

fn parse_replay_stage_header(bytes: &[u8], off: usize) -> Option<ReplayStageData> {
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

/// Looks up a parsed [`ReplayStageData`] header by the handle stored in
/// `ReplayData::stage_replay_data`.
#[must_use]
pub fn get_replay_stage(handle: *const ReplayStageData) -> Option<ReplayStageData> {
    let idx = (handle as usize).checked_sub(1)?;
    REPLAY_STAGE_CACHE.with(|cache| cache.borrow().get(idx).copied())
}

/// Releases all cached replay-stage headers from previously opened menus/
/// result screens so repeated menu visits do not grow the cache forever.
pub fn clear_replay_stage_cache() {
    REPLAY_STAGE_CACHE.with(|cache| cache.borrow_mut().clear());
}

/// TODO(port): replace with the real file object returned by `FileSystem::OpenPath`.
///
/// Validation de-obfuscates the bytes in place.
pub struct ReplayFileBuffer {
    bytes: Vec<u8>,
    pub len: usize,
    pub path: String,
}

impl ReplayFileBuffer {
    /// `FileSystem::OpenPath(path, EXTERNAL_FILE)` plus `g_ReadFileSize`.
    #[must_use]
    pub fn open(path: &str) -> Option<Self> {
        let bytes = file_system::open_path(path, TRUE)?;
        let len = bytes.len();
        set_read_file_size(len as i32);
        Some(Self {
            bytes,
            len,
            path: path.to_string(),
        })
    }

    /// The (possibly de-obfuscated) file bytes.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Copies the validated header into a `ReplayData` and resolves its seven
    /// stage-data handles against `REPLAY_STAGE_CACHE`.
    #[must_use]
    pub fn to_replay_data(&self) -> Option<ReplayData> {
        let header = ReplayFileHeader::from_bytes(self.bytes())?;
        let mut data = ReplayData {
            magic: header.magic.map(|b| b as c_char),
            version: header.version,
            shottype_id: header.shottype_id,
            difficulty: header.difficulty,
            checksum: header.checksum,
            rng_value_1: header.rng_value_1,
            rng_value_2: header.rng_value_2,
            key: header.key as i8,
            rng_value_3: header.rng_value_3 as i8,
            date: header.date.map(|b| b as c_char),
            name: header.name.map(|b| b as c_char),
            score: header.score,
            slowdown_rate_2: header.slowdown_rate_2,
            slowdown_rate: header.slowdown_rate,
            slowdown_rate_3: header.slowdown_rate_3,
            ..Default::default()
        };
        for (slot, offset) in header.stage_replay_data.iter().enumerate() {
            data.stage_replay_data[slot] = if *offset == 0 {
                ptr::null_mut()
            } else if let Some(stage) = parse_replay_stage_header(self.bytes(), *offset as usize) {
                let handle = REPLAY_STAGE_CACHE.with(|cache| {
                    let mut list = cache.borrow_mut();
                    list.push(stage);
                    list.len()
                });
                handle as *mut ReplayStageData
            } else {
                ptr::null_mut()
            };
        }
        Some(data)
    }

    /// Validates the buffer with the ported replay checker.
    #[must_use]
    pub fn validate(&mut self) -> ZunResult {
        let len = (read_file_size().max(0) as usize).min(self.len);
        ValidateReplay(&mut self.bytes[..len])
    }
}

/// TODO(port): real `_mkdir("./replay")` / `FindFirstFile("th6_ud????.rpy")`.
#[must_use]
pub fn find_user_replay_paths() -> Vec<String> {
    let _ = std::fs::create_dir_all("./replay");
    let mut paths = Vec::new();
    if let Ok(entries) = std::fs::read_dir("./replay") {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if is_user_replay_name(&name) {
                paths.push(format!("./replay/{name}"));
            }
        }
    }
    // `FindFirstFile` on Windows/NTFS returns directory entries in filename
    // order; Linux `read_dir` order is filesystem-dependent, so sort to keep
    // user replay slots deterministic and matching the original.
    paths.sort();
    paths
}

/// `th6_ud????.rpy` pattern check (the four `?` are any characters).
#[must_use]
pub fn is_user_replay_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    bytes.len() == 14 && &bytes[..6] == b"th6_ud" && &bytes[10..] == b".rpy"
}

/// TODO(port): real `FileSystem::OpenPath`.
pub fn file_bytes(path: &str) -> Option<Vec<u8>> {
    file_system::open_path(path, TRUE)
}

/// TODO(port): real `FileSystem::WriteDataToFile`.
pub fn write_file(path: &str, data: &[u8]) {
    let _ = file_system::write_data_to_file(path, data);
}

fn be_u32(bytes: &[u8], at: usize) -> Option<u32> {
    let b = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

fn be_i32(bytes: &[u8], at: usize) -> Option<i32> {
    be_u32(bytes, at).map(|v| v as i32)
}

fn be_i64(bytes: &[u8], at: usize) -> Option<i64> {
    let b = bytes.get(at..at.checked_add(8)?)?;
    Some(i64::from_be_bytes([
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
    ]))
}

#[derive(Clone, Copy)]
struct TzifCounts {
    timecnt: usize,
    typecnt: usize,
    charcnt: usize,
    leapcnt: usize,
    isstdcnt: usize,
    isutcnt: usize,
}

fn tzif_counts(bytes: &[u8], header: usize) -> Option<TzifCounts> {
    if bytes.get(header..header.checked_add(4)?)? != b"TZif" {
        return None;
    }
    // Header layout: magic[4], version[1], reserved[15], then six u32
    // counts (isutcnt, isstdcnt, leapcnt, timecnt, typecnt, charcnt).
    let field = |slot: usize| be_u32(bytes, header + 20 + slot * 4);
    Some(TzifCounts {
        isutcnt: usize::try_from(field(0)?).ok()?,
        isstdcnt: usize::try_from(field(1)?).ok()?,
        leapcnt: usize::try_from(field(2)?).ok()?,
        timecnt: usize::try_from(field(3)?).ok()?,
        typecnt: usize::try_from(field(4)?).ok()?,
        charcnt: usize::try_from(field(5)?).ok()?,
    })
}

fn tzif_block_len(counts: TzifCounts, time_size: usize, leap_size: usize) -> Option<usize> {
    counts
        .timecnt
        .checked_mul(time_size.checked_add(1)?)?
        .checked_add(counts.typecnt.checked_mul(6)?)?
        .checked_add(counts.charcnt)?
        .checked_add(counts.leapcnt.checked_mul(leap_size)?)?
        .checked_add(counts.isstdcnt)?
        .checked_add(counts.isutcnt)
}

/// Parses a TZif v1/v2/v3 file and returns the UTC offset (seconds east) in
/// effect at `unix_secs`.
fn tzif_utc_offset(bytes: &[u8], unix_secs: i64) -> Option<i32> {
    let version = *bytes.get(4)?;
    let first = tzif_counts(bytes, 0)?;
    let (counts, block_data, time_size) = if matches!(version, b'2' | b'3' | b'4') {
        let first_len = tzif_block_len(first, 4, 8)?;
        let second_header = 44usize.checked_add(first_len)?;
        let second = tzif_counts(bytes, second_header)?;
        (second, second_header.checked_add(44)?, 8usize)
    } else {
        (first, 44usize, 4usize)
    };
    if counts.typecnt == 0 {
        return None;
    }
    let transitions = block_data;
    let indices = transitions.checked_add(counts.timecnt.checked_mul(time_size)?)?;
    let types = indices.checked_add(counts.timecnt)?;
    let types_end = types.checked_add(counts.typecnt.checked_mul(6)?)?;
    if types_end > bytes.len() {
        return None;
    }
    let mut type_index = 0usize;
    if counts.timecnt != 0 {
        let mut found = None;
        for i in 0..counts.timecnt {
            let at = transitions.checked_add(i.checked_mul(time_size)?)?;
            let timestamp = if time_size == 8 {
                be_i64(bytes, at)?
            } else {
                i64::from(be_i32(bytes, at)?)
            };
            if timestamp <= unix_secs {
                found = Some(i);
            } else {
                break;
            }
        }
        if let Some(i) = found {
            type_index = usize::from(*bytes.get(indices.checked_add(i)?)?);
        }
    }
    if type_index >= counts.typecnt {
        type_index = 0;
    }
    let offset = be_i32(bytes, types.checked_add(type_index.checked_mul(6)?)?)?;
    // Reject corrupt offsets outside +/- 24 hours.
    (offset.abs() <= 24 * 60 * 60).then_some(offset)
}

fn local_utc_offset(unix_secs: i64) -> i32 {
    if let Ok(tz) = std::env::var("TZ") {
        let tz = tz.strip_prefix(':').unwrap_or(&tz);
        if matches!(tz, "UTC" | "GMT" | "UTC0" | "GMT0") {
            return 0;
        }
        let path = if tz.starts_with('/') {
            Some(tz.to_owned())
        } else if !tz.is_empty() {
            Some(format!("/usr/share/zoneinfo/{tz}"))
        } else {
            None
        };
        if let Some(path) = path
            && let Ok(bytes) = std::fs::read(path)
            && let Some(offset) = tzif_utc_offset(&bytes, unix_secs)
        {
            return offset;
        }
        return 0;
    }
    std::fs::read("/etc/localtime")
        .ok()
        .and_then(|bytes| tzif_utc_offset(&bytes, unix_secs))
        .unwrap_or(0)
}

fn format_date_secs(secs: i64) -> [c_char; 9] {
    let days = secs.div_euclid(86_400);
    // Howard Hinnant's civil_from_days algorithm.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    if month <= 2 {
        year += 1;
    }
    let text = format!("{month:02}/{day:02}/{:02}", year.rem_euclid(100));
    let mut out = [0 as c_char; 9];
    for (slot, byte) in out.iter_mut().zip(text.as_bytes()) {
        *slot = *byte as c_char;
    }
    out
}

/// `_strdate`: formats the current local date as `MM/DD/YY`.
#[must_use]
pub fn format_date() -> [c_char; 9] {
    let unix_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    format_date_secs(unix_secs + i64::from(local_utc_offset(unix_secs)))
}

// ---------------------------------------------------------------------------
// Singleton accessors.
// ---------------------------------------------------------------------------

/// TODO(port): real `g_AnmManager`.
pub fn anm_manager() -> AnmManagerShim {
    AnmManagerShim::default()
}
/// TODO(port): real `g_SoundPlayer`.
pub fn sound_player() -> SoundPlayerShim {
    SoundPlayerShim::default()
}
/// Applies `f` to the real `g_Supervisor` from `crate::system::supervisor`.
pub fn with_supervisor<R>(f: impl FnOnce(&mut crate::system::supervisor::Supervisor) -> R) -> R {
    crate::system::supervisor::with_supervisor(f)
}
/// Applies `f` to the real `g_GameManager` from `crate::gamemanager`.
pub fn with_game_manager<R>(
    f: impl FnOnce(&mut crate::gamemanager::GameManager) -> R,
) -> R {
    crate::gamemanager::with_game_manager(f)
}
/// TODO(port): real `g_AsciiManager`.
pub fn ascii_manager() -> AsciiManagerHandle {
    AsciiManagerHandle
}

// ---------------------------------------------------------------------------
// i18n strings used by the score keyboard (original Japanese build values).
// ---------------------------------------------------------------------------

/// `TH_JP_KEYBOARD` from `i18n.tpl`; byte 0xA5 is Shift-JIS `･`, preserved so
/// the keyboard's 96 slots keep their original indices.
pub const TH_KEYBOARD: &[u8; 96] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZ.,:;\xA5@abcdefghijklmnopqrstuvwxyz+-/*=%0123456789(){}[]<>#!?'\"$      --";
/// `TH_UNKNOWN_SPELLCARD` from `i18n.tpl`: `"？？？？？"` in CP932/Shift-JIS
/// (the original Japanese v1.02h release).
pub const TH_UNKNOWN_SPELLCARD: &[u8] = &[
    0x81, 0x48, 0x81, 0x48, 0x81, 0x48, 0x81, 0x48, 0x81, 0x48,
];
/// `g_CharacterList` from `ResultScreen.cpp`, encoded in Shift-JIS like the
/// original Japanese string literals.
pub const CHARACTER_NAMES: [&[u8]; 6] = [
    // 博麗 霊夢 (霊)
    &[0x94, 0x8e, 0x97, 0xed, 0x20, 0x97, 0xec, 0x96, 0xb2, 0x20, 0x28, 0x97, 0xec, 0x29],
    // 博麗 霊夢 (夢)
    &[0x94, 0x8e, 0x97, 0xed, 0x20, 0x97, 0xec, 0x96, 0xb2, 0x20, 0x28, 0x96, 0xb2, 0x29],
    // 霧雨 魔理沙 (魔)
    &[0x96, 0xb6, 0x89, 0x4a, 0x20, 0x96, 0x82, 0x97, 0x9d, 0x8d, 0xb9, 0x20, 0x28, 0x96, 0x82, 0x29],
    // 霧雨 魔理沙 (恋)
    &[0x96, 0xb6, 0x89, 0x4a, 0x20, 0x96, 0x82, 0x97, 0x9d, 0x8d, 0xb9, 0x20, 0x28, 0x97, 0xf6, 0x29],
    // 冴月 麟 (花)
    &[0x8d, 0xe1, 0x8c, 0x8e, 0x20, 0x97, 0xd9, 0x20, 0x28, 0x89, 0xd4, 0x29],
    // 冴月 麟 (風)
    &[0x8d, 0xe1, 0x8c, 0x8e, 0x20, 0x97, 0xd9, 0x20, 0x28, 0x95, 0x97, 0x29],
];
/// TODO(port): from `AnmIdx.hpp`.
pub const ANM_SCRIPT_TEXT_RESULTSCREEN_CHARACTER_NAME: i32 = 0x708;

/// The default font size used by result-screen text VMs.
pub const RESULT_FONT_SIZE: u8 = DEFAULT_ANM_FONT_SIZE as u8;
/// Anchor used by result-screen text VMs.
pub const RESULT_TEXT_ANCHOR: AnmVmAnchor = AnmVmAnchor::AnmVmAnchorTopLeft;

/// TODO(port): from `Ending.cpp` / `MainMenu.cpp`; defined here so the shims
/// module does not need to import the screen modules for these two constants.
pub const RESULT_KEYBOARD_COLUMNS: usize = 16;
/// TODO(port): from `ResultScreen.hpp`.
pub const RESULT_KEYBOARD_ROWS: usize = 6;
/// TODO(port): from `ResultScreen.hpp`.
pub const RESULT_KEYBOARD_CHARACTERS: usize = RESULT_KEYBOARD_COLUMNS * RESULT_KEYBOARD_ROWS;
/// TODO(port): from `ResultScreen.hpp`.
pub const RESULT_KEYBOARD_SPACE: usize = 94;
/// TODO(port): from `ResultScreen.hpp`.
pub const RESULT_KEYBOARD_END: usize = 95;
/// TODO(port): from `ResultScreen.hpp`.
pub const RESULT_KEYBOARD: &[u8; 96] = TH_KEYBOARD;

#[cfg(test)]
mod tests {
    use std::mem::offset_of;

    use super::*;

    #[test]
    fn constants_match_the_original_build() {
        assert_eq!(REPLAY_VERSION, 0x0102);
        assert_eq!(TH6K_VERSION, 16);
        assert_eq!(CATK_COUNT, 64);
        assert_eq!(HSCR_NUM_DIFFICULTIES, 5);
        assert_eq!(HSCR_NUM_SCORES_SLOTS, 10);
        assert_eq!(TOTAL_REPLAY_COUNT, 60);
        assert_eq!(TH_KEYBOARD.len(), RESULT_KEYBOARD_CHARACTERS);
        assert_eq!(TH_KEYBOARD[30], 0xA5);
        assert_eq!(
            crate::compat::decode_shift_jis(&TH_KEYBOARD[30..31]),
            "･"
        );
        // The last two keyboard slots show SP/END sprites, so the raw '--'
        // bytes are replaced by the draw code rather than read as characters.
        assert_eq!(TH_KEYBOARD[RESULT_KEYBOARD_SPACE], b'-');
        assert_eq!(TH_KEYBOARD[RESULT_KEYBOARD_END], b'-');
    }

    #[test]
    fn japanese_result_strings_match_i18n_tpl() {
        assert_eq!(
            crate::compat::decode_shift_jis(TH_UNKNOWN_SPELLCARD),
            "？？？？？"
        );
        assert_eq!(
            crate::compat::decode_shift_jis(CHARACTER_NAMES[0]),
            "博麗 霊夢 (霊)"
        );
        assert_eq!(
            crate::compat::decode_shift_jis(CHARACTER_NAMES[3]),
            "霧雨 魔理沙 (恋)"
        );
        assert_eq!(
            crate::compat::decode_shift_jis(CHARACTER_NAMES[5]),
            "冴月 麟 (風)"
        );
    }

    #[test]
    fn user_replay_name_pattern() {
        assert!(is_user_replay_name("th6_ud0000.rpy"));
        assert!(is_user_replay_name("th6_udabcd.rpy"));
        assert!(!is_user_replay_name("th6_000.rpy"));
        assert!(!is_user_replay_name("th6_ud00000.rpy"));
        assert!(!is_user_replay_name("TH6_UD0000.rpy"));
    }

    #[test]
    fn format_date_shape() {
        let date = format_date();
        assert_eq!(date[2], b'/' as c_char);
        assert_eq!(date[5], b'/' as c_char);
        assert_eq!(date[8], 0);
    }

    #[test]
    fn format_date_secs_handles_epoch_and_leap_day() {
        let epoch = format_date_secs(0);
        let text: String = epoch[..8].iter().map(|&c| c as u8 as char).collect();
        assert_eq!(text, "01/01/70");
        let leap = format_date_secs(951_782_400); // 2000-02-29 UTC
        let text: String = leap[..8].iter().map(|&c| c as u8 as char).collect();
        assert_eq!(text, "02/29/00");
    }

    #[test]
    fn tzif_utc_offset_reads_v1_ttinfo() {
        let mut bytes = vec![0u8; 44];
        bytes[0..4].copy_from_slice(b"TZif");
        bytes[20..24].copy_from_slice(&0u32.to_be_bytes()); // isutcnt
        bytes[24..28].copy_from_slice(&0u32.to_be_bytes()); // isstdcnt
        bytes[28..32].copy_from_slice(&0u32.to_be_bytes()); // leapcnt
        bytes[32..36].copy_from_slice(&0u32.to_be_bytes()); // timecnt
        bytes[36..40].copy_from_slice(&1u32.to_be_bytes()); // typecnt
        bytes[40..44].copy_from_slice(&1u32.to_be_bytes()); // charcnt
        bytes.extend_from_slice(&(-10_800i32).to_be_bytes());
        bytes.push(0); // isdst
        bytes.push(0); // abbrind
        bytes.push(b'X');
        assert_eq!(tzif_utc_offset(&bytes, 0), Some(-10_800));
    }

    #[test]
    fn ascii_formatter_preserves_arguments() {
        let mut ascii = AsciiManagerShim::default();
        let pos = D3DXVECTOR3::new(1.0, 2.0, 3.0);
        ascii.AddFormat(
            &pos,
            "%2d %.2f%% %8s",
            &[
                FormatArg::Int(7),
                FormatArg::Float(1.234),
                FormatArg::Str(b"AB".to_vec()),
            ],
        );
        assert!(ascii.rendered[0].ends_with(" 7 1.23%       AB"));

        ascii.AddFormat(
            &pos,
            "%05d|%-5d|%.4d",
            &[
                FormatArg::Int(-7),
                FormatArg::Int(7),
                FormatArg::Int(-7),
            ],
        );
        assert!(ascii.rendered[1].ends_with("-0007|7    |-0007"));
    }

    #[test]
    fn ascii_formatter_string_width_counts_shift_jis_bytes() {
        let mut ascii = AsciiManagerShim::default();
        let pos = D3DXVECTOR3::new(1.0, 2.0, 3.0);
        ascii.AddFormat(
            &pos,
            "%8s",
            &[FormatArg::Str(vec![0x8d, 0x67, 0x96, 0x82, 0x8b, 0xbd])],
        );
        // 紅魔郷 is 6 Shift-JIS bytes, so `%8s` pads with two spaces.
        assert!(ascii.rendered[0].ends_with("  紅魔郷"));
        let raw = crate::ascii::with_ascii_manager(|am| am.strings[0].text[..8].to_vec());
        assert_eq!(
            raw,
            vec![
                b' ' as c_char,
                b' ' as c_char,
                0x8d_u8 as c_char,
                0x67,
                0x96_u8 as c_char,
                0x82_u8 as c_char,
                0x8b_u8 as c_char,
                0xbd_u8 as c_char,
            ]
        );
    }

    #[test]
    fn real_manager_field_order() {
        use crate::gamemanager::GameManager;
        use crate::system::supervisor::Supervisor;
        assert!(offset_of!(GameManager, catk) < offset_of!(GameManager, clrd));
        assert!(offset_of!(GameManager, clrd) < offset_of!(GameManager, pscr));
        assert!(offset_of!(Supervisor, cfg) < offset_of!(Supervisor, cur_state));
    }

    #[test]
    fn extra_unlock_logic() {
        let mut gm = crate::gamemanager::GameManager::new();
        assert!(!gm.IsExtraUnlocked(0, 0));
        for slot in gm.clrd[0].stages_cleared_without_continues.iter_mut() {
            *slot = ALL_CLEARED as u8;
        }
        assert!(gm.IsExtraUnlocked(0, 0));
        assert!(!gm.IsExtraUnlocked(1, 0));
    }

    #[test]
    fn replay_path_copy() {
        let mut gm = crate::gamemanager::GameManager::new();
        gm.set_replay_path("./replay/th6_01.rpy");
        assert_eq!(gm.replay_path[0], b'.' as c_char);
        assert_eq!(gm.replay_path[19], 0);
    }
}

}

pub use crate::ending::*;
pub use crate::mainmenu::*;
pub use crate::resultscreen::*;
pub use shims::*;
