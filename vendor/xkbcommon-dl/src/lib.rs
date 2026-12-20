//! Pure-Rust drop-in replacement for the subset of `xkbcommon-dl` used by
//! `winit`'s Wayland backend.
//!
//! The original crate dynamically loads the C `libxkbcommon` library and
//! exposes its C ABI through function pointers. This crate keeps the same
//! `xkbcommon_dl` public API surface, but every function pointer calls into
//! [`xkbcommon_rs`] instead — a safe-Rust port of libxkbcommon — so no
//! `libxkbcommon.so` is loaded or required at runtime.
//!
//! Compose-table loading is intentionally absent because `xkbcommon-rs`
//! 0.1.2 has no compose API. `winit` disables dead-key/compose handling when
//! table creation returns null, which does not affect physical key input
//! (the only keyboard data TH06 consumes) or plain-text keysyms.

#![allow(non_camel_case_types)]
#![deny(unsafe_op_in_unsafe_fn)]

use std::collections::HashMap;
use std::ffi::{CStr, c_char, c_int};
use std::ptr::{self, without_provenance_mut};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};

use xkbcommon_rs::xkb_state::StateComponent;
use xkbcommon_rs::{Context, Keymap, KeymapFormat, State};

#[doc(inline)]
pub use xkeysym::key as keysyms;

pub const XKB_MOD_NAME_SHIFT: &[u8] = b"Shift\0";
pub const XKB_MOD_NAME_CAPS: &[u8] = b"Lock\0";
pub const XKB_MOD_NAME_CTRL: &[u8] = b"Control\0";
pub const XKB_MOD_NAME_ALT: &[u8] = b"Mod1\0";
pub const XKB_MOD_NAME_NUM: &[u8] = b"Mod2\0";
pub const XKB_MOD_NAME_LOGO: &[u8] = b"Mod4\0";

pub const XKB_LED_NAME_CAPS: &[u8] = b"Caps Lock\0";
pub const XKB_LED_NAME_NUM: &[u8] = b"Num Lock\0";
pub const XKB_LED_NAME_SCROLL: &[u8] = b"Scroll Lock\0";

pub struct xkb_context;
pub struct xkb_keymap;
pub struct xkb_state;
pub struct xkb_compose_table;
pub struct xkb_compose_state;

pub type xkb_keycode_t = u32;
pub type xkb_keysym_t = u32;
pub type xkb_layout_index_t = u32;
pub type xkb_layout_mask_t = u32;
pub type xkb_level_index_t = u32;
pub type xkb_mod_index_t = u32;
pub type xkb_mod_mask_t = u32;
pub type xkb_led_index_t = u32;
pub type xkb_led_mask_t = u32;

pub const XKB_KEYCODE_INVALID: u32 = 0xffff_ffff;
pub const XKB_LAYOUT_INVALID: u32 = 0xffff_ffff;
pub const XKB_LEVEL_INVALID: u32 = 0xffff_ffff;
pub const XKB_MOD_INVALID: u32 = 0xffff_ffff;
pub const XKB_LED_INVALID: u32 = 0xffff_ffff;
pub const XKB_KEYCODE_MAX: u32 = 0xffff_ffff - 1;

#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum xkb_context_flags {
    XKB_CONTEXT_NO_FLAGS = 0,
    XKB_CONTEXT_NO_DEFAULT_INCLUDES = 1 << 0,
    XKB_CONTEXT_NO_ENVIRONMENT_NAMES = 1 << 1,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum xkb_keymap_compile_flags {
    XKB_KEYMAP_COMPILE_NO_FLAGS = 0,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum xkb_keymap_format {
    XKB_KEYMAP_USE_ORIGINAL_FORMAT = 0,
    XKB_KEYMAP_FORMAT_TEXT_V1 = 1,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum xkb_compose_compile_flags {
    XKB_COMPOSE_COMPILE_NO_FLAGS = 0,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum xkb_compose_state_flags {
    XKB_COMPOSE_STATE_NO_FLAGS = 0,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum xkb_compose_status {
    XKB_COMPOSE_NOTHING,
    XKB_COMPOSE_COMPOSING,
    XKB_COMPOSE_COMPOSED,
    XKB_COMPOSE_CANCELLED,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum xkb_compose_feed_result {
    XKB_COMPOSE_FEED_IGNORED,
    XKB_COMPOSE_FEED_ACCEPTED,
}

bitflags::bitflags! {
    #[repr(transparent)]
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
    pub struct xkb_state_component: u32 {
        const XKB_STATE_MODS_DEPRESSED = 1 << 0;
        const XKB_STATE_MODS_LATCHED = 1 << 1;
        const XKB_STATE_MODS_LOCKED = 1 << 2;
        const XKB_STATE_MODS_EFFECTIVE = 1 << 3;
        const XKB_STATE_LAYOUT_DEPRESSED = 1 << 4;
        const XKB_STATE_LAYOUT_LATCHED = 1 << 5;
        const XKB_STATE_LAYOUT_LOCKED = 1 << 6;
        const XKB_STATE_LAYOUT_EFFECTIVE = 1 << 7;
        const XKB_STATE_LEDS = 1 << 8;
    }
}

impl xkb_state_component {
    fn from_rs(component: StateComponent) -> Self {
        Self::from_bits_truncate(component.bits() as u32)
    }

    fn to_rs(self) -> StateComponent {
        StateComponent::from_bits_truncate(self.bits() as u16)
    }
}

pub struct XkbCommon {
    pub xkb_keysym_to_utf8:
        unsafe extern "C" fn(xkb_keysym_t, *mut c_char, usize) -> c_int,
    pub xkb_context_new: unsafe extern "C" fn(xkb_context_flags) -> *mut xkb_context,
    pub xkb_context_unref: unsafe extern "C" fn(*mut xkb_context),
    pub xkb_keymap_new_from_string: unsafe extern "C" fn(
        *mut xkb_context,
        *const c_char,
        xkb_keymap_format,
        xkb_keymap_compile_flags,
    ) -> *mut xkb_keymap,
    pub xkb_keymap_unref: unsafe extern "C" fn(*mut xkb_keymap),
    pub xkb_keymap_key_get_syms_by_level: unsafe extern "C" fn(
        *mut xkb_keymap,
        xkb_keycode_t,
        xkb_layout_index_t,
        xkb_level_index_t,
        *mut *const xkb_keysym_t,
    ) -> c_int,
    pub xkb_keymap_key_repeats:
        unsafe extern "C" fn(*mut xkb_keymap, xkb_keycode_t) -> c_int,
    pub xkb_keymap_mod_get_index:
        unsafe extern "C" fn(*mut xkb_keymap, *const c_char) -> xkb_mod_index_t,
    pub xkb_state_new: unsafe extern "C" fn(*mut xkb_keymap) -> *mut xkb_state,
    pub xkb_state_unref: unsafe extern "C" fn(*mut xkb_state),
    pub xkb_state_update_mask: unsafe extern "C" fn(
        *mut xkb_state,
        xkb_mod_mask_t,
        xkb_mod_mask_t,
        xkb_mod_mask_t,
        xkb_layout_index_t,
        xkb_layout_index_t,
        xkb_layout_index_t,
    ) -> xkb_state_component,
    pub xkb_state_key_get_utf8:
        unsafe extern "C" fn(*mut xkb_state, xkb_keycode_t, *mut c_char, usize) -> c_int,
    pub xkb_state_key_get_one_sym:
        unsafe extern "C" fn(*mut xkb_state, xkb_keycode_t) -> xkb_keysym_t,
    pub xkb_state_key_get_layout:
        unsafe extern "C" fn(*mut xkb_state, xkb_keycode_t) -> xkb_layout_index_t,
    pub xkb_state_mod_name_is_active:
        unsafe extern "C" fn(*mut xkb_state, *const c_char, xkb_state_component) -> c_int,
    pub xkb_state_serialize_mods:
        unsafe extern "C" fn(*mut xkb_state, xkb_state_component) -> xkb_mod_mask_t,
}

pub struct XkbCommonCompose {
    pub xkb_compose_table_new_from_locale: unsafe extern "C" fn(
        *mut xkb_context,
        *const c_char,
        xkb_compose_compile_flags,
    ) -> *mut xkb_compose_table,
    pub xkb_compose_table_unref: unsafe extern "C" fn(*mut xkb_compose_table),
    pub xkb_compose_state_new: unsafe extern "C" fn(
        *mut xkb_compose_table,
        xkb_compose_state_flags,
    ) -> *mut xkb_compose_state,
    pub xkb_compose_state_unref: unsafe extern "C" fn(*mut xkb_compose_state),
    pub xkb_compose_state_feed: unsafe extern "C" fn(
        *mut xkb_compose_state,
        xkb_keysym_t,
    ) -> xkb_compose_feed_result,
    pub xkb_compose_state_reset: unsafe extern "C" fn(*mut xkb_compose_state),
    pub xkb_compose_state_get_status:
        unsafe extern "C" fn(*mut xkb_compose_state) -> xkb_compose_status,
    pub xkb_compose_state_get_utf8:
        unsafe extern "C" fn(*mut xkb_compose_state, *mut c_char, usize) -> c_int,
    pub xkb_compose_state_get_one_sym:
        unsafe extern "C" fn(*mut xkb_compose_state) -> xkb_keysym_t,
}

static NEXT_HANDLE: AtomicUsize = AtomicUsize::new(1);

static CONTEXTS: LazyLock<Mutex<HashMap<usize, u32>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static KEYMAPS: LazyLock<Mutex<HashMap<usize, KeymapState>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static STATES: LazyLock<Mutex<HashMap<usize, State>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

struct KeymapState {
    keymap: Keymap,
    last_syms: Vec<u32>,
}

fn new_handle<T>() -> *mut T {
    without_provenance_mut(NEXT_HANDLE.fetch_add(1, Ordering::Relaxed))
}

fn handle_id<T>(ptr: *mut T) -> usize {
    ptr.addr()
}

fn lock_or_recover<T>(mutex: &'static Mutex<T>) -> std::sync::MutexGuard<'static, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn with_c_str<R>(ptr: *const c_char, f: impl FnOnce(&str) -> R) -> Option<R> {
    if ptr.is_null() {
        return None;
    }
    // SAFETY: callers pass NUL-terminated C strings that stay alive for the
    // duration of this call, matching the libxkbcommon C API contract.
    let bytes = unsafe { CStr::from_ptr(ptr) };
    let text = bytes.to_str().ok()?;
    Some(f(text))
}

fn write_utf8(bytes: Option<&[u8]>, buffer: *mut c_char, size: usize) -> c_int {
    let Some(bytes) = bytes else {
        return 0;
    };
    let len = bytes.len();
    if !buffer.is_null() && size > 0 {
        let copy_len = len.min(size - 1);
        // SAFETY: `buffer` is non-null and writable for `size` bytes per the
        // libxkbcommon API contract; `copy_len + 1 <= size`.
        unsafe {
            if copy_len > 0 {
                ptr::copy_nonoverlapping(bytes.as_ptr(), buffer.cast::<u8>(), copy_len);
            }
            *buffer.add(copy_len).cast::<u8>() = 0;
        }
    }
    i32::try_from(len).unwrap_or(i32::MAX)
}

unsafe extern "C" fn shim_keysym_to_utf8(
    keysym: xkb_keysym_t,
    buffer: *mut c_char,
    size: usize,
) -> c_int {
    let c = xkeysym::Keysym::new(keysym).key_char();
    let Some(c) = c.filter(|c| *c != '\0') else {
        return 0;
    };
    let mut encoded = [0u8; 4];
    let bytes = c.encode_utf8(&mut encoded).as_bytes();
    write_utf8(Some(bytes), buffer, size)
}

unsafe extern "C" fn shim_context_new(flags: xkb_context_flags) -> *mut xkb_context {
    let ptr = new_handle::<xkb_context>();
    lock_or_recover(&CONTEXTS).insert(handle_id(ptr), flags as u32);
    ptr
}

unsafe extern "C" fn shim_context_unref(context: *mut xkb_context) {
    if !context.is_null() {
        lock_or_recover(&CONTEXTS).remove(&handle_id(context));
    }
}

unsafe extern "C" fn shim_keymap_new_from_string(
    context: *mut xkb_context,
    string: *const c_char,
    format: xkb_keymap_format,
    flags: xkb_keymap_compile_flags,
) -> *mut xkb_keymap {
    if !matches!(format, xkb_keymap_format::XKB_KEYMAP_FORMAT_TEXT_V1)
        || !matches!(
            flags,
            xkb_keymap_compile_flags::XKB_KEYMAP_COMPILE_NO_FLAGS
        )
    {
        return ptr::null_mut();
    }
    let Some(keymap) = with_c_str(string, |keymap_text| {
        let context_flags = if context.is_null() {
            0
        } else {
            lock_or_recover(&CONTEXTS)
                .get(&handle_id(context))
                .copied()
                .unwrap_or(0)
        };
        let rs_context = Context::new(context_flags).ok()?;
        Keymap::new_from_string(
            rs_context,
            keymap_text,
            KeymapFormat::TextV1,
            xkbcommon_rs::xkb_keymap::CompileFlags::NO_FLAGS,
        )
        .ok()
    })
    .flatten()
    else {
        return ptr::null_mut();
    };
    let ptr = new_handle::<xkb_keymap>();
    lock_or_recover(&KEYMAPS).insert(
        handle_id(ptr),
        KeymapState {
            keymap,
            last_syms: Vec::new(),
        },
    );
    ptr
}

unsafe extern "C" fn shim_keymap_unref(keymap: *mut xkb_keymap) {
    if !keymap.is_null() {
        lock_or_recover(&KEYMAPS).remove(&handle_id(keymap));
    }
}

unsafe extern "C" fn shim_keymap_key_get_syms_by_level(
    keymap: *mut xkb_keymap,
    keycode: xkb_keycode_t,
    layout: xkb_layout_index_t,
    level: xkb_level_index_t,
    syms_out: *mut *const xkb_keysym_t,
) -> c_int {
    if keymap.is_null() {
        return 0;
    }
    let mut guard = lock_or_recover(&KEYMAPS);
    let Some(state) = guard.get_mut(&handle_id(keymap)) else {
        return 0;
    };
    let Ok(syms) =
        state
            .keymap
            .key_get_syms_by_level(keycode, layout as usize, level as usize)
    else {
        return 0;
    };
    if syms.is_empty() {
        return 0;
    }
    state.last_syms = syms.into_iter().map(|sym| sym.raw()).collect();
    if !syms_out.is_null() {
        // SAFETY: `syms_out` is a non-null out-pointer supplied by the caller;
        // the buffer stays alive until the next query on this keymap handle.
        unsafe {
            *syms_out = state.last_syms.as_ptr();
        }
    }
    i32::try_from(state.last_syms.len()).unwrap_or(i32::MAX)
}

unsafe extern "C" fn shim_keymap_key_repeats(
    keymap: *mut xkb_keymap,
    keycode: xkb_keycode_t,
) -> c_int {
    if keymap.is_null() {
        return 0;
    }
    let guard = lock_or_recover(&KEYMAPS);
    guard
        .get(&handle_id(keymap))
        .is_some_and(|state| state.keymap.key_repeats(keycode)) as c_int
}

unsafe extern "C" fn shim_keymap_mod_get_index(
    keymap: *mut xkb_keymap,
    name: *const c_char,
) -> xkb_mod_index_t {
    if keymap.is_null() {
        return XKB_MOD_INVALID;
    }
    with_c_str(name, |name| {
        let guard = lock_or_recover(&KEYMAPS);
        guard
            .get(&handle_id(keymap))
            .and_then(|state| state.keymap.mod_get_index(name))
            .and_then(|index| xkb_mod_index_t::try_from(index).ok())
            .unwrap_or(XKB_MOD_INVALID)
    })
    .unwrap_or(XKB_MOD_INVALID)
}

unsafe extern "C" fn shim_state_new(keymap: *mut xkb_keymap) -> *mut xkb_state {
    if keymap.is_null() {
        return ptr::null_mut();
    }
    let keymap = {
        let guard = lock_or_recover(&KEYMAPS);
        let Some(state) = guard.get(&handle_id(keymap)) else {
            return ptr::null_mut();
        };
        state.keymap.clone()
    };
    let ptr = new_handle::<xkb_state>();
    lock_or_recover(&STATES).insert(handle_id(ptr), State::new(keymap));
    ptr
}

unsafe extern "C" fn shim_state_unref(state: *mut xkb_state) {
    if !state.is_null() {
        lock_or_recover(&STATES).remove(&handle_id(state));
    }
}

unsafe extern "C" fn shim_state_update_mask(
    state: *mut xkb_state,
    depressed: xkb_mod_mask_t,
    latched: xkb_mod_mask_t,
    locked: xkb_mod_mask_t,
    depressed_group: xkb_layout_index_t,
    latched_group: xkb_layout_index_t,
    locked_group: xkb_layout_index_t,
) -> xkb_state_component {
    if state.is_null() {
        return xkb_state_component::empty();
    }
    let mut guard = lock_or_recover(&STATES);
    let Some(rs_state) = guard.get_mut(&handle_id(state)) else {
        return xkb_state_component::empty();
    };
    let changed = rs_state.update_mask(
        depressed,
        latched,
        locked,
        depressed_group as usize,
        latched_group as usize,
        locked_group as usize,
    );
    xkb_state_component::from_rs(changed)
}

unsafe extern "C" fn shim_state_key_get_utf8(
    state: *mut xkb_state,
    keycode: xkb_keycode_t,
    buffer: *mut c_char,
    size: usize,
) -> c_int {
    if state.is_null() {
        return 0;
    }
    let bytes = {
        let guard = lock_or_recover(&STATES);
        guard
            .get(&handle_id(state))
            .and_then(|rs_state| rs_state.key_get_utf8(keycode))
    };
    write_utf8(bytes.as_deref(), buffer, size)
}

unsafe extern "C" fn shim_state_key_get_one_sym(
    state: *mut xkb_state,
    keycode: xkb_keycode_t,
) -> xkb_keysym_t {
    if state.is_null() {
        return 0;
    }
    let guard = lock_or_recover(&STATES);
    guard
        .get(&handle_id(state))
        .and_then(|rs_state| rs_state.key_get_one_sym(keycode))
        .map(|sym| sym.raw())
        .unwrap_or(0)
}

unsafe extern "C" fn shim_state_key_get_layout(
    state: *mut xkb_state,
    keycode: xkb_keycode_t,
) -> xkb_layout_index_t {
    if state.is_null() {
        return XKB_LAYOUT_INVALID;
    }
    let guard = lock_or_recover(&STATES);
    guard
        .get(&handle_id(state))
        .and_then(|rs_state| rs_state.key_get_layout(keycode))
        .and_then(|layout| xkb_layout_index_t::try_from(layout).ok())
        .unwrap_or(XKB_LAYOUT_INVALID)
}

unsafe extern "C" fn shim_state_mod_name_is_active(
    state: *mut xkb_state,
    name: *const c_char,
    component: xkb_state_component,
) -> c_int {
    if state.is_null() {
        return 0;
    }
    with_c_str(name, |name| {
        let guard = lock_or_recover(&STATES);
        guard.get(&handle_id(state)).is_some_and(|rs_state| {
            rs_state
                .mod_name_is_active(name, component.to_rs())
                .unwrap_or(false)
        }) as c_int
    })
    .unwrap_or(0)
}

unsafe extern "C" fn shim_state_serialize_mods(
    state: *mut xkb_state,
    component: xkb_state_component,
) -> xkb_mod_mask_t {
    if state.is_null() {
        return 0;
    }
    let guard = lock_or_recover(&STATES);
    guard
        .get(&handle_id(state))
        .map(|rs_state| rs_state.serialize_mods(component.to_rs()))
        .unwrap_or(0)
}

unsafe extern "C" fn shim_compose_table_new_from_locale(
    _context: *mut xkb_context,
    _locale: *const c_char,
    _flags: xkb_compose_compile_flags,
) -> *mut xkb_compose_table {
    ptr::null_mut()
}

unsafe extern "C" fn shim_compose_table_unref(_table: *mut xkb_compose_table) {}

unsafe extern "C" fn shim_compose_state_new(
    _table: *mut xkb_compose_table,
    _flags: xkb_compose_state_flags,
) -> *mut xkb_compose_state {
    ptr::null_mut()
}

unsafe extern "C" fn shim_compose_state_unref(_state: *mut xkb_compose_state) {}

unsafe extern "C" fn shim_compose_state_feed(
    _state: *mut xkb_compose_state,
    _keysym: xkb_keysym_t,
) -> xkb_compose_feed_result {
    xkb_compose_feed_result::XKB_COMPOSE_FEED_IGNORED
}

unsafe extern "C" fn shim_compose_state_reset(_state: *mut xkb_compose_state) {}

unsafe extern "C" fn shim_compose_state_get_status(
    _state: *mut xkb_compose_state,
) -> xkb_compose_status {
    xkb_compose_status::XKB_COMPOSE_NOTHING
}

unsafe extern "C" fn shim_compose_state_get_utf8(
    _state: *mut xkb_compose_state,
    _buffer: *mut c_char,
    _size: usize,
) -> c_int {
    0
}

unsafe extern "C" fn shim_compose_state_get_one_sym(
    _state: *mut xkb_compose_state,
) -> xkb_keysym_t {
    0
}

static XKB_COMMON: XkbCommon = XkbCommon {
    xkb_keysym_to_utf8: shim_keysym_to_utf8,
    xkb_context_new: shim_context_new,
    xkb_context_unref: shim_context_unref,
    xkb_keymap_new_from_string: shim_keymap_new_from_string,
    xkb_keymap_unref: shim_keymap_unref,
    xkb_keymap_key_get_syms_by_level: shim_keymap_key_get_syms_by_level,
    xkb_keymap_key_repeats: shim_keymap_key_repeats,
    xkb_keymap_mod_get_index: shim_keymap_mod_get_index,
    xkb_state_new: shim_state_new,
    xkb_state_unref: shim_state_unref,
    xkb_state_update_mask: shim_state_update_mask,
    xkb_state_key_get_utf8: shim_state_key_get_utf8,
    xkb_state_key_get_one_sym: shim_state_key_get_one_sym,
    xkb_state_key_get_layout: shim_state_key_get_layout,
    xkb_state_mod_name_is_active: shim_state_mod_name_is_active,
    xkb_state_serialize_mods: shim_state_serialize_mods,
};

static XKB_COMMON_COMPOSE: XkbCommonCompose = XkbCommonCompose {
    xkb_compose_table_new_from_locale: shim_compose_table_new_from_locale,
    xkb_compose_table_unref: shim_compose_table_unref,
    xkb_compose_state_new: shim_compose_state_new,
    xkb_compose_state_unref: shim_compose_state_unref,
    xkb_compose_state_feed: shim_compose_state_feed,
    xkb_compose_state_reset: shim_compose_state_reset,
    xkb_compose_state_get_status: shim_compose_state_get_status,
    xkb_compose_state_get_utf8: shim_compose_state_get_utf8,
    xkb_compose_state_get_one_sym: shim_compose_state_get_one_sym,
};

pub fn xkbcommon_handle() -> &'static XkbCommon {
    &XKB_COMMON
}

pub fn xkbcommon_option() -> Option<&'static XkbCommon> {
    Some(&XKB_COMMON)
}

pub fn xkbcommon_compose_handle() -> &'static XkbCommonCompose {
    &XKB_COMMON_COMPOSE
}

pub fn xkbcommon_compose_option() -> Option<&'static XkbCommonCompose> {
    Some(&XKB_COMMON_COMPOSE)
}
