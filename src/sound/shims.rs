#![allow(
    non_snake_case,
    non_upper_case_globals,
    non_camel_case_types,
    dead_code
)]
//! Device-side stand-ins used by the three `src/sound/` ports.
//!
//! The original files talk to WinMM, GDI, Win32 timers and DirectX 8. None of
//! those device APIs exist in a portable build, so the objects below preserve
//! their signatures and call order but do no real work. Every such body is
//! marked `TODO(port)`. The *logic* that feeds them — MIDI delta-time/event
//! parsing, SFX queueing/mixing and the text pixel buffers — lives in the
//! corresponding ported module and is fully implemented.
//!
//! TODO(port): replace `SupervisorShim`, `GameManagerShim` and
//! `Pbg3ArchiveShim` with the real types once those modules are ported. This
//! file deliberately does not touch `src/game/shims.rs` (another agent owns it).

use std::cell::RefCell;
use std::ffi::{c_char, c_void, CStr};
use std::ptr;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

use crate::compat::{BOOL, DWORD, HRESULT, LPARAM, LPCTSTR, MSG, S_OK, UINT, WPARAM};
pub use crate::compat::{FALSE, HDC, HWND, TRUE};
use crate::core::ZunResult;

// ---------------------------------------------------------------------------
// WinMM (MIDI output + multimedia timers)
// ---------------------------------------------------------------------------

pub type HMIDIOUT = *mut c_void;
pub type DWORD_PTR = usize;
pub type LPTIMECALLBACK = Option<extern "C" fn(UINT, UINT, DWORD_PTR, DWORD_PTR, DWORD_PTR)>;

pub const MMSYSERR_NOERROR: UINT = 0;
/// `MIDI_MAPPER` is `-1` cast to a `UINT`.
pub const MIDI_MAPPER: u32 = u32::MAX;
pub const CALLBACK_WINDOW: DWORD = 0x0001_0000;
pub const TIME_PERIODIC: UINT = 0x0001;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct TIMECAPS {
    pub wPeriodMin: UINT,
    pub wPeriodMax: UINT,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
#[derive(Default)]
pub struct MIDIOUTCAPS {
    pub wMid: u16,
    pub wPid: u16,
    pub vDriverVersion: u32,
    pub szPname: [c_char; 32],
    pub wTechnology: u16,
    pub wVoices: u16,
    pub wNotes: u16,
    pub wChannelMask: u16,
    pub dwSupport: DWORD,
}


/// Win32 `MIDIHDR`. th06 only uses `lpData`, `dwBufferLength` and `dwFlags`,
/// but the whole structure is kept so sysex data stays FFI-shaped.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct MIDIHDR {
    pub lpData: *mut c_char,
    pub dwBufferLength: DWORD,
    pub dwBytesRecorded: DWORD,
    pub dwUser: DWORD_PTR,
    pub dwFlags: DWORD,
    pub lpNext: *mut MIDIHDR,
    pub reserved: DWORD_PTR,
    pub dwOffset: DWORD,
    pub dwReserved: [DWORD_PTR; 8],
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<TIMECAPS>() == 8);
#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<MIDIHDR>() == 0x40);

/// Instrumentation: last short message submitted through [`midi_out_short_msg`].
/// Tests use it to verify the byte packing done by `MidiDevice::SendShortMsg`.
static LAST_SHORT_MSG: AtomicU32 = AtomicU32::new(0);
#[must_use]
pub fn last_short_msg() -> u32 {
    LAST_SHORT_MSG.load(Ordering::Relaxed)
}
/// Instrumentation: number of sysex buffers submitted to the shim.
static LONG_MSG_COUNT: AtomicUsize = AtomicUsize::new(0);
#[must_use]
pub fn long_msg_count() -> usize {
    LONG_MSG_COUNT.load(Ordering::Relaxed)
}
pub fn reset_device_instrumentation() {
    LAST_SHORT_MSG.store(0, Ordering::Relaxed);
    LONG_MSG_COUNT.store(0, Ordering::Relaxed);
}

/// TODO(port): no MIDI device. Stores a non-null sentinel handle so the
/// original null-handle checks in `MidiDevice` stay on the success path.
#[must_use]
pub fn midi_out_open(
    ph_midi_out: &mut HMIDIOUT,
    _u_device_id: u32,
    _dw_callback: DWORD_PTR,
    _dw_instance: DWORD_PTR,
    _dw_flags: DWORD,
) -> UINT {
    *ph_midi_out = std::ptr::dangling_mut::<c_void>();
    MMSYSERR_NOERROR
}

/// TODO(port): no MIDI device to close/reset.
#[must_use]
pub fn midi_out_close(_hmo: HMIDIOUT) -> UINT {
    MMSYSERR_NOERROR
}
#[must_use]
pub fn midi_out_reset(_hmo: HMIDIOUT) -> UINT {
    MMSYSERR_NOERROR
}

/// TODO(port): records the packed message instead of sending it to a driver.
#[must_use]
pub fn midi_out_short_msg(_hmo: HMIDIOUT, dw_msg: DWORD) -> UINT {
    LAST_SHORT_MSG.store(dw_msg, Ordering::Relaxed);
    MMSYSERR_NOERROR
}

/// TODO(port): sysex buffers are not sent anywhere; count them so event
/// parsing can still be asserted.
#[must_use]
pub fn midi_out_long_msg(_hmo: HMIDIOUT, _pmh: *mut MIDIHDR, _cb_mdh: UINT) -> UINT {
    LONG_MSG_COUNT.fetch_add(1, Ordering::Relaxed);
    MMSYSERR_NOERROR
}

#[must_use]
pub fn midi_out_prepare_header(_hmo: HMIDIOUT, _pmh: *mut MIDIHDR, _cb_mdh: UINT) -> UINT {
    MMSYSERR_NOERROR
}
#[must_use]
pub fn midi_out_unprepare_header(_hmo: HMIDIOUT, _pmh: *mut MIDIHDR, _cb_mdh: UINT) -> UINT {
    MMSYSERR_NOERROR
}

/// TODO(port): no driver caps; leaves the name buffer empty.
#[must_use]
pub fn midi_out_get_dev_caps(_u_device_id: u32, caps: &mut MIDIOUTCAPS, _cb_caps: UINT) -> UINT {
    *caps = MIDIOUTCAPS::default();
    MMSYSERR_NOERROR
}

// Multimedia timer shims.
#[must_use]
pub fn time_get_dev_caps(caps: &mut TIMECAPS, _cb_caps: UINT) -> UINT {
    caps.wPeriodMin = 1;
    caps.wPeriodMax = 1000;
    MMSYSERR_NOERROR
}
// TODO(port): timers never fire without a real message loop.
pub fn time_begin_period(_u_period: UINT) -> UINT {
    MMSYSERR_NOERROR
}
pub fn time_end_period(_u_period: UINT) -> UINT {
    MMSYSERR_NOERROR
}
#[must_use]
pub fn time_set_event(
    _u_delay: UINT,
    _u_resolution: UINT,
    _lp_time_proc: LPTIMECALLBACK,
    _dw_user: DWORD_PTR,
    _u_flags: UINT,
) -> UINT {
    // TODO(port): a real timer would return a non-zero id; keep 0 so
    // `MidiTimer::StopTimer` takes the same "no timer" path as before start.
    0
}
pub fn time_kill_event(_u_timer_id: UINT) -> UINT {
    MMSYSERR_NOERROR
}

// ---------------------------------------------------------------------------
// Win32 timers, events and the BGM streaming thread
// ---------------------------------------------------------------------------

/// TODO(port): `SetTimer` never posts `WM_TIMER`.
pub fn set_timer(
    _hWnd: *mut c_void,
    _n_id_event: UINT,
    _u_elapse: UINT,
    _lp_timer_proc: Option<extern "C" fn(*mut c_void, UINT, usize, DWORD)>,
) -> UINT {
    1
}
/// TODO(port): `KillTimer` is a no-op.
pub fn kill_timer(_hWnd: *mut c_void, _u_id_event: UINT) -> BOOL {
    TRUE
}
/// Instrumentation: set by the shimmed `PostThreadMessage(WM_QUIT, ...)` so
/// [`msg_wait_for_multiple_objects`] loop can terminate without a real thread.
static BGM_THREAD_STOP: AtomicUsize = AtomicUsize::new(0);
#[must_use]
pub fn bgm_thread_stop_requested() -> bool {
    BGM_THREAD_STOP.load(Ordering::Relaxed) != 0
}
pub fn bgm_thread_continue() {
    BGM_THREAD_STOP.store(0, Ordering::Relaxed);
}

/// TODO(port): no thread to notify; records the `WM_QUIT` request instead.
pub fn post_thread_message(
    _id_thread: DWORD,
    msg: UINT,
    _w_param: WPARAM,
    _l_param: LPARAM,
) -> BOOL {
    if msg == WM_QUIT {
        BGM_THREAD_STOP.store(1, Ordering::Relaxed);
        TRUE
    } else {
        FALSE
    }
}
/// TODO(port): no handle to wait on.
pub fn wait_for_single_object(_h_handle: *mut c_void, _dw_milliseconds: DWORD) -> DWORD {
    0
}
/// TODO(port): no kernel objects are created.
pub fn close_handle(_h: *mut c_void) -> BOOL {
    TRUE
}
pub fn create_event(
    _attrs: *const c_void,
    _manual_reset: BOOL,
    _initial_state: BOOL,
    _name: LPCTSTR,
) -> *mut c_void {
    // A non-null sentinel keeps the original "event created" branches live.
    std::ptr::dangling_mut::<c_void>()
}
pub const QS_ALLEVENTS: DWORD = 0x00bf;
pub const WM_QUIT: UINT = 0x0012;
pub const INFINITE: DWORD = u32::MAX;
pub const WAIT_OBJECT_0: DWORD = 0;
pub const WAIT_OBJECT_0_PLUS_1: DWORD = 1;

/// TODO(port): without a real message queue this reports that messages are
/// available; [`peek_message`] then reports none, which ends the shimmed
/// streaming loop instead of spinning forever.
#[must_use]
pub fn msg_wait_for_multiple_objects(
    _n_count: DWORD,
    _lp_handles: *const *mut c_void,
    _wait_all: BOOL,
    _timeout: DWORD,
    _wake_mask: DWORD,
) -> DWORD {
    WAIT_OBJECT_0_PLUS_1
}

/// TODO(port): no messages are ever queued.
#[must_use]
pub fn peek_message(
    msg: &mut MSG,
    _hWnd: *mut c_void,
    _filter_min: UINT,
    _filter_max: UINT,
    _remove_msg: UINT,
) -> BOOL {
    msg.message = 0;
    FALSE
}

// ---------------------------------------------------------------------------
// GDI (text-to-texture helper)
// ---------------------------------------------------------------------------

pub type HFONT = *mut c_void;
pub type HGDIOBJ = *mut c_void;
pub type HBITMAP = *mut c_void;

pub const FW_REGULAR: i32 = 400;
pub const FW_BOLD: i32 = 700;
pub const FW_SEMIBOLD: i32 = 600;
pub const DEFAULT_CHARSET: u8 = 1;
pub const SHIFTJIS_CHARSET: u8 = 128;
pub const OUT_DEFAULT_PRECIS: u8 = 0;
pub const CLIP_DEFAULT_PRECIS: u8 = 0;
pub const DEFAULT_QUALITY: u8 = 0;
pub const ANTIALIASED_QUALITY: u8 = 4;
pub const FF_ROMAN: u8 = 16;
pub const FF_MODERN: u8 = 48;
pub const DEFAULT_PITCH: u8 = 0;
pub const FIXED_PITCH: u8 = 1;
pub const TRANSPARENT: i32 = 1;
pub const BI_RGB: DWORD = 0;
pub const BI_BITFIELDS: DWORD = 3;

/// `TH_JP_FONT_NAME` from `i18n.tpl`.
pub const TH_FONT_NAME: &str = "ＭＳ ゴシック";

/// Win32 `BITMAPV4HEADER` (108 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct BITMAPV4HEADER {
    pub bV4Size: DWORD,
    pub bV4Width: i32,
    pub bV4Height: i32,
    pub bV4Planes: u16,
    pub bV4BitCount: u16,
    pub bV4V4Compression: DWORD,
    pub bV4SizeImage: DWORD,
    pub bV4XPelsPerMeter: i32,
    pub bV4YPelsPerMeter: i32,
    pub bV4ClrUsed: DWORD,
    pub bV4ClrImportant: DWORD,
    pub bV4RedMask: DWORD,
    pub bV4GreenMask: DWORD,
    pub bV4BlueMask: DWORD,
    pub bV4AlphaMask: DWORD,
    pub bV4CSType: DWORD,
    pub bV4Endpoints: [u32; 9],
    pub bV4GammaRed: DWORD,
    pub bV4GammaGreen: DWORD,
    pub bV4GammaBlue: DWORD,
}

#[repr(C)]
#[derive(Debug)]
pub struct DibSectionShim {
    /// Backing pixels; the pointer handed to GDI (and stored in `TextHelper`)
    /// points into this allocation.
    pub data: Vec<u8>,
}

const DIB_HANDLE_BASE: usize = 10;

thread_local! {
    static DIB_SECTIONS: RefCell<Vec<Option<DibSectionShim>>> = const { RefCell::new(Vec::new()) };
}

/// TODO(port): no real DIB section; allocate the pixel buffer in `DIB_SECTIONS`
/// and return an opaque handle through both the return value and `ppvBits`.
pub fn create_dib_section(info: &BITMAPV4HEADER, ppvBits: &mut *mut c_void) -> HBITMAP {
    let section = DibSectionShim {
        data: vec![0u8; info.bV4SizeImage as usize],
    };
    let handle = DIB_SECTIONS.with(|cell| {
        let mut list = cell.borrow_mut();
        if let Some(idx) = list.iter().position(Option::is_none) {
            list[idx] = Some(section);
            idx + DIB_HANDLE_BASE
        } else {
            list.push(Some(section));
            list.len() - 1 + DIB_HANDLE_BASE
        }
    });
    let ptr = handle as *mut c_void;
    *ppvBits = ptr;
    ptr
}

pub fn with_dib_bytes<R>(handle: HGDIOBJ, f: impl FnOnce(&[u8]) -> R) -> Option<R> {
    let idx = (handle as usize).checked_sub(DIB_HANDLE_BASE)?;
    DIB_SECTIONS.with(|cell| cell.borrow().get(idx)?.as_ref().map(|s| f(&s.data)))
}

pub fn with_dib_bytes_mut<R>(handle: HGDIOBJ, f: impl FnOnce(&mut [u8]) -> R) -> Option<R> {
    let idx = (handle as usize).checked_sub(DIB_HANDLE_BASE)?;
    DIB_SECTIONS.with(|cell| {
        cell.borrow_mut()
            .get_mut(idx)?
            .as_mut()
            .map(|s| f(&mut s.data))
    })
}

/// TODO(port): no real device context. A sentinel handle keeps the
/// allocate/release branches of `TextHelper` intact.
#[must_use]
pub fn create_compatible_dc(_hdc: HDC) -> HDC {
    2usize as *mut c_void
}

thread_local! {
    static SELECTED_GDI_OBJECTS: RefCell<std::collections::HashMap<usize, HGDIOBJ>> =
        RefCell::new(std::collections::HashMap::new());
}

/// TODO(port): remembers the selected object per DC but does not rasterize
/// anything. Returns the previous GDI object like Win32 `SelectObject`.
#[must_use]
pub fn select_object(hdc: HDC, hgdiobj: HGDIOBJ) -> HGDIOBJ {
    if hdc.is_null() {
        return ptr::null_mut();
    }
    SELECTED_GDI_OBJECTS.with(|cell| {
        let previous = cell
            .borrow_mut()
            .insert(hdc as usize, hgdiobj)
            .unwrap_or_else(std::ptr::dangling_mut::<c_void>);
        if previous.is_null() {
            std::ptr::dangling_mut::<c_void>()
        } else {
            previous
        }
    })
}
pub fn delete_dc(_hdc: HDC) -> BOOL {
    TRUE
}
/// TODO(port): frees the DIB section created by [`create_dib_section`].
pub fn delete_object(obj: HGDIOBJ) -> BOOL {
    if let Some(idx) = (obj as usize).checked_sub(DIB_HANDLE_BASE) {
        DIB_SECTIONS.with(|cell| {
            let mut list = cell.borrow_mut();
            if let Some(slot) = list.get_mut(idx) {
                *slot = None;
            }
        });
    }
    TRUE
}

/// TODO(port): returns a sentinel font handle; no real GDI font is created.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn create_font(
    _height: i32,
    _width: i32,
    _escapement: i32,
    _orientation: i32,
    _weight: i32,
    _italic: BOOL,
    _underline: BOOL,
    _strike_out: BOOL,
    _char_set: u8,
    _out_precision: u8,
    _clip_precision: u8,
    _quality: u8,
    _pitch_and_family: u8,
    _face_name: &CStr,
) -> HFONT {
    3usize as *mut c_void
}

pub fn set_bk_mode(_hdc: HDC, _mode: i32) -> BOOL {
    TRUE
}
pub fn set_text_color(_hdc: HDC, _color: crate::compat::D3DCOLOR) -> crate::compat::D3DCOLOR {
    0
}

/// Instrumentation: number of `DrawText`/`TextOut` calls made by the ports.
static GDI_DRAW_CALLS: AtomicUsize = AtomicUsize::new(0);
#[must_use]
pub fn gdi_draw_calls() -> usize {
    GDI_DRAW_CALLS.load(Ordering::Relaxed)
}
pub fn reset_gdi_instrumentation() {
    GDI_DRAW_CALLS.store(0, Ordering::Relaxed);
}

/// TODO(port): no glyph rasterization; count the call and return the
/// conventional "text drawn" result.
#[must_use]
pub fn draw_text(_hdc: HDC, _text: &[u8], rect: *mut crate::compat::RECT, _flags: UINT) -> i32 {
    if !rect.is_null() {
        GDI_DRAW_CALLS.fetch_add(1, Ordering::Relaxed);
    }
    1
}
#[must_use]
pub fn text_out(_hdc: HDC, _x: i32, _y: i32, _text: &[u8]) -> BOOL {
    // `TextOut` is called even for an empty string by the original.
    GDI_DRAW_CALLS.fetch_add(1, Ordering::Relaxed);
    TRUE
}

// ---------------------------------------------------------------------------
// DirectX 8 surfaces used by `TextHelper_RenderTextToTexture`
// ---------------------------------------------------------------------------

/// D3D8 pixel formats used by the text helper. `ForceDword` is `(D3DFORMAT)-1`.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum D3DFormat {
    Unknown = 0,
    A8R8G8B8 = 21,
    X8R8G8B8 = 22,
    R5G6B5 = 23,
    X1R5G5B5 = 24,
    A1R5G5B5 = 25,
    A4R4G4B4 = 26,
    ForceDword = u32::MAX,
}

/// The fields of `D3DSURFACE_DESC` read by the text helper.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct D3DSurfaceDesc {
    pub format: D3DFormat,
    pub width: u32,
    pub height: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct D3DLockedRect {
    pub pitch: i32,
    pub pBits: *mut c_void,
}

#[derive(Debug)]
pub struct Direct3DSurface8 {
    pub desc: D3DSurfaceDesc,
    pub pitch: i32,
    pub pixels: Vec<u8>,
}

impl Direct3DSurface8 {
    // TODO(port): real D3D8 `GetDesc`.
    pub fn GetDesc(&self, out: &mut D3DSurfaceDesc) -> HRESULT {
        *out = self.desc;
        S_OK
    }

    // TODO(port): real D3D8 `LockRect`; the shim exposes the whole surface as
    // one contiguous slice.
    pub fn lock_pixels(&mut self) -> (i32, &mut [u8]) {
        (self.pitch, &mut self.pixels)
    }

    /// TODO(port): real `D3DXLoadSurfaceFromSurface` within a single texture surface.
    pub fn copy_rect_from_self(
        &mut self,
        dest_rect: &crate::compat::RECT,
        src_rect: &crate::compat::RECT,
    ) -> HRESULT {
        let snapshot = Direct3DSurface8 {
            desc: self.desc,
            pitch: self.pitch,
            pixels: self.pixels.clone(),
        };
        blit_surface(&snapshot, self, dest_rect, src_rect);
        S_OK
    }

    /// Copies (and scales) a rectangle from this surface into `dest`, like
    /// `D3DXLoadSurfaceFromSurface`.
    pub fn copy_rect_to_surface(
        &self,
        dest: &mut Direct3DSurface8,
        dest_rect: &crate::compat::RECT,
        src_rect: &crate::compat::RECT,
    ) -> HRESULT {
        blit_surface(self, dest, dest_rect, src_rect);
        S_OK
    }
}

fn format_bpp(format: D3DFormat) -> Option<usize> {
    match format {
        D3DFormat::A8R8G8B8 | D3DFormat::X8R8G8B8 => Some(4),
        D3DFormat::R5G6B5
        | D3DFormat::X1R5G5B5
        | D3DFormat::A1R5G5B5
        | D3DFormat::A4R4G4B4 => Some(2),
        D3DFormat::Unknown | D3DFormat::ForceDword => None,
    }
}

fn pixel_offset(surface: &Direct3DSurface8, x: i32, y: i32) -> Option<usize> {
    if x < 0 || y < 0 || x >= surface.desc.width as i32 || y >= surface.desc.height as i32 {
        return None;
    }
    let bpp = format_bpp(surface.desc.format)?;
    let stride = surface.pitch.max(0) as usize;
    let offset = (y as usize).checked_mul(stride)?.checked_add((x as usize).checked_mul(bpp)?)?;
    (offset + bpp <= surface.pixels.len()).then_some(offset)
}

fn decode_surface_pixel(surface: &Direct3DSurface8, x: i32, y: i32) -> [f32; 4] {
    let Some(offset) = pixel_offset(surface, x, y) else {
        return [0.0; 4];
    };
    let px = &surface.pixels[offset..];
    let (r, g, b, a) = match surface.desc.format {
        D3DFormat::A8R8G8B8 | D3DFormat::X8R8G8B8 => {
            let a = if surface.desc.format == D3DFormat::X8R8G8B8 {
                255
            } else {
                px[3]
            };
            (px[2], px[1], px[0], a)
        }
        D3DFormat::R5G6B5 => {
            let word = u16::from_le_bytes([px[0], px[1]]);
            let r = ((word >> 11) & 0x1f) as u8;
            let g = ((word >> 5) & 0x3f) as u8;
            let b = (word & 0x1f) as u8;
            (
                (r * 255 + 15) / 31,
                (g * 255 + 31) / 63,
                (b * 255 + 15) / 31,
                255,
            )
        }
        D3DFormat::X1R5G5B5 | D3DFormat::A1R5G5B5 => {
            let word = u16::from_le_bytes([px[0], px[1]]);
            let r = ((word >> 10) & 0x1f) as u8;
            let g = ((word >> 5) & 0x1f) as u8;
            let b = (word & 0x1f) as u8;
            let a = if surface.desc.format == D3DFormat::A1R5G5B5 && (word & 0x8000) != 0 {
                255
            } else {
                0
            };
            (
                (r * 255 + 15) / 31,
                (g * 255 + 15) / 31,
                (b * 255 + 15) / 31,
                a,
            )
        }
        D3DFormat::A4R4G4B4 => {
            let word = u16::from_le_bytes([px[0], px[1]]);
            let r = ((word >> 8) & 0x0f) as u8;
            let g = ((word >> 4) & 0x0f) as u8;
            let b = (word & 0x0f) as u8;
            let a = ((word >> 12) & 0x0f) as u8;
            (r * 17, g * 17, b * 17, a * 17)
        }
        D3DFormat::Unknown | D3DFormat::ForceDword => (0, 0, 0, 0),
    };
    [
        f32::from(r) / 255.0,
        f32::from(g) / 255.0,
        f32::from(b) / 255.0,
        f32::from(a) / 255.0,
    ]
}

fn write_surface_pixel(surface: &mut Direct3DSurface8, x: i32, y: i32, rgba: [f32; 4]) {
    let Some(offset) = pixel_offset(surface, x, y) else {
        return;
    };
    let clamp = |v: f32| v.clamp(0.0, 1.0);
    let r = clamp(rgba[0]);
    let g = clamp(rgba[1]);
    let b = clamp(rgba[2]);
    let a = clamp(rgba[3]);
    let to_u8 = |v: f32| (v * 255.0 + 0.5) as u8;
    match surface.desc.format {
        D3DFormat::A8R8G8B8 | D3DFormat::X8R8G8B8 => {
            surface.pixels[offset] = to_u8(b);
            surface.pixels[offset + 1] = to_u8(g);
            surface.pixels[offset + 2] = to_u8(r);
            surface.pixels[offset + 3] = if surface.desc.format == D3DFormat::A8R8G8B8 {
                to_u8(a)
            } else {
                0
            };
        }
        D3DFormat::R5G6B5 => {
            let r5 = (r * 31.0 + 0.5) as u16;
            let g6 = (g * 63.0 + 0.5) as u16;
            let b5 = (b * 31.0 + 0.5) as u16;
            let word = (r5 << 11) | (g6 << 5) | b5;
            let bytes = word.to_le_bytes();
            surface.pixels[offset] = bytes[0];
            surface.pixels[offset + 1] = bytes[1];
        }
        D3DFormat::X1R5G5B5 | D3DFormat::A1R5G5B5 => {
            let r5 = (r * 31.0 + 0.5) as u16;
            let g5 = (g * 31.0 + 0.5) as u16;
            let b5 = (b * 31.0 + 0.5) as u16;
            let alpha = if surface.desc.format == D3DFormat::A1R5G5B5 && a >= 0.5 {
                0x8000
            } else {
                0
            };
            let word = alpha | (r5 << 10) | (g5 << 5) | b5;
            let bytes = word.to_le_bytes();
            surface.pixels[offset] = bytes[0];
            surface.pixels[offset + 1] = bytes[1];
        }
        D3DFormat::A4R4G4B4 => {
            let r4 = (r * 15.0 + 0.5) as u16;
            let g4 = (g * 15.0 + 0.5) as u16;
            let b4 = (b * 15.0 + 0.5) as u16;
            let a4 = (a * 15.0 + 0.5) as u16;
            let word = (a4 << 12) | (r4 << 8) | (g4 << 4) | b4;
            let bytes = word.to_le_bytes();
            surface.pixels[offset] = bytes[0];
            surface.pixels[offset + 1] = bytes[1];
        }
        D3DFormat::Unknown | D3DFormat::ForceDword => {}
    }
}

fn sample_surface_rgba(surface: &Direct3DSurface8, fx: f32, fy: f32) -> [f32; 4] {
    let max_x = surface.desc.width.saturating_sub(1) as f32;
    let max_y = surface.desc.height.saturating_sub(1) as f32;
    let fx = fx.clamp(0.0, max_x);
    let fy = fy.clamp(0.0, max_y);
    let x0 = fx.floor() as i32;
    let y0 = fy.floor() as i32;
    let x1 = (x0 + 1).min(max_x as i32);
    let y1 = (y0 + 1).min(max_y as i32);
    let tx = fx - x0 as f32;
    let ty = fy - y0 as f32;
    let p00 = decode_surface_pixel(surface, x0, y0);
    let p10 = decode_surface_pixel(surface, x1, y0);
    let p01 = decode_surface_pixel(surface, x0, y1);
    let p11 = decode_surface_pixel(surface, x1, y1);
    let mut out = [0.0f32; 4];
    for i in 0..4 {
        let top = p00[i] + (p10[i] - p00[i]) * tx;
        let bottom = p01[i] + (p11[i] - p01[i]) * tx;
        out[i] = top + (bottom - top) * ty;
    }
    out
}

fn blit_surface(
    src: &Direct3DSurface8,
    dst: &mut Direct3DSurface8,
    dest_rect: &crate::compat::RECT,
    src_rect: &crate::compat::RECT,
) {
    let dst_left = dest_rect.left;
    let dst_top = dest_rect.top;
    let dst_w = dest_rect
        .right
        .saturating_sub(dest_rect.left)
        .max(0) as usize;
    let dst_h = dest_rect
        .bottom
        .saturating_sub(dest_rect.top)
        .max(0) as usize;
    let src_w = src_rect.right.saturating_sub(src_rect.left).max(0);
    let src_h = src_rect.bottom.saturating_sub(src_rect.top).max(0);
    if dst_w == 0 || dst_h == 0 || src_w <= 0 || src_h <= 0 {
        return;
    }
    if format_bpp(src.desc.format).is_none() || format_bpp(dst.desc.format).is_none() {
        return;
    }
    let mut pixels = Vec::with_capacity(dst_w * dst_h * 4);
    for dy in 0..dst_h {
        let fy = src_rect.top as f32
            + ((dy as f32 + 0.5) * src_h as f32 / dst_h as f32)
            - 0.5;
        for dx in 0..dst_w {
            let fx = src_rect.left as f32
                + ((dx as f32 + 0.5) * src_w as f32 / dst_w as f32)
                - 0.5;
            let rgba = sample_surface_rgba(src, fx, fy);
            pixels.extend_from_slice(&rgba);
        }
    }
    for dy in 0..dst_h {
        let y = dst_top as i32 + dy as i32;
        for dx in 0..dst_w {
            let x = dst_left as i32 + dx as i32;
            let base = (dy * dst_w + dx) * 4;
            write_surface_pixel(
                dst,
                x,
                y,
                [pixels[base], pixels[base + 1], pixels[base + 2], pixels[base + 3]],
            );
        }
    }
}

#[derive(Debug)]
pub struct Direct3DTexture8 {
    pub surface: Direct3DSurface8,
}

// ---------------------------------------------------------------------------
// Not-yet-ported game objects and globals
// ---------------------------------------------------------------------------

/// TODO(port): from `Supervisor.hpp`.
pub const GAME_WINDOW_WIDTH: i32 = 640;

/// TODO(port): `enum MusicMode` from `Supervisor.hpp`.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MusicMode {
    Off = 0,
    Wav = 1,
    Midi = 2,
}

/// TODO(port): `GameConfiguration` fields used by the sound ports.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct SoundConfigShim {
    pub music_mode: u8,
    pub play_sounds: u8,
}

impl Default for SoundConfigShim {
    fn default() -> Self {
        Self {
            music_mode: MusicMode::Midi as u8,
            play_sounds: 1,
        }
    }
}

/// TODO(port): replace with the real `D3DDevice8` image-surface method.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct D3dDeviceShim;

impl D3dDeviceShim {
    /// TODO(port): creates the 640x64 A1R5G5B5 text buffer surface.
    #[must_use]
    pub fn create_image_surface(
        &mut self,
        width: u32,
        height: u32,
        format: D3DFormat,
        out: &mut Option<Box<Direct3DSurface8>>,
    ) -> HRESULT {
        let bit_count = match format {
            D3DFormat::A8R8G8B8 | D3DFormat::X8R8G8B8 => 4usize,
            _ => 2usize,
        };
        let pitch = (width as usize * bit_count + 3) & !3;
        *out = Some(Box::new(Direct3DSurface8 {
            desc: D3DSurfaceDesc {
                format,
                width,
                height,
            },
            pitch: pitch as i32,
            pixels: vec![0u8; pitch * height as usize],
        }));
        S_OK
    }
}

/// TODO(port): replace with the real `Supervisor` from `Supervisor.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct SupervisorShim {
    pub hwnd_game_window: HWND,
    pub d3d_device: D3dDeviceShim,
    pub cfg: SoundConfigShim,
}

impl Default for SupervisorShim {
    fn default() -> Self {
        Self {
            hwnd_game_window: 4usize as *mut c_void,
            d3d_device: D3dDeviceShim,
            cfg: SoundConfigShim::default(),
        }
    }
}

/// TODO(port): replace with the real `GameManager` from `GameManager.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GameManagerShim {
    /// TODO(port): real fields.
    pub unused: u8,
}

/// TODO(port): replace with the real `Pbg3Archive` from `Pbg3Archive.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Pbg3ArchiveShim {
    /// TODO(port): real fields.
    pub unused: u8,
}

thread_local! {
    pub static SOUND_SUPERVISOR: RefCell<SupervisorShim> = RefCell::new(SupervisorShim::default());
    pub static SOUND_GAME_MANAGER: RefCell<GameManagerShim> = RefCell::new(GameManagerShim::default());
    pub static TEXT_BUFFER_SURFACE: RefCell<Option<Box<Direct3DSurface8>>> = const { RefCell::new(None) };
}

/// Syncs `SOUND_SUPERVISOR` config from the real `Supervisor` once initialized.
pub fn supervisor<R>(f: impl FnOnce(&mut SupervisorShim) -> R) -> R {
    let synced = crate::system::supervisor::with_supervisor(|real| {
        real.d3d_device
            .is_some()
            .then_some((real.hwnd_game_window, real.cfg.music_mode, real.cfg.play_sounds))
    });
    SOUND_SUPERVISOR.with(|cell| {
        let mut s = cell.borrow_mut();
        if let Some((hwnd, music_mode, play_sounds)) = synced {
            s.hwnd_game_window = hwnd;
            s.cfg.music_mode = music_mode;
            s.cfg.play_sounds = play_sounds;
        }
        f(&mut s)
    })
}

pub fn game_manager<R>(f: impl FnOnce(&mut GameManagerShim) -> R) -> R {
    SOUND_GAME_MANAGER.with(|cell| f(&mut cell.borrow_mut()))
}

/// TODO(port): apply `f` to the global text-buffer surface (or `None`).
pub fn text_buffer_surface<R>(f: impl FnOnce(Option<&mut Direct3DSurface8>) -> R) -> R {
    TEXT_BUFFER_SURFACE.with(|cell| f(cell.borrow_mut().as_deref_mut()))
}

/// TODO(port): stores the surface created by `TextHelper_CreateTextBuffer`.
pub fn set_text_buffer_surface(surface: Option<Box<Direct3DSurface8>>) {
    TEXT_BUFFER_SURFACE.with(|cell| *cell.borrow_mut() = surface);
}

/// TODO(port): `SAFE_RELEASE(g_TextBufferSurface)`.
pub fn release_text_buffer_surface() {
    TEXT_BUFFER_SURFACE.with(|cell| {
        *cell.borrow_mut() = None;
    });
}

// ---------------------------------------------------------------------------
// Error/log message ids (values live in the generated i18n header)
// ---------------------------------------------------------------------------

/// TODO(port): from the generated `i18n` header.
pub const TH_ERR_SOUNDPLAYER_FAILED_TO_INITIALIZE_OBJECT: &str =
    "CSoundManager::Initialize failed.";
/// TODO(port): from the generated `i18n` header.
pub const TH_DBG_SOUNDPLAYER_INIT_SUCCESS: &str = "SoundPlayer initialized.";
/// TODO(port): from the generated `i18n` header.
pub const TH_ERR_NOT_A_WAV_FILE_A: &str = "Not a WAV file: %s";
/// TODO(port): from the generated `i18n` header.
pub const TH_ERR_NOT_A_WAV_FILE_B: &str = "Not a WAV file: %s";
/// TODO(port): from the generated `i18n` header.
pub const TH_ERR_SOUNDPLAYER_FAILED_TO_CREATE_BGM_SOUND_BUFFER: &str =
    "Failed to create the BGM sound buffer.";
/// TODO(port): from the generated `i18n` header.
pub const TH_ERR_SOUNDPLAYER_FAILED_TO_LOAD_SOUND_FILE: &str = "Failed to load sound file: %s";
/// TODO(port): from the generated `i18n` header.
pub const TH_ERR_MIDI_FAILED_TO_READ_FILE: &str = "Failed to read MIDI file: %s";
/// TODO(port): from the generated `i18n` header.
pub const TH_JP_ERR_MIDI_NOT_LOADED: &str = "MIDI file not loaded.";

/// `ZUN_FREE` on a `Box<[u8]>` returned by `FileSystem::OpenPath`.
pub fn free_file_data(data: &mut Option<Vec<u8>>) {
    *data = None;
}

/// Helper used by both ports for the `g_GameErrorContext.Log` calls.
pub fn log_error(message: &str, arg: Option<&str>) {
    crate::core::GAME_ERROR_CONTEXT.with(|ctx| {
        let mut ctx = ctx.borrow_mut();
        match arg {
            Some(value) => {
                let value: &dyn std::fmt::Display = &value;
                ctx.log_fmt(
                    // No unwrap: an invalid message simply logs an empty format.
                    &std::ffi::CString::new(message).unwrap_or_default(),
                    &[value],
                )
            }
            None => ctx.log(message),
        }
    });
}

/// Helper for `DebugPrint` calls made by the sound ports.
pub fn debug(message: &str) {
    crate::debug_print!("{message}");
}

/// Unused `ZunResult` conversion helper kept so calls read like the C++ source.
#[must_use]
pub const fn from_bool(ok: BOOL) -> ZunResult {
    if ok == FALSE {
        ZunResult::ZunError
    } else {
        ZunResult::ZunSuccess
    }
}
