#![allow(non_snake_case)]
//! `MidiOutput.hpp` / `MidiOutput.cpp` — Standard MIDI File playback.
//!
//! The WinMM device and timer calls are inert shims from [`super::shims`];
//! the file parser, delta-time decoder, running status, channel state,
//! loop-point markers, tempo/fade handling and short-message packing are
//! ported verbatim.

use std::cell::RefCell;
use std::ffi::{c_char, c_void, CStr};
use std::ptr;

use crate::compat::{BOOL, DWORD, FALSE, TRUE, WORD};
use crate::core::{MidiCC, MidiMetaEvent, MidiOpcode, MidiTrack, ZunResult};

use super::shims as dev;

pub const MAX_MIDI_FILES: usize = 32;
pub const MIDI_CHANNEL_COUNT: usize = 16;

/// `struct MidiTimer` (0x10 bytes on the original 32-bit build). The first
/// field stands in for the C++ vtable pointer so field offsets match.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct MidiTimer {
    /// TODO(port): real C++ vtable for the virtual `OnTimerElapsed`.
    pub vtable: *mut c_void,
    pub timerId: u32,
    pub timeCaps: dev::TIMECAPS,
}

impl Default for MidiTimer {
    fn default() -> Self {
        Self {
            vtable: ptr::null_mut(),
            timerId: 0,
            timeCaps: dev::TIMECAPS::default(),
        }
    }
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<MidiTimer>() == 0x10);

impl MidiTimer {
    /// `MidiTimer::MidiTimer()`
    #[must_use]
    pub fn new() -> Self {
        let mut this = Self::default();
        let _ = dev::time_get_dev_caps(
            &mut this.timeCaps,
            std::mem::size_of::<dev::TIMECAPS>() as u32,
        );
        this.timerId = 0;
        this
    }

    /// `MidiTimer::~MidiTimer()`
    pub fn drop_timer(&mut self) {
        self.StopTimer();
        dev::time_end_period(self.timeCaps.wPeriodMin);
    }

    /// `MidiTimer::OnTimerElapsed()` (the base implementation is empty).
    pub fn OnTimerElapsed(&mut self) {}

    /// `MidiTimer::StartTimer(u32 delay, LPTIMECALLBACK cb, DWORD_PTR data)`
    pub fn StartTimer(&mut self, delay: u32, cb: dev::LPTIMECALLBACK, data: dev::DWORD_PTR) -> u32 {
        self.StopTimer();
        dev::time_begin_period(self.timeCaps.wPeriodMin);
        self.timerId = match cb {
            Some(callback) => dev::time_set_event(
                delay,
                self.timeCaps.wPeriodMin,
                Some(callback),
                data,
                dev::TIME_PERIODIC,
            ),
            None => dev::time_set_event(
                delay,
                self.timeCaps.wPeriodMin,
                Some(midi_timer_default_timer_callback),
                data,
                dev::TIME_PERIODIC,
            ),
        };
        self.timerId
    }

    /// `MidiTimer::StopTimer()`
    pub fn StopTimer(&mut self) -> i32 {
        if self.timerId != 0 {
            dev::time_kill_event(self.timerId);
        }
        dev::time_end_period(self.timeCaps.wPeriodMin);
        self.timerId = 0;
        1
    }
}

/// `void CALLBACK MidiTimer_DefaultTimerCallback(...)`
pub unsafe extern "C" fn midi_timer_default_timer_callback(
    _uTimerID: UINT,
    _uMsg: UINT,
    _dwUser: dev::DWORD_PTR,
    _dw1: dev::DWORD_PTR,
    _dw2: dev::DWORD_PTR,
) {
    // SAFETY: the shim never fires this callback; when invoked directly by a
    // test, the thread-local holds the live global `MidiOutput`.
    with_midi_output(|output| output.OnTimerElapsed());
}

use crate::compat::UINT;

/// `class MidiDevice` (0x8 bytes on the original 32-bit build).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct MidiDevice {
    pub handle: dev::HMIDIOUT,
    pub deviceId: u32,
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<MidiDevice>() == 0x8);

impl MidiDevice {
    #[must_use]
    pub fn new() -> Self {
        Self {
            handle: ptr::null_mut(),
            deviceId: 0,
        }
    }

    /// `MidiDevice::~MidiDevice()`
    pub fn drop_device(&mut self) {
        self.Close();
    }

    /// `BOOL MidiDevice::OpenDevice(u32 uDeviceId)`
    pub fn OpenDevice(&mut self, uDeviceId: u32) -> BOOL {
        if !self.handle.is_null() {
            if self.deviceId != uDeviceId {
                self.Close();
            } else {
                return FALSE;
            }
        }
        self.deviceId = uDeviceId;
        let hwnd = dev::supervisor(|s| s.hwnd_game_window);
        // The original compares against `MMSYSERR_NOERROR` and returns the
        // negated result; keep that (surprising) convention.
        (dev::midi_out_open(
            &mut self.handle,
            uDeviceId,
            hwnd as dev::DWORD_PTR,
            0,
            dev::CALLBACK_WINDOW,
        ) != dev::MMSYSERR_NOERROR) as BOOL
    }

    /// `ZunResult MidiDevice::Close()`
    pub fn Close(&mut self) -> ZunResult {
        if self.handle.is_null() {
            return ZunResult::ZunError;
        }
        let _ = dev::midi_out_reset(self.handle);
        let _ = dev::midi_out_close(self.handle);
        self.handle = ptr::null_mut();
        ZunResult::ZunSuccess
    }

    /// `BOOL MidiDevice::SendLongMsg(LPMIDIHDR pmh)`
    pub fn SendLongMsg(&self, pmh: *mut dev::MIDIHDR) -> BOOL {
        if self.handle.is_null() {
            return FALSE;
        }
        if dev::midi_out_prepare_header(
            self.handle,
            pmh,
            std::mem::size_of::<dev::MIDIHDR>() as UINT,
        ) != dev::MMSYSERR_NOERROR
        {
            return TRUE;
        }
        (dev::midi_out_long_msg(
            self.handle,
            pmh,
            std::mem::size_of::<dev::MIDIHDR>() as UINT,
        ) != dev::MMSYSERR_NOERROR) as BOOL
    }

    /// `BOOL MidiDevice::SendShortMsg(DWORD msg)`
    pub fn SendShortMsg(&self, msg: DWORD) -> BOOL {
        if self.handle.is_null() {
            return FALSE;
        }
        (dev::midi_out_short_msg(self.handle, msg) != dev::MMSYSERR_NOERROR) as BOOL
    }

    /// `BOOL MidiDevice::SendShortMsg(u8 midiStatus, u8 firstByte, u8 secondByte)`
    pub fn SendShortMsgBytes(&self, midiStatus: u8, firstByte: u8, secondByte: u8) -> BOOL {
        if self.handle.is_null() {
            return FALSE;
        }
        let data = u32::from_le_bytes([midiStatus, firstByte, secondByte, 0]);
        self.SendShortMsg(data)
    }

    /// `void MidiDevice::GetDeviceName(u32 uDeviceId, char *name)`
    pub fn GetDeviceName(&self, uDeviceId: u32, name: &mut [u8]) {
        let mut caps = dev::MIDIOUTCAPS::default();
        let _ = dev::midi_out_get_dev_caps(
            uDeviceId,
            &mut caps,
            std::mem::size_of::<dev::MIDIOUTCAPS>() as UINT,
        );
        // SAFETY: `szPname` is a fixed inline char array in `caps`.
        let source = unsafe { CStr::from_ptr(caps.szPname.as_ptr()) }.to_bytes();
        let count = source.len().min(name.len().saturating_sub(1));
        name[..count].copy_from_slice(&source[..count]);
        if let Some(slot) = name.get_mut(count) {
            *slot = 0;
        }
    }
}

/// `struct MidiChannel` (0x17 bytes on the original build).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct MidiChannel {
    pub keysPressed: [u8; 128 / 8],
    pub program: u8,
    pub bankMSB: u8,
    pub pan: u8,
    pub reverbDepth: u8,
    pub chorusDepth: u8,
    pub rawVolume: u8,
    pub mixedVolume: u8,
}

impl Default for MidiChannel {
    fn default() -> Self {
        Self {
            keysPressed: [0; 16],
            program: 0,
            bankMSB: 0,
            pan: 0,
            reverbDepth: 0,
            chorusDepth: 0,
            rawVolume: 0,
            mixedVolume: 0,
        }
    }
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<MidiChannel>() == 0x17);

/// `WORD ConvWord(WORD data)` — byte swap.
#[must_use]
pub const fn conv_word(data: WORD) -> WORD {
    data.swap_bytes()
}

/// `DWORD ConvDWord(DWORD data)` — byte swap.
#[must_use]
pub const fn conv_dword(data: DWORD) -> DWORD {
    data.swap_bytes()
}

/// `DWORD GetDeltaTime(LPBYTE *data)` — MIDI variable-length quantity.
///
/// Returns `(value, bytes_consumed)`; `None` means the cursor ran past the end.
#[must_use]
pub fn get_delta_time(data: &[u8], cursor: &mut usize) -> Option<DWORD> {
    let mut count: DWORD = 0;
    loop {
        let temp = *data.get(*cursor)?;
        *cursor = cursor.saturating_add(1);
        count = count.wrapping_shl(7).wrapping_add((temp & 0x7f) as DWORD);
        if temp & 0x80 == 0 {
            return Some(count);
        }
    }
}

/// `class MidiOutput : MidiTimer` (0x300 bytes on the original 32-bit build).
#[repr(C)]
pub struct MidiOutput {
    pub base: MidiTimer,
    pub midiHeaders: [*mut dev::MIDIHDR; MAX_MIDI_FILES],
    pub midiHeadersCursor: i32,
    pub midiFileData: [*mut u8; MAX_MIDI_FILES],
    pub numTracks: i32,
    pub format: u32,
    pub divisions: i32,
    pub tempo: i32,
    /// `alignment_padding(0x4)` before the two `u64` timestamps.
    pub padding_124: u32,
    pub msSinceLastTempoEvent: u64,
    pub msOfLastTempoEvent: u64,
    pub tracks: *mut MidiTrack,
    pub midiOutDev: MidiDevice,
    /// `unreferenced_fields(0x10)`.
    pub unused_144: [u8; 0x10],
    pub channels: [MidiChannel; MIDI_CHANNEL_COUNT],
    pub transpose: i8,
    /// `alignment_padding(0x1)` expanded to three bytes for 4-byte alignment.
    pub padding_2c5: [u8; 3],
    pub volumeMultiplier: f32,
    pub prevFadeOutVolume: u32,
    pub unk2d0: u32,
    pub isVolumeLocked: BOOL,
    pub unk2d8: u32,
    pub unk2dc: u32,
    pub isFadingOut: BOOL,
    pub fadeOutDuration: i32,
    pub fadeOutTimer: i32,
    pub loopTempo: i32,
    pub padding_2ec: u32,
    pub loopMsSinceLastTempoEvent: u64,
    pub loopMsOfLastTempoEvent: u64,
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<MidiOutput>() == 0x300);

impl Default for MidiOutput {
    /// `MidiOutput::MidiOutput()`
    fn default() -> Self {
        Self {
            base: MidiTimer::new(),
            midiHeaders: [ptr::null_mut(); MAX_MIDI_FILES],
            midiHeadersCursor: 0,
            midiFileData: [ptr::null_mut(); MAX_MIDI_FILES],
            numTracks: 0,
            format: 0,
            divisions: 0,
            tempo: 0,
            padding_124: 0,
            msSinceLastTempoEvent: 0,
            msOfLastTempoEvent: 0,
            tracks: ptr::null_mut(),
            midiOutDev: MidiDevice::new(),
            unused_144: [0; 0x10],
            channels: [MidiChannel::default(); MIDI_CHANNEL_COUNT],
            transpose: 0,
            padding_2c5: [0; 3],
            volumeMultiplier: 0.0,
            prevFadeOutVolume: 0,
            unk2d0: 0,
            isVolumeLocked: FALSE,
            unk2d8: 0,
            unk2dc: 0,
            isFadingOut: FALSE,
            fadeOutDuration: 0,
            fadeOutTimer: 0,
            loopTempo: 0,
            padding_2ec: 0,
            loopMsSinceLastTempoEvent: 0,
            loopMsOfLastTempoEvent: 0,
        }
    }
}

// The original allocates file data with `new[]`/`ZUN_ALLOC`; a small header
// before each allocation keeps its length so `ZUN_FREE` can reconstruct the
// layout without changing the ported struct.
fn alloc_byte_data(bytes: &[u8]) -> *mut u8 {
    let header = std::mem::size_of::<usize>();
    let total = match header.checked_add(bytes.len()) {
        Some(n) => n,
        None => return ptr::null_mut(),
    };
    let layout = match std::alloc::Layout::from_size_align(total, std::mem::align_of::<usize>()) {
        Ok(l) => l,
        Err(_) => return ptr::null_mut(),
    };
    // SAFETY: `layout` is non-zero and was just built from a checked length.
    unsafe {
        let base = std::alloc::alloc(layout);
        if base.is_null() {
            return ptr::null_mut();
        }
        ptr::write(base.cast::<usize>(), bytes.len());
        ptr::copy_nonoverlapping(bytes.as_ptr(), base.add(header), bytes.len());
        base.add(header)
    }
}

fn free_byte_data(ptr: *mut u8) {
    if ptr.is_null() {
        return;
    }
    let header = std::mem::size_of::<usize>();
    // SAFETY: `ptr` came from `alloc_byte_data`; its header holds the length.
    unsafe {
        let base = ptr.sub(header);
        let len = ptr::read(base.cast::<usize>());
        let layout = std::alloc::Layout::from_size_align_unchecked(
            header + len,
            std::mem::align_of::<usize>(),
        );
        std::alloc::dealloc(base, layout);
    }
}

fn read_u16(data: &[u8], at: usize) -> Option<WORD> {
    let raw = data.get(at..at + 2)?;
    Some(u16::from_le_bytes([raw[0], raw[1]]))
}
fn read_u32(data: &[u8], at: usize) -> Option<DWORD> {
    let raw = data.get(at..at + 4)?;
    Some(DWORD::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]))
}

/// Returns the bytes owned by a `MidiTrack` as a slice.
///
/// # Safety
/// `track` must own a live allocation of `track.length` bytes.
unsafe fn track_data<'a>(track: *const MidiTrack) -> Option<&'a [u8]> {
    let t = &*track;
    if t.data.is_null() || t.length == 0 {
        return None;
    }
    Some(std::slice::from_raw_parts(t.data, t.length as usize))
}

/// Byte offset of `cursor` inside the track data, or `None` if it escaped.
///
/// # Safety
/// `track` must own a live allocation; both pointers must point into it.
unsafe fn cursor_offset(track: *const MidiTrack) -> Option<usize> {
    let t = &*track;
    if t.data.is_null() || t.read_cursor.is_null() {
        return None;
    }
    let offset = t.read_cursor.offset_from(t.data);
    if offset < 0 || offset as usize > t.length as usize {
        None
    } else {
        Some(offset as usize)
    }
}

/// Reads one byte at `readCursor` and advances it, as `u8 code = *cursor++`.
///
/// # Safety
/// `track` must own a live allocation and its cursor must be in bounds.
unsafe fn read_byte(track: *mut MidiTrack) -> Option<u8> {
    let offset = cursor_offset(track)?;
    let t = &*track;
    let value = *t.data.add(offset);
    (*track).read_cursor = t.data.add(offset + 1);
    Some(value)
}

/// `GetDeltaTime(&track->readCursor)` over a live track allocation.
///
/// # Safety
/// See [`read_byte`].
unsafe fn read_delta(track: *mut MidiTrack) -> Option<DWORD> {
    let data = track_data(track)?;
    let mut cursor = cursor_offset(track)?;
    let value = get_delta_time(data, &mut cursor)?;
    (*track).read_cursor = (*track).data.add(cursor);
    Some(value)
}

impl MidiOutput {
    /// `ZunResult MidiOutput::ReadFileData(u32 idx, const char *path)`
    pub fn ReadFileData(&mut self, idx: usize, path: &str) -> ZunResult {
        if idx >= MAX_MIDI_FILES {
            return ZunResult::ZunError;
        }
        if dev::supervisor(|s| s.cfg.music_mode) != dev::MusicMode::Midi as u8 {
            return ZunResult::ZunSuccess;
        }
        self.StopPlayback();
        self.ReleaseFileData(idx);
        let bytes = match crate::core::file_system::open_path(path, FALSE) {
            Some(bytes) => bytes,
            None => {
                dev::log_error(dev::TH_ERR_MIDI_FAILED_TO_READ_FILE, Some(path));
                return ZunResult::ZunError;
            }
        };
        self.midiFileData[idx] = alloc_byte_data(&bytes);
        if self.midiFileData[idx].is_null() {
            return ZunResult::ZunError;
        }
        ZunResult::ZunSuccess
    }

    /// `void MidiOutput::ReleaseFileData(u32 idx)`
    pub fn ReleaseFileData(&mut self, idx: usize) {
        if idx >= MAX_MIDI_FILES {
            return;
        }
        free_byte_data(self.midiFileData[idx]);
        self.midiFileData[idx] = ptr::null_mut();
    }

    /// `void MidiOutput::ClearTracks()`
    pub fn ClearTracks(&mut self) {
        if self.tracks.is_null() {
            self.numTracks = 0;
            return;
        }
        let num = self.numTracks.max(0) as usize;
        // SAFETY: `tracks` was allocated by `ParseFile` with `numTracks` slots.
        unsafe {
            for i in 0..num {
                free_byte_data((*self.tracks.add(i)).data);
            }
            // SAFETY: `tracks` came from `Box::into_raw` on a boxed slice of
            // exactly `numTracks` `MidiTrack` elements.
            let slice = ptr::slice_from_raw_parts_mut(self.tracks, num);
            drop(Box::from_raw(slice));
        }
        self.tracks = ptr::null_mut();
        self.numTracks = 0;
    }

    /// `ZunResult MidiOutput::ParseFile(i32 fileIdx)`
    pub fn ParseFile(&mut self, fileIdx: usize) -> ZunResult {
        self.ClearTracks();
        if fileIdx >= MAX_MIDI_FILES || self.midiFileData[fileIdx].is_null() {
            dev::debug(dev::TH_JP_ERR_MIDI_NOT_LOADED);
            return ZunResult::ZunError;
        }
        let file_ptr = self.midiFileData[fileIdx];
        // SAFETY: the allocation header immediately before `file_ptr` holds
        // the length written by `alloc_byte_data`.
        let file_size =
            unsafe { ptr::read(file_ptr.sub(std::mem::size_of::<usize>()).cast::<usize>()) };
        // SAFETY: `file_ptr` is live and `file_size` is its allocation length.
        let bytes = unsafe { std::slice::from_raw_parts(file_ptr, file_size) };

        // `sizeof(MidiHeader) == 8`; `size` is big-endian in an SMF.
        let hdrLength = match read_u32(bytes, 4) {
            Some(v) => conv_dword(v) as usize,
            None => return ZunResult::ZunError,
        };
        let infoAt = std::mem::size_of::<crate::core::MidiHeader>();
        let format = match read_u16(bytes, infoAt) {
            Some(v) => conv_word(v),
            None => return ZunResult::ZunError,
        };
        let numTracks = match read_u16(bytes, infoAt + 2) {
            Some(v) => conv_word(v) as usize,
            None => return ZunResult::ZunError,
        };
        let divisions = match read_u16(bytes, infoAt + 4) {
            Some(v) => conv_word(v),
            None => return ZunResult::ZunError,
        };
        let mut cursor = infoAt.saturating_add(hdrLength);

        let mut tracks: Vec<MidiTrack> = Vec::with_capacity(numTracks);
        for _ in 0..numTracks {
            tracks.push(MidiTrack {
                is_playing: FALSE,
                time: 0,
                length: 0,
                opcode: 0,
                padding: [0; 3],
                data: ptr::null_mut(),
                read_cursor: ptr::null_mut(),
                loop_point_cursor: ptr::null_mut(),
                loop_point_time: 0,
            });
        }
        for i in 0..numTracks {
            let trackLength = match read_u32(bytes, cursor + 4) {
                Some(v) => conv_dword(v),
                None => {
                    // Keep the partially built array from leaking.
                    drop(tracks);
                    return ZunResult::ZunError;
                }
            };
            cursor += std::mem::size_of::<crate::core::MidiTrackHeader>();
            let payload = match bytes.get(cursor..cursor + trackLength as usize) {
                Some(v) => v,
                None => {
                    drop(tracks);
                    return ZunResult::ZunError;
                }
            };
            let data = alloc_byte_data(payload);
            if data.is_null() {
                drop(tracks);
                return ZunResult::ZunError;
            }
            tracks[i].length = trackLength;
            tracks[i].data = data;
            tracks[i].is_playing = TRUE;
            cursor += trackLength as usize;
        }

        // A boxed slice keeps the exact element count for `ClearTracks`,
        // unlike a `Vec` whose capacity may exceed its length.
        let tracks = tracks.into_boxed_slice();
        self.tracks = Box::into_raw(tracks) as *mut MidiTrack;
        self.numTracks = numTracks as i32;
        self.format = format as u32;
        self.divisions = divisions as i32;
        self.tempo = 1_000_000;
        ZunResult::ZunSuccess
    }

    /// `ZunResult MidiOutput::LoadFile(const char *midiPath)`
    pub fn LoadFile(&mut self, midiPath: &str) -> ZunResult {
        let idx = MAX_MIDI_FILES - 1;
        if self.ReadFileData(idx, midiPath) != ZunResult::ZunSuccess {
            return ZunResult::ZunError;
        }
        self.ParseFile(idx);
        self.ReleaseFileData(idx);
        ZunResult::ZunSuccess
    }

    /// `void MidiOutput::PlayTracks()`
    pub fn PlayTracks(&mut self) {
        self.volumeMultiplier = 1.0;
        self.unk2dc = 0;
        self.isFadingOut = FALSE;
        self.msSinceLastTempoEvent = 0;
        self.msOfLastTempoEvent = 0;
        if self.tracks.is_null() {
            return;
        }
        let num = self.numTracks.max(0) as usize;
        // SAFETY: `tracks` owns `numTracks` entries, each with `length` bytes.
        unsafe {
            for i in 0..num {
                let track = &mut *self.tracks.add(i);
                track.read_cursor = track.data;
                track.loop_point_cursor = track.read_cursor;
                track.is_playing = TRUE;
                if let Some(delta) = read_delta(track) {
                    track.time = delta as i32;
                }
            }
        }
    }

    /// `ZunResult MidiOutput::Play()`
    pub fn Play(&mut self) -> ZunResult {
        if self.tracks.is_null() {
            return ZunResult::ZunError;
        }
        self.PlayTracks();
        self.midiOutDev.OpenDevice(dev::MIDI_MAPPER);
        self.base.StartTimer(1, None, 0);
        ZunResult::ZunSuccess
    }

    /// `ZunResult MidiOutput::LoadAndPlay(const char *midiPath)`
    pub fn LoadAndPlay(&mut self, midiPath: &str) -> ZunResult {
        self.StopPlayback();
        self.LoadFile(midiPath);
        self.Play()
    }

    /// `ZunResult MidiOutput::PlayFile(i32 idx)`
    pub fn PlayFile(&mut self, idx: usize) -> ZunResult {
        self.StopPlayback();
        self.ParseFile(idx);
        self.Play()
    }

    /// `ZunResult MidiOutput::StopPlayback()`
    pub fn StopPlayback(&mut self) -> ZunResult {
        if self.tracks.is_null() {
            return ZunResult::ZunError;
        }
        // The original reads `midiHeaders[midiHeadersCursor]` on every pass;
        // keep that loop (it just checks the same slot repeatedly).
        for _ in 0..MAX_MIDI_FILES {
            let cursor = self.midiHeadersCursor as usize;
            if cursor < MAX_MIDI_FILES && !self.midiHeaders[cursor].is_null() {
                let header = self.midiHeaders[cursor];
                self.UnprepareHeader(header);
            }
        }
        self.base.StopTimer();
        self.midiOutDev.Close();
        ZunResult::ZunSuccess
    }

    /// `ZunResult MidiOutput::UnprepareHeader(LPMIDIHDR pmh)`
    pub fn UnprepareHeader(&mut self, pmh: *mut dev::MIDIHDR) -> ZunResult {
        if pmh.is_null() {
            dev::debug("error :\n");
        }
        if self.midiOutDev.handle.is_null() {
            dev::debug("error :\n");
        }
        let mut found = None;
        for i in 0..MAX_MIDI_FILES {
            if self.midiHeaders[i] == pmh {
                found = Some(i);
                break;
            }
        }
        let slot = match found {
            Some(i) => i,
            None => return ZunResult::ZunError,
        };
        self.midiHeaders[slot] = ptr::null_mut();
        let res = dev::midi_out_unprepare_header(
            self.midiOutDev.handle,
            pmh,
            std::mem::size_of::<dev::MIDIHDR>() as UINT,
        );
        if res != dev::MMSYSERR_NOERROR {
            dev::debug("error :\n");
        }
        // SAFETY: the header was allocated by `ProcessMsg` with Box and its
        // `lpData` by `alloc_byte_data`.
        unsafe {
            free_byte_data((*pmh).lpData.cast::<u8>());
            drop(Box::from_raw(pmh));
        }
        ZunResult::ZunSuccess
    }

    /// `u32 MidiOutput::SetFadeOut(u32 ms)`
    pub fn SetFadeOut(&mut self, ms: u32) -> u32 {
        self.volumeMultiplier = 0.0;
        self.fadeOutDuration = ms as i32;
        self.fadeOutTimer = 0;
        self.unk2dc = 0;
        self.isFadingOut = TRUE;
        0
    }

    /// `void MidiOutput::OnTimerElapsed()`
    pub fn OnTimerElapsed(&mut self) {
        let mut tracksPlaying = FALSE;
        if self.tempo == 0 {
            // The original divides by `tempo` here; avoid a Rust panic on a
            // malformed/uninitialised file.
            return;
        }
        let mut now = self.msOfLastTempoEvent
            + self.msSinceLastTempoEvent * self.divisions as u64 * 1000 / self.tempo as u64;
        if self.isFadingOut != 0 {
            if self.fadeOutTimer < self.fadeOutDuration {
                if self.fadeOutDuration != 0 {
                    self.volumeMultiplier =
                        1.0 - self.fadeOutTimer as f32 / self.fadeOutDuration as f32;
                }
                if (self.volumeMultiplier * 128.0) as u32 != self.prevFadeOutVolume {
                    self.SetVolume(0);
                }
                self.prevFadeOutVolume = (self.volumeMultiplier * 128.0) as u32;
                self.fadeOutTimer += 1;
            } else {
                self.volumeMultiplier = 0.0;
                return;
            }
        }
        if self.tracks.is_null() {
            return;
        }
        let num = self.numTracks.max(0) as usize;
        // SAFETY: `tracks` owns `numTracks` entries with live data allocations.
        unsafe {
            for i in 0..num {
                let track = &mut *self.tracks.add(i);
                if track.is_playing != 0 {
                    tracksPlaying = TRUE;
                    while track.is_playing != 0 && (track.time as u64) <= now {
                        self.ProcessMsg(track);
                        if self.tempo == 0 {
                            break;
                        }
                        now = self.msOfLastTempoEvent
                            + self.msSinceLastTempoEvent * self.divisions as u64 * 1000
                                / self.tempo as u64;
                    }
                }
            }
        }
        self.msSinceLastTempoEvent += 1;
        if tracksPlaying == FALSE {
            self.PlayTracks();
        }
    }

    /// `void MidiOutput::ProcessMsg(MidiTrack *track)`
    pub fn ProcessMsg(&mut self, track: *mut MidiTrack) {
        let mut arg1: u8 = 0;
        let mut arg2: u8 = 0;

        // SAFETY: `track` points into `self.tracks`; see `OnTimerElapsed`.
        let mut opcode = unsafe { read_byte(track) }.unwrap_or(0);
        if opcode < MidiOpcode::NoteOff as u8 {
            opcode = unsafe { (*track).opcode };
        } else {
            // `read_byte` already advanced the cursor for status bytes.
        }
        let opcodeHigh = opcode & 0xf0;
        let opcodeLow = opcode & 0x0f;
        match opcodeHigh {
            0xf0 => {
                if opcode == MidiOpcode::SystemExclusive as u8 {
                    if self.midiHeadersCursor >= 0
                        && (self.midiHeadersCursor as usize) < MAX_MIDI_FILES
                    {
                        let cursor = self.midiHeadersCursor as usize;
                        if !self.midiHeaders[cursor].is_null() {
                            let header = self.midiHeaders[cursor];
                            self.UnprepareHeader(header);
                        }
                        // Safely allocate the MIDIHDR the original creates.
                        // TODO(port): C++ `new` aborts on OOM; Box::new does too.
                        let midiHdr = Box::into_raw(Box::new(dev::MIDIHDR::default()));
                        self.midiHeaders[cursor] = midiHdr;
                        let length = unsafe { read_delta(track) }.unwrap_or(0) as usize;
                        // SAFETY: `midiHdr` was allocated above.
                        unsafe {
                            *midiHdr = dev::MIDIHDR::default();
                            (*midiHdr).lpData =
                                alloc_byte_data(&vec![0u8; length + 1]).cast::<c_char>();
                            if (*midiHdr).lpData.is_null() {
                                drop(Box::from_raw(midiHdr));
                                self.midiHeaders[cursor] = ptr::null_mut();
                                return;
                            }
                            (*midiHdr).lpData.write(0xf0u8 as c_char);
                            (*midiHdr).dwFlags = 0;
                            (*midiHdr).dwBufferLength = (length + 1) as DWORD;
                            for i in 0..length {
                                let byte = read_byte(track).unwrap_or(0);
                                (*midiHdr).lpData.add(i + 1).write(byte as c_char);
                            }
                            if self.midiOutDev.SendLongMsg(midiHdr) != 0 {
                                free_byte_data((*midiHdr).lpData.cast::<u8>());
                                drop(Box::from_raw(midiHdr));
                                self.midiHeaders[cursor] = ptr::null_mut();
                            }
                        }
                        self.midiHeadersCursor += 1;
                        self.midiHeadersCursor %= MAX_MIDI_FILES as i32;
                    }
                } else if opcode == MidiOpcode::SystemReset as u8 {
                    // Meta-event: `0xff <type> <length> <data>`.
                    let code = unsafe { read_byte(track) }.unwrap_or(0);
                    let length = unsafe { read_delta(track) }.unwrap_or(0) as usize;
                    if code == MidiMetaEvent::EndOfTrack as u8 {
                        unsafe { (*track).is_playing = FALSE };
                        return;
                    }
                    if code == MidiMetaEvent::TempoChange as u8 {
                        if self.tempo != 0 {
                            self.msOfLastTempoEvent +=
                                self.msSinceLastTempoEvent * self.divisions as u64 * 1000
                                    / self.tempo as u64;
                        }
                        self.msSinceLastTempoEvent = 0;
                        self.tempo = 0;
                        for _ in 0..length {
                            let byte = unsafe { read_byte(track) }.unwrap_or(0) as i32;
                            self.tempo = self
                                .tempo
                                .wrapping_add(self.tempo.wrapping_shl(8).wrapping_add(byte));
                        }
                        // `i32 bpm = 60000000 / this->tempo;` — unused by ZUN.
                    } else {
                        // SAFETY: cursor stays in the track allocation.
                        unsafe {
                            for _ in 0..length {
                                let _ = read_byte(track);
                            }
                        }
                    }
                }
            }
            0x80 | 0x90 | 0xa0 | 0xb0 | 0xe0 => {
                arg1 = unsafe { read_byte(track) }.unwrap_or(0);
                arg2 = unsafe { read_byte(track) }.unwrap_or(0);
            }
            0xc0 | 0xd0 => {
                arg1 = unsafe { read_byte(track) }.unwrap_or(0);
                arg2 = 0;
            }
            _ => {}
        }

        match opcodeHigh {
            0x90 => {
                if arg2 != 0 {
                    arg1 = arg1.wrapping_add(self.transpose as u8);
                    let index = (arg1 >> 3) as usize;
                    if index < MIDI_CHANNEL_COUNT * 8 && (opcodeLow as usize) < MIDI_CHANNEL_COUNT {
                        self.channels[opcodeLow as usize].keysPressed[index] |= 1u8 << (arg1 & 7);
                    }
                    // `break` in the original.
                } else {
                    arg1 = arg1.wrapping_add(self.transpose as u8);
                    let index = (arg1 >> 3) as usize;
                    if index < MIDI_CHANNEL_COUNT * 8 && (opcodeLow as usize) < MIDI_CHANNEL_COUNT {
                        self.channels[opcodeLow as usize].keysPressed[index] &=
                            !(1u8 << (arg1 & 7));
                    }
                }
            }
            0x80 => {
                arg1 = arg1.wrapping_add(self.transpose as u8);
                let index = (arg1 >> 3) as usize;
                if index < MIDI_CHANNEL_COUNT * 8 && (opcodeLow as usize) < MIDI_CHANNEL_COUNT {
                    self.channels[opcodeLow as usize].keysPressed[index] &= !(1u8 << (arg1 & 7));
                }
            }
            0xc0 => {
                if (opcodeLow as usize) < MIDI_CHANNEL_COUNT {
                    self.channels[opcodeLow as usize].program = arg1;
                }
            }
            0xb0 => {
                if (opcodeLow as usize) >= MIDI_CHANNEL_COUNT {
                    // The remaining control changes do not need to be applied.
                } else {
                    match arg1 {
                        cc if cc == MidiCC::BankSelectMsb as u8 => {
                            self.channels[opcodeLow as usize].bankMSB = arg2;
                        }
                        cc if cc == MidiCC::Volume as u8 => {
                            self.channels[opcodeLow as usize].rawVolume = arg2;
                            let volume = (arg2 as f32 * self.volumeMultiplier) as i32;
                            let volume = volume.clamp(0, 127);
                            arg2 = volume as u8;
                            self.channels[opcodeLow as usize].mixedVolume = arg2;
                        }
                        cc if cc == MidiCC::ReverbDepth as u8 => {
                            self.channels[opcodeLow as usize].reverbDepth = arg2;
                        }
                        cc if cc == MidiCC::ChorusDepth as u8 => {
                            self.channels[opcodeLow as usize].chorusDepth = arg2;
                        }
                        cc if cc == MidiCC::Pan as u8 => {
                            self.channels[opcodeLow as usize].pan = arg2;
                        }
                        cc if cc == MidiCC::BreathControl as u8 => {
                            // Loop-start marker.
                            if !self.tracks.is_null() {
                                // SAFETY: `tracks` owns `numTracks` entries.
                                unsafe {
                                    let mut t = self.tracks;
                                    for _ in 0..self.numTracks.max(0) {
                                        (*t).loop_point_cursor = (*t).read_cursor;
                                        (*t).loop_point_time = (*t).time;
                                        t = t.add(1);
                                    }
                                }
                                self.loopTempo = self.tempo;
                                self.loopMsSinceLastTempoEvent = self.msSinceLastTempoEvent;
                                self.loopMsOfLastTempoEvent = self.msOfLastTempoEvent;
                            }
                        }
                        cc if cc == MidiCC::FootPedal as u8 => {
                            // Loop-end marker.
                            if !self.tracks.is_null() {
                                // SAFETY: `tracks` owns `numTracks` entries.
                                unsafe {
                                    let mut t = self.tracks;
                                    for _ in 0..self.numTracks.max(0) {
                                        (*t).read_cursor = (*t).loop_point_cursor;
                                        (*t).time = (*t).loop_point_time;
                                        t = t.add(1);
                                    }
                                }
                                self.tempo = self.loopTempo;
                                self.msSinceLastTempoEvent = self.loopMsSinceLastTempoEvent;
                                self.msOfLastTempoEvent = self.loopMsOfLastTempoEvent;
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }

        if opcode < MidiOpcode::SystemExclusive as u8 {
            self.midiOutDev.SendShortMsgBytes(opcode, arg1, arg2);
        }
        // SAFETY: `track` is live; `opcode` is the running status byte.
        unsafe { (*track).opcode = opcode };
        if let Some(delta) = unsafe { read_delta(track) } {
            // SAFETY: `track` is live.
            unsafe { (*track).time = (*track).time.wrapping_add(delta as i32) };
        }
    }

    /// `void MidiOutput::SetVolume(i32 volume)`
    pub fn SetVolume(&mut self, volume: i32) {
        if self.isVolumeLocked != 0 {
            return;
        }
        let arg1 = MidiCC::Volume as u8;
        for i in 0..MIDI_CHANNEL_COUNT {
            let midiStatus = (i as u8).wrapping_add(MidiOpcode::ControlChange as u8);
            let mut volumeClamped =
                (self.channels[i].rawVolume as f32 * self.volumeMultiplier) as i32 + volume;
            volumeClamped = volumeClamped.clamp(0, 127);
            let volumeByte = volumeClamped as u8;
            self.midiOutDev
                .SendShortMsgBytes(midiStatus, arg1, volumeByte);
        }
    }
}

// `static MidiOutput g_MidiOutput;` — the default timer callback needs to
// reach the live instance; C++ passes `this` through `dwUser` instead.
thread_local! {
    static G_MIDI_OUTPUT: RefCell<Option<*mut MidiOutput>> = const { RefCell::new(None) };
}

/// Registers the global `MidiOutput` used by the shimmed timer callback.
pub fn set_global_midi_output(output: *mut MidiOutput) {
    G_MIDI_OUTPUT.with(|cell| *cell.borrow_mut() = Some(output));
}

/// Applies `f` to the global `MidiOutput`, if one is registered.
pub fn with_midi_output<R>(f: impl FnOnce(&mut MidiOutput) -> R) -> Option<R> {
    G_MIDI_OUTPUT.with(|cell| {
        let ptr = (*cell.borrow())?;
        // SAFETY: registration is done by the owner of `MidiOutput`; the
        // shimmed timer never fires while a mutable borrow is active.
        Some(f(unsafe { &mut *ptr }))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_invariants() {
        assert_eq!(std::mem::size_of::<MidiChannel>(), 23);
        // Both structs contain a pointer; their 32-bit sizes are in the
        // module-level `size_of` assertions above.
        if cfg!(target_pointer_width = "32") {
            assert_eq!(std::mem::size_of::<MidiTimer>(), 0x10);
            assert_eq!(std::mem::size_of::<MidiDevice>(), 0x8);
        } else {
            assert_eq!(std::mem::size_of::<MidiTimer>(), 24);
            assert_eq!(std::mem::size_of::<MidiDevice>(), 16);
        }
        // `MidiTrack` is 0x20 bytes on the original 32-bit build and 0x30 on
        // 64-bit hosts (three pointers instead of three u32s).
        if cfg!(target_pointer_width = "32") {
            assert_eq!(std::mem::size_of::<MidiTrack>(), 0x20);
        } else {
            assert_eq!(std::mem::size_of::<MidiTrack>(), 0x30);
        }
        assert_eq!(MidiOpcode::NoteOn as u8, 0x90);
        assert_eq!(MidiCC::Volume as u8, 7);
    }

    #[test]
    fn byte_swap_helpers() {
        assert_eq!(conv_word(0x1234), 0x3412);
        assert_eq!(conv_dword(0x1234_5678), 0x7856_3412);
    }

    #[test]
    fn delta_time_decodes_variable_length_quantities() {
        let data = [0x00, 0x7f, 0x81, 0x00, 0xff, 0xff, 0x7f];
        let mut cursor = 0;
        assert_eq!(get_delta_time(&data, &mut cursor), Some(0));
        assert_eq!(cursor, 1);
        assert_eq!(get_delta_time(&data, &mut cursor), Some(0x7f));
        assert_eq!(cursor, 2);
        assert_eq!(get_delta_time(&data, &mut cursor), Some(128));
        assert_eq!(cursor, 4);
        assert_eq!(get_delta_time(&data, &mut cursor), Some(0x001f_ffff));
        assert_eq!(cursor, 7);
        assert_eq!(get_delta_time(&data, &mut cursor), None);
    }

    #[test]
    fn midi_channel_defaults_and_capacity() {
        let channel = MidiChannel::default();
        assert_eq!(channel.keysPressed.len(), 16);
        assert!(channel.keysPressed.iter().all(|&v| v == 0));
        assert_eq!(channel.rawVolume, 0);
    }

    #[test]
    fn midi_output_default_matches_constructor() {
        let output = MidiOutput::default();
        assert!(output.tracks.is_null());
        assert_eq!(output.numTracks, 0);
        assert_eq!(output.transpose, 0);
        assert!(output.volumeMultiplier == 0.0);
        assert_eq!(output.isFadingOut, FALSE);
        assert_eq!(output.midiHeadersCursor, 0);
        assert!(output.midiHeaders.iter().all(|p| p.is_null()));
        assert!(output.midiFileData.iter().all(|p| p.is_null()));
    }

    #[test]
    fn set_fade_out_sets_all_state_fields() {
        let mut output = MidiOutput::default();
        output.prevFadeOutVolume = 90;
        assert_eq!(output.SetFadeOut(1000), 0);
        assert!(output.volumeMultiplier == 0.0);
        assert_eq!(output.fadeOutDuration, 1000);
        assert_eq!(output.fadeOutTimer, 0);
        assert_eq!(output.prevFadeOutVolume, 90);
        assert_eq!(output.isFadingOut, TRUE);
    }

    #[test]
    fn parse_file_reads_header_and_tracks() {
        // One track containing: delta 0, note-on, delta 0, note-off, EOT.
        let track: [u8; 9] = [0x00, 0x90, 40, 100, 0x00, 0x80, 40, 0, 0xff];
        let mut smf = Vec::new();
        smf.extend_from_slice(b"MThd");
        smf.extend_from_slice(&6u32.to_be_bytes());
        smf.extend_from_slice(&0u16.to_be_bytes());
        smf.extend_from_slice(&1u16.to_be_bytes());
        smf.extend_from_slice(&480u16.to_be_bytes());
        smf.extend_from_slice(b"MTrk");
        smf.extend_from_slice(&(track.len() as u32).to_be_bytes());
        smf.extend_from_slice(&track);

        let mut output = MidiOutput::default();
        let data = alloc_byte_data(&smf);
        output.midiFileData[0] = data;
        assert_eq!(output.ParseFile(0), ZunResult::ZunSuccess);
        assert_eq!(output.numTracks, 1);
        assert_eq!(output.divisions, 480);
        assert_eq!(output.tempo, 1_000_000);
        // SAFETY: `ParseFile` allocated one live track.
        unsafe {
            assert_eq!((*output.tracks).length, track.len() as u32);
            assert_eq!((*output.tracks).is_playing, TRUE);
        }
        output.ClearTracks();
        assert!(output.tracks.is_null());
        assert_eq!(output.numTracks, 0);
        free_byte_data(data);
    }
}
