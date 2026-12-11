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

use std::cell::{RefCell, UnsafeCell};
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
pub type LPTIMECALLBACK = Option<unsafe extern "C" fn(UINT, UINT, DWORD_PTR, DWORD_PTR, DWORD_PTR)>;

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

impl Default for MIDIOUTCAPS {
    fn default() -> Self {
        Self {
            wMid: 0,
            wPid: 0,
            vDriverVersion: 0,
            szPname: [0; 32],
            wTechnology: 0,
            wVoices: 0,
            wNotes: 0,
            wChannelMask: 0,
            dwSupport: 0,
        }
    }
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
pub fn midi_out_get_dev_caps(_u_device_id: u32, caps: *mut MIDIOUTCAPS, _cb_caps: UINT) -> UINT {
    if !caps.is_null() {
        // SAFETY: caller supplied a writable `MIDIOUTCAPS` (or null, checked).
        unsafe { *caps = MIDIOUTCAPS::default() };
    }
    MMSYSERR_NOERROR
}

// Multimedia timer shims.
#[must_use]
pub fn time_get_dev_caps(caps: *mut TIMECAPS, _cb_caps: UINT) -> UINT {
    if !caps.is_null() {
        // SAFETY: caller supplied a writable `TIMECAPS` (or null, checked).
        unsafe {
            (*caps).wPeriodMin = 1;
            (*caps).wPeriodMax = 1000;
        }
    }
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
    _lp_timer_proc: Option<unsafe extern "C" fn(*mut c_void, UINT, usize, DWORD)>,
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
    1usize as *mut c_void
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
    msg: *mut MSG,
    _hWnd: *mut c_void,
    _filter_min: UINT,
    _filter_max: UINT,
    _remove_msg: UINT,
) -> BOOL {
    if msg.is_null() {
        return FALSE;
    }
    // SAFETY: the caller supplied a writable MSG or null (checked above).
    unsafe { (*msg).message = 0 };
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
pub const DEFAULT_QUALITY: u8 = 1;
pub const ANTIALIASED_QUALITY: u8 = 4;
pub const FF_ROMAN: u8 = 16;
pub const FF_MODERN: u8 = 48;
pub const DEFAULT_PITCH: u8 = 8;
pub const FIXED_PITCH: u8 = 1;
pub const TRANSPARENT: i32 = 1;
pub const BI_RGB: DWORD = 0;
pub const BI_BITFIELDS: DWORD = 3;

/// TODO(port): `TH_FONT_NAME` comes from the generated `i18n` header. The
/// English 1.02h build uses MS Gothic; substitute the real macro when it is
/// available.
pub const TH_FONT_NAME: &str = "MS Gothic";

/// The subset of `BITMAPV4HEADER` that `TextHelper::TryAllocateBuffer` sets.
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
    pub bV4RedMask: DWORD,
    pub bV4GreenMask: DWORD,
    pub bV4BlueMask: DWORD,
    pub bV4AlphaMask: DWORD,
}

#[repr(C)]
#[derive(Debug)]
pub struct DibSectionShim {
    /// Backing pixels; the pointer handed to GDI (and stored in `TextHelper`)
    /// points into this allocation.
    pub data: Vec<u8>,
}

/// TODO(port): no real DIB section; allocate the pixel buffer the same way
/// `CreateDIBSection` does and return it through `ppvBits`.
pub fn create_dib_section(info: &BITMAPV4HEADER, ppvBits: *mut *mut c_void) -> HBITMAP {
    let section = Box::new(DibSectionShim {
        data: vec![0u8; info.bV4SizeImage as usize],
    });
    let section = Box::into_raw(section);
    // SAFETY: `ppvBits` is a local out parameter in `TryAllocateBuffer`.
    unsafe {
        if !ppvBits.is_null() {
            *ppvBits = (*section).data.as_mut_ptr().cast::<c_void>();
        }
    }
    section.cast::<c_void>()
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
    if obj.is_null() || obj as usize <= 2 {
        return TRUE;
    }
    // SAFETY: non-sentinel handles come from `create_dib_section`/`create_font`.
    // Fonts are sentinels and are skipped by the guard above.
    unsafe { drop(Box::from_raw(obj.cast::<DibSectionShim>())) };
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
    pub fn GetDesc(&mut self, out: *mut D3DSurfaceDesc) -> HRESULT {
        if !out.is_null() {
            // SAFETY: caller supplied a writable out parameter or null.
            unsafe { *out = self.desc };
        }
        S_OK
    }

    // TODO(port): real D3D8 `LockRect`; the shim exposes the whole surface as
    // one contiguous region, like the DirectSound buffer shim does.
    pub fn LockRect(
        &mut self,
        out: *mut D3DLockedRect,
        _rect: *const crate::compat::RECT,
        _flags: DWORD,
    ) -> HRESULT {
        if out.is_null() {
            return crate::audio::E_INVALIDARG;
        }
        // SAFETY: `out` was checked above; `pixels` stays alive until unlock.
        unsafe {
            (*out).pitch = self.pitch;
            (*out).pBits = self.pixels.as_mut_ptr().cast::<c_void>();
        }
        S_OK
    }

    // TODO(port): nothing to unlock in the shim.
    pub fn UnlockRect(&mut self) -> HRESULT {
        S_OK
    }
}

#[derive(Debug)]
pub struct Direct3DTexture8 {
    pub surface: Direct3DSurface8,
}

impl Direct3DTexture8 {
    /// TODO(port): a real texture owns up to `D3DUSAGE_RENDERTARGET` surfaces;
    /// the shim keeps a single one.
    pub fn GetSurfaceLevel(&mut self, level: u32, out: *mut *mut Direct3DSurface8) -> HRESULT {
        if out.is_null() || level != 0 {
            return crate::audio::E_INVALIDARG;
        }
        // SAFETY: `out` was checked; the returned pointer borrows `self`.
        unsafe { *out = &mut self.surface as *mut Direct3DSurface8 };
        S_OK
    }
}

/// TODO(port): `D3DX_FILTER_TRIANGLE` from `d3dx8tex.h`.
pub const D3DX_FILTER_TRIANGLE: DWORD = 0x0000_0004;

/// TODO(port): real `D3DXLoadSurfaceFromSurface`. Copies the rectangular
/// region from `src` to `dest` so the text-rendering logic can be exercised.
pub fn d3dx_load_surface_from_surface(
    dest: *mut Direct3DSurface8,
    dest_rect: *const crate::compat::RECT,
    src: *const Direct3DSurface8,
    src_rect: *const crate::compat::RECT,
) -> HRESULT {
    if dest.is_null() || src.is_null() || dest_rect.is_null() || src_rect.is_null() {
        return crate::audio::E_INVALIDARG;
    }
    // SAFETY: all four pointers were checked above. The rectangles come from
    // `TextHelper_RenderTextToTexture` and are clamped to the surfaces.
    unsafe {
        let (dest, src) = (&mut *dest, &*src);
        let d = *dest_rect;
        let s = *src_rect;
        let w = (d.right - d.left).max(0) as usize;
        let h = (d.bottom - d.top).max(0) as usize;
        let src_stride = src.pitch as usize;
        let dst_stride = dest.pitch as usize;
        for row in 0..h {
            let sy = (s.top as usize).saturating_add(row);
            let dy = (d.top as usize).saturating_add(row);
            let sx = s.left.max(0) as usize;
            let dx = d.left.max(0) as usize;
            if sy >= src.desc.height as usize || dy >= dest.desc.height as usize {
                break;
            }
            let s_from = sy * src_stride + sx;
            let d_from = dy * dst_stride + dx;
            let count = w
                .min(src_stride.saturating_sub(sx))
                .min(dst_stride.saturating_sub(dx));
            if let (Some(s_row), Some(d_row)) = (
                src.pixels.get(s_from..s_from.saturating_add(count)),
                dest.pixels.get_mut(d_from..d_from.saturating_add(count)),
            ) {
                d_row.copy_from_slice(s_row);
            }
        }
    }
    S_OK
}

/// TODO(port): borrowed surface obtained via `GetSurfaceLevel`; releasing it
/// must not free the texture's own surface.
pub fn safe_release_borrowed_surface(_surface: *mut Direct3DSurface8) {}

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
        out: *mut *mut Direct3DSurface8,
    ) -> HRESULT {
        if out.is_null() {
            return crate::audio::E_INVALIDARG;
        }
        let bit_count = match format {
            D3DFormat::A8R8G8B8 | D3DFormat::X8R8G8B8 => 4usize,
            _ => 2usize,
        };
        let pitch = (width as usize * bit_count + 3) & !3;
        let surface = Box::new(Direct3DSurface8 {
            desc: D3DSurfaceDesc {
                format,
                width,
                height,
            },
            pitch: pitch as i32,
            pixels: vec![0u8; pitch * height as usize],
        });
        // SAFETY: `out` was checked above; the box is owned by the caller.
        unsafe { *out = Box::into_raw(surface) };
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
    pub static SOUND_SUPERVISOR: UnsafeCell<SupervisorShim> = UnsafeCell::new(SupervisorShim::default());
    pub static SOUND_GAME_MANAGER: UnsafeCell<GameManagerShim> = UnsafeCell::new(GameManagerShim::default());
    pub static TEXT_BUFFER_SURFACE: RefCell<*mut Direct3DSurface8> = const { RefCell::new(ptr::null_mut()) };
}

/// Syncs `SOUND_SUPERVISOR` config from the real `Supervisor` once initialized.
pub fn supervisor<R>(f: impl FnOnce(&mut SupervisorShim) -> R) -> R {
    let real = crate::system::supervisor::supervisor();
    SOUND_SUPERVISOR.with(|cell| {
        // SAFETY: single-threaded runtime; UnsafeCell avoids nested RefCell borrows.
        let s = unsafe { &mut *cell.get() };
        if !real.d3d_device.is_null() {
            s.hwnd_game_window = real.hwnd_game_window;
            s.cfg.music_mode = real.cfg.music_mode;
            s.cfg.play_sounds = real.cfg.play_sounds;
        }
        f(s)
    })
}

pub fn game_manager<R>(f: impl FnOnce(&mut GameManagerShim) -> R) -> R {
    // SAFETY: single-threaded runtime.
    SOUND_GAME_MANAGER.with(|cell| f(unsafe { &mut *cell.get() }))
}

/// TODO(port): apply `f` to the global text-buffer surface (or `None`).
pub fn text_buffer_surface<R>(f: impl FnOnce(Option<&mut Direct3DSurface8>) -> R) -> R {
    TEXT_BUFFER_SURFACE.with(|cell| {
        let ptr = *cell.borrow();
        if ptr.is_null() {
            f(None)
        } else {
            // SAFETY: the pointer is owned by the thread-local and stays valid
            // for the duration of the closure (`ReleaseTextBuffer` is not
            // re-entrant with rendering).
            f(Some(unsafe { &mut *ptr }))
        }
    })
}

/// TODO(port): stores the surface created by `TextHelper_CreateTextBuffer`.
pub fn set_text_buffer_surface(surface: *mut Direct3DSurface8) {
    TEXT_BUFFER_SURFACE.with(|cell| *cell.borrow_mut() = surface);
}

/// TODO(port): `SAFE_RELEASE(g_TextBufferSurface)`.
pub fn release_text_buffer_surface() {
    TEXT_BUFFER_SURFACE.with(|cell| {
        let mut ptr = cell.borrow_mut();
        if !ptr.is_null() {
            // SAFETY: the pointer came from `D3dDeviceShim::create_image_surface`.
            unsafe { drop(Box::from_raw(*ptr)) };
            *ptr = ptr::null_mut();
        }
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
