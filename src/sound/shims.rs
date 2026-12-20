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
    pub dwOffset: DWORD_PTR,
    pub adwReserved: [DWORD_PTR; 4],
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<TIMECAPS>() == 8);
#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<MIDIHDR>() == 0x28);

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

/// TODO(port): no MIDI device. Reports success without opening a handle.
#[must_use]
pub fn midi_out_open(
    _ph_midi_out: *mut HMIDIOUT,
    _u_device_id: u32,
    _dw_callback: DWORD_PTR,
    _dw_instance: DWORD_PTR,
    _dw_flags: DWORD,
) -> UINT {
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
pub const QS_ALLEVENTS: DWORD = 0x07ff;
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

/// TODO(port): remembers the selected object but does not rasterize anything.
#[must_use]
pub fn select_object(_hdc: HDC, _hgdiobj: HGDIOBJ) -> HGDIOBJ {
    ptr::null_mut()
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
pub fn text_out(_hdc: HDC, _x: i32, _y: i32, text: &[u8]) -> BOOL {
    if !text.is_empty() {
        GDI_DRAW_CALLS.fetch_add(1, Ordering::Relaxed);
    }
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
        let w = (dest_rect.right - dest_rect.left).max(0) as usize;
        let h = (dest_rect.bottom - dest_rect.top).max(0) as usize;
        let stride = self.pitch.max(0) as usize;
        for row in 0..h {
            let sy = (src_rect.top.max(0) as usize).saturating_add(row);
            let dy = (dest_rect.top.max(0) as usize).saturating_add(row);
            let sx = src_rect.left.max(0) as usize;
            let dx = dest_rect.left.max(0) as usize;
            if sy >= self.desc.height as usize || dy >= self.desc.height as usize {
                break;
            }
            let s_from = sy * stride + sx;
            let d_from = dy * stride + dx;
            let count = w
                .min(stride.saturating_sub(sx))
                .min(stride.saturating_sub(dx));
            if s_from.saturating_add(count) <= self.pixels.len()
                && d_from.saturating_add(count) <= self.pixels.len()
            {
                self.pixels.copy_within(s_from..s_from + count, d_from);
            }
        }
        S_OK
    }

    /// Copies a rectangle from this surface into `dest`.
    pub fn copy_rect_to_surface(
        &self,
        dest: &mut Direct3DSurface8,
        dest_rect: &crate::compat::RECT,
        src_rect: &crate::compat::RECT,
    ) -> HRESULT {
        let w = (dest_rect.right - dest_rect.left).max(0) as usize;
        let h = (dest_rect.bottom - dest_rect.top).max(0) as usize;
        let src_stride = self.pitch.max(0) as usize;
        let dst_stride = dest.pitch.max(0) as usize;
        for row in 0..h {
            let sy = (src_rect.top.max(0) as usize).saturating_add(row);
            let dy = (dest_rect.top.max(0) as usize).saturating_add(row);
            let sx = src_rect.left.max(0) as usize;
            let dx = dest_rect.left.max(0) as usize;
            if sy >= self.desc.height as usize || dy >= dest.desc.height as usize {
                break;
            }
            let s_from = sy * src_stride + sx;
            let d_from = dy * dst_stride + dx;
            let count = w
                .min(src_stride.saturating_sub(sx))
                .min(dst_stride.saturating_sub(dx));
            if s_from.saturating_add(count) <= self.pixels.len()
                && d_from.saturating_add(count) <= dest.pixels.len()
            {
                dest.pixels[d_from..d_from + count]
                    .copy_from_slice(&self.pixels[s_from..s_from + count]);
            }
        }
        S_OK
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
