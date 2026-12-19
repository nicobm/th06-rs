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
//!   `properties` to filter out accelerometers/touchpads (e.g. DualSense /
//!   DualShock 4 motion sensors) and identify exact `ABS_*` / `BTN_*` codes so
//!   resting analog triggers (`-32767`) never cause phantom directional input.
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

use crate::core::{button, ControllerMapping};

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
const BTN_JOYSTICK: u16 = 0x120;
const BTN_SOUTH: u16 = 0x130; // Xbox A / PS Cross / Switch B
const BTN_EAST: u16 = 0x131; // Xbox B / PS Circle / Switch A
const BTN_NORTH: u16 = 0x133; // Xbox Y / PS Triangle / Switch X
const BTN_WEST: u16 = 0x134; // Xbox X / PS Square / Switch Y
const BTN_TL: u16 = 0x136; // LB / L1
const BTN_TR: u16 = 0x137; // RB / R1
const BTN_SELECT: u16 = 0x13a; // Back / Share / Minus
const BTN_START: u16 = 0x13b; // Start / Options / Plus
const BTN_THUMBR: u16 = 0x13e;
const BTN_DPAD_UP: u16 = 0x220;
const BTN_DPAD_DOWN: u16 = 0x221;
const BTN_DPAD_LEFT: u16 = 0x222;
const BTN_DPAD_RIGHT: u16 = 0x223;
const BTN_TRIGGER_HAPPY1: u16 = 0x2c0;
const BTN_TRIGGER_HAPPY40: u16 = 0x2e7;
const KEY_MAX: u16 = 0x2ff;

/// Analog stick threshold (out of 32767) for default `pad_x_axis = 600`.
const DEFAULT_STICK_DEADZONE: i32 = 12_000;
const HAT_THRESHOLD: i32 = 16_384;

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

/// Returns `true` if `key_bits` advertises standard joystick or gamepad buttons.
#[must_use]
pub fn has_gamepad_buttons(key_bits: &[u16]) -> bool {
    key_bits.iter().any(|&code| {
        (BTN_JOYSTICK..=BTN_THUMBR).contains(&code)
            || (BTN_TRIGGER_HAPPY1..=BTN_TRIGGER_HAPPY40).contains(&code)
    })
}

/// Live state tracked for one connected controller.
#[derive(Clone, Debug, Default)]
pub struct DeviceState {
    pub num_buttons: u16,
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

/// Simple auto-calibrating tracker for `evdev` analog stick axes (`0..255`,
/// `-32768..32767`, or `0..65535`).
#[derive(Clone, Copy, Debug)]
pub struct EvdevAxisTracker {
    seen: bool,
    min: i32,
    max: i32,
}

impl Default for EvdevAxisTracker {
    fn default() -> Self {
        Self {
            seen: false,
            min: 0,
            max: 0,
        }
    }
}

impl EvdevAxisTracker {
    /// Normalizes a raw `evdev` axis value into `-32767..=32767`.
    pub fn normalize(&mut self, value: i32) -> i32 {
        if !self.seen {
            self.seen = true;
            // Guess standard kernel range from the initial value.
            if (0..=255).contains(&value) && (96..=160).contains(&value) {
                self.min = 0;
                self.max = 255;
            } else if (0..=65535).contains(&value) && (24576..=40960).contains(&value) {
                self.min = 0;
                self.max = 65535;
            } else {
                self.min = -32768;
                self.max = 32767;
            }
        }
        if value < self.min {
            self.min = value;
        }
        if value > self.max {
            self.max = value;
        }
        let span = i64::from(self.max) - i64::from(self.min);
        if span <= 0 {
            return 0;
        }
        let center = (i64::from(self.min) + i64::from(self.max)) / 2;
        let half = (span / 2).max(1);
        let scaled = ((i64::from(value) - center) * 32767) / half;
        scaled.clamp(-32767, 32767) as i32
    }
}

impl DeviceState {
    pub fn apply_js_event(&mut self, ev: JsEvent) {
        let idx = ev.number as usize;
        match ev.kind() {
            JS_EVENT_BUTTON => {
                if (ev.number as u16) + 1 > self.num_buttons {
                    self.num_buttons = (ev.number as u16) + 1;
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
                if ev.is_init() && val.abs() < 8_000 {
                    self.init_centered_axes.insert(ev.number);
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
                if let Some(&idx) = self.evdev_button_indices.get(&ev.code) {
                    if idx < self.raw_buttons.len() {
                        self.raw_buttons[idx] = if pressed { 0x80 } else { 0 };
                    }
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
        let mut bits = 0u16;

        // Analog stick with deadzone derived from `cfg.pad_x_axis`/`pad_y_axis`
        // (default 600 -> ~12000 out of 32767, crisp and drift-free).
        let deadzone_x = if pad_x > 0 {
            (i32::from(pad_x).clamp(150, 950) * 32_767) / 1600
        } else {
            DEFAULT_STICK_DEADZONE
        };
        let deadzone_y = if pad_y > 0 {
            (i32::from(pad_y).clamp(150, 950) * 32_767) / 1600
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

        // Semantic Linux gamepad button bindings (plug-and-play out of the box
        // for Xbox, PlayStation, Switch Pro, 8BitDo, and standard HID pads).
        for &code in &self.pressed_btn_codes {
            match code {
                BTN_SOUTH => bits |= button::TH_BUTTON_SHOOT,
                BTN_EAST => bits |= button::TH_BUTTON_BOMB,
                BTN_WEST | BTN_TL => bits |= button::TH_BUTTON_FOCUS,
                BTN_NORTH | BTN_TR => bits |= button::TH_BUTTON_SKIP,
                BTN_START => bits |= button::TH_BUTTON_ENTER,
                BTN_SELECT => bits |= button::TH_BUTTON_MENU,
                BTN_DPAD_UP => bits |= button::TH_BUTTON_UP,
                BTN_DPAD_DOWN => bits |= button::TH_BUTTON_DOWN,
                BTN_DPAD_LEFT => bits |= button::TH_BUTTON_LEFT,
                BTN_DPAD_RIGHT => bits |= button::TH_BUTTON_RIGHT,
                _ => {}
            }
        }

        // Apply `g_ControllerMapping` raw button indices (supports both
        // Keyconfig rebinding and generic USB joysticks without BTN_GAMEPAD).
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

        // If the device has no semantic `BTN_*` map (e.g. sysfs unavailable or
        // legacy joystick), also map common Start/Pause indices cleanly when
        // not overridden by `mapping`.
        if self.button_map.is_empty() && self.evdev_button_indices.is_empty() {
            if is_raw_pressed(3) {
                bits |= button::TH_BUTTON_SKIP;
            }
            if is_raw_pressed(4) {
                bits |= button::TH_BUTTON_FOCUS;
            }
            if is_raw_pressed(6) {
                bits |= button::TH_BUTTON_MENU;
            }
            if is_raw_pressed(7) || is_raw_pressed(9) {
                bits |= button::TH_BUTTON_ENTER;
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
        if lower.contains("motion sensor")
            || lower.contains("accelerometer")
            || lower.contains("touchpad")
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
    let key_bits = fs::read_to_string(sys_dev.join("capabilities/key"))
        .map(|s| parse_linux_bitmask(&s))
        .unwrap_or_default();
    if !key_bits.is_empty() && !has_gamepad_buttons(&key_bits) {
        return;
    }
    let button_map = joydev_button_map_from_key_bits(&key_bits);

    let Ok(mut file) = File::open(&dev_path) else {
        return;
    };

    let parent_canon = fs::canonicalize(&sys_dev).ok();
    {
        let Ok(mut guard) = hub().lock() else {
            return;
        };
        if guard.devices.contains_key(&dev_path) {
            return;
        }
        let mut state = DeviceState {
            num_buttons: button_map.len().min(32) as u16,
            axis_map,
            button_map,
            ..DeviceState::default()
        };
        if state.num_buttons == 0 {
            state.num_buttons = 16;
        }
        guard.devices.insert(dev_path.clone(), state);
        if let Some(parent) = parent_canon.clone() {
            guard.claimed_sysfs_parents.insert(dev_path.clone(), parent);
        }
    }

    let _ = thread::Builder::new()
        .name(format!("th06-pad-{node_name}"))
        .spawn(move || {
            let mut buf = [0u8; 8];
            while file.read_exact(&mut buf).is_ok() {
                let ev = JsEvent::from_le_bytes(buf);
                if let Ok(mut guard) = hub().lock() {
                    if let Some(dev) = guard.devices.get_mut(&dev_path) {
                        dev.apply_js_event(ev);
                    }
                }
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
    if !has_gamepad_buttons(&key_bits) {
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
        if let Some(ref parent) = parent_canon {
            if guard.claimed_sysfs_parents.values().any(|p| p == parent) {
                return;
            }
        }
    }

    let Ok(mut file) = File::open(&dev_path) else {
        return;
    };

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
            evdev_button_indices,
            ..DeviceState::default()
        };
        guard.devices.insert(dev_path.clone(), state);
        if let Some(parent) = parent_canon {
            guard.claimed_sysfs_parents.insert(dev_path.clone(), parent);
        }
    }

    let _ = thread::Builder::new()
        .name(format!("th06-ev-{node_name}"))
        .spawn(move || {
            let mut buf = [0u8; EvdevEvent::BYTE_SIZE];
            while file.read_exact(&mut buf).is_ok() {
                if let Some(ev) = EvdevEvent::from_le_bytes(&buf) {
                    if let Ok(mut guard) = hub().lock() {
                        if let Some(dev) = guard.devices.get_mut(&dev_path) {
                            dev.apply_evdev_event(ev);
                        }
                    }
                }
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
        } else if let Some(suffix) = name_str.strip_prefix("event") {
            if !suffix.is_empty() && suffix.chars().all(|c| c.is_ascii_digit()) {
                event_nodes.push((entry.path(), name_str.to_owned()));
            }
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
    if cfg!(test) || std::env::var_os("TH06_NO_GAMEPAD").is_some() {
        return;
    }
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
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
        .map(|d| d.num_buttons)
        .max()
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::INVALID_BUTTON;

    fn default_eosd_mapping() -> ControllerMapping {
        ControllerMapping {
            shoot_button: 0,
            bomb_button: 1,
            focus_button: 2,
            menu_button: INVALID_BUTTON,
            up_button: INVALID_BUTTON,
            down_button: INVALID_BUTTON,
            left_button: INVALID_BUTTON,
            right_button: INVALID_BUTTON,
            skip_button: INVALID_BUTTON,
        }
    }

    #[test]
    fn parses_linux_sysfs_bitmask_words_msb_to_lsb() {
        // Xbox-style abs mask: bits 0 (ABS_X), 1 (ABS_Y), 2 (ABS_Z),
        // 3 (ABS_RX), 4 (ABS_RY), 5 (ABS_RZ), 16 (ABS_HAT0X), 17 (ABS_HAT0Y).
        let bits = parse_linux_bitmask("3003f");
        assert_eq!(bits, vec![0, 1, 2, 3, 4, 5, 16, 17]);

        // Multi-word bitmask: word 0 (LSB) has bit 0, word 1 has bit 0.
        let multi = parse_linux_bitmask("1 1");
        assert_eq!(multi, vec![0, usize::BITS as u16]);
    }

    #[test]
    fn resting_triggers_do_not_produce_directional_input() {
        let mut dev = DeviceState {
            axis_map: vec![0, 1, 2, 3, 4, 5, 16, 17],
            button_map: vec![
                BTN_SOUTH, BTN_EAST, BTN_WEST, BTN_NORTH, BTN_TL, BTN_TR, BTN_SELECT, BTN_START,
            ],
            ..DeviceState::default()
        };
        // Analog triggers (axes 2 and 5) report -32767 at rest in JS_EVENT_INIT.
        dev.apply_js_event(JsEvent {
            time: 0,
            value: -32767,
            event_type: JS_EVENT_AXIS | JS_EVENT_INIT,
            number: 2,
        });
        dev.apply_js_event(JsEvent {
            time: 0,
            value: -32767,
            event_type: JS_EVENT_AXIS | JS_EVENT_INIT,
            number: 5,
        });
        assert_eq!(dev.to_input_bits(default_eosd_mapping(), 600, 600), 0);
    }

    #[test]
    fn standard_gamepad_buttons_and_dpad_work_out_of_the_box() {
        let mut dev = DeviceState {
            axis_map: vec![ABS_X, ABS_Y, ABS_HAT0X, ABS_HAT0Y],
            button_map: vec![
                BTN_SOUTH, BTN_EAST, BTN_WEST, BTN_NORTH, BTN_TL, BTN_TR, BTN_SELECT, BTN_START,
            ],
            ..DeviceState::default()
        };
        let map = default_eosd_mapping();

        // Press A (Shoot), LB (Focus), Start (Pause/Enter), and D-Pad Left.
        dev.apply_js_event(JsEvent {
            time: 10,
            value: 1,
            event_type: JS_EVENT_BUTTON,
            number: 0,
        });
        dev.apply_js_event(JsEvent {
            time: 10,
            value: 1,
            event_type: JS_EVENT_BUTTON,
            number: 4,
        });
        dev.apply_js_event(JsEvent {
            time: 10,
            value: 1,
            event_type: JS_EVENT_BUTTON,
            number: 7,
        });
        dev.apply_js_event(JsEvent {
            time: 10,
            value: -32767,
            event_type: JS_EVENT_AXIS,
            number: 2,
        });

        let bits = dev.to_input_bits(map, 600, 600);
        assert_ne!(bits & button::TH_BUTTON_SHOOT, 0);
        assert_ne!(bits & button::TH_BUTTON_FOCUS, 0);
        assert_ne!(bits & button::TH_BUTTON_ENTER, 0);
        assert_ne!(bits & button::TH_BUTTON_LEFT, 0);
        assert_eq!(bits & button::TH_BUTTON_BOMB, 0);
        assert_eq!(dev.raw_buttons[0], 0x80);
        assert_eq!(dev.raw_buttons[4], 0x80);
    }

    #[test]
    fn evdev_fallback_normalizes_dualsense_and_xbox_axes() {
        let mut dev = DeviceState::default();
        let map = default_eosd_mapping();

        // DualSense-style 0..255 centered at 128.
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
            code: BTN_EAST,
            value: 1,
        });
        assert_ne!(dev.to_input_bits(map, 600, 600) & button::TH_BUTTON_BOMB, 0);
    }
}
