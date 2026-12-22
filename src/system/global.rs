//! Globals and helpers from the Cirno-Labs/th06 `system.cpp` translation:
//! input bits, the RNG, memory manager, error log and file-system helpers.

use crate::compat::{BOOL, FALSE};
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
    use crate::compat::{BOOL, FALSE};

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
