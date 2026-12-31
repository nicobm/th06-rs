//! `system.cpp` and the rest of the supervisor, GameManager and window loop.
//!
//! The globals/input/file/log helpers from Cirno's `system.cpp` live in
//! [`global`]; the remaining submodules keep the supervisor, controller,
//! window loop and shim layers in the Cirno `/src` structure.

pub mod global {
//! Globals and helpers from the Cirno-Labs/th06 `system.cpp` translation:
//! input bits, the RNG, memory manager, error log and file-system helpers.

use crate::common::{BOOL, FALSE};
use crate::core::{Rng, ZunMemory};
use std::ffi::CStr;
use std::io::Write;
use std::sync::atomic::{AtomicI32, AtomicU16, Ordering};

pub const CHARACTER_COUNT: i32 = 2;
pub const SHOTTYPES_PER_CHARACTER: i32 = 2;
pub const SHOTTYPE_COUNT: i32 = CHARACTER_COUNT * SHOTTYPES_PER_CHARACTER;

#[must_use]
pub const fn shottype_id(character: i32, shottype: i32) -> i32 {
    character * SHOTTYPES_PER_CHARACTER + shottype
}

pub type ControllerButton = i16;
pub const INVALID_BUTTON: ControllerButton = -1;
#[must_use]
pub const fn is_invalid_button(button: ControllerButton) -> bool {
    button < 0
}

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouhouButtonIndex {
    Shoot = 0,
    Bomb = 1,
    Focus = 2,
    Menu = 3,
    Up = 4,
    Down = 5,
    Left = 6,
    Right = 7,
    Skip = 8,
}

pub mod button {
    use super::TouhouButtonIndex as I;
    #[must_use]
    pub const fn bit(index: I) -> u16 {
        1u16 << (index as u16)
    }

    pub const TH_BUTTON_SHOOT: u16 = bit(I::Shoot);
    pub const TH_BUTTON_BOMB: u16 = bit(I::Bomb);
    pub const TH_BUTTON_FOCUS: u16 = bit(I::Focus);
    pub const TH_BUTTON_MENU: u16 = bit(I::Menu);
    pub const TH_BUTTON_UP: u16 = bit(I::Up);
    pub const TH_BUTTON_DOWN: u16 = bit(I::Down);
    pub const TH_BUTTON_LEFT: u16 = bit(I::Left);
    pub const TH_BUTTON_RIGHT: u16 = bit(I::Right);
    pub const TH_BUTTON_SKIP: u16 = bit(I::Skip);
    pub const TH_BUTTON_Q: u16 = 1 << 9;
    pub const TH_BUTTON_S: u16 = 1 << 10;
    pub const TH_BUTTON_HOME: u16 = 1 << 11;
    pub const TH_BUTTON_ENTER: u16 = 1 << 12;

    pub const TH_BUTTON_UP_LEFT: u16 = TH_BUTTON_UP | TH_BUTTON_LEFT;
    pub const TH_BUTTON_UP_RIGHT: u16 = TH_BUTTON_UP | TH_BUTTON_RIGHT;
    pub const TH_BUTTON_DOWN_LEFT: u16 = TH_BUTTON_DOWN | TH_BUTTON_LEFT;
    pub const TH_BUTTON_DOWN_RIGHT: u16 = TH_BUTTON_DOWN | TH_BUTTON_RIGHT;
    pub const TH_BUTTON_DIRECTION: u16 =
        TH_BUTTON_DOWN | TH_BUTTON_RIGHT | TH_BUTTON_UP | TH_BUTTON_LEFT;
    pub const TH_BUTTON_SELECTMENU: u16 = TH_BUTTON_ENTER | TH_BUTTON_SHOOT;
    pub const TH_BUTTON_RETURNMENU: u16 = TH_BUTTON_MENU | TH_BUTTON_BOMB;
    pub const TH_BUTTON_WRONG_CHEATCODE: u16 = TH_BUTTON_SHOOT
        | TH_BUTTON_BOMB
        | TH_BUTTON_MENU
        | TH_BUTTON_Q
        | TH_BUTTON_S
        | TH_BUTTON_ENTER;
    pub const TH_BUTTON_ANY: u16 = 0xffff;
    pub const TH_BUTTON_REPLAY_CAPTURE: u16 =
        TH_BUTTON_SHOOT | TH_BUTTON_BOMB | TH_BUTTON_FOCUS | TH_BUTTON_SKIP | TH_BUTTON_DIRECTION;
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ControllerMapping {
    pub shoot_button: ControllerButton,
    pub bomb_button: ControllerButton,
    pub focus_button: ControllerButton,
    pub menu_button: ControllerButton,
    pub up_button: ControllerButton,
    pub down_button: ControllerButton,
    pub left_button: ControllerButton,
    pub right_button: ControllerButton,
    pub skip_button: ControllerButton,
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<ControllerMapping>() == 0x12);

static PREVIOUS_FRAME_KEYS: AtomicU16 = AtomicU16::new(0);
static CUR_FRAME_INPUT: AtomicU16 = AtomicU16::new(0);
static IS_EIGTH_FRAME_INPUT: AtomicU16 = AtomicU16::new(0);
static COUNT_FRAMES_HELD: AtomicU16 = AtomicU16::new(0);
static FOCUS_TIMER: AtomicU16 = AtomicU16::new(0);
static READ_FILE_SIZE: AtomicI32 = AtomicI32::new(0);

pub fn set_read_file_size(size: i32) {
    READ_FILE_SIZE.store(size, Ordering::Relaxed);
}

#[must_use]
pub fn read_file_size() -> i32 {
    READ_FILE_SIZE.load(Ordering::Relaxed)
}

#[must_use]
pub fn is_pressed(key: u16) -> bool {
    CUR_FRAME_INPUT.load(Ordering::Relaxed) & key != 0
}

#[must_use]
pub fn was_pressed(key: u16) -> bool {
    let cur = CUR_FRAME_INPUT.load(Ordering::Relaxed);
    (cur & key != 0) && (cur & key) != (PREVIOUS_FRAME_KEYS.load(Ordering::Relaxed) & key)
}

#[must_use]
pub fn was_pressed_repeating(key: u16) -> bool {
    was_pressed(key) || (is_pressed(key) && IS_EIGTH_FRAME_INPUT.load(Ordering::Relaxed) != 0)
}

pub fn set_frame_input(previous: u16, current: u16, eighth: u16) {
    PREVIOUS_FRAME_KEYS.store(previous, Ordering::Relaxed);
    CUR_FRAME_INPUT.store(current, Ordering::Relaxed);
    IS_EIGTH_FRAME_INPUT.store(eighth, Ordering::Relaxed);
}

#[must_use]
pub fn cur_frame_input() -> u16 {
    CUR_FRAME_INPUT.load(Ordering::Relaxed)
}
#[must_use]
pub fn previous_frame_keys() -> u16 {
    PREVIOUS_FRAME_KEYS.load(Ordering::Relaxed)
}

pub fn set_count_frames_inputs_were_held(value: u16) {
    COUNT_FRAMES_HELD.store(value, Ordering::Relaxed);
}
#[must_use]
pub fn count_frames_inputs_were_held() -> u16 {
    COUNT_FRAMES_HELD.load(Ordering::Relaxed)
}

pub fn set_focus_timer(value: u16) {
    FOCUS_TIMER.store(value, Ordering::Relaxed);
}
#[must_use]
pub fn focus_timer() -> u16 {
    FOCUS_TIMER.load(Ordering::Relaxed)
}

pub fn init_rng(seed: u16) {
    RNG.with(|rng| rng.borrow_mut().initialize(seed));
}

pub fn with_rng<R>(f: impl FnOnce(&mut Rng) -> R) -> R {
    RNG.with(|rng| f(&mut rng.borrow_mut()))
}

thread_local! {
    pub static ZUN_MEMORY_MGR: std::cell::RefCell<ZunMemory> =
        const { std::cell::RefCell::new(ZunMemory::new()) };
    pub static RNG: std::cell::RefCell<Rng> = const { std::cell::RefCell::new(Rng::new(0)) };
}

/// `TH_JP_ERR_LOGGER_START` from `i18n.tpl`.
pub const TH_ERR_LOGGER_START: &str =
    "東方動作記録 --------------------------------------------- \n";
/// `sizeof(GameErrorContext::m_Buffer)`.
pub const GAME_ERROR_BUFFER_SIZE: usize = 0x800;

/// `GameErrorContext` from `Global.hpp`; a 0x800-byte log buffer plus a flag.
pub struct GameErrorContext {
    pub buffer: Vec<u8>,
    pub show_message_box: BOOL,
}

impl Default for GameErrorContext {
    fn default() -> Self {
        Self::new()
    }
}

impl GameErrorContext {
    #[must_use]
    pub fn new() -> Self {
        let mut this = Self {
            buffer: Vec::with_capacity(GAME_ERROR_BUFFER_SIZE),
            show_message_box: FALSE,
        };
        this.log(TH_ERR_LOGGER_START);
        this
    }

    pub fn reset_context(&mut self) {
        // C++ rewinds `m_BufferEnd` to `m_Buffer` and writes `'\0'` there;
        // the next Log overwrites it from the start.
        self.buffer.clear();
    }

    pub fn log(&mut self, message: &str) {
        // `GameErrorContext::Log` appends the formatted string verbatim (the
        // localized messages already contain their own newline) and only if
        // it fits strictly before `m_Buffer[sizeof(m_Buffer) - 1]`.
        let msg = message.as_bytes();
        if self.buffer.len() + msg.len() < GAME_ERROR_BUFFER_SIZE - 1 {
            self.buffer.extend_from_slice(msg);
        }
    }

    pub fn fatal(&mut self, message: &str) {
        self.show_message_box = 1;
        self.log(message);
    }

    /// Formatted `Log` equivalent using the `%s`/`%d` subset from C varargs.
    pub fn log_fmt_str(&mut self, fmt: &str, args: &[&dyn std::fmt::Display]) {
        let text = format_log_message(fmt, args);
        self.log(&text);
    }

    /// Formatted `Fatal` equivalent.
    pub fn fatal_fmt_str(&mut self, fmt: &str, args: &[&dyn std::fmt::Display]) {
        self.show_message_box = 1;
        let text = format_log_message(fmt, args);
        self.log(&text);
    }

    /// Writes `./log.txt` when anything was logged, like the original `Flush`.
    pub fn flush(&mut self) {
        if !self.buffer.is_empty() && self.buffer.last() != Some(&0) {
            self.log("---------------------------------------------------------- \n");
            if let Ok(mut file) = std::fs::File::create("./log.txt") {
                let _ = file.write_all(&self.buffer);
            }
        }
    }

    /// C-style varargs convenience: formats a NUL-terminated format string.
    pub fn log_fmt(&mut self, fmt: &CStr, args: &[&dyn std::fmt::Display]) {
        let text = format_log_message(&fmt.to_string_lossy(), args);
        self.log(&text);
    }
}

fn format_log_message(fmt: &str, args: &[&dyn std::fmt::Display]) -> String {
    let bytes = fmt.as_bytes();
    let mut out = String::new();
    let mut arg_idx = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] != b'%' {
            let Some(ch) = fmt[i..].chars().next() else {
                break;
            };
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        let start = i;
        i += 1;
        if i < bytes.len() && bytes[i] == b'%' {
            out.push('%');
            i += 1;
            continue;
        }
        let mut left_align = false;
        let mut zero_pad = false;
        while i < bytes.len() {
            match bytes[i] {
                b'-' => left_align = true,
                b'0' => zero_pad = true,
                b'+' | b' ' => {}
                _ => break,
            }
            i += 1;
        }
        let width_start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        let width: usize = fmt[width_start..i].parse().unwrap_or(0);
        let mut precision = None;
        if i < bytes.len() && bytes[i] == b'.' {
            i += 1;
            let precision_start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            precision = Some(if i > precision_start {
                fmt[precision_start..i].parse().unwrap_or(0)
            } else {
                0
            });
        }
        if i >= bytes.len() {
            out.push_str(&fmt[start..]);
            break;
        }
        let conv = bytes[i];
        i += 1;
        if conv == b'%' {
            out.push('%');
            continue;
        }
        let Some(arg) = args.get(arg_idx) else {
            out.push_str(&fmt[start..i]);
            continue;
        };
        arg_idx += 1;
        let raw = arg.to_string();
        match conv {
            b's' => {
                let limited = if let Some(limit) = precision {
                    let mut end = raw.len();
                    let mut count = 0usize;
                    for (idx, ch) in raw.char_indices() {
                        let next = count + ch.len_utf8();
                        if next > limit {
                            end = idx;
                            break;
                        }
                        count = next;
                    }
                    &raw[..end]
                } else {
                    raw.as_str()
                };
                let len = limited.chars().count();
                let pad = width.saturating_sub(len);
                if left_align {
                    out.push_str(limited);
                    for _ in 0..pad {
                        out.push(' ');
                    }
                } else {
                    for _ in 0..pad {
                        out.push(' ');
                    }
                    out.push_str(limited);
                }
            }
            b'd' | b'i' | b'u' => {
                let value = if conv == b'u' {
                    raw.parse::<u64>().map(|v| v.to_string())
                } else {
                    raw.parse::<i64>().map(|v| v.to_string())
                }
                .unwrap_or_else(|_| raw.clone());
                let (sign, digits) = value
                    .strip_prefix('-')
                    .map_or(("", value.as_str()), |rest| ("-", rest));
                let leading_zeros = precision.unwrap_or(0).saturating_sub(digits.len());
                let content_len = sign.len() + leading_zeros + digits.len();
                let pad = width.saturating_sub(content_len);
                if left_align {
                    out.push_str(sign);
                    for _ in 0..leading_zeros {
                        out.push('0');
                    }
                    out.push_str(digits);
                    for _ in 0..pad {
                        out.push(' ');
                    }
                } else if zero_pad && precision.is_none() {
                    out.push_str(sign);
                    for _ in 0..pad {
                        out.push('0');
                    }
                    out.push_str(digits);
                } else {
                    for _ in 0..pad {
                        out.push(' ');
                    }
                    out.push_str(sign);
                    for _ in 0..leading_zeros {
                        out.push('0');
                    }
                    out.push_str(digits);
                }
            }
            _ => out.push_str(&fmt[start..i]),
        }
    }
    out
}

thread_local! {
    pub static GAME_ERROR_CONTEXT: std::cell::RefCell<GameErrorContext> =
        std::cell::RefCell::new(GameErrorContext::new());
}

pub mod file_system {
    use crate::common::{BOOL, FALSE};

    /// `FileSystem::OpenPath`: external resources (saves, replays, config) are
    /// read directly from disk, while game resources come from the PBG3
    /// archives (with the port's loose-file fallback). Sets `g_ReadFileSize` on
    /// success just like the original.
    #[must_use]
    pub fn open_path(filepath: &str, is_external_resource: BOOL) -> Option<Vec<u8>> {
        let bytes = if is_external_resource != FALSE {
            std::fs::read(filepath).ok()?
        } else {
            crate::assets::with_assets(|assets| assets.open(filepath))?
        };
        super::set_read_file_size(bytes.len() as i32);
        Some(bytes)
    }

    pub fn write_data_to_file(path: &str, data: &[u8]) -> i32 {
        use std::io::Write;

        let Ok(mut file) = std::fs::File::create(path) else {
            return -1;
        };
        if file.write_all(data).is_err() {
            return -2;
        }
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_data_to_file_matches_cpp_error_codes() {
        let dir = std::env::temp_dir();
        let path = dir.join(format!("th06-write-test-{}.bin", std::process::id()));
        let path_str = path.to_string_lossy().into_owned();
        assert_eq!(file_system::write_data_to_file(&path_str, b"abc"), 0);
        assert_eq!(std::fs::read(&path).ok().as_deref(), Some(&b"abc"[..]));
        let _ = std::fs::remove_file(&path);
        let missing_dir_path = dir.join(format!(
            "th06-write-missing-dir-{}/file.bin",
            std::process::id()
        ));
        assert_eq!(
            file_system::write_data_to_file(&missing_dir_path.to_string_lossy(), b"abc"),
            -1
        );
        if std::path::Path::new("/dev/full").exists() {
            assert_eq!(file_system::write_data_to_file("/dev/full", b"abc"), -2);
        }
    }

    #[test]
    fn error_context_logs_verbatim_and_honors_buffer_limit() {
        let mut ctx = GameErrorContext::new();
        assert_eq!(String::from_utf8_lossy(&ctx.buffer), TH_ERR_LOGGER_START);
        ctx.log("line\n");
        assert!(String::from_utf8_lossy(&ctx.buffer).ends_with("line\n"));
        assert!(!String::from_utf8_lossy(&ctx.buffer).contains("line\n\n"));

        ctx.reset_context();
        ctx.log_fmt_str("value %s / %d\n", &[&"x", &7]);
        assert_eq!(ctx.buffer, b"value x / 7\n");
        ctx.reset_context();
        ctx.log_fmt_str("%04d %-3s %%\n", &[&-7, &"xy"]);
        assert_eq!(ctx.buffer, b"-007 xy  %\n");

        ctx.reset_context();
        ctx.log(&"a".repeat(GAME_ERROR_BUFFER_SIZE));
        assert!(ctx.buffer.is_empty());
        ctx.log(&"a".repeat(GAME_ERROR_BUFFER_SIZE - 2));
        assert_eq!(ctx.buffer.len(), GAME_ERROR_BUFFER_SIZE - 2);
        ctx.log("b");
        assert_eq!(ctx.buffer.len(), GAME_ERROR_BUFFER_SIZE - 2);

        ctx.reset_context();
        ctx.fatal_fmt_str("bad %s\n", &[&"file"]);
        assert_eq!(ctx.show_message_box, 1);
        assert_eq!(ctx.buffer, b"bad file\n");
    }
}

}
pub mod controller {
//! Plug-and-play, 100% safe pure-Rust Linux joystick/gamepad backend
//! (`Controller.cpp` equivalent for Linux).
//!
//! Uses only standard file I/O (`std::fs`) with zero `unsafe` and zero C
//! libraries:
//! - Background hotplug monitor scans `/dev/input/js*` (Linux `joydev`,
//!   preferred because the kernel normalizes every analog axis to
//!   `-32767..=32767`) and falls back to `/dev/input/event*` (`evdev`) when a
//!   gamepad has no `js*` sibling (e.g., distros/containers without `joydev`).
//! - Reads `/sys/class/input/<node>/device/capabilities/{abs,key}` and
//!   `properties` to filter out accelerometers, motion sensors, touchpads,
//!   tablets, and mice, and to identify exact `ABS_*` / `BTN_*` codes so
//!   resting analog triggers (`-32767`) never cause phantom directional input.
//! - Ignores stale kernel `JS_EVENT_INIT` axis/button values (which often
//!   report `-32767` on untouched `0..255` USB HID sticks) so connecting a
//!   controller never leaves `UP` or any button stuck pressed.
//! - Connecting or disconnecting a controller while the game is already running
//!   takes effect automatically within ~250 ms; disconnecting immediately
//!   clears that device's inputs so no button or direction can ever stick.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use crate::core::{button, ControllerMapping, INVALID_BUTTON};

// Linux input event constants (ABI-stable across all Linux kernels).
const JS_EVENT_BUTTON: u8 = 0x01;
const JS_EVENT_AXIS: u8 = 0x02;
const JS_EVENT_INIT: u8 = 0x80;

const EV_KEY: u16 = 0x01;
const EV_ABS: u16 = 0x03;

const INPUT_PROP_ACCELEROMETER: u16 = 0x06;

const ABS_X: u16 = 0x00;
const ABS_Y: u16 = 0x01;
const ABS_HAT0X: u16 = 0x10;
const ABS_HAT0Y: u16 = 0x11;

const BTN_MISC: u16 = 0x100;
const BTN_LEFT: u16 = 0x110;
const BTN_JOYSTICK: u16 = 0x120;
const BTN_A: u16 = 0x130; // BTN_SOUTH — Xbox A / PS Cross
const BTN_B: u16 = 0x131; // BTN_EAST — Xbox B / PS Circle
const BTN_X: u16 = 0x133; // BTN_NORTH — Xbox X / PS Square (Linux xpad sends 0x133 for X)
const BTN_TR: u16 = 0x137; // Xbox RB / PS R1
const BTN_SELECT: u16 = 0x13a; // Xbox View / Back
const BTN_START: u16 = 0x13b; // Xbox Menu (≡) / Start
const BTN_THUMBR: u16 = 0x13e;
const BTN_TOOL_PEN: u16 = 0x140;
const BTN_TOUCH: u16 = 0x14a;
const BTN_DPAD_UP: u16 = 0x220;
const BTN_DPAD_DOWN: u16 = 0x221;
const BTN_DPAD_LEFT: u16 = 0x222;
const BTN_DPAD_RIGHT: u16 = 0x223;
const BTN_TRIGGER_HAPPY1: u16 = 0x2c0;
const BTN_TRIGGER_HAPPY40: u16 = 0x2e7;
const KEY_MAX: u16 = 0x2ff;

/// Default radial deadzone (normalized `0.0..=1.0`) for modern circular analog
/// sticks when `pad_x_axis` / `pad_y_axis` is at EoSD's default (`600`) or `0`.
const DEFAULT_RADIAL_DEADZONE: f32 = 0.28;
const HAT_THRESHOLD: i32 = 16_384;

/// Maps normalized circular analog stick coordinates (`-32767..=32767`) to
/// 8-way `TH_BUTTON_*` directional bits using a radial deadzone and 8 equal
/// 45-degree sectors (eliminating the diagonal deadzone/narrow-cone artifact
/// of square per-axis thresholds on circular thumbsticks).
#[must_use]
pub fn stick_direction_bits(stick_x: i32, stick_y: i32, pad_x: i16, pad_y: i16) -> u16 {
    let avg_cfg = match (pad_x > 0, pad_y > 0) {
        (true, true) => (f32::from(pad_x.clamp(200, 950)) + f32::from(pad_y.clamp(200, 950))) * 0.5,
        (true, false) => f32::from(pad_x.clamp(200, 950)),
        (false, true) => f32::from(pad_y.clamp(200, 950)),
        (false, false) => 600.0,
    };
    let radial_deadzone = ((avg_cfg / 600.0) * DEFAULT_RADIAL_DEADZONE).clamp(0.12, 0.55);

    let nx = stick_x as f32 / 32_767.0;
    let ny = stick_y as f32 / 32_767.0;
    if nx.hypot(ny) < radial_deadzone {
        return 0;
    }

    let angle = ny.atan2(nx);
    let sector =
        ((angle + std::f32::consts::PI) / std::f32::consts::FRAC_PI_4 + 0.5).floor() as i32 & 7;
    match sector {
        0 => button::TH_BUTTON_LEFT,
        1 => button::TH_BUTTON_UP_LEFT,
        2 => button::TH_BUTTON_UP,
        3 => button::TH_BUTTON_UP_RIGHT,
        4 => button::TH_BUTTON_RIGHT,
        5 => button::TH_BUTTON_DOWN_RIGHT,
        6 => button::TH_BUTTON_DOWN,
        7 => button::TH_BUTTON_DOWN_LEFT,
        _ => 0,
    }
}

fn debug_enabled() -> bool {
    static DEBUG: OnceLock<bool> = OnceLock::new();
    *DEBUG.get_or_init(|| std::env::var_os("TH06_DEBUG_GAMEPAD").is_some())
}

/// Decoded 8-byte Linux `struct js_event`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JsEvent {
    pub time: u32,
    pub value: i16,
    pub event_type: u8,
    pub number: u8,
}

impl JsEvent {
    #[must_use]
    pub fn from_le_bytes(buf: [u8; 8]) -> Self {
        Self {
            time: u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]),
            value: i16::from_le_bytes([buf[4], buf[5]]),
            event_type: buf[6],
            number: buf[7],
        }
    }

    #[must_use]
    pub const fn kind(self) -> u8 {
        self.event_type & !JS_EVENT_INIT
    }

    #[must_use]
    pub const fn is_init(self) -> bool {
        self.event_type & JS_EVENT_INIT != 0
    }
}

/// Decoded Linux `struct input_event` (evdev).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EvdevEvent {
    pub event_type: u16,
    pub code: u16,
    pub value: i32,
}

impl EvdevEvent {
    #[cfg(target_pointer_width = "64")]
    pub const BYTE_SIZE: usize = 24;
    #[cfg(target_pointer_width = "32")]
    pub const BYTE_SIZE: usize = 16;

    #[must_use]
    pub fn from_le_bytes(buf: &[u8]) -> Option<Self> {
        if buf.len() < Self::BYTE_SIZE {
            return None;
        }
        let off = Self::BYTE_SIZE - 8;
        Some(Self {
            event_type: u16::from_le_bytes([buf[off], buf[off + 1]]),
            code: u16::from_le_bytes([buf[off + 2], buf[off + 3]]),
            value: i32::from_le_bytes([buf[off + 4], buf[off + 5], buf[off + 6], buf[off + 7]]),
        })
    }
}

/// Parses a Linux sysfs hex bitmask (e.g. `/sys/class/input/js0/device/capabilities/abs`)
/// into an ascending list of set bit indices.
///
/// Linux prints space-separated `unsigned long` hex words from most-significant
/// word to least-significant word.
#[must_use]
pub fn parse_linux_bitmask(text: &str) -> Vec<u16> {
    let word_bits = usize::BITS as usize;
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut set_bits = Vec::new();
    for (word_idx, word) in words.iter().rev().enumerate() {
        let Ok(val) = usize::from_str_radix(word, 16) else {
            continue;
        };
        if val == 0 {
            continue;
        }
        for bit in 0..word_bits {
            if (val & (1usize << bit)) != 0 {
                let code = word_idx * word_bits + bit;
                if let Ok(code_u16) = u16::try_from(code) {
                    set_bits.push(code_u16);
                }
            }
        }
    }
    set_bits
}

/// Computes the exact `joydev` button-index -> Linux `BTN_*` mapping from the
/// set bits in `capabilities/key`, mirroring `drivers/input/joydev.c`.
#[must_use]
pub fn joydev_button_map_from_key_bits(key_bits: &[u16]) -> Vec<u16> {
    let mut out = Vec::new();
    for &code in key_bits {
        if (BTN_JOYSTICK..=KEY_MAX).contains(&code) {
            out.push(code);
        }
    }
    for &code in key_bits {
        if (BTN_MISC..BTN_JOYSTICK).contains(&code) {
            out.push(code);
        }
    }
    out
}

/// Returns `true` if `key_bits` advertises a real joystick or gamepad and is
/// not a mouse, tablet, stylus, or zero-button motion sensor.
#[must_use]
pub fn is_gamepad_key_caps(key_bits: &[u16]) -> bool {
    let has_pad_btn = key_bits.iter().any(|&code| {
        (BTN_JOYSTICK..=BTN_THUMBR).contains(&code)
            || (BTN_TRIGGER_HAPPY1..=BTN_TRIGGER_HAPPY40).contains(&code)
    });
    if !has_pad_btn {
        return false;
    }
    let has_pointer_btn = key_bits
        .iter()
        .any(|&code| matches!(code, BTN_LEFT | BTN_TOUCH | BTN_TOOL_PEN));
    !(has_pointer_btn && !key_bits.contains(&BTN_A))
}

/// Default Xbox-style `ControllerMapping`:
/// - `A` (0) = Shoot / Confirm
/// - `B` (1) = Bomb / Cancel
/// - `RB` (5) = Focus (slow movement)
/// - `X` (2) = Skip dialogue
/// - Directions / menu = `INVALID_BUTTON` (handled by stick/D-pad & Start)
#[must_use]
pub const fn default_xbox_mapping() -> ControllerMapping {
    ControllerMapping {
        shoot_button: 0,
        bomb_button: 1,
        focus_button: 5,
        menu_button: INVALID_BUTTON,
        up_button: INVALID_BUTTON,
        down_button: INVALID_BUTTON,
        left_button: INVALID_BUTTON,
        right_button: INVALID_BUTTON,
        skip_button: 2,
    }
}

/// Returns `true` if `m` is an older/legacy default mapping that would cause
/// Shoot (`A`) to overlap with Focus (`focus_button == 0`) or LB/Start to
/// trigger directions (`0..8`).
#[must_use]
pub const fn is_legacy_placeholder_mapping(m: ControllerMapping) -> bool {
    let is_0_to_8 = m.shoot_button == 0
        && m.bomb_button == 1
        && m.focus_button == 2
        && m.menu_button == 3
        && m.up_button == 4
        && m.down_button == 5
        && m.left_button == 6
        && m.right_button == 7
        && m.skip_button == 8;
    let is_shoot_focus_overlap = m.shoot_button == 0
        && m.bomb_button == 1
        && (m.focus_button == 0 || m.focus_button == 2)
        && m.menu_button == INVALID_BUTTON
        && m.up_button == INVALID_BUTTON
        && m.down_button == INVALID_BUTTON
        && m.left_button == INVALID_BUTTON
        && m.right_button == INVALID_BUTTON
        && m.skip_button == INVALID_BUTTON;
    is_0_to_8 || is_shoot_focus_overlap
}

/// Sanitizes legacy default mappings into [`default_xbox_mapping`].
#[must_use]
pub const fn sanitize_mapping(m: ControllerMapping) -> ControllerMapping {
    if is_legacy_placeholder_mapping(m) {
        default_xbox_mapping()
    } else {
        m
    }
}

/// Range inference mode for `evdev` fallback (`ABS_X`/`ABS_Y`) when `joydev`
/// is unavailable and `EVIOCGABS` is not called.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum EvdevAxisMode {
    /// Default signed 16-bit (`-32768..=32767`, centered at `0`).
    #[default]
    Signed16,
    /// Unsigned 8-bit (`0..=255`, centered at `128`), e.g. DualShock/DualSense
    /// or generic USB HID pads. Immediately switches to `Signed16` or
    /// `Unsigned16` if any value `< 0` or `> 255` arrives.
    Unsigned8,
    /// Unsigned 16-bit (`0..=65535`, centered at `32768`).
    Unsigned16,
}

/// Safe auto-calibrating tracker for `evdev` analog stick axes (`0..255`,
/// `-32768..32767`, or `0..65535`).
#[derive(Clone, Copy, Debug, Default)]
pub struct EvdevAxisTracker {
    seen: bool,
    mode: EvdevAxisMode,
    /// Previous raw value, used to detect sudden jumps from `~128` straight to
    /// `0` on signed sticks that briefly drifted through `120..=136`.
    last_raw: i32,
}

impl EvdevAxisTracker {
    /// Normalizes a raw `evdev` axis value into `-32767..=32767`.
    ///
    /// Never turns a resting `Signed16` stick drifting through `96..=160` -> `0`
    /// into `-32767` (stuck UP/LEFT).
    pub fn normalize(&mut self, value: i32) -> i32 {
        if !self.seen {
            self.seen = true;
            self.last_raw = value;
            self.mode = if (120..=136).contains(&value) {
                EvdevAxisMode::Unsigned8
            } else if (28_672..=36_864).contains(&value) {
                EvdevAxisMode::Unsigned16
            } else {
                EvdevAxisMode::Signed16
            };
            // Treat the first sample as resting center so an untouched stick
            // can never trigger directional input on open.
            return 0;
        }

        // Any negative or >255 value disproves Unsigned8 immediately.
        if value < 0 {
            self.mode = EvdevAxisMode::Signed16;
        } else if value > 255 && self.mode == EvdevAxisMode::Unsigned8 {
            self.mode = if value > 32_767 {
                EvdevAxisMode::Unsigned16
            } else {
                EvdevAxisMode::Signed16
            };
        } else if self.mode == EvdevAxisMode::Unsigned8
            && value == 0
            && (120..=136).contains(&self.last_raw)
        {
            // A real 0..255 thumbstick rarely teleports from 128 directly to 0
            // without intermediate samples, whereas a Signed16 stick drifting
            // at ~125 frequently settles directly to 0.
            self.mode = EvdevAxisMode::Signed16;
        }

        self.last_raw = value;

        match self.mode {
            EvdevAxisMode::Signed16 => value.clamp(-32_767, 32_767),
            EvdevAxisMode::Unsigned8 => {
                let scaled = ((i64::from(value) - 128) * 32_767) / 127;
                scaled.clamp(-32_767, 32_767) as i32
            }
            EvdevAxisMode::Unsigned16 => {
                let scaled = ((i64::from(value) - 32_768) * 32_767) / 32_767;
                scaled.clamp(-32_767, 32_767) as i32
            }
        }
    }
}

/// Live state tracked for one connected controller.
#[derive(Clone, Debug, Default)]
pub struct DeviceState {
    pub num_buttons: u16,
    /// Whether sysfs verified this device has gamepad buttons. When `false`
    /// (sysfs unreadable), the device stays muted until `JS_EVENT_INIT` proves
    /// it has at least 2 buttons so zero-button sensors cannot inject input.
    pub verified_gamepad: bool,
    /// Raw 32-button state (`0x80` when pressed, matching DirectInput `rgbButtons`).
    pub raw_buttons: [u8; 32],
    /// Semantic Linux `BTN_*` codes currently held down.
    pub pressed_btn_codes: HashSet<u16>,
    /// Left analog stick X/Y normalized to `-32767..=32767`.
    pub stick_x: i32,
    pub stick_y: i32,
    /// D-pad hat X/Y normalized to `-32767..=32767`.
    pub hat_x: i32,
    pub hat_y: i32,
    /// Axis index -> Linux `ABS_*` code (for `joydev`).
    pub axis_map: Vec<u16>,
    /// Button index -> Linux `BTN_*` code (for `joydev`).
    pub button_map: Vec<u16>,
    /// When sysfs `capabilities/abs` is absent, tracks which axes initialized
    /// near zero (centered sticks/hats) versus `-32767` (resting analog triggers).
    pub init_centered_axes: HashSet<u8>,
    /// Evdev raw button code -> 0..31 index for `Keyconfig`.
    pub evdev_button_indices: HashMap<u16, usize>,
    /// Evdev auto-calibration for `ABS_X`/`ABS_Y` when `joydev` is absent.
    pub evdev_x_range: EvdevAxisTracker,
    pub evdev_y_range: EvdevAxisTracker,
}

impl DeviceState {
    pub fn apply_js_event(&mut self, ev: JsEvent) {
        let idx = ev.number as usize;
        match ev.kind() {
            JS_EVENT_BUTTON => {
                if (ev.number as u16) + 1 > self.num_buttons {
                    self.num_buttons = (ev.number as u16) + 1;
                }
                if self.num_buttons >= 2 {
                    self.verified_gamepad = true;
                }
                // Ignore synthetic JS_EVENT_INIT button snapshots so stale or
                // mode-switch bits reported on open never stick pressed.
                if ev.is_init() {
                    return;
                }
                let pressed = ev.value != 0;
                if idx < self.raw_buttons.len() {
                    self.raw_buttons[idx] = if pressed { 0x80 } else { 0 };
                }
                if let Some(&code) = self.button_map.get(idx) {
                    if pressed {
                        self.pressed_btn_codes.insert(code);
                    } else {
                        self.pressed_btn_codes.remove(&code);
                    }
                }
            }
            JS_EVENT_AXIS => {
                let val = i32::from(ev.value);
                // Ignore synthetic JS_EVENT_INIT axis snapshots for live stick
                // and hat state: Linux joydev frequently reports `-32767` for
                // untouched `0..255` USB HID sticks before their first HID
                // report, which would otherwise stick UP/LEFT on open.
                if ev.is_init() {
                    if val.abs() < 8_000 {
                        self.init_centered_axes.insert(ev.number);
                    }
                    return;
                }
                if let Some(&abs_code) = self.axis_map.get(idx) {
                    match abs_code {
                        ABS_X => self.stick_x = val,
                        ABS_Y => self.stick_y = val,
                        ABS_HAT0X => self.hat_x = val,
                        ABS_HAT0Y => self.hat_y = val,
                        _ => {}
                    }
                } else {
                    // Fallback when sysfs `capabilities/abs` is not readable:
                    // Axis 0/1 = Left stick; later centered axes that jump to
                    // exact ±32767 act as hat X/Y (ignoring resting triggers).
                    match ev.number {
                        0 => self.stick_x = val,
                        1 => self.stick_y = val,
                        n if self.init_centered_axes.contains(&n)
                            && (n == 4 || n == 6)
                            && (val == 0 || val.abs() >= 30_000) =>
                        {
                            self.hat_x = val;
                        }
                        n if self.init_centered_axes.contains(&n)
                            && (n == 5 || n == 7)
                            && (val == 0 || val.abs() >= 30_000) =>
                        {
                            self.hat_y = val;
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    pub fn apply_evdev_event(&mut self, ev: EvdevEvent) {
        match ev.event_type {
            EV_KEY => {
                let pressed = ev.value != 0;
                if pressed {
                    self.pressed_btn_codes.insert(ev.code);
                } else {
                    self.pressed_btn_codes.remove(&ev.code);
                }
                if let Some(&idx) = self.evdev_button_indices.get(&ev.code)
                    && idx < self.raw_buttons.len() {
                        self.raw_buttons[idx] = if pressed { 0x80 } else { 0 };
                    }
            }
            EV_ABS => match ev.code {
                ABS_X => self.stick_x = self.evdev_x_range.normalize(ev.value),
                ABS_Y => self.stick_y = self.evdev_y_range.normalize(ev.value),
                ABS_HAT0X => self.hat_x = ev.value.clamp(-1, 1) * 32_767,
                ABS_HAT0Y => self.hat_y = ev.value.clamp(-1, 1) * 32_767,
                _ => {}
            },
            _ => {}
        }
    }

    /// Converts this controller's live state into EoSD `TH_BUTTON_*` bits,
    /// combining out-of-the-box semantic gamepad controls with any explicit
    /// `g_ControllerMapping` bindings.
    #[must_use]
    pub fn to_input_bits(&self, mapping: ControllerMapping, pad_x: i16, pad_y: i16) -> u16 {
        if !self.verified_gamepad {
            return 0;
        }
        let mapping = sanitize_mapping(mapping);
        let mut bits = 0u16;

        // Radial deadzone + 8 equal 45-degree sectors for the circular analog
        // stick, plus independent digital D-pad hat checks.
        bits |= stick_direction_bits(self.stick_x, self.stick_y, pad_x, pad_y);

        if self.hat_x <= -HAT_THRESHOLD {
            bits |= button::TH_BUTTON_LEFT;
        }
        if self.hat_x >= HAT_THRESHOLD {
            bits |= button::TH_BUTTON_RIGHT;
        }
        if self.hat_y <= -HAT_THRESHOLD {
            bits |= button::TH_BUTTON_UP;
        }
        if self.hat_y >= HAT_THRESHOLD {
            bits |= button::TH_BUTTON_DOWN;
        }

        let has_semantic_gamepad =
            self.button_map.contains(&BTN_A) || self.evdev_button_indices.contains_key(&BTN_A);

        if has_semantic_gamepad {
            // Exact Xbox layout (matching the modern Steam remaster):
            // - A (`BTN_A`) = Shoot / Confirm
            // - B (`BTN_B`) = Bomb / Cancel
            // - RB (`BTN_TR`) = Focus (slow movement)
            // - X (`BTN_X`) = Skip dialogue
            // - Start / Menu ≡ (`BTN_START`) = Pause (TH_BUTTON_MENU)
            // - Select / View (`BTN_SELECT`) = unassigned (must not pause)
            // - Y (`BTN_Y`) & LB (`BTN_TL`) = unassigned (no overlap!)
            for &code in &self.pressed_btn_codes {
                match code {
                    BTN_A => bits |= button::TH_BUTTON_SHOOT,
                    BTN_B => bits |= button::TH_BUTTON_BOMB,
                    BTN_TR => bits |= button::TH_BUTTON_FOCUS,
                    BTN_X => bits |= button::TH_BUTTON_SKIP,
                    BTN_START => bits |= button::TH_BUTTON_MENU,
                    BTN_SELECT => {}
                    BTN_DPAD_UP => bits |= button::TH_BUTTON_UP,
                    BTN_DPAD_DOWN => bits |= button::TH_BUTTON_DOWN,
                    BTN_DPAD_LEFT => bits |= button::TH_BUTTON_LEFT,
                    BTN_DPAD_RIGHT => bits |= button::TH_BUTTON_RIGHT,
                    _ => {}
                }
            }
        } else {
            // Generic USB joystick without standard Linux `BTN_A`/`BTN_GAMEPAD`
            // metadata: fall back to `g_ControllerMapping` raw button indices.
            let is_raw_pressed = |btn: i16| -> bool {
                if btn < 0 {
                    return false;
                }
                self.raw_buttons
                    .get(btn as usize)
                    .is_some_and(|&v| v & 0x80 != 0)
            };
            if is_raw_pressed(mapping.shoot_button) {
                bits |= button::TH_BUTTON_SHOOT;
            }
            if is_raw_pressed(mapping.bomb_button) {
                bits |= button::TH_BUTTON_BOMB;
            }
            if is_raw_pressed(mapping.focus_button) {
                bits |= button::TH_BUTTON_FOCUS;
            }
            if is_raw_pressed(mapping.menu_button) {
                bits |= button::TH_BUTTON_MENU;
            }
            if is_raw_pressed(mapping.up_button) {
                bits |= button::TH_BUTTON_UP;
            }
            if is_raw_pressed(mapping.down_button) {
                bits |= button::TH_BUTTON_DOWN;
            }
            if is_raw_pressed(mapping.left_button) {
                bits |= button::TH_BUTTON_LEFT;
            }
            if is_raw_pressed(mapping.right_button) {
                bits |= button::TH_BUTTON_RIGHT;
            }
            if is_raw_pressed(mapping.skip_button) {
                bits |= button::TH_BUTTON_SKIP;
            }
            // Generic raw Start indices (xpad-style 7, SNES-style 9) pause;
            // raw Select (6) is intentionally not treated as Menu/Pause.
            if is_raw_pressed(7) || is_raw_pressed(9) {
                bits |= button::TH_BUTTON_MENU;
            }
        }

        bits
    }
}

#[derive(Default)]
struct GamepadHub {
    devices: HashMap<PathBuf, DeviceState>,
    /// Canonical `/sys/.../device` paths currently owned by a `js*` reader so
    /// the `evdev` fallback does not double-open the same physical gamepad.
    claimed_sysfs_parents: HashMap<PathBuf, PathBuf>,
}

fn hub() -> &'static Mutex<GamepadHub> {
    static HUB: OnceLock<Mutex<GamepadHub>> = OnceLock::new();
    HUB.get_or_init(|| Mutex::new(GamepadHub::default()))
}

fn sysfs_device_dir(node_name: &str) -> PathBuf {
    Path::new("/sys/class/input").join(node_name).join("device")
}

fn is_ignored_sensor_device(sys_dev: &Path) -> bool {
    if let Ok(props_txt) = fs::read_to_string(sys_dev.join("properties")) {
        let props = parse_linux_bitmask(&props_txt);
        if props.contains(&INPUT_PROP_ACCELEROMETER) {
            return true;
        }
    }
    if let Ok(name) = fs::read_to_string(sys_dev.join("name")) {
        let lower = name.to_ascii_lowercase();
        if lower.contains("motion")
            || lower.contains("accelerometer")
            || lower.contains("imu")
            || lower.contains("gyro")
            || lower.contains("touchpad")
            || lower.contains("touchscreen")
            || lower.contains("tablet")
            || lower.contains("mouse")
            || lower.contains("keyboard")
        {
            return true;
        }
    }
    false
}

fn has_js_sibling(sys_dev: &Path) -> bool {
    let Ok(entries) = fs::read_dir(sys_dev) else {
        return false;
    };
    entries.flatten().any(|e| {
        e.file_name()
            .to_str()
            .is_some_and(|n| n.starts_with("js") && n[2..].chars().all(|c| c.is_ascii_digit()))
    })
}

fn try_spawn_joydev_reader(dev_path: PathBuf, node_name: &str) {
    let sys_dev = sysfs_device_dir(node_name);
    if is_ignored_sensor_device(&sys_dev) {
        return;
    }

    let axis_map = fs::read_to_string(sys_dev.join("capabilities/abs"))
        .map(|s| parse_linux_bitmask(&s))
        .unwrap_or_default();
    let (button_map, verified_gamepad) = match fs::read_to_string(sys_dev.join("capabilities/key"))
    {
        Ok(key_txt) => {
            let key_bits = parse_linux_bitmask(&key_txt);
            // If sysfs is readable and reports zero or non-gamepad buttons
            // (e.g. accelerometers/gyros/tablets), ALWAYS reject this device!
            if !is_gamepad_key_caps(&key_bits) {
                return;
            }
            (joydev_button_map_from_key_bits(&key_bits), true)
        }
        Err(_) => (Vec::new(), false),
    };

    let Ok(mut file) = File::open(&dev_path) else {
        return;
    };

    if debug_enabled() {
        let name = fs::read_to_string(sys_dev.join("name"))
            .unwrap_or_else(|_| node_name.to_owned())
            .trim()
            .to_owned();
        eprintln!(
            "[th06-gamepad] opened {} ({name}), abs={:?}, buttons={}",
            dev_path.display(),
            axis_map,
            button_map.len()
        );
    }

    let parent_canon = fs::canonicalize(&sys_dev).ok();
    {
        let Ok(mut guard) = hub().lock() else {
            return;
        };
        if guard.devices.contains_key(&dev_path) {
            return;
        }
        let num_buttons = button_map.len().min(32) as u16;
        let state = DeviceState {
            num_buttons,
            verified_gamepad,
            axis_map,
            button_map,
            ..DeviceState::default()
        };
        guard.devices.insert(dev_path.clone(), state);
        if let Some(parent) = parent_canon.clone() {
            guard.claimed_sysfs_parents.insert(dev_path.clone(), parent);
        }
    }

    let node_label = node_name.to_owned();
    let _ = thread::Builder::new()
        .name(format!("th06-pad-{node_label}"))
        .spawn(move || {
            let mut buf = [0u8; 8];
            while file.read_exact(&mut buf).is_ok() {
                let ev = JsEvent::from_le_bytes(buf);
                if debug_enabled() && !ev.is_init() {
                    eprintln!(
                        "[th06-gamepad] {node_label}: type={} num={} val={}",
                        ev.kind(),
                        ev.number,
                        ev.value
                    );
                }
                if let Ok(mut guard) = hub().lock()
                    && let Some(dev) = guard.devices.get_mut(&dev_path) {
                        dev.apply_js_event(ev);
                    }
            }
            if debug_enabled() {
                eprintln!("[th06-gamepad] disconnected {}", dev_path.display());
            }
            if let Ok(mut guard) = hub().lock() {
                guard.devices.remove(&dev_path);
                guard.claimed_sysfs_parents.remove(&dev_path);
            }
        });
}

fn try_spawn_evdev_reader(dev_path: PathBuf, node_name: &str) {
    let sys_dev = sysfs_device_dir(node_name);
    if is_ignored_sensor_device(&sys_dev) || has_js_sibling(&sys_dev) {
        return;
    }

    let Ok(key_txt) = fs::read_to_string(sys_dev.join("capabilities/key")) else {
        return;
    };
    let key_bits = parse_linux_bitmask(&key_txt);
    if !is_gamepad_key_caps(&key_bits) {
        return;
    }

    let parent_canon = fs::canonicalize(&sys_dev).ok();
    {
        let Ok(guard) = hub().lock() else {
            return;
        };
        if guard.devices.contains_key(&dev_path) {
            return;
        }
        if let Some(ref parent) = parent_canon
            && guard.claimed_sysfs_parents.values().any(|p| p == parent) {
                return;
            }
    }

    let Ok(mut file) = File::open(&dev_path) else {
        return;
    };

    if debug_enabled() {
        let name = fs::read_to_string(sys_dev.join("name"))
            .unwrap_or_else(|_| node_name.to_owned())
            .trim()
            .to_owned();
        eprintln!(
            "[th06-gamepad] opened evdev {} ({name})",
            dev_path.display()
        );
    }

    let button_codes = joydev_button_map_from_key_bits(&key_bits);
    let mut evdev_button_indices = HashMap::new();
    for (idx, code) in button_codes.iter().copied().enumerate().take(32) {
        evdev_button_indices.insert(code, idx);
    }

    {
        let Ok(mut guard) = hub().lock() else {
            return;
        };
        if guard.devices.contains_key(&dev_path) {
            return;
        }
        let state = DeviceState {
            num_buttons: button_codes.len().min(32) as u16,
            verified_gamepad: true,
            evdev_button_indices,
            ..DeviceState::default()
        };
        guard.devices.insert(dev_path.clone(), state);
        if let Some(parent) = parent_canon {
            guard.claimed_sysfs_parents.insert(dev_path.clone(), parent);
        }
    }

    let node_label = node_name.to_owned();
    let _ = thread::Builder::new()
        .name(format!("th06-ev-{node_label}"))
        .spawn(move || {
            let mut buf = [0u8; EvdevEvent::BYTE_SIZE];
            while file.read_exact(&mut buf).is_ok() {
                if let Some(ev) = EvdevEvent::from_le_bytes(&buf) {
                    if debug_enabled() && (ev.event_type == EV_KEY || ev.event_type == EV_ABS) {
                        eprintln!(
                            "[th06-gamepad] evdev {node_label}: type={} code={:#x} val={}",
                            ev.event_type, ev.code, ev.value
                        );
                    }
                    if let Ok(mut guard) = hub().lock()
                        && let Some(dev) = guard.devices.get_mut(&dev_path) {
                            dev.apply_evdev_event(ev);
                        }
                }
            }
            if debug_enabled() {
                eprintln!("[th06-gamepad] disconnected evdev {}", dev_path.display());
            }
            if let Ok(mut guard) = hub().lock() {
                guard.devices.remove(&dev_path);
                guard.claimed_sysfs_parents.remove(&dev_path);
            }
        });
}

fn scan_input_devices() {
    let Ok(entries) = fs::read_dir("/dev/input") else {
        return;
    };
    let mut js_nodes = Vec::new();
    let mut event_nodes = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if let Some(suffix) = name_str.strip_prefix("js") {
            if !suffix.is_empty() && suffix.chars().all(|c| c.is_ascii_digit()) {
                js_nodes.push((entry.path(), name_str.to_owned()));
            }
        } else if let Some(suffix) = name_str.strip_prefix("event")
            && !suffix.is_empty() && suffix.chars().all(|c| c.is_ascii_digit()) {
                event_nodes.push((entry.path(), name_str.to_owned()));
            }
    }
    js_nodes.sort();
    event_nodes.sort();

    let existing: HashSet<PathBuf> = hub()
        .lock()
        .map(|g| g.devices.keys().cloned().collect())
        .unwrap_or_default();

    for (path, name) in js_nodes {
        if !existing.contains(&path) {
            try_spawn_joydev_reader(path, &name);
        }
    }
    for (path, name) in event_nodes {
        if !existing.contains(&path) {
            try_spawn_evdev_reader(path, &name);
        }
    }
}

/// Ensures the background hotplug scanner thread is running (once per process).
pub fn ensure_monitor_started() {
    if cfg!(test) {
        return;
    }
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        if std::env::var_os("TH06_NO_GAMEPAD").is_some() {
            return;
        }
        // Perform an immediate scan so controllers already plugged in at launch
        // are ready on frame 0 without waiting for the first sleep interval.
        scan_input_devices();
        let _ = thread::Builder::new()
            .name("th06-gamepad-hotplug".to_owned())
            .spawn(|| loop {
                thread::sleep(Duration::from_millis(250));
                scan_input_devices();
            });
    });
}

/// Number of verified gamepads currently opened by the hotplug monitor.
#[must_use]
pub fn connected_gamepad_count() -> usize {
    ensure_monitor_started();
    hub().lock().map_or(0, |guard| guard.devices.len())
}

/// Polls all connected Linux gamepads and returns the combined `TH_BUTTON_*`
/// bitmask using `mapping` and the configured axis deadzones.
#[must_use]
pub fn poll_input_bits(mapping: ControllerMapping, pad_x: i16, pad_y: i16) -> u16 {
    ensure_monitor_started();
    let Ok(guard) = hub().lock() else {
        return 0;
    };
    let mut bits = 0u16;
    for dev in guard.devices.values() {
        bits |= dev.to_input_bits(mapping, pad_x, pad_y);
    }
    bits
}

/// Returns the combined 32-button state array (`0x80` when pressed) across all
/// connected gamepads, matching `Controller::GetControllerState`.
#[must_use]
pub fn poll_raw_button_state() -> [u8; 32] {
    ensure_monitor_started();
    let mut out = [0u8; 32];
    let Ok(guard) = hub().lock() else {
        return out;
    };
    for dev in guard.devices.values() {
        if !dev.verified_gamepad {
            continue;
        }
        for (dst, &src) in out.iter_mut().zip(dev.raw_buttons.iter()) {
            *dst |= src;
        }
    }
    out
}

/// Returns the highest button count among connected gamepads (`0` if none),
/// matching `Controller::GetJoystickCaps`.
#[must_use]
pub fn joystick_caps() -> u16 {
    ensure_monitor_started();
    let Ok(guard) = hub().lock() else {
        return 0;
    };
    guard
        .devices
        .values()
        .filter(|d| d.verified_gamepad)
        .map(|d| d.num_buttons)
        .max()
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BTN_Y: u16 = 0x134;
    const BTN_TL: u16 = 0x136;

    fn xbox_button_map() -> Vec<u16> {
        // Exact Linux xpad order: 0=A, 1=B, 2=X, 3=Y, 4=LB, 5=RB, 6=Select, 7=Start
        vec![BTN_A, BTN_B, BTN_X, BTN_Y, BTN_TL, BTN_TR, BTN_SELECT, BTN_START]
    }

    #[test]
    fn parses_linux_sysfs_bitmask_words_msb_to_lsb() {
        let bits = parse_linux_bitmask("3003f");
        assert_eq!(bits, vec![0, 1, 2, 3, 4, 5, 16, 17]);

        let multi = parse_linux_bitmask("1 1");
        assert_eq!(multi, vec![0, usize::BITS as u16]);
    }

    #[test]
    fn rejects_zero_button_motion_sensors_and_tablets() {
        assert!(!is_gamepad_key_caps(&parse_linux_bitmask("0")));
        assert!(!is_gamepad_key_caps(&parse_linux_bitmask("1f0000 0 0 0 0")));
        assert!(is_gamepad_key_caps(&[BTN_A, BTN_B, BTN_START]));
    }

    #[test]
    fn js_event_init_does_not_stick_up_or_buttons() {
        let mut dev = DeviceState {
            verified_gamepad: true,
            axis_map: vec![ABS_X, ABS_Y, 2, 3, 4, 5, ABS_HAT0X, ABS_HAT0Y],
            button_map: xbox_button_map(),
            ..DeviceState::default()
        };
        dev.apply_js_event(JsEvent {
            time: 0,
            value: -32767,
            event_type: JS_EVENT_AXIS | JS_EVENT_INIT,
            number: 1,
        });
        dev.apply_js_event(JsEvent {
            time: 0,
            value: -32767,
            event_type: JS_EVENT_AXIS | JS_EVENT_INIT,
            number: 7,
        });
        dev.apply_js_event(JsEvent {
            time: 0,
            value: 1,
            event_type: JS_EVENT_BUTTON | JS_EVENT_INIT,
            number: 0,
        });
        assert_eq!(dev.to_input_bits(default_xbox_mapping(), 600, 600), 0);
    }

    #[test]
    fn xbox_remaster_layout_has_no_shoot_focus_overlap() {
        let mut dev = DeviceState {
            verified_gamepad: true,
            axis_map: vec![ABS_X, ABS_Y, ABS_HAT0X, ABS_HAT0Y],
            button_map: xbox_button_map(),
            ..DeviceState::default()
        };
        // Even if an old cfg.cfg had focus_button == 0, A must ONLY shoot!
        let old_cfg = ControllerMapping {
            shoot_button: 0,
            bomb_button: 1,
            focus_button: 0,
            menu_button: INVALID_BUTTON,
            up_button: INVALID_BUTTON,
            down_button: INVALID_BUTTON,
            left_button: INVALID_BUTTON,
            right_button: INVALID_BUTTON,
            skip_button: INVALID_BUTTON,
        };

        // A (0) -> Shoot ONLY (not Focus!)
        dev.apply_js_event(JsEvent {
            time: 10,
            value: 1,
            event_type: JS_EVENT_BUTTON,
            number: 0,
        });
        assert_eq!(dev.to_input_bits(old_cfg, 600, 600), button::TH_BUTTON_SHOOT);
        dev.apply_js_event(JsEvent {
            time: 11,
            value: 0,
            event_type: JS_EVENT_BUTTON,
            number: 0,
        });

        // B (1) -> Bomb ONLY
        dev.apply_js_event(JsEvent {
            time: 12,
            value: 1,
            event_type: JS_EVENT_BUTTON,
            number: 1,
        });
        assert_eq!(dev.to_input_bits(old_cfg, 600, 600), button::TH_BUTTON_BOMB);
        dev.apply_js_event(JsEvent {
            time: 13,
            value: 0,
            event_type: JS_EVENT_BUTTON,
            number: 1,
        });

        // X (2) -> Skip ONLY
        dev.apply_js_event(JsEvent {
            time: 14,
            value: 1,
            event_type: JS_EVENT_BUTTON,
            number: 2,
        });
        assert_eq!(dev.to_input_bits(old_cfg, 600, 600), button::TH_BUTTON_SKIP);
        dev.apply_js_event(JsEvent {
            time: 15,
            value: 0,
            event_type: JS_EVENT_BUTTON,
            number: 2,
        });

        // Y (3) -> Unassigned (0)
        dev.apply_js_event(JsEvent {
            time: 16,
            value: 1,
            event_type: JS_EVENT_BUTTON,
            number: 3,
        });
        assert_eq!(dev.to_input_bits(old_cfg, 600, 600), 0);
        dev.apply_js_event(JsEvent {
            time: 17,
            value: 0,
            event_type: JS_EVENT_BUTTON,
            number: 3,
        });

        // RB (5) -> Focus ONLY
        dev.apply_js_event(JsEvent {
            time: 18,
            value: 1,
            event_type: JS_EVENT_BUTTON,
            number: 5,
        });
        assert_eq!(dev.to_input_bits(old_cfg, 600, 600), button::TH_BUTTON_FOCUS);
        dev.apply_js_event(JsEvent {
            time: 19,
            value: 0,
            event_type: JS_EVENT_BUTTON,
            number: 5,
        });

        // Start (7) -> Pause / Menu ONLY
        dev.apply_js_event(JsEvent {
            time: 20,
            value: 1,
            event_type: JS_EVENT_BUTTON,
            number: 7,
        });
        assert_eq!(dev.to_input_bits(old_cfg, 600, 600), button::TH_BUTTON_MENU);
        dev.apply_js_event(JsEvent {
            time: 21,
            value: 0,
            event_type: JS_EVENT_BUTTON,
            number: 7,
        });

        // Select / Back (6) must not trigger Pause/Menu.
        dev.apply_js_event(JsEvent {
            time: 22,
            value: 1,
            event_type: JS_EVENT_BUTTON,
            number: 6,
        });
        assert_eq!(dev.to_input_bits(old_cfg, 600, 600), 0);

        // Raw fallback mapping: Select (6) stays unassigned, Start (7/9) pauses.
        let mut raw = DeviceState {
            verified_gamepad: true,
            ..DeviceState::default()
        };
        raw.raw_buttons[6] = 0x80;
        assert_eq!(raw.to_input_bits(old_cfg, 600, 600), 0);
        raw.raw_buttons[6] = 0;
        raw.raw_buttons[7] = 0x80;
        assert_eq!(
            raw.to_input_bits(old_cfg, 600, 600),
            button::TH_BUTTON_MENU
        );
        raw.raw_buttons[7] = 0;
        raw.raw_buttons[9] = 0x80;
        assert_eq!(
            raw.to_input_bits(old_cfg, 600, 600),
            button::TH_BUTTON_MENU
        );
    }

    #[test]
    fn legacy_placeholder_mapping_is_sanitized() {
        let legacy = ControllerMapping {
            shoot_button: 0,
            bomb_button: 1,
            focus_button: 2,
            menu_button: 3,
            up_button: 4,
            down_button: 5,
            left_button: 6,
            right_button: 7,
            skip_button: 8,
        };
        assert_eq!(sanitize_mapping(legacy).focus_button, 5);
        assert_eq!(sanitize_mapping(legacy).skip_button, 2);
        assert_eq!(sanitize_mapping(legacy).up_button, INVALID_BUTTON);
    }

    #[test]
    fn evdev_signed_stick_drifting_near_128_to_zero_does_not_stick_up() {
        let mut dev = DeviceState {
            verified_gamepad: true,
            ..DeviceState::default()
        };
        let map = default_xbox_mapping();

        dev.apply_evdev_event(EvdevEvent {
            event_type: EV_ABS,
            code: ABS_Y,
            value: 125,
        });
        dev.apply_evdev_event(EvdevEvent {
            event_type: EV_ABS,
            code: ABS_Y,
            value: 0,
        });
        assert_eq!(dev.to_input_bits(map, 600, 600) & button::TH_BUTTON_UP, 0);
    }

    #[test]
    fn evdev_fallback_normalizes_dualsense_and_xbox_axes() {
        let mut dev = DeviceState {
            verified_gamepad: true,
            evdev_button_indices: HashMap::from([(BTN_A, 0), (BTN_B, 1), (BTN_TR, 5)]),
            ..DeviceState::default()
        };
        let map = default_xbox_mapping();

        dev.apply_evdev_event(EvdevEvent {
            event_type: EV_ABS,
            code: ABS_X,
            value: 128,
        });
        assert_eq!(dev.to_input_bits(map, 600, 600), 0);

        dev.apply_evdev_event(EvdevEvent {
            event_type: EV_ABS,
            code: ABS_X,
            value: 255,
        });
        assert_ne!(dev.to_input_bits(map, 600, 600) & button::TH_BUTTON_RIGHT, 0);

        dev.apply_evdev_event(EvdevEvent {
            event_type: EV_KEY,
            code: BTN_B,
            value: 1,
        });
        assert_ne!(dev.to_input_bits(map, 600, 600) & button::TH_BUTTON_BOMB, 0);
    }

    #[test]
    fn radial_8way_stick_detects_all_diagonals_without_deadzone_gap() {
        // Inside radial deadzone (~0.28) stays neutral (drift-free).
        assert_eq!(stick_direction_bits(0, 0, 600, 600), 0);
        assert_eq!(stick_direction_bits(5_000, 5_000, 600, 600), 0);

        // At 40% radial deflection (~13107), both cardinals and diagonals
        // respond identically (the old square 54.5% threshold returned 0 here).
        let r = 0.40_f32 * 32_767.0;
        let cases = [
            (0.0_f32, button::TH_BUTTON_RIGHT),
            (45.0, button::TH_BUTTON_DOWN_RIGHT),
            (90.0, button::TH_BUTTON_DOWN),
            (135.0, button::TH_BUTTON_DOWN_LEFT),
            (180.0, button::TH_BUTTON_LEFT),
            (-135.0, button::TH_BUTTON_UP_LEFT),
            (-90.0, button::TH_BUTTON_UP),
            (-45.0, button::TH_BUTTON_UP_RIGHT),
            // Off-center diagonals (30 deg and 60 deg) remain cleanly diagonal.
            (30.0, button::TH_BUTTON_DOWN_RIGHT),
            (60.0, button::TH_BUTTON_DOWN_RIGHT),
            (-30.0, button::TH_BUTTON_UP_RIGHT),
            (-60.0, button::TH_BUTTON_UP_RIGHT),
            (120.0, button::TH_BUTTON_DOWN_LEFT),
            (150.0, button::TH_BUTTON_DOWN_LEFT),
            (-120.0, button::TH_BUTTON_UP_LEFT),
            (-150.0, button::TH_BUTTON_UP_LEFT),
        ];
        for (deg, expected) in cases {
            let rad = deg.to_radians();
            let x = (rad.cos() * r).round() as i32;
            let y = (rad.sin() * r).round() as i32;
            assert_eq!(
                stick_direction_bits(x, y, 600, 600),
                expected,
                "angle {deg} deg"
            );
        }
    }
}

}
pub mod main_loop {
//! `main.cpp` — `WinMain`, `GameWindow`, D3D 8 init/present and the window
//! procedure.
//!
//! Win32 and DirectX calls are routed through the documented no-ops in
//! [`super::shims`]; the frame limiter, message pump, device-recovery path and
//! state transitions keep the original control flow.

use std::ffi::c_void;

use crate::common::{d3dx_matrix_look_at_lh, d3dx_matrix_perspective_fov_lh};
use crate::common::{
    BOOL, FALSE, HINSTANCE, HWND, LPARAM, LRESULT, MSG, PM_REMOVE, SPIF_SENDCHANGE,
    SPI_GETLOWPOWERACTIVE, SPI_GETPOWEROFFACTIVE, SPI_GETSCREENSAVEACTIVE, SPI_SETLOWPOWERACTIVE,
    SPI_SETPOWEROFFACTIVE, SPI_SETSCREENSAVEACTIVE, TRUE, WPARAM,
};
use crate::core::{func_chain, COLOR_NONE, GAME_ERROR_CONTEXT, ZUN_PI};

use super::shims::{self, D3dDeviceShim, CONFIG_FILE};

/// Resolves the config file using the Linux `cfg.cfg` alias, preferring an
/// existing `東方紅魔郷.cfg` or `cfg.cfg`, and defaults to `cfg.cfg` on first
/// run so it matches the installer and README.
fn resolved_config_path() -> String {
    crate::assets::resolve_path_or_default(CONFIG_FILE)
        .to_string_lossy()
        .into_owned()
}
use super::supervisor::{
    supervisor_register_chain, with_supervisor, GAME_WINDOW_HEIGHT, GAME_WINDOW_WIDTH,
};

/// Human-readable name for the configured BGM playback mode.
#[must_use]
const fn music_mode_label(mode: u8) -> &'static str {
    match mode {
        0 => "OFF",
        1 => "WAV",
        2 => "MIDI",
        _ => "UNKNOWN",
    }
}

/// File written once when the startup report contains a `[FAIL]` line.
pub const STARTUP_FAILURE_LOG_FILE: &str = "startup-failure.log";
const STARTUP_FAILURE_LOG_MAX_BYTES: usize = 8 * 1024;
const STARTUP_AUDIO_LOG_LINES: usize = 32;

fn format_startup_env_pair(name: &str, value: Option<&str>) -> String {
    match value {
        Some("") => format!("{name}=<empty>"),
        Some(value) => format!("{name}={value}"),
        None => format!("{name}=<unset>"),
    }
}

fn startup_env_value(name: &str) -> String {
    let value = std::env::var(name).ok();
    format_startup_env_pair(name, value.as_deref())
}

fn truncate_startup_log(mut text: String, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text;
    }
    const SUFFIX: &str = "\n... (truncated)\n";
    let limit = max_bytes.saturating_sub(SUFFIX.len());
    let mut cut = limit.min(text.len());
    while cut > 0 && !text.is_char_boundary(cut) {
        cut -= 1;
    }
    text.truncate(cut);
    text.push_str(SUFFIX);
    text
}

fn unix_timestamp_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}

#[cfg(feature = "platform")]
struct StartupDiagnostics {
    report_lines: Vec<String>,
    failures: Vec<String>,
    video_adapter: Option<&'static str>,
    video_error: Option<&'static str>,
    audio_status: Result<String, String>,
    bgm_tracks: usize,
    sfx_clips: usize,
    archives: Vec<(&'static str, bool)>,
    gamepads: Option<usize>,
    config_from_file: bool,
    config_path: String,
    music_mode: u8,
    play_sounds: u8,
    life_count: u8,
    bomb_count: u8,
}

#[cfg(feature = "platform")]
fn format_startup_failure_log(diag: &StartupDiagnostics) -> String {
    use std::fmt::Write as _;

    let mut out = String::new();
    let _ = writeln!(out, "th06 startup failure diagnostics");
    let _ = writeln!(out, "version: {}", crate::version::label());
    let _ = writeln!(out, "title: {}", crate::GAME_TITLE);
    let _ = writeln!(
        out,
        "target: {} {}",
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    let _ = writeln!(out, "timestamp_unix: {}", unix_timestamp_secs());
    let cwd = std::env::current_dir().map_or_else(
        |_| "<unknown>".to_owned(),
        |dir| dir.display().to_string(),
    );
    let _ = writeln!(out, "working_directory: {cwd}");
    let _ = writeln!(out);

    let _ = writeln!(out, "startup report:");
    for line in &diag.report_lines {
        let _ = writeln!(out, "  {line}");
    }
    let failed = if diag.failures.is_empty() {
        "none".to_owned()
    } else {
        diag.failures.join(", ")
    };
    let _ = writeln!(out, "failed_checks: {failed}");
    let _ = writeln!(out);

    let _ = writeln!(out, "video:");
    let _ = writeln!(out, "  backend: {}", crate::platform::VIDEO_BACKEND_NAME);
    let _ = writeln!(
        out,
        "  adapter: {}",
        diag.video_adapter.unwrap_or("<none>")
    );
    let _ = writeln!(
        out,
        "  init_error: {}",
        diag.video_error.unwrap_or("<none>")
    );
    let _ = writeln!(out, "audio:");
    match &diag.audio_status {
        Ok(description) => {
            let _ = writeln!(out, "  status: OK");
            let _ = writeln!(out, "  backend: {description}");
        }
        Err(error) => {
            let _ = writeln!(out, "  status: FAIL");
            let _ = writeln!(out, "  error: {error}");
        }
    }
    let _ = writeln!(out, "  bgm_tracks_available: {}", diag.bgm_tracks);
    let _ = writeln!(out, "  sfx_clips_loaded: {}", diag.sfx_clips);
    let _ = writeln!(out, "assets:");
    for (slot, loaded) in &diag.archives {
        let _ = writeln!(
            out,
            "  {slot}.DAT: {}",
            if *loaded { "OK" } else { "MISSING/FAILED" }
        );
    }
    let _ = writeln!(out, "input:");
    match diag.gamepads {
        Some(count) => {
            let _ = writeln!(out, "  gamepads_detected: {count}");
        }
        None => {
            let _ = writeln!(out, "  gamepads: disabled by TH06_NO_GAMEPAD");
        }
    }
    let _ = writeln!(out, "config:");
    let _ = writeln!(
        out,
        "  source: {}",
        if diag.config_from_file {
            CONFIG_FILE
        } else {
            "defaults"
        }
    );
    let _ = writeln!(out, "  resolved_path: {}", diag.config_path);
    let _ = writeln!(
        out,
        "  music_mode: {} ({})",
        music_mode_label(diag.music_mode),
        diag.music_mode
    );
    let _ = writeln!(
        out,
        "  sfx: {}",
        if diag.play_sounds != 0 { "ON" } else { "OFF" }
    );
    let _ = writeln!(out, "  lives: {}", diag.life_count);
    let _ = writeln!(out, "  bombs: {}", diag.bomb_count);
    let _ = writeln!(out, "environment:");
    for name in [
        "XDG_RUNTIME_DIR",
        "WAYLAND_DISPLAY",
        "PULSE_SERVER",
        "PULSE_RUNTIME_PATH",
        "PULSE_COOKIE",
        "XDG_CONFIG_HOME",
        "HOME",
        "XDG_DATA_HOME",
        "TH06_ASSETS_DIR",
        "TH06_HEADLESS",
        "TH06_FAST_FRAMES",
        "TH06_NO_AUDIO",
        "TH06_AUDIO_DEBUG",
        "TH06_NO_GAMEPAD",
        "TH06_DEBUG_GAMEPAD",
        "TH06_AUDIO_CAPTURE",
        "TH06_AUDIO_CAPTURE_FRAMES",
        "TH06_AUDIO_MUTE_BGM",
        "TH06_AUDIO_EVENTS",
        "TH06_BACKEND",
    ] {
        let _ = writeln!(out, "  {}", startup_env_value(name));
    }

    let mut audio_lines: Vec<String> = crate::dsutil::output::recent_audio_debug()
        .into_iter()
        .filter(|line| {
            !(line.starts_with("store_sfx_wav(") && line.contains("): loaded frames="))
        })
        .collect();
    if audio_lines.len() > STARTUP_AUDIO_LOG_LINES {
        audio_lines = audio_lines.split_off(audio_lines.len() - STARTUP_AUDIO_LOG_LINES);
    }
    let _ = writeln!(out, "recent audio log:");
    if audio_lines.is_empty() {
        let _ = writeln!(out, "  <none>");
    } else {
        for line in audio_lines {
            let _ = writeln!(out, "  {line}");
        }
    }
    truncate_startup_log(out, STARTUP_FAILURE_LOG_MAX_BYTES)
}

#[cfg(feature = "platform")]
fn write_startup_failure_log(contents: &str) -> Result<std::path::PathBuf, String> {
    let path = match std::env::current_dir() {
        Ok(dir) => dir.join(STARTUP_FAILURE_LOG_FILE),
        Err(_) => std::path::PathBuf::from(STARTUP_FAILURE_LOG_FILE),
    };
    std::fs::write(&path, contents).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(path)
}

/// Prints the seven-line startup subsystem summary before the title screen.
/// When any subsystem reports `[FAIL]`, writes one compact diagnostics file and
/// prints its location below the summary.
#[cfg(feature = "platform")]
fn print_startup_status() {
    use std::io::Write as _;

    let (music_mode, play_sounds, life_count, bomb_count) = with_supervisor(|s| {
        (
            s.cfg.music_mode,
            s.cfg.play_sounds,
            s.cfg.life_count,
            s.cfg.bomb_count,
        )
    });
    let audio = crate::dsutil::output::audio_status();
    let tracks = crate::assets::available_bgm_track_count();
    let sfx = crate::dsutil::output::sfx_clip_count();
    let archives: Vec<(&str, bool)> = crate::assets::with_assets(|assets| {
        crate::assets::ARCHIVE_SLOTS
            .iter()
            .map(|slot| (*slot, assets.has_loaded_archive(slot)))
            .collect()
    });
    let archives_ok = archives.iter().all(|(_, loaded)| *loaded);
    let config_from_file = super::supervisor::config_loaded_from_file();
    let mut failures = Vec::new();
    let mut report_lines = Vec::with_capacity(7);

    report_lines.push(format!(
        "{} — {} (v1.02h)",
        crate::version::label(),
        crate::GAME_TITLE
    ));
    let video_adapter = crate::platform::video_adapter_info();
    let video_error = crate::platform::video_init_error();
    if let Some(adapter) = video_adapter {
        report_lines.push(format!(
            "[ OK ] Video: {} — {adapter}",
            crate::platform::VIDEO_BACKEND_NAME
        ));
    } else {
        let reason = video_error.unwrap_or("backend not initialized");
        report_lines.push(format!(
            "[FAIL] Video: {} — {reason}",
            crate::platform::VIDEO_BACKEND_NAME
        ));
        failures.push("Video".to_owned());
    }
    match &audio {
        Ok(description) if tracks > 0 && sfx > 0 => {
            report_lines.push(format!("[ OK ] Audio: {description}"));
        }
        Ok(description) => {
            report_lines.push(format!(
                "[FAIL] Audio: {description} — {tracks} BGM tracks, {sfx} SFX loaded"
            ));
            failures.push("Audio".to_owned());
        }
        Err(err) if err.contains("TH06_NO_AUDIO") => {
            report_lines.push(format!("[SKIP] Audio: {err}"));
        }
        Err(err) => {
            report_lines.push(format!("[FAIL] Audio: {err}"));
            failures.push("Audio".to_owned());
        }
    }
    let gamepads = if std::env::var_os("TH06_NO_GAMEPAD").is_some() {
        report_lines.push(
            "[ OK ] Input: Wayland keyboard/mouse — gamepad disabled by TH06_NO_GAMEPAD"
                .to_owned(),
        );
        None
    } else {
        let count = crate::system::controller::connected_gamepad_count();
        report_lines.push(format!(
            "[ OK ] Input: Wayland keyboard/mouse + gamepad hotplug — {count} gamepad(s) detected"
        ));
        Some(count)
    };
    let archive_list = archives
        .iter()
        .map(|(slot, loaded)| {
            format!("{slot}.DAT {}", if *loaded { "OK" } else { "MISSING" })
        })
        .collect::<Vec<_>>()
        .join(", ");
    report_lines.push(format!(
        "{} Assets: {archive_list} — {tracks} BGM tracks, {sfx} SFX loaded",
        if archives_ok { "[ OK ]" } else { "[FAIL]" }
    ));
    if !archives_ok {
        failures.push("Assets".to_owned());
    }
    let config_ok = music_mode != 0 || play_sounds != 0;
    report_lines.push(format!(
        "{} Config: {} — music={}, SFX={}, lives={}",
        if config_ok { "[ OK ]" } else { "[WARN]" },
        if config_from_file {
            CONFIG_FILE
        } else {
            "defaults"
        },
        music_mode_label(music_mode),
        if play_sounds != 0 { "ON" } else { "OFF" },
        life_count
    ));
    report_lines.push("[ OK ] Startup complete — opening title screen".to_owned());

    for line in &report_lines {
        println!("{line}");
    }
    if !failures.is_empty() {
        let diag = StartupDiagnostics {
            report_lines: report_lines.clone(),
            failures,
            video_adapter,
            video_error,
            audio_status: audio,
            bgm_tracks: tracks,
            sfx_clips: sfx,
            archives: archives
                .iter()
                .map(|(slot, loaded)| (*slot, *loaded))
                .collect(),
            gamepads,
            config_from_file,
            config_path: resolved_config_path(),
            music_mode,
            play_sounds,
            life_count,
            bomb_count,
        };
        let contents = format_startup_failure_log(&diag);
        match write_startup_failure_log(&contents) {
            Ok(path) => println!("[INFO] Startup diagnostics saved to: {}", path.display()),
            Err(error) => println!("[WARN] Could not save startup diagnostics: {error}"),
        }
    }
    let _ = std::io::stdout().flush();
}

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenderResult {
    KeepRunning = 0,
    ExitSuccess = 1,
    ExitError = 2,
}

pub const FRAME_TIME: f64 = 1000.0 / 60.0;

// Win32 message/constants used by the original window procedure and setup.
pub const WM_CLOSE: UINT = 0x0010;
pub const WM_ACTIVATEAPP: UINT = 0x001c;
pub const WM_SETCURSOR: UINT = 0x0020;
pub const MM_MOM_DONE: UINT = 0x03bc;
pub const IDC_ARROW: usize = 32512;
pub const WHITE_BRUSH: i32 = 0;
pub const WS_OVERLAPPEDWINDOW: DWORD = 0x00cf_0000;
pub const WS_VISIBLE: DWORD = 0x1000_0000;
pub const WS_MINIMIZEBOX: DWORD = 0x0002_0000;
pub const WS_SYSMENU: DWORD = 0x0008_0000;
pub const CW_USEDEFAULT: i32 = i32::MIN;
pub const SM_CXFIXEDFRAME: i32 = 7;
pub const SM_CYFIXEDFRAME: i32 = 8;
pub const SM_CYCAPTION: i32 = 4;

use crate::common::{DWORD, UINT};

/// `struct GameWindow`, 0x20 bytes on the original 32-bit build.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct GameWindow {
    pub window: HWND,
    pub is_app_closing: BOOL,
    pub is_app_active: BOOL,
    pub show_cursor: BOOL,
    pub cur_frame_ticks: u8,
    pub alignment_padding: [u8; 3],
    pub screen_save_active: BOOL,
    pub low_power_active: BOOL,
    pub power_off_active: BOOL,
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<GameWindow>() == 0x20);

impl GameWindow {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            window: std::ptr::null_mut(),
            is_app_closing: FALSE,
            is_app_active: FALSE,
            show_cursor: FALSE,
            cur_frame_ticks: 0,
            alignment_padding: [0; 3],
            screen_save_active: FALSE,
            low_power_active: FALSE,
            power_off_active: FALSE,
        }
    }
}

impl Default for GameWindow {
    fn default() -> Self {
        Self::new()
    }
}

thread_local! {
    static G_GAME_WINDOW: std::cell::RefCell<GameWindow> =
        const { std::cell::RefCell::new(GameWindow::new()) };
}

/// Applies `f` to the global `g_GameWindow`.
pub fn with_game_window<R>(f: impl FnOnce(&mut GameWindow) -> R) -> R {
    G_GAME_WINDOW.with(|cell| f(&mut cell.borrow_mut()))
}

thread_local! {
    static TICK_COUNT_TO_EFFECTIVE_FRAMERATE: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
    static LAST_FRAME_TIME: std::cell::Cell<Option<f64>> = const { std::cell::Cell::new(None) };
}

fn last_frame_time() -> f64 {
    LAST_FRAME_TIME.with(|c| {
        if let Some(value) = c.get() {
            value
        } else {
            // Default C++ build: `static f64 g_LastFrameTime = timeGetTime()`.
            let now = shims::time_get_time() as f64;
            c.set(Some(now));
            now
        }
    })
}
fn set_last_frame_time(value: f64) {
    LAST_FRAME_TIME.with(|c| c.set(Some(value)));
}
fn tick_count() -> i32 {
    TICK_COUNT_TO_EFFECTIVE_FRAMERATE.with(|c| c.get())
}
fn increment_tick_count() {
    TICK_COUNT_TO_EFFECTIVE_FRAMERATE.with(|c| c.set(c.get().wrapping_add(1)));
}
fn reset_tick_count() {
    TICK_COUNT_TO_EFFECTIVE_FRAMERATE.with(|c| c.set(0));
}

/// Pure form of the `curtime`/`delta` frame-limiter setup.
#[must_use]
pub fn frame_delta(last_time: f64, cur_time: f64) -> (f64, f64) {
    let adjusted = if cur_time < last_time {
        cur_time
    } else {
        last_time
    };
    (adjusted, (cur_time - adjusted).abs())
}

/// Pure form of the `FRAME_TIME` subtraction loop (`g_LastFrameTime` update).
#[must_use]
pub fn advance_frame_time(mut last_time: f64, mut delta: f64) -> (f64, f64) {
    while delta >= FRAME_TIME {
        last_time += FRAME_TIME;
        delta -= FRAME_TIME;
    }
    (last_time, delta)
}

/// Remaining wall-clock time until the next 60 Hz frame deadline.
#[must_use]
pub fn remaining_frame_sleep_ms(delta_ms: f64) -> f64 {
    (FRAME_TIME - delta_ms).clamp(0.0, 1000.0)
}

/// Pure form of the effective-game-speed heuristic at `end_frame_skip`.
#[must_use]
pub fn effective_game_speed(delta_ms: f64, frameskip_config: u8) -> f32 {
    let mut delta = (delta_ms * 60.0) / 2.0 / 1000.0;
    delta /= f64::from(frameskip_config) + 1.0;
    if delta >= 0.865 {
        1.0
    } else if delta >= 0.6 {
        0.8
    } else {
        0.5
    }
}

/// `CheckForRunningGameInstance`: `CreateMutex` is backed by a process-wide
/// abstract Unix socket on Linux, so a second instance sees
/// `ERROR_ALREADY_EXISTS`.
pub fn check_for_running_game_instance() -> crate::core::ZunResult {
    let name = shims::to_c_string("Touhou Koumakyou App").unwrap_or_default();
    let mutex = shims::create_mutex(std::ptr::null(), TRUE, name.as_ptr());
    if mutex.is_null() {
        return crate::core::ZunResult::ZunError;
    }
    if shims::get_last_error() == ERROR_ALREADY_EXISTS {
        GAME_ERROR_CONTEXT.with(|ctx| ctx.borrow_mut().fatal(shims::ERR_ALREADY_RUNNING));
        return crate::core::ZunResult::ZunError;
    }
    crate::core::ZunResult::ZunSuccess
}

const ERROR_ALREADY_EXISTS: DWORD = 183;

/// `CheckDirectXVersion` — compiled out of 1.02h (`BUILT_BEFORE(102g)`).
#[allow(dead_code)]
pub fn check_directx_version() -> bool {
    // TODO(port): `GetDXVersion` shim; always succeeds for this build.
    false
}

/// `GameWindow_Present`.
pub fn game_window_present() {
    let present_failed = with_supervisor(|s| {
        s.d3d_device
            .as_deref_mut()
            .is_some_and(|dev| crate::common::failed(dev.present()))
    });
    if present_failed {
        shims::anm_manager(|anm| anm.release_current_surfaces());
        with_supervisor(|s| {
            let params = s.present_parameters;
            if let Some(dev) = s.d3d_device.as_deref_mut() {
                let _ = dev.reset(&params);
            }
        });
        game_window_init_d3d_device();
        with_supervisor(|s| s.force_redraw_frames = 2);
    }
    shims::anm_manager(|anm| anm.back_buffer_effects());
    with_supervisor(|s| {
        if s.force_redraw_frames != 0 {
            s.force_redraw_frames -= 1;
        }
    });
}

/// The `end_frame_skip:` block of `GameWindow::Render`.
fn finish_frame() {
    game_window_present();
    let speed = with_supervisor(|s| {
        if s.framerate_multiplier == 0.0 {
            None
        } else {
            Some(s.framerate_multiplier)
        }
    });
    match speed {
        None => {
            if tick_count() >= 2 {
                shims::time_begin_period(1);
                let cur_time = shims::time_get_time();
                with_supervisor(|s| {
                    let last = (s.last_frame_time as u32).min(cur_time);
                    let delta = (cur_time - last) as f64;
                    s.game_speed = effective_game_speed(delta, s.cfg.frameskip_config);
                    s.last_frame_time = cur_time as i32;
                });
                shims::time_end_period(1);
                reset_tick_count();
            }
        }
        Some(multiplier) => with_supervisor(|s| s.game_speed = multiplier),
    }
    with_game_window(|w| w.cur_frame_ticks = 0);
    increment_tick_count();
}

/// `GameWindow::Render` — the central frame limiter and chain dispatch.
pub fn game_window_render() -> RenderResult {
    #[cfg(feature = "platform")]
    if crate::platform::is_closing() {
        with_game_window(|w| w.is_app_closing = TRUE);
        return RenderResult::ExitSuccess;
    }
    if with_game_window(|w| w.is_app_active == FALSE) {
        return RenderResult::KeepRunning;
    }
    crate::sound::shims::pump_timers();

    // C++ uses `goto skip_frame` / `goto end_frame_skip`. `skip_frame` is the
    // label inside the `curFrameTicks == 0` block that runs the calc chain
    // even when the tick counter is nonzero, so track the jump explicitly.
    let mut skip_frame = false;
    loop {
        let run_skip_frame = std::mem::take(&mut skip_frame);
        let cur_ticks = with_game_window(|w| w.cur_frame_ticks);
        if cur_ticks == 0 || run_skip_frame {
            let frameskip = with_supervisor(|s| s.cfg.frameskip_config);
            if frameskip <= cur_ticks {
                let fog_color = shims::stage(|stage| stage.sky_fog_color);
                let force_clear = with_supervisor(|s| {
                    let force_clear = s.should_force_backbuffer_clear();
                    if force_clear != FALSE {
                        let viewport = crate::common::D3DVIEWPORT8 {
                            x: 0,
                            y: 0,
                            width: GAME_WINDOW_WIDTH as u32,
                            height: GAME_WINDOW_HEIGHT as u32,
                            minZ: 0.0,
                            maxZ: 1.0,
                        };
                        let vp = s.viewport;
                        if let Some(dev) = s.d3d_device.as_deref_mut() {
                            dev.set_viewport(&viewport);
                            dev.clear(
                                0,
                                std::ptr::null(),
                                shims::D3DCLEAR_TARGET | shims::D3DCLEAR_ZBUFFER,
                                fog_color,
                                1.0,
                                0,
                            );
                            dev.set_viewport(&vp);
                        }
                    }
                    if let Some(dev) = s.d3d_device.as_deref_mut() {
                        dev.begin_scene();
                    }
                    force_clear
                });
                #[cfg(feature = "platform")]
                {
                    let in_gameplay =
                        crate::gamemanager::with_game_manager(|gm| gm.is_in_gameplay);
                    if in_gameplay != 0 && force_clear == FALSE {
                        crate::platform::clear(shims::D3DCLEAR_TARGET, fog_color);
                    }
                    crate::platform::begin_frame();
                }
                #[cfg(not(feature = "platform"))]
                let _ = force_clear;
                let res = func_chain().run_draw_chain();
                #[cfg(feature = "platform")]
                crate::platform::end_frame();
                with_supervisor(|s| {
                    if let Some(dev) = s.d3d_device.as_deref_mut() {
                        dev.end_scene();
                        dev.set_texture(0, std::ptr::null_mut());
                    }
                });
                let _ = res;
            }

            with_supervisor(|s| {
                s.viewport.x = 0;
                s.viewport.y = 0;
                s.viewport.width = GAME_WINDOW_WIDTH as u32;
                s.viewport.height = GAME_WINDOW_HEIGHT as u32;
                let vp = s.viewport;
                if let Some(dev) = s.d3d_device.as_deref_mut() {
                    dev.set_viewport(&vp);
                }
            });
            let res = func_chain().run_calc_chain();
            shims::sound_player(|player| player.PlayQueuedSounds());
            if res == 0 {
                return RenderResult::ExitSuccess;
            }
            if res == -1 {
                return RenderResult::ExitError;
            }
            with_game_window(|w| w.cur_frame_ticks = w.cur_frame_ticks.wrapping_add(1));
        }

        let wayland_live = {
            #[cfg(feature = "platform")]
            {
                crate::platform::is_initialized()
            }
            #[cfg(not(feature = "platform"))]
            {
                false
            }
        };
        let (is_windowed, run_at_60, frameskip_cfg) = with_supervisor(|s| {
            (
                s.is_windowed(),
                s.should_run_at_60fps(),
                s.cfg.frameskip_config,
            )
        });
        let cur_ticks = with_game_window(|w| w.cur_frame_ticks);
        if (wayland_live || is_windowed != FALSE || run_at_60 != FALSE) && cur_ticks != 0 {
            with_supervisor(|s| s.framerate_multiplier = 1.0);
            shims::time_begin_period(1);
            let cur_time = if std::env::var_os("TH06_FAST_FRAMES").is_some() {
                // Test harness fast-forward: let each logical frame advance one
                // 60 Hz tick without waiting on the compositor's wall clock.
                last_frame_time() + FRAME_TIME + 1.0
            } else {
                shims::time_get_time() as f64
            };
            let (last, delta) = frame_delta(last_frame_time(), cur_time);
            set_last_frame_time(last);
            shims::time_end_period(1);

            if delta >= FRAME_TIME {
                let (last, _) = advance_frame_time(last, delta);
                set_last_frame_time(last);
                // BUG preserved: on the first call `last` is the uptime.
                if frameskip_cfg < cur_ticks {
                    // `goto end_frame_skip`
                    finish_frame();
                    return RenderResult::KeepRunning;
                }
                // `goto skip_frame`
                skip_frame = true;
                continue;
            } else if wayland_live
                && std::env::var_os("TH06_FAST_BOOT").is_none()
                && std::env::var_os("TH06_EXIT_AFTER_FRAMES").is_none()
            {
                let sleep_ms = remaining_frame_sleep_ms(delta);
                if sleep_ms > 0.0 {
                    std::thread::sleep(std::time::Duration::from_secs_f64(sleep_ms / 1000.0));
                }
            }
        }

        let (is_windowed, run_at_60, frameskip_cfg) = with_supervisor(|s| {
            (
                s.is_windowed(),
                s.should_run_at_60fps(),
                s.cfg.frameskip_config,
            )
        });
        let cur_ticks = with_game_window(|w| w.cur_frame_ticks);
        if !wayland_live && is_windowed == FALSE && run_at_60 == FALSE {
            if frameskip_cfg >= cur_ticks {
                game_window_present();
                skip_frame = true;
                continue;
            }
            // `end_frame_skip:`
            finish_frame();
        }
        return RenderResult::KeepRunning;
    }
}

/// `GameWindow_WindowProc`.
pub fn game_window_window_proc(_hwnd: HWND, msg: UINT, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        MM_MOM_DONE => {
            with_supervisor(|s| {
                if let Some(midi) = s.midi_output.as_deref_mut() {
                    midi.unprepare_header(lparam);
                }
            });
        }
        WM_ACTIVATEAPP => {
            with_game_window(|window| {
                window.is_app_active = wparam as BOOL;
                window.show_cursor = if window.is_app_active != FALSE {
                    FALSE
                } else {
                    TRUE
                };
            });
        }
        WM_SETCURSOR => {
            let windowed = with_supervisor(|s| s.cfg.windowed);
            if windowed == 0 {
                if with_game_window(|w| w.show_cursor != FALSE) {
                    let _ = shims::set_cursor(shims::load_cursor(std::ptr::null_mut(), IDC_ARROW));
                    let _ = shims::show_cursor(TRUE);
                } else {
                    let _ = shims::show_cursor(FALSE);
                    let _ = shims::set_cursor(std::ptr::null_mut());
                }
            } else {
                let _ = shims::set_cursor(shims::load_cursor(std::ptr::null_mut(), IDC_ARROW));
                let _ = shims::show_cursor(TRUE);
            }
            return 1;
        }
        WM_CLOSE => {
            with_game_window(|w| w.is_app_closing = TRUE);
            return 1;
        }
        _ => {}
    }
    // TODO(port): `DefWindowProc`; the shim returns zero.
    0
}

/// `GameWindow_InitD3dInterface`.
pub fn game_window_init_d3d_interface() -> i32 {
    let iface = shims::direct3d_create8(shims::D3D_SDK_VERSION);
    if iface.is_none() {
        GAME_ERROR_CONTEXT.with(|ctx| {
            ctx.borrow_mut().fatal(shims::ERR_D3D_COULD_NOT_CREATE_OBJ)
        });
        return 1;
    }
    with_supervisor(|s| s.d3d_iface = iface);
    0
}

fn create_shim_device() -> Option<Box<D3dDeviceShim>> {
    Some(Box::new(D3dDeviceShim::default()))
}

/// The port always launches in fullscreen, regardless of the saved
/// `windowed` configuration byte from a previous session.
pub fn force_startup_fullscreen(cfg: &mut crate::system::supervisor::GameConfiguration) {
    cfg.windowed = 0;
}

/// `(style, x, y)` passed to `CreateWindow` for windowed/fullscreen modes.
#[must_use]
pub fn game_window_placement(windowed: bool) -> (DWORD, i32, i32) {
    if windowed {
        (
            WS_VISIBLE | WS_MINIMIZEBOX | WS_SYSMENU,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
        )
    } else {
        (WS_OVERLAPPEDWINDOW, 0, 0)
    }
}

/// `GameWindow_CreateGameWindow`.
pub fn game_window_create_game_window(h_instance: HINSTANCE) {
    with_game_window(|window| {
        window.is_app_active = FALSE;
        window.show_cursor = FALSE;
    });
    let is_windowed = windowed();
    let (width, height) = if !is_windowed {
        (GAME_WINDOW_WIDTH, GAME_WINDOW_HEIGHT)
    } else {
        (
            shims::get_system_metrics(SM_CXFIXEDFRAME) * 2 + GAME_WINDOW_WIDTH,
            GAME_WINDOW_HEIGHT
                + shims::get_system_metrics(SM_CYFIXEDFRAME) * 2
                + shims::get_system_metrics(SM_CYCAPTION),
        )
    };
    #[cfg(feature = "platform")]
    if let Err(error) = crate::platform::init_windowed(
        super::shims::WAYLAND_WINDOW_WIDTH,
        super::shims::WAYLAND_WINDOW_HEIGHT,
        crate::GAME_TITLE,
        is_windowed,
    ) {
        crate::debug_print!("Wayland/Vulkan init failed: {error}");
    }
    #[cfg(feature = "platform")]
    {
        // With Wayland there is no Win32 WM_ACTIVATEAPP message to set this.
        with_game_window(|window| window.is_app_active = TRUE);
    }
    let class = shims::to_c_string("BASE").unwrap_or_default();
    let title = shims::to_c_string(crate::GAME_TITLE).unwrap_or_default();
    let wnd_class = shims::WndClass {
        style: 0,
        lpfnWndProc: game_window_window_proc as *const () as usize,
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: h_instance,
        hIcon: std::ptr::null_mut(),
        hCursor: shims::load_cursor(std::ptr::null_mut(), IDC_ARROW),
        hbrBackground: shims::get_stock_object(WHITE_BRUSH),
        lpszMenuName: std::ptr::null(),
        lpszClassName: class.as_ptr(),
    };
    let _ = shims::register_class(&wnd_class);
    let (style, x, y) = game_window_placement(is_windowed);
    let hwnd = shims::create_window(
        class.as_ptr(),
        title.as_ptr(),
        style,
        x,
        y,
        width,
        height,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        h_instance,
        std::ptr::null_mut(),
    );
    with_game_window(|window| window.window = hwnd);
    with_supervisor(|s| s.hwnd_game_window = hwnd);
}

fn windowed() -> bool {
    with_supervisor(|s| s.cfg.windowed != 0)
}

/// `GameWindow_InitD3dRendering`.
#[expect(
    clippy::too_many_lines,
    reason = "faithful translation of the D3D8 setup loop"
)]
pub fn game_window_init_d3d_rendering() -> i32 {
    let window = with_game_window(|w| w.window);
    let init_res = with_supervisor(|s| {
        let mut using_d3d_hal = true;
        let mut present_params = shims::D3dPresentParameters::default();
        let mut display_format: u32 = 0;
        if let Some(iface) = s.d3d_iface.as_deref() {
            iface.get_adapter_display_mode(shims::D3DADAPTER_DEFAULT, &mut display_format);
        }

        if s.cfg.windowed == 0 {
            if s.is_16bit_color_mode() == TRUE {
                present_params.BackBufferFormat = shims::D3DFMT_R5G6B5;
                s.cfg.color_mode_16bit = TRUE as u8;
            } else if s.cfg.color_mode_16bit == 0xff {
                if display_format == shims::D3DFMT_X8R8G8B8
                    || display_format == shims::D3DFMT_A8R8G8B8
                {
                    present_params.BackBufferFormat = shims::D3DFMT_X8R8G8B8;
                    s.cfg.color_mode_16bit = FALSE as u8;
                    log(shims::ERR_SCREEN_INIT_32BITS);
                } else {
                    present_params.BackBufferFormat = shims::D3DFMT_R5G6B5;
                    s.cfg.color_mode_16bit = TRUE as u8;
                    log(shims::ERR_SCREEN_INIT_16BITS);
                }
            } else if s.cfg.color_mode_16bit == 0 {
                present_params.BackBufferFormat = shims::D3DFMT_X8R8G8B8;
            } else {
                present_params.BackBufferFormat = shims::D3DFMT_R5G6B5;
            }
            if s.is_forced_60_fps() == FALSE {
                present_params.FullScreen_PresentationInterval = shims::D3DPRESENT_INTERVAL_ONE;
            } else if crate::core::built_since(crate::core::BUILD_ORDER_102F) {
                present_params.FullScreen_RefreshRateInHz = 60;
                present_params.FullScreen_PresentationInterval = shims::D3DPRESENT_INTERVAL_ONE;
                log(shims::ERR_SET_REFRESH_RATE_60HZ);
            } else {
                present_params.FullScreen_PresentationInterval =
                    shims::D3DPRESENT_INTERVAL_IMMEDIATE;
            }
            present_params.SwapEffect = if s.cfg.frameskip_config == 0 {
                shims::D3DSWAPEFFECT_FLIP
            } else {
                shims::D3DSWAPEFFECT_COPY_VSYNC
            };
        } else {
            present_params.BackBufferFormat = display_format;
            present_params.SwapEffect = shims::D3DSWAPEFFECT_COPY;
            present_params.Windowed = TRUE;
        }
        present_params.BackBufferWidth = GAME_WINDOW_WIDTH as u32;
        present_params.BackBufferHeight = GAME_WINDOW_HEIGHT as u32;
        present_params.EnableAutoDepthStencil = TRUE;
        present_params.AutoDepthStencilFormat = shims::D3DFMT_D16;
        present_params.Flags = shims::D3DPRESENTFLAG_LOCKABLE_BACKBUFFER;
        s.lockable_backbuffer = TRUE as u8;
        s.present_parameters = present_params;

        'device: loop {
            if s.is_reference_rasterizer_mode() != FALSE {
                if create_device_ref(s, window, &present_params) {
                    log(shims::USING_REF_MODE);
                    s.has_d3d_hardware_vertex_processing = FALSE as u8;
                    using_d3d_hal = false;
                    break 'device;
                }
                if retry_device(s, &mut present_params) {
                    continue 'device;
                }
                fatal(shims::ERR_D3D_INIT_FAILED);
                s.d3d_iface = None;
                return 1;
            }

            let hardware = match s.d3d_iface.as_deref() {
                None => crate::common::E_FAIL,
                Some(iface) => iface.create_device(
                    0,
                    shims::D3DDEVTYPE_HAL,
                    window,
                    shims::D3DCREATE_HARDWARE_VERTEXPROCESSING,
                    &present_params,
                    &mut s.d3d_device,
                ),
            };
            if crate::common::succeeded(hardware) {
                log(shims::USING_TL_HAL_MODE);
                s.has_d3d_hardware_vertex_processing = TRUE as u8;
                if s.d3d_device.is_none() {
                    s.d3d_device = create_shim_device();
                }
                break 'device;
            }
            log(shims::ERR_TL_HAL_UNAVAILABLE);

            let software = match s.d3d_iface.as_deref() {
                None => crate::common::E_FAIL,
                Some(iface) => iface.create_device(
                    0,
                    shims::D3DDEVTYPE_HAL,
                    window,
                    shims::D3DCREATE_SOFTWARE_VERTEXPROCESSING,
                    &present_params,
                    &mut s.d3d_device,
                ),
            };
            if crate::common::succeeded(software) {
                log(shims::USING_HAL_MODE);
                s.has_d3d_hardware_vertex_processing = FALSE as u8;
                if s.d3d_device.is_none() {
                    s.d3d_device = create_shim_device();
                }
                break 'device;
            }
            log(shims::ERR_HAL_UNAVAILABLE);

            if create_device_ref(s, window, &present_params) {
                log(shims::USING_REF_MODE);
                s.has_d3d_hardware_vertex_processing = FALSE as u8;
                using_d3d_hal = false;
                break 'device;
            }
            if retry_device(s, &mut present_params) {
                continue 'device;
            }
            fatal(shims::ERR_D3D_INIT_FAILED);
            s.d3d_iface = None;
            return 1;
        }

        let half_width = GAME_WINDOW_WIDTH as f32 / 2.0;
        let half_height = GAME_WINDOW_HEIGHT as f32 / 2.0;
        let aspect_ratio = GAME_WINDOW_WIDTH as f32 / GAME_WINDOW_HEIGHT as f32;
        let field_of_view_y = ZUN_PI / 6.0;
        let camera_distance = half_height / (field_of_view_y / 2.0).tan();
        s.view_matrix = d3dx_matrix_look_at_lh(
            &crate::common::D3DXVECTOR3::new(half_width, -half_height, -camera_distance),
            &crate::common::D3DXVECTOR3::new(half_width, -half_height, 0.0),
            &crate::common::D3DXVECTOR3::new(0.0, 1.0, 0.0),
        );
        s.projection_matrix =
            d3dx_matrix_perspective_fov_lh(field_of_view_y, aspect_ratio, 100.0, 10000.0);
        let view = s.view_matrix;
        let proj = s.projection_matrix;
        let mut vp = s.viewport;
        let mut caps = s.d3d_caps;
        if let Some(dev) = s.d3d_device.as_deref_mut() {
            dev.set_transform(shims::D3DTS_VIEW, &view);
            dev.set_transform(shims::D3DTS_PROJECTION, &proj);
            dev.get_viewport(&mut vp);
            dev.get_device_caps(&mut caps);
        }
        s.viewport = vp;
        s.d3d_caps = caps;
        if s.is_hardware_blending_disabled() == FALSE
            && s.d3d_caps.TextureOpCaps & shims::D3DTEXOPCAPS_ADD == 0
        {
            log(shims::ERR_NO_SUPPORT_FOR_D3DTEXOPCAPS_ADD);
            s.cfg.opts
                .set(super::supervisor::OPT_USE_SW_TEXTURE_BLENDING, TRUE);
        }
        if s.should_run_at_60fps() != FALSE
            && s.d3d_caps.PresentationIntervals & shims::D3DPRESENT_INTERVAL_IMMEDIATE == 0
        {
            log(shims::ERR_CANT_FORCE_60FPS_NO_ASYNC_FLIP);
            s.cfg.opts.set(7, FALSE); // force60Fps
        }
        if s.is_16bit_color_mode() == FALSE && using_d3d_hal
            && let Some(iface) = s.d3d_iface.as_deref() {
                let ok = iface.check_device_format(
                    0,
                    shims::D3DDEVTYPE_HAL,
                    present_params.BackBufferFormat,
                    0,
                    shims::D3DRTYPE_TEXTURE,
                    shims::D3DFMT_A8R8G8B8,
                ) == shims::D3D_OK;
                if ok {
                    s.color_mode_16_bits = TRUE as u8;
                } else {
                    s.color_mode_16_bits = FALSE as u8;
                    s.cfg.opts.set(2, TRUE); // force16bitColorMode
                    log(shims::ERR_D3DFMT_A8R8G8B8_UNSUPPORTED);
                }
            }
        0
    });
    if init_res != 0 {
        return init_res;
    }
    game_window_init_d3d_device();
    shims::ClearViewport(COLOR_NONE);
    with_game_window(|w| w.is_app_closing = FALSE);
    with_supervisor(|s| {
        s.last_frame_time = 0;
        s.framerate_multiplier = 0.0;
    });
    0
}

fn create_device_ref(
    s: &mut super::supervisor::Supervisor,
    window: HWND,
    params: &shims::D3dPresentParameters,
) -> bool {
    let result = match s.d3d_iface.as_deref() {
        None => crate::common::E_FAIL,
        Some(iface) => iface.create_device(
            0,
            shims::D3DDEVTYPE_REF,
            window,
            shims::D3DCREATE_SOFTWARE_VERTEXPROCESSING,
            params,
            &mut s.d3d_device,
        ),
    };
    if crate::common::succeeded(result) {
        if s.d3d_device.is_none() {
            s.d3d_device = create_shim_device();
        }
        true
    } else {
        false
    }
}

/// Retry branches of the original device-creation loop.
fn retry_device(
    s: &mut super::supervisor::Supervisor,
    params: &mut shims::D3dPresentParameters,
) -> bool {
    if crate::core::built_since(crate::core::BUILD_ORDER_102F)
        && s.is_forced_60_fps() != FALSE
        && s.vsync_enabled == FALSE
    {
        log(shims::ERR_CANT_CHANGE_REFRESH_RATE_FORCE_VSYNC);
        params.FullScreen_RefreshRateInHz = 0;
        s.vsync_enabled = TRUE;
        params.FullScreen_PresentationInterval = shims::D3DPRESENT_INTERVAL_IMMEDIATE;
        return true;
    }
    if params.Flags == shims::D3DPRESENTFLAG_LOCKABLE_BACKBUFFER {
        log(shims::ERR_BACKBUFFER_NONLOCKED);
        params.Flags = 0;
        s.lockable_backbuffer = FALSE as u8;
        return true;
    }
    false
}

/// `GameWindow_InitD3dDevice`. All D3D state calls are documented no-ops.
pub fn game_window_init_d3d_device() {
    let configured = with_supervisor(|s| {
        let depth = if s.is_depth_test_disabled() == FALSE {
            TRUE
        } else {
            FALSE
        };
        let shade = if s.is_shading_disabled() == FALSE {
            shims::D3DSHADE_GOURAUD
        } else {
            shims::D3DSHADE_FLAT
        };
        let zfunc = if s.is_depth_test_disabled() == FALSE {
            shims::D3DCMP_LESSEQUAL
        } else {
            shims::D3DCMP_ALWAYS
        };
        let fog = if s.is_fog_disabled() == FALSE {
            TRUE
        } else {
            FALSE
        };
        let alpha_op = if s.is_color_compositing_disabled() == FALSE {
            shims::D3DTOP_MODULATE
        } else {
            shims::D3DTOP_SELECTARG1
        };
        let alpha_arg2 = if s.is_vertex_buffer_disabled() == FALSE {
            shims::D3DTA_TFACTOR
        } else {
            shims::D3DTA_DIFFUSE
        };
        let color_op = if s.is_color_compositing_disabled() == FALSE {
            shims::D3DTOP_MODULATE
        } else {
            shims::D3DTOP_SELECTARG1
        };
        let color_arg2 = if s.is_vertex_buffer_disabled() == FALSE {
            shims::D3DTA_TFACTOR
        } else {
            shims::D3DTA_DIFFUSE
        };
        let Some(device) = s.d3d_device.as_deref_mut() else {
            return false;
        };
        device.set_render_state(shims::D3DRS_ZENABLE, depth as DWORD);
        device.set_render_state(shims::D3DRS_LIGHTING, FALSE as DWORD);
        device.set_render_state(shims::D3DRS_CULLMODE, shims::D3DCULL_NONE);
        device.set_render_state(shims::D3DRS_ALPHABLENDENABLE, TRUE as DWORD);
        device.set_render_state(shims::D3DRS_SHADEMODE, shade);
        device.set_render_state(shims::D3DRS_SRCBLEND, shims::D3DBLEND_SRCALPHA);
        device.set_render_state(shims::D3DRS_DESTBLEND, shims::D3DBLEND_INVSRCALPHA);
        device.set_render_state(shims::D3DRS_ZFUNC, zfunc);
        device.set_render_state(shims::D3DRS_ALPHATESTENABLE, TRUE as DWORD);
        device.set_render_state(shims::D3DRS_ALPHAREF, 4);
        device.set_render_state(shims::D3DRS_ALPHAFUNC, shims::D3DCMP_GREATEREQUAL);
        device.set_render_state(shims::D3DRS_FOGENABLE, fog as DWORD);
        device.set_render_state(shims::D3DRS_FOGDENSITY, 1.0f32.to_bits());
        device.set_render_state(shims::D3DRS_FOGTABLEMODE, shims::D3DFOG_LINEAR);
        device.set_render_state(shims::D3DRS_FOGCOLOR, crate::core::COLOR_MEDIUM_GREY);
        device.set_render_state(shims::D3DRS_FOGSTART, 1000.0f32.to_bits());
        device.set_render_state(shims::D3DRS_FOGEND, 5000.0f32.to_bits());

        device.set_texture_stage_state(0, shims::D3DTSS_ALPHAOP, alpha_op);
        device.set_texture_stage_state(0, shims::D3DTSS_ALPHAARG1, shims::D3DTA_TEXTURE);
        device.set_texture_stage_state(0, shims::D3DTSS_ALPHAARG2, alpha_arg2);
        device.set_texture_stage_state(0, shims::D3DTSS_COLOROP, color_op);
        device.set_texture_stage_state(0, shims::D3DTSS_COLORARG1, shims::D3DTA_TEXTURE);
        device.set_texture_stage_state(0, shims::D3DTSS_COLORARG2, color_arg2);
        device.set_texture_stage_state(0, shims::D3DTSS_MIPFILTER, shims::D3DTEXF_NONE);
        device.set_texture_stage_state(0, shims::D3DTSS_MAGFILTER, shims::D3DTEXF_LINEAR);
        device.set_texture_stage_state(0, shims::D3DTSS_MINFILTER, shims::D3DTEXF_LINEAR);
        device.set_texture_stage_state(
            0,
            shims::D3DTSS_TEXTURETRANSFORMFLAGS,
            shims::D3DTTFF_COUNT2,
        );
        device.set_texture_stage_state(0, shims::D3DTSS_ADDRESSW, shims::D3DTADDRESS_CLAMP);
        device.set_texture_stage_state(0, shims::D3DTSS_ADDRESSU, shims::D3DTADDRESS_WRAP);
        device.set_texture_stage_state(0, shims::D3DTSS_ADDRESSV, shims::D3DTADDRESS_WRAP);
        true
    });
    if !configured {
        return;
    }
    shims::anm_manager(|anm| {
        anm.ClearBlendMode();
        anm.ClearColorOp();
        anm.ClearVertexFormat();
        anm.ClearTexture();
    });
    shims::stage(|stage| stage.sky_needs_setup = TRUE);
}

fn log(message: &str) {
    GAME_ERROR_CONTEXT.with(|ctx| ctx.borrow_mut().log(message));
}
fn fatal(message: &str) {
    GAME_ERROR_CONTEXT.with(|ctx| ctx.borrow_mut().fatal(message));
}
fn flush() {
    GAME_ERROR_CONTEXT.with(|ctx| ctx.borrow_mut().flush());
}

/// `WinMain`.
#[expect(
    clippy::too_many_lines,
    reason = "faithful translation of the message pump"
)]
pub fn win_main(
    h_instance: HINSTANCE,
    _prev_instance: HINSTANCE,
    _cmd_line: *mut i8,
    _show: i32,
) -> i32 {
    let mut render_result = RenderResult::KeepRunning;

    crate::system::supervisor::install_timer_hooks();
    crate::assets::init_from_current_dir();

    if !check_for_running_game_instance().is_success() {
        flush();
        return 1;
    }
    // `CheckDirectXVersion` is compiled out for 1.02h.

    let config_path = resolved_config_path();
    let config_failed = with_supervisor(|s| {
        s.h_instance = h_instance;
        let failed = s.load_config(&config_path).is_error();
        if !failed {
            force_startup_fullscreen(&mut s.cfg);
        }
        failed
    });
    if config_failed {
        flush();
        return -1;
    }
    if game_window_init_d3d_interface() != 0 {
        flush();
        return 1;
    }

    with_game_window(|window| {
        shims::system_parameters_info(
            SPI_GETSCREENSAVEACTIVE,
            0,
            &mut window.screen_save_active as *mut BOOL as *mut c_void,
            0,
        );
        shims::system_parameters_info(
            SPI_GETLOWPOWERACTIVE,
            0,
            &mut window.low_power_active as *mut BOOL as *mut c_void,
            0,
        );
        shims::system_parameters_info(
            SPI_GETPOWEROFFACTIVE,
            0,
            &mut window.power_off_active as *mut BOOL as *mut c_void,
            0,
        );
    });
    shims::system_parameters_info(
        SPI_SETSCREENSAVEACTIVE,
        0,
        std::ptr::null_mut(),
        SPIF_SENDCHANGE,
    );
    shims::system_parameters_info(
        SPI_SETLOWPOWERACTIVE,
        0,
        std::ptr::null_mut(),
        SPIF_SENDCHANGE,
    );
    shims::system_parameters_info(
        SPI_SETPOWEROFFACTIVE,
        0,
        std::ptr::null_mut(),
        SPIF_SENDCHANGE,
    );

    let mut startup_reported = false;
    loop {
        game_window_create_game_window(h_instance);
        if game_window_init_d3d_rendering() != 0 {
            flush();
            return 1;
        }
        let hwnd = with_game_window(|w| w.window);
        shims::sound_player(|player| player.Initialize(hwnd));
        let _ = shims::controller_get_joystick_caps();
        shims::controller_reset_keyboard();
        // TODO(port): `g_AnmManager = ZUN_NEW(SpriteEngine)` — the shim is a
        // thread-local default object and needs no allocation here.

        if supervisor_register_chain().is_success() {
            if !startup_reported {
                #[cfg(feature = "platform")]
                print_startup_status();
                startup_reported = true;
            }
            if with_supervisor(|s| s.is_windowed() == FALSE) {
                let _ = shims::show_cursor(FALSE);
            }
            with_game_window(|w| w.cur_frame_ticks = 0);
            'pump: while with_game_window(|w| w.is_app_closing == FALSE) {
                let mut msg = MSG::default();
                if shims::peek_message(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != FALSE {
                    shims::translate_message(&msg);
                    let _ = shims::dispatch_message(&msg);
                } else {
                    let coop = with_supervisor(|s| {
                        s.d3d_device
                            .as_deref_mut()
                            .map_or(shims::D3D_OK, |dev| dev.test_cooperative_level())
                    });
                    if coop == shims::D3D_OK {
                        render_result = game_window_render();
                        if render_result != RenderResult::KeepRunning {
                            break 'pump;
                        }
                    } else if coop == shims::D3DERR_DEVICENOTRESET {
                        shims::anm_manager(|anm| anm.release_current_surfaces());
                        let reset = with_supervisor(|s| {
                            let params = s.present_parameters;
                            s.d3d_device
                                .as_deref_mut()
                                .map_or(crate::common::E_FAIL, |dev| dev.reset(&params))
                        });
                        if reset != shims::D3D_OK {
                            break 'pump;
                        }
                        game_window_init_d3d_device();
                        with_supervisor(|s| s.force_redraw_frames = 3);
                    }
                }
            }
        }

        func_chain().release();
        shims::sound_player(|player| player.Release());
        // TODO(port): delete `g_AnmManager` once it is heap allocated.
        with_supervisor(|s| s.d3d_device = None);
        {
            let hwnd = with_game_window(|w| w.window);
            let _ = shims::show_window(hwnd, 0);
            let _ = shims::move_window(hwnd, 0, 0, 0, 0, FALSE);
            let _ = shims::destroy_window(hwnd);
        }

        if render_result == RenderResult::ExitError {
            GAME_ERROR_CONTEXT.with(|ctx| {
                let mut ctx = ctx.borrow_mut();
                ctx.reset_context();
                ctx.log(shims::ERR_OPTION_CHANGED_RESTART);
            });
            if with_supervisor(|s| s.is_windowed() == FALSE) {
                let _ = shims::show_cursor(TRUE);
            }
            continue;
        }

        {
            let bytes = with_supervisor(|s| s.cfg.to_bytes());
            let config_path = resolved_config_path();
            let _ = crate::core::file_system::write_data_to_file(&config_path, &bytes);
        }
        let window = with_game_window(|w| *w);
        shims::system_parameters_info(
            SPI_SETSCREENSAVEACTIVE,
            window.screen_save_active as UINT,
            std::ptr::null_mut(),
            SPIF_SENDCHANGE,
        );
        shims::system_parameters_info(
            SPI_SETLOWPOWERACTIVE,
            window.low_power_active as UINT,
            std::ptr::null_mut(),
            SPIF_SENDCHANGE,
        );
        shims::system_parameters_info(
            SPI_SETPOWEROFFACTIVE,
            window.power_off_active as UINT,
            std::ptr::null_mut(),
            SPIF_SENDCHANGE,
        );
        with_supervisor(|s| s.d3d_iface = None);
        let _ = shims::show_cursor(TRUE);
        flush();
        return 0;
    }
}

#[cfg(test)]
mod tests {
    use std::mem::offset_of;

    use super::*;

    #[test]
    fn render_result_and_window_layout() {
        assert_eq!(RenderResult::KeepRunning as i32, 0);
        assert_eq!(RenderResult::ExitSuccess as i32, 1);
        assert_eq!(RenderResult::ExitError as i32, 2);
        let window = GameWindow::default();
        assert_eq!(window.cur_frame_ticks, 0);
        assert!(offset_of!(GameWindow, window) < offset_of!(GameWindow, is_app_closing));
        assert!(
            offset_of!(GameWindow, cur_frame_ticks) < offset_of!(GameWindow, screen_save_active)
        );
        assert_eq!(
            game_window_placement(true),
            (
                WS_VISIBLE | WS_MINIMIZEBOX | WS_SYSMENU,
                CW_USEDEFAULT,
                CW_USEDEFAULT
            )
        );
        assert_eq!(game_window_placement(false), (WS_OVERLAPPEDWINDOW, 0, 0));
    }

    #[test]
    fn startup_music_mode_labels() {
        assert_eq!(music_mode_label(0), "OFF");
        assert_eq!(music_mode_label(1), "WAV");
        assert_eq!(music_mode_label(2), "MIDI");
        assert_eq!(music_mode_label(9), "UNKNOWN");
    }

    #[test]
    fn startup_log_formatting_helpers() {
        assert_eq!(format_startup_env_pair("A", None), "A=<unset>");
        assert_eq!(format_startup_env_pair("A", Some("")), "A=<empty>");
        assert_eq!(format_startup_env_pair("A", Some("1")), "A=1");
        let short = truncate_startup_log("abc".to_owned(), 16);
        assert_eq!(short, "abc");
        let long = truncate_startup_log("é".repeat(40), 32);
        assert!(long.len() <= 32);
        assert!(long.ends_with("... (truncated)\n"));
    }

    #[test]
    fn frame_time_helpers() {
        assert!((FRAME_TIME - 16.666_666).abs() < 1e-3);
        let (last, delta) = frame_delta(100.0, 130.0);
        assert_eq!(last, 100.0);
        assert_eq!(delta, 30.0);
        let (last, delta) = frame_delta(200.0, 150.0);
        assert_eq!(last, 150.0);
        assert_eq!(delta, 0.0);
        let (last, delta) = advance_frame_time(0.0, 35.0);
        assert!((last - FRAME_TIME * 2.0).abs() < 1e-9);
        assert!((delta - (35.0 - FRAME_TIME * 2.0)).abs() < 1e-9);
        assert!((remaining_frame_sleep_ms(0.0) - FRAME_TIME).abs() < 1e-9);
        assert_eq!(remaining_frame_sleep_ms(FRAME_TIME), 0.0);
        assert_eq!(remaining_frame_sleep_ms(100.0), 0.0);
    }

    #[test]
    fn effective_speed_thresholds() {
        // delta_ms * 60 / 2 / 1000 with frameskip 0.
        assert_eq!(effective_game_speed(28.9, 0), 1.0);
        assert_eq!(effective_game_speed(20.0, 0), 0.8);
        assert_eq!(effective_game_speed(10.0, 0), 0.5);
        assert_eq!(effective_game_speed(100.0, 1), 1.0);
    }

    #[test]
    fn window_proc_state_transitions() {
        with_game_window(|window| {
            window.is_app_closing = FALSE;
            window.is_app_active = FALSE;
        });
        game_window_window_proc(std::ptr::null_mut(), WM_ACTIVATEAPP, TRUE as WPARAM, 0);
        assert_eq!(with_game_window(|w| w.is_app_active), TRUE);
        assert_eq!(with_game_window(|w| w.show_cursor), FALSE);
        game_window_window_proc(std::ptr::null_mut(), WM_ACTIVATEAPP, FALSE as WPARAM, 0);
        assert_eq!(with_game_window(|w| w.show_cursor), TRUE);
        game_window_window_proc(std::ptr::null_mut(), WM_CLOSE, 0, 0);
        assert_eq!(with_game_window(|w| w.is_app_closing), TRUE);
        with_game_window(|w| w.is_app_closing = FALSE);
    }

    #[test]
    fn d3d_interface_device_retry_and_present_paths() {
        assert_eq!(game_window_init_d3d_interface(), 0);
        assert!(with_supervisor(|s| s.d3d_iface.is_some()));

        with_supervisor(|s| {
            s.d3d_device = Some(Box::new(D3dDeviceShim::default()));
            s.cfg.opts.bits |= 1 << 7; // force60Fps
            s.vsync_enabled = FALSE;
            s.lockable_backbuffer = TRUE as u8;
        });
        let mut params = shims::D3dPresentParameters::default();
        assert!(with_supervisor(|s| retry_device(s, &mut params)));
        assert_eq!(params.FullScreen_RefreshRateInHz, 0);
        assert_eq!(params.FullScreen_PresentationInterval, shims::D3DPRESENT_INTERVAL_IMMEDIATE);
        assert_eq!(with_supervisor(|s| s.vsync_enabled), TRUE);

        params.Flags = shims::D3DPRESENTFLAG_LOCKABLE_BACKBUFFER;
        assert!(with_supervisor(|s| {
            s.cfg.opts.bits &= !(1 << 7);
            s.vsync_enabled = FALSE;
            retry_device(s, &mut params)
        }));
        assert_eq!(params.Flags, 0);
        assert_eq!(with_supervisor(|s| s.lockable_backbuffer), FALSE as u8);

        let created = with_supervisor(|s| {
            s.d3d_iface = Some(Box::new(shims::D3dInterfaceShim::default()));
            s.d3d_device = None;
            let p = shims::D3dPresentParameters::default();
            let ok = create_device_ref(s, std::ptr::null_mut(), &p);
            (ok, s.d3d_device.is_some())
        });
        assert_eq!(created, (true, true));
        let failed = with_supervisor(|s| {
            s.d3d_iface = Some(Box::new(shims::D3dInterfaceShim {
                create_device_result: crate::common::E_FAIL,
                ..Default::default()
            }));
            s.d3d_device = None;
            let p = shims::D3dPresentParameters::default();
            let ok = create_device_ref(s, std::ptr::null_mut(), &p);
            (ok, s.d3d_device.is_none())
        });
        assert_eq!(failed, (false, true));

        shims::stage(|s| s.sky_needs_setup = FALSE);
        with_supervisor(|s| s.d3d_device = Some(Box::new(D3dDeviceShim::default())));
        game_window_init_d3d_device();
        assert_eq!(shims::stage(|s| s.sky_needs_setup), TRUE);

        with_supervisor(|s| {
            s.force_redraw_frames = 1;
            if let Some(dev) = s.d3d_device.as_deref_mut() {
                dev.present_result = shims::D3D_OK;
            }
        });
        game_window_present();
        assert_eq!(with_supervisor(|s| s.force_redraw_frames), 0);

        with_supervisor(|s| {
            s.force_redraw_frames = 0;
            if let Some(dev) = s.d3d_device.as_deref_mut() {
                dev.present_result = crate::common::E_FAIL;
            }
        });
        game_window_present();
        assert_eq!(with_supervisor(|s| s.force_redraw_frames), 1);
    }

    #[test]
    fn running_instance_guard_and_inactive_render() {
        assert!(check_for_running_game_instance().is_success());
        with_game_window(|w| w.is_app_active = FALSE);
        assert_eq!(game_window_render(), RenderResult::KeepRunning);
    }

    #[cfg(target_pointer_width = "32")]
    #[test]
    fn original_size() {
        assert_eq!(std::mem::size_of::<GameWindow>(), 0x20);
    }
}

}
pub mod shims {
//! Placeholders for game-wide objects that either have not been ported yet or
//! whose owning module cannot be referenced from `src/system.rs` yet.
//!
//! Every item below is deliberately inert: it preserves the call sequence and
//! the numeric constants of the original build so the translated game loop in
//! [`crate::system::supervisor`], [`crate::gamemanager`] and
//! [`crate::system::main_loop`] stays comparable to the C++ source. No DirectX,
//! DirectInput, Win32, audio or asset work happens here.
//!
//! TODO(port): replace each shim with the real module when that module is
//! available through `src/lib.rs`, then remove the duplicate definitions.

#![allow(non_snake_case)]

use std::cell::{Cell, RefCell};
use std::ffi::{c_char, c_void, CString};

use crate::common::{
    BOOL, DWORD, FALSE, HANDLE, HINSTANCE, HRESULT, HWND, LPARAM, LRESULT, MSG, TRUE, UINT,
};
use crate::core::{ChainElem, ZunResult};

/// A `ChainElem` that can be placed in a `static` (`ChainElem::new` is not const).
#[must_use]
pub const fn empty_chain_elem() -> ChainElem {
    ChainElem {
        priority: 0,
        allocated: 0,
        callback: None,
        added_callback: None,
        deleted_callback: None,
        prev: std::ptr::null_mut(),
        next: std::ptr::null_mut(),
        self_ptr: std::ptr::null_mut(),
        arg: std::ptr::null_mut(),
    }
}

// ---------------------------------------------------------------------------
// i18n constants. `TH_LANG` is `TH_JP` in this build of the 1.02h decomp.
// ---------------------------------------------------------------------------

pub const CONFIG_FILE: &str = "東方紅魔郷.cfg";
/// Backwards-compatible alias for the canonical visible game title.
pub const WINDOW_TITLE: &str = crate::GAME_TITLE;
/// Default Wayland window size for the Rust port (the original D3D backbuffer
/// is 640x480 and is scaled to fill this window).
pub const WAYLAND_WINDOW_WIDTH: u32 = 1024;
pub const WAYLAND_WINDOW_HEIGHT: u32 = 768;
pub const IN_DAT_FILE: &str = "紅魔郷IN.dat";
pub const MD_DAT_FILE: &str = "紅魔郷MD.dat";
pub const ST_DAT_FILE: &str = "紅魔郷ST.dat";
pub const CM_DAT_FILE: &str = "紅魔郷CM.dat";
pub const ED_DAT_FILE: &str = "紅魔郷ED.dat";
pub const TL_DAT_FILE: &str = "紅魔郷TL.dat";

pub const ERR_ALREADY_RUNNING: &str = "二つは起動できません\n";
pub const ERR_D3D_COULD_NOT_CREATE_OBJ: &str =
    "Direct3D オブジェクトは何故か作成出来なかった\n";
pub const ERR_NO_PAD_FOUND: &str = "使えるパッドが存在しないようです、残念\n";
pub const ERR_NO_VERTEX_BUFFER: &str = "頂点バッファの使用を抑制します\n";
pub const ERR_NO_FOG: &str = "フォグの使用を抑制します\n";
pub const ERR_USE_16BIT_TEXTURES: &str = "16Bit のテクスチャの使用を強制します\n";
pub const ERR_FORCE_BACKBUFFER_CLEAR: &str = "バックバッファの消去を強制します\n";
pub const ERR_DONT_RENDER_ITEMS: &str = "ゲーム周りのアイテムの描画を抑制します\n";
pub const ERR_NO_GOURAUD_SHADING: &str = "グーローシェーディングを抑制します\n";
pub const ERR_NO_DEPTH_TESTING: &str = "デプステストを抑制します\n";
pub const ERR_FORCE_60FPS_MODE: &str = "６０フレーム強制モードにします\n";
pub const ERR_NO_TEXTURE_COLOR_COMPOSITING: &str =
    "テクスチャの色合成を抑制しますn";
pub const ERR_LAUNCH_WINDOWED: &str = "ウィンドウモードで起動します\n";
pub const ERR_FORCE_REFERENCE_RASTERIZER: &str =
    "リファレンスラスタライザを強制します\n";
pub const ERR_DO_NOT_USE_DIRECTINPUT: &str =
    "パッド、キーボードの入力に DirectInput を使用しません\n";
pub const ERR_OPTION_CHANGED_RESTART: &str =
    "再起動を要するオプションが変更されたので再起動します\n";
pub const ERR_CONFIG_NOT_FOUND: &str = "コンフィグデータが見つからないので初期化しました\n";
pub const ERR_CONFIG_CORRUPTED: &str = "コンフィグデータが破壊されていたので再初期化しました\n";
pub const ERR_NO_WAVE_FILE: &str = "wave データが無いので、midi にします\n";
pub const ERR_SCREEN_INIT_32BITS: &str = "初回起動、画面を 32Bits で初期化しました\n";
pub const ERR_SCREEN_INIT_16BITS: &str = "初回起動、画面を 16Bits で初期化しました\n";
pub const ERR_SET_REFRESH_RATE_60HZ: &str = "リフレッシュレートを60Hzに変更します\n";
pub const ERR_TL_HAL_UNAVAILABLE: &str = "T&L HAL は使用できないようです\n";
pub const ERR_HAL_UNAVAILABLE: &str = "HAL も使用できないようです\n";
pub const ERR_D3D_INIT_FAILED: &str = "Direct3D の初期化に失敗、これではゲームは出来ません\n";
pub const ERR_BACKBUFFER_NONLOCKED: &str = "バックバッファをロック不可能にしてみます\n";
pub const ERR_CANT_CHANGE_REFRESH_RATE_FORCE_VSYNC: &str =
    "リフレッシュレートが変更できません、vsync 非同期に変更します\n";
pub const USING_REF_MODE: &str = "REF で動作しますが、重すぎて恐らくゲームになりません...\n";
pub const USING_HAL_MODE: &str = "HAL で動作します\n";
pub const USING_TL_HAL_MODE: &str = "T&L HAL で動作しま〜す\n";
pub const ERR_NO_SUPPORT_FOR_D3DTEXOPCAPS_ADD: &str =
    "D3DTEXOPCAPS_ADD をサポートしていません、色加算エミュレートモードで動作します\n";
pub const ERR_CANT_FORCE_60FPS_NO_ASYNC_FLIP: &str =
    "ビデオカードが非同期フリップをサポートしていません、Force60Frameで動作できません\n";
pub const ERR_D3DFMT_A8R8G8B8_UNSUPPORTED: &str =
    "D3DFMT_A8R8G8B8 をサポートしていません、減色モードで動作します\n";
pub const ERR_FILE_CANNOT_BE_EXPORTED: &str = "ファイルが書き出せません %s\n";
pub const ERR_FOLDER_HAS_WRITE_PROTECT_OR_DISK_FULL: &str =
    "フォルダが書込み禁止属性になっているか、ディスクがいっぱいいっぱいになってませんか？\n";
pub const ERR_DIRECTINPUT_NOT_AVAILABLE: &str = "DirectInput が使用できません\n";
pub const ERR_DIRECTINPUT_SETDATAFORMAT_NOT_AVAILABLE: &str =
    "DirectInput SetDataFormat が使用できません\n";
pub const ERR_DIRECTINPUT_SETCOOPERATIVELEVEL_NOT_AVAILABLE: &str =
    "DirectInput SetCooperativeLevel が使用できません\n";
pub const ERR_DIRECTINPUT_ACQUIRE_NOT_AVAILABLE: &str = "DirectInput Acquire が使用できません\n";
pub const ERR_DIRECTINPUT_INITIALIZED: &str = "DirectInput は正常に初期化されました\n";
pub const ERR_PAD_FOUND: &str = "有効なパッドを発見しました\n";
pub const ERR_ASCIIMANAGER_INIT_FAILED: &str = "error : 文字の初期化に失敗しました\n";
pub const ERR_WRONG_DATA_VERSION: &str = "error : データのバージョンが違います\n";
pub const ERR_GAMEMANAGER_FAILED_TO_INITIALIZE_STAGE: &str =
    "error : 背景データの初期化に失敗しました\n";
pub const ERR_GAMEMANAGER_FAILED_TO_INITIALIZE_PLAYER: &str =
    "error : プレイヤーの初期化に失敗しました\n";
pub const ERR_GAMEMANAGER_FAILED_TO_INITIALIZE_BULLETMANAGER: &str =
    "error : 敵弾の初期化に失敗しました\n";
pub const ERR_GAMEMANAGER_FAILED_TO_INITIALIZE_ENEMYMANAGER: &str =
    "error : 敵の初期化に失敗しました\n";
pub const ERR_GAMEMANAGER_FAILED_TO_INITIALIZE_ECLMANAGER: &str =
    "error : 敵頭脳の初期化に失敗しました\n";
pub const ERR_GAMEMANAGER_FAILED_TO_INITIALIZE_EFFECTMANAGER: &str =
    "error : エフェクトの初期化に失敗しました\n";
pub const ERR_GAMEMANAGER_FAILED_TO_INITIALIZE_GUI: &str = "error : 2D表示の初期化に失敗しました\n";

// ---------------------------------------------------------------------------
// DirectX 8 constants and inert device/interface stand-ins.
// ---------------------------------------------------------------------------

pub const D3D_SDK_VERSION: UINT = 220;
pub const D3DADAPTER_DEFAULT: UINT = 0;
pub const D3DDEVTYPE_HAL: u32 = 1;
pub const D3DDEVTYPE_REF: u32 = 2;
pub const D3DCREATE_HARDWARE_VERTEXPROCESSING: DWORD = 0x0000_0040;
pub const D3DCREATE_SOFTWARE_VERTEXPROCESSING: DWORD = 0x0000_0020;
pub const D3DFMT_R5G6B5: u32 = 23;
pub const D3DFMT_X8R8G8B8: u32 = 22;
pub const D3DFMT_A8R8G8B8: u32 = 21;
pub const D3DFMT_D16: u32 = 80;
pub const D3DSWAPEFFECT_FLIP: u32 = 2;
pub const D3DSWAPEFFECT_COPY: u32 = 3;
pub const D3DSWAPEFFECT_COPY_VSYNC: u32 = 4;
pub const D3DPRESENT_INTERVAL_ONE: DWORD = 1;
pub const D3DPRESENT_INTERVAL_IMMEDIATE: DWORD = 0x8000_0000;
pub const D3DPRESENTFLAG_LOCKABLE_BACKBUFFER: DWORD = 0x0000_0001;
pub const D3DRTYPE_TEXTURE: u32 = 3;
pub const D3DTEXOPCAPS_ADD: DWORD = 0x0000_0040;
pub const D3DTS_VIEW: u32 = 2;
pub const D3DTS_PROJECTION: u32 = 3;
pub const D3DCLEAR_TARGET: DWORD = 0x0000_0001;
pub const D3DCLEAR_ZBUFFER: DWORD = 0x0000_0002;
pub const D3D_OK: HRESULT = 0;
pub const D3DERR_DEVICENOTRESET: HRESULT = 0x8876_0869u32 as i32;

pub const D3DRS_ZENABLE: u32 = 7;
pub const D3DRS_FILLMODE: u32 = 8;
pub const D3DRS_LIGHTING: u32 = 137;
pub const D3DRS_SHADEMODE: u32 = 9;
pub const D3DRS_ZWRITEENABLE: u32 = 14;
pub const D3DRS_ALPHATESTENABLE: u32 = 15;
pub const D3DRS_LASTPIXEL: u32 = 16;
pub const D3DRS_SRCBLEND: u32 = 19;
pub const D3DRS_DESTBLEND: u32 = 20;
pub const D3DRS_CULLMODE: u32 = 22;
pub const D3DRS_ZFUNC: u32 = 23;
pub const D3DRS_ALPHAREF: u32 = 24;
pub const D3DRS_ALPHAFUNC: u32 = 25;
pub const D3DRS_DITHERENABLE: u32 = 26;
pub const D3DRS_ALPHABLENDENABLE: u32 = 27;
pub const D3DRS_FOGENABLE: u32 = 28;
pub const D3DRS_FOGCOLOR: u32 = 34;
pub const D3DRS_FOGTABLEMODE: u32 = 35;
pub const D3DRS_FOGSTART: u32 = 36;
pub const D3DRS_FOGEND: u32 = 37;
pub const D3DRS_FOGDENSITY: u32 = 38;
pub const D3DRS_RANGEFOGENABLE: u32 = 48;
pub const D3DRS_STENCILENABLE: u32 = 52;

pub const D3DCULL_NONE: u32 = 1;
pub const D3DSHADE_GOURAUD: u32 = 2;
pub const D3DSHADE_FLAT: u32 = 1;
pub const D3DBLEND_SRCALPHA: u32 = 5;
pub const D3DBLEND_INVSRCALPHA: u32 = 6;
pub const D3DCMP_LESSEQUAL: u32 = 4;
pub const D3DCMP_ALWAYS: u32 = 8;
pub const D3DCMP_GREATEREQUAL: u32 = 7;
pub const D3DFOG_LINEAR: u32 = 3;

pub const D3DTSS_COLOROP: u32 = 1;
pub const D3DTSS_COLORARG1: u32 = 2;
pub const D3DTSS_COLORARG2: u32 = 3;
pub const D3DTSS_ALPHAOP: u32 = 4;
pub const D3DTSS_ALPHAARG1: u32 = 5;
pub const D3DTSS_ALPHAARG2: u32 = 6;
pub const D3DTSS_MIPFILTER: u32 = 18;
pub const D3DTSS_MAGFILTER: u32 = 16;
pub const D3DTSS_MINFILTER: u32 = 17;
pub const D3DTSS_ADDRESSU: u32 = 13;
pub const D3DTSS_ADDRESSV: u32 = 14;
pub const D3DTSS_ADDRESSW: u32 = 25;
pub const D3DTSS_TEXTURETRANSFORMFLAGS: u32 = 24;

pub const D3DTOP_SELECTARG1: u32 = 2;
pub const D3DTOP_MODULATE: u32 = 4;
pub const D3DTA_TEXTURE: u32 = 0x0000_0002;
pub const D3DTA_DIFFUSE: u32 = 0;
pub const D3DTA_TFACTOR: u32 = 3;
pub const D3DTEXF_NONE: u32 = 0;
pub const D3DTEXF_LINEAR: u32 = 2;
pub const D3DTTFF_COUNT2: u32 = 2;
pub const D3DTADDRESS_WRAP: u32 = 1;
pub const D3DTADDRESS_CLAMP: u32 = 3;

/// `D3DCAPS8` from the DirectX 8 SDK: 48 DWORD-sized fields (0xc0 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
#[expect(non_snake_case, reason = "DirectX SDK field names are kept verbatim")]
pub struct D3dCaps {
    pub DeviceType: DWORD,
    pub AdapterId: DWORD,
    pub Caps: DWORD,
    pub Caps2: DWORD,
    pub Caps3: DWORD,
    pub PresentationIntervals: DWORD,
    pub CursorCaps: DWORD,
    pub DevCaps: DWORD,
    pub PrimitiveMiscCaps: DWORD,
    pub RasterCaps: DWORD,
    pub ZCmpCaps: DWORD,
    pub SrcBlendCaps: DWORD,
    pub DestBlendCaps: DWORD,
    pub AlphaCmpCaps: DWORD,
    pub ShadeCaps: DWORD,
    pub TextureCaps: DWORD,
    pub TextureFilterCaps: DWORD,
    pub CubeTextureFilterCaps: DWORD,
    pub VolumeTextureFilterCaps: DWORD,
    pub TextureAddressCaps: DWORD,
    pub VolumeTextureAddressCaps: DWORD,
    pub LineCaps: DWORD,
    pub MaxTextureWidth: DWORD,
    pub MaxTextureHeight: DWORD,
    pub MaxTextureRepeat: DWORD,
    pub MaxTextureAspectRatio: DWORD,
    pub MaxAnisotropy: DWORD,
    pub MaxVertexW: f32,
    pub GuardBandLeft: f32,
    pub GuardBandTop: f32,
    pub GuardBandRight: f32,
    pub GuardBandBottom: f32,
    pub ExtentsAdjust: f32,
    pub StencilCaps: DWORD,
    pub FVFCaps: DWORD,
    pub TextureOpCaps: DWORD,
    pub MaxTextureBlendStages: DWORD,
    pub MaxSimultaneousTextures: DWORD,
    pub VertexProcessingCaps: DWORD,
    pub MaxActiveLights: DWORD,
    pub MaxUserClipPlanes: DWORD,
    pub MaxVertexBlendMatrices: DWORD,
    pub MaxVertexBlendMatrixIndex: DWORD,
    pub MaxPointSize: f32,
    pub MaxPrimitiveCount: DWORD,
    pub MaxVertexIndex: DWORD,
    pub MaxStreams: DWORD,
    pub MaxStreamStride: DWORD,
}

const _: () = assert!(std::mem::size_of::<D3dCaps>() == 0xc0);

impl D3dCaps {
    /// All-zero capabilities, usable in a `static` initializer.
    #[must_use]
    pub const fn zeroed() -> Self {
        Self {
            DeviceType: 0,
            AdapterId: 0,
            Caps: 0,
            Caps2: 0,
            Caps3: 0,
            PresentationIntervals: 0,
            CursorCaps: 0,
            DevCaps: 0,
            PrimitiveMiscCaps: 0,
            RasterCaps: 0,
            ZCmpCaps: 0,
            SrcBlendCaps: 0,
            DestBlendCaps: 0,
            AlphaCmpCaps: 0,
            ShadeCaps: 0,
            TextureCaps: 0,
            TextureFilterCaps: 0,
            CubeTextureFilterCaps: 0,
            VolumeTextureFilterCaps: 0,
            TextureAddressCaps: 0,
            VolumeTextureAddressCaps: 0,
            LineCaps: 0,
            MaxTextureWidth: 0,
            MaxTextureHeight: 0,
            MaxTextureRepeat: 0,
            MaxTextureAspectRatio: 0,
            MaxAnisotropy: 0,
            MaxVertexW: 0.0,
            GuardBandLeft: 0.0,
            GuardBandTop: 0.0,
            GuardBandRight: 0.0,
            GuardBandBottom: 0.0,
            ExtentsAdjust: 0.0,
            StencilCaps: 0,
            FVFCaps: 0,
            TextureOpCaps: 0,
            MaxTextureBlendStages: 0,
            MaxSimultaneousTextures: 0,
            VertexProcessingCaps: 0,
            MaxActiveLights: 0,
            MaxUserClipPlanes: 0,
            MaxVertexBlendMatrices: 0,
            MaxVertexBlendMatrixIndex: 0,
            MaxPointSize: 0.0,
            MaxPrimitiveCount: 0,
            MaxVertexIndex: 0,
            MaxStreams: 0,
            MaxStreamStride: 0,
        }
    }
}

impl Default for D3dCaps {
    fn default() -> Self {
        // A permissive capability set keeps the original fallback branches
        // reachable but does not require real hardware.
        let mut caps = Self::zeroed();
        caps.DeviceType = D3DDEVTYPE_HAL;
        caps.PresentationIntervals = D3DPRESENT_INTERVAL_ONE | D3DPRESENT_INTERVAL_IMMEDIATE;
        caps.TextureOpCaps = D3DTEXOPCAPS_ADD;
        caps
    }
}

/// `D3DPRESENT_PARAMETERS` field order is kept; TODO(port): drive a real device.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
#[expect(non_snake_case, reason = "DirectX SDK field names are kept verbatim")]
pub struct D3dPresentParameters {
    pub BackBufferWidth: UINT,
    pub BackBufferHeight: UINT,
    pub BackBufferFormat: u32,
    pub BackBufferCount: UINT,
    pub MultiSampleType: u32,
    pub MultiSampleQuality: DWORD,
    pub SwapEffect: u32,
    pub hDeviceWindow: HWND,
    pub Windowed: BOOL,
    pub EnableAutoDepthStencil: BOOL,
    pub AutoDepthStencilFormat: u32,
    pub Flags: DWORD,
    pub FullScreen_RefreshRateInHz: UINT,
    pub FullScreen_PresentationInterval: UINT,
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<D3dPresentParameters>() == 0x38);

impl Default for D3dPresentParameters {
    fn default() -> Self {
        Self {
            BackBufferWidth: 0,
            BackBufferHeight: 0,
            BackBufferFormat: 0,
            BackBufferCount: 0,
            MultiSampleType: 0,
            MultiSampleQuality: 0,
            SwapEffect: 0,
            hDeviceWindow: std::ptr::null_mut(),
            Windowed: FALSE,
            EnableAutoDepthStencil: FALSE,
            AutoDepthStencilFormat: 0,
            Flags: 0,
            FullScreen_RefreshRateInHz: 0,
            FullScreen_PresentationInterval: 0,
        }
    }
}

/// TODO(port): `IDirect3DDevice8`. Every method is a no-op except the two
/// result fields, which let tests exercise the original failure branches.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct D3dDeviceShim {
    pub present_result: HRESULT,
    pub test_cooperative_level_result: HRESULT,
    pub reset_result: HRESULT,
    pub viewport: crate::common::D3DVIEWPORT8,
}

impl Default for D3dDeviceShim {
    fn default() -> Self {
        Self {
            present_result: D3D_OK,
            test_cooperative_level_result: D3D_OK,
            reset_result: D3D_OK,
            viewport: crate::common::D3DVIEWPORT8 {
                x: 0,
                y: 0,
                width: 640,
                height: 480,
                minZ: 0.0,
                maxZ: 1.0,
            },
        }
    }
}

impl D3dDeviceShim {
    /// TODO(port): `IDirect3DDevice8::ResourceManagerDiscardBytes`.
    pub fn resource_manager_discard_bytes(&mut self, _bytes: DWORD) {}
    /// TODO(port): `IDirect3DDevice8::GetAvailableTextureMem`.
    #[must_use]
    pub fn get_available_texture_mem(&self) -> u32 {
        0
    }
    /// TODO(port): `IDirect3DDevice8::TestCooperativeLevel`.
    #[must_use]
    pub fn test_cooperative_level(&self) -> HRESULT {
        self.test_cooperative_level_result
    }
    /// TODO(port): `IDirect3DDevice8::Present`.
    #[must_use]
    pub fn present(&mut self) -> HRESULT {
        #[cfg(feature = "platform")]
        crate::platform::present();
        self.present_result
    }
    /// TODO(port): `IDirect3DDevice8::Reset`.
    #[must_use]
    pub fn reset(&mut self, _params: &D3dPresentParameters) -> HRESULT {
        self.reset_result
    }
    /// TODO(port): `IDirect3DDevice8::GetViewport`.
    pub fn get_viewport(&self, out: &mut crate::common::D3DVIEWPORT8) {
        *out = self.viewport;
    }
    /// `IDirect3DDevice8::SetViewport`.
    pub fn set_viewport(&mut self, viewport: &crate::common::D3DVIEWPORT8) {
        self.viewport = *viewport;
        #[cfg(feature = "platform")]
        crate::platform::set_viewport(
            viewport.x,
            viewport.y,
            viewport.width,
            viewport.height,
            viewport.minZ,
            viewport.maxZ,
        );
    }
    /// `IDirect3DDevice8::GetDeviceCaps`.
    pub fn get_device_caps(&self, caps: &mut D3dCaps) {
        *caps = D3dCaps::default();
    }
    /// `IDirect3DDevice8::SetTransform`.
    pub fn set_transform(&mut self, _state: u32, _matrix: &crate::common::D3DXMATRIX) {}
    /// `IDirect3DDevice8::Clear`.
    pub fn clear(
        &mut self,
        _count: DWORD,
        _rects: *const c_void,
        flags: DWORD,
        color: crate::common::D3DCOLOR,
        _z: f32,
        _stencil: DWORD,
    ) {
        #[cfg(feature = "platform")]
        crate::platform::clear(flags, color);
        #[cfg(not(feature = "platform"))]
        let _ = (flags, color);
    }
    /// `IDirect3DDevice8::BeginScene`.
    pub fn begin_scene(&mut self) {}
    /// `IDirect3DDevice8::EndScene`.
    pub fn end_scene(&mut self) {}
    /// `IDirect3DDevice8::SetTexture`.
    pub fn set_texture(&mut self, _stage: DWORD, _texture: *mut c_void) {}
    /// `IDirect3DDevice8::SetRenderState`.
    pub fn set_render_state(&mut self, state: u32, value: DWORD) {
        #[cfg(feature = "platform")]
        match state {
            D3DRS_FOGENABLE => crate::platform::set_fog(Some(value != 0), None, None, None),
            D3DRS_FOGCOLOR => crate::platform::set_fog(None, Some(value), None, None),
            D3DRS_FOGSTART => {
                crate::platform::set_fog(None, None, Some(f32::from_bits(value)), None)
            }
            D3DRS_FOGEND => crate::platform::set_fog(None, None, None, Some(f32::from_bits(value))),
            D3DRS_ZFUNC => crate::platform::set_z_test(value != D3DCMP_ALWAYS),
            D3DRS_ZWRITEENABLE => crate::platform::set_z_write(value != 0),
            _ => {}
        }
        #[cfg(not(feature = "platform"))]
        let _ = (state, value);
    }
    /// TODO(port): `IDirect3DDevice8::SetTextureStageState`.
    pub fn set_texture_stage_state(&mut self, _stage: DWORD, _state: u32, _value: DWORD) {}
    /// `IDirect3DDevice8::SetVertexShader`.
    pub fn set_vertex_shader(&mut self, _shader: u32) {}
    /// `IDirect3DDevice8::DrawPrimitiveUP`.
    pub fn draw_primitive_up(
        &mut self,
        primitive_type: u32,
        count: u32,
        vertices: &[(f32, f32, f32, crate::common::D3DCOLOR)],
    ) {
        queue_d3d_primitive_up(primitive_type, count, vertices);
    }
}

#[cfg(feature = "platform")]
const D3DPT_TRIANGLESTRIP_RAW: u32 = 5;

/// Shared helper used by UI/game/system D3D shims to queue 2D untextured
/// `VertexDiffuseXyzrwh` triangle-strip quads onto the Vulkan/GL renderer.
pub fn queue_d3d_primitive_up(
    primitive_type: u32,
    count: u32,
    vertices: &[(f32, f32, f32, crate::common::D3DCOLOR)],
) {
    #[cfg(feature = "platform")]
    if primitive_type == D3DPT_TRIANGLESTRIP_RAW && count == 2 && vertices.len() >= 4 {
        let quad = [vertices[0], vertices[1], vertices[2], vertices[3]];
        crate::platform::queue_colored_rect_xyzrwh(&quad, false);
    }
    #[cfg(not(feature = "platform"))]
    let _ = (primitive_type, count, vertices);
}

thread_local! {
    static FALLBACK_D3D_DEVICE: RefCell<D3dDeviceShim> =
        RefCell::new(D3dDeviceShim::default());
}

/// Applies `f` to the live `D3dDeviceShim` (or a thread-local fallback
/// in asset-less unit tests).
pub fn with_d3d_device<R>(f: impl FnOnce(&mut D3dDeviceShim) -> R) -> R {
    let has_live = crate::system::supervisor::with_supervisor(|s| s.d3d_device.is_some());
    if has_live {
        crate::system::supervisor::with_supervisor(|s| {
            f(s.d3d_device
                .as_deref_mut()
                .expect("checked live d3d_device"))
        })
    } else {
        FALLBACK_D3D_DEVICE.with(|cell| f(&mut cell.borrow_mut()))
    }
}

/// TODO(port): `IDirect3D8`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct D3dInterfaceShim {
    pub create_device_result: HRESULT,
    pub check_device_format_result: HRESULT,
    pub display_format: u32,
}

impl Default for D3dInterfaceShim {
    fn default() -> Self {
        Self {
            create_device_result: D3D_OK,
            check_device_format_result: D3D_OK,
            display_format: D3DFMT_X8R8G8B8,
        }
    }
}

impl D3dInterfaceShim {
    /// TODO(port): `IDirect3D8::GetAdapterDisplayMode`.
    pub fn get_adapter_display_mode(&self, _adapter: UINT, out_format: &mut u32) {
        *out_format = self.display_format;
    }
    /// TODO(port): `IDirect3D8::CreateDevice`.
    pub fn create_device(
        &self,
        _adapter: UINT,
        _device_type: u32,
        _window: HWND,
        _behavior: DWORD,
        _params: &D3dPresentParameters,
        _out: &mut Option<Box<D3dDeviceShim>>,
    ) -> HRESULT {
        self.create_device_result
    }
    /// TODO(port): `IDirect3D8::CheckDeviceFormat`.
    #[must_use]
    pub fn check_device_format(
        &self,
        _adapter: UINT,
        _device_type: u32,
        _adapter_format: u32,
        _usage: DWORD,
        _resource_type: u32,
        _check_format: u32,
    ) -> HRESULT {
        self.check_device_format_result
    }
}

// ---------------------------------------------------------------------------
// DirectInput shims.
// ---------------------------------------------------------------------------

pub const DIRECTINPUT_VERSION: DWORD = 0x0800;
pub const GUID_SYS_KEYBOARD: u32 = 0;
pub const DIPROP_RANGE: u32 = 4;
/// `sizeof(DIPROPHEADER)` (`dwSize`, `dwHeaderSize`, `dwObj`, `dwHow`).
pub const DIPROPHEADER_SIZE: DWORD = 16;
pub const DIPH_BYID: DWORD = 2;
pub const DI8DEVCLASS_GAMECTRL: u32 = 4;
pub const DIEDFL_ATTACHEDONLY: DWORD = 1;
pub const DIDFT_AXIS: DWORD = 0x0000_0003;
pub const DIDFT_ALL: DWORD = 0;
pub const DISCL_NONEXCLUSIVE: DWORD = 0x0000_0002;
pub const DISCL_FOREGROUND: DWORD = 0x0000_0004;
pub const DISCL_NOWINKEY: DWORD = 0x0000_0010;
pub const DISCL_EXCLUSIVE: DWORD = 0x0000_0001;

/// `DIDEVCAPS` from the DirectInput 8 SDK (15 DWORD fields).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
#[expect(
    non_snake_case,
    reason = "DirectInput SDK field names are kept verbatim"
)]
pub struct DidevCaps {
    pub dwSize: DWORD,
    pub dwFlags: DWORD,
    pub dwDevType: DWORD,
    pub dwAxes: DWORD,
    pub dwButtons: DWORD,
    pub dwPOV: DWORD,
    pub dwMinPollInterval: DWORD,
    pub dwMaxPollInterval: DWORD,
    pub dwReserved1: DWORD,
    pub dwReserved2: DWORD,
    pub dwFFSamplePeriod: DWORD,
    pub dwFFMinTimeResolution: DWORD,
    pub dwFirmwareRevision: DWORD,
    pub dwHardwareRevision: DWORD,
    pub dwFFDriverVersion: DWORD,
}

const _: () = assert!(std::mem::size_of::<DidevCaps>() == 0x3c);

/// `DIPROPRANGE`/`DIPROPHEADER` subset used by the axis-range callback.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
#[expect(
    non_snake_case,
    reason = "DirectInput SDK field names are kept verbatim"
)]
pub struct DipropRange {
    pub dwSize: DWORD,
    pub dwHeaderSize: DWORD,
    pub dwObj: DWORD,
    pub dwHow: DWORD,
    pub lMin: i32,
    pub lMax: i32,
}

impl DipropRange {
    /// `DIPROPRANGE` for an axis object, as filled by
    /// `EnumGameControllerObjectsCallback` (`-1000..1000`).
    #[must_use]
    pub fn for_axis(object_type: DWORD) -> Self {
        Self {
            dwSize: std::mem::size_of::<Self>() as DWORD,
            dwHeaderSize: DIPROPHEADER_SIZE,
            dwObj: object_type,
            dwHow: DIPH_BYID,
            lMin: -1000,
            lMax: 1000,
        }
    }
}

/// TODO(port): `IDirectInput8`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DinputShim {
    pub create_device_result: HRESULT,
    pub enum_devices_result: HRESULT,
}

impl Default for DinputShim {
    fn default() -> Self {
        Self {
            create_device_result: D3D_OK,
            enum_devices_result: D3D_OK,
        }
    }
}

impl DinputShim {
    /// TODO(port): `IDirectInput8::CreateDevice`.
    pub fn create_device(
        &self,
        _guid: u32,
        out: &mut Option<Box<DinputDeviceShim>>,
        _unused: *mut c_void,
    ) -> HRESULT {
        if crate::common::succeeded(self.create_device_result) {
            *out = Some(Box::new(DinputDeviceShim::default()));
        }
        self.create_device_result
    }
    /// TODO(port): `IDirectInput8::EnumDevices`. No attached pad is reported.
    pub fn enum_devices(
        &self,
        _device_class: u32,
        _callback: usize,
        _context: *mut c_void,
        _flags: DWORD,
    ) -> HRESULT {
        self.enum_devices_result
    }
}

/// TODO(port): `IDirectInputDevice8`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DinputDeviceShim {
    pub set_data_format_result: HRESULT,
    pub set_cooperative_level_result: HRESULT,
    pub acquire_result: HRESULT,
}

impl Default for DinputDeviceShim {
    fn default() -> Self {
        Self {
            set_data_format_result: D3D_OK,
            set_cooperative_level_result: D3D_OK,
            acquire_result: D3D_OK,
        }
    }
}

impl DinputDeviceShim {
    /// TODO(port): `IDirectInputDevice8::SetDataFormat`.
    pub fn set_data_format(&self, _format: *const c_void) -> HRESULT {
        self.set_data_format_result
    }
    /// TODO(port): `IDirectInputDevice8::SetCooperativeLevel`.
    pub fn set_cooperative_level(&self, _window: HWND, _level: DWORD) -> HRESULT {
        self.set_cooperative_level_result
    }
    /// TODO(port): `IDirectInputDevice8::Acquire`.
    pub fn acquire(&self) -> HRESULT {
        self.acquire_result
    }
    /// TODO(port): `IDirectInputDevice8::Unacquire`.
    pub fn unacquire(&self) {}
    /// TODO(port): `IDirectInputDevice8::GetCapabilities`.
    pub fn get_capabilities(&self, caps: &mut DidevCaps) {
        caps.dwSize = std::mem::size_of::<DidevCaps>() as DWORD;
    }
    /// TODO(port): `IDirectInputDevice8::EnumObjects`.
    pub fn enum_objects(&self, _callback: usize, _context: *mut c_void, _scope: DWORD) -> HRESULT {
        D3D_OK
    }
    /// TODO(port): `IDirectInputDevice8::SetProperty` (axis range).
    pub fn set_property(&self, _property: u32, _range: *const DipropRange) -> HRESULT {
        D3D_OK
    }
}

/// TODO(port): `DirectInput8Create`.
#[must_use]
pub fn direct_input8_create(
    _instance: HINSTANCE,
    _version: DWORD,
    _iid: *const c_void,
    out: &mut Option<Box<DinputShim>>,
    _unused: *mut c_void,
) -> HRESULT {
    *out = Some(Box::new(DinputShim::default()));
    D3D_OK
}

/// TODO(port): `GetWindowLong(hwnd, GWL_HINSTANCE)`.
#[must_use]
pub fn get_window_long(_window: HWND, _index: i32) -> isize {
    0
}

// ---------------------------------------------------------------------------
// Win32 / multimedia no-op shims. Values are deterministic so tests can drive
// the original frame loop without a display or a timer.
// ---------------------------------------------------------------------------

static MONOTONIC_START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

thread_local! {
    static WIN32_TIME: Cell<Option<DWORD>> = const { Cell::new(None) };
    static WIN32_LAST_ERROR: Cell<DWORD> = const { Cell::new(0) };
    static WIN32_MUTEX: Cell<Option<HANDLE>> = const { Cell::new(None) };
    static D3D_IFACE: Cell<Option<D3dInterfaceShim>> = const { Cell::new(None) };
    static CONTROLLER_INPUT: Cell<u16> = const { Cell::new(0) };
}

/// Keeps the singleton-instance abstract Unix socket alive for the process.
#[cfg(target_os = "linux")]
static INSTANCE_LOCK: std::sync::Mutex<Option<std::os::unix::net::UnixListener>> =
    std::sync::Mutex::new(None);

static DUMMY_MUTEX: u8 = 0;
static DUMMY_WINDOW: u8 = 0;

/// Monotonic millisecond clock (`timeGetTime`), with an optional test override.
#[must_use]
pub fn time_get_time() -> DWORD {
    if let Some(overridden) = WIN32_TIME.with(|c| c.get()) {
        return overridden;
    }
    // Offset by 1000ms so `startup_time_before_menu_music > 0` matches Win32.
    1000u32.wrapping_add(
        MONOTONIC_START
            .get_or_init(std::time::Instant::now)
            .elapsed()
            .as_millis() as DWORD,
    )
}
/// Sets the fake millisecond clock used by [`time_get_time`].
pub fn set_time_get_time(value: DWORD) {
    WIN32_TIME.with(|c| c.set(Some(value)));
}
/// TODO(port): `timeBeginPeriod`.
pub fn time_begin_period(_period: UINT) {}
/// TODO(port): `timeEndPeriod`.
pub fn time_end_period(_period: UINT) {}

/// TODO(port): `GetLastError`.
#[must_use]
pub fn get_last_error() -> DWORD {
    WIN32_LAST_ERROR.with(|c| c.get())
}
/// Sets the fake value returned by [`get_last_error`].
pub fn set_last_error(value: DWORD) {
    WIN32_LAST_ERROR.with(|c| c.set(value));
}

/// `CreateMutex`: uses a process-wide abstract Unix socket on Linux so a
/// second instance detects `ERROR_ALREADY_EXISTS` without filesystem residue.
#[must_use]
pub fn create_mutex(
    _attributes: *const c_void,
    _initial_owner: BOOL,
    _name: *const c_char,
) -> HANDLE {
    WIN32_LAST_ERROR.with(|c| c.set(0));
    if let Some(handle) = WIN32_MUTEX.with(|c| c.get()) {
        return handle;
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::linux::net::SocketAddrExt;
        use std::os::unix::net::{SocketAddr, UnixListener};
        const ERROR_ALREADY_EXISTS: DWORD = 183;
        let mut guard = match INSTANCE_LOCK.lock() {
            Ok(guard) => guard,
            Err(_) => return std::ptr::null_mut(),
        };
        if guard.is_some() {
            set_last_error(ERROR_ALREADY_EXISTS);
            return &DUMMY_MUTEX as *const u8 as HANDLE;
        }
        let addr = match SocketAddr::from_abstract_name(b"Touhou Koumakyou App") {
            Ok(addr) => addr,
            Err(_) => return std::ptr::null_mut(),
        };
        match UnixListener::bind_addr(&addr) {
            Ok(listener) => {
                *guard = Some(listener);
                &DUMMY_MUTEX as *const u8 as HANDLE
            }
            Err(err) if err.kind() == std::io::ErrorKind::AddrInUse => {
                set_last_error(ERROR_ALREADY_EXISTS);
                &DUMMY_MUTEX as *const u8 as HANDLE
            }
            Err(_) => std::ptr::null_mut(),
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        &DUMMY_MUTEX as *const u8 as HANDLE
    }
}
/// Overrides the handle returned by [`create_mutex`]; null simulates failure.
pub fn set_mutex_handle(handle: HANDLE) {
    WIN32_MUTEX.with(|c| c.set(Some(handle)));
}

/// TODO(port): `SystemParametersInfo`.
pub fn system_parameters_info(
    _action: UINT,
    _param: UINT,
    _value: *mut c_void,
    _update: UINT,
) -> BOOL {
    TRUE
}
/// TODO(port): `PeekMessage`. No messages are queued in this translation.
#[must_use]
pub fn peek_message(
    _msg: *mut MSG,
    _window: HWND,
    _filter_min: UINT,
    _filter_max: UINT,
    _remove: UINT,
) -> BOOL {
    FALSE
}
/// TODO(port): `TranslateMessage`.
pub fn translate_message(_msg: *const MSG) {}
/// TODO(port): `DispatchMessage`.
pub fn dispatch_message(_msg: *const MSG) -> LRESULT {
    0
}
/// TODO(port): `ShowCursor`.
#[must_use]
pub fn show_cursor(_show: BOOL) -> i32 {
    0
}
/// TODO(port): `SetCursor`.
pub fn set_cursor(_cursor: HANDLE) -> HANDLE {
    std::ptr::null_mut()
}
/// TODO(port): `LoadCursor`.
#[must_use]
pub fn load_cursor(_instance: HINSTANCE, _name: usize) -> HANDLE {
    std::ptr::null_mut()
}
/// TODO(port): `GetStockObject`.
#[must_use]
pub fn get_stock_object(_object: i32) -> HANDLE {
    std::ptr::null_mut()
}
/// `WNDCLASS` field order (0x28 bytes on 32-bit Win32).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
#[expect(non_snake_case, reason = "Win32 SDK field names are kept verbatim")]
pub struct WndClass {
    pub style: UINT,
    pub lpfnWndProc: usize,
    pub cbClsExtra: i32,
    pub cbWndExtra: i32,
    pub hInstance: HINSTANCE,
    pub hIcon: HANDLE,
    pub hCursor: HANDLE,
    pub hbrBackground: HANDLE,
    pub lpszMenuName: *const c_char,
    pub lpszClassName: *const c_char,
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<WndClass>() == 0x28);

/// TODO(port): `RegisterClass`.
#[must_use]
pub fn register_class(_class: *const WndClass) -> u16 {
    0
}
/// TODO(port): `CreateWindow`; returns a stable dummy handle.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn create_window(
    _class: *const c_char,
    _title: *const c_char,
    _style: DWORD,
    _x: i32,
    _y: i32,
    _width: i32,
    _height: i32,
    _parent: HWND,
    _menu: HANDLE,
    _instance: HINSTANCE,
    _param: *mut c_void,
) -> HWND {
    &DUMMY_WINDOW as *const u8 as HWND
}
/// TODO(port): `ShowWindow`.
pub fn show_window(_window: HWND, _command: i32) -> BOOL {
    FALSE
}
/// TODO(port): `MoveWindow`.
pub fn move_window(_window: HWND, _x: i32, _y: i32, _w: i32, _h: i32, _repaint: BOOL) -> BOOL {
    FALSE
}
/// TODO(port): `DestroyWindow`.
pub fn destroy_window(_window: HWND) -> BOOL {
    FALSE
}
/// TODO(port): `GetSystemMetrics`.
#[must_use]
pub fn get_system_metrics(_index: i32) -> i32 {
    0
}

/// TODO(port): `Direct3DCreate8`. Returns a dummy interface by default.
#[must_use]
pub fn direct3d_create8(_version: UINT) -> Option<Box<D3dInterfaceShim>> {
    Some(Box::new(
        D3D_IFACE.with(|c| c.get().unwrap_or_default()),
    ))
}
/// Overrides the interface returned by [`direct3d_create8`].
pub fn set_d3d_interface(iface: Option<D3dInterfaceShim>) {
    D3D_IFACE.with(|c| c.set(iface));
}

/// Reads live Wayland keyboard bits OR'd with plug-and-play Linux gamepad
/// bits (or the test override when set via [`set_controller_input`]).
#[must_use]
pub fn controller_get_input() -> u16 {
    let overridden = CONTROLLER_INPUT.with(|c| c.get());
    if overridden != 0 {
        return overridden;
    }
    let mut bits = 0u16;
    #[cfg(feature = "platform")]
    if crate::platform::is_initialized() {
        bits |= crate::platform::raw_input_bits();
    }
    let (pad_x, pad_y) = super::supervisor::with_supervisor(|s| (s.cfg.pad_x_axis, s.cfg.pad_y_axis));
    bits |= super::controller::poll_input_bits(controller_mapping(), pad_x, pad_y);
    bits
}
/// Sets the fake button mask returned by [`controller_get_input`].
pub fn set_controller_input(value: u16) {
    CONTROLLER_INPUT.with(|c| c.set(value));
}
/// Returns the live 32-button state array (`0x80` when pressed) from connected
/// Linux gamepads, matching `Controller::GetControllerState`.
#[must_use]
pub fn controller_get_state() -> [u8; 32] {
    super::controller::poll_raw_button_state()
}
/// Returns the button count of the connected Linux gamepad (`0` if none),
/// matching `Controller::GetJoystickCaps`.
#[must_use]
pub fn controller_get_joystick_caps() -> u16 {
    super::controller::joystick_caps()
}
/// `Controller::ResetKeyboard`.
pub fn controller_reset_keyboard() {}

// ---------------------------------------------------------------------------
// Game objects whose modules are not reachable from `src/lib.rs` yet.
// ---------------------------------------------------------------------------

/// Bridge to the real `MidiOutput` in `crate::sound::midi_output`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct MidiOutputShim {
    pub last_file_idx: u32,
    pub fade_out_ms: f32,
}

impl MidiOutputShim {
    pub fn read_file_data(&mut self, idx: u32, path: &str) {
        self.last_file_idx = idx;
        let _ = crate::sound::midi_output::with_midi_output_or_init(|m| {
            m.ReadFileData(idx as usize, path)
        });
    }
    pub fn play_file(&mut self, idx: i32) {
        self.last_file_idx = idx as u32;
        if idx >= 0 {
            let _ = crate::sound::midi_output::with_midi_output_or_init(|m| {
                m.PlayFile(idx as usize)
            });
        }
    }
    pub fn load_and_play(&mut self, path: &str) {
        let _ = crate::sound::midi_output::with_midi_output_or_init(|m| m.LoadAndPlay(path));
    }
    pub fn stop_playback(&mut self) {
        let _ = crate::sound::midi_output::with_midi_output_or_init(|m| m.StopPlayback());
    }
    pub fn set_fade_out(&mut self, ms: f32) {
        self.fade_out_ms = ms;
        let _ = crate::sound::midi_output::with_midi_output_or_init(|m| {
            m.SetFadeOut(ms.max(0.0) as u32)
        });
    }
    pub fn unprepare_header(&mut self, header: LPARAM) {
        if let Ok(slot) = usize::try_from(header) {
            let _ =
                crate::sound::midi_output::with_midi_output_or_init(|m| m.UnprepareHeader(slot));
        }
    }
}

/// TODO(port): `SoundPlayer` from `SoundPlayer.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SoundPlayerShim {
    pub last_sound_id: i32,
    pub wav_loaded: BOOL,
    pub pos_loaded: BOOL,
    pub bgm_fade_seconds: f32,
}

#[allow(non_snake_case)]
impl SoundPlayerShim {
    pub fn UpdateFades(&mut self) {
        crate::sound::sound_player::with_sound_player(|p| p.UpdateFades());
    }
    pub fn LoadSounds(&mut self) {
        let _ = crate::sound::sound_player::with_sound_player(|p| p.LoadSounds());
    }
    pub fn Initialize(&mut self, window: HWND) {
        let _ = crate::sound::sound_player::with_sound_player(|p| p.Initialize(window));
    }
    pub fn Release(&mut self) {
        let _ = crate::sound::sound_player::with_sound_player(|p| p.Release());
    }
    pub fn LoadBgm(&mut self, path: &str) -> BOOL {
        let res = crate::sound::sound_player::with_sound_player(|p| p.LoadBgm(path));
        self.wav_loaded = if res.is_success() { TRUE } else { FALSE };
        self.wav_loaded
    }
    pub fn LoadBgmLoop(&mut self, path: &str) -> i32 {
        let res = crate::sound::sound_player::with_sound_player(|p| p.LoadBgmLoop(path));
        self.pos_loaded = if res.is_success() { TRUE } else { FALSE };
        res as i32
    }
    pub fn PlayBgm(&mut self, is_looping: BOOL) {
        let _ = crate::sound::sound_player::with_sound_player(|p| p.PlayBgm(is_looping));
    }
    pub fn StopBgm(&mut self) {
        crate::sound::sound_player::with_sound_player(|p| p.StopBgm());
    }
    pub fn FadeOutBgm(&mut self, seconds: f32) {
        self.bgm_fade_seconds = seconds;
        crate::sound::sound_player::with_sound_player(|p| p.FadeOutBgm(seconds));
    }
    pub fn QueueSound(&mut self, id: i32, _unused: i32) {
        self.last_sound_id = id;
        crate::sound::sound_player::with_sound_player(|p| p.QueueSound(id, 0));
    }
    pub fn PlayQueuedSounds(&mut self) {
        crate::sound::sound_player::with_sound_player(|p| p.PlayQueuedSounds());
    }
}

/// Bridge to the real `SpriteEngine` in `crate::spriteengine`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct AnmManagerShim {
    pub last_anm: i32,
}

impl AnmManagerShim {
    pub fn ClearVertexFormat(&mut self) {
        crate::spriteengine::anm_manager(|m| m.ClearVertexFormat());
    }
    pub fn ClearSpriteData(&mut self) {
        crate::spriteengine::anm_manager(|m| m.ClearSpriteData());
    }
    pub fn ClearTexture(&mut self) {
        crate::spriteengine::anm_manager(|m| m.ClearTexture());
    }
    pub fn ClearColorOp(&mut self) {
        crate::spriteengine::anm_manager(|m| m.ClearColorOp());
    }
    pub fn ClearBlendMode(&mut self) {
        crate::spriteengine::anm_manager(|m| m.ClearBlendMode());
    }
    pub fn ClearZWrite(&mut self) {
        crate::spriteengine::anm_manager(|m| m.ClearZWrite());
    }
    pub fn setup_vertex_buffer(&mut self) {
        crate::spriteengine::anm_manager(|m| m.setup_vertex_buffer());
    }
    pub fn ReleaseVertexBuffer(&mut self) {
        crate::spriteengine::anm_manager(|m| m.ReleaseVertexBuffer());
    }
    pub fn release_current_surfaces(&mut self) {
        crate::spriteengine::anm_manager(|m| m.release_current_surfaces());
    }
    pub fn back_buffer_effects(&mut self) {
        crate::spriteengine::anm_manager(|m| m.back_buffer_effects());
    }
    pub fn LoadAnm(&mut self, idx: i32, path: &str, offset: i32) -> ZunResult {
        self.last_anm = idx;
        crate::spriteengine::anm_manager(|m| m.LoadAnm(idx, path, offset))
    }
    pub fn ReleaseAnm(&mut self, idx: i32) {
        crate::spriteengine::anm_manager(|m| m.ReleaseAnm(idx));
    }
    pub fn LoadSurface(&mut self, surface: i32, path: &str) -> ZunResult {
        crate::spriteengine::anm_manager(|m| m.LoadSurface(surface, path))
    }
    pub fn ReleaseSurface(&mut self, surface: i32) {
        crate::spriteengine::anm_manager(|m| m.ReleaseSurface(surface));
    }
    pub fn CopySurfaceToBackBuffer(
        &mut self,
        file: i32,
        src_x: i32,
        src_y: i32,
        dst_x: i32,
        dst_y: i32,
    ) {
        crate::spriteengine::anm_manager(|m| {
            m.CopySurfaceToBackBuffer(file, src_x, src_y, dst_x, dst_y)
        });
    }
}

/// TODO(port): `Player` from `Player.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct PlayerShim {
    pub unused: u8,
}
/// TODO(port): `BulletManager` from `BulletManager.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct BulletManagerShim {
    pub unused: u8,
}
/// TODO(port): `Gui` from `Gui.hpp` (the real port lives in `crate::gui`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GuiShim {
    pub unused: u8,
}
/// Bridge to the real `Stage` in `crate::stage`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct StageShim {
    pub sky_fog_color: crate::common::D3DCOLOR,
    pub sky_needs_setup: BOOL,
    pub song_paths: [&'static str; 8],
}

impl Default for StageShim {
    fn default() -> Self {
        Self {
            sky_fog_color: crate::core::COLOR_BLACK,
            sky_needs_setup: FALSE,
            song_paths: ["", "", "", "", "", "", "", ""],
        }
    }
}
thread_local! {
    static ANM_MANAGER: std::cell::RefCell<AnmManagerShim> =
        std::cell::RefCell::new(AnmManagerShim::default());
    static SOUND_PLAYER: std::cell::RefCell<SoundPlayerShim> =
        std::cell::RefCell::new(SoundPlayerShim::default());
    static MIDI_OUTPUT: std::cell::RefCell<MidiOutputShim> =
        std::cell::RefCell::new(MidiOutputShim::default());
    static STAGE: std::cell::RefCell<StageShim> = std::cell::RefCell::new(StageShim::default());
}

pub fn anm_manager<R>(f: impl FnOnce(&mut AnmManagerShim) -> R) -> R {
    ANM_MANAGER.with(|cell| f(&mut cell.borrow_mut()))
}
pub fn sound_player<R>(f: impl FnOnce(&mut SoundPlayerShim) -> R) -> R {
    SOUND_PLAYER.with(|cell| f(&mut cell.borrow_mut()))
}
pub fn midi_output<R>(f: impl FnOnce(&mut MidiOutputShim) -> R) -> R {
    MIDI_OUTPUT.with(|cell| f(&mut cell.borrow_mut()))
}
pub fn stage<R>(f: impl FnOnce(&mut StageShim) -> R) -> R {
    let (sky_fog_color, sky_needs_setup) =
        crate::stage::with_stage(|real| (real.sky.fog_color, real.sky_needs_setup as BOOL));
    let (result, new_sky_needs_setup) = STAGE.with(|cell| {
        let mut shim = cell.borrow_mut();
        shim.sky_fog_color = sky_fog_color;
        shim.sky_needs_setup = sky_needs_setup;
        let result = f(&mut shim);
        (result, (shim.sky_needs_setup != FALSE) as i8)
    });
    crate::stage::with_stage(|real| {
        real.sky_needs_setup = new_sky_needs_setup;
    });
    result
}

/// Reads `std_file->songPaths[idx]` from the live `Stage`.
#[must_use]
pub fn stage_song_path(idx: usize) -> String {
    crate::stage::with_stage(|stg| {
        let Some(header) = stg.std_header() else {
            return String::new();
        };
        let Some(bytes) = header.song_paths.get(idx) else {
            return String::new();
        };
        let len = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        String::from_utf8_lossy(&bytes[..len]).into_owned()
    })
}
/// Delegates to the real `EnemyScripts` in `src/enemyscript.rs` so the
/// stage's enemy scripts and the enemy manager share one loaded ECL file.
pub fn ecl_manager<R>(f: impl FnOnce(&mut crate::enemyscript::EnemyScripts) -> R) -> R {
    crate::combat::ecl_manager::ecl_manager(f)
}

// ---------------------------------------------------------------------------
// Chain-registration shims. The modules that own these managers are either
// already available through `lib.rs` (delegated to below) or still being
// ported (inert stand-ins, marked TODO(port)).
// ---------------------------------------------------------------------------

/// Delegates to `MainMenu_RegisterChain` in `src/mainmenu.rs`.
pub fn main_menu_register_chain(from_replay: BOOL) -> ZunResult {
    crate::mainmenu::SetUpTitleScene(from_replay)
}
/// Delegates to `ResultScreen_RegisterChain` in `src/resultscreen.rs`.
pub fn result_screen_register_chain(from_game: bool) -> ZunResult {
    crate::resultscreen::ResultScreen::RegisterChain(from_game as BOOL)
}
/// Delegates to `Ending_RegisterChain` in `src/ending.rs`.
pub fn ending_register_chain() -> ZunResult {
    crate::ending::Ending::RegisterChain()
}
/// Delegates to `Stage_RegisterChain` in `src/player.rs`.
pub fn stage_register_chain(stage: i32) -> ZunResult {
    crate::stage::Stage_RegisterChain(stage as u32)
}
/// Delegates to `Stage_CutChain` in `src/player.rs`.
pub fn stage_cut_chain() {
    crate::stage::Stage_CutChain();
}
/// Delegates to `Player_RegisterChain` in `src/player.rs`.
pub fn player_register_chain(unk: u8) -> ZunResult {
    crate::player::RegisterChain(unk)
}
/// Delegates to `Player_CutChain` in `src/player.rs`.
pub fn player_cut_chain() {
    crate::player::RemoveChain();
}
/// Delegates to `BulletManager::RegisterChain` in `src/bullet.rs`.
///
/// The C string must stay alive only for the duration of this call: the
/// bullet manager stores the raw pointer but never dereferences it after
/// registration (its `added_callback` runs synchronously here).
pub fn bullet_manager_register_chain(anm_path: &str) -> ZunResult {
    let path = to_c_string(anm_path).unwrap_or_default();
    crate::combat::bullet::RegisterChain(path.as_ptr())
}
/// Delegates to `BulletManager::RemoveChain` in `src/bullet.rs`.
pub fn bullet_manager_cut_chain() {
    crate::combat::bullet::RemoveChain();
}
/// Delegates to `EnemyManager::RegisterChain` in `src/enemy.rs`.
///
/// The two paths are dereferenced only by the synchronous `added_callback`
/// invoked from inside `register_chain`, so the `CString`s only need to live
/// for the duration of this call.
pub fn enemy_manager_register_chain(anm1: Option<&str>, anm2: Option<&str>) -> ZunResult {
    crate::combat::enemy_manager::RegisterChain(anm1, anm2)
}
/// Delegates to `EnemyManager::RemoveChain` in `src/enemy.rs`.
pub fn enemy_manager_cut_chain() {
    crate::combat::enemy_manager::RemoveChain();
}
/// Delegates to `TextHelper_CreateTextBuffer` in `src/textsurface.rs`.
pub fn text_helper_create_text_buffer() {
    crate::textsurface::TextHelper_CreateTextBuffer();
}
/// Delegates to `TextHelper_ReleaseTextBuffer` in `src/textsurface.rs`.
pub fn text_helper_release_text_buffer() {
    crate::textsurface::TextHelper_ReleaseTextBuffer();
}

pub fn ascii_manager_register_chain() -> ZunResult {
    crate::ascii::ascii_manager_register_chain()
}
pub fn ascii_manager_cut_chain() {
    crate::ascii::ascii_manager_cut_chain();
}
pub fn gui_register_chain() -> ZunResult {
    crate::gui::gui_register_chain()
}
pub fn gui_cut_chain() {
    crate::gui::gui_cut_chain();
}
pub fn MusicRoomRegisterChain() -> ZunResult {
    crate::musicscreen::RegisterChain()
}
pub fn effect_manager_register_chain() -> ZunResult {
    crate::effect_manager::effect_manager_register_chain()
}
pub fn effect_manager_cut_chain() {
    crate::effect_manager::effect_manager_cut_chain();
}
pub fn ClearViewport(color: crate::common::D3DCOLOR) {
    crate::screeneffect::ClearViewport(color);
}
pub fn screen_effect_fade_out(duration: u32, color: crate::common::D3DCOLOR) {
    let _ = crate::screeneffect::screen_effect_fade_out(duration, color);
}
pub fn replay_register_chain(mode: i32, path: &str) -> ZunResult {
    crate::replay::ReplayManager::RegisterChain(mode, path)
}
pub fn SaveReplay(path: &str, name: &[u8]) {
    crate::replay::SaveReplay(path, name);
}

// ---------------------------------------------------------------------------
// Small C-string helpers.
// ---------------------------------------------------------------------------

/// Copies `src` into a fixed `char[N]`, NUL-terminating it (unbounded `strcpy`
/// in the original is capped here so hostile input cannot overflow).
pub fn copy_c_string<const N: usize>(dst: &mut [c_char; N], src: &str) {
    let bytes = src.as_bytes();
    let limit = bytes.len().min(N.saturating_sub(1));
    for (slot, byte) in dst[..limit].iter_mut().zip(bytes[..limit].iter()) {
        *slot = *byte as c_char;
    }
    for slot in dst[limit..].iter_mut() {
        *slot = 0;
    }
}

/// Compares a fixed `char[N]` against a UTF-8 string, matching `strcmp == 0`.
#[must_use]
pub fn c_string_eq<const N: usize>(buf: &[c_char; N], src: &str) -> bool {
    let len = buf.iter().position(|&b| b == 0).unwrap_or(N);
    let src_bytes = src.as_bytes();
    len == src_bytes.len()
        && buf[..len]
            .iter()
            .zip(src_bytes.iter())
            .all(|(&a, &b)| a as u8 == b)
}

/// Converts a Rust string to an owned C string; `None` when it contains NUL.
#[must_use]
pub fn to_c_string(src: &str) -> Option<CString> {
    CString::new(src).ok()
}

/// `strrchr(path, '.')` style extension replacement. Returns `(wav, pos)`.
#[must_use]
pub fn audio_paths(path: &str) -> (String, String) {
    let stem = match path.rfind('.') {
        Some(idx) => &path[..idx],
        None => path,
    };
    (format!("{stem}.wav"), format!("{stem}.pos"))
}

// ---------------------------------------------------------------------------
// Controller mapping global (`g_ControllerMapping`).
// ---------------------------------------------------------------------------

thread_local! {
    static G_CONTROLLER_MAPPING: Cell<crate::core::ControllerMapping> =
        const { Cell::new(super::controller::default_xbox_mapping()) };
}

#[must_use]
pub fn controller_mapping() -> crate::core::ControllerMapping {
    G_CONTROLLER_MAPPING.with(Cell::get)
}

pub fn set_controller_mapping(mapping: crate::core::ControllerMapping) {
    G_CONTROLLER_MAPPING.with(|c| c.set(mapping));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_game_title_matches_required_unicode() {
        let title = crate::GAME_TITLE;
        assert_eq!(
            title,
            "東方紅魔郷　～ the Embodiment of Scarlet Devil."
        );
        let chars: Vec<char> = title.chars().collect();
        assert_eq!(chars[5], '　');
        assert_eq!(chars[6], '\u{FF5E}');
        assert_eq!(chars[7], ' ');
        assert!(title.ends_with('.'));
        assert_eq!(WINDOW_TITLE, title);
    }

    #[test]
    fn d3d_constants_and_layouts() {
        assert_eq!(std::mem::size_of::<D3dCaps>(), 0xc0);
        #[cfg(target_pointer_width = "32")]
        assert_eq!(std::mem::size_of::<D3dPresentParameters>(), 0x38);
        #[cfg(target_pointer_width = "64")]
        assert_eq!(std::mem::size_of::<D3dPresentParameters>(), 0x40);
        assert_eq!(std::mem::size_of::<DidevCaps>(), 0x3c);
        assert_eq!(D3DFMT_R5G6B5, 23);
        assert_eq!(D3DSWAPEFFECT_FLIP, 2);
        assert_eq!(D3DCLEAR_ZBUFFER, 2);
        assert_eq!(D3DCMP_GREATEREQUAL, 7);
        assert_eq!(D3DFOG_LINEAR, 3);
        assert_eq!(D3DTSS_MIPFILTER, 18);
        assert_eq!(D3DTSS_MAGFILTER, 16);
        assert_eq!(D3DTSS_MINFILTER, 17);
        assert_eq!(D3DTSS_ADDRESSU, 13);
        assert_eq!(D3DTSS_ADDRESSV, 14);
        assert_eq!(D3DTSS_ADDRESSW, 25);
        assert_eq!(D3DTA_DIFFUSE, 0);
        assert_eq!(D3DTA_TFACTOR, 3);
        assert_eq!(D3DTEXF_LINEAR, 2);
        assert_eq!(DIPH_BYID, 2);
        assert_eq!(DIEDFL_ATTACHEDONLY, 1);
        assert_eq!(DIDFT_AXIS, 3);
        assert_eq!(DIDFT_ALL, 0);
        assert_eq!(DI8DEVCLASS_GAMECTRL, 4);
        assert_eq!(DIPROP_RANGE, 4);
        assert_eq!(DIPROPHEADER_SIZE, 16);
        let range = DipropRange::for_axis(0x0000_0101);
        assert_eq!(range.dwSize, std::mem::size_of::<DipropRange>() as DWORD);
        assert_eq!(range.dwHeaderSize, 16);
        assert_eq!(range.dwObj, 0x0000_0101);
        assert_eq!(range.dwHow, DIPH_BYID);
        assert_eq!((range.lMin, range.lMax), (-1000, 1000));
        assert_eq!(crate::common::SPI_GETSCREENSAVEACTIVE, 0x10);
        assert_eq!(crate::common::SPI_GETLOWPOWERACTIVE, 0x53);
        assert_eq!(crate::common::SPI_GETPOWEROFFACTIVE, 0x54);
        assert_eq!(crate::common::SPI_SETSCREENSAVEACTIVE, 0x11);
        assert_eq!(crate::common::SPI_SETLOWPOWERACTIVE, 0x55);
        assert_eq!(crate::common::SPI_SETPOWEROFFACTIVE, 0x56);
        assert_eq!(std::mem::offset_of!(DipropRange, dwObj), 8);
        assert_eq!(std::mem::offset_of!(DipropRange, dwHow), 12);
        const _: () = assert!(D3D_OK == 0);
        const _: () = assert!(D3DERR_DEVICENOTRESET < 0);
    }

    #[test]
    fn chain_elem_is_empty() {
        let elem = empty_chain_elem();
        assert!(elem.prev.is_null());
        assert!(elem.next.is_null());
        assert!(elem.callback.is_none());
    }

    #[test]
    fn c_string_helpers() {
        let mut buffer = [0 as c_char; 32];
        copy_c_string(&mut buffer, "data/title.anm");
        assert!(c_string_eq(&buffer, "data/title.anm"));
        assert!(!c_string_eq(&buffer, "data/other.anm"));
        copy_c_string(&mut buffer, &"x".repeat(64));
        assert_eq!(buffer[31], 0);
        assert!(to_c_string("ok\0bad").is_none());
    }

    #[test]
    fn audio_extension_replacement() {
        assert_eq!(
            audio_paths("bgm/th06_01.mid"),
            ("bgm/th06_01.wav".into(), "bgm/th06_01.pos".into())
        );
        assert_eq!(
            audio_paths("bgm/song"),
            ("bgm/song.wav".into(), "bgm/song.pos".into())
        );
    }

    #[test]
    fn device_shim_failure_branch_is_driveable() {
        let mut device = D3dDeviceShim::default();
        assert_eq!(device.present(), D3D_OK);
        device.present_result = -1;
        assert!(crate::common::failed(device.present()));
        device.test_cooperative_level_result = D3DERR_DEVICENOTRESET;
        assert_eq!(device.test_cooperative_level(), D3DERR_DEVICENOTRESET);
    }
}

}
pub mod supervisor {
//! `Supervisor.hpp` + `Supervisor.cpp` (1.02h).
//!
//! The supervisor owns the global configuration, frame timing, the PBG3
//! archives, the chain state machine and audio selection. Layouts are
//! `#[repr(C)]` with the original field order; Win32/DirectX/DirectInput and
//! the not-yet-ported game objects are no-op shims from [`super::shims`].

use std::ffi::{c_char, c_void};

use crate::common::{BOOL, D3DVIEWPORT8, D3DXMATRIX, DWORD, FALSE, HINSTANCE, HWND, TRUE};
use crate::core::{
    built_since, file_system, func_chain, set_count_frames_inputs_were_held, set_frame_input,
    set_read_file_size, ChainAddedCallback, ChainCallback, ChainCallbackResult,
    ChainDeletedCallback, ControllerMapping, ZunResult, BUILD_ORDER_102F, BUILD_ORDER_102G,
    GAME_VERSION,
};
use crate::archive::DatArchive;

use crate::gamemanager::GameManager;
use super::shims::{
    self, c_string_eq, copy_c_string, D3dCaps, D3dDeviceShim, D3dInterfaceShim,
    D3dPresentParameters, DidevCaps, DinputDeviceShim, DinputShim, DipropRange,
    MidiOutputShim,
};

static CONFIG_FROM_FILE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Whether the last [`Supervisor::load_config`] came from a valid on-disk file
/// rather than falling back to defaults.
#[must_use]
pub fn config_loaded_from_file() -> bool {
    CONFIG_FROM_FILE.load(std::sync::atomic::Ordering::Relaxed)
}

// ---------------------------------------------------------------------------
// Constants from Supervisor.hpp and the 1.02h i18n template.
// ---------------------------------------------------------------------------

/// `CONFIG_VERSION` for 1.02h (`GAME_VERSION`).
pub const CONFIG_VERSION: u32 = GAME_VERSION;
/// `REPLAY_VERSION` for 1.02h (`GAME_VERSION`).
pub const REPLAY_VERSION: u32 = GAME_VERSION;

pub const GAME_WINDOW_WIDTH: i32 = 640;
pub const GAME_WINDOW_HEIGHT: i32 = 480;
pub const GAME_REGION_POS_X: f32 = 32.0;
pub const GAME_REGION_POS_Y: f32 = 16.0;
pub const GAME_REGION_WIDTH: f32 = 384.0;
pub const GAME_REGION_HEIGHT: f32 = 448.0;
pub const GAME_REGION_POS_RIGHT: f32 = GAME_REGION_POS_X + GAME_REGION_WIDTH;
pub const GAME_REGION_POS_BOTTOM: f32 = GAME_REGION_POS_Y + GAME_REGION_HEIGHT;
pub const GAME_REGION_LEFT: f32 = 0.0;
pub const GAME_REGION_TOP: f32 = 0.0;
pub const GAME_REGION_RIGHT: f32 = GAME_REGION_LEFT + GAME_REGION_WIDTH;
pub const GAME_REGION_BOTTOM: f32 = GAME_REGION_TOP + GAME_REGION_HEIGHT;
pub const GAME_REGION_CENTER_X: f32 = (GAME_REGION_RIGHT - GAME_REGION_LEFT) / 2.0;
pub const GAME_REGION_CENTER_Y: f32 = (GAME_REGION_BOTTOM - GAME_REGION_TOP) / 2.0;

pub const DEFAULT_LIFE_COUNT: u8 = 2;
pub const DEFAULT_BOMB_COUNT: u8 = 3;

pub const IN_PBG3_INDEX: i32 = 0;
pub const MD_PBG3_INDEX: i32 = 1;
pub const ST_PBG3_INDEX: i32 = 2;
pub const TL_PBG3_INDEX: i32 = 3;
pub const CM_PBG3_INDEX: i32 = 4;
pub const ED_PBG3_INDEX: i32 = 5;
pub const PBG3_ARCHIVE_COUNT: usize = 16;
pub const PBG3_ARCHIVE_NAME_LEN: usize = 32;

const GWL_HINSTANCE: i32 = -6;

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MusicMode {
    Off = 0,
    Wav = 1,
    Midi = 2,
}

impl MusicMode {
    #[must_use]
    pub const fn from_raw(value: u8) -> Self {
        match value {
            1 => Self::Wav,
            2 => Self::Midi,
            _ => Self::Off,
        }
    }
}

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SupervisorState {
    Init = 0,
    MainMenu = 1,
    GameManager = 2,
    NextStage = 3,
    ExitSuccess = 4,
    ExitError = 5,
    ResultScreen = 6,
    ResultScreenFromGame = 7,
    MainMenuReplay = 8,
    MusicRoom = 9,
    Ending = 10,
}

impl SupervisorState {
    #[must_use]
    pub const fn try_from_raw(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::Init),
            1 => Some(Self::MainMenu),
            2 => Some(Self::GameManager),
            3 => Some(Self::NextStage),
            4 => Some(Self::ExitSuccess),
            5 => Some(Self::ExitError),
            6 => Some(Self::ResultScreen),
            7 => Some(Self::ResultScreenFromGame),
            8 => Some(Self::MainMenuReplay),
            9 => Some(Self::MusicRoom),
            10 => Some(Self::Ending),
            _ => None,
        }
    }

    #[must_use]
    pub const fn from_raw(value: i32) -> Self {
        match Self::try_from_raw(value) {
            Some(state) => state,
            None => Self::Init,
        }
    }
}

// Bit positions of `GameConfigOpts`; the original has twenty unnamed bits.
pub(super) const OPT_USE_SW_TEXTURE_BLENDING: u32 = 0;
const OPT_DONT_USE_VERTEX_BUF: u32 = 1;
const OPT_FORCE_16BIT_COLOR_MODE: u32 = 2;
const OPT_CLEAR_BACKBUFFER_ON_REFRESH: u32 = 3;
const OPT_DISPLAY_MINIMUM_GRAPHICS: u32 = 4;
const OPT_SUPPRESS_GOROUD_SHADING: u32 = 5;
pub(crate) const OPT_DISABLE_DEPTH_TEST: u32 = 6;
const OPT_FORCE_60FPS: u32 = 7;
pub(crate) const OPT_DISABLE_COLOR_COMPOSITING: u32 = 8;
const OPT_REFERENCE_RASTERIZER_MODE: u32 = 9;
const OPT_DISABLE_FOG: u32 = 10;
const OPT_DONT_USE_DIRECT_INPUT: u32 = 11;

/// `struct GameConfigOpts` — a packed `u32` bitfield.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GameConfigOpts {
    pub bits: u32,
}

impl GameConfigOpts {
    #[must_use]
    pub const fn get(self, bit: u32) -> BOOL {
        ((self.bits >> bit) & 1) as BOOL
    }
    pub fn set(&mut self, bit: u32, value: BOOL) {
        let mask = 1u32 << bit;
        if value != FALSE {
            self.bits |= mask;
        } else {
            self.bits &= !mask;
        }
    }

    #[must_use]
    pub const fn use_sw_texture_blending(self) -> BOOL {
        self.get(OPT_USE_SW_TEXTURE_BLENDING)
    }
    #[must_use]
    pub const fn dont_use_vertex_buf(self) -> BOOL {
        self.get(OPT_DONT_USE_VERTEX_BUF)
    }
    #[must_use]
    pub const fn force_16bit_color_mode(self) -> BOOL {
        self.get(OPT_FORCE_16BIT_COLOR_MODE)
    }
    #[must_use]
    pub const fn clear_back_buffer_on_refresh(self) -> BOOL {
        self.get(OPT_CLEAR_BACKBUFFER_ON_REFRESH)
    }
    #[must_use]
    pub const fn display_minimum_graphics(self) -> BOOL {
        self.get(OPT_DISPLAY_MINIMUM_GRAPHICS)
    }
    #[must_use]
    pub const fn suppress_gouroud_shading(self) -> BOOL {
        self.get(OPT_SUPPRESS_GOROUD_SHADING)
    }
    #[must_use]
    pub const fn disable_depth_test(self) -> BOOL {
        self.get(OPT_DISABLE_DEPTH_TEST)
    }
    #[must_use]
    pub const fn force_60fps(self) -> BOOL {
        self.get(OPT_FORCE_60FPS)
    }
    #[must_use]
    pub const fn disable_color_compositing(self) -> BOOL {
        self.get(OPT_DISABLE_COLOR_COMPOSITING)
    }
    #[must_use]
    pub const fn reference_rasterizer_mode(self) -> BOOL {
        self.get(OPT_REFERENCE_RASTERIZER_MODE)
    }
    #[must_use]
    pub const fn disable_fog(self) -> BOOL {
        self.get(OPT_DISABLE_FOG)
    }
    #[must_use]
    pub const fn dont_use_direct_input(self) -> BOOL {
        self.get(OPT_DONT_USE_DIRECT_INPUT)
    }
}

const _: () = assert!(std::mem::size_of::<GameConfigOpts>() == 0x4);

/// `struct GameConfiguration`, 1.02h layout (0x38 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct GameConfiguration {
    pub controller_mapping: ControllerMapping,
    /// Two implicit alignment bytes between `controllerMapping` and `version`.
    /// The C++ struct assignment copies them verbatim, so preserve them here.
    pub alignment_padding: [u8; 2],
    pub version: i32,
    pub life_count: u8,
    pub bomb_count: u8,
    pub color_mode_16bit: u8,
    pub music_mode: u8,
    pub play_sounds: u8,
    pub default_difficulty: u8,
    pub windowed: u8,
    /// 0 = fullspeed, 1 = 1/2 speed, 2 = 1/4 speed.
    pub frameskip_config: u8,
    pub pad_x_axis: i16,
    pub pad_y_axis: i16,
    /// Original `unreferenced_fields(0x10)` (fixed 16-byte padding on 32-bit x86).
    pub unreferenced: [u32; 4],
    pub opts: GameConfigOpts,
}

const _: () = assert!(std::mem::size_of::<GameConfiguration>() == 0x38);

impl GameConfiguration {
    #[must_use]
    pub const fn zeroed() -> Self {
        Self {
            controller_mapping: ControllerMapping {
                shoot_button: 0,
                bomb_button: 0,
                focus_button: 0,
                menu_button: 0,
                up_button: 0,
                down_button: 0,
                left_button: 0,
                right_button: 0,
                skip_button: 0,
            },
            alignment_padding: [0; 2],
            version: 0,
            life_count: 0,
            bomb_count: 0,
            color_mode_16bit: 0,
            music_mode: 0,
            play_sounds: 0,
            default_difficulty: 0,
            windowed: 0,
            frameskip_config: 0,
            pad_x_axis: 0,
            pad_y_axis: 0,
            unreferenced: [0; 4],
            opts: GameConfigOpts { bits: 0 },
        }
    }

    /// Decodes the 0x38-byte on-disk `th06.cfg` layout.
    #[must_use]
    pub fn from_bytes(data: &[u8]) -> Option<Self> {
        if data.len() < 0x38 {
            return None;
        }
        let i16_at = |off: usize| i16::from_le_bytes([data[off], data[off + 1]]);
        let u32_at = |off: usize| {
            u32::from_le_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]])
        };
        Some(Self {
            controller_mapping: ControllerMapping {
                shoot_button: i16_at(0x00),
                bomb_button: i16_at(0x02),
                focus_button: i16_at(0x04),
                menu_button: i16_at(0x06),
                up_button: i16_at(0x08),
                down_button: i16_at(0x0a),
                left_button: i16_at(0x0c),
                right_button: i16_at(0x0e),
                skip_button: i16_at(0x10),
            },
            alignment_padding: [data[0x12], data[0x13]],
            version: u32_at(0x14) as i32,
            life_count: data[0x18],
            bomb_count: data[0x19],
            color_mode_16bit: data[0x1a],
            music_mode: data[0x1b],
            play_sounds: data[0x1c],
            default_difficulty: data[0x1d],
            windowed: data[0x1e],
            frameskip_config: data[0x1f],
            pad_x_axis: i16_at(0x20),
            pad_y_axis: i16_at(0x22),
            unreferenced: [u32_at(0x24), u32_at(0x28), u32_at(0x2c), u32_at(0x30)],
            opts: GameConfigOpts {
                bits: u32_at(0x34),
            },
        })
    }

    /// Encodes the 0x38-byte on-disk `th06.cfg` layout.
    #[must_use]
    pub fn to_bytes(&self) -> [u8; 0x38] {
        let mut out = [0u8; 0x38];
        let write_i16 = |buf: &mut [u8], off: usize, v: i16| {
            buf[off..off + 2].copy_from_slice(&v.to_le_bytes());
        };
        let write_u32 = |buf: &mut [u8], off: usize, v: u32| {
            buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
        };
        write_i16(&mut out, 0x00, self.controller_mapping.shoot_button);
        write_i16(&mut out, 0x02, self.controller_mapping.bomb_button);
        write_i16(&mut out, 0x04, self.controller_mapping.focus_button);
        write_i16(&mut out, 0x06, self.controller_mapping.menu_button);
        write_i16(&mut out, 0x08, self.controller_mapping.up_button);
        write_i16(&mut out, 0x0a, self.controller_mapping.down_button);
        write_i16(&mut out, 0x0c, self.controller_mapping.left_button);
        write_i16(&mut out, 0x0e, self.controller_mapping.right_button);
        write_i16(&mut out, 0x10, self.controller_mapping.skip_button);
        out[0x12..0x14].copy_from_slice(&self.alignment_padding);
        write_u32(&mut out, 0x14, self.version as u32);
        out[0x18] = self.life_count;
        out[0x19] = self.bomb_count;
        out[0x1a] = self.color_mode_16bit;
        out[0x1b] = self.music_mode;
        out[0x1c] = self.play_sounds;
        out[0x1d] = self.default_difficulty;
        out[0x1e] = self.windowed;
        out[0x1f] = self.frameskip_config;
        write_i16(&mut out, 0x20, self.pad_x_axis);
        write_i16(&mut out, 0x22, self.pad_y_axis);
        write_u32(&mut out, 0x24, self.unreferenced[0]);
        write_u32(&mut out, 0x28, self.unreferenced[1]);
        write_u32(&mut out, 0x2c, self.unreferenced[2]);
        write_u32(&mut out, 0x30, self.unreferenced[3]);
        write_u32(&mut out, 0x34, self.opts.bits);
        out
    }

    /// The values written when the config file is missing or corrupted.
    pub fn set_defaults(&mut self, music_mode: MusicMode) {
        self.life_count = DEFAULT_LIFE_COUNT;
        self.bomb_count = DEFAULT_BOMB_COUNT;
        self.color_mode_16bit = 0xff;
        self.version = CONFIG_VERSION as i32;
        self.pad_x_axis = 600;
        self.pad_y_axis = 600;
        self.music_mode = music_mode as u8;
        self.play_sounds = 1;
        self.default_difficulty = crate::gamemanager::Difficulty::Normal as u8;
        self.windowed = 0;
        self.frameskip_config = 0;
        self.controller_mapping = shims::controller_mapping();
        self.opts = GameConfigOpts::default();
        self.opts.set(OPT_USE_SW_TEXTURE_BLENDING, TRUE);
    }
}

impl Default for GameConfiguration {
    fn default() -> Self {
        let mut this = Self::zeroed();
        this.set_defaults(MusicMode::Midi);
        this
    }
}

/// Mirrors the `if (lifeCount >= 5 || ...)` validation chain in `LoadConfig`.
#[must_use]
pub fn is_config_corrupt(cfg: &GameConfiguration, read_file_size: i32) -> bool {
    cfg.life_count >= 5
        || cfg.bomb_count >= 4
        || cfg.color_mode_16bit >= 2
        || cfg.music_mode >= 3
        || cfg.default_difficulty >= 5
        || cfg.play_sounds >= 2
        || cfg.windowed >= 2
        || cfg.frameskip_config >= 3
        || cfg.version != CONFIG_VERSION as i32
        || read_file_size != std::mem::size_of::<GameConfiguration>() as i32
}

/// Result of one input update (the four globals touched by `Supervisor_OnUpdate`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameInputState {
    pub previous: u16,
    pub current: u16,
    pub eighth: u16,
    pub held_count: u16,
}

/// Pure form of the input/repeat block at the top of `Supervisor_OnUpdate`.
#[must_use]
pub fn update_frame_input(
    old_current: u16,
    controller_input: u16,
    held_count: u16,
) -> FrameInputState {
    let previous = old_current;
    let current = controller_input;
    if previous == current {
        let eighth = if held_count >= 30 && held_count.is_multiple_of(8) {
            1
        } else {
            0
        };
        let base = if held_count >= 38 { 30 } else { held_count };
        FrameInputState {
            previous,
            current,
            eighth,
            held_count: base.wrapping_add(1),
        }
    } else {
        FrameInputState {
            previous,
            current,
            eighth: 0,
            held_count: 0,
        }
    }
}

/// Pure form of `Supervisor::TickTimer`.
pub fn tick_timer_with(
    framerate_multiplier: f32,
    game_speed: f32,
    frames: &mut i32,
    subframes: &mut f32,
) {
    if framerate_multiplier <= 0.99 {
        *subframes += game_speed;
        if *subframes >= 1.0 {
            *frames += 1;
            *subframes -= 1.0;
        }
    } else {
        *frames += 1;
    }
}

/// Pure form of `Timer::Increment`.
pub fn timer_increment_with(
    framerate_multiplier: f32,
    game_speed: f32,
    timer: &mut crate::core::Timer,
    value: i32,
) {
    if framerate_multiplier > 0.99 {
        timer.current = timer.current.wrapping_add(value);
    } else if value < 0 {
        timer_decrement_with(framerate_multiplier, game_speed, timer, -value);
    } else {
        timer.previous = timer.current;
        timer.sub_frame += game_speed * value as f32;
        while timer.sub_frame >= 1.0 {
            timer.current += 1;
            timer.sub_frame -= 1.0;
        }
    }
}

/// Pure form of `Timer::Decrement`.
pub fn timer_decrement_with(
    framerate_multiplier: f32,
    game_speed: f32,
    timer: &mut crate::core::Timer,
    value: i32,
) {
    if framerate_multiplier > 0.99 {
        timer.current = timer.current.wrapping_sub(value);
    } else if value < 0 {
        timer_increment_with(framerate_multiplier, game_speed, timer, -value);
    } else {
        timer.previous = timer.current;
        timer.sub_frame -= game_speed * value as f32;
        while timer.sub_frame < 0.0 {
            timer.current -= 1;
            timer.sub_frame += 1.0;
        }
    }
}

// ---------------------------------------------------------------------------
// Supervisor struct.
// ---------------------------------------------------------------------------

#[repr(C)]
pub struct Supervisor {
    pub h_instance: HINSTANCE,
    pub d3d_iface: Option<Box<D3dInterfaceShim>>,
    pub d3d_device: Option<Box<D3dDeviceShim>>,
    pub dinput_iface: Option<Box<DinputShim>>,
    pub keyboard: Option<Box<DinputDeviceShim>>,
    pub controller: Option<Box<DinputDeviceShim>>,
    pub controller_caps: DidevCaps,
    pub hwnd_game_window: HWND,
    pub view_matrix: D3DXMATRIX,
    pub projection_matrix: D3DXMATRIX,
    pub viewport: D3DVIEWPORT8,
    pub present_parameters: D3dPresentParameters,
    pub cfg: GameConfiguration,
    /// Present in 1.02g and later; not a default configuration.
    pub default_config: GameConfiguration,
    pub calc_count: i32,
    pub wanted_state: i32,
    pub cur_state: i32,
    pub prev_state: i32,
    /// Original `unreferenced_fields(0x4)`.
    pub unreferenced: [*mut c_void; 1],
    pub force_redraw_frames: i32,
    pub is_in_ending: BOOL,
    pub vsync_enabled: BOOL,
    pub last_frame_time: i32,
    pub game_speed: f32,
    pub framerate_multiplier: f32,
    pub midi_output: Option<Box<MidiOutputShim>>,
    pub effective_total_frame_time: f32,
    pub target_total_frame_time: f32,
    pub pbg3_archives: [Option<Box<DatArchive>>; PBG3_ARCHIVE_COUNT],
    pub pbg3_archive_names: [[c_char; PBG3_ARCHIVE_NAME_LEN]; PBG3_ARCHIVE_COUNT],
    pub has_d3d_hardware_vertex_processing: u8,
    pub lockable_backbuffer: u8,
    pub color_mode_16_bits: u8,
    /// Original `alignment_padding(0x1)`.
    pub alignment_padding: [u8; 1],
    pub startup_time_before_menu_music: u32,
    pub d3d_caps: D3dCaps,
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<Supervisor>() == 0x4d8);

impl Supervisor {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            h_instance: std::ptr::null_mut(),
            d3d_iface: None,
            d3d_device: None,
            dinput_iface: None,
            keyboard: None,
            controller: None,
            controller_caps: DidevCaps {
                dwSize: 0,
                dwFlags: 0,
                dwDevType: 0,
                dwAxes: 0,
                dwButtons: 0,
                dwPOV: 0,
                dwMinPollInterval: 0,
                dwMaxPollInterval: 0,
                dwReserved1: 0,
                dwReserved2: 0,
                dwFFSamplePeriod: 0,
                dwFFMinTimeResolution: 0,
                dwFirmwareRevision: 0,
                dwHardwareRevision: 0,
                dwFFDriverVersion: 0,
            },
            hwnd_game_window: std::ptr::null_mut(),
            view_matrix: D3DXMATRIX::identity(),
            projection_matrix: D3DXMATRIX::identity(),
            viewport: D3DVIEWPORT8 {
                x: 0,
                y: 0,
                width: 0,
                height: 0,
                minZ: 0.0,
                maxZ: 0.0,
            },
            present_parameters: D3dPresentParameters {
                BackBufferWidth: 0,
                BackBufferHeight: 0,
                BackBufferFormat: 0,
                BackBufferCount: 0,
                MultiSampleType: 0,
                MultiSampleQuality: 0,
                SwapEffect: 0,
                hDeviceWindow: std::ptr::null_mut(),
                Windowed: FALSE,
                EnableAutoDepthStencil: FALSE,
                AutoDepthStencilFormat: 0,
                Flags: 0,
                FullScreen_RefreshRateInHz: 0,
                FullScreen_PresentationInterval: 0,
            },
            cfg: GameConfiguration::zeroed(),
            default_config: GameConfiguration::zeroed(),
            calc_count: 0,
            wanted_state: 0,
            cur_state: 0,
            prev_state: 0,
            unreferenced: [std::ptr::null_mut()],
            force_redraw_frames: 0,
            is_in_ending: FALSE,
            vsync_enabled: FALSE,
            last_frame_time: 0,
            game_speed: 0.0,
            framerate_multiplier: 0.0,
            midi_output: None,
            effective_total_frame_time: 0.0,
            target_total_frame_time: 0.0,
            pbg3_archives: [const { None }; PBG3_ARCHIVE_COUNT],
            pbg3_archive_names: [[0; PBG3_ARCHIVE_NAME_LEN]; PBG3_ARCHIVE_COUNT],
            has_d3d_hardware_vertex_processing: 0,
            lockable_backbuffer: 0,
            color_mode_16_bits: 0,
            alignment_padding: [0],
            startup_time_before_menu_music: 0,
            d3d_caps: D3dCaps::zeroed(),
        }
    }

    #[must_use]
    pub const fn is_forced_60_fps(&self) -> BOOL {
        self.cfg.opts.force_60fps()
    }
    #[must_use]
    pub const fn is_reference_rasterizer_mode(&self) -> BOOL {
        self.cfg.opts.reference_rasterizer_mode()
    }
    #[must_use]
    pub const fn is_fog_disabled(&self) -> BOOL {
        self.cfg.opts.disable_fog()
    }
    #[must_use]
    pub const fn is_shading_disabled(&self) -> BOOL {
        self.cfg.opts.suppress_gouroud_shading()
    }
    #[must_use]
    pub const fn is_vertex_buffer_disabled(&self) -> BOOL {
        self.cfg.opts.dont_use_vertex_buf()
    }
    #[must_use]
    pub const fn is_16bit_color_mode(&self) -> BOOL {
        self.cfg.opts.force_16bit_color_mode()
    }
    #[must_use]
    pub const fn is_minimum_graphics_mode(&self) -> BOOL {
        self.cfg.opts.display_minimum_graphics()
    }
    #[must_use]
    pub const fn is_depth_test_disabled(&self) -> BOOL {
        self.cfg.opts.disable_depth_test()
    }
    #[must_use]
    pub const fn is_color_compositing_disabled(&self) -> BOOL {
        self.cfg.opts.disable_color_compositing()
    }
    #[must_use]
    pub const fn is_dinput_disabled(&self) -> BOOL {
        self.cfg.opts.dont_use_direct_input()
    }
    /// `clearBackBufferOnRefresh | displayMinimumGraphics` (bitwise OR).
    #[must_use]
    pub const fn should_force_backbuffer_clear(&self) -> BOOL {
        self.cfg.opts.clear_back_buffer_on_refresh() | self.cfg.opts.display_minimum_graphics()
    }
    /// `disableColorCompositing | useSwTextureBlending` (bitwise OR).
    #[must_use]
    pub const fn is_software_texturing(&self) -> BOOL {
        self.cfg.opts.disable_color_compositing() | self.cfg.opts.use_sw_texture_blending()
    }
    #[must_use]
    pub const fn is_hardware_blending_disabled(&self) -> BOOL {
        self.cfg.opts.use_sw_texture_blending()
    }
    #[must_use]
    pub const fn should_run_at_60fps(&self) -> BOOL {
        (built_since(BUILD_ORDER_102F)
            && self.is_forced_60_fps() != FALSE
            && self.vsync_enabled != FALSE) as BOOL
    }
    #[must_use]
    pub const fn is_windowed(&self) -> BOOL {
        self.cfg.windowed as BOOL
    }
    #[must_use]
    pub const fn is_not_loading_next_stage(&self) -> BOOL {
        (self.cur_state != SupervisorState::NextStage as i32) as BOOL
    }

    pub fn tick_timer(&self, frames: &mut i32, subframes: &mut f32) {
        tick_timer_with(
            self.framerate_multiplier,
            self.game_speed,
            frames,
            subframes,
        );
    }

    /// `Supervisor::ReleasePbg3` — the original double-releases the archive;
    /// here the destructor is called once and the slot is nulled twice.
    pub fn release_pbg3(&mut self, idx: i32) {
        if idx < 0 || idx as usize >= PBG3_ARCHIVE_COUNT {
            return;
        }
        let slot = idx as usize;
        if let Some(mut archive) = self.pbg3_archives[slot].take() {
            // TODO(port): the original calls Release() explicitly and the PBG3
            // destructor calls it again (double free). Only one release is done.
            archive.Release();
        }
    }

    /// `Supervisor::LoadPbg3`; returns `TRUE` on failure, like the original.
    pub fn load_pbg3(&mut self, idx: i32, filename: &str) -> BOOL {
        if idx < 0 || idx as usize >= PBG3_ARCHIVE_COUNT {
            return TRUE;
        }
        let slot = idx as usize;
        if self.pbg3_archives[slot].is_none()
            || !c_string_eq(&self.pbg3_archive_names[slot], filename)
        {
            self.release_pbg3(idx);
            let mut archive = Box::new(DatArchive::new());
            crate::debug_print!("{} open ...\n", filename);
            let resolved = crate::assets::resolve_path(filename);
            let path_name = resolved
                .as_deref()
                .and_then(std::path::Path::to_str)
                .unwrap_or(filename);
            let load_result = archive.Load(path_name);
            if load_result != FALSE {
                copy_c_string(&mut self.pbg3_archive_names[slot], filename);
                let ver_path = format!("ver{ver:04x}.dat", ver = GAME_VERSION);
                let res = archive.FindEntry(&ver_path);
                self.pbg3_archives[slot] = Some(archive);
                if res < 0 {
                    fatal(shims::ERR_WRONG_DATA_VERSION);
                    return TRUE;
                }
            } else {
                archive.Release();
            }
        }
        FALSE
    }

    /// `Supervisor::LoadConfig`. Zeroes `cfg`, reads the file, validates it,
    /// then writes the resulting configuration back to disk.
    pub fn load_config(&mut self, path: &str) -> ZunResult {
        self.cfg = GameConfiguration::zeroed();
        self.cfg.opts.set(OPT_USE_SW_TEXTURE_BLENDING, TRUE);

        let mut loaded_from_file = false;
        let bytes = file_system::open_path(path, TRUE);
        match bytes {
            Some(data) => {
                set_read_file_size(data.len() as i32);
                match GameConfiguration::from_bytes(&data) {
                    None => {
                        self.cfg.set_defaults(default_music_mode());
                        log(shims::ERR_CONFIG_CORRUPTED);
                    }
                    Some(parsed) => {
                        self.cfg = parsed;
                        if is_config_corrupt(&self.cfg, data.len() as i32) {
                            self.cfg.set_defaults(default_music_mode());
                            log(shims::ERR_CONFIG_CORRUPTED);
                        } else {
                            loaded_from_file = true;
                        }
                        // Keep the loaded mapping verbatim for on-disk parity;
                        // the Linux gamepad backend sanitizes legacy placeholder
                        // mappings at input-poll time.
                    }
                }
                shims::set_controller_mapping(self.cfg.controller_mapping);
            }
            None => {
                set_read_file_size(0);
                self.cfg.set_defaults(default_music_mode());
                log(shims::ERR_CONFIG_NOT_FOUND);
            }
        }
        CONFIG_FROM_FILE.store(
            loaded_from_file,
            std::sync::atomic::Ordering::Relaxed,
        );

        let opts = self.cfg.opts;
        if opts.dont_use_vertex_buf() != FALSE {
            log(shims::ERR_NO_VERTEX_BUFFER);
        }
        if opts.disable_fog() != FALSE {
            log(shims::ERR_NO_FOG);
        }
        if opts.force_16bit_color_mode() != FALSE {
            log(shims::ERR_USE_16BIT_TEXTURES);
        }
        if self.should_force_backbuffer_clear() != FALSE {
            log(shims::ERR_FORCE_BACKBUFFER_CLEAR);
        }
        if opts.display_minimum_graphics() != FALSE {
            log(shims::ERR_DONT_RENDER_ITEMS);
        }
        if opts.suppress_gouroud_shading() != FALSE {
            log(shims::ERR_NO_GOURAUD_SHADING);
        }
        if opts.disable_depth_test() != FALSE {
            log(shims::ERR_NO_DEPTH_TESTING);
        }
        if opts.force_60fps() != FALSE {
            log(shims::ERR_FORCE_60FPS_MODE);
            self.vsync_enabled = FALSE;
        }
        if opts.disable_color_compositing() != FALSE {
            log(shims::ERR_NO_TEXTURE_COLOR_COMPOSITING);
        }
        // Preserves the original duplicate condition (which tests the same
        // option twice and logs the windowed-mode message in that case).
        if opts.disable_color_compositing() != FALSE {
            log(shims::ERR_LAUNCH_WINDOWED);
        }
        if opts.reference_rasterizer_mode() != FALSE {
            log(shims::ERR_FORCE_REFERENCE_RASTERIZER);
        }
        if opts.dont_use_direct_input() != FALSE {
            log(shims::ERR_DO_NOT_USE_DIRECTINPUT);
        }

        let bytes = self.cfg.to_bytes();
        if file_system::write_data_to_file(path, &bytes) != 0 {
            crate::core::GAME_ERROR_CONTEXT.with(|ctx| {
                ctx.borrow_mut()
                    .fatal_fmt_str(shims::ERR_FILE_CANNOT_BE_EXPORTED, &[&path])
            });
            fatal(shims::ERR_FOLDER_HAS_WRITE_PROTECT_OR_DISK_FULL);
            return ZunResult::ZunError;
        }
        ZunResult::ZunSuccess
    }

    /// `Supervisor::ReadMidiFile`, with the original inverted return value.
    pub fn read_midi_file(&mut self, midi_file_idx: u32, path: &str) -> BOOL {
        if MusicMode::from_raw(self.cfg.music_mode) == MusicMode::Midi {
            if let Some(midi) = self.midi_output.as_deref_mut() {
                midi.read_file_data(midi_file_idx, path);
            }
            return FALSE;
        }
        TRUE
    }

    /// `Supervisor::PlayMidiFile`, with the original inverted return value.
    pub fn play_midi_file(&mut self, midi_file_idx: i32) -> BOOL {
        if MusicMode::from_raw(self.cfg.music_mode) == MusicMode::Midi {
            if let Some(midi) = self.midi_output.as_deref_mut() {
                midi.play_file(midi_file_idx);
            }
            return FALSE;
        }
        TRUE
    }

    pub fn setup_midi_playback(&self, _path: &str) -> ZunResult {
        match MusicMode::from_raw(self.cfg.music_mode) {
            MusicMode::Midi | MusicMode::Wav => ZunResult::ZunSuccess,
            MusicMode::Off => ZunResult::ZunError,
        }
    }

    /// `Supervisor::PlayAudio`; the original replaces the extension in-place.
    pub fn play_audio(&mut self, path: &str) -> ZunResult {
        crate::dsutil::output::audio_debug(format_args!(
            "Supervisor::play_audio({path}) music_mode={:?}",
            MusicMode::from_raw(self.cfg.music_mode)
        ));
        let (wav_path, pos_path) = shims::audio_paths(path);
        match MusicMode::from_raw(self.cfg.music_mode) {
            MusicMode::Midi => {
                if let Some(midi) = self.midi_output.as_deref_mut() {
                    midi.load_and_play(path);
                }
                ZunResult::ZunSuccess
            }
            MusicMode::Wav => {
                shims::sound_player(|player| {
                    player.LoadBgm(&wav_path);
                    if player.LoadBgmLoop(&pos_path) < ZunResult::ZunSuccess as i32 {
                        player.PlayBgm(FALSE);
                    } else {
                        player.PlayBgm(TRUE);
                    }
                });
                ZunResult::ZunSuccess
            }
            MusicMode::Off => ZunResult::ZunError,
        }
    }

    pub fn stop_audio(&mut self) -> ZunResult {
        crate::dsutil::output::audio_debug(format_args!(
            "Supervisor::stop_audio music_mode={:?}",
            MusicMode::from_raw(self.cfg.music_mode)
        ));
        match MusicMode::from_raw(self.cfg.music_mode) {
            MusicMode::Midi => {
                if let Some(midi) = self.midi_output.as_deref_mut() {
                    midi.stop_playback();
                }
                ZunResult::ZunSuccess
            }
            MusicMode::Wav => {
                shims::sound_player(|player| player.StopBgm());
                ZunResult::ZunSuccess
            }
            MusicMode::Off => ZunResult::ZunError,
        }
    }

    pub fn fade_out_music(&mut self, fade_out_seconds: f32) -> ZunResult {
        crate::dsutil::output::audio_debug(format_args!(
            "Supervisor::fade_out_music({fade_out_seconds}s) music_mode={:?}",
            MusicMode::from_raw(self.cfg.music_mode)
        ));
        match MusicMode::from_raw(self.cfg.music_mode) {
            MusicMode::Midi => {
                if let Some(midi) = self.midi_output.as_deref_mut() {
                    midi.set_fade_out(1000.0 * fade_out_seconds);
                }
                ZunResult::ZunSuccess
            }
            MusicMode::Wav => {
                let seconds = if self.game_speed == 0.0 || self.game_speed > 1.0 {
                    fade_out_seconds
                } else {
                    fade_out_seconds / self.game_speed
                };
                shims::sound_player(|player| player.FadeOutBgm(seconds));
                ZunResult::ZunSuccess
            }
            MusicMode::Off => ZunResult::ZunError,
        }
    }
}

impl Default for Supervisor {
    fn default() -> Self {
        Self::new()
    }
}

thread_local! {
    static G_SUPERVISOR: std::cell::RefCell<Supervisor> =
        const { std::cell::RefCell::new(Supervisor::new()) };
}

/// Applies `f` to the global `g_Supervisor`.
pub fn with_supervisor<R>(f: impl FnOnce(&mut Supervisor) -> R) -> R {
    G_SUPERVISOR.with(|cell| f(&mut cell.borrow_mut()))
}

/// Safe global wrapper for `Supervisor::PlayAudio` that drops `G_SUPERVISOR`
/// before calling into `MidiOutput` / `SoundPlayer` (both read supervisor config).
pub fn play_audio(path: &str) -> ZunResult {
    let (wav_path, pos_path) = shims::audio_paths(path);
    let (mode, mut midi) = with_supervisor(|s| {
        let mode = MusicMode::from_raw(s.cfg.music_mode);
        let midi = if mode == MusicMode::Midi {
            s.midi_output.take()
        } else {
            None
        };
        (mode, midi)
    });
    if let Some(m) = midi.as_deref_mut() {
        m.load_and_play(path);
    }
    if midi.is_some() {
        with_supervisor(|s| s.midi_output = midi);
    }
    match mode {
        MusicMode::Midi => ZunResult::ZunSuccess,
        MusicMode::Wav => {
            shims::sound_player(|player| {
                player.LoadBgm(&wav_path);
                if player.LoadBgmLoop(&pos_path) < ZunResult::ZunSuccess as i32 {
                    player.PlayBgm(FALSE);
                } else {
                    player.PlayBgm(TRUE);
                }
            });
            ZunResult::ZunSuccess
        }
        MusicMode::Off => ZunResult::ZunError,
    }
}

/// Safe global wrapper for `Supervisor::StopAudio`.
pub fn stop_audio() -> ZunResult {
    let (mode, mut midi) = with_supervisor(|s| {
        let mode = MusicMode::from_raw(s.cfg.music_mode);
        let midi = if mode == MusicMode::Midi {
            s.midi_output.take()
        } else {
            None
        };
        (mode, midi)
    });
    if let Some(m) = midi.as_deref_mut() {
        m.stop_playback();
    }
    if midi.is_some() {
        with_supervisor(|s| s.midi_output = midi);
    }
    match mode {
        MusicMode::Midi => ZunResult::ZunSuccess,
        MusicMode::Wav => {
            shims::sound_player(|player| player.StopBgm());
            ZunResult::ZunSuccess
        }
        MusicMode::Off => ZunResult::ZunError,
    }
}

/// Safe global wrapper for `Supervisor::FadeOutMusic`.
pub fn fade_out_music(fade_out_seconds: f32) -> ZunResult {
    let (mode, game_speed, mut midi) = with_supervisor(|s| {
        let mode = MusicMode::from_raw(s.cfg.music_mode);
        let midi = if mode == MusicMode::Midi {
            s.midi_output.take()
        } else {
            None
        };
        (mode, s.game_speed, midi)
    });
    if let Some(m) = midi.as_deref_mut() {
        m.set_fade_out(1000.0 * fade_out_seconds);
    }
    if midi.is_some() {
        with_supervisor(|s| s.midi_output = midi);
    }
    match mode {
        MusicMode::Midi => ZunResult::ZunSuccess,
        MusicMode::Wav => {
            let seconds = if game_speed == 0.0 || game_speed > 1.0 {
                fade_out_seconds
            } else {
                fade_out_seconds / game_speed
            };
            shims::sound_player(|player| player.FadeOutBgm(seconds));
            ZunResult::ZunSuccess
        }
        MusicMode::Off => ZunResult::ZunError,
    }
}

/// Safe global wrapper for `Supervisor::PlayMidiFile` (drops `G_SUPERVISOR`
/// around `MidiOutput` calls).
pub fn play_midi_file(midi_file_idx: i32) -> BOOL {
    let (is_midi, mut midi) = with_supervisor(|s| {
        let is_midi = MusicMode::from_raw(s.cfg.music_mode) == MusicMode::Midi;
        let midi = if is_midi { s.midi_output.take() } else { None };
        (is_midi, midi)
    });
    if is_midi {
        if let Some(m) = midi.as_deref_mut() {
            m.play_file(midi_file_idx);
        }
        if midi.is_some() {
            with_supervisor(|s| s.midi_output = midi);
        }
        return FALSE;
    }
    TRUE
}

/// Safe global wrapper for `Supervisor::ReadMidiFile` (drops `G_SUPERVISOR`
/// around `MidiOutput` calls).
pub fn read_midi_file(midi_file_idx: u32, path: &str) -> BOOL {
    let (is_midi, mut midi) = with_supervisor(|s| {
        let is_midi = MusicMode::from_raw(s.cfg.music_mode) == MusicMode::Midi;
        let midi = if is_midi { s.midi_output.take() } else { None };
        (is_midi, midi)
    });
    if is_midi {
        if let Some(m) = midi.as_deref_mut() {
            m.read_file_data(midi_file_idx, path);
        }
        if midi.is_some() {
            with_supervisor(|s| s.midi_output = midi);
        }
        return FALSE;
    }
    TRUE
}

/// Safe global wrapper for `Supervisor::SetupMidiPlayback`.
pub fn setup_midi_playback(path: &str) -> ZunResult {
    with_supervisor(|s| s.setup_midi_playback(path))
}

fn log(message: &str) {
    crate::core::GAME_ERROR_CONTEXT.with(|ctx| ctx.borrow_mut().log(message));
}
fn fatal(message: &str) {
    crate::core::GAME_ERROR_CONTEXT.with(|ctx| ctx.borrow_mut().fatal(message));
}
fn debug_print_str(message: &str) {
    crate::debug_print!("{}", message);
}

// ---------------------------------------------------------------------------
// Chain callbacks.
// ---------------------------------------------------------------------------

fn reinit_main_menu(from_replay: bool) -> Option<ChainCallbackResult> {
    with_supervisor(|s| {
        s.cur_state = SupervisorState::MainMenu as i32;
        d3d_device_discard(s);
    });
    let result = shims::main_menu_register_chain(if from_replay { TRUE } else { FALSE });
    if result.is_error() {
        Some(ChainCallbackResult::ExitGameSuccess)
    } else {
        None
    }
}

fn return_to_menu_from_game() -> Option<ChainCallbackResult> {
    GameManager::RemoveChain();
    with_supervisor(|s| {
        s.cur_state = SupervisorState::Init as i32;
    });
    shims::SaveReplay("", b"");
    reinit_main_menu(false)
}

fn d3d_device_discard(s: &mut Supervisor) {
    if let Some(dev) = s.d3d_device.as_deref_mut() {
        dev.resource_manager_discard_bytes(0);
    }
}

fn d3d_device_present_and_reset() {
    with_supervisor(|s| {
        let params = s.present_parameters;
        if let Some(dev) = s.d3d_device.as_deref_mut()
            && crate::common::failed(dev.present()) {
                let _ = dev.reset(&params);
            }
    });
}

fn update_input_state() {
    shims::sound_player(|player| player.UpdateFades());
    let state = update_frame_input(
        crate::core::cur_frame_input(),
        shims::controller_get_input(),
        crate::core::count_frames_inputs_were_held(),
    );
    set_frame_input(state.previous, state.current, state.eighth);
    set_count_frames_inputs_were_held(state.held_count);
}

/// The values used when a config file is missing or corrupt and the game has
/// to probe for the stage-1 WAV track before selecting the fallback music mode.
fn default_music_mode() -> MusicMode {
    if crate::assets::resolve_path("bgm/th06_01.wav").is_some() {
        MusicMode::Wav
    } else {
        debug_print_str(shims::ERR_NO_WAVE_FILE);
        MusicMode::Midi
    }
}

/// `Supervisor_OnUpdate` — the global state machine.
pub extern "C" fn supervisor_on_update(arg: *mut c_void) -> ChainCallbackResult {
    if arg.is_null() {
        return ChainCallbackResult::Continue;
    }
    update_input_state();

    // Verification-only direct state entry used by `verify_gameplay` to
    // exercise the real ending loader/script with real ED/TL assets without
    // replaying a full six-stage run. Normal runs never set this variable.
    if with_supervisor(|s| s.cur_state == -1)
        && std::env::var_os("TH06_VERIFY_START_ENDING").is_some()
    {
        crate::gamemanager::with_game_manager(|gm| {
            gm.difficulty = crate::gamemanager::Difficulty::Normal as i32;
            gm.character = 0;
            gm.shot_type = 0;
            gm.current_stage = crate::gamemanager::StageNumber::Stage6 as i32;
            gm.is_in_practice_mode = 0;
            gm.is_in_replay = FALSE;
            gm.continues_used = 0;
            gm.current_power = 0;
            gm.is_game_completed = 0;
        });
        with_supervisor(|s| {
            s.cur_state = SupervisorState::Ending as i32;
            s.wanted_state = s.cur_state;
        });
        if shims::ending_register_chain().is_error() {
            return ChainCallbackResult::ExitGameSuccess;
        }
        return ChainCallbackResult::Continue;
    }

    let transition = with_supervisor(|s| {
        if s.wanted_state != s.cur_state {
            s.prev_state = s.wanted_state;
            Some((s.wanted_state, s.cur_state))
        } else {
            None
        }
    });

    if let Some((wanted_raw, current_raw)) = transition {
        let wanted = SupervisorState::try_from_raw(wanted_raw);
        let current = SupervisorState::from_raw(current_raw);
        let early = match wanted {
            Some(SupervisorState::Init) => reinit_main_menu(false),
            Some(SupervisorState::MainMenu) => match current {
                SupervisorState::ExitSuccess => Some(ChainCallbackResult::ExitGameSuccess),
                SupervisorState::GameManager => {
                    if GameManager::RegisterChain().is_error() {
                        Some(ChainCallbackResult::ExitGameSuccess)
                    } else {
                        None
                    }
                }
                SupervisorState::ExitError => Some(ChainCallbackResult::ExitGameError),
                SupervisorState::ResultScreen => {
                    if shims::result_screen_register_chain(false).is_error() {
                        Some(ChainCallbackResult::ExitGameSuccess)
                    } else {
                        None
                    }
                }
                SupervisorState::MusicRoom => {
                    if shims::MusicRoomRegisterChain().is_error() {
                        Some(ChainCallbackResult::ExitGameSuccess)
                    } else {
                        None
                    }
                }
                SupervisorState::Ending => {
                    GameManager::RemoveChain();
                    if shims::ending_register_chain().is_error() {
                        Some(ChainCallbackResult::ExitGameSuccess)
                    } else {
                        None
                    }
                }
                _ => None,
            },
            Some(SupervisorState::ResultScreen) => match current {
                SupervisorState::ExitSuccess => Some(ChainCallbackResult::ExitGameSuccess),
                SupervisorState::MainMenu => {
                    with_supervisor(|s| s.cur_state = SupervisorState::Init as i32);
                    reinit_main_menu(false)
                }
                _ => None,
            },
            Some(SupervisorState::GameManager) => match current {
                SupervisorState::ExitSuccess => Some(ChainCallbackResult::ExitGameSuccess),
                SupervisorState::MainMenu => return_to_menu_from_game(),
                SupervisorState::ResultScreenFromGame => {
                    GameManager::RemoveChain();
                    if shims::result_screen_register_chain(true).is_error() {
                        Some(ChainCallbackResult::ExitGameSuccess)
                    } else {
                        None
                    }
                }
                SupervisorState::NextStage => {
                    GameManager::RemoveChain();
                    if GameManager::RegisterChain().is_error() {
                        Some(ChainCallbackResult::ExitGameSuccess)
                    } else if built_since(BUILD_ORDER_102G)
                        && with_supervisor(|s| s.cur_state == SupervisorState::MainMenu as i32)
                    {
                        return_to_menu_from_game()
                    } else {
                        with_supervisor(|s| s.cur_state = SupervisorState::GameManager as i32);
                        None
                    }
                }
                SupervisorState::MainMenuReplay => {
                    GameManager::RemoveChain();
                    with_supervisor(|s| s.cur_state = SupervisorState::Init as i32);
                    shims::SaveReplay("", b"");
                    with_supervisor(|s| {
                        s.cur_state = SupervisorState::MainMenu as i32;
                        d3d_device_discard(s);
                    });
                    if shims::main_menu_register_chain(TRUE).is_error() {
                        Some(ChainCallbackResult::ExitGameSuccess)
                    } else {
                        None
                    }
                }
                SupervisorState::Ending => {
                    GameManager::RemoveChain();
                    if shims::ending_register_chain().is_error() {
                        Some(ChainCallbackResult::ExitGameSuccess)
                    } else {
                        None
                    }
                }
                _ => None,
            },
            Some(SupervisorState::ResultScreenFromGame) => match current {
                SupervisorState::ExitSuccess => {
                    shims::SaveReplay("", b"");
                    Some(ChainCallbackResult::ExitGameSuccess)
                }
                SupervisorState::MainMenu => {
                    with_supervisor(|s| s.cur_state = SupervisorState::Init as i32);
                    shims::SaveReplay("", b"");
                    reinit_main_menu(false)
                }
                _ => None,
            },
            Some(SupervisorState::MusicRoom) => match current {
                SupervisorState::ExitSuccess => Some(ChainCallbackResult::ExitGameSuccess),
                SupervisorState::MainMenu => {
                    with_supervisor(|s| s.cur_state = SupervisorState::Init as i32);
                    reinit_main_menu(false)
                }
                _ => None,
            },
            Some(SupervisorState::Ending) => match current {
                SupervisorState::ExitSuccess => Some(ChainCallbackResult::ExitGameSuccess),
                SupervisorState::MainMenu => {
                    with_supervisor(|s| s.cur_state = SupervisorState::Init as i32);
                    reinit_main_menu(false)
                }
                SupervisorState::ResultScreenFromGame => {
                    if shims::result_screen_register_chain(true).is_error() {
                        Some(ChainCallbackResult::ExitGameSuccess)
                    } else {
                        None
                    }
                }
                _ => None,
            },
            Some(
                SupervisorState::NextStage
                | SupervisorState::ExitSuccess
                | SupervisorState::ExitError
                | SupervisorState::MainMenuReplay,
            )
            | None => None,
        };
        if let Some(result) = early {
            return result;
        }
        set_frame_input(0, 0, 0);
    }

    with_supervisor(|s| {
        s.wanted_state = s.cur_state;
        s.calc_count = s.calc_count.wrapping_add(1);
    });
    ChainCallbackResult::Continue
}

thread_local! {
    // C++ `static DWORD g_LastTime = timeGetTime();` initializes on the first
    // call, not to zero (which is the machine uptime on the first frame).
    static FPS_LAST_TIME: std::cell::Cell<Option<DWORD>> = const { std::cell::Cell::new(None) };
    static FPS_FRAMES: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    static LAST_FPS_TEXT: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// `DrawFpsCounter`, adapted from the original fps_disp sample.
pub fn draw_fps_counter() {
    let cur_time = shims::time_get_time();
    let last_time = FPS_LAST_TIME.with(|c| c.get().unwrap_or_else(|| {
        c.set(Some(cur_time));
        cur_time
    }));
    let frameskip = with_supervisor(|s| s.cfg.frameskip_config as u32);
    let frames = FPS_FRAMES.with(|c| {
        let value = c.get() + 1 + frameskip;
        c.set(value);
        value
    });
    // Preserve the original comparison order (`500 <= curTime - lastTime`).
    if 500u32 <= cur_time.wrapping_sub(last_time) {
        let elapsed = cur_time.wrapping_sub(last_time) as f32 / 1000.0;
        let fps = frames as f32 / elapsed;
        FPS_LAST_TIME.with(|c| c.set(Some(cur_time)));
        FPS_FRAMES.with(|c| c.set(0));
        LAST_FPS_TEXT.with(|cell| {
            *cell.borrow_mut() = format!("{fps:.2}fps");
        });
        let in_gameplay = crate::gamemanager::with_game_manager(|gm| gm.is_in_gameplay);
        if in_gameplay != 0 {
            with_supervisor(|s| {
                let frame_time = 60.0 / s.framerate_multiplier;
                s.target_total_frame_time += frame_time;
                if frame_time * 0.9 < fps {
                    s.effective_total_frame_time += frame_time;
                } else if frame_time * 0.7 < fps {
                    s.effective_total_frame_time += frame_time * 0.8;
                } else if fps > frame_time * 0.5 {
                    s.effective_total_frame_time += frame_time * 0.6;
                } else {
                    s.effective_total_frame_time += frame_time * 0.5;
                }
            });
        }
    }
    if with_supervisor(|s| s.is_in_ending == FALSE) {
        LAST_FPS_TEXT.with(|cell| {
            let text = cell.borrow();
            crate::ascii::with_ascii_manager(|am| {
                am.AddString(&crate::common::D3DXVECTOR3::new(512.0, 464.0, 0.0), &text);
            });
        });
    }
}

/// `Supervisor_OnDraw`.
pub extern "C" fn supervisor_on_draw(_arg: *mut c_void) -> ChainCallbackResult {
    shims::anm_manager(|anm| {
        anm.ClearVertexFormat();
        anm.ClearSpriteData();
        anm.ClearTexture();
        anm.ClearColorOp();
        anm.ClearBlendMode();
        anm.ClearZWrite();
    });
    draw_fps_counter();
    ChainCallbackResult::Continue
}

/// `EnumGameControllerDevicesCallback` for DirectInput. TODO(port): the shim
/// reports no attached devices, so the callback is never invoked in this build.
#[allow(dead_code)]
fn enum_game_controller_devices_callback(_device: *const c_void, s: &mut Supervisor) -> BOOL {
    if s.controller.is_none() {
        let mut device: Option<Box<DinputDeviceShim>> = None;
        let result = match s.dinput_iface.as_deref() {
            None => crate::common::E_FAIL,
            Some(dinput) => dinput.create_device(1, &mut device, std::ptr::null_mut()),
        };
        if crate::common::failed(result) {
            return TRUE;
        }
        s.controller = device;
        return FALSE;
    }
    TRUE
}

/// `EnumGameControllerObjectsCallback` — sets the axis range from -1000..1000.
#[allow(dead_code)]
fn enum_game_controller_objects_callback(object_type: DWORD, context: *mut c_void) -> BOOL {
    let _ = context;
    if object_type & shims::DIDFT_AXIS == 0 {
        return TRUE;
    }
    let range = DipropRange::for_axis(object_type);
    // TODO(port): DirectInput is a no-op shim, so SetProperty cannot fail.
    let _ = range;
    TRUE
}

fn release_dinput_device(device: &mut Option<Box<DinputDeviceShim>>) {
    if let Some(dev) = device.take() {
        dev.unacquire();
    }
}

/// `SetupDInput`; all Win32/DirectInput calls are documented no-ops.
pub fn setup_dinput(s: &mut Supervisor) -> ZunResult {
    let _h_inst = shims::get_window_long(s.hwnd_game_window, GWL_HINSTANCE);
    if built_since(BUILD_ORDER_102G) && s.is_dinput_disabled() != FALSE {
        return ZunResult::ZunError;
    }
    let mut dinput: Option<Box<DinputShim>> = None;
    if crate::common::failed(shims::direct_input8_create(
        std::ptr::null_mut(),
        shims::DIRECTINPUT_VERSION,
        std::ptr::null(),
        &mut dinput,
        std::ptr::null_mut(),
    )) {
        s.dinput_iface = None;
        log(shims::ERR_DIRECTINPUT_NOT_AVAILABLE);
        return ZunResult::ZunError;
    }
    s.dinput_iface = dinput;

    let mut keyboard: Option<Box<DinputDeviceShim>> = None;
    let create_res = match s.dinput_iface.as_deref() {
        Some(di) => di.create_device(shims::GUID_SYS_KEYBOARD, &mut keyboard, std::ptr::null_mut()),
        None => crate::common::E_FAIL,
    };
    if crate::common::failed(create_res) {
        release_dinput_interface(s);
        log(shims::ERR_DIRECTINPUT_NOT_AVAILABLE);
        return ZunResult::ZunError;
    }
    if keyboard.is_none() {
        release_dinput_interface(s);
        log(shims::ERR_DIRECTINPUT_NOT_AVAILABLE);
        return ZunResult::ZunError;
    }
    s.keyboard = keyboard;

    let data_format_res = s
        .keyboard
        .as_deref()
        .map_or(crate::common::E_FAIL, |kb| kb.set_data_format(std::ptr::null()));
    if crate::common::failed(data_format_res) {
        release_dinput_device(&mut s.keyboard);
        release_dinput_interface(s);
        log(shims::ERR_DIRECTINPUT_SETDATAFORMAT_NOT_AVAILABLE);
        return ZunResult::ZunError;
    }
    let coop_res = s.keyboard.as_deref().map_or(crate::common::E_FAIL, |kb| {
        kb.set_cooperative_level(
            s.hwnd_game_window,
            shims::DISCL_NONEXCLUSIVE | shims::DISCL_FOREGROUND | shims::DISCL_NOWINKEY,
        )
    });
    if crate::common::failed(coop_res) {
        release_dinput_device(&mut s.keyboard);
        release_dinput_interface(s);
        log(shims::ERR_DIRECTINPUT_SETCOOPERATIVELEVEL_NOT_AVAILABLE);
        return ZunResult::ZunError;
    }
    // Since 1.02 the original ignores the Acquire result.
    if let Some(kb) = s.keyboard.as_deref() {
        let _ = kb.acquire();
    }
    log(shims::ERR_DIRECTINPUT_INITIALIZED);

    // TODO(port): the no-op `EnumDevices` does not create a controller; keep
    // the callback registered so the original call sequence is visible.
    let s_ptr = s as *mut Supervisor as *mut c_void;
    if let Some(di) = s.dinput_iface.as_deref() {
        let _ = di.enum_devices(
            shims::DI8DEVCLASS_GAMECTRL,
            enum_game_controller_devices_callback as *const () as usize,
            s_ptr,
            shims::DIEDFL_ATTACHEDONLY,
        );
    }
    let hwnd = s.hwnd_game_window;
    if let Some(ctrl) = s.controller.as_deref() {
        let _ = ctrl.set_data_format(std::ptr::null());
        let _ = ctrl.set_cooperative_level(hwnd, shims::DISCL_EXCLUSIVE | shims::DISCL_FOREGROUND);
        s.controller_caps = DidevCaps::default();
        s.controller_caps.dwSize = std::mem::size_of::<DidevCaps>() as DWORD;
        ctrl.get_capabilities(&mut s.controller_caps);
        let _ = ctrl.enum_objects(
            enum_game_controller_objects_callback as *const () as usize,
            std::ptr::null_mut(),
            shims::DIDFT_ALL,
        );
        log(shims::ERR_PAD_FOUND);
    }
    ZunResult::ZunSuccess
}

fn release_dinput_interface(s: &mut Supervisor) {
    s.dinput_iface = None;
}

/// `Supervisor_AddedCallback`.
pub extern "C" fn supervisor_added_callback(_arg: *mut c_void) -> ZunResult {
    let failed_in = with_supervisor(|s| {
        for archive in s.pbg3_archives.iter_mut() {
            *archive = None;
        }
        s.load_pbg3(IN_PBG3_INDEX, shims::IN_DAT_FILE) != FALSE
    });
    if failed_in {
        return ZunResult::ZunError;
    }
    shims::anm_manager(|anm| {
        let _ = anm.LoadSurface(0, "data/title/th06logo.jpg");
        anm.CopySurfaceToBackBuffer(0, 0, 0, 0, 0);
    });
    d3d_device_present_and_reset();
    shims::anm_manager(|anm| anm.CopySurfaceToBackBuffer(0, 0, 0, 0, 0));
    d3d_device_present_and_reset();
    shims::anm_manager(|anm| anm.ReleaseSurface(0));

    let startup_time = shims::time_get_time();
    with_supervisor(|s| {
        s.startup_time_before_menu_music = startup_time;
        let _ = setup_dinput(s);
        s.midi_output = Some(Box::new(MidiOutputShim::default()));
    });
    // C++ calls `timeGetTime()` again for `g_Rng.Initialize`.
    crate::core::init_rng(shims::time_get_time() as u16);
    shims::sound_player(|player| player.LoadSounds());
    if shims::anm_manager(|anm| {
        anm.LoadAnm(
            crate::game::AnmFileIdx::AnmFileText as i32,
            "data/text.anm",
            crate::game::ANM_OFFSET_TEXT,
        )
    })
    .is_error()
    {
        return ZunResult::ZunError;
    }
    if shims::ascii_manager_register_chain().is_error() {
        log(shims::ERR_ASCIIMANAGER_INIT_FAILED);
        return ZunResult::ZunError;
    }
    with_supervisor(|s| s.force_redraw_frames = 0);
    shims::anm_manager(|anm| anm.setup_vertex_buffer());
    shims::text_helper_create_text_buffer();
    let failed_md = with_supervisor(|s| {
        s.release_pbg3(IN_PBG3_INDEX);
        s.load_pbg3(MD_PBG3_INDEX, shims::MD_DAT_FILE) != FALSE
    });
    if failed_md {
        return ZunResult::ZunError;
    }
    ZunResult::ZunSuccess
}

/// `Supervisor_DeletedCallback`.
pub extern "C" fn supervisor_deleted_callback(_arg: *mut c_void) -> ZunResult {
    shims::anm_manager(|anm| anm.ReleaseVertexBuffer());
    with_supervisor(|s| {
        for idx in 0..PBG3_ARCHIVE_COUNT as i32 {
            s.release_pbg3(idx);
        }
    });
    shims::anm_manager(|anm| anm.ReleaseAnm(0));
    shims::ascii_manager_cut_chain();
    shims::sound_player(|player| player.StopBgm());
    let midi = with_supervisor(|s| s.midi_output.take());
    if let Some(mut midi) = midi {
        midi.stop_playback();
    }
    shims::SaveReplay("", b"");
    shims::text_helper_release_text_buffer();
    with_supervisor(|s| {
        release_dinput_device(&mut s.keyboard);
        release_dinput_device(&mut s.controller);
        release_dinput_interface(s);
    });
    ZunResult::ZunSuccess
}

/// `Supervisor_RegisterChain`.
pub fn supervisor_register_chain() -> ZunResult {
    install_timer_hooks();
    with_supervisor(|s| {
        s.wanted_state = 0;
        s.cur_state = -1;
        s.calc_count = 0;
    });

    let chain_mgr = func_chain();
    let sentinel = std::ptr::dangling_mut::<c_void>();
    let calc = chain_mgr.create_elem_with(
        supervisor_on_update as ChainCallback,
        sentinel,
        Some(supervisor_added_callback as ChainAddedCallback),
        Some(supervisor_deleted_callback as ChainDeletedCallback),
    );
    if chain_mgr
        .add_to_calc_chain(calc, crate::core::TH_CHAIN_PRIO_CALC_SUPERVISOR)
        .is_error()
    {
        return ZunResult::ZunError;
    }

    let draw =
        chain_mgr.create_elem_with(supervisor_on_draw as ChainCallback, sentinel, None, None);
    let _ = chain_mgr.add_to_draw_chain(draw, crate::core::TH_CHAIN_PRIO_DRAW_SUPERVISOR);
    ZunResult::ZunSuccess
}

/// `Timer::Initialize` (the C++ version starts `previous` at -1).
pub fn timer_initialize(timer: &mut crate::core::Timer) {
    timer.previous = -1;
    timer.sub_frame = 0.0;
    timer.current = 0;
}

/// `Timer::Increment`, using the live supervisor's frame pacing settings.
pub fn timer_increment(timer: &mut crate::core::Timer, value: i32) {
    let (mult, speed) = with_supervisor(|s| (s.framerate_multiplier, s.game_speed));
    timer_increment_with(mult, speed, timer, value);
}

/// `Timer::Decrement`, using the live supervisor's frame pacing settings.
pub fn timer_decrement(timer: &mut crate::core::Timer, value: i32) {
    let (mult, speed) = with_supervisor(|s| (s.framerate_multiplier, s.game_speed));
    timer_decrement_with(mult, speed, timer, value);
}

/// Installs the supervisor's `Timer` hooks in the crate-root `timer` module.
pub fn install_timer_hooks() {
    fn tick(frames: &mut i32, subframes: &mut f32) {
        let (mult, speed) = with_supervisor(|s| (s.framerate_multiplier, s.game_speed));
        tick_timer_with(mult, speed, frames, subframes);
    }
    fn increment(timer: &mut crate::core::Timer, value: i32) {
        timer_increment(timer, value);
    }
    fn decrement(timer: &mut crate::core::Timer, value: i32) {
        timer_decrement(timer, value);
    }
    crate::core::set_tick_timer(tick);
    crate::core::set_timer_increment_hook(increment);
    crate::core::set_timer_decrement_hook(decrement);
}

#[cfg(test)]
mod tests {
    use std::mem::offset_of;

    use super::*;

    #[test]
    fn version_constants() {
        assert_eq!(CONFIG_VERSION, 0x0102);
        assert_eq!(REPLAY_VERSION, GAME_VERSION);
        assert_eq!(
            crate::replay::file_format::ReplayFileHeader::default().version,
            0x0102
        );
    }

    #[test]
    fn enum_discriminants() {
        assert_eq!(MusicMode::Off as i32, 0);
        assert_eq!(MusicMode::Wav as i32, 1);
        assert_eq!(MusicMode::Midi as i32, 2);
        assert_eq!(SupervisorState::Init as i32, 0);
        assert_eq!(SupervisorState::MainMenu as i32, 1);
        assert_eq!(SupervisorState::Ending as i32, 10);
        assert_eq!(
            SupervisorState::from_raw(8),
            SupervisorState::MainMenuReplay
        );
        assert_eq!(SupervisorState::from_raw(-1), SupervisorState::Init);
        assert_eq!(SupervisorState::try_from_raw(-1), None);
        assert_eq!(SupervisorState::try_from_raw(11), None);
        assert_eq!(
            SupervisorState::try_from_raw(7),
            Some(SupervisorState::ResultScreenFromGame)
        );
        assert_eq!(MusicMode::from_raw(99), MusicMode::Off);
    }

    #[test]
    fn config_roundtrip_preserves_alignment_padding() {
        let mut cfg = GameConfiguration::zeroed();
        cfg.alignment_padding = [0x12, 0x34];
        cfg.life_count = 3;
        cfg.opts.set(OPT_USE_SW_TEXTURE_BLENDING, TRUE);
        let bytes = cfg.to_bytes();
        assert_eq!(&bytes[0x12..0x14], &[0x12, 0x34]);
        let parsed = GameConfiguration::from_bytes(&bytes).expect("full config");
        assert_eq!(parsed.alignment_padding, [0x12, 0x34]);
        assert_eq!(parsed.life_count, 3);
        assert_eq!(parsed.opts, cfg.opts);
        assert_eq!(parsed.to_bytes(), bytes);
    }

    #[test]
    fn config_bitfields() {
        let mut opts = GameConfigOpts::default();
        assert_eq!(opts.use_sw_texture_blending(), FALSE);
        opts.set(OPT_USE_SW_TEXTURE_BLENDING, TRUE);
        opts.set(OPT_FORCE_60FPS, TRUE);
        assert_eq!(opts.use_sw_texture_blending(), TRUE);
        assert_eq!(opts.force_60fps(), TRUE);
        assert_eq!(opts.disable_fog(), FALSE);
        opts.set(OPT_FORCE_60FPS, FALSE);
        assert_eq!(opts.bits, 1);
    }

    #[test]
    fn config_corruption_checks() {
        let size = std::mem::size_of::<GameConfiguration>() as i32;
        let mut cfg = GameConfiguration::zeroed();
        cfg.set_defaults(MusicMode::Midi);
        // The default 0xff color mode is the original's "auto" marker and is
        // deliberately rejected by the validation chain on a subsequent load.
        assert!(is_config_corrupt(&cfg, size));
        cfg.color_mode_16bit = 0;
        assert!(!is_config_corrupt(&cfg, size));
        cfg.life_count = 5;
        assert!(is_config_corrupt(&cfg, size));
        cfg.life_count = 2;
        assert!(is_config_corrupt(&cfg, size - 1));
        assert!(!is_config_corrupt(&cfg, size));
    }

    #[test]
    fn input_repeat_helper() {
        let state = update_frame_input(0x0001, 0x0001, 29);
        assert_eq!(state.eighth, 0);
        assert_eq!(state.held_count, 30);
        let state = update_frame_input(1, 1, 32);
        assert_eq!(state.eighth, 1);
        let state = update_frame_input(1, 1, 38);
        assert_eq!(state.eighth, 0);
        assert_eq!(state.held_count, 31);
        let state = update_frame_input(1, 2, 38);
        assert_eq!(state.previous, 1);
        assert_eq!(state.current, 2);
        assert_eq!(state.held_count, 0);
    }

    #[test]
    fn frame_timing_helpers() {
        let mut frames = 5;
        let mut sub = 0.0;
        tick_timer_with(1.0, 1.0, &mut frames, &mut sub);
        assert_eq!(frames, 6);
        tick_timer_with(0.5, 0.5, &mut frames, &mut sub);
        assert_eq!(frames, 6);
        assert!((sub - 0.5).abs() < 1e-6);
        tick_timer_with(0.5, 0.5, &mut frames, &mut sub);
        assert_eq!(frames, 7);
        assert!(sub.abs() < 1e-6);
    }

    #[test]
    fn timer_helpers_respect_framerate_multiplier() {
        let mut timer = crate::core::Timer::new();
        timer.current = 10;
        timer_increment_with(1.0, 1.0, &mut timer, 3);
        assert_eq!(timer.current, 13);
        timer_increment_with(0.5, 1.0, &mut timer, 2);
        assert_eq!(timer.current, 15);
        assert!((timer.sub_frame - 0.0).abs() < 1e-6);
        timer_decrement_with(0.5, 1.0, &mut timer, 1);
        assert_eq!(timer.current, 14);
        assert!((timer.sub_frame - 0.0).abs() < 1e-6);
    }

    #[test]
    fn supervisor_accessors_and_field_order() {
        let s = Supervisor::new();
        assert_eq!(s.cur_state, 0);
        assert_eq!(s.framerate_multiplier, 0.0);
        assert!(offset_of!(Supervisor, h_instance) < offset_of!(Supervisor, d3d_device));
        assert!(offset_of!(Supervisor, cfg) < offset_of!(Supervisor, default_config));
        assert!(offset_of!(Supervisor, pbg3_archives) < offset_of!(Supervisor, pbg3_archive_names));
        assert!(
            offset_of!(Supervisor, startup_time_before_menu_music)
                < offset_of!(Supervisor, d3d_caps)
        );
    }

    #[test]
    fn startup_config_always_starts_fullscreen() {
        let mut cfg = GameConfiguration {
            windowed: 1,
            life_count: 4,
            ..Default::default()
        };
        crate::system::force_startup_fullscreen(&mut cfg);
        assert_eq!(cfg.windowed, 0);
        // Other saved settings are preserved.
        assert_eq!(cfg.life_count, 4);
    }

    #[test]
    fn supervisor_predicates() {
        let mut s = Supervisor::new();
        assert_eq!(s.is_not_loading_next_stage(), TRUE);
        s.cur_state = SupervisorState::NextStage as i32;
        assert_eq!(s.is_not_loading_next_stage(), FALSE);
        s.cfg.windowed = 1;
        assert_eq!(s.is_windowed(), TRUE);
        s.cfg.opts.set(OPT_CLEAR_BACKBUFFER_ON_REFRESH, TRUE);
        assert_eq!(s.should_force_backbuffer_clear(), TRUE);
        s.vsync_enabled = TRUE;
        s.cfg.opts.set(OPT_FORCE_60FPS, TRUE);
        assert_eq!(s.should_run_at_60fps(), TRUE);
        s.vsync_enabled = FALSE;
        assert_eq!(s.should_run_at_60fps(), FALSE);
    }

    #[cfg(target_pointer_width = "32")]
    #[test]
    fn original_sizes() {
        assert_eq!(std::mem::size_of::<GameConfigOpts>(), 0x4);
        assert_eq!(std::mem::size_of::<GameConfiguration>(), 0x38);
        assert_eq!(std::mem::size_of::<Supervisor>(), 0x4d8);
    }
}

}

pub use main_loop::*;
pub use shims::*;
pub use supervisor::*;
pub use crate::gamemanager as game_manager;
pub use crate::gamemanager::*;
