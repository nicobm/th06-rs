//! Port of `src/zwave.hpp` / `src/zwave.cpp`: the DirectSound framework used
//! by th06 for sound effects and streamed music.
//!
//! `zwave` holds the four original classes; `dsound_shim` holds the small
//! DirectSound/WinMM stand-ins they call into.

pub mod dsound_shim {
#![allow(non_snake_case, non_upper_case_globals)]
//! Pure-Rust model of the DirectSound 8 / WinMM surface used by `zwave.cpp`.
//!
//! The original talks to COM interfaces and the multimedia I/O API. Keeping
//! Rust objects with the same method names lets `zwave.rs` follow the C++
//! control flow without Windows. Sound buffers track format, playback cursor,
//! loop mode, volume and notification positions; actual PCM output is mixed by
//! [`crate::dsutil::output`] through the OxiSound backend. `mmio_*` is fully
//! implemented over a buffered WAVE image.

use crate::common::{c_void, DWORD, HANDLE, HRESULT, HWND, LONG, S_OK, UINT};
use std::cell::RefCell;
use std::ffi::c_char;
use std::rc::Rc;
use std::time::Instant;

pub type ULONG = u32;
/// `LPTSTR` is `LPSTR` in the non-unicode build used by the decompilation.
pub type LPTSTR = crate::common::LPSTR;
pub const E_INVALIDARG: HRESULT = 0x8007_0057u32 as i32;
pub type FOURCC = DWORD;
pub type HPSTR = *mut c_char;
pub type LPWAVEFORMATEX = *mut WAVEFORMATEX;
pub type LPDIRECTSOUND8 = *mut DirectSound8;
pub type LPDIRECTSOUND = LPDIRECTSOUND8;
pub type LPDIRECTSOUNDBUFFER = *mut DirectSoundBuffer;
pub type LPDIRECTSOUNDNOTIFY = *mut DirectSoundNotify;
pub type LPDIRECTSOUND3DBUFFER = *mut DirectSound3DBuffer;

// ---------------------------------------------------------------------------
// HRESULTs not present in common::win32
// ---------------------------------------------------------------------------
pub const CO_E_NOTINITIALIZED: HRESULT = 0x8004_01F0u32 as i32;
pub const E_OUTOFMEMORY: HRESULT = 0x8007_000Eu32 as i32;
pub const E_NOTIMPL: HRESULT = 0x8000_4001u32 as i32;
pub const E_UNEXPECTED: HRESULT = 0x8000_FFFFu32 as i32;
pub const DSERR_BUFFERLOST: HRESULT = 0x8878_0096u32 as i32;

// ---------------------------------------------------------------------------
// DSound constants
// ---------------------------------------------------------------------------
pub const DSBCAPS_PRIMARYBUFFER: DWORD = 0x0000_0001;
pub const DSBCAPS_LOCSOFTWARE: DWORD = 0x0000_0008;
pub const DSBCAPS_CTRLVOLUME: DWORD = 0x0000_0080;
pub const DSBCAPS_CTRLPOSITIONNOTIFY: DWORD = 0x0000_0100;
pub const DSBCAPS_GLOBALFOCUS: DWORD = 0x0000_8000;
pub const DSBCAPS_GETCURRENTPOSITION2: DWORD = 0x0001_0000;
pub const DSBPLAY_LOOPING: DWORD = 0x0000_0001;
pub const DSBSTATUS_PLAYING: DWORD = 0x0000_0001;
pub const DSBSTATUS_BUFFERLOST: DWORD = 0x0000_0002;

pub const WAVE_FORMAT_PCM: u16 = 1;

// ---------------------------------------------------------------------------
// mmio constants
// ---------------------------------------------------------------------------
pub type MMRESULT = UINT;
pub const MMIO_READ: DWORD = 0x0000_0000;
pub const MMIO_ALLOCBUF: DWORD = 0x0001_0000;
pub const MMIO_FINDCHUNK: DWORD = 0x0000_0010;
pub const SEEK_SET: i32 = 0;
pub const SEEK_CUR: i32 = 1;
pub const SEEK_END: i32 = 2;

pub const MMIOERR_BASE: MMRESULT = 256;
pub const MMIOERR_FILENOTFOUND: MMRESULT = MMIOERR_BASE + 1;
pub const MMIOERR_OUTOFMEMORY: MMRESULT = MMIOERR_BASE + 2;
pub const MMIOERR_CANNOTOPEN: MMRESULT = MMIOERR_BASE + 3;
pub const MMIOERR_CANNOTCLOSE: MMRESULT = MMIOERR_BASE + 4;
pub const MMIOERR_CANNOTREAD: MMRESULT = MMIOERR_BASE + 5;
pub const MMIOERR_CANNOTWRITE: MMRESULT = MMIOERR_BASE + 6;
pub const MMIOERR_CANNOTSEEK: MMRESULT = MMIOERR_BASE + 7;
pub const MMIOERR_CANNOTEXPAND: MMRESULT = MMIOERR_BASE + 8;
pub const MMIOERR_CHUNKNOTFOUND: MMRESULT = MMIOERR_BASE + 9;
pub const MMIOERR_UNBUFFERED: MMRESULT = MMIOERR_BASE + 10;
pub const MMIOERR_PATHNOTFOUND: MMRESULT = MMIOERR_BASE + 11;
pub const MMIOERR_ACCESSDENIED: MMRESULT = MMIOERR_BASE + 12;
pub const MMIOERR_SHARINGVIOLATION: MMRESULT = MMIOERR_BASE + 13;
pub const MMIOERR_NETWORKERROR: MMRESULT = MMIOERR_BASE + 14;
pub const MMIOERR_TOOMANYOPENFILES: MMRESULT = MMIOERR_BASE + 15;
pub const MMIOERR_INVALIDFILE: MMRESULT = MMIOERR_BASE + 16;

pub const FOURCC_RIFF: FOURCC = crate::common::mmio_fourcc(b'R', b'I', b'F', b'F');
pub const FOURCC_WAVE: FOURCC = crate::common::mmio_fourcc(b'W', b'A', b'V', b'E');
pub const FOURCC_FMT: FOURCC = crate::common::mmio_fourcc(b'f', b'm', b't', b' ');
pub const FOURCC_DATA: FOURCC = crate::common::mmio_fourcc(b'd', b'a', b't', b'a');

// ---------------------------------------------------------------------------
// FFI-shaped data structures
// ---------------------------------------------------------------------------

/// `GUID` from `guiddef.h`; the field names mirror the Windows definition.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GUID {
    pub Data1: u32,
    pub Data2: u16,
    pub Data3: u16,
    pub Data4: [u8; 8],
}

pub const IID_IDirectSoundNotify: GUID = GUID {
    Data1: 0xB021_0783,
    Data2: 0x89CD,
    Data3: 0x11D0,
    Data4: [0xAF, 0x08, 0x00, 0xA0, 0xC9, 0x25, 0xCD, 0x16],
};
pub const IID_IDirectSound3DBuffer: GUID = GUID {
    Data1: 0x279A_FA86,
    Data2: 0x4981,
    Data3: 0x11CE,
    Data4: [0xA5, 0x21, 0x00, 0x20, 0xAF, 0x0B, 0xE5, 0x60],
};

/// 14-byte `WAVEFORMAT` from `mmreg.h` (the header uses 1-byte packing).
#[repr(C, packed)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WAVEFORMAT {
    pub wFormatTag: u16,
    pub nChannels: u16,
    pub nSamplesPerSec: DWORD,
    pub nAvgBytesPerSec: DWORD,
    pub nBlockAlign: u16,
}

/// 16-byte `PCMWAVEFORMAT` read by `CWaveFile::ReadMMIO` (packed).
#[repr(C, packed)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PCMWAVEFORMAT {
    pub wf: WAVEFORMAT,
    pub wBitsPerSample: u16,
}

/// 18-byte `WAVEFORMATEX`; variable extra bytes follow `cbSize` (packed).
#[repr(C, packed)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WAVEFORMATEX {
    pub wFormatTag: u16,
    pub nChannels: u16,
    pub nSamplesPerSec: DWORD,
    pub nAvgBytesPerSec: DWORD,
    pub nBlockAlign: u16,
    pub wBitsPerSample: u16,
    pub cbSize: u16,
}

/// `DSBUFFERDESC` from `dsound.h` (8/9-byte aligned, `GUID` last).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct DSBUFFERDESC {
    pub dwSize: DWORD,
    pub dwFlags: DWORD,
    pub dwBufferBytes: DWORD,
    pub dwReserved: DWORD,
    pub lpwfxFormat: LPWAVEFORMATEX,
    pub guid3DAlgorithm: GUID,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct DSBPOSITIONNOTIFY {
    pub dwOffset: DWORD,
    pub hEventNotify: HANDLE,
}

/// `MMCKINFO` from `mmsystem.h`. `cksize` is the (lowercase) decomp spelling.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct MMCKINFO {
    pub ckid: FOURCC,
    pub cksize: DWORD,
    pub fccType: FOURCC,
    pub dwDataOffset: DWORD,
    pub dwFlags: DWORD,
}

/// `MMIOINFO`: only `wErrorRet`, `pchNext` and `pchEndRead` are used by th06,
/// but the surrounding fields are kept so the structure stays FFI-shaped.
/// Cursor state is encoded in the Win32 `pchBuffer`/`pchNext`/`pchEndRead`
/// pointer fields rather than extra Rust-only fields.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct MMIOINFO {
    pub dwFlags: DWORD,
    pub fccIOProc: FOURCC,
    pub pIOProc: *mut c_void,
    pub wErrorRet: MMRESULT,
    pub htask: HANDLE,
    pub cchBuffer: i32,
    pub pchBuffer: HPSTR,
    pub pchNext: HPSTR,
    pub pchEndRead: HPSTR,
    pub pchEndWrite: HPSTR,
    pub lBufOffset: i32,
    pub lDiskOffset: i32,
    pub adwInfo: [DWORD; 3],
    pub dwReserved1: DWORD,
    pub dwReserved2: DWORD,
    pub hmmio: HMMIO,
}

impl MMIOINFO {
    /// Current byte offset within the buffered image.
    #[must_use]
    pub fn current_pos(&self) -> usize {
        (self.pchNext as usize).saturating_sub(self.pchBuffer as usize)
    }

    /// End byte offset of the buffered image.
    #[must_use]
    pub fn end_pos(&self) -> usize {
        (self.pchEndRead as usize).saturating_sub(self.pchBuffer as usize)
    }

    #[must_use]
    pub fn at_end(&self) -> bool {
        self.current_pos() >= self.end_pos()
    }

    pub fn advance_pos(&mut self, bytes: usize) {
        self.pchNext = (self.pchNext as usize).wrapping_add(bytes) as HPSTR;
    }
}

const _: () = assert!(std::mem::size_of::<WAVEFORMAT>() == 14);
const _: () = assert!(std::mem::size_of::<PCMWAVEFORMAT>() == 16);
const _: () = assert!(std::mem::size_of::<WAVEFORMATEX>() == 18);
const _: () = assert!(std::mem::size_of::<GUID>() == 16);

// ---------------------------------------------------------------------------
// mmio stand-in over an in-memory WAVE image
// ---------------------------------------------------------------------------

pub struct MmioFile {
    pub data: Vec<u8>,
    pub pos: usize,
    pub error: MMRESULT,
}

pub type HMMIO = *mut MmioFile;

fn read_u32(data: &[u8], at: usize) -> DWORD {
    DWORD::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]])
}

/// `mmioOpen`: loads the whole file so the rest of the MMIO API can be a
/// cursor over a byte slice.
pub fn mmio_open(path: &str, info: Option<&mut MMIOINFO>, _flags: DWORD) -> Option<Box<MmioFile>> {
    if path.is_empty() {
        return None;
    }
    match std::fs::read(path) {
        Ok(data) => Some(Box::new(MmioFile {
            data,
            pos: 0,
            error: 0,
        })),
        Err(err) => {
            if let Some(info) = info {
                info.wErrorRet = match err.kind() {
                    std::io::ErrorKind::NotFound => MMIOERR_FILENOTFOUND,
                    std::io::ErrorKind::PermissionDenied => MMIOERR_ACCESSDENIED,
                    _ => MMIOERR_PATHNOTFOUND,
                };
            }
            None
        }
    }
}

/// Wraps an in-memory image as an `MmioFile`. Used by the header tests.
#[must_use]
pub fn mmio_open_memory(data: Vec<u8>) -> Option<Box<MmioFile>> {
    Some(Box::new(MmioFile {
        data,
        pos: 0,
        error: 0,
    }))
}

pub fn mmio_close(hmmio: &mut Option<Box<MmioFile>>, _flags: UINT) -> MMRESULT {
    if hmmio.take().is_none() {
        return MMIOERR_INVALIDFILE;
    }
    0
}

pub fn mmio_read(file: &mut MmioFile, buffer: &mut [u8]) -> LONG {
    let available = file.data.len().saturating_sub(file.pos);
    let n = buffer.len().min(available);
    buffer[..n].copy_from_slice(&file.data[file.pos..file.pos + n]);
    file.pos += n;
    n as LONG
}

pub fn mmio_seek(file: &mut MmioFile, offset: LONG, origin: i32) -> LONG {
    let base = match origin {
        SEEK_SET => 0i64,
        SEEK_CUR => file.pos as i64,
        SEEK_END => file.data.len() as i64,
        _ => return -1,
    };
    let target = base + offset;
    if target < 0 || target as usize > file.data.len() {
        file.error = MMIOERR_CANNOTSEEK;
        return -1;
    }
    file.pos = target as usize;
    file.pos as LONG
}

/// `mmioDescend`: when `flags` has `MMIO_FINDCHUNK`, scans forward for the
/// requested `ckid`; otherwise reads the chunk at the current offset.
pub fn mmio_descend(
    file: &mut MmioFile,
    ckinfo: &mut MMCKINFO,
    parent: Option<&MMCKINFO>,
    flags: UINT,
) -> MMRESULT {
    let limit = match parent {
        None => file.data.len(),
        Some(p) => {
            (p.dwDataOffset as i64 + p.cksize as i64).clamp(0, file.data.len() as i64) as usize
        }
    };
    let find = (flags & MMIO_FINDCHUNK) != 0;
    let wanted = if find { ckinfo.ckid } else { 0 };
    let mut cur = file.pos;

    loop {
        if cur + 8 > limit {
            file.error = MMIOERR_INVALIDFILE;
            return MMIOERR_INVALIDFILE;
        }
        let ckid = read_u32(&file.data, cur);
        let raw_size = read_u32(&file.data, cur + 4);
        let is_riff = ckid == FOURCC_RIFF;
        if is_riff && cur + 12 > limit {
            file.error = MMIOERR_INVALIDFILE;
            return MMIOERR_INVALIDFILE;
        }
        let fccType = if is_riff {
            read_u32(&file.data, cur + 8)
        } else {
            0
        };
        // RIFF's `cksize` includes the four-byte form type; Windows keeps
        // it as-is and sets `dwDataOffset` to the form-type position.
        let cksize = raw_size;
        if !find || ckid == wanted {
            ckinfo.ckid = ckid;
            ckinfo.cksize = cksize;
            ckinfo.fccType = fccType;
            // Matches Windows: dwDataOffset points just past ckid+cksize.
            ckinfo.dwDataOffset = (cur + 8) as DWORD;
            ckinfo.dwFlags = 0;
            // A RIFF chunk's payload starts after the four-byte form type;
            // Windows leaves the cursor there so FINDCHUNK scans chunks.
            file.pos = cur + if is_riff { 12 } else { 8 };
            return 0;
        }
        let next = cur + 8 + cksize as usize + (cksize as usize & 1);
        if next <= cur {
            file.error = MMIOERR_INVALIDFILE;
            return MMIOERR_INVALIDFILE;
        }
        cur = next;
    }
}

pub fn mmio_ascend(file: &mut MmioFile, ckinfo: &mut MMCKINFO, _flags: UINT) -> MMRESULT {
    let end = ckinfo.dwDataOffset as i64 + ckinfo.cksize as i64;
    if end < 0 || end as usize > file.data.len() {
        return MMIOERR_CANNOTSEEK;
    }
    file.pos = end as usize;
    0
}

pub fn mmio_get_info(file: &mut MmioFile, info: &mut MMIOINFO, _flags: UINT) -> MMRESULT {
    let hmmio = file as *mut MmioFile;
    let base = file.data.as_ptr();
    let len = file.data.len();
    info.cchBuffer = len as i32;
    info.pchBuffer = base as HPSTR;
    info.pchNext = base.wrapping_add(file.pos.min(len)) as HPSTR;
    info.pchEndRead = base.wrapping_add(len) as HPSTR;
    info.pchEndWrite = info.pchEndRead;
    info.hmmio = hmmio;
    0
}

pub fn mmio_set_info(file: &mut MmioFile, info: &MMIOINFO, _flags: UINT) -> MMRESULT {
    let base = info.pchBuffer as usize;
    let next = info.pchNext as usize;
    if next < base {
        return MMIOERR_CANNOTSEEK;
    }
    let used = next - base;
    if used > file.data.len() {
        return MMIOERR_CANNOTSEEK;
    }
    file.pos = used;
    0
}

/// The buffered image is complete, so there is nothing to refill. `pchNext`
/// stays where it was; callers still detect end-of-data as in the original.
pub fn mmio_advance(file: &MmioFile, _info: &mut MMIOINFO, _flags: UINT) -> MMRESULT {
    if file.pos >= file.data.len() {
        MMIOERR_CANNOTSEEK
    } else {
        0
    }
}

// ---------------------------------------------------------------------------
// DirectSound COM shims
// ---------------------------------------------------------------------------

#[must_use]
pub fn direct_sound_create8(
    _device: *const GUID,
    out: &mut Option<Box<DirectSound8>>,
    _outer: *mut c_void,
) -> HRESULT {
    *out = Some(Box::new(DirectSound8));
    S_OK
}

pub struct DirectSound8;

impl DirectSound8 {
    /// The Linux backend has no DirectSound cooperative focus levels.
    pub fn SetCooperativeLevel(&mut self, _hWnd: HWND, _dwLevel: DWORD) -> HRESULT {
        S_OK
    }

    pub fn create_sound_buffer_box(
        &self,
        dsbd: &DSBUFFERDESC,
        out: &mut Option<Box<DirectSoundBuffer>>,
    ) -> HRESULT {
        self.create_sound_buffer_with_format(dsbd, None, out)
    }

    /// Creates a buffer while keeping the format safely readable in Rust.
    pub fn create_sound_buffer_with_format(
        &self,
        dsbd: &DSBUFFERDESC,
        format: Option<WAVEFORMATEX>,
        out: &mut Option<Box<DirectSoundBuffer>>,
    ) -> HRESULT {
        *out = Some(Box::new(DirectSoundBuffer::new(
            vec![0u8; dsbd.dwBufferBytes as usize],
            format,
        )));
        S_OK
    }

    pub fn duplicate_sound_buffer_box(
        &self,
        src: Option<&DirectSoundBuffer>,
        out: &mut Option<Box<DirectSoundBuffer>>,
    ) -> HRESULT {
        let data = src.map_or_else(Vec::new, |s| s.data.clone());
        let format = src.and_then(|s| s.format);
        *out = Some(Box::new(DirectSoundBuffer::new(data, format)));
        S_OK
    }
}

pub struct DirectSoundBuffer {
    /// Backing store handed out by `Lock`.
    pub data: Vec<u8>,
    /// Whether `Play` has started this buffer and `Stop` has not ended it.
    pub playing: bool,
    pub looping: bool,
    pub format: Option<WAVEFORMATEX>,
    pub volume: i32,
    /// Playback cursor anchor in bytes while stopped, or at `play_started`.
    pub position: u32,
    pub play_started: Option<Instant>,
    pub notify_positions: Rc<RefCell<Vec<DSBPOSITIONNOTIFY>>>,
}

impl DirectSoundBuffer {
    fn new(data: Vec<u8>, format: Option<WAVEFORMATEX>) -> Self {
        Self {
            data,
            playing: false,
            looping: false,
            format,
            volume: 0,
            position: 0,
            play_started: None,
            notify_positions: Rc::new(RefCell::new(Vec::new())),
        }
    }

    fn bytes_per_second(&self) -> u32 {
        let Some(format) = self.format else {
            return 0;
        };
        if format.nAvgBytesPerSec != 0 {
            return format.nAvgBytesPerSec;
        }
        let block_align = u32::from(format.nBlockAlign).max(1);
        format.nSamplesPerSec.saturating_mul(block_align)
    }

    fn current_position_at(&self, now: Instant) -> u32 {
        let len = self.data.len() as u32;
        if len == 0 {
            return 0;
        }
        if !self.playing {
            return self.position.min(len);
        }
        let started = self.play_started.unwrap_or(now);
        let elapsed = now.saturating_duration_since(started).as_secs_f64();
        let advance = (elapsed * f64::from(self.bytes_per_second())) as u64;
        let raw = u64::from(self.position).saturating_add(advance);
        if self.looping {
            (raw % u64::from(len)) as u32
        } else {
            raw.min(u64::from(len)) as u32
        }
    }

    pub fn SetFormatValue(&mut self, pwfx: &WAVEFORMATEX) -> HRESULT {
        self.format = Some(*pwfx);
        S_OK
    }

    pub fn SetFormat(&mut self, _pwfx: *const WAVEFORMATEX) -> HRESULT {
        S_OK
    }

    pub fn GetStatus(&self, lpdwStatus: &mut DWORD) -> HRESULT {
        let len = self.data.len() as u32;
        let active = self.playing
            && (self.looping || self.current_position_at(Instant::now()) < len);
        *lpdwStatus = if active { DSBSTATUS_PLAYING } else { 0 };
        S_OK
    }

    pub fn Restore(&mut self) -> HRESULT {
        S_OK
    }

    pub fn SetCurrentPosition(&mut self, dwNewPosition: DWORD) -> HRESULT {
        let len = self.data.len() as u32;
        self.position = dwNewPosition.min(len);
        if self.playing {
            self.play_started = Some(Instant::now());
        }
        S_OK
    }

    pub fn Play(&mut self, _dwReserved1: DWORD, _dwPriority: DWORD, dwFlags: DWORD) -> HRESULT {
        let now = Instant::now();
        if self.playing && !self.looping {
            let len = self.data.len() as u32;
            if self.current_position_at(now) >= len {
                self.position = 0;
            }
        }
        self.position = self.current_position_at(now);
        self.play_started = Some(now);
        self.playing = true;
        self.looping = (dwFlags & DSBPLAY_LOOPING) != 0;
        S_OK
    }

    pub fn Stop(&mut self) -> HRESULT {
        let now = Instant::now();
        self.position = self.current_position_at(now);
        self.playing = false;
        self.play_started = None;
        S_OK
    }

    pub fn SetVolume(&mut self, lVolume: i32) -> HRESULT {
        self.volume = lVolume.clamp(-10_000, 0);
        S_OK
    }

    pub fn GetCurrentPosition(
        &self,
        lpdwCurrent: Option<&mut DWORD>,
        lpdwWrite: Option<&mut DWORD>,
    ) -> HRESULT {
        let current = self.current_position_at(Instant::now());
        if let Some(cur) = lpdwCurrent {
            *cur = current;
        }
        if let Some(write) = lpdwWrite {
            *write = current;
        }
        S_OK
    }

    #[must_use]
    pub fn query_notify(&self) -> DirectSoundNotify {
        DirectSoundNotify {
            positions: Rc::clone(&self.notify_positions),
        }
    }

    #[must_use]
    pub fn query_3d_buffer(&self) -> Option<Box<DirectSound3DBuffer>> {
        Some(Box::new(DirectSound3DBuffer))
    }
}

pub struct DirectSoundNotify {
    positions: Rc<RefCell<Vec<DSBPOSITIONNOTIFY>>>,
}

impl DirectSoundNotify {
    pub fn SetNotificationPositions(&mut self, positions: &[DSBPOSITIONNOTIFY]) -> HRESULT {
        *self.positions.borrow_mut() = positions.to_vec();
        S_OK
    }
}

pub struct DirectSound3DBuffer;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buffer_tracks_position_volume_loop_and_notify_positions() {
        use std::time::Duration;
        let direct_sound = DirectSound8;
        let wfx = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM,
            nChannels: 2,
            nSamplesPerSec: 1000,
            nAvgBytesPerSec: 4000,
            nBlockAlign: 4,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let dsbd = DSBUFFERDESC {
            dwSize: std::mem::size_of::<DSBUFFERDESC>() as DWORD,
            dwBufferBytes: 4000,
            ..Default::default()
        };
        let mut maybe_buffer = None;
        assert_eq!(
            direct_sound.create_sound_buffer_with_format(&dsbd, Some(wfx), &mut maybe_buffer),
            S_OK
        );
        let buffer = maybe_buffer.as_deref_mut().expect("buffer created");
        assert_eq!(buffer.SetCurrentPosition(0), S_OK);
        assert_eq!(buffer.Play(0, 0, DSBPLAY_LOOPING), S_OK);
        buffer.play_started = Some(Instant::now() - Duration::from_millis(250));
        let mut current = 0;
        let mut write = 0;
        assert_eq!(
            buffer.GetCurrentPosition(Some(&mut current), Some(&mut write)),
            S_OK
        );
        assert!((900..=1100).contains(&current), "current={current}");
        assert_eq!(current, write);

        buffer.play_started = Some(Instant::now() - Duration::from_millis(1250));
        assert_eq!(buffer.GetCurrentPosition(Some(&mut current), None), S_OK);
        assert!((900..=1100).contains(&current), "looped={current}");

        assert_eq!(buffer.Stop(), S_OK);
        let frozen = buffer.position;
        assert_eq!(buffer.GetCurrentPosition(Some(&mut current), None), S_OK);
        assert_eq!(current, frozen);
        let mut status = 0;
        assert_eq!(buffer.GetStatus(&mut status), S_OK);
        assert_eq!(status & DSBSTATUS_PLAYING, 0);

        assert_eq!(buffer.SetCurrentPosition(0), S_OK);
        assert_eq!(buffer.Play(0, 0, 0), S_OK);
        buffer.play_started = Some(Instant::now() - Duration::from_secs(2));
        assert_eq!(buffer.GetStatus(&mut status), S_OK);
        assert_eq!(status & DSBSTATUS_PLAYING, 0);
        assert_eq!(buffer.GetCurrentPosition(Some(&mut current), None), S_OK);
        assert_eq!(current, 4000);

        assert_eq!(buffer.SetVolume(-12_000), S_OK);
        assert_eq!(buffer.volume, -10_000);
        assert_eq!(buffer.SetVolume(50), S_OK);
        assert_eq!(buffer.volume, 0);

        let positions = [
            DSBPOSITIONNOTIFY {
                dwOffset: 100,
                hEventNotify: std::ptr::null_mut(),
            },
            DSBPOSITIONNOTIFY {
                dwOffset: 200,
                hEventNotify: std::ptr::null_mut(),
            },
        ];
        let mut notify = buffer.query_notify();
        assert_eq!(notify.SetNotificationPositions(&positions), S_OK);
        assert_eq!(buffer.notify_positions.borrow().len(), 2);
        assert_eq!(buffer.notify_positions.borrow()[0].dwOffset, 100);

        let source_data = buffer.data.clone();
        let mut duplicate = None;
        assert_eq!(
            direct_sound.duplicate_sound_buffer_box(Some(buffer), &mut duplicate),
            S_OK
        );
        let duplicate = duplicate.as_deref().expect("duplicate created");
        assert_eq!(duplicate.data, source_data);
        assert!(duplicate.format.is_some());
        assert!(!duplicate.playing);
    }

    #[test]
    fn mmio_info_tracks_cursor_through_win32_pointer_fields() {
        let mut file = MmioFile {
            data: vec![10, 20, 30, 40],
            pos: 1,
            error: 0,
        };
        let mut info = MMIOINFO::default();
        assert_eq!(mmio_get_info(&mut file, &mut info, 0), 0);
        assert_eq!(info.cchBuffer, 4);
        assert_eq!(info.current_pos(), 1);
        assert_eq!(info.end_pos(), 4);
        assert!(!info.at_end());
        info.advance_pos(2);
        assert_eq!(info.current_pos(), 3);
        assert_eq!(mmio_set_info(&mut file, &info, 0), 0);
        assert_eq!(file.pos, 3);
        info.advance_pos(1);
        assert!(info.at_end());
        info.advance_pos(1);
        assert_eq!(
            mmio_set_info(&mut file, &info, 0),
            MMIOERR_CANNOTSEEK
        );
        #[cfg(target_pointer_width = "32")]
        assert_eq!(std::mem::size_of::<MMIOINFO>(), 0x48);
    }
}

}
pub mod output {
//! Real-time stereo audio output via pure-Rust [`oxisound`] (`oxisound-pulse`).
//!
//! 100% safe, pure Rust with **zero** C audio libraries (`no alsa-lib`,
//! `no libpulse`, `no cpal`, `no pkg-config`): `oxisound-pulse` speaks the
//! PulseAudio native IPC protocol directly over Unix sockets, supporting both
//! PipeWire (`pipewire-pulse`) and PulseAudio out of the box.
//!
//! Provides both the blocking `play_pcm_i16` / `play_asset_sfx` helpers used
//! by `tools/play_sfx.rs` and a real-time stereo mixer used by
//! [`crate::sound::sound_player::SoundPlayer`] for BGM (`.wav` + `.pos` loop
//! points and fade-out) and polyphonic SFX.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use oxisound::{OutputStream, OxiSoundError, StreamConfig};
use oxisound_pulse::{PulseDevice, PulseDeviceRole};

const MAX_SFX_SLOTS: usize = 32;
const MAX_ACTIVE_SFX_VOICES: usize = 32;
const MIXER_SAMPLE_RATE: u32 = 44_100;
const CHUNK_FRAMES: usize = 512;
const STREAM_BUFFER_SECS: f32 = 0.08;
/// Length expected by PulseAudio/PipeWire-Pulse for the native-protocol cookie.
const PULSE_COOKIE_LEN: usize = 256;

/// Number of recent audio diagnostic lines kept in memory for startup failure
/// reports.
const AUDIO_DEBUG_HISTORY_LIMIT: usize = 96;

static AUDIO_DEBUG_HISTORY: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Records an audio diagnostic line for the startup failure report and, when
/// `TH06_AUDIO_DEBUG` is set, also prints it to `stderr`.
pub(crate) fn audio_debug(args: std::fmt::Arguments<'_>) {
    let line = args.to_string();
    if let Ok(mut history) = AUDIO_DEBUG_HISTORY.lock() {
        if history.len() >= AUDIO_DEBUG_HISTORY_LIMIT {
            history.remove(0);
        }
        history.push(line.clone());
    }
    if std::env::var_os("TH06_AUDIO_DEBUG").is_some() {
        eprintln!("[audio] {line}");
    }
}

/// Returns the recent audio diagnostic history (oldest first, bounded).
pub(crate) fn recent_audio_debug() -> Vec<String> {
    AUDIO_DEBUG_HISTORY
        .lock()
        .map_or_else(|_| Vec::new(), |history| history.clone())
}

fn pulse_cookie_candidates(
    explicit: Option<&str>,
    xdg_config_home: Option<&str>,
    home: Option<&str>,
) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(path) = explicit.filter(|value| !value.is_empty()) {
        candidates.push(PathBuf::from(path));
    }
    if let Some(xdg) = xdg_config_home.filter(|value| !value.is_empty()) {
        candidates.push(PathBuf::from(xdg).join("pulse/cookie"));
    }
    if let Some(home) = home.filter(|value| !value.is_empty()) {
        let home = Path::new(home);
        candidates.push(home.join(".config/pulse/cookie"));
        candidates.push(home.join(".pulse-cookie"));
    }
    candidates
}

fn generate_pulse_cookie() -> [u8; PULSE_COOKIE_LEN] {
    let mut cookie = [0u8; PULSE_COOKIE_LEN];
    {
        use std::io::Read as _;
        if let Ok(mut file) = std::fs::File::open("/dev/urandom")
            && file.read_exact(&mut cookie).is_ok()
        {
            return cookie;
        }
    }
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0x9e37_79b9_7f4a_7c15, |duration| duration.as_nanos() as u64)
        ^ (u64::from(std::process::id()) << 32);
    let mut state = seed | 1;
    for byte in &mut cookie {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        *byte = (state & 0xff) as u8;
    }
    cookie
}

fn ensure_pulse_cookie_file(path: &Path) -> Result<bool, String> {
    if let Ok(bytes) = std::fs::read(path)
        && bytes.len() == PULSE_COOKIE_LEN
    {
        return Ok(false);
    }
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("create {}: {error}", parent.display()))?;
    }
    std::fs::write(path, generate_pulse_cookie())
        .map_err(|error| format!("write {}: {error}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(true)
}

/// `oxisound-pulse` sends an empty AUTH cookie when no Pulse cookie file exists,
/// which PipeWire-Pulse rejects with `Invalid` (surfaced as an unsupported
/// configuration). Make sure a standard 256-byte cookie is available before
/// connecting to the native Pulse socket.
fn ensure_pulse_cookie() {
    let explicit = std::env::var("PULSE_COOKIE").ok();
    let xdg_config_home = std::env::var("XDG_CONFIG_HOME").ok();
    let home = std::env::var("HOME").ok();
    let candidates = pulse_cookie_candidates(
        explicit.as_deref(),
        xdg_config_home.as_deref(),
        home.as_deref(),
    );
    let target = candidates
        .iter()
        .find(|path| path.exists())
        .cloned()
        .or_else(|| candidates.into_iter().next());
    let Some(target) = target else {
        audio_debug(format_args!(
            "PulseAudio cookie unavailable: PULSE_COOKIE, XDG_CONFIG_HOME and HOME are all unset"
        ));
        return;
    };
    match ensure_pulse_cookie_file(&target) {
        Ok(true) => audio_debug(format_args!(
            "created/repaired PulseAudio cookie {} ({PULSE_COOKIE_LEN} bytes)",
            target.display()
        )),
        Ok(false) => {}
        Err(error) => audio_debug(format_args!(
            "could not prepare PulseAudio cookie {}: {error}",
            target.display()
        )),
    }
}

/// Opens the default PulseAudio/PipeWire sink with the game's visible title as
/// both the client `application.name` and stream `node.name`.
fn open_output_stream(
    config: StreamConfig,
) -> Result<oxisound_pulse::PulseOutputStream, OxiSoundError> {
    ensure_pulse_cookie();
    let device = PulseDevice::open_default(PulseDeviceRole::Sink, crate::GAME_TITLE)?;
    device.open_output_concrete(config)
}

/// Plays interleaved 16-bit PCM via pure-Rust `oxisound-pulse` and waits for
/// playback to finish.
pub fn play_pcm_i16(samples: &[i16], sample_rate: u32, channels: u16) -> Result<(), String> {
    if samples.is_empty() || sample_rate == 0 || channels == 0 {
        return Ok(());
    }
    let config = StreamConfig::builder()
        .sample_rate(sample_rate)
        .channels(channels)
        .buffer_capacity_secs(0.5)
        .build();
    let mut stream =
        open_output_stream(config).map_err(|e| format!("oxisound-pulse open failed: {e}"))?;
    let floats: Vec<f32> = samples.iter().map(|&s| f32::from(s) / 32768.0).collect();
    let chunk_samples = CHUNK_FRAMES * usize::from(channels);
    for chunk in floats.chunks(chunk_samples) {
        loop {
            match stream.write(chunk) {
                Ok(()) => break,
                Err(OxiSoundError::Overrun(_)) => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(e) => return Err(format!("oxisound-pulse write failed: {e}")),
            }
        }
    }
    let total_frames = samples.len() / usize::from(channels);
    let duration_ms = ((total_frames as u64) * 1000 / u64::from(sample_rate)).max(50) + 100;
    std::thread::sleep(Duration::from_millis(duration_ms));
    Ok(())
}

fn le_u16(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

fn le_u32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

/// Parses the 8/16-bit PCM WAVs shipped inside the game's PBG3 archives.
#[must_use]
pub fn parse_pcm_wav(bytes: &[u8]) -> Option<(u32, u16, Vec<i16>)> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let mut pos = 12usize;
    let mut fmt = None;
    let mut data = None;
    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = le_u32(bytes, pos + 4) as usize;
        let start = pos + 8;
        if start + size > bytes.len() {
            break;
        }
        if id == b"fmt " && size >= 16 {
            fmt = Some((
                le_u32(bytes, start + 4),
                le_u16(bytes, start + 2),
                le_u16(bytes, start + 14),
            ));
        } else if id == b"data" {
            data = Some(start..start + size);
        }
        pos = start + size + (size & 1);
    }
    let (sample_rate, channels, bits) = fmt?;
    let range = data?;
    let bytes = &bytes[range];
    let samples: Vec<i16> = match bits {
        16 => bytes
            .as_chunks::<2>().0.iter()
            .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
            .collect(),
        8 => bytes
            .iter()
            .map(|&byte| (i16::from(byte) - 128) << 8)
            .collect(),
        _ => return None,
    };
    Some((sample_rate, channels, samples))
}

#[derive(Clone)]
struct StereoClip {
    sample_rate: u32,
    /// Source channel count reported by the WAV header.
    channels: u16,
    frames: usize,
    /// Interleaved stereo `f32` in `[-1.0, 1.0]`.
    samples: Arc<[f32]>,
}

impl StereoClip {
    fn from_wav_bytes(bytes: &[u8]) -> Option<Self> {
        let (rate, channels, pcm) = parse_pcm_wav(bytes)?;
        if rate == 0 || channels == 0 {
            return None;
        }
        let ch = channels as usize;
        let frames = pcm.len() / ch;
        let mut stereo = Vec::with_capacity(frames * 2);
        for f in 0..frames {
            let base = f * ch;
            let l = f32::from(pcm[base]) / 32768.0;
            let r = if ch > 1 {
                f32::from(pcm[base + 1]) / 32768.0
            } else {
                l
            };
            stereo.push(l);
            stereo.push(r);
        }
        Some(Self {
            sample_rate: rate,
            channels,
            frames,
            samples: Arc::from(stereo),
        })
    }

    #[inline]
    fn sample_at(&self, frame_pos: f64) -> (f32, f32) {
        if self.frames == 0 {
            return (0.0, 0.0);
        }
        let idx = (frame_pos as usize).min(self.frames - 1);
        let next = (idx + 1).min(self.frames - 1);
        let frac = (frame_pos - idx as f64) as f32;
        let i0 = idx * 2;
        let i1 = next * 2;
        let l = self.samples[i0] + (self.samples[i1] - self.samples[i0]) * frac;
        let r = self.samples[i0 + 1] + (self.samples[i1 + 1] - self.samples[i0 + 1]) * frac;
        (l, r)
    }
}

struct BgmState {
    clip: Option<StereoClip>,
    playing: bool,
    looping: bool,
    loop_start: usize,
    loop_end: usize,
    cursor: f64,
    gain: f32,
    fade_step_per_sample: f32,
}

impl Default for BgmState {
    fn default() -> Self {
        Self {
            clip: None,
            playing: false,
            looping: false,
            loop_start: 0,
            loop_end: 0,
            cursor: 0.0,
            gain: 1.0,
            fade_step_per_sample: 0.0,
        }
    }
}

struct SfxVoice {
    clip: StereoClip,
    cursor: f64,
    gain: f32,
}

#[derive(Clone, Debug)]
struct MidiVoice {
    channel: usize,
    note: u8,
    phase: f32,
    phase_inc: f32,
    base_frequency: f32,
    velocity: f32,
    waveform: u8,
    envelope: f32,
    attack_rate: f32,
    release_rate: f32,
    released: bool,
}

const MIDI_VOICE_LIMIT: usize = 64;
const MIDI_DEFAULT_CHANNEL_VOLUME: u8 = 100;
const MIDI_DEFAULT_PAN: u8 = 64;

fn midi_wave(waveform: u8, phase: f32) -> f32 {
    match waveform & 3 {
        0 => (phase * std::f32::consts::TAU).sin(),
        1 => {
            if phase < 0.5 {
                1.0
            } else {
                -1.0
            }
        }
        2 => {
            if phase < 0.25 {
                phase * 4.0
            } else if phase < 0.75 {
                2.0 - phase * 4.0
            } else {
                phase * 4.0 - 4.0
            }
        }
        _ => phase * 2.0 - 1.0,
    }
}

struct MixerState {
    output_rate: u32,
    bgm: BgmState,
    sfx_clips: [Option<StereoClip>; MAX_SFX_SLOTS],
    voices: Vec<SfxVoice>,
    midi_voices: Vec<MidiVoice>,
    midi_channel_volume: [u8; 16],
    midi_channel_pan: [u8; 16],
    midi_channel_program: [u8; 16],
    midi_channel_bend: [f32; 16],
}

impl MixerState {
    fn new(output_rate: u32) -> Self {
        Self {
            output_rate: output_rate.max(8000),
            bgm: BgmState::default(),
            sfx_clips: [const { None }; MAX_SFX_SLOTS],
            voices: Vec::with_capacity(MAX_ACTIVE_SFX_VOICES),
            midi_voices: Vec::with_capacity(MIDI_VOICE_LIMIT),
            midi_channel_volume: [MIDI_DEFAULT_CHANNEL_VOLUME; 16],
            midi_channel_pan: [MIDI_DEFAULT_PAN; 16],
            midi_channel_program: [0; 16],
            midi_channel_bend: [0.0; 16],
        }
    }

    fn handle_midi_event(&mut self, status: u8, arg1: u8, arg2: u8) {
        let kind = status & 0xf0;
        let channel = (status & 0x0f) as usize;
        if channel >= 16 {
            return;
        }
        match kind {
            0x90 if arg2 != 0 => {
                self.midi_voices
                    .retain(|voice| !(voice.channel == channel && voice.note == arg1));
                if self.midi_voices.len() >= MIDI_VOICE_LIMIT {
                    self.midi_voices.remove(0);
                }
                let frequency =
                    440.0f32 * 2.0f32.powf((f32::from(arg1) - 69.0) / 12.0);
                let rate = self.output_rate as f32;
                let bend_factor =
                    2.0f32.powf(self.midi_channel_bend[channel] / 12.0);
                self.midi_voices.push(MidiVoice {
                    channel,
                    note: arg1,
                    phase: 0.0,
                    phase_inc: frequency * bend_factor / rate,
                    base_frequency: frequency,
                    velocity: f32::from(arg2) / 127.0,
                    waveform: self.midi_channel_program[channel] & 3,
                    envelope: 0.0,
                    attack_rate: 1.0 / (rate * 0.005).max(1.0),
                    release_rate: 1.0 / (rate * 0.08).max(1.0),
                    released: false,
                });
            }
            0x80 | 0x90 => {
                for voice in &mut self.midi_voices {
                    if voice.channel == channel && voice.note == arg1 {
                        voice.released = true;
                    }
                }
            }
            0xb0 => match arg1 {
                7 => self.midi_channel_volume[channel] = arg2,
                10 => self.midi_channel_pan[channel] = arg2,
                120 | 123 => {
                    if arg1 == 123 {
                        self.midi_voices.clear();
                    } else {
                        self.midi_voices.retain(|voice| voice.channel != channel);
                    }
                }
                121 => {
                    self.midi_channel_volume[channel] = MIDI_DEFAULT_CHANNEL_VOLUME;
                    self.midi_channel_pan[channel] = MIDI_DEFAULT_PAN;
                }
                _ => {}
            },
            0xc0 => self.midi_channel_program[channel] = arg1,
            0xe0 => {
                let raw = u32::from(arg1) | (u32::from(arg2) << 7);
                let centered = raw as f32 - 8192.0;
                self.midi_channel_bend[channel] = centered / 8192.0 * 2.0;
                let bend_factor = 2.0f32.powf(self.midi_channel_bend[channel] / 12.0);
                let rate = self.output_rate as f32;
                for voice in &mut self.midi_voices {
                    if voice.channel == channel {
                        voice.phase_inc = voice.base_frequency * bend_factor / rate;
                    }
                }
            }
            _ => {}
        }
    }

    fn handle_midi_message(&mut self, message: u32) {
        let status = (message & 0xff) as u8;
        let arg1 = ((message >> 8) & 0xff) as u8;
        let arg2 = ((message >> 16) & 0xff) as u8;
        self.handle_midi_event(status, arg1, arg2);
    }

    fn clear_midi_voices(&mut self) {
        self.midi_voices.clear();
    }

    fn mix_stereo_frame(&mut self) -> (f32, f32) {
        let mut out_l = 0.0f32;
        let mut out_r = 0.0f32;
        let out_rate = f64::from(self.output_rate.max(8000));

        if self.bgm.playing
            && !bgm_muted()
            && let Some(clip) = &self.bgm.clip {
                if clip.frames > 0 {
                    let (l, r) = clip.sample_at(self.bgm.cursor);
                    out_l += l * self.bgm.gain;
                    out_r += r * self.bgm.gain;
                    if self.bgm.fade_step_per_sample > 0.0 {
                        self.bgm.gain -= self.bgm.fade_step_per_sample;
                        if self.bgm.gain <= 0.0 {
                            self.bgm.gain = 0.0;
                            self.bgm.playing = false;
                            self.bgm.fade_step_per_sample = 0.0;
                        }
                    }
                    self.bgm.cursor += f64::from(clip.sample_rate) / out_rate;
                    let loop_end = if self.bgm.loop_end > self.bgm.loop_start
                        && self.bgm.loop_end <= clip.frames
                    {
                        self.bgm.loop_end
                    } else {
                        clip.frames
                    };
                    if self.bgm.cursor >= loop_end as f64 {
                        if self.bgm.looping {
                            let span = (loop_end - self.bgm.loop_start).max(1) as f64;
                            self.bgm.cursor = self.bgm.loop_start as f64
                                + ((self.bgm.cursor - loop_end as f64) % span);
                        } else {
                            self.bgm.playing = false;
                        }
                    }
                } else {
                    self.bgm.playing = false;
                }
            }

        let mut i = 0usize;
        while i < self.voices.len() {
            let v = &mut self.voices[i];
            if v.cursor >= v.clip.frames as f64 {
                self.voices.swap_remove(i);
                continue;
            }
            let (l, r) = v.clip.sample_at(v.cursor);
            out_l += l * v.gain;
            out_r += r * v.gain;
            v.cursor += f64::from(v.clip.sample_rate) / out_rate;
            if v.cursor >= v.clip.frames as f64 {
                self.voices.swap_remove(i);
            } else {
                i += 1;
            }
        }

        let mut i = 0usize;
        while i < self.midi_voices.len() {
            let channel = self.midi_voices[i].channel;
            let volume = f32::from(self.midi_channel_volume[channel]) / 127.0;
            let pan = f32::from(self.midi_channel_pan[channel]) / 127.0;
            let voice = &mut self.midi_voices[i];
            if voice.released {
                voice.envelope -= voice.release_rate;
                if voice.envelope <= 0.0 {
                    self.midi_voices.swap_remove(i);
                    continue;
                }
            } else if voice.envelope < 1.0 {
                voice.envelope = (voice.envelope + voice.attack_rate).min(1.0);
            }
            let sample = midi_wave(voice.waveform, voice.phase)
                * voice.envelope
                * voice.velocity
                * volume
                * 0.18;
            voice.phase += voice.phase_inc;
            if voice.phase >= 1.0 {
                voice.phase -= 1.0;
            }
            let angle = pan * std::f32::consts::FRAC_PI_2;
            out_l += sample * angle.cos();
            out_r += sample * angle.sin();
            i += 1;
        }

        (out_l.clamp(-1.0, 1.0), out_r.clamp(-1.0, 1.0))
    }
}

fn record_audio_event(event: &str) {
    if let Some(path) = std::env::var_os("TH06_AUDIO_EVENTS")
        && let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
    {
        let _ = writeln!(file, "{event}");
    }
}

fn bgm_muted() -> bool {
    static MUTED: OnceLock<bool> = OnceLock::new();
    *MUTED.get_or_init(|| std::env::var_os("TH06_AUDIO_MUTE_BGM").is_some())
}

struct AudioEngine {
    mixer: Arc<Mutex<MixerState>>,
}

static ENGINE: OnceLock<AudioEngine> = OnceLock::new();
static AUDIO_STATUS: OnceLock<Result<String, String>> = OnceLock::new();

/// Returns the result of opening the real-time audio stream, for startup
/// diagnostics and local troubleshooting.
pub fn audio_status() -> Result<String, String> {
    match AUDIO_STATUS.get() {
        Some(Ok(description)) => Ok(description.clone()),
        Some(Err(err)) => Err(err.clone()),
        None => Err("audio backend not initialized".to_owned()),
    }
}

/// Number of decoded sound-effect buffers currently resident in the mixer.
#[must_use]
pub fn sfx_clip_count() -> usize {
    ENGINE
        .get()
        .and_then(|engine| engine.mixer.lock().ok())
        .map_or(0, |mixer| {
            mixer.sfx_clips.iter().filter(|clip| clip.is_some()).count()
        })
}

fn start_audio_thread(mixer: Arc<Mutex<MixerState>>) {
    if cfg!(test) {
        audio_debug(format_args!("audio thread skipped in test build"));
        return;
    }
    if let Some(capture_path) = std::env::var_os("TH06_AUDIO_CAPTURE") {
        let max_frames = std::env::var("TH06_AUDIO_CAPTURE_FRAMES")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .filter(|&frames| frames > 0)
            .unwrap_or(44_100 * 4);
        let capture_path = std::path::PathBuf::from(capture_path);
        audio_debug(format_args!(
            "software capture sink requested -> {} ({max_frames} frames)",
            capture_path.display()
        ));
        let _ = AUDIO_STATUS.set(Ok(
            "software capture via TH06_AUDIO_CAPTURE (44.1 kHz stereo)".to_owned(),
        ));
        let _ = std::thread::Builder::new()
            .name("th06-audio-capture".to_owned())
            .spawn(move || {
                let Ok(mut file) = std::fs::File::create(&capture_path) else {
                    audio_debug(format_args!(
                        "failed to create audio capture file {}",
                        capture_path.display()
                    ));
                    return;
                };
                let mut buf = [0.0f32; CHUNK_FRAMES * 2];
                let mut written = 0u64;
                while written < max_frames {
                    if let Ok(mut guard) = mixer.lock() {
                        for frame in buf.as_chunks_mut::<2>().0 {
                            let (l, r) = guard.mix_stereo_frame();
                            frame[0] = l;
                            frame[1] = r;
                        }
                    } else {
                        buf.fill(0.0);
                    }
                    let mut bytes = Vec::with_capacity(CHUNK_FRAMES * 2 * 4);
                    for sample in &buf {
                        bytes.extend_from_slice(&sample.to_le_bytes());
                    }
                    if let Err(err) = file.write_all(&bytes) {
                        audio_debug(format_args!(
                            "audio capture write failed; thread exiting: {err}"
                        ));
                        return;
                    }
                    written += CHUNK_FRAMES as u64;
                    std::thread::sleep(Duration::from_secs_f64(
                        f64::from(CHUNK_FRAMES as u32) / f64::from(MIXER_SAMPLE_RATE),
                    ));
                }
            });
        return;
    }
    if std::env::var_os("TH06_NO_AUDIO").is_some() {
        let _ = AUDIO_STATUS.set(Err("disabled by TH06_NO_AUDIO".to_owned()));
        audio_debug(format_args!("audio disabled by TH06_NO_AUDIO"));
        return;
    }
    let runtime_dir =
        std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "<unset>".to_owned());
    audio_debug(format_args!(
        "opening default Pulse/PipeWire sink (XDG_RUNTIME_DIR={runtime_dir})"
    ));
    let config = StreamConfig::builder()
        .sample_rate(MIXER_SAMPLE_RATE)
        .channels(2)
        .buffer_size(CHUNK_FRAMES as u32)
        .buffer_capacity_secs(STREAM_BUFFER_SECS)
        .build();
    let mut stream = match open_output_stream(config) {
        Ok(stream) => {
            audio_debug(format_args!("Pulse/PipeWire output stream opened"));
            stream
        }
        Err(err) => {
            let message = format!("Pulse/PipeWire open failed: {err}");
            let _ = AUDIO_STATUS.set(Err(message.clone()));
            audio_debug(format_args!("{message}"));
            return;
        }
    };
    let spawn_result = std::thread::Builder::new()
        .name("th06-audio".to_owned())
        .spawn(move || {
            let mut buf = [0.0f32; CHUNK_FRAMES * 2];
            loop {
                if let Ok(mut guard) = mixer.lock() {
                    for frame in buf.as_chunks_mut::<2>().0 {
                        let (l, r) = guard.mix_stereo_frame();
                        frame[0] = l;
                        frame[1] = r;
                    }
                } else {
                    buf.fill(0.0);
                }
                // `oxisound-pulse`'s `OutputStream::write` is non-blocking and
                // returns `OxiSoundError::Overrun` when its ring buffer is full.
                // Pace the producer by sleeping briefly and retrying the same
                // chunk so no audio frames are ever dropped.
                loop {
                    match stream.write(&buf) {
                        Ok(()) => break,
                        Err(OxiSoundError::Overrun(_)) => {
                            std::thread::sleep(Duration::from_millis(4));
                        }
                        Err(err) => {
                            audio_debug(format_args!(
                                "audio stream write failed; thread exiting: {err}"
                            ));
                            return;
                        }
                    }
                }
            }
        });
    if let Err(err) = spawn_result {
        let message = format!("failed to spawn audio thread: {err}");
        let _ = AUDIO_STATUS.set(Err(message.clone()));
        audio_debug(format_args!("{message}"));
        return;
    }
    let _ = AUDIO_STATUS.set(Ok(
        "PipeWire/PulseAudio via oxisound-pulse (44.1 kHz stereo)".to_owned(),
    ));
    audio_debug(format_args!("audio thread started"));
}

fn engine() -> &'static AudioEngine {
    ENGINE.get_or_init(|| {
        let mixer = Arc::new(Mutex::new(MixerState::new(MIXER_SAMPLE_RATE)));
        start_audio_thread(Arc::clone(&mixer));
        AudioEngine { mixer }
    })
}

/// Starts the background non-blocking pure-Rust `oxisound-pulse` mixer thread (idempotent).
pub fn init_mixer() {
    let _ = engine();
}

/// Decodes and stages a WAV track for BGM playback.
pub fn load_bgm_wav(path: &str) -> bool {
    let bytes = crate::assets::resolve_path(path)
        .and_then(|p| std::fs::read(p).ok())
        .or_else(|| crate::core::file_system::open_path(path, 0))
        .or_else(|| std::fs::read(path).ok());
    let Some(bytes) = bytes else {
        audio_debug(format_args!("load_bgm_wav: failed to read {path}"));
        return false;
    };
    let Some(clip) = StereoClip::from_wav_bytes(&bytes) else {
        audio_debug(format_args!(
            "load_bgm_wav: WAV decode failed for {path} ({} bytes)",
            bytes.len()
        ));
        return false;
    };
    let frames = clip.frames;
    let sample_rate = clip.sample_rate;
    let channels = clip.channels;
    if let Ok(mut guard) = engine().mixer.lock() {
        guard.bgm.clip = Some(clip);
        guard.bgm.playing = false;
        guard.bgm.looping = false;
        guard.bgm.loop_start = 0;
        guard.bgm.loop_end = frames;
        guard.bgm.cursor = 0.0;
        guard.bgm.gain = 1.0;
        guard.bgm.fade_step_per_sample = 0.0;
    }
    audio_debug(format_args!(
        "load_bgm_wav: loaded {path} frames={frames} sample_rate={sample_rate} channels={channels} loop=0..{frames}"
    ));
    record_audio_event(&format!("bgm_load {path}"));
    true
}

/// Installs `.pos` loop sample-frame points for the staged BGM track.
pub fn set_bgm_loop(loop_start_frames: i32, loop_end_frames: i32) {
    let mut applied = (0usize, 0usize);
    if let Ok(mut guard) = engine().mixer.lock() {
        let total = guard.bgm.clip.as_ref().map(|c| c.frames).unwrap_or(0);
        let start = loop_start_frames.max(0) as usize;
        let end = loop_end_frames.max(0) as usize;
        guard.bgm.loop_start = start.min(total);
        guard.bgm.loop_end = if end > start && end <= total {
            end
        } else {
            total
        };
        applied = (guard.bgm.loop_start, guard.bgm.loop_end);
    }
    audio_debug(format_args!(
        "set_bgm_loop: requested {loop_start_frames}..{loop_end_frames}, applied {}..{}",
        applied.0, applied.1
    ));
}

/// Begins playing the staged BGM track from the start.
pub fn play_bgm(is_looping: bool) {
    if let Ok(mut guard) = engine().mixer.lock() {
        if guard.bgm.clip.is_some() {
            guard.bgm.playing = true;
            guard.bgm.looping = is_looping;
            guard.bgm.cursor = 0.0;
            guard.bgm.gain = 1.0;
            guard.bgm.fade_step_per_sample = 0.0;
            audio_debug(format_args!("play_bgm: playback started looping={is_looping}"));
            record_audio_event(&format!("bgm_play looping={is_looping}"));
        } else {
            audio_debug(format_args!("play_bgm: ignored (no staged BGM clip)"));
        }
    }
}

/// Stops BGM playback immediately.
pub fn stop_bgm() {
    if let Some(eng) = ENGINE.get()
        && let Ok(mut guard) = eng.mixer.lock() {
            guard.bgm.playing = false;
            guard.bgm.fade_step_per_sample = 0.0;
            audio_debug(format_args!("stop_bgm: playback stopped"));
        }
}

/// Sends one packed MIDI short message to the pure-Rust synthesizer.
pub fn midi_short_message(message: u32) {
    if let Ok(mut guard) = engine().mixer.lock() {
        guard.handle_midi_message(message);
    }
}

/// Releases all sounding MIDI voices (used by `midiOutReset`/`midiOutClose`).
pub fn midi_reset_notes() {
    if let Some(eng) = ENGINE.get()
        && let Ok(mut guard) = eng.mixer.lock()
    {
        guard.clear_midi_voices();
    }
}

/// Smoothly fades out BGM over `seconds`.
pub fn fade_out_bgm(seconds: f32) {
    if let Some(eng) = ENGINE.get()
        && let Ok(mut guard) = eng.mixer.lock()
            && guard.bgm.playing {
                audio_debug(format_args!("fade_out_bgm: fading out over {seconds}s"));
                if seconds <= 0.0 {
                    guard.bgm.playing = false;
                    guard.bgm.gain = 0.0;
                } else {
                    let samples = (f64::from(seconds) * f64::from(guard.output_rate)).max(1.0);
                    guard.bgm.fade_step_per_sample = (guard.bgm.gain as f64 / samples) as f32;
                }
            }
}

/// Decodes and caches a WAV sound effect in slot `file_idx`.
pub fn store_sfx_wav(file_idx: usize, wav_bytes: &[u8]) {
    if file_idx >= MAX_SFX_SLOTS {
        audio_debug(format_args!(
            "store_sfx_wav: slot {file_idx} out of range (max {MAX_SFX_SLOTS})"
        ));
        return;
    }
    let Some(clip) = StereoClip::from_wav_bytes(wav_bytes) else {
        audio_debug(format_args!(
            "store_sfx_wav({file_idx}): WAV decode failed ({} bytes)",
            wav_bytes.len()
        ));
        return;
    };
    let frames = clip.frames;
    let sample_rate = clip.sample_rate;
    let channels = clip.channels;
    if let Ok(mut guard) = engine().mixer.lock() {
        guard.sfx_clips[file_idx] = Some(clip);
    }
    audio_debug(format_args!(
        "store_sfx_wav({file_idx}): loaded frames={frames} sample_rate={sample_rate} channels={channels}"
    ));
}

/// Triggers a cached SFX clip using DirectSound millibel attenuation.
pub fn play_sfx(file_idx: usize, volume_mb: i32) {
    if file_idx >= MAX_SFX_SLOTS {
        return;
    }
    let Some(eng) = ENGINE.get() else {
        return;
    };
    if let Ok(mut guard) = eng.mixer.lock() {
        let Some(clip) = guard.sfx_clips[file_idx].clone() else {
            return;
        };
        if guard.voices.len() >= MAX_ACTIVE_SFX_VOICES {
            guard.voices.remove(0);
        }
        let gain = 10.0f32.powf(volume_mb as f32 / 2000.0).clamp(0.0, 1.0);
        guard.voices.push(SfxVoice {
            clip,
            cursor: 0.0,
            gain,
        });
        record_audio_event(&format!("sfx {file_idx} gain={gain:.4}"));
    }
}

/// Loads a SFX from the asset index and plays it on the default output device.
pub fn play_asset_sfx(path: &str) -> Result<(), String> {
    let bytes = crate::assets::with_assets(|index| index.open(path))
        .ok_or_else(|| format!("{path} not found"))?;
    let (rate, channels, samples) =
        parse_pcm_wav(&bytes).ok_or_else(|| format!("{path} is not 8/16-bit PCM"))?;
    play_pcm_i16(&samples, rate, channels)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_pcm16_wav(samples: &[i16], rate: u32, channels: u16) -> Vec<u8> {
        let data_len = (samples.len() * 2) as u32;
        let riff_len = 36 + data_len;
        let byte_rate = rate * u32::from(channels) * 2;
        let block_align = channels * 2;
        let mut out = Vec::with_capacity(44 + data_len as usize);
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&riff_len.to_le_bytes());
        out.extend_from_slice(b"WAVEfmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&channels.to_le_bytes());
        out.extend_from_slice(&rate.to_le_bytes());
        out.extend_from_slice(&byte_rate.to_le_bytes());
        out.extend_from_slice(&block_align.to_le_bytes());
        out.extend_from_slice(&16u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_len.to_le_bytes());
        for s in samples {
            out.extend_from_slice(&s.to_le_bytes());
        }
        out
    }

    #[test]
    fn parses_pcm16_wav_and_mixes_stereo() {
        let wav = synthetic_pcm16_wav(&[16_384, -16_384, 8_192, -8_192], 44_100, 2);
        let clip = StereoClip::from_wav_bytes(&wav).expect("parse synthetic wav");
        assert_eq!(clip.sample_rate, 44_100);
        assert_eq!(clip.frames, 2);

        let mut mixer = MixerState::new(44_100);
        mixer.bgm.clip = Some(clip);
        mixer.bgm.playing = true;
        mixer.bgm.loop_end = 2;
        let (l, r) = mixer.mix_stereo_frame();
        assert!((l - 0.5).abs() < 0.01);
        assert!((r + 0.5).abs() < 0.01);
    }

    #[test]
    fn pulse_cookie_candidates_follow_discovery_order() {
        assert_eq!(
            pulse_cookie_candidates(Some("/explicit/cookie"), Some("/xdg"), Some("/home")),
            vec![
                PathBuf::from("/explicit/cookie"),
                PathBuf::from("/xdg/pulse/cookie"),
                PathBuf::from("/home/.config/pulse/cookie"),
                PathBuf::from("/home/.pulse-cookie"),
            ]
        );
        assert_eq!(
            pulse_cookie_candidates(None, None, Some("/home")),
            vec![
                PathBuf::from("/home/.config/pulse/cookie"),
                PathBuf::from("/home/.pulse-cookie"),
            ]
        );
        assert!(pulse_cookie_candidates(Some(""), Some(""), Some("")).is_empty());
    }

    #[test]
    fn ensure_pulse_cookie_creates_and_repairs_256_byte_file() {
        let dir = std::env::temp_dir().join(format!(
            "th06_pulse_cookie_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("pulse/cookie");
        assert_eq!(ensure_pulse_cookie_file(&path), Ok(true));
        assert!(
            std::fs::metadata(&path).is_ok_and(|meta| meta.len() == PULSE_COOKIE_LEN as u64)
        );
        // A valid cookie is left untouched.
        assert_eq!(ensure_pulse_cookie_file(&path), Ok(false));
        // Missing, short or oversized cookies are replaced with 256 bytes.
        std::fs::write(&path, [1u8, 2, 3]).expect("write short cookie");
        assert_eq!(ensure_pulse_cookie_file(&path), Ok(true));
        assert!(
            std::fs::metadata(&path).is_ok_and(|meta| meta.len() == PULSE_COOKIE_LEN as u64)
        );
        std::fs::remove_file(&path).expect("remove cookie");
        assert_eq!(ensure_pulse_cookie_file(&path), Ok(true));
        assert!(
            std::fs::metadata(&path).is_ok_and(|meta| meta.len() == PULSE_COOKIE_LEN as u64)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn midi_note_on_off_controls_channel_and_release() {
        let mut mixer = MixerState::new(44_100);
        // Note on A4 (69), velocity 127 on channel 0.
        mixer.handle_midi_event(0x90, 69, 127);
        assert_eq!(mixer.midi_voices.len(), 1);
        let mut peak = 0.0f32;
        for _ in 0..256 {
            let (l, r) = mixer.mix_stereo_frame();
            peak = peak.max(l.abs()).max(r.abs());
        }
        assert!(peak > 0.01, "expected audible sine output, peak={peak}");

        // Pitch bend raises the active voice frequency.
        let phase_before = mixer.midi_voices[0].phase_inc;
        mixer.handle_midi_event(0xe0, 0x7f, 0x7f);
        assert!(mixer.midi_voices[0].phase_inc > phase_before);
        mixer.handle_midi_event(0xe0, 0x00, 0x40);
        assert!((mixer.midi_voices[0].phase_inc - phase_before).abs() < 1e-6);

        // Channel volume 0 silences active voices.
        mixer.handle_midi_event(0xb0, 7, 0);
        for _ in 0..8 {
            let (l, r) = mixer.mix_stereo_frame();
            assert!(l.abs() < 1e-6 && r.abs() < 1e-6);
        }
        mixer.handle_midi_event(0xb0, 7, 127);

        // Note off enters release and removes the voice once faded.
        mixer.handle_midi_event(0x80, 69, 0);
        assert!(mixer.midi_voices[0].released);
        for _ in 0..(44_100 / 8) {
            let _ = mixer.mix_stereo_frame();
        }
        assert!(mixer.midi_voices.is_empty());
    }
}

}
pub mod zwave {
#![allow(non_snake_case)]
//! `src/zwave.hpp` / `src/zwave.cpp` — Microsoft's DirectSound framework as
//! used by th06 (`CSoundManager`, `CSound`, `CStreamingSound`, `CWaveFile`).
//!
//! Class/struct names, field order and control flow follow the C++ source.
//! COM calls go through the pure-Rust buffer/device layer in
//! [`crate::dsutil::dsound_shim`], while the actual PCM mixer is
//! [`crate::dsutil::output`].

use crate::dsutil::dsound_shim::*;
use crate::common::{
    failed, mmio_fourcc, BOOL, DWORD, E_FAIL, FALSE, HANDLE, HRESULT, HWND, LONG, S_FALSE, S_OK,
    TRUE,
};
use std::ptr::{null, null_mut};

pub const WAVEFILE_READ: DWORD = 1;
pub const WAVEFILE_WRITE: DWORD = 2;

/// `DSUtil_StopSound(s)`
pub fn DSUtil_StopSound(s: Option<&mut CSound>) {
    if let Some(s) = s {
        s.Stop();
    }
}

/// `DSUtil_PlaySound(s)`
pub fn DSUtil_PlaySound(s: Option<&mut CSound>) {
    if let Some(s) = s {
        s.Play(0, 0);
    }
}

/// `DSUtil_PlaySoundLooping(s)`
pub fn DSUtil_PlaySoundLooping(s: Option<&mut CSound>) {
    if let Some(s) = s {
        s.Play(0, DSBPLAY_LOOPING);
    }
}

/// `DXTRACE_ERR` only emits a debug message and then returns the HRESULT.
fn dxtrace_err(name: &str, hr: HRESULT) -> HRESULT {
    crate::debug_print!("DXTRACE_ERR({name}) failed: {hr:#x}");
    hr
}

fn dxtrace_err_no_msgbox(name: &str, hr: HRESULT) -> HRESULT {
    crate::debug_print!("DXTRACE_ERR_NOMSGBOX({name}) failed: {hr:#x}");
    hr
}

/// One step of the MSVCRT `rand()` generator (default seed 1), used by
/// `GetFreeBuffer` when every buffer is already playing.
fn msvcrt_rand_next(state: &mut u32) -> i32 {
    *state = state.wrapping_mul(214_013).wrapping_add(2_531_011);
    ((*state >> 16) & 0x7fff) as i32
}

fn rand() -> i32 {
    use std::sync::atomic::{AtomicU32, Ordering};
    static STATE: AtomicU32 = AtomicU32::new(1);
    let state = STATE.load(Ordering::Relaxed);
    let mut next = state;
    let value = msvcrt_rand_next(&mut next);
    STATE.store(next, Ordering::Relaxed);
    value
}

// ---------------------------------------------------------------------------
// WAV header parsing helpers
// ---------------------------------------------------------------------------

fn read_u32_le(bytes: &[u8], at: usize) -> DWORD {
    DWORD::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn read_u16_le(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

/// Parses the `sizeof(PCMWAVEFORMAT)` (16) bytes read from a `fmt ` chunk.
#[must_use]
pub fn parse_pcm_wave_format(raw: &[u8]) -> Option<PCMWAVEFORMAT> {
    if raw.len() < std::mem::size_of::<PCMWAVEFORMAT>() {
        return None;
    }
    Some(PCMWAVEFORMAT {
        wf: WAVEFORMAT {
            wFormatTag: read_u16_le(raw, 0),
            nChannels: read_u16_le(raw, 2),
            nSamplesPerSec: read_u32_le(raw, 4),
            nAvgBytesPerSec: read_u32_le(raw, 8),
            nBlockAlign: read_u16_le(raw, 12),
        },
        wBitsPerSample: read_u16_le(raw, 14),
    })
}

/// The result of scanning a complete in-memory RIFF/WAVE image for `fmt `.
#[derive(Debug)]
pub struct WaveFmt<'a> {
    pub pcm: PCMWAVEFORMAT,
    /// Bytes after the 16-byte `PCMWAVEFORMAT` (the `cbSize` word is excluded).
    pub extra: &'a [u8],
}

/// Mirrors the checks in `CWaveFile::ReadMMIO` without going through `mmio`:
/// verifies the RIFF/WAVE header, finds `fmt ` and decodes its `cbSize` tail.
#[must_use]
pub fn parse_wave_fmt_chunk(bytes: &[u8]) -> Option<WaveFmt<'_>> {
    if bytes.len() < 12
        || read_u32_le(bytes, 0) != FOURCC_RIFF
        || read_u32_le(bytes, 8) != FOURCC_WAVE
    {
        return None;
    }
    let end = (8u64 + read_u32_le(bytes, 4) as u64).min(bytes.len() as u64) as usize;
    let mut pos = 12usize;
    while pos + 8 <= end {
        let ckid = read_u32_le(bytes, pos);
        let size = read_u32_le(bytes, pos + 4) as usize;
        let data = pos + 8;
        if data + size > end {
            return None;
        }
        if ckid == FOURCC_FMT {
            let chunk = &bytes[data..data + size];
            let pcm = parse_pcm_wave_format(chunk)?;
            let extra = if pcm.wf.wFormatTag == WAVE_FORMAT_PCM {
                &chunk[16..16]
            } else {
                if chunk.len() < 18 {
                    return None;
                }
                let cb = read_u16_le(chunk, 16) as usize;
                if chunk.len() < 18 + cb {
                    return None;
                }
                &chunk[18..18 + cb]
            };
            return Some(WaveFmt { pcm, extra });
        }
        pos = data + size + (size & 1);
    }
    None
}

/// Builds a `WAVEFORMATEX` header and its trailing extra bytes from a parsed
/// `PCMWAVEFORMAT` chunk.
#[must_use]
pub fn build_waveformatex(pcm: &PCMWAVEFORMAT, extra: &[u8]) -> (WAVEFORMATEX, Vec<u8>) {
    let wfx = WAVEFORMATEX {
        wFormatTag: pcm.wf.wFormatTag,
        nChannels: pcm.wf.nChannels,
        nSamplesPerSec: pcm.wf.nSamplesPerSec,
        nAvgBytesPerSec: pcm.wf.nAvgBytesPerSec,
        nBlockAlign: pcm.wf.nBlockAlign,
        wBitsPerSample: pcm.wBitsPerSample,
        cbSize: extra.len() as u16,
    };
    (wfx, extra.to_vec())
}

// ---------------------------------------------------------------------------
// class CSoundManager
// ---------------------------------------------------------------------------

#[repr(C)]
pub struct CSoundManager {
    pub m_pDS: Option<Box<DirectSound8>>,
}

impl Default for CSoundManager {
    fn default() -> Self {
        Self::new()
    }
}

impl CSoundManager {
    #[must_use]
    pub const fn new() -> Self {
        Self { m_pDS: None }
    }

    pub fn Initialize(
        &mut self,
        hWnd: HWND,
        dwCoopLevel: DWORD,
        dwPrimaryChannels: DWORD,
        dwPrimaryFreq: DWORD,
        dwPrimaryBitRate: DWORD,
    ) -> HRESULT {
        let mut hr;

        self.m_pDS = None;

        // DirectSoundCreate8 returns the pure-Rust device façade.
        hr = direct_sound_create8(null(), &mut self.m_pDS, null_mut());
        if failed(hr) {
            return dxtrace_err("DirectSoundCreate8", hr);
        }

        let Some(ds) = self.m_pDS.as_deref_mut() else {
            return CO_E_NOTINITIALIZED;
        };
        hr = ds.SetCooperativeLevel(hWnd, dwCoopLevel);
        if failed(hr) {
            return dxtrace_err("SetCooperativeLevel", hr);
        }

        // The original discards this HRESULT and always reports S_OK.
        self.SetPrimaryBufferFormat(dwPrimaryChannels, dwPrimaryFreq, dwPrimaryBitRate);

        S_OK
    }

    #[must_use]
    pub fn GetDirectSound(&self) -> Option<Box<DirectSound8>> {
        self.m_pDS.as_ref().map(|_| Box::new(DirectSound8))
    }

    pub fn SetPrimaryBufferFormat(
        &mut self,
        dwPrimaryChannels: DWORD,
        dwPrimaryFreq: DWORD,
        dwPrimaryBitRate: DWORD,
    ) -> HRESULT {
        let mut pDSBPrimary: Option<Box<DirectSoundBuffer>> = None;

        let Some(ds) = self.m_pDS.as_deref() else {
            return CO_E_NOTINITIALIZED;
        };

        let dsbd = DSBUFFERDESC {
            dwSize: std::mem::size_of::<DSBUFFERDESC>() as DWORD,
            dwFlags: DSBCAPS_PRIMARYBUFFER,
            dwBufferBytes: 0,
            lpwfxFormat: null_mut(),
            ..Default::default()
        };

        let hr = ds.create_sound_buffer_box(&dsbd, &mut pDSBPrimary);
        if failed(hr) {
            return dxtrace_err("CreateSoundBuffer", hr);
        }

        let mut wfx = WAVEFORMATEX::default();
        wfx.wFormatTag = WAVE_FORMAT_PCM;
        wfx.nChannels = dwPrimaryChannels as u16;
        wfx.nSamplesPerSec = dwPrimaryFreq;
        wfx.wBitsPerSample = dwPrimaryBitRate as u16;
        wfx.nBlockAlign = wfx.wBitsPerSample / 8 * wfx.nChannels;
        wfx.nAvgBytesPerSec = wfx.nSamplesPerSec * wfx.nBlockAlign as DWORD;

        let Some(mut primary) = pDSBPrimary else {
            return E_FAIL;
        };
        let hr = primary.SetFormatValue(&wfx);
        if failed(hr) {
            return dxtrace_err("SetFormat", hr);
        }

        S_OK
    }

    pub fn Create(
        &mut self,
        ppSound: &mut Option<Box<CSound>>,
        strWaveFileName: &str,
        dwCreationFlags: DWORD,
        guid3DAlgorithm: GUID,
        dwNumBuffers: DWORD,
    ) -> HRESULT {
        let Some(ds) = self.m_pDS.as_deref() else {
            return CO_E_NOTINITIALIZED;
        };
        let count = dwNumBuffers as usize;
        let mut apDSBuffer: Vec<Option<Box<DirectSoundBuffer>>> = Vec::with_capacity(count);
        for _ in 0..count {
            apDSBuffer.push(None);
        }
        let mut pWaveFile = Box::new(CWaveFile::new());

        pWaveFile.Open(strWaveFileName, None, WAVEFILE_READ);
        let dwDSBufferSize = pWaveFile.GetSize();

        let format = pWaveFile.m_wfx;
        let mut wfx = format.unwrap_or_default();
        let dsbd = DSBUFFERDESC {
            dwSize: std::mem::size_of::<DSBUFFERDESC>() as DWORD,
            dwFlags: dwCreationFlags,
            dwBufferBytes: dwDSBufferSize,
            guid3DAlgorithm,
            lpwfxFormat: if format.is_some() {
                &mut wfx
            } else {
                null_mut()
            },
            ..Default::default()
        };

        ds.create_sound_buffer_with_format(&dsbd, format, &mut apDSBuffer[0]);
        for i in 1..count {
            let src = apDSBuffer[0].as_deref();
            let mut dup = None;
            ds.duplicate_sound_buffer_box(src, &mut dup);
            apDSBuffer[i] = dup;
        }
        *ppSound = Some(Box::new(CSound::new(
            apDSBuffer,
            dwDSBufferSize,
            dwNumBuffers,
            Some(pWaveFile),
        )));

        S_OK
    }

    #[allow(clippy::too_many_arguments)]
    pub fn CreateFromMemory(
        &mut self,
        ppSound: &mut Option<Box<CSound>>,
        pbData: &[u8],
        ulDataSize: ULONG,
        pwfx: Option<WAVEFORMATEX>,
        dwCreationFlags: DWORD,
        guid3DAlgorithm: GUID,
        dwNumBuffers: DWORD,
    ) -> HRESULT {
        let Some(ds) = self.m_pDS.as_deref() else {
            return CO_E_NOTINITIALIZED;
        };
        let count = dwNumBuffers as usize;
        let mut apDSBuffer: Vec<Option<Box<DirectSoundBuffer>>> = Vec::with_capacity(count);
        for _ in 0..count {
            apDSBuffer.push(None);
        }
        let mut pWaveFile = Box::new(CWaveFile::new());

        pWaveFile.OpenFromMemory(pbData, ulDataSize, pwfx, WAVEFILE_READ);

        let mut wfx = pwfx.unwrap_or_default();
        let dsbd = DSBUFFERDESC {
            dwSize: std::mem::size_of::<DSBUFFERDESC>() as DWORD,
            dwFlags: dwCreationFlags,
            dwBufferBytes: ulDataSize,
            guid3DAlgorithm,
            lpwfxFormat: if pwfx.is_some() {
                &mut wfx
            } else {
                null_mut()
            },
            ..Default::default()
        };

        ds.create_sound_buffer_with_format(&dsbd, pwfx, &mut apDSBuffer[0]);
        for i in 1..count {
            let src = apDSBuffer[0].as_deref();
            let mut dup = None;
            ds.duplicate_sound_buffer_box(src, &mut dup);
            apDSBuffer[i] = dup;
        }
        *ppSound = Some(Box::new(CSound::new(
            apDSBuffer,
            ulDataSize,
            dwNumBuffers,
            Some(pWaveFile),
        )));

        S_OK
    }

    #[allow(clippy::too_many_arguments)]
    pub fn CreateStreaming(
        &mut self,
        ppStreamingSound: &mut Option<Box<CStreamingSound>>,
        strWaveFileName: &str,
        dwCreationFlags: DWORD,
        guid3DAlgorithm: GUID,
        dwNotifyCount: DWORD,
        dwNotifySize: DWORD,
        hNotifyEvent: HANDLE,
    ) -> HRESULT {
        let Some(ds) = self.m_pDS.as_deref() else {
            return CO_E_NOTINITIALIZED;
        };

        let mut pDSBuffer: Option<Box<DirectSoundBuffer>> = None;
        let mut pWaveFile = Box::new(CWaveFile::new());
        let count = dwNotifyCount as usize;
        let mut aPosNotify: Vec<DSBPOSITIONNOTIFY> = Vec::new();
        

        pWaveFile.Open(strWaveFileName, None, WAVEFILE_READ);

        let dwDSBufferSize = dwNotifySize * dwNotifyCount;

        let format = pWaveFile.m_wfx;
        let mut wfx = format.unwrap_or_default();
        let dsbd = DSBUFFERDESC {
            dwSize: std::mem::size_of::<DSBUFFERDESC>() as DWORD,
            dwFlags: dwCreationFlags
                | DSBCAPS_CTRLPOSITIONNOTIFY
                | DSBCAPS_GLOBALFOCUS
                | DSBCAPS_GETCURRENTPOSITION2
                | DSBCAPS_CTRLVOLUME
                | DSBCAPS_LOCSOFTWARE,
            dwBufferBytes: dwDSBufferSize,
            guid3DAlgorithm,
            lpwfxFormat: if format.is_some() {
                &mut wfx
            } else {
                null_mut()
            },
            ..Default::default()
        };

        let create_hr = ds.create_sound_buffer_with_format(&dsbd, format, &mut pDSBuffer);
        if failed(create_hr) {
            return E_FAIL;
        }
        let Some(ds_buf) = pDSBuffer else {
            return E_FAIL;
        };

        let mut ds_notify = ds_buf.query_notify();

        if aPosNotify.try_reserve_exact(count).is_err() {
            return E_OUTOFMEMORY;
        }
        for i in 0..count {
            aPosNotify.push(DSBPOSITIONNOTIFY {
                dwOffset: (dwNotifySize * i as DWORD) + dwNotifySize - 1,
                hEventNotify: hNotifyEvent,
            });
        }

        let hr = ds_notify.SetNotificationPositions(&aPosNotify);
        if failed(hr) {
            aPosNotify.clear();
            return E_FAIL;
        }

        aPosNotify.clear();

        *ppStreamingSound = Some(Box::new(CStreamingSound::new(
            ds_buf,
            dwDSBufferSize,
            Some(pWaveFile),
            dwNotifySize,
        )));

        S_OK
    }
}

impl Drop for CSoundManager {
    fn drop(&mut self) {
        self.m_pDS = None;
    }
}

// ---------------------------------------------------------------------------
// class CSound
// ---------------------------------------------------------------------------

#[repr(C)]
pub struct CSound {
    pub m_apDSBuffer: Vec<Option<Box<DirectSoundBuffer>>>,
    pub m_dwDSBufferSize: DWORD,
    pub m_pWaveFile: Option<Box<CWaveFile>>,
    pub m_dwNumBuffers: DWORD,

    // th06 extensions for fadeout
    pub m_dwCurFadeoutProgress: i32,
    pub m_dwTotalFadeout: i32,
    pub m_dwIsFadingOut: BOOL,
}

impl CSound {
    #[must_use]
    pub fn new(
        mut apDSBuffer: Vec<Option<Box<DirectSoundBuffer>>>,
        dwDSBufferSize: DWORD,
        dwNumBuffers: DWORD,
        pWaveFile: Option<Box<CWaveFile>>,
    ) -> Self {
        let count = dwNumBuffers as usize;
        apDSBuffer.resize_with(count, || None);

        let mut sound = Self {
            m_apDSBuffer: apDSBuffer,
            m_dwDSBufferSize: dwDSBufferSize,
            m_pWaveFile: pWaveFile,
            m_dwNumBuffers: dwNumBuffers,
            m_dwCurFadeoutProgress: 0,
            m_dwTotalFadeout: 0,
            m_dwIsFadingOut: FALSE,
        };

        sound.fill_buffer_slot(0, FALSE);

        // Make DirectSound do pre-processing on sound effects.
        let count = (sound.m_dwNumBuffers as usize).min(sound.m_apDSBuffer.len());
        for slot in sound.m_apDSBuffer.iter_mut().take(count) {
            if let Some(buffer) = slot.as_deref_mut() {
                buffer.SetCurrentPosition(0);
            }
        }

        sound
    }

    /// The original assumes a valid wave file format; guard against the
    /// failed `Open` case so a missing WAV cannot dereference null here.
    fn fill_byte(&self) -> u8 {
        let Some(wave) = self.m_pWaveFile.as_deref() else {
            return 0;
        };
        if wave.m_wfx.is_some_and(|wfx| wfx.wBitsPerSample == 8) {
            128
        } else {
            0
        }
    }

    pub fn fill_buffer_slot(&mut self, index: usize, bRepeatWavIfBufferLarger: BOOL) -> HRESULT {
        let fill = self.fill_byte();
        let buffer_size = self.m_dwDSBufferSize as usize;
        let Some(Some(pDSB)) = self.m_apDSBuffer.get_mut(index) else {
            return CO_E_NOTINITIALIZED;
        };
        let mut dwWavDataRead: DWORD = 0;

        let mut hr = Self::restore_buffer_ref(pDSB, None);
        if failed(hr) {
            return dxtrace_err("RestoreBuffer", hr);
        }

        let Some(wave) = self.m_pWaveFile.as_deref_mut() else {
            return CO_E_NOTINITIALIZED;
        };
        wave.ResetFile(false);

        let locked_len = buffer_size.min(pDSB.data.len());
        hr = wave.Read(&mut pDSB.data[..locked_len], &mut dwWavDataRead);
        if failed(hr) {
            return dxtrace_err("Read", hr);
        }

        if dwWavDataRead == 0 {
            pDSB.data[..locked_len].fill(fill);
        } else if (dwWavDataRead as usize) < locked_len {
            if bRepeatWavIfBufferLarger != 0 {
                let mut dwReadSoFar = dwWavDataRead as usize;
                while dwReadSoFar < locked_len {
                    hr = wave.ResetFile(false);
                    if failed(hr) {
                        return dxtrace_err("ResetFile", hr);
                    }
                    hr = wave.Read(
                        &mut pDSB.data[dwReadSoFar..locked_len],
                        &mut dwWavDataRead,
                    );
                    if failed(hr) {
                        return dxtrace_err("Read", hr);
                    }
                    dwReadSoFar = dwReadSoFar.wrapping_add(dwWavDataRead as usize);
                    if dwWavDataRead == 0 {
                        break;
                    }
                }
            } else {
                pDSB.data[dwWavDataRead as usize..locked_len].fill(fill);
            }
        }

        S_OK
    }

    pub fn restore_buffer_ref(
        pDSB: &mut DirectSoundBuffer,
        mut pbWasRestored: Option<&mut BOOL>,
    ) -> HRESULT {
        if let Some(ref mut restored) = pbWasRestored {
            **restored = FALSE;
        }

        let mut dwStatus: DWORD = 0;
        let mut hr = pDSB.GetStatus(&mut dwStatus);
        if failed(hr) {
            return dxtrace_err("GetStatus", hr);
        }

        if (dwStatus & DSBSTATUS_BUFFERLOST) != 0 {
            // Since the app could have just been activated, DirectSound may not
            // be giving us control yet; sleep and retry as the original does.
            loop {
                hr = pDSB.Restore();
                if hr == DSERR_BUFFERLOST {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                // The C++ `while (hr = pDSB->Restore())` calls Restore again.
                hr = pDSB.Restore();
                if hr == 0 {
                    break;
                }
            }

            if let Some(restored) = pbWasRestored {
                *restored = TRUE;
            }
            S_OK
        } else {
            S_FALSE
        }
    }

    #[must_use]
    fn get_free_buffer_index(&self) -> Option<usize> {
        let count = (self.m_dwNumBuffers as usize).min(self.m_apDSBuffer.len());
        if count == 0 {
            return None;
        }
        // C++ only inspects non-null slots (`if (m_apDSBuffer[i])`); a null
        // slot is skipped, not selected as the first free slot.
        for (i, slot) in self.m_apDSBuffer.iter().take(count).enumerate() {
            if let Some(buffer) = slot.as_deref() {
                let mut dwStatus = 0;
                buffer.GetStatus(&mut dwStatus);
                if (dwStatus & DSBSTATUS_PLAYING) == 0 {
                    return Some(i);
                }
            }
        }
        Some((rand() as usize) % count)
    }

    #[must_use]
    pub fn GetFreeBuffer(&mut self) -> Option<&mut DirectSoundBuffer> {
        let idx = self.get_free_buffer_index()?;
        self.m_apDSBuffer[idx].as_deref_mut()
    }

    #[must_use]
    pub fn GetBuffer(&mut self, dwIndex: DWORD) -> Option<&mut DirectSoundBuffer> {
        if dwIndex >= self.m_dwNumBuffers {
            return None;
        }
        self.m_apDSBuffer
            .get_mut(dwIndex as usize)
            .and_then(|s| s.as_deref_mut())
    }

    pub fn Get3DBufferInterface(
        &mut self,
        dwIndex: DWORD,
        ppDS3DBuffer: &mut Option<Box<DirectSound3DBuffer>>,
    ) -> HRESULT {
        if self.m_apDSBuffer.is_empty() {
            return CO_E_NOTINITIALIZED;
        }
        if dwIndex >= self.m_dwNumBuffers {
            return E_INVALIDARG;
        }

        *ppDS3DBuffer = None;

        let Some(buffer) = self.m_apDSBuffer[dwIndex as usize].as_deref() else {
            return CO_E_NOTINITIALIZED;
        };
        *ppDS3DBuffer = buffer.query_3d_buffer();
        S_OK
    }

    pub fn Play(&mut self, dwPriority: DWORD, dwFlags: DWORD) -> HRESULT {
        let Some(idx) = self.get_free_buffer_index() else {
            return dxtrace_err("GetFreeBuffer", E_FAIL);
        };
        let Some(pDSB) = self.m_apDSBuffer[idx].as_deref_mut() else {
            return dxtrace_err("GetFreeBuffer", E_FAIL);
        };

        let mut bRestored: BOOL = FALSE;
        let mut hr = Self::restore_buffer_ref(pDSB, Some(&mut bRestored));
        if failed(hr) {
            return dxtrace_err("RestoreBuffer", hr);
        }

        if bRestored != 0 {
            hr = self.fill_buffer_slot(idx, FALSE);
            if failed(hr) {
                return dxtrace_err("FillBufferWithSound", hr);
            }
            self.Reset();
        }

        self.m_dwIsFadingOut = FALSE;
        self.m_dwCurFadeoutProgress = 0;
        self.m_dwTotalFadeout = 0;

        self.m_apDSBuffer[idx]
            .as_deref_mut()
            .map_or(E_FAIL, |b| b.Play(0, dwPriority, dwFlags))
    }

    pub fn Stop(&mut self) -> HRESULT {
        if self.m_apDSBuffer.is_empty() {
            return CO_E_NOTINITIALIZED;
        }

        let mut hr: HRESULT = 0;
        crate::debug_print!("CSound::Stop ");

        let count = (self.m_dwNumBuffers as usize).min(self.m_apDSBuffer.len());
        for (i, slot) in self.m_apDSBuffer.iter_mut().take(count).enumerate() {
            crate::debug_print!("{} ", i);
            if let Some(buffer) = slot.as_deref_mut() {
                hr |= buffer.Stop();
            }
        }

        crate::debug_print!("\n");
        self.m_dwIsFadingOut = FALSE;

        hr
    }

    pub fn Reset(&mut self) -> HRESULT {
        if self.m_apDSBuffer.is_empty() {
            return CO_E_NOTINITIALIZED;
        }

        let mut hr: HRESULT = 0;
        let count = (self.m_dwNumBuffers as usize).min(self.m_apDSBuffer.len());
        for slot in self.m_apDSBuffer.iter_mut().take(count) {
            if let Some(buffer) = slot.as_deref_mut() {
                hr |= buffer.SetCurrentPosition(0);
            }
        }
        hr
    }

    #[must_use]
    pub fn IsSoundPlaying(&self) -> BOOL {
        let mut bIsPlaying: BOOL = FALSE;

        let count = (self.m_dwNumBuffers as usize).min(self.m_apDSBuffer.len());
        for slot in self.m_apDSBuffer.iter().take(count) {
            if let Some(buffer) = slot.as_deref() {
                let mut dwStatus = 0;
                buffer.GetStatus(&mut dwStatus);
                bIsPlaying |= ((dwStatus & DSBSTATUS_PLAYING) != 0) as BOOL;
            }
        }

        bIsPlaying
    }

    #[must_use]
    pub fn GetWaveFile(&mut self) -> Option<&mut CWaveFile> {
        self.m_pWaveFile.as_deref_mut()
    }
}

// ---------------------------------------------------------------------------
// class CStreamingSound : public CSound
// ---------------------------------------------------------------------------

/// `CSound` is the first field so the in-memory layout matches C++ inheritance.
#[repr(C)]
pub struct CStreamingSound {
    pub base: CSound,
    pub m_dwLastPlayPos: DWORD,
    pub m_dwPlayProgress: DWORD,
    pub m_dwNotifySize: DWORD,
    pub m_dwNextWriteOffset: DWORD,
    pub m_bFillNextNotificationWithSilence: BOOL,
}

impl CStreamingSound {
    #[must_use]
    pub fn new(
        pDSBuffer: Box<DirectSoundBuffer>,
        dwDSBufferSize: DWORD,
        pWaveFile: Option<Box<CWaveFile>>,
        dwNotifySize: DWORD,
    ) -> Self {
        Self {
            base: CSound::new(vec![Some(pDSBuffer)], dwDSBufferSize, 1, pWaveFile),
            m_dwLastPlayPos: 0,
            m_dwPlayProgress: 0,
            m_dwNotifySize: dwNotifySize,
            m_dwNextWriteOffset: 0,
            m_bFillNextNotificationWithSilence: FALSE,
        }
    }

    pub fn UpdateFadeOut(&mut self) -> HRESULT {
        if self.base.m_dwIsFadingOut != 0 {
            self.base.m_dwCurFadeoutProgress = self.base.m_dwCurFadeoutProgress.wrapping_sub(1);
            if self.base.m_dwCurFadeoutProgress <= 0 {
                self.base.m_dwIsFadingOut = FALSE;
                if let Some(buffer) = self.base.GetBuffer(0) {
                    buffer.Stop();
                }
                return 1;
            }
            let total = self.base.m_dwTotalFadeout;
            if total != 0 {
                let vol = (self.base.m_dwCurFadeoutProgress.wrapping_mul(5000) / total) - 5000;
                if let Some(buffer) = self.base.GetBuffer(0) {
                    let _res = buffer.SetVolume(vol);
                }
            }
        }
        0
    }

    /// #pragma var_order(dwDSLockedBufferSize2, pDSLockedBuffer,
    /// dwBytesWrittenToBuffer, pDSLockedBuffer2, bRestored, dwPlayDelta, hr,
    /// dwDSLockedBufferSize, dwCurrentPlayPos)
    pub fn HandleWaveStreamNotification(&mut self, bLoopedPlay: BOOL) -> HRESULT {
        let mut dwCurrentPlayPos: DWORD = 0;
        
        let mut dwBytesWrittenToBuffer: DWORD = 0;

        if self.base.m_apDSBuffer.is_empty() || self.base.m_pWaveFile.is_none() {
            return CO_E_NOTINITIALIZED;
        }

        // Restore the buffer if it was lost.
        let mut bRestored: BOOL = FALSE;
        let mut hr = {
            let Some(buf) = self.base.GetBuffer(0) else {
                return CO_E_NOTINITIALIZED;
            };
            CSound::restore_buffer_ref(buf, Some(&mut bRestored))
        };
        if failed(hr) {
            crate::debug_print!("error : RestoreBuffer in HandleWaveStreamNotification\n");
            return dxtrace_err("RestoreBuffer", hr);
        }

        if bRestored != 0 {
            hr = self.base.fill_buffer_slot(0, FALSE);
            if failed(hr) {
                crate::debug_print!(
                    "error : FillBufferWithSound in HandleWaveStreamNotification\n"
                );
                return dxtrace_err("FillBufferWithSound", hr);
            }
            return S_OK;
        }

        let Some(Some(buf)) = self.base.m_apDSBuffer.get_mut(0) else {
            return CO_E_NOTINITIALIZED;
        };
        let start = (self.m_dwNextWriteOffset as usize).min(buf.data.len());
        let dwDSLockedBufferSize = (self.m_dwNotifySize as usize).min(buf.data.len() - start);
        let locked = &mut buf.data[start..start + dwDSLockedBufferSize];

        let Some(wave) = self.base.m_pWaveFile.as_deref_mut() else {
            return CO_E_NOTINITIALIZED;
        };
        let fill = if wave.m_wfx.is_some_and(|wfx| wfx.wBitsPerSample == 8) {
            128
        } else {
            0
        };
        if self.m_bFillNextNotificationWithSilence == 0 {
            hr = wave.Read(
                &mut locked[..dwDSLockedBufferSize],
                &mut dwBytesWrittenToBuffer,
            );
            if failed(hr) {
                crate::debug_print!(
                    "error : m_pWaveFile->Read in HandleWaveStreamNotification\n"
                );
                return dxtrace_err("Read", hr);
            }
        } else {
            locked.fill(fill);
            dwBytesWrittenToBuffer = dwDSLockedBufferSize as DWORD;
        }

        // If we read less than requested, the file is short.
        if (dwBytesWrittenToBuffer as usize) < dwDSLockedBufferSize {
            if bLoopedPlay == 0 {
                locked[dwBytesWrittenToBuffer as usize..dwDSLockedBufferSize].fill(fill);
                self.m_bFillNextNotificationWithSilence = TRUE;
            } else {
                let mut dwReadSoFar = dwBytesWrittenToBuffer as usize;
                while dwReadSoFar < dwDSLockedBufferSize {
                    hr = wave.ResetFile(true);
                    if failed(hr) {
                        crate::debug_print!(
                            "error : m_pWaveFile->ResetFile in HandleWaveStreamNotification\n"
                        );
                        return dxtrace_err("ResetFile", hr);
                    }
                    hr = wave.Read(
                        &mut locked[dwReadSoFar..dwDSLockedBufferSize],
                        &mut dwBytesWrittenToBuffer,
                    );
                    if failed(hr) {
                        crate::debug_print!(
                            "error : m_pWaveFile->Read(+) in HandleWaveStreamNotification\n"
                        );
                        return dxtrace_err("Read", hr);
                    }
                    dwReadSoFar = dwReadSoFar.wrapping_add(dwBytesWrittenToBuffer as usize);
                    if dwBytesWrittenToBuffer == 0 {
                        break;
                    }
                }
            }
        }

        hr = buf.GetCurrentPosition(Some(&mut dwCurrentPlayPos), None);
        if failed(hr) {
            crate::debug_print!(
                "error : m_apDSBuffer[0]->GetCurrentPosition in HandleWaveStreamNotification\n"
            );
            return dxtrace_err("GetCurrentPosition", hr);
        }

        let dwPlayDelta: DWORD = if dwCurrentPlayPos < self.m_dwLastPlayPos {
            (self.base.m_dwDSBufferSize - self.m_dwLastPlayPos) + dwCurrentPlayPos
        } else {
            dwCurrentPlayPos - self.m_dwLastPlayPos
        };

        self.m_dwPlayProgress = self.m_dwPlayProgress.wrapping_add(dwPlayDelta);
        self.m_dwLastPlayPos = dwCurrentPlayPos;

        if self.m_bFillNextNotificationWithSilence != 0 {
            // Don't cut the sound off before it's done playing.
            if self.m_dwPlayProgress >= wave.GetSize() {
                buf.Stop();
            }
        }

        self.m_dwNextWriteOffset += dwDSLockedBufferSize as DWORD;
        if self.base.m_dwDSBufferSize != 0 {
            self.m_dwNextWriteOffset %= self.base.m_dwDSBufferSize;
        }

        S_OK
    }

    pub fn Reset(&mut self) -> HRESULT {
        if self.base.m_apDSBuffer.first().is_none_or(Option::is_none)
            || self.base.m_pWaveFile.is_none()
        {
            return CO_E_NOTINITIALIZED;
        }

        self.m_dwLastPlayPos = 0;
        self.m_dwPlayProgress = 0;
        self.m_dwNextWriteOffset = 0;
        self.m_bFillNextNotificationWithSilence = FALSE;

        let mut bRestored: BOOL = FALSE;
        let mut hr = {
            let Some(buf) = self.base.GetBuffer(0) else {
                return CO_E_NOTINITIALIZED;
            };
            CSound::restore_buffer_ref(buf, Some(&mut bRestored))
        };
        if failed(hr) {
            return dxtrace_err("RestoreBuffer", hr);
        }

        if bRestored != 0 {
            hr = self.base.fill_buffer_slot(0, FALSE);
            if failed(hr) {
                return dxtrace_err("FillBufferWithSound", hr);
            }
        }

        if let Some(wave) = self.base.m_pWaveFile.as_deref_mut() {
            wave.ResetFile(false);
        }

        self.base
            .GetBuffer(0)
            .map_or(CO_E_NOTINITIALIZED, |b| b.SetCurrentPosition(0))
    }

    pub fn StartFadeOut(&mut self, seconds: f32) {
        self.base.m_dwIsFadingOut = TRUE;
        self.base.m_dwCurFadeoutProgress = (seconds * 60.0) as i32;
        self.base.m_dwTotalFadeout = self.base.m_dwCurFadeoutProgress;
    }
}

// ---------------------------------------------------------------------------
// class CWaveFile
// ---------------------------------------------------------------------------

#[repr(C)]
pub struct CWaveFile {
    pub m_wfx: Option<WAVEFORMATEX>,
    pub m_wfx_extra: Vec<u8>,
    pub m_hmmio: Option<Box<MmioFile>>,
    pub m_ck: MMCKINFO,
    pub m_ckRiff: MMCKINFO,
    pub m_dwSize: DWORD,
    pub m_mmioinfoOut: MMIOINFO,
    pub m_dwFlags: DWORD,
    pub m_bIsReadingFromMemory: BOOL,
    pub m_pbData: Vec<u8>,
    pub m_pbDataCur: usize,
    pub m_ulDataSize: ULONG,

    // Zun extensions
    pub m_loopStartPoint: i32,
    pub m_loopEndPoint: i32,
}

impl Default for CWaveFile {
    fn default() -> Self {
        Self::new()
    }
}

impl CWaveFile {
    #[must_use]
    pub fn new() -> Self {
        Self {
            m_wfx: None,
            m_wfx_extra: Vec::new(),
            m_hmmio: None,
            // The C++ constructor leaves these uninitialised; zeroing them is
            // observable only for invalid files and avoids undefined reads.
            m_ck: MMCKINFO::default(),
            m_ckRiff: MMCKINFO::default(),
            m_dwSize: 0,
            m_mmioinfoOut: MMIOINFO::default(),
            m_dwFlags: 0,
            m_bIsReadingFromMemory: FALSE,
            m_pbData: Vec::new(),
            m_pbDataCur: 0,
            m_ulDataSize: 0,
            m_loopEndPoint: 0,
            m_loopStartPoint: 0,
        }
    }

    pub fn SetLoopPoints(&mut self, start: i32, end: i32) {
        self.m_loopStartPoint = start;
        self.m_loopEndPoint = end;
    }

    pub fn Open(&mut self, strFileName: &str, pwfx: Option<WAVEFORMATEX>, dwFlags: DWORD) -> HRESULT {
        let mut hr = S_OK;

        self.m_dwFlags = dwFlags;
        self.m_bIsReadingFromMemory = FALSE;

        if self.m_dwFlags == WAVEFILE_READ {
            if strFileName.is_empty() {
                return E_INVALIDARG;
            }
            self.m_wfx = None;
            self.m_wfx_extra.clear();

            let mut mmioInfo = MMIOINFO::default();
            self.m_hmmio = mmio_open(strFileName, Some(&mut mmioInfo), MMIO_ALLOCBUF | MMIO_READ);
            if self.m_hmmio.is_none() {
                match mmioInfo.wErrorRet {
                    MMIOERR_ACCESSDENIED => {
                        crate::debug_print!("The file is protected and cannot be opened. \n")
                    }
                    MMIOERR_INVALIDFILE => crate::debug_print!(
                        "Another failure condition occurred. This is the default error for an open-file failure. \n"
                    ),
                    MMIOERR_PATHNOTFOUND => {
                        crate::debug_print!("The directory specification is incorrect. \n")
                    }
                    MMIOERR_SHARINGVIOLATION => crate::debug_print!(
                        "The file is being used by another application and is unavailable. \n"
                    ),
                    MMIOERR_TOOMANYOPENFILES => crate::debug_print!("too Meny Open Files \n"),
                    _ => {}
                }
                crate::debug_print!("error : mmioOpen in CWaveFile::Open()\n");
                return E_FAIL;
            }

            hr = self.ReadMMIO();
            if failed(hr) {
                mmio_close(&mut self.m_hmmio, 0);
                crate::debug_print!("error : ReadOpen in CWaveFile::Open()\n");
                return E_FAIL;
            }

            hr = self.ResetFile(false);
            if failed(hr) {
                crate::debug_print!("error : ResetFile in CWaveFile::Open()\n");
                return E_FAIL;
            }

            // After the reset, the size of the wav file is m_ck.cksize.
            self.m_dwSize = self.m_ck.cksize;
        }

        let _ = pwfx; // unused by the original READ path
        hr
    }

    pub fn OpenFromMemory(
        &mut self,
        pbData: &[u8],
        ulDataSize: ULONG,
        pwfx: Option<WAVEFORMATEX>,
        dwFlags: DWORD,
    ) -> HRESULT {
        self.m_wfx = pwfx;
        self.m_wfx_extra.clear();
        let len = (ulDataSize as usize).min(pbData.len());
        self.m_ulDataSize = len as ULONG;
        self.m_pbData = pbData[..len].to_vec();
        self.m_pbDataCur = 0;
        self.m_bIsReadingFromMemory = TRUE;

        if dwFlags != WAVEFILE_READ {
            return E_NOTIMPL;
        }

        S_OK
    }

    /// Support function for reading a multimedia I/O stream. `m_hmmio` must be
    /// valid before calling. `protected` in C++.
    pub fn ReadMMIO(&mut self) -> HRESULT {
        let mut ckIn = MMCKINFO::default();
        

        self.m_wfx = None;
        self.m_wfx_extra.clear();

        let Some(hmmio) = self.m_hmmio.as_deref_mut() else {
            return dxtrace_err("mmioDescend", E_FAIL);
        };

        if mmio_descend(hmmio, &mut self.m_ckRiff, None, 0) != 0 {
            return dxtrace_err("mmioDescend", E_FAIL);
        }

        // Check to make sure this is a valid wave file.
        if self.m_ckRiff.ckid != FOURCC_RIFF || self.m_ckRiff.fccType != FOURCC_WAVE {
            return dxtrace_err_no_msgbox("mmioFOURCC", E_FAIL);
        }

        // Search the input file for the 'fmt ' chunk.
        ckIn.ckid = mmio_fourcc(b'f', b'm', b't', b' ');
        if mmio_descend(hmmio, &mut ckIn, Some(&self.m_ckRiff), MMIO_FINDCHUNK) != 0 {
            return dxtrace_err("mmioDescend", E_FAIL);
        }

        // Expect the 'fmt' chunk to be at least as large as PCMWAVEFORMAT.
        if ckIn.cksize < std::mem::size_of::<PCMWAVEFORMAT>() as DWORD {
            return dxtrace_err("sizeof(PCMWAVEFORMAT)", E_FAIL);
        }

        // Read the 'fmt ' chunk into `pcmWaveFormat`.
        let mut raw = [0u8; std::mem::size_of::<PCMWAVEFORMAT>()];
        if mmio_read(hmmio, &mut raw) != raw.len() as LONG {
            return dxtrace_err("mmioRead", E_FAIL);
        }
        // SAFETY: `raw` is exactly sizeof(PCMWAVEFORMAT) bytes.
        let pcmWaveFormat: PCMWAVEFORMAT = match parse_pcm_wave_format(&raw) {
            Some(pcm) => pcm,
            None => return E_FAIL,
        };

        // Allocate WAVEFORMATEX, reading the extra byte count for non-PCM data.
        if pcmWaveFormat.wf.wFormatTag == WAVE_FORMAT_PCM {
            let (wfx, extra) = build_waveformatex(&pcmWaveFormat, &[]);
            self.m_wfx = Some(wfx);
            self.m_wfx_extra = extra;
        } else {
            let mut cb_extra_bytes = [0u8; 2];
            if mmio_read(hmmio, &mut cb_extra_bytes) != 2 {
                return dxtrace_err("mmioRead", E_FAIL);
            }
            let cb = read_u16_le(&cb_extra_bytes, 0) as usize;
            let mut extra = vec![0u8; cb];
            if mmio_read(hmmio, &mut extra) != extra.len() as LONG {
                self.m_wfx = None;
                self.m_wfx_extra.clear();
                return dxtrace_err("mmioRead", E_FAIL);
            }
            let (wfx, extra_vec) = build_waveformatex(&pcmWaveFormat, &extra);
            self.m_wfx = Some(wfx);
            self.m_wfx_extra = extra_vec;
        }

        // Ascend the input file out of the 'fmt ' chunk.
        if mmio_ascend(hmmio, &mut ckIn, 0) != 0 {
            self.m_wfx = None;
            self.m_wfx_extra.clear();
            return dxtrace_err("mmioAscend", E_FAIL);
        }

        S_OK
    }

    #[must_use]
    pub fn GetSize(&self) -> DWORD {
        self.m_dwSize
    }

    pub fn ResetFile(&mut self, loop_: bool) -> HRESULT {
        if self.m_bIsReadingFromMemory != 0 {
            self.m_pbDataCur = 0;
        } else {
            let Some(hmmio) = self.m_hmmio.as_deref_mut() else {
                crate::debug_print!("error : m_hmmio\t== NULL in CWaveFile::ResetFile\n");
                return CO_E_NOTINITIALIZED;
            };

            if self.m_dwFlags == WAVEFILE_READ {
                // Seek to the data, then search for the 'data' chunk.
                if mmio_seek(
                    hmmio,
                    self.m_ckRiff.dwDataOffset as LONG + std::mem::size_of::<FOURCC>() as LONG,
                    SEEK_SET,
                ) == -1
                {
                    crate::debug_print!("error : mmioSeek in CWaveFile::ResetFile\n");
                    return dxtrace_err("mmioSeek", E_FAIL);
                }

                self.m_ck.ckid = mmio_fourcc(b'd', b'a', b't', b'a');
                let res = mmio_descend(hmmio, &mut self.m_ck, Some(&self.m_ckRiff), MMIO_FINDCHUNK);
                if res != 0 {
                    crate::debug_print!("error : mmioDescend in CWaveFile::ResetFile\n");
                    return dxtrace_err("mmioDescend", E_FAIL);
                }

                if 0 < self.m_loopEndPoint {
                    self.m_ck.cksize = self.m_loopEndPoint as DWORD;
                }
                if loop_ && 0 < self.m_loopStartPoint {
                    let mut mmioinfoIn = MMIOINFO::default();
                    if mmio_get_info(hmmio, &mut mmioinfoIn, 0) != 0 {
                        crate::debug_print!("error : mmioGetInfo in CWaveFile::ResetFile\n");
                        return E_FAIL;
                    }
                    for _ in 0..self.m_loopStartPoint {
                        if mmioinfoIn.at_end() {
                            if mmio_advance(hmmio, &mut mmioinfoIn, 0) != 0 {
                                crate::debug_print!(
                                    "error : mmioAdvance in CWaveFile::ResetFile\n"
                                );
                                return E_FAIL;
                            }
                            if mmioinfoIn.at_end() {
                                crate::debug_print!("error : mmioinfoIn.pchNext == mmioinfoIn.pchEndRead in CWaveFile::ResetFile\n");
                                return E_FAIL;
                            }
                        }
                        mmioinfoIn.advance_pos(1);
                    }
                    self.m_ck.cksize = self
                        .m_ck
                        .cksize
                        .wrapping_sub(self.m_loopStartPoint as DWORD);
                    if mmio_set_info(hmmio, &mmioinfoIn, 0) != 0 {
                        crate::debug_print!("error : mmioSetInfo in CWaveFile::ResetFile\n");
                        return E_FAIL;
                    }
                }
            }
        }

        S_OK
    }

    pub fn Read(&mut self, buffer: &mut [u8], pdwSizeRead: &mut DWORD) -> HRESULT {
        if self.m_bIsReadingFromMemory != 0 {
            *pdwSizeRead = 0;

            let available = self.m_pbData.len().saturating_sub(self.m_pbDataCur);
            let n = buffer.len().min(available);
            buffer[..n].copy_from_slice(&self.m_pbData[self.m_pbDataCur..self.m_pbDataCur + n]);
            *pdwSizeRead = n as DWORD;
            // The original does not advance m_pbDataCur here; keep that
            // behaviour (ResetFile is the only thing that moves it).
            return S_OK;
        }

        let Some(hmmio) = self.m_hmmio.as_deref_mut() else {
            return CO_E_NOTINITIALIZED;
        };

        *pdwSizeRead = 0;

        let mut mmioinfoIn = MMIOINFO::default();
        if mmio_get_info(hmmio, &mut mmioinfoIn, 0) != 0 {
            crate::debug_print!("error :\t{}:{}\n", file!(), line!());
            return dxtrace_err("mmioGetInfo", E_FAIL);
        }

        let cbDataIn = (buffer.len().min(self.m_ck.cksize as usize)) as DWORD;
        self.m_ck.cksize -= cbDataIn;

        for dst in &mut buffer[..cbDataIn as usize] {
            if mmioinfoIn.at_end() {
                if mmio_advance(hmmio, &mut mmioinfoIn, MMIO_READ) != 0 {
                    crate::debug_print!("error :\t{}:{}\n", file!(), line!());
                    return dxtrace_err("mmioAdvance", E_FAIL);
                }
                if mmioinfoIn.at_end() {
                    crate::debug_print!("error :\t{}:{}\n", file!(), line!());
                    return dxtrace_err("mmioinfoIn.pchNext", E_FAIL);
                }
            }

            let pos = mmioinfoIn.current_pos();
            *dst = hmmio.data[pos];
            mmioinfoIn.advance_pos(1);
        }

        if mmio_set_info(hmmio, &mmioinfoIn, 0) != 0 {
            crate::debug_print!("error :\t{}:{}\n", file!(), line!());
            return dxtrace_err("mmioSetInfo", E_FAIL);
        }

        *pdwSizeRead = cbDataIn;
        S_OK
    }

    pub fn Close(&mut self) -> HRESULT {
        if self.m_dwFlags == WAVEFILE_READ {
            mmio_close(&mut self.m_hmmio, 0);
        }
        S_OK
    }

    #[must_use]
    pub fn GetFormat(&self) -> Option<&WAVEFORMATEX> {
        self.m_wfx.as_ref()
    }
}

impl Drop for CWaveFile {
    fn drop(&mut self) {
        self.Close();
    }
}

// ---------------------------------------------------------------------------
// Tests for the WAV header parsing helpers
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn msvcrt_rand_matches_cpp_runtime_sequence() {
        let mut state = 1u32;
        let expected = [41, 18467, 6334, 26500, 19169, 15724, 11478, 29358];
        for (i, want) in expected.into_iter().enumerate() {
            assert_eq!(msvcrt_rand_next(&mut state), want, "rand() value {i}");
        }
    }

    fn make_wave(fmt_tag: u16, extra: &[u8]) -> Vec<u8> {
        // 16-byte PCMWAVEFORMAT, then (for non-PCM) cbSize + extra bytes.
        let mut fmt = Vec::new();
        fmt.extend_from_slice(&fmt_tag.to_le_bytes());
        fmt.extend_from_slice(&2u16.to_le_bytes());
        fmt.extend_from_slice(&44_100u32.to_le_bytes());
        fmt.extend_from_slice(&176_400u32.to_le_bytes());
        fmt.extend_from_slice(&4u16.to_le_bytes());
        fmt.extend_from_slice(&16u16.to_le_bytes());
        if fmt_tag != WAVE_FORMAT_PCM {
            fmt.extend_from_slice(&(extra.len() as u16).to_le_bytes());
            fmt.extend_from_slice(extra);
        }

        let data_size: DWORD = 32;
        let fmt_size = fmt.len() as DWORD;
        let riff_size = 4 + (8 + fmt_size) + (8 + data_size);
        let mut v = Vec::new();
        v.extend_from_slice(b"RIFF");
        v.extend_from_slice(&riff_size.to_le_bytes());
        v.extend_from_slice(b"WAVE");
        v.extend_from_slice(b"fmt ");
        v.extend_from_slice(&fmt_size.to_le_bytes());
        v.extend_from_slice(&fmt);
        v.extend_from_slice(b"data");
        v.extend_from_slice(&data_size.to_le_bytes());
        v.extend_from_slice(&vec![0x80u8; data_size as usize]);
        v
    }

    #[test]
    fn parse_pcm_wave_format_reads_every_field() {
        let wave = make_wave(WAVE_FORMAT_PCM, &[]);
        let chunk = &wave[20..36];
        let pcm = parse_pcm_wave_format(chunk).expect("16-byte fmt chunk");
        // Copy each field out of the packed struct: `assert_eq!` would take a
        // reference to a potentially unaligned field.
        assert!(pcm.wf.wFormatTag == WAVE_FORMAT_PCM);
        assert!(pcm.wf.nChannels == 2);
        assert!(pcm.wf.nSamplesPerSec == 44_100);
        assert!(pcm.wf.nAvgBytesPerSec == 176_400);
        assert!(pcm.wf.nBlockAlign == 4);
        assert!(pcm.wBitsPerSample == 16);
    }

    #[test]
    fn parse_pcm_wave_format_rejects_short_chunk() {
        assert!(parse_pcm_wave_format(&[0u8; 15]).is_none());
        assert!(parse_pcm_wave_format(&[]).is_none());
    }

    #[test]
    fn parse_wave_fmt_chunk_handles_extra_bytes() {
        let wave = make_wave(3, &[1, 2, 3, 4]);
        let parsed = parse_wave_fmt_chunk(&wave).expect("fmt chunk in RIFF/WAVE");
        assert!(parsed.pcm.wf.wFormatTag == 3);
        assert_eq!(parsed.extra, &[1, 2, 3, 4]);

        let pcm_wave = make_wave(WAVE_FORMAT_PCM, &[]);
        let parsed = parse_wave_fmt_chunk(&pcm_wave).expect("pcm fmt chunk");
        assert!(parsed.extra.is_empty());

        let bad = make_wave(WAVE_FORMAT_PCM, &[]);
        assert!(parse_wave_fmt_chunk(&bad[4..]).is_none());
    }

    #[test]
    fn read_mmio_parses_pcm_header() {
        let mut wave = CWaveFile::new();
        wave.m_dwFlags = WAVEFILE_READ;
        wave.m_hmmio = mmio_open_memory(make_wave(WAVE_FORMAT_PCM, &[]));
        assert_eq!(wave.ReadMMIO(), S_OK);
        let wfx = wave.m_wfx.expect("WAVEFORMATEX parsed");
        assert!(wfx.wFormatTag == WAVE_FORMAT_PCM);
        assert!(wfx.nChannels == 2);
        assert!(wfx.nSamplesPerSec == 44_100);
        assert!(wfx.wBitsPerSample == 16);
        assert!(wfx.cbSize == 0);
    }

    #[test]
    fn read_mmio_parses_non_pcm_extra_bytes() {
        let mut wave = CWaveFile::new();
        wave.m_dwFlags = WAVEFILE_READ;
        wave.m_hmmio = mmio_open_memory(make_wave(0x0055, &[0xAA, 0xBB]));
        assert_eq!(wave.ReadMMIO(), S_OK);
        let wfx = wave.m_wfx.expect("WAVEFORMATEX parsed");
        assert!(wfx.wFormatTag == 0x0055);
        assert!(wfx.cbSize == 2);
        assert_eq!(wave.m_wfx_extra, [0xAA, 0xBB]);
    }

    #[test]
    fn reset_file_finds_data_chunk_and_reads_it() {
        let mut wave = CWaveFile::new();
        wave.m_dwFlags = WAVEFILE_READ;
        wave.m_hmmio = mmio_open_memory(make_wave(WAVE_FORMAT_PCM, &[]));
        assert_eq!(wave.ReadMMIO(), S_OK);
        assert_eq!(wave.ResetFile(false), S_OK);
        let mut out = [0u8; 32];
        let mut read = 0;
        assert_eq!(wave.Read(&mut out, &mut read), S_OK);
        assert_eq!(read, 32);
        assert!(out.iter().all(|b| *b == 0x80));
    }

    #[test]
    fn sound_manager_creates_plays_and_streams_buffers() {
        let path = std::env::temp_dir()
            .join(format!("th06_zwave_{}.wav", std::process::id()))
            .to_string_lossy()
            .into_owned();
        assert!(std::fs::write(&path, make_wave(WAVE_FORMAT_PCM, &[])).is_ok());

        let mut manager = CSoundManager::new();
        assert_eq!(
            manager.Initialize(std::ptr::null_mut(), 2, 2, 44_100, 16),
            S_OK
        );
        assert!(manager.GetDirectSound().is_some());

        let mut sound = None;
        assert_eq!(
            manager.Create(&mut sound, &path, 0, GUID::default(), 2),
            S_OK
        );
        let sound = sound.as_deref_mut().expect("CSound created");
        assert_eq!(sound.m_apDSBuffer.len(), 2);
        assert_eq!(sound.GetBuffer(0).expect("buffer 0").data.len(), 32);
        assert!(sound
            .GetBuffer(0)
            .expect("buffer 0")
            .data
            .iter()
            .all(|byte| *byte == 0x80));
        assert_eq!(sound.IsSoundPlaying(), FALSE);
        assert_eq!(sound.Play(0, DSBPLAY_LOOPING), S_OK);
        assert_eq!(sound.IsSoundPlaying(), TRUE);

        let mut three_d = None;
        assert_eq!(sound.Get3DBufferInterface(0, &mut three_d), S_OK);
        assert!(three_d.is_some());
        assert_eq!(
            sound.Get3DBufferInterface(2, &mut three_d),
            E_INVALIDARG
        );
        assert_eq!(sound.Stop(), S_OK);
        assert_eq!(sound.IsSoundPlaying(), FALSE);
        assert!(sound.GetFreeBuffer().is_some());

        let mut streaming = None;
        assert_eq!(
            manager.CreateStreaming(
                &mut streaming,
                &path,
                0,
                GUID::default(),
                2,
                16,
                std::ptr::null_mut(),
            ),
            S_OK
        );
        let streaming = streaming.as_mut().expect("CStreamingSound created");
        assert_eq!(streaming.base.m_apDSBuffer.len(), 1);
        let buffer = streaming.base.GetBuffer(0).expect("stream buffer");
        assert_eq!(buffer.notify_positions.borrow().len(), 2);
        assert_eq!(buffer.notify_positions.borrow()[0].dwOffset, 15);
        assert_eq!(buffer.notify_positions.borrow()[1].dwOffset, 31);
        assert_eq!(streaming.Reset(), S_OK);
        assert_eq!(streaming.base.Play(0, DSBPLAY_LOOPING), S_OK);
        assert_eq!(streaming.HandleWaveStreamNotification(TRUE), S_OK);
        streaming.StartFadeOut(1.0);
        assert_eq!(streaming.UpdateFadeOut(), 0);
        assert_eq!(streaming.base.Stop(), S_OK);

        let pcm = parse_wave_fmt_chunk(&make_wave(WAVE_FORMAT_PCM, &[]))
            .expect("PCM chunk")
            .pcm;
        let (wfx, _) = build_waveformatex(&pcm, &[]);
        let mut memory_sound = None;
        let wave_bytes = make_wave(WAVE_FORMAT_PCM, &[]);
        assert_eq!(
            manager.CreateFromMemory(
                &mut memory_sound,
                &wave_bytes[44..],
                32,
                Some(wfx),
                0,
                GUID::default(),
                1,
            ),
            S_OK
        );
        assert!(memory_sound.is_some());

        let mut playable = Some(Box::new(CSound::new(
            vec![None],
            0,
            0,
            None,
        )));
        assert_eq!(DSUtil_PlaySound(playable.as_deref_mut()), ());
        assert_eq!(DSUtil_StopSound(playable.as_deref_mut()), ());
        let _ = manager.GetDirectSound();
        let _ = std::fs::remove_file(&path);
    }
}

}

pub use dsound_shim::*;
pub use zwave::*;
