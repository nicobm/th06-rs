#![allow(non_snake_case, non_upper_case_globals)]
//! Minimal stand-ins for the DirectSound 8 / WinMM surface used by `zwave.cpp`.
//!
//! The original talks to COM interfaces and to the multimedia I/O API. Keeping
//! small Rust objects with the same method names lets `zwave.rs` follow the C++
//! control flow while remaining buildable without Windows or external crates.
//! The audio hardware itself is of course not emulated: every method records
//! what would have happened with a `// TODO(port):` note and returns the same
//! `HRESULT` the original expects. `mmio_*` is the exception — it works over a
//! fully buffered, in-memory WAVE image so header parsing can be tested.

use crate::compat::{c_void, DWORD, HANDLE, HRESULT, HWND, LONG, S_OK, UINT};
use std::ffi::c_char;

pub type ULONG = u32;
/// `LPTSTR` is `LPSTR` in the non-unicode build used by the decompilation.
pub type LPTSTR = crate::compat::LPSTR;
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
// HRESULTs not present in compat::win32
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

pub const FOURCC_RIFF: FOURCC = crate::compat::mmio_fourcc(b'R', b'I', b'F', b'F');
pub const FOURCC_WAVE: FOURCC = crate::compat::mmio_fourcc(b'W', b'A', b'V', b'E');
pub const FOURCC_FMT: FOURCC = crate::compat::mmio_fourcc(b'f', b'm', b't', b' ');
pub const FOURCC_DATA: FOURCC = crate::compat::mmio_fourcc(b'd', b'a', b't', b'a');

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
    // TODO(port): no audio device; just hand back an inert interface.
    *out = Some(Box::new(DirectSound8));
    S_OK
}

pub struct DirectSound8;

impl DirectSound8 {
    // TODO(port): cooperative level has no meaning without a real device.
    pub fn SetCooperativeLevel(&mut self, _hWnd: HWND, _dwLevel: DWORD) -> HRESULT {
        S_OK
    }

    pub fn create_sound_buffer_box(
        &self,
        dsbd: &DSBUFFERDESC,
        out: &mut Option<Box<DirectSoundBuffer>>,
    ) -> HRESULT {
        *out = Some(Box::new(DirectSoundBuffer {
            data: vec![0u8; dsbd.dwBufferBytes as usize],
            playing: false,
        }));
        S_OK
    }

    pub fn duplicate_sound_buffer_box(
        &self,
        src: Option<&DirectSoundBuffer>,
        out: &mut Option<Box<DirectSoundBuffer>>,
    ) -> HRESULT {
        let data = src.map_or_else(Vec::new, |s| s.data.clone());
        *out = Some(Box::new(DirectSoundBuffer {
            data,
            playing: false,
        }));
        S_OK
    }
}

pub struct DirectSoundBuffer {
    /// Backing store handed out by `Lock`.
    pub data: Vec<u8>,
    /// Whether `Play` has started this buffer and `Stop` has not ended it.
    pub playing: bool,
}

impl DirectSoundBuffer {
    // TODO(port): SetFormat is a no-op; the format is remembered in `wfx`.
    pub fn SetFormat(&mut self, _pwfx: *const WAVEFORMATEX) -> HRESULT {
        S_OK
    }

    // TODO(port): buffers never get lost in the shim; only report playing.
    pub fn GetStatus(&self, lpdwStatus: &mut DWORD) -> HRESULT {
        *lpdwStatus = if self.playing { DSBSTATUS_PLAYING } else { 0 };
        S_OK
    }

    pub fn Restore(&mut self) -> HRESULT {
        S_OK
    }

    // TODO(port): playback position is not tracked.
    pub fn SetCurrentPosition(&mut self, _dwNewPosition: DWORD) -> HRESULT {
        S_OK
    }

    pub fn Play(&mut self, _dwReserved1: DWORD, _dwPriority: DWORD, _dwFlags: DWORD) -> HRESULT {
        // TODO(port): no device, so playback is a no-op but succeeds.
        self.playing = true;
        S_OK
    }

    pub fn Stop(&mut self) -> HRESULT {
        self.playing = false;
        S_OK
    }

    pub fn SetVolume(&mut self, _lVolume: i32) -> HRESULT {
        // TODO(port): volume is not applied without a device.
        S_OK
    }

    pub fn GetCurrentPosition(
        &self,
        lpdwCurrent: Option<&mut DWORD>,
        lpdwWrite: Option<&mut DWORD>,
    ) -> HRESULT {
        // TODO(port): always report position 0.
        if let Some(cur) = lpdwCurrent {
            *cur = 0;
        }
        if let Some(write) = lpdwWrite {
            *write = 0;
        }
        S_OK
    }

    #[must_use]
    pub fn query_notify(&self) -> DirectSoundNotify {
        DirectSoundNotify
    }

    #[must_use]
    pub fn query_3d_buffer(&self) -> Option<Box<DirectSound3DBuffer>> {
        Some(Box::new(DirectSound3DBuffer))
    }
}

pub struct DirectSoundNotify;

impl DirectSoundNotify {
    // TODO(port): notification events are never signalled without a device.
    pub fn SetNotificationPositions(&mut self, _positions: &[DSBPOSITIONNOTIFY]) -> HRESULT {
        S_OK
    }
}

pub struct DirectSound3DBuffer;

#[cfg(test)]
mod tests {
    use super::*;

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
