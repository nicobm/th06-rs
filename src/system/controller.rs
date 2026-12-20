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

/// Analog stick threshold (out of 32767) when `pad_x_axis`/`pad_y_axis` is 0.
const DEFAULT_STICK_DEADZONE: i32 = 17_873;
const HAT_THRESHOLD: i32 = 16_384;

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

        // Analog stick deadzone matching EoSD's `pad_x_axis` / `pad_y_axis`
        // (default 600 -> ~17873 out of 32767, ~55%, drift-free yet crisp).
        let deadzone_x = if pad_x > 0 {
            (i32::from(pad_x).clamp(200, 950) * 32_767) / 1100
        } else {
            DEFAULT_STICK_DEADZONE
        };
        let deadzone_y = if pad_y > 0 {
            (i32::from(pad_y).clamp(200, 950) * 32_767) / 1100
        } else {
            DEFAULT_STICK_DEADZONE
        };

        if self.stick_x < -deadzone_x || self.hat_x <= -HAT_THRESHOLD {
            bits |= button::TH_BUTTON_LEFT;
        }
        if self.stick_x > deadzone_x || self.hat_x >= HAT_THRESHOLD {
            bits |= button::TH_BUTTON_RIGHT;
        }
        if self.stick_y < -deadzone_y || self.hat_y <= -HAT_THRESHOLD {
            bits |= button::TH_BUTTON_UP;
        }
        if self.stick_y > deadzone_y || self.hat_y >= HAT_THRESHOLD {
            bits |= button::TH_BUTTON_DOWN;
        }

        let has_semantic_gamepad =
            self.button_map.contains(&BTN_A) || self.evdev_button_indices.contains_key(&BTN_A);

        if has_semantic_gamepad {
            // Exact Xbox layout (matching the modern Touhou 06 Steam remaster):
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
}
