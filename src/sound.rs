//! Translation of `SoundPlayer.{hpp,cpp}`, `MidiOutput.{hpp,cpp}` and
//! `TextHelper.{hpp,cpp}` from the th06 1.02h decompilation.
//!
//! The DirectSound/WinMM/GDI/D3D device calls are implemented by the
//! pure-Rust backends in [`shims`] and `crate::dsutil::output`; the WAV parsing,
//! sound-effect queue, MIDI playback and text pixel-buffer logic are ported
//! faithfully.

pub mod midi_output {
#![allow(non_snake_case)]
//! `MidiOutput.hpp` / `MidiOutput.cpp` — Standard MIDI File playback.
//!
//! The WinMM device and timer calls are inert shims from [`super::shims`];
//! the file parser, delta-time decoder, running status, channel state,
//! loop-point markers, tempo/fade handling and short-message packing are
//! ported verbatim.

use std::cell::RefCell;
use std::ffi::{c_char, c_void};
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::common::{BOOL, DWORD, FALSE, TRUE, WORD};
use crate::core::{MidiCC, MidiMetaEvent, MidiOpcode, ZunResult};

use super::shims as dev;

pub const MAX_MIDI_FILES: usize = 32;
pub const MIDI_CHANNEL_COUNT: usize = 16;

/// `struct MidiTimer` (0x10 bytes on the original 32-bit build). The first
/// field stands in for the C++ vtable pointer so field offsets match.
#[repr(C)]
#[derive(Clone, Debug)]
pub struct MidiTimer {
    /// TODO(port): real C++ vtable for the virtual `OnTimerElapsed`.
    pub vtable: *mut c_void,
    pub timerId: u32,
    pub timeCaps: dev::TIMECAPS,
}

static NEXT_MIDI_TIMER_TOKEN: AtomicUsize = AtomicUsize::new(1);

impl Default for MidiTimer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<MidiTimer>() == 0x10);

impl MidiTimer {
    /// `MidiTimer::MidiTimer()`
    #[must_use]
    pub fn new() -> Self {
        let token = NEXT_MIDI_TIMER_TOKEN.fetch_add(1, Ordering::Relaxed);
        let mut this = Self {
            vtable: token as *mut c_void,
            timerId: 0,
            timeCaps: dev::TIMECAPS::default(),
        };
        let _ = dev::time_get_dev_caps(
            &mut this.timeCaps,
            std::mem::size_of::<dev::TIMECAPS>() as u32,
        );
        this.timerId = 0;
        this
    }

    fn ensure_token(&mut self) -> usize {
        if self.vtable.is_null() {
            let token = NEXT_MIDI_TIMER_TOKEN.fetch_add(1, Ordering::Relaxed);
            self.vtable = token as *mut c_void;
        }
        self.vtable as usize
    }

    #[must_use]
    pub fn timer_token(&self) -> usize {
        self.vtable as usize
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
            None => {
                let token = self.ensure_token();
                dev::time_set_event(
                    delay,
                    self.timeCaps.wPeriodMin,
                    Some(midi_timer_default_timer_callback),
                    token as dev::DWORD_PTR,
                    dev::TIME_PERIODIC,
                )
            }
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

impl Drop for MidiTimer {
    fn drop(&mut self) {
        self.drop_timer();
    }
}

/// `void CALLBACK MidiTimer_DefaultTimerCallback(...)`
pub extern "C" fn midi_timer_default_timer_callback(
    _uTimerID: UINT,
    _uMsg: UINT,
    dwUser: dev::DWORD_PTR,
    _dw1: dev::DWORD_PTR,
    _dw2: dev::DWORD_PTR,
) {
    // C++ passes `this` (a `MidiTimer *`) as `dwUser`. Safe Rust cannot
    // reconstruct a mutable reference from that pointer, so the timer token
    // identifies the registered global `MidiOutput` instead of blindly
    // firing whichever instance happens to be current.
    with_midi_output(|output| {
        if output.base.timer_token() == dwUser {
            output.OnTimerElapsed();
        }
    });
}

use crate::common::UINT;

/// `class MidiDevice` (0x8 bytes on the original 32-bit build).
#[repr(C)]
#[derive(Clone, Debug, Default)]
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
        let source_len = caps
            .szPname
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(caps.szPname.len());
        let count = source_len.min(name.len().saturating_sub(1));
        for (dst, &src) in name[..count].iter_mut().zip(&caps.szPname[..count]) {
            *dst = src as u8;
        }
        if let Some(slot) = name.get_mut(count) {
            *slot = 0;
        }
    }
}

impl Drop for MidiDevice {
    fn drop(&mut self) {
        self.drop_device();
    }
}

/// `struct MidiChannel` (0x17 bytes on the original build).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
#[derive(Default)]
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

/// Safe Rust representation of a parsed SMF track and its playback cursor.
#[derive(Clone, Debug, Default)]
pub struct MidiTrackState {
    pub is_playing: BOOL,
    pub time: i32,
    pub opcode: u8,
    pub data: Vec<u8>,
    pub read_cursor: usize,
    pub loop_point_cursor: usize,
    pub loop_point_time: i32,
}

impl MidiTrackState {
    fn read_byte(&mut self) -> Option<u8> {
        let byte = *self.data.get(self.read_cursor)?;
        self.read_cursor += 1;
        Some(byte)
    }

    fn read_delta(&mut self) -> Option<DWORD> {
        get_delta_time(&self.data, &mut self.read_cursor)
    }
}

/// Safe Rust owner for a prepared `MIDIHDR` and its SysEx payload buffer.
#[derive(Clone, Debug, Default)]
pub struct MidiHeaderSlot {
    pub header: dev::MIDIHDR,
    pub data: Vec<u8>,
}

/// `class MidiOutput : MidiTimer`
pub struct MidiOutput {
    pub base: MidiTimer,
    pub midiHeaders: [Option<MidiHeaderSlot>; MAX_MIDI_FILES],
    pub midiHeadersCursor: i32,
    pub midiFileData: [Option<Vec<u8>>; MAX_MIDI_FILES],
    pub numTracks: i32,
    pub format: u32,
    pub divisions: i32,
    pub tempo: i32,
    /// `alignment_padding(0x4)` before the two `u64` timestamps.
    pub padding_124: u32,
    pub msSinceLastTempoEvent: u64,
    pub msOfLastTempoEvent: u64,
    pub tracks: Vec<MidiTrackState>,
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

impl Default for MidiOutput {
    /// `MidiOutput::MidiOutput()`
    fn default() -> Self {
        Self {
            base: MidiTimer::new(),
            midiHeaders: [const { None }; MAX_MIDI_FILES],
            midiHeadersCursor: 0,
            midiFileData: [const { None }; MAX_MIDI_FILES],
            numTracks: 0,
            format: 0,
            divisions: 0,
            tempo: 0,
            padding_124: 0,
            msSinceLastTempoEvent: 0,
            msOfLastTempoEvent: 0,
            tracks: Vec::new(),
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

fn read_u16(data: &[u8], at: usize) -> Option<WORD> {
    let raw = data.get(at..at + 2)?;
    Some(u16::from_le_bytes([raw[0], raw[1]]))
}
fn read_u32(data: &[u8], at: usize) -> Option<DWORD> {
    let raw = data.get(at..at + 4)?;
    Some(DWORD::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]))
}

impl MidiOutput {
    /// `ZunResult MidiOutput::ReadFileData(u32 idx, const char *path)`
    pub fn ReadFileData(&mut self, idx: usize, path: &str) -> ZunResult {
        if dev::supervisor(|s| s.cfg.music_mode) != dev::MusicMode::Midi as u8 {
            return ZunResult::ZunSuccess;
        }
        if idx >= MAX_MIDI_FILES {
            return ZunResult::ZunError;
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
        self.midiFileData[idx] = Some(bytes);
        ZunResult::ZunSuccess
    }

    /// `void MidiOutput::ReleaseFileData(u32 idx)`
    pub fn ReleaseFileData(&mut self, idx: usize) {
        if idx >= MAX_MIDI_FILES {
            return;
        }
        self.midiFileData[idx] = None;
    }

    /// `void MidiOutput::ClearTracks()`
    pub fn ClearTracks(&mut self) {
        self.tracks.clear();
        self.numTracks = 0;
    }

    /// `ZunResult MidiOutput::ParseFile(i32 fileIdx)`
    pub fn ParseFile(&mut self, fileIdx: usize) -> ZunResult {
        self.ClearTracks();
        let bytes = match self.midiFileData.get(fileIdx).and_then(|d| d.as_deref()) {
            Some(bytes) => bytes,
            None => {
                dev::debug(dev::TH_JP_ERR_MIDI_NOT_LOADED);
                return ZunResult::ZunError;
            }
        };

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

        let mut tracks = Vec::with_capacity(numTracks);
        for _ in 0..numTracks {
            let trackLength = match read_u32(bytes, cursor + 4) {
                Some(v) => conv_dword(v) as usize,
                None => return ZunResult::ZunError,
            };
            cursor += std::mem::size_of::<crate::core::MidiTrackHeader>();
            let payload = match bytes.get(cursor..cursor + trackLength) {
                Some(v) => v.to_vec(),
                None => return ZunResult::ZunError,
            };
            tracks.push(MidiTrackState {
                is_playing: TRUE,
                time: 0,
                opcode: 0,
                data: payload,
                read_cursor: 0,
                loop_point_cursor: 0,
                loop_point_time: 0,
            });
            cursor += trackLength;
        }

        self.tracks = tracks;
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

    fn active_track_count(&self) -> usize {
        (self.numTracks.max(0) as usize).min(self.tracks.len())
    }

    /// `void MidiOutput::PlayTracks()`
    pub fn PlayTracks(&mut self) {
        self.volumeMultiplier = 1.0;
        self.unk2dc = 0;
        self.isFadingOut = FALSE;
        self.msSinceLastTempoEvent = 0;
        self.msOfLastTempoEvent = 0;
        let count = self.active_track_count();
        for track in self.tracks.iter_mut().take(count) {
            track.read_cursor = 0;
            track.loop_point_cursor = 0;
            track.is_playing = TRUE;
            if let Some(delta) = track.read_delta() {
                track.time = delta as i32;
            }
        }
    }

    /// `ZunResult MidiOutput::Play()`
    pub fn Play(&mut self) -> ZunResult {
        if self.tracks.is_empty() {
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
        if self.tracks.is_empty() {
            return ZunResult::ZunError;
        }
        // The original reads `midiHeaders[midiHeadersCursor]` on every pass;
        // keep that loop (it just checks the same slot repeatedly).
        for _ in 0..MAX_MIDI_FILES {
            let cursor = self.midiHeadersCursor as usize;
            if cursor < MAX_MIDI_FILES && self.midiHeaders[cursor].is_some() {
                self.UnprepareHeader(cursor);
            }
        }
        self.base.StopTimer();
        self.midiOutDev.Close();
        ZunResult::ZunSuccess
    }

    /// `ZunResult MidiOutput::UnprepareHeader(slot)`
    pub fn UnprepareHeader(&mut self, slot: usize) -> ZunResult {
        if slot >= MAX_MIDI_FILES {
            return ZunResult::ZunError;
        }
        let mut entry = match self.midiHeaders[slot].take() {
            Some(entry) => entry,
            None => {
                dev::debug("error :\n");
                return ZunResult::ZunError;
            }
        };
        if self.midiOutDev.handle.is_null() {
            dev::debug("error :\n");
        }
        let res = dev::midi_out_unprepare_header(
            self.midiOutDev.handle,
            &mut entry.header,
            std::mem::size_of::<dev::MIDIHDR>() as UINT,
        );
        if res != dev::MMSYSERR_NOERROR {
            dev::debug("error :\n");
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
        // C++ divides by `tempo` unconditionally (including 0); guard the
        // malformed-file case while still running the fade/playback tail.
        let mut now = if self.tempo == 0 {
            self.msOfLastTempoEvent
        } else {
            self.msOfLastTempoEvent
                + self.msSinceLastTempoEvent * self.divisions as u64 * 1000 / self.tempo as u64
        };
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
        let track_count = self.active_track_count();
        for i in 0..track_count {
            if self.tracks[i].is_playing != 0 {
                tracksPlaying = TRUE;
                while self.tracks[i].is_playing != 0 && self.tracks[i].time <= now as i32 {
                    self.ProcessMsg(i);
                    if self.tempo == 0 {
                        break;
                    }
                    now = self.msOfLastTempoEvent
                        + self.msSinceLastTempoEvent * self.divisions as u64 * 1000
                            / self.tempo as u64;
                }
            }
        }
        self.msSinceLastTempoEvent += 1;
        if tracksPlaying == FALSE {
            self.PlayTracks();
        }
    }

    /// `void MidiOutput::ProcessMsg(MidiTrack *track)`
    pub fn ProcessMsg(&mut self, track_idx: usize) {
        let mut arg1: u8 = 0;
        let mut arg2: u8 = 0;

        // Running status: a data byte (< 0x80) reuses the previous opcode and
        // stays in the stream for the argument decoder below. Only an explicit
        // status byte is consumed here.
        let first = self.tracks[track_idx]
            .data
            .get(self.tracks[track_idx].read_cursor)
            .copied()
            .unwrap_or(0);
        let opcode = if first < MidiOpcode::NoteOff as u8 {
            self.tracks[track_idx].opcode
        } else {
            self.tracks[track_idx].read_cursor += 1;
            first
        };
        let opcodeHigh = opcode & 0xf0;
        let opcodeLow = opcode & 0x0f;
        match opcodeHigh {
            0xf0 => {
                if opcode == MidiOpcode::SystemExclusive as u8 {
                    if self.midiHeadersCursor >= 0
                        && (self.midiHeadersCursor as usize) < MAX_MIDI_FILES
                    {
                        let cursor = self.midiHeadersCursor as usize;
                        if self.midiHeaders[cursor].is_some() {
                            self.UnprepareHeader(cursor);
                        }
                        let length = self.tracks[track_idx].read_delta().unwrap_or(0) as usize;
                        let mut data = Vec::with_capacity(length + 1);
                        data.push(0xf0u8);
                        for _ in 0..length {
                            data.push(self.tracks[track_idx].read_byte().unwrap_or(0));
                        }
                        let mut header = dev::MIDIHDR {
                            lpData: data.as_mut_ptr().cast::<c_char>(),
                            dwBufferLength: (length + 1) as DWORD,
                            dwFlags: 0,
                            ..dev::MIDIHDR::default()
                        };
                        if self.midiOutDev.SendLongMsg(&mut header) == 0 {
                            self.midiHeaders[cursor] = Some(MidiHeaderSlot { header, data });
                        }
                        self.midiHeadersCursor += 1;
                        self.midiHeadersCursor %= MAX_MIDI_FILES as i32;
                    }
                } else if opcode == MidiOpcode::SystemReset as u8 {
                    // Meta-event: `0xff <type> <length> <data>`.
                    let code = self.tracks[track_idx].read_byte().unwrap_or(0);
                    let length = self.tracks[track_idx].read_delta().unwrap_or(0) as usize;
                    if code == MidiMetaEvent::EndOfTrack as u8 {
                        self.tracks[track_idx].is_playing = FALSE;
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
                            let byte = self.tracks[track_idx].read_byte().unwrap_or(0) as i32;
                            self.tempo = self
                                .tempo
                                .wrapping_add(self.tempo.wrapping_shl(8).wrapping_add(byte));
                        }
                        // `i32 bpm = 60000000 / this->tempo;` — unused by ZUN.
                    } else {
                        for _ in 0..length {
                            let _ = self.tracks[track_idx].read_byte();
                        }
                    }
                }
            }
            0x80 | 0x90 | 0xa0 | 0xb0 | 0xe0 => {
                arg1 = self.tracks[track_idx].read_byte().unwrap_or(0);
                arg2 = self.tracks[track_idx].read_byte().unwrap_or(0);
            }
            0xc0 | 0xd0 => {
                arg1 = self.tracks[track_idx].read_byte().unwrap_or(0);
                arg2 = 0;
            }
            _ => {}
        }

        match opcodeHigh {
            0x90 => {
                if arg2 != 0 {
                    arg1 = arg1.wrapping_add(self.transpose as u8);
                    let index = (arg1 >> 3) as usize;
                    if index < 16 && (opcodeLow as usize) < MIDI_CHANNEL_COUNT {
                        self.channels[opcodeLow as usize].keysPressed[index] |= 1u8 << (arg1 & 7);
                    }
                    // `break` in the original.
                } else {
                    arg1 = arg1.wrapping_add(self.transpose as u8);
                    let index = (arg1 >> 3) as usize;
                    if index < 16 && (opcodeLow as usize) < MIDI_CHANNEL_COUNT {
                        self.channels[opcodeLow as usize].keysPressed[index] &=
                            !(1u8 << (arg1 & 7));
                    }
                }
            }
            0x80 => {
                arg1 = arg1.wrapping_add(self.transpose as u8);
                let index = (arg1 >> 3) as usize;
                if index < 16 && (opcodeLow as usize) < MIDI_CHANNEL_COUNT {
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
                            let count = (self.numTracks.max(0) as usize)
                                .min(self.tracks.len());
                            for t in self.tracks.iter_mut().take(count) {
                                t.loop_point_cursor = t.read_cursor;
                                t.loop_point_time = t.time;
                            }
                            self.loopTempo = self.tempo;
                            self.loopMsSinceLastTempoEvent = self.msSinceLastTempoEvent;
                            self.loopMsOfLastTempoEvent = self.msOfLastTempoEvent;
                        }
                        cc if cc == MidiCC::FootPedal as u8 => {
                            // Loop-end marker.
                            let count = (self.numTracks.max(0) as usize)
                                .min(self.tracks.len());
                            for t in self.tracks.iter_mut().take(count) {
                                t.read_cursor = t.loop_point_cursor;
                                t.time = t.loop_point_time;
                            }
                            self.tempo = self.loopTempo;
                            self.msSinceLastTempoEvent = self.loopMsSinceLastTempoEvent;
                            self.msOfLastTempoEvent = self.loopMsOfLastTempoEvent;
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
        self.tracks[track_idx].opcode = opcode;
        if let Some(delta) = self.tracks[track_idx].read_delta() {
            self.tracks[track_idx].time = self.tracks[track_idx].time.wrapping_add(delta as i32);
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

impl Drop for MidiOutput {
    fn drop(&mut self) {
        self.StopPlayback();
        self.ClearTracks();
        for index in 0..MAX_MIDI_FILES {
            self.ReleaseFileData(index);
        }
    }
}

// `static MidiOutput g_MidiOutput;` — the default timer callback needs to
// reach the live instance; C++ passes `this` through `dwUser` instead.
thread_local! {
    static G_MIDI_OUTPUT: RefCell<Option<MidiOutput>> = const { RefCell::new(None) };
}

/// Applies `f` to the global `MidiOutput`, if one is registered.
pub fn with_midi_output<R>(f: impl FnOnce(&mut MidiOutput) -> R) -> Option<R> {
    G_MIDI_OUTPUT.with(|cell| cell.borrow_mut().as_mut().map(f))
}

/// Applies `f` to the global `MidiOutput`, lazily constructing it on first use.
pub fn with_midi_output_or_init<R>(f: impl FnOnce(&mut MidiOutput) -> R) -> R {
    G_MIDI_OUTPUT.with(|cell| {
        let mut slot = cell.borrow_mut();
        let midi = slot.get_or_insert_with(MidiOutput::default);
        f(midi)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_invariants() {
        use crate::core::MidiTrack;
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
        assert!(output.tracks.is_empty());
        assert_eq!(output.numTracks, 0);
        assert_eq!(output.transpose, 0);
        assert!(output.volumeMultiplier == 0.0);
        assert_eq!(output.isFadingOut, FALSE);
        assert_eq!(output.midiHeadersCursor, 0);
        assert!(output.midiHeaders.iter().all(|p| p.is_none()));
        assert!(output.midiFileData.iter().all(|p| p.is_none()));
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
    fn midi_timer_allocates_and_stops_periodic_timer() {
        let mut timer = MidiTimer::new();
        let id = timer.StartTimer(1, None, 0);
        assert_ne!(id, 0);
        assert_eq!(timer.timerId, id);
        assert_eq!(timer.StopTimer(), 1);
        assert_eq!(timer.timerId, 0);
    }

    #[test]
    fn end_to_end_playback_pumps_timer_and_sends_note_on() {
        // One track, division 1, tempo 1,000,000: note on at 0, note off at 10,
        // then end of track.
        let track: [u8; 16] = [
            0x00, 0x90, 0x45, 0x7f, // delta 0, note on A4 velocity 127
            0x0a, 0x80, 0x45, 0x00, // delta 10, note off
            0x00, 0xff, 0x2f, 0x00, // delta 0, end of track
            0x00, 0x00, 0x00, 0x00,
        ];
        let mut smf = Vec::new();
        smf.extend_from_slice(b"MThd");
        smf.extend_from_slice(&6u32.to_be_bytes());
        smf.extend_from_slice(&0u16.to_be_bytes());
        smf.extend_from_slice(&1u16.to_be_bytes());
        smf.extend_from_slice(&1u16.to_be_bytes());
        smf.extend_from_slice(b"MTrk");
        smf.extend_from_slice(&(track.len() as u32).to_be_bytes());
        smf.extend_from_slice(&track);

        dev::reset_device_instrumentation();
        let played = with_midi_output_or_init(|output| {
            output.midiFileData[0] = Some(smf);
            assert_eq!(output.ParseFile(0), ZunResult::ZunSuccess);
            output.Play()
        });
        assert_eq!(played, ZunResult::ZunSuccess);
        std::thread::sleep(std::time::Duration::from_millis(5));
        dev::pump_timers();
        assert_eq!(dev::last_short_msg(), 0x007f_4590);

        let stopped = with_midi_output(|output| output.StopPlayback());
        assert_eq!(stopped, Some(ZunResult::ZunSuccess));

        let device = MidiDevice::new();
        let mut name = [0u8; 32];
        device.GetDeviceName(0, &mut name);
        assert!(name.starts_with(b"OxiSynth MIDI"));
    }

    #[test]
    fn midi_device_opens_a_handle_and_submits_messages() {
        dev::reset_device_instrumentation();
        let mut device = MidiDevice::new();
        assert_eq!(device.OpenDevice(dev::MIDI_MAPPER), FALSE);
        assert!(!device.handle.is_null());
        assert_eq!(device.SendShortMsgBytes(0x90, 40, 100), FALSE);
        assert_eq!(dev::last_short_msg(), 0x0064_2890);
        assert_eq!(device.Close(), ZunResult::ZunSuccess);
        assert!(device.handle.is_null());
    }

    #[test]
    fn on_timer_elapsed_without_tracks_restarts_playback_timing() {
        let mut output = MidiOutput::default();
        output.tempo = 500_000;
        output.numTracks = 0;
        output.volumeMultiplier = 0.0;
        output.isFadingOut = FALSE;
        output.msSinceLastTempoEvent = 5;
        output.OnTimerElapsed();
        assert!(output.volumeMultiplier == 1.0);
        assert_eq!(output.isFadingOut, FALSE);
        assert_eq!(output.msSinceLastTempoEvent, 0);
        assert_eq!(output.unk2dc, 0);

        let mut output = MidiOutput::default();
        output.tempo = 0;
        output.isFadingOut = TRUE;
        output.fadeOutDuration = 10;
        output.fadeOutTimer = 0;
        output.OnTimerElapsed();
        assert_eq!(output.fadeOutTimer, 1);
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
        output.midiFileData[0] = Some(smf);
        assert_eq!(output.ParseFile(0), ZunResult::ZunSuccess);
        assert_eq!(output.numTracks, 1);
        assert_eq!(output.divisions, 480);
        assert_eq!(output.tempo, 1_000_000);
        assert_eq!(output.tracks[0].data.len(), track.len());
        assert_eq!(output.tracks[0].is_playing, TRUE);
        output.ClearTracks();
        assert!(output.tracks.is_empty());
        assert_eq!(output.numTracks, 0);
    }
}

}
pub mod shims {
#![allow(
    non_snake_case,
    non_upper_case_globals,
    non_camel_case_types,
    dead_code
)]
//! Pure-Rust device backends used by the three `src/sound.rs` ports.
//!
//! The original files talk to WinMM, GDI, Win32 timers and DirectX 8. Here the
//! MIDI output feeds the software synthesizer in `crate::dsutil::output`, the
//! multimedia timers are pumped by the frame loop, and the GDI text calls
//! rasterize glyphs into DIB sections. Win32 timer/event/message helpers keep
//! the original call signatures and call order.

use std::cell::RefCell;
use std::ffi::{c_char, c_void, CStr};
use std::ptr;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use ab_glyph::{Font, FontRef, GlyphId, PxScale, ScaleFont};

use crate::spriteengine::shims::{fallback_glyph_5x7, load_system_fonts};
use crate::common::{BOOL, D3DCOLOR, DWORD, HRESULT, LPARAM, LPCTSTR, MSG, S_OK, UINT, WPARAM};
pub use crate::common::{FALSE, HDC, HWND, TRUE};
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

/// Opens the software MIDI sink: a non-null sentinel handle keeps the
/// original null-handle checks in `MidiDevice` on the success path.
#[must_use]
pub fn midi_out_open(
    ph_midi_out: &mut HMIDIOUT,
    _u_device_id: u32,
    _dw_callback: DWORD_PTR,
    _dw_instance: DWORD_PTR,
    _dw_flags: DWORD,
) -> UINT {
    crate::dsutil::output::init_mixer();
    *ph_midi_out = std::ptr::dangling_mut::<c_void>();
    MMSYSERR_NOERROR
}

/// Closes the software MIDI sink and releases any sounding voices.
#[must_use]
pub fn midi_out_close(_hmo: HMIDIOUT) -> UINT {
    crate::dsutil::output::midi_reset_notes();
    MMSYSERR_NOERROR
}
#[must_use]
pub fn midi_out_reset(_hmo: HMIDIOUT) -> UINT {
    crate::dsutil::output::midi_reset_notes();
    MMSYSERR_NOERROR
}

/// Records the packed message and feeds the pure-Rust MIDI synthesizer.
#[must_use]
pub fn midi_out_short_msg(_hmo: HMIDIOUT, dw_msg: DWORD) -> UINT {
    LAST_SHORT_MSG.store(dw_msg, Ordering::Relaxed);
    crate::dsutil::output::midi_short_message(dw_msg);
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

/// Reports the pure-Rust synthesizer backend as the MIDI output device.
#[must_use]
pub fn midi_out_get_dev_caps(_u_device_id: u32, caps: &mut MIDIOUTCAPS, _cb_caps: UINT) -> UINT {
    *caps = MIDIOUTCAPS::default();
    let name = b"OxiSynth MIDI";
    for (dst, &src) in caps.szPname.iter_mut().zip(name.iter()) {
        *dst = src as c_char;
    }
    MMSYSERR_NOERROR
}

// Multimedia timer shims.
#[must_use]
pub fn time_get_dev_caps(caps: &mut TIMECAPS, _cb_caps: UINT) -> UINT {
    caps.wPeriodMin = 1;
    caps.wPeriodMax = 1000;
    MMSYSERR_NOERROR
}
pub fn time_begin_period(_u_period: UINT) -> UINT {
    MMSYSERR_NOERROR
}
pub fn time_end_period(_u_period: UINT) -> UINT {
    MMSYSERR_NOERROR
}

#[derive(Clone, Copy, Debug)]
struct TimerEntry {
    id: UINT,
    delay_ms: u64,
    callback: extern "C" fn(UINT, UINT, DWORD_PTR, DWORD_PTR, DWORD_PTR),
    user: DWORD_PTR,
    last_tick: Instant,
}

static NEXT_TIMER_ID: AtomicU32 = AtomicU32::new(1);

fn timer_registry() -> &'static Mutex<Vec<TimerEntry>> {
    static TIMERS: OnceLock<Mutex<Vec<TimerEntry>>> = OnceLock::new();
    TIMERS.get_or_init(|| Mutex::new(Vec::new()))
}

/// Registers a periodic callback. The game's main loop drains elapsed ticks
/// through [`pump_timers`], keeping callbacks on the same thread as the
/// thread-local `MidiOutput` state.
#[must_use]
pub fn time_set_event(
    delay: UINT,
    _resolution: UINT,
    callback: LPTIMECALLBACK,
    user: DWORD_PTR,
    _flags: UINT,
) -> UINT {
    let Some(callback) = callback else {
        return 0;
    };
    let id = NEXT_TIMER_ID.fetch_add(1, Ordering::Relaxed).max(1);
    let Ok(mut timers) = timer_registry().lock() else {
        return 0;
    };
    timers.push(TimerEntry {
        id,
        delay_ms: u64::from(delay.max(1)),
        callback,
        user,
        last_tick: Instant::now(),
    });
    id
}

pub fn time_kill_event(timer_id: UINT) -> UINT {
    if timer_id == 0 {
        return MMSYSERR_NOERROR;
    }
    if let Ok(mut timers) = timer_registry().lock() {
        timers.retain(|timer| timer.id != timer_id);
    }
    MMSYSERR_NOERROR
}

/// Fires all periodic timer callbacks for the ticks elapsed since the last
/// pump. Called from the frame loop so callbacks run on the main thread.
pub fn pump_timers() {
    let now = Instant::now();
    let mut due = Vec::new();
    if let Ok(mut timers) = timer_registry().lock() {
        for timer in timers.iter_mut() {
            let delay = timer.delay_ms.max(1);
            let elapsed_ms = now.duration_since(timer.last_tick).as_millis() as u64;
            if elapsed_ms < delay {
                continue;
            }
            let mut ticks = (elapsed_ms / delay) as usize;
            if ticks > 64 {
                ticks = 64;
                timer.last_tick = now;
            } else {
                timer.last_tick += Duration::from_millis(ticks as u64 * delay);
            }
            for _ in 0..ticks {
                due.push((timer.id, timer.callback, timer.user));
            }
        }
    }
    for (id, callback, user) in due {
        callback(id, 0, user, 0, 0);
    }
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
    pub width: i32,
    pub height: i32,
    pub bit_count: u16,
    pub stride: usize,
    pub red_mask: DWORD,
    pub green_mask: DWORD,
    pub blue_mask: DWORD,
    pub alpha_mask: DWORD,
}

const DIB_HANDLE_BASE: usize = 10;
const DC_HANDLE_BASE: usize = 0x10000;
const FONT_HANDLE_BASE: usize = 0x20000;

thread_local! {
    static DIB_SECTIONS: RefCell<Vec<Option<DibSectionShim>>> = const { RefCell::new(Vec::new()) };
}

#[derive(Clone, Debug)]
struct FontState {
    height: i32,
    width: i32,
    weight: i32,
    face: String,
}

thread_local! {
    static FONT_OBJECTS: RefCell<Vec<Option<FontState>>> = const { RefCell::new(Vec::new()) };
}

fn default_dib_masks(bit_count: u16) -> (DWORD, DWORD, DWORD, DWORD) {
    match bit_count {
        32 => (0x00ff_0000, 0x0000_ff00, 0x0000_00ff, 0),
        16 => (0x0000_7c00, 0x0000_03e0, 0x0000_001f, 0),
        _ => (0, 0, 0, 0),
    }
}

/// Allocates a DIB section backed by a CPU byte buffer. The Win32 GDI text
/// calls are implemented over this buffer below.
pub fn create_dib_section(info: &BITMAPV4HEADER, ppvBits: &mut *mut c_void) -> HBITMAP {
    let bit_count = info.bV4BitCount;
    let width = info.bV4Width.max(0);
    let bytes_per_row = (width as usize)
        .saturating_mul(bit_count as usize)
        .div_ceil(8);
    let stride = bytes_per_row.div_ceil(4) * 4;
    let rows = if info.bV4Height < 0 {
        (info.bV4Height.unsigned_abs() as usize).saturating_sub(1)
    } else {
        info.bV4Height as usize
    };
    let data_len = (info.bV4SizeImage as usize).max(stride.saturating_mul(rows));
    let (default_red, default_green, default_blue, default_alpha) =
        default_dib_masks(bit_count);
    let has_bitfields = info.bV4RedMask != 0
        || info.bV4GreenMask != 0
        || info.bV4BlueMask != 0
        || info.bV4AlphaMask != 0;
    let (red_mask, green_mask, blue_mask, alpha_mask) = if has_bitfields {
        (
            info.bV4RedMask,
            info.bV4GreenMask,
            info.bV4BlueMask,
            info.bV4AlphaMask,
        )
    } else {
        (
            default_red,
            default_green,
            default_blue,
            default_alpha,
        )
    };
    let section = DibSectionShim {
        data: vec![0u8; data_len],
        width,
        height: rows as i32,
        bit_count,
        stride,
        red_mask,
        green_mask,
        blue_mask,
        alpha_mask,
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
    // Keep the historical opaque pointer as a non-null sentinel; the actual
    // bytes are addressed by the handle through `DIB_SECTIONS`.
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

fn with_dib_section_mut<R>(
    handle: HGDIOBJ,
    f: impl FnOnce(&mut DibSectionShim) -> R,
) -> Option<R> {
    let idx = (handle as usize).checked_sub(DIB_HANDLE_BASE)?;
    DIB_SECTIONS.with(|cell| cell.borrow_mut().get_mut(idx)?.as_mut().map(f))
}

fn mask_channel(value: u32, mask: DWORD) -> u8 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let max = mask >> shift;
    if max == 0 {
        return 0;
    }
    let raw = (value & mask) >> shift;
    ((raw * 255 + max / 2) / max) as u8
}

fn channel_to_mask(value: u8, mask: DWORD) -> u32 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let max = mask >> shift;
    let scaled = (u32::from(value) * max + 127) / 255;
    (scaled << shift) & mask
}

impl DibSectionShim {
    fn bpp(&self) -> Option<usize> {
        match self.bit_count {
            32 => Some(4),
            16 => Some(2),
            _ => None,
        }
    }

    fn pixel_offset(&self, x: i32, y: i32) -> Option<usize> {
        let bpp = self.bpp()?;
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return None;
        }
        let offset = (y as usize)
            .checked_mul(self.stride)?
            .checked_add((x as usize).checked_mul(bpp)?)?;
        (offset + bpp <= self.data.len()).then_some(offset)
    }

    fn read_rgb(&self, x: i32, y: i32) -> Option<[u8; 3]> {
        let offset = self.pixel_offset(x, y)?;
        let raw = match self.bit_count {
            32 => u32::from_le_bytes([
                self.data[offset],
                self.data[offset + 1],
                self.data[offset + 2],
                self.data[offset + 3],
            ]),
            16 => u32::from(u16::from_le_bytes([self.data[offset], self.data[offset + 1]])),
            _ => return None,
        };
        Some([
            mask_channel(raw, self.red_mask),
            mask_channel(raw, self.green_mask),
            mask_channel(raw, self.blue_mask),
        ])
    }

    fn write_text_pixel(&mut self, x: i32, y: i32, rgb: [u8; 3], coverage: u8) {
        if coverage == 0 {
            return;
        }
        let Some(offset) = self.pixel_offset(x, y) else {
            return;
        };
        let existing = self.read_rgb(x, y).unwrap_or([0, 0, 0]);
        let cov = f32::from(coverage) / 255.0;
        let mut out = [0u8; 3];
        for channel in 0..3 {
            let blended = f32::from(existing[channel]) * (1.0 - cov)
                + f32::from(rgb[channel]) * cov;
            out[channel] = blended.round().clamp(0.0, 255.0) as u8;
        }
        // Transparent GDI text overwrites foreground bits and clears the
        // alpha bit; the second `InvertAlpha` pass turns that into the
        // visible glyph mask.
        let encoded = channel_to_mask(out[0], self.red_mask)
            | channel_to_mask(out[1], self.green_mask)
            | channel_to_mask(out[2], self.blue_mask);
        match self.bit_count {
            32 => {
                self.data[offset..offset + 4].copy_from_slice(&encoded.to_le_bytes());
            }
            16 => {
                self.data[offset..offset + 2]
                    .copy_from_slice(&(encoded as u16).to_le_bytes());
            }
            _ => {}
        }
    }
}

#[derive(Clone, Debug, Default)]
struct DcState {
    bitmap: HGDIOBJ,
    font: HFONT,
    text_color: D3DCOLOR,
    bk_mode: i32,
}

thread_local! {
    static DC_STATES: RefCell<Vec<Option<DcState>>> = const { RefCell::new(Vec::new()) };
}

fn dc_index(hdc: HDC) -> Option<usize> {
    (hdc as usize).checked_sub(DC_HANDLE_BASE)
}

fn with_dc_mut<R>(hdc: HDC, f: impl FnOnce(&mut DcState) -> R) -> Option<R> {
    let index = dc_index(hdc)?;
    DC_STATES.with(|cell| cell.borrow_mut().get_mut(index)?.as_mut().map(f))
}

/// Allocates a device context with its own selected bitmap/font/colour state.
#[must_use]
pub fn create_compatible_dc(_hdc: HDC) -> HDC {
    DC_STATES.with(|cell| {
        let mut list = cell.borrow_mut();
        if let Some(idx) = list.iter().position(Option::is_none) {
            list[idx] = Some(DcState::default());
            (idx + DC_HANDLE_BASE) as HDC
        } else {
            list.push(Some(DcState::default()));
            (list.len() - 1 + DC_HANDLE_BASE) as HDC
        }
    })
}

fn is_font_handle(hgdiobj: HGDIOBJ) -> bool {
    let raw = hgdiobj as usize;
    let Some(idx) = raw.checked_sub(FONT_HANDLE_BASE) else {
        return false;
    };
    FONT_OBJECTS.with(|cell| {
        cell.borrow()
            .get(idx)
            .is_some_and(Option::is_some)
    })
}

/// Tracks the selected bitmap and font separately, like `SelectObject` on a
/// Win32 device context.
#[must_use]
pub fn select_object(hdc: HDC, hgdiobj: HGDIOBJ) -> HGDIOBJ {
    if hdc.is_null() {
        return ptr::null_mut();
    }
    let is_font = is_font_handle(hgdiobj);
    with_dc_mut(hdc, |state| {
        if is_font {
            let previous = state.font;
            state.font = hgdiobj;
            previous
        } else {
            let previous = state.bitmap;
            state.bitmap = hgdiobj;
            previous
        }
    })
    .unwrap_or(ptr::null_mut())
}

pub fn delete_dc(hdc: HDC) -> BOOL {
    if let Some(index) = dc_index(hdc) {
        DC_STATES.with(|cell| {
            if let Some(slot) = cell.borrow_mut().get_mut(index) {
                *slot = None;
            }
        });
    }
    TRUE
}

/// Frees a DIB section or font object handle.
pub fn delete_object(obj: HGDIOBJ) -> BOOL {
    let raw = obj as usize;
    let mut removed = false;
    if let Some(idx) = raw.checked_sub(DIB_HANDLE_BASE) {
        DIB_SECTIONS.with(|cell| {
            if let Some(slot) = cell.borrow_mut().get_mut(idx)
                && slot.is_some()
            {
                *slot = None;
                removed = true;
            }
        });
    }
    if !removed
        && let Some(idx) = raw.checked_sub(FONT_HANDLE_BASE)
    {
        FONT_OBJECTS.with(|cell| {
            if let Some(slot) = cell.borrow_mut().get_mut(idx) {
                *slot = None;
            }
        });
    }
    TRUE
}

/// Creates a pure-Rust font description used by the GDI text subset.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn create_font(
    height: i32,
    width: i32,
    _escapement: i32,
    _orientation: i32,
    weight: i32,
    _italic: BOOL,
    _underline: BOOL,
    _strike_out: BOOL,
    _char_set: u8,
    _out_precision: u8,
    _clip_precision: u8,
    _quality: u8,
    _pitch_and_family: u8,
    face_name: &CStr,
) -> HFONT {
    let font = FontState {
        height: if height == 0 { 16 } else { height },
        width,
        weight,
        face: face_name.to_string_lossy().into_owned(),
    };
    let idx = FONT_OBJECTS.with(|cell| {
        let mut list = cell.borrow_mut();
        if let Some(idx) = list.iter().position(Option::is_none) {
            list[idx] = Some(font);
            idx
        } else {
            list.push(Some(font));
            list.len() - 1
        }
    });
    (idx + FONT_HANDLE_BASE) as HFONT
}

fn get_font_states(handle: HFONT) -> Vec<FontState> {
    let Some(idx) = (handle as usize).checked_sub(FONT_HANDLE_BASE) else {
        return Vec::new();
    };
    FONT_OBJECTS.with(|cell| {
        cell.borrow()
            .get(idx)
            .and_then(Option::as_ref)
            .cloned()
            .into_iter()
            .collect()
    })
}

pub fn set_bk_mode(hdc: HDC, mode: i32) -> BOOL {
    with_dc_mut(hdc, |state| {
        let previous = state.bk_mode;
        state.bk_mode = mode;
        previous
    })
    .unwrap_or(0)
}

pub fn set_text_color(hdc: HDC, color: D3DCOLOR) -> D3DCOLOR {
    with_dc_mut(hdc, |state| {
        let previous = state.text_color;
        state.text_color = color;
        previous
    })
    .unwrap_or(0)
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

fn decode_gdi_text(text: &[u8]) -> String {
    let end = text.iter().position(|&byte| byte == 0).unwrap_or(text.len());
    crate::common::decode_shift_jis(&text[..end])
}

#[allow(clippy::too_many_arguments)]
fn rasterize_text_into_dib(
    section: &mut DibSectionShim,
    font: &FontState,
    color: D3DCOLOR,
    text: &str,
    x_start: i32,
    y_start: i32,
    clip: (i32, i32, i32, i32),
) {
    if text.is_empty() {
        return;
    }
    let clip_left = clip.0.max(0);
    let clip_top = clip.1.max(0);
    let clip_right = clip.2.min(section.width);
    let clip_bottom = clip.3.min(section.height);
    if clip_left >= clip_right || clip_top >= clip_bottom {
        return;
    }
    // GDI `SetTextColor` takes a `COLORREF` (0x00BBGGRR); the C++ passes
    // D3DCOLOR values straight through, so the low byte is red here.
    let rgb = [
        (color & 0xff) as u8,
        ((color >> 8) & 0xff) as u8,
        ((color >> 16) & 0xff) as u8,
    ];
    let px_height = font.height.unsigned_abs().max(1) as f32;
    let fonts: Vec<FontRef<'_>> = load_system_fonts()
        .iter()
        .filter_map(|bytes| FontRef::try_from_slice(bytes).ok())
        .collect();
    if !fonts.is_empty() {
        let scale = PxScale::from(px_height);
        let baseline = y_start as f32 + fonts[0].as_scaled(scale).ascent();
        let mut caret_x = x_start as f32;
        let mut previous: Option<(usize, GlyphId)> = None;
        for ch in text.chars() {
            let (font_index, glyph_id) = fonts
                .iter()
                .enumerate()
                .find_map(|(index, font_ref)| {
                    let glyph = font_ref.glyph_id(ch);
                    (glyph != GlyphId(0)).then_some((index, glyph))
                })
                .unwrap_or((0, fonts[0].glyph_id(ch)));
            let font_ref = &fonts[font_index];
            let scaled = font_ref.as_scaled(scale);
            if let Some((prev_index, prev_glyph)) = previous
                && prev_index == font_index
            {
                caret_x += scaled.kern(prev_glyph, glyph_id);
            }
            let glyph = glyph_id
                .with_scale_and_position(scale, ab_glyph::point(caret_x, baseline));
            if let Some(outlined) = font_ref.outline_glyph(glyph) {
                let bounds = outlined.px_bounds();
                outlined.draw(|gx, gy, cov| {
                    let px = bounds.min.x as i32 + gx as i32;
                    let py = bounds.min.y as i32 + gy as i32;
                    if px >= clip_left
                        && px < clip_right
                        && py >= clip_top
                        && py < clip_bottom
                    {
                        let coverage =
                            (cov * 255.0).round().clamp(0.0, 255.0) as u8;
                        section.write_text_pixel(px, py, rgb, coverage);
                    }
                });
            }
            caret_x += scaled.h_advance(glyph_id);
            previous = Some((font_index, glyph_id));
        }
        return;
    }

    let scale = (font.height.unsigned_abs() / 8).max(1) as i32;
    let mut pen_x = x_start;
    for ch in text.chars() {
        let columns = fallback_glyph_5x7(ch);
        for (cx, column) in columns.iter().enumerate() {
            for cy in 0..7 {
                if (column >> cy) & 1 == 0 {
                    continue;
                }
                for sy in 0..scale {
                    for sx in 0..scale {
                        let px = pen_x + cx as i32 * scale + sx;
                        let py = y_start + cy * scale + sy;
                        if px >= clip_left
                            && px < clip_right
                            && py >= clip_top
                            && py < clip_bottom
                        {
                            section.write_text_pixel(px, py, rgb, 255);
                        }
                    }
                }
            }
        }
        pen_x += 6 * scale;
    }
}

fn current_draw_target(
    hdc: HDC,
) -> Option<(HGDIOBJ, Vec<FontState>, D3DCOLOR)> {
    let (bitmap, font_handle, color) = with_dc_mut(hdc, |state| {
        (state.bitmap, state.font, state.text_color)
    })?;
    let fonts = get_font_states(font_handle);
    Some((bitmap, fonts, color))
}

/// Renders GDI `DrawText(..., flags = 0)` single-line left/top text into the
/// selected DIB section, clipped to `rect`.
#[must_use]
pub fn draw_text(
    hdc: HDC,
    text: &[u8],
    rect: Option<&crate::common::RECT>,
    _flags: UINT,
) -> i32 {
    let Some(rect) = rect else {
        return 0;
    };
    GDI_DRAW_CALLS.fetch_add(1, Ordering::Relaxed);
    let Some((bitmap, fonts, color)) = current_draw_target(hdc) else {
        return 0;
    };
    let font = fonts
        .first()
        .cloned()
        .unwrap_or(FontState {
            height: 16,
            width: 0,
            weight: FW_REGULAR,
            face: String::new(),
        });
    let text = decode_gdi_text(text);
    let left = rect.left as i32;
    let top = rect.top as i32;
    let clip = (
        left,
        top,
        rect.right as i32,
        rect.bottom as i32,
    );
    let drawn = with_dib_section_mut(bitmap, |section| {
        rasterize_text_into_dib(section, &font, color, &text, left, top, clip);
    });
    if drawn.is_some() { 1 } else { 0 }
}

/// Renders GDI `TextOut(hdc, x, y, text)` into the selected DIB section.
#[must_use]
pub fn text_out(hdc: HDC, x: i32, y: i32, text: &[u8]) -> BOOL {
    // `TextOut` is called even for an empty string by the original.
    GDI_DRAW_CALLS.fetch_add(1, Ordering::Relaxed);
    let Some((bitmap, fonts, color)) = current_draw_target(hdc) else {
        return TRUE;
    };
    let font = fonts
        .first()
        .cloned()
        .unwrap_or(FontState {
            height: 16,
            width: 0,
            weight: FW_REGULAR,
            face: String::new(),
        });
    let text = decode_gdi_text(text);
    let _ = with_dib_section_mut(bitmap, |section| {
        let clip = (0, 0, section.width, section.height);
        rasterize_text_into_dib(section, &font, color, &text, x, y, clip);
    });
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
        dest_rect: &crate::common::RECT,
        src_rect: &crate::common::RECT,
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
        dest_rect: &crate::common::RECT,
        src_rect: &crate::common::RECT,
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
            let r = (word >> 11) & 0x1f;
            let g = (word >> 5) & 0x3f;
            let b = word & 0x1f;
            (
                ((r * 255 + 15) / 31) as u8,
                ((g * 255 + 31) / 63) as u8,
                ((b * 255 + 15) / 31) as u8,
                255,
            )
        }
        D3DFormat::X1R5G5B5 | D3DFormat::A1R5G5B5 => {
            let word = u16::from_le_bytes([px[0], px[1]]);
            let r = (word >> 10) & 0x1f;
            let g = (word >> 5) & 0x1f;
            let b = word & 0x1f;
            let a = if surface.desc.format == D3DFormat::A1R5G5B5 && (word & 0x8000) != 0 {
                255
            } else {
                0
            };
            (
                ((r * 255 + 15) / 31) as u8,
                ((g * 255 + 15) / 31) as u8,
                ((b * 255 + 15) / 31) as u8,
                a,
            )
        }
        D3DFormat::A4R4G4B4 => {
            let word = u16::from_le_bytes([px[0], px[1]]);
            let r = (word >> 8) & 0x0f;
            let g = (word >> 4) & 0x0f;
            let b = word & 0x0f;
            let a = (word >> 12) & 0x0f;
            ((r * 17) as u8, (g * 17) as u8, (b * 17) as u8, (a * 17) as u8)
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
    dest_rect: &crate::common::RECT,
    src_rect: &crate::common::RECT,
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

/// TODO(port): replace with the real `DatArchive` from `DatArchive.hpp`.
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

/// `TH_JP_ERR_SOUNDPLAYER_FAILED_TO_INITIALIZE_OBJECT` from `i18n.tpl`.
pub const TH_ERR_SOUNDPLAYER_FAILED_TO_INITIALIZE_OBJECT: &str =
    "DirectSound オブジェクトの初期化が失敗したよ\n";
/// `TH_JP_DBG_SOUNDPLAYER_INIT_SUCCESS` from `i18n.tpl`.
pub const TH_DBG_SOUNDPLAYER_INIT_SUCCESS: &str =
    "DirectSound は正常に初期化されました\n";
/// `TH_JP_ERR_NOT_A_WAV_FILE_A` from `i18n.tpl`.
pub const TH_ERR_NOT_A_WAV_FILE_A: &str = "Wav ファイルじゃない %s\n";
/// `TH_JP_ERR_NOT_A_WAV_FILE_B` from `i18n.tpl`.
pub const TH_ERR_NOT_A_WAV_FILE_B: &str = "Wav ファイルじゃない? %s\n";
/// `TH_JP_ERR_SOUNDPLAYER_FAILED_TO_CREATE_BGM_SOUND_BUFFER` from `i18n.tpl`.
pub const TH_ERR_SOUNDPLAYER_FAILED_TO_CREATE_BGM_SOUND_BUFFER: &str =
    "error : ストリーミング用サウンドバッファを作成出来ませんでした\n";
/// `TH_JP_ERR_SOUNDPLAYER_FAILED_TO_LOAD_SOUND_FILE` from `i18n.tpl`.
pub const TH_ERR_SOUNDPLAYER_FAILED_TO_LOAD_SOUND_FILE: &str =
    "error : Sound ファイルが読み込めない データを確認 %s\n";
/// `TH_JP_ERR_MIDI_FAILED_TO_READ_FILE` from `i18n.tpl`.
pub const TH_ERR_MIDI_FAILED_TO_READ_FILE: &str =
    "error : MIDI File が読み込めない %s \n";
/// `TH_JP_ERR_MIDI_NOT_LOADED` from `i18n.tpl`.
pub const TH_JP_ERR_MIDI_NOT_LOADED: &str =
    "error : まだMIDIが読み込まれていないのに再生しようとしている\n";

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
                ctx.log_fmt_str(message, &[value]);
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

#[cfg(test)]
mod tests {
    use super::*;

    static TIMER_CALLBACKS: AtomicUsize = AtomicUsize::new(0);

    extern "C" fn test_timer_callback(
        _timer_id: UINT,
        _msg: UINT,
        _user: DWORD_PTR,
        _dw1: DWORD_PTR,
        _dw2: DWORD_PTR,
    ) {
        TIMER_CALLBACKS.fetch_add(1, Ordering::Relaxed);
    }

    #[test]
    fn periodic_timer_pumps_elapsed_ticks_and_stops() {
        TIMER_CALLBACKS.store(0, Ordering::Relaxed);
        let id = time_set_event(
            1,
            1,
            Some(test_timer_callback),
            0,
            TIME_PERIODIC,
        );
        assert_ne!(id, 0);
        std::thread::sleep(Duration::from_millis(5));
        pump_timers();
        let fired = TIMER_CALLBACKS.load(Ordering::Relaxed);
        assert!(fired >= 1, "expected timer callback to fire");
        assert_eq!(time_kill_event(id), MMSYSERR_NOERROR);
        std::thread::sleep(Duration::from_millis(3));
        pump_timers();
        assert_eq!(TIMER_CALLBACKS.load(Ordering::Relaxed), fired);
    }
}

}
pub mod sound_player {
#![allow(non_snake_case)]
//! `SoundPlayer.hpp` / `SoundPlayer.cpp` for the 1.02h build.
//!
//! Field order and control flow follow the C++ source. The DirectSound side
//! uses the inert objects in [`crate::dsutil`]; the WAV parsing, sound-effect
//! table, SFX queue and mixing logic are fully ported.

use std::ptr;

use crate::dsutil::dsound_shim::{
    DirectSoundBuffer, DSBCAPS_CTRLPOSITIONNOTIFY, DSBCAPS_CTRLVOLUME,
    DSBCAPS_GETCURRENTPOSITION2, DSBCAPS_GLOBALFOCUS, DSBCAPS_LOCSOFTWARE, DSBPLAY_LOOPING,
    DSBUFFERDESC, GUID, WAVEFORMATEX, WAVE_FORMAT_PCM,
};
use crate::dsutil::{CSoundManager, CStreamingSound, CWaveFile, WAVEFILE_READ};
use crate::common::{failed, DWORD, FALSE, HANDLE, HWND, TRUE};
use crate::core::ZunResult;

use super::shims as dev;

/// `enum SoundIdx` — the discriminants are the indices into `g_SoundEffects`.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundIdx {
    NoSound = -1,
    SoundShoot = 0,
    SoundShoot2 = 1,
    SoundEnemyDie = 2,
    SoundEnemyDie2 = 3,
    SoundPichun = 4,
    SoundCharge = 5,
    SoundCharge2 = 6,
    SoundBullet = 7,
    SoundBullet2 = 8,
    SoundBullet3 = 9,
    SoundMenuSelect = 10,
    SoundMenuCancel = 11,
    SoundMoveCursor = 12,
    SoundFantasySealStart = 13,
    SoundSpellcard = 14,
    SoundFantasySealAttack = 15,
    SoundLaser = 16,
    SoundLaser2 = 17,
    SoundBossDie = 18,
    SoundMasterSpark = 19,
    SoundEnemyHit = 20,
    SoundItemCollect = 21,
    SoundBullet4 = 22,
    SoundBullet5 = 23,
    SoundBullet6 = 24,
    SoundSparkle = 25,
    SoundSparkle2 = 26,
    SoundSparkle3 = 27,
    SoundExtend = 28,
    SoundTimerWarning = 29,
    SoundGraze = 30,
    SoundPowerup = 31,
}

/// `IS_VALID_SFX(sfx)`
#[must_use]
pub const fn is_valid_sfx(sfx: i32) -> bool {
    sfx >= 0
}

/// `struct SoundEffectData` (0x8 bytes on the original 32-bit build).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SoundEffectData {
    pub fileIdx: i32,
    pub volume: i16,
    pub unk: i16,
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<SoundEffectData>() == 0x8);

pub const SOUND_EFFECT_COUNT: usize = 128;
pub const SFX_QUEUE_LENGTH: usize = 3;
pub const BACKGROUND_MUSIC_BUFFER_SIZE: DWORD = 0x8000;
pub const BACKGROUND_MUSIC_WAV_NUM_CHANNELS: DWORD = 2;
pub const BACKGROUND_MUSIC_WAV_BITS_PER_SAMPLE: DWORD = 16;
pub const BACKGROUND_MUSIC_WAV_BLOCK_ALIGN: DWORD =
    BACKGROUND_MUSIC_WAV_BITS_PER_SAMPLE / 8 * BACKGROUND_MUSIC_WAV_NUM_CHANNELS;
// 0.08 uses 64 notifications; 1.00 uses eight; 1.02h halved both counts.
pub const BACKGROUND_MUSIC_STREAM_SECONDS: DWORD = 2;
pub const BACKGROUND_MUSIC_STREAM_NOTIFICATIONS: DWORD = 4;

/// `enum SoundEffectFiles`
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundEffectFiles {
    SfxPlst00 = 0,
    SfxEnep00 = 1,
    SfxPlDead00 = 2,
    SfxPower0 = 3,
    SfxPower1 = 4,
    SfxTan00 = 5,
    SfxTan01 = 6,
    SfxTan02 = 7,
    SfxOk00 = 8,
    SfxCancel00 = 9,
    SfxSelect00 = 10,
    SfxGun00 = 11,
    SfxCat00 = 12,
    SfxLazer00 = 13,
    SfxLazer01 = 14,
    SfxEnep01 = 15,
    SfxNep00 = 16,
    SfxDamage00 = 17,
    SfxItem00 = 18,
    SfxKira00 = 19,
    SfxKira01 = 20,
    SfxKira02 = 21,
    SfxExtend = 22,
    SfxTimeout = 23,
    SfxGraze = 24,
    SfxPowerup = 25,
}

/// `g_SoundEffects` for `BUILT_SINCE(100)` (1.00/1.01/1.02h volumes).
pub static G_SOUND_EFFECTS: [SoundEffectData; 32] = [
    SoundEffectData {
        fileIdx: 0,
        volume: -1500,
        unk: 0,
    },
    SoundEffectData {
        fileIdx: 0,
        volume: -2000,
        unk: 0,
    },
    SoundEffectData {
        fileIdx: 1,
        volume: -1200,
        unk: 5,
    },
    SoundEffectData {
        fileIdx: 1,
        volume: -1400,
        unk: 5,
    },
    SoundEffectData {
        fileIdx: 2,
        volume: -1000,
        unk: 100,
    },
    SoundEffectData {
        fileIdx: 3,
        volume: -500,
        unk: 100,
    },
    SoundEffectData {
        fileIdx: 4,
        volume: -500,
        unk: 100,
    },
    SoundEffectData {
        fileIdx: 5,
        volume: -1700,
        unk: 50,
    },
    SoundEffectData {
        fileIdx: 6,
        volume: -1700,
        unk: 50,
    },
    SoundEffectData {
        fileIdx: 7,
        volume: -1700,
        unk: 50,
    },
    SoundEffectData {
        fileIdx: 8,
        volume: -1000,
        unk: 100,
    },
    SoundEffectData {
        fileIdx: 9,
        volume: -1000,
        unk: 100,
    },
    SoundEffectData {
        fileIdx: 10,
        volume: -1900,
        unk: 10,
    },
    SoundEffectData {
        fileIdx: 11,
        volume: -1200,
        unk: 10,
    },
    SoundEffectData {
        fileIdx: 12,
        volume: -900,
        unk: 100,
    },
    SoundEffectData {
        fileIdx: 5,
        volume: -1500,
        unk: 50,
    },
    SoundEffectData {
        fileIdx: 13,
        volume: -900,
        unk: 50,
    },
    SoundEffectData {
        fileIdx: 14,
        volume: -900,
        unk: 50,
    },
    SoundEffectData {
        fileIdx: 15,
        volume: -600,
        unk: 100,
    },
    SoundEffectData {
        fileIdx: 16,
        volume: -400,
        unk: 100,
    },
    SoundEffectData {
        fileIdx: 17,
        volume: -1100,
        unk: 0,
    },
    SoundEffectData {
        fileIdx: 18,
        volume: -900,
        unk: 0,
    },
    SoundEffectData {
        fileIdx: 5,
        volume: -1800,
        unk: 20,
    },
    SoundEffectData {
        fileIdx: 6,
        volume: -1800,
        unk: 20,
    },
    SoundEffectData {
        fileIdx: 7,
        volume: -1800,
        unk: 20,
    },
    SoundEffectData {
        fileIdx: 19,
        volume: -300,
        unk: 50,
    },
    SoundEffectData {
        fileIdx: 20,
        volume: -600,
        unk: 50,
    },
    SoundEffectData {
        fileIdx: 21,
        volume: -800,
        unk: 50,
    },
    SoundEffectData {
        fileIdx: 22,
        volume: -100,
        unk: 140,
    },
    SoundEffectData {
        fileIdx: 23,
        volume: -500,
        unk: 100,
    },
    SoundEffectData {
        fileIdx: 24,
        volume: -1000,
        unk: 20,
    },
    SoundEffectData {
        fileIdx: 25,
        volume: -1000,
        unk: 90,
    },
];

/// `g_SoundEffectFiles` (26 WAV files for 1.02h).
pub static G_SOUND_EFFECT_FILES: [&str; 26] = [
    "data/wav/plst00.wav",
    "data/wav/enep00.wav",
    "data/wav/pldead00.wav",
    "data/wav/power0.wav",
    "data/wav/power1.wav",
    "data/wav/tan00.wav",
    "data/wav/tan01.wav",
    "data/wav/tan02.wav",
    "data/wav/ok00.wav",
    "data/wav/cancel00.wav",
    "data/wav/select00.wav",
    "data/wav/gun00.wav",
    "data/wav/cat00.wav",
    "data/wav/lazer00.wav",
    "data/wav/lazer01.wav",
    "data/wav/enep01.wav",
    "data/wav/nep00.wav",
    "data/wav/damage00.wav",
    "data/wav/item00.wav",
    "data/wav/kira00.wav",
    "data/wav/kira01.wav",
    "data/wav/kira02.wav",
    "data/wav/extend.wav",
    "data/wav/timeout.wav",
    "data/wav/graze.wav",
    "data/wav/powerup.wav",
];

/// `struct PosFile`
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct PosFile {
    pub loopStart: i32,
    pub loopEnd: i32,
}

/// `struct SoundPlayer` (0x638 bytes on the original 32-bit build).
#[repr(C)]
pub struct SoundPlayer {
    pub dsoundHdl: Option<Box<crate::dsutil::dsound_shim::DirectSound8>>,
    /// `unreferenced_fields(0x4)` — possibly a primary sound buffer.
    pub unused_004: [u8; 4],
    pub soundBuffers: [Option<Box<DirectSoundBuffer>>; SOUND_EFFECT_COUNT],
    pub duplicateSoundBuffers: [Option<Box<DirectSoundBuffer>>; SOUND_EFFECT_COUNT],
    pub unk408: [i32; SOUND_EFFECT_COUNT],
    pub initSoundBuffer: Option<Box<DirectSoundBuffer>>,
    pub gameWindow: HWND,
    pub manager: Option<Box<CSoundManager>>,
    pub backgroundMusicThreadId: DWORD,
    pub backgroundMusicThreadHandle: HANDLE,
    /// `unreferenced_fields(0x4)`.
    pub unused_5f0: [u8; 4],
    pub soundBuffersToPlay: [i32; SFX_QUEUE_LENGTH],
    pub backgroundMusic: Option<Box<CStreamingSound>>,
    pub backgroundMusicUpdateEvent: HANDLE,
    pub isLooping: crate::common::BOOL,
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<SoundPlayer>() == 0x638);

impl Default for SoundPlayer {
    /// `SoundPlayer()` — `ZERO_MEMORY(this)` then `unk408[i] = -1`.
    fn default() -> Self {
        Self {
            dsoundHdl: None,
            unused_004: [0; 4],
            soundBuffers: std::array::from_fn(|_| None),
            duplicateSoundBuffers: std::array::from_fn(|_| None),
            unk408: [-1; SOUND_EFFECT_COUNT],
            initSoundBuffer: None,
            gameWindow: ptr::null_mut(),
            manager: None,
            backgroundMusicThreadId: 0,
            backgroundMusicThreadHandle: ptr::null_mut(),
            unused_5f0: [0; 4],
            soundBuffersToPlay: [0; SFX_QUEUE_LENGTH],
            backgroundMusic: None,
            backgroundMusicUpdateEvent: ptr::null_mut(),
            isLooping: FALSE,
        }
    }
}

/// `GetWavFormatData` from `SoundPlayer.cpp`. Returns the chunk payload offset
/// and its declared size. Bounds checks replace the original raw pointer walk.
#[must_use]
pub fn get_wav_format_data(
    data: &[u8],
    format_string: &[u8; 4],
    mut file_size_excluding_format: i32,
) -> Option<(usize, usize)> {
    let mut cursor = 0usize;
    while file_size_excluding_format > 0 {
        let header = data.get(cursor..cursor + 8)?;
        let format_size = i32::from_le_bytes([header[4], header[5], header[6], header[7]]);
        if &header[0..4] == format_string {
            return Some((cursor + 8, format_size as usize));
        }
        file_size_excluding_format =
            file_size_excluding_format.wrapping_sub(format_size.wrapping_add(8));
        cursor = cursor.wrapping_add(format_size.wrapping_add(8) as usize);
    }
    None
}

/// Decodes the 18-byte `WAVEFORMATEX` written at a `fmt ` chunk payload.
#[must_use]
pub fn parse_waveformatex(data: &[u8]) -> Option<WAVEFORMATEX> {
    if data.len() < std::mem::size_of::<WAVEFORMATEX>() {
        return None;
    }
    let u16_at = |at: usize| u16::from_le_bytes([data[at], data[at + 1]]);
    let u32_at =
        |at: usize| DWORD::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]);
    Some(WAVEFORMATEX {
        wFormatTag: u16_at(0),
        nChannels: u16_at(2),
        nSamplesPerSec: u32_at(4),
        nAvgBytesPerSec: u32_at(8),
        nBlockAlign: u16_at(12),
        wBitsPerSample: u16_at(14),
        cbSize: u16_at(16),
    })
}

impl SoundPlayer {
    /// `SoundPlayer::Initialize(HWND)`
    pub fn Initialize(&mut self, game_window: HWND) -> ZunResult {
        let mut manager = Box::new(CSoundManager::new());

        let hr = manager.Initialize(game_window, 2, 2, 44100, 16);
        if failed(hr) {
            dev::log_error(dev::TH_ERR_SOUNDPLAYER_FAILED_TO_INITIALIZE_OBJECT, None);
            return ZunResult::ZunError;
        }
        self.dsoundHdl = manager.GetDirectSound();
        self.manager = Some(manager);

        self.backgroundMusicThreadHandle = ptr::null_mut();
        let mut wavFormat = WAVEFORMATEX {
            cbSize: 0,
            wFormatTag: WAVE_FORMAT_PCM,
            nChannels: BACKGROUND_MUSIC_WAV_NUM_CHANNELS as u16,
            nSamplesPerSec: 44100,
            nAvgBytesPerSec: 176400,
            nBlockAlign: BACKGROUND_MUSIC_WAV_BLOCK_ALIGN as u16,
            wBitsPerSample: BACKGROUND_MUSIC_WAV_BITS_PER_SAMPLE as u16,
        };
        let bufDesc = DSBUFFERDESC {
            dwSize: std::mem::size_of::<DSBUFFERDESC>() as DWORD,
            dwFlags: DSBCAPS_GLOBALFOCUS | DSBCAPS_LOCSOFTWARE,
            dwBufferBytes: BACKGROUND_MUSIC_BUFFER_SIZE,
            lpwfxFormat: &mut wavFormat,
            ..Default::default()
        };

        let Some(ds) = self.dsoundHdl.as_deref() else {
            return ZunResult::ZunError;
        };
        if failed(ds.create_sound_buffer_with_format(
            &bufDesc,
            Some(wavFormat),
            &mut self.initSoundBuffer,
        )) {
            return ZunResult::ZunError;
        }
        let Some(buf) = self.initSoundBuffer.as_deref_mut() else {
            return ZunResult::ZunError;
        };
        buf.data.fill(0);
        buf.Play(0, 0, DSBPLAY_LOOPING);

        dev::set_timer(game_window, 0, 250, None);
        self.gameWindow = game_window;
        #[cfg(not(test))]
        crate::dsutil::output::init_mixer();
        dev::log_error(dev::TH_DBG_SOUNDPLAYER_INIT_SUCCESS, None);
        ZunResult::ZunSuccess
    }

    /// `SoundPlayer::Release()`
    pub fn Release(&mut self) -> ZunResult {
        crate::dsutil::output::stop_bgm();
        if self.manager.is_none() {
            return ZunResult::ZunSuccess;
        }
        for slot in &mut self.duplicateSoundBuffers {
            *slot = None;
        }
        for slot in &mut self.soundBuffers {
            *slot = None;
        }
        dev::kill_timer(self.gameWindow, 1);
        self.StopBgm();
        self.dsoundHdl = None;
        if let Some(mut buf) = self.initSoundBuffer.take() {
            buf.Stop();
        }
        self.backgroundMusic = None;
        self.manager = None;
        ZunResult::ZunSuccess
    }

    /// `SoundPlayer::LoadSound(i32 idx, const char *path)`
    pub fn LoadSound(&mut self, idx: usize, path: &str) -> ZunResult {
        if self.manager.is_none() || idx >= SOUND_EFFECT_COUNT {
            return ZunResult::ZunSuccess;
        }
        self.soundBuffers[idx] = None;

        let bytes = match crate::core::file_system::open_path(path, FALSE) {
            Some(bytes) => bytes,
            None => {
                crate::dsutil::output::audio_debug(format_args!(
                    "LoadSound({idx}, {path}): file not found"
                ));
                return ZunResult::ZunError;
            }
        };
        crate::dsutil::output::store_sfx_wav(idx, &bytes);
        if bytes.len() < 12 || &bytes[0..4] != b"RIFF" {
            crate::dsutil::output::audio_debug(format_args!(
                "LoadSound({idx}, {path}): not a RIFF WAV file ({} bytes)",
                bytes.len()
            ));
            dev::log_error(dev::TH_ERR_NOT_A_WAV_FILE_A, Some(path));
            return ZunResult::ZunError;
        }
        let file_size = i32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
        if &bytes[8..12] != b"WAVE" {
            crate::dsutil::output::audio_debug(format_args!(
                "LoadSound({idx}, {path}): missing WAVE header"
            ));
            dev::log_error(dev::TH_ERR_NOT_A_WAV_FILE_B, Some(path));
            return ZunResult::ZunError;
        }
        let cursor = &bytes[12..];
        let remaining = file_size.wrapping_sub(12);
        let (fmt_offset, _fmt_size) = match get_wav_format_data(cursor, b"fmt ", remaining) {
            Some(v) => v,
            None => {
                crate::dsutil::output::audio_debug(format_args!(
                    "LoadSound({idx}, {path}): missing fmt chunk"
                ));
                dev::log_error(dev::TH_ERR_NOT_A_WAV_FILE_B, Some(path));
                return ZunResult::ZunError;
            }
        };
        let wavData = match parse_waveformatex(cursor.get(fmt_offset..).unwrap_or(&[])) {
            Some(wav) => wav,
            None => {
                crate::dsutil::output::audio_debug(format_args!(
                    "LoadSound({idx}, {path}): invalid WAVEFORMATEX"
                ));
                dev::log_error(dev::TH_ERR_NOT_A_WAV_FILE_B, Some(path));
                return ZunResult::ZunError;
            }
        };
        let (data_offset, format_size) = match get_wav_format_data(cursor, b"data", remaining) {
            Some(v) => v,
            None => {
                crate::dsutil::output::audio_debug(format_args!(
                    "LoadSound({idx}, {path}): missing data chunk"
                ));
                dev::log_error(dev::TH_ERR_NOT_A_WAV_FILE_B, Some(path));
                return ZunResult::ZunError;
            }
        };
        let wav_bytes = cursor
            .get(data_offset..data_offset + format_size)
            .unwrap_or(&[]);

        let dsBuffer = DSBUFFERDESC {
            dwSize: std::mem::size_of::<DSBUFFERDESC>() as DWORD,
            dwFlags: DSBCAPS_GLOBALFOCUS | DSBCAPS_CTRLVOLUME | DSBCAPS_LOCSOFTWARE,
            dwBufferBytes: format_size as DWORD,
            lpwfxFormat: &wavData as *const WAVEFORMATEX as *mut WAVEFORMATEX,
            ..Default::default()
        };

        let Some(ds) = self.dsoundHdl.as_deref() else {
            return ZunResult::ZunError;
        };
        let hr = ds.create_sound_buffer_with_format(&dsBuffer, Some(wavData), &mut self.soundBuffers[idx]);
        if failed(hr) {
            return ZunResult::ZunError;
        }
        let Some(buf) = self.soundBuffers[idx].as_deref_mut() else {
            return ZunResult::ZunError;
        };
        let n = buf.data.len().min(wav_bytes.len());
        buf.data[..n].copy_from_slice(&wav_bytes[..n]);
        ZunResult::ZunSuccess
    }

    /// `SoundPlayer::LoadBgm(char *path)`
    pub fn LoadBgm(&mut self, path: &str) -> ZunResult {
        crate::dsutil::output::audio_debug(format_args!("LoadBgm({path})"));
        if self.manager.is_none() {
            crate::dsutil::output::audio_debug(format_args!(
                "LoadBgm({path}): sound manager not initialized"
            ));
            return ZunResult::ZunError;
        }
        if dev::supervisor(|s| s.cfg.play_sounds) == 0 {
            crate::dsutil::output::audio_debug(format_args!(
                "LoadBgm({path}): skipped because SFX/BGM are disabled in config"
            ));
            return ZunResult::ZunError;
        }
        if self.dsoundHdl.is_none() {
            crate::dsutil::output::audio_debug(format_args!(
                "LoadBgm({path}): DirectSound handle unavailable"
            ));
            return ZunResult::ZunError;
        }
        self.StopBgm();
        dev::debug("load BGM\n");

        let resolved_path = crate::assets::resolve_path(path)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.to_owned());
        let wav_loaded = crate::dsutil::output::load_bgm_wav(&resolved_path);
        if !wav_loaded {
            crate::dsutil::output::audio_debug(format_args!(
                "LoadBgm({path}): mixer decode failed for {resolved_path}"
            ));
        }

        let mut waveFile = CWaveFile::new();
        let res = waveFile.Open(&resolved_path, None, WAVEFILE_READ);
        if failed(res) {
            crate::dsutil::output::audio_debug(format_args!(
                "LoadBgm({path}): CWaveFile::Open failed for {resolved_path} (hr={res:#x})"
            ));
            dev::debug("error : wav file load error %s\n");
            waveFile.Close();
            return ZunResult::ZunError;
        }
        if waveFile.GetSize() == 0 {
            crate::dsutil::output::audio_debug(format_args!(
                "LoadBgm({path}): WAV file is empty ({resolved_path})"
            ));
            waveFile.Close();
            return ZunResult::ZunError;
        }
        waveFile.Close();
        let Some(wfx) = waveFile.m_wfx else {
            crate::dsutil::output::audio_debug(format_args!(
                "LoadBgm({path}): missing WAVEFORMATEX ({resolved_path})"
            ));
            return ZunResult::ZunError;
        };
        let (blockAlign, numSamplesPerSec) = (wfx.nBlockAlign as DWORD, wfx.nSamplesPerSec);
        if blockAlign == 0 {
            crate::dsutil::output::audio_debug(format_args!(
                "LoadBgm({path}): invalid block alignment ({resolved_path})"
            ));
            return ZunResult::ZunError;
        }
        let mut notifySize = numSamplesPerSec
            .wrapping_mul(BACKGROUND_MUSIC_STREAM_SECONDS)
            .wrapping_mul(blockAlign)
            / BACKGROUND_MUSIC_STREAM_NOTIFICATIONS;
        notifySize -= notifySize % blockAlign;

        // TODO(port): no real event or streaming thread.
        self.backgroundMusicUpdateEvent = dev::create_event(ptr::null(), FALSE, FALSE, ptr::null());
        dev::bgm_thread_continue();
        self.backgroundMusicThreadHandle =
            dev::create_event(ptr::null(), FALSE, FALSE, ptr::null());
        self.backgroundMusicThreadId = 1;

        let res = match self.manager.as_deref_mut() {
            Some(manager) => manager.CreateStreaming(
                &mut self.backgroundMusic,
                &resolved_path,
                DSBCAPS_GETCURRENTPOSITION2 | DSBCAPS_CTRLPOSITIONNOTIFY,
                GUID::default(),
                BACKGROUND_MUSIC_STREAM_NOTIFICATIONS,
                notifySize,
                self.backgroundMusicUpdateEvent,
            ),
            None => return ZunResult::ZunError,
        };
        if failed(res) {
            crate::dsutil::output::audio_debug(format_args!(
                "LoadBgm({path}): CreateStreaming failed for {resolved_path} (hr={res:#x})"
            ));
            dev::debug(dev::TH_ERR_SOUNDPLAYER_FAILED_TO_CREATE_BGM_SOUND_BUFFER);
            return ZunResult::ZunError;
        }
        crate::dsutil::output::audio_debug(format_args!(
            "LoadBgm({path}): streaming buffer created for {resolved_path} rate={numSamplesPerSec} block_align={blockAlign}"
        ));
        dev::debug("comp\n");
        ZunResult::ZunSuccess
    }

    /// `SoundPlayer::LoadBgmLoop(const char *path)`
    pub fn LoadBgmLoop(&mut self, path: &str) -> ZunResult {
        if self.manager.is_none() {
            return ZunResult::ZunError;
        }
        if dev::supervisor(|s| s.cfg.play_sounds) == 0 {
            crate::dsutil::output::audio_debug(format_args!(
                "LoadBgmLoop({path}): skipped because SFX/BGM are disabled in config"
            ));
            return ZunResult::ZunError;
        }
        if self.backgroundMusic.is_none() {
            crate::dsutil::output::audio_debug(format_args!(
                "LoadBgmLoop({path}): no BGM streaming buffer loaded"
            ));
            return ZunResult::ZunError;
        }
        let bytes = match crate::core::file_system::open_path(path, FALSE) {
            Some(bytes) => bytes,
            None => {
                crate::dsutil::output::audio_debug(format_args!(
                    "LoadBgmLoop({path}): .pos file not found"
                ));
                return ZunResult::ZunError;
            }
        };
        if bytes.len() < std::mem::size_of::<PosFile>() {
            crate::dsutil::output::audio_debug(format_args!(
                "LoadBgmLoop({path}): .pos file too short ({} bytes)",
                bytes.len()
            ));
            return ZunResult::ZunError;
        }
        let loop_start = i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        let loop_end = i32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
        crate::dsutil::output::audio_debug(format_args!(
            "LoadBgmLoop({path}): loop points {loop_start}..{loop_end}"
        ));
        crate::dsutil::output::set_bgm_loop(loop_start, loop_end);
        let Some(bgm) = self.backgroundMusic.as_deref_mut() else {
            return ZunResult::ZunError;
        };
        let Some(bgmFile) = bgm.base.GetWaveFile() else {
            return ZunResult::ZunError;
        };
        bgmFile.SetLoopPoints(loop_start.wrapping_mul(4), loop_end.wrapping_mul(4));
        ZunResult::ZunSuccess
    }

    /// `SoundPlayer::PlayBgm(BOOL isLooping)`
    pub fn PlayBgm(&mut self, isLooping: crate::common::BOOL) -> ZunResult {
        crate::dsutil::output::audio_debug(format_args!(
            "PlayBgm(looping={})",
            isLooping != FALSE
        ));
        dev::debug("play BGM\n");
        let Some(bgm) = self.backgroundMusic.as_deref_mut() else {
            crate::dsutil::output::audio_debug(format_args!(
                "PlayBgm: no BGM buffer loaded"
            ));
            return ZunResult::ZunError;
        };
        if failed(bgm.Reset()) {
            crate::dsutil::output::audio_debug(format_args!("PlayBgm: Reset failed"));
            return ZunResult::ZunError;
        }
        if failed(bgm.base.fill_buffer_slot(0, isLooping)) {
            crate::dsutil::output::audio_debug(format_args!(
                "PlayBgm: fill_buffer_slot failed"
            ));
            return ZunResult::ZunError;
        }
        if failed(bgm.base.Play(0, DSBPLAY_LOOPING)) {
            crate::dsutil::output::audio_debug(format_args!("PlayBgm: buffer Play failed"));
            return ZunResult::ZunError;
        }
        crate::dsutil::output::play_bgm(isLooping != FALSE);
        dev::debug("comp\n");
        self.isLooping = isLooping;
        ZunResult::ZunSuccess
    }

    /// `SoundPlayer::StopBgm()`
    pub fn StopBgm(&mut self) {
        crate::dsutil::output::audio_debug(format_args!("StopBgm"));
        crate::dsutil::output::stop_bgm();
        let Some(bgm) = self.backgroundMusic.as_deref_mut() else {
            return;
        };
        bgm.base.Stop();
        if !self.backgroundMusicThreadHandle.is_null() {
            dev::post_thread_message(self.backgroundMusicThreadId, dev::WM_QUIT, 0, 0);
            dev::debug("stop m_dwNotifyThreadID\n");
            dev::wait_for_single_object(self.backgroundMusicThreadHandle, dev::INFINITE);
            dev::debug("comp\n");
            dev::close_handle(self.backgroundMusicThreadHandle);
            dev::close_handle(self.backgroundMusicUpdateEvent);
            self.backgroundMusicThreadHandle = ptr::null_mut();
        }
        self.backgroundMusic = None;
        dev::debug("stop BGM\n");
    }

    /// `SoundPlayer::LoadSounds()`
    pub fn LoadSounds(&mut self) -> ZunResult {
        if self.manager.is_none() {
            return ZunResult::ZunError;
        } else if self.dsoundHdl.is_none() {
            return ZunResult::ZunSuccess;
        }
        self.soundBuffersToPlay.fill(SoundIdx::NoSound as i32);
        for (i, path) in G_SOUND_EFFECT_FILES.iter().enumerate() {
            if self.LoadSound(i, path) != ZunResult::ZunSuccess {
                crate::dsutil::output::audio_debug(format_args!(
                    "LoadSounds: failed to load SFX {i} ({path})"
                ));
                dev::log_error(
                    dev::TH_ERR_SOUNDPLAYER_FAILED_TO_LOAD_SOUND_FILE,
                    Some(path),
                );
                return ZunResult::ZunError;
            }
        }
        crate::dsutil::output::audio_debug(format_args!(
            "LoadSounds: loaded {} SFX clips",
            crate::dsutil::output::sfx_clip_count()
        ));
        let sound_effects = G_SOUND_EFFECTS;
        for (i, effect) in sound_effects.iter().enumerate() {
            let idx = effect.fileIdx as usize;
            if idx >= SOUND_EFFECT_COUNT || self.soundBuffers[idx].is_none() {
                continue;
            }
            let Some(ds) = self.dsoundHdl.as_deref() else {
                continue;
            };
            ds.duplicate_sound_buffer_box(
                self.soundBuffers[idx].as_deref(),
                &mut self.duplicateSoundBuffers[i],
            );
            if let Some(dup) = self.duplicateSoundBuffers[i].as_deref_mut() {
                dup.SetCurrentPosition(0);
                dup.SetVolume(effect.volume as i32);
            }
        }
        ZunResult::ZunSuccess
    }

    /// `SoundPlayer::QueueSound(i32 sound, i32 unused)`
    pub fn QueueSound(&mut self, sound: i32, _unused: i32) {
        // The original indexes `g_SoundEffects[sound]` unchecked; guard the
        // invalid ids (`NO_SOUND` included) instead of reading out of bounds.
        if sound < 0 || sound as usize >= G_SOUND_EFFECTS.len() {
            return;
        }
        let unk = G_SOUND_EFFECTS[sound as usize].unk;
        let mut i = 0usize;
        while i < SFX_QUEUE_LENGTH {
            let queued = self.soundBuffersToPlay[i];
            if !is_valid_sfx(queued) {
                break;
            }
            if queued == sound {
                return;
            }
            i += 1;
        }
        if i >= SFX_QUEUE_LENGTH {
            return;
        }
        self.soundBuffersToPlay[i] = sound;
        self.unk408[sound as usize] = unk as i32;
    }

    /// `SoundPlayer::PlayQueuedSounds()`
    pub fn PlayQueuedSounds(&mut self) {
        if self.manager.is_none() {
            return;
        }
        if dev::supervisor(|s| s.cfg.play_sounds) == 0 {
            return;
        }
        for slot in &mut self.soundBuffersToPlay {
            if !is_valid_sfx(*slot) {
                break;
            }
            let sndBufIdx = *slot as usize;
            *slot = SoundIdx::NoSound as i32;
            if sndBufIdx >= SOUND_EFFECT_COUNT {
                continue;
            }
            if let Some(buffer) = self.duplicateSoundBuffers[sndBufIdx].as_deref_mut() {
                if sndBufIdx < G_SOUND_EFFECTS.len() {
                    let eff = G_SOUND_EFFECTS[sndBufIdx];
                    if eff.fileIdx >= 0 {
                        crate::dsutil::output::play_sfx(eff.fileIdx as usize, eff.volume as i32);
                    }
                }
                buffer.Stop();
                buffer.SetCurrentPosition(0);
                buffer.Play(0, 0, 0);
            }
        }
    }

    /// `SoundPlayer::UpdateFades()`
    pub fn UpdateFades(&mut self) {
        if let Some(bgm) = self.backgroundMusic.as_deref_mut() {
            bgm.UpdateFadeOut();
        }
    }

    /// `SoundPlayer::FadeOut(float seconds)`
    pub fn FadeOutBgm(&mut self, seconds: f32) {
        crate::dsutil::output::audio_debug(format_args!("FadeOutBgm({seconds}s)"));
        crate::dsutil::output::fade_out_bgm(seconds);
        if let Some(bgm) = self.backgroundMusic.as_deref_mut() {
            bgm.StartFadeOut(seconds);
        }
    }
}

/// `static DWORD WINAPI SoundPlayer_BackgroundMusicPlayerThread(LPVOID)`
///
/// The shimmed message queue never signals an event, so a `WM_QUIT` request
/// (recorded by `post_thread_message`) is what ends the loop.
pub fn BgmNotificationProc(_lpThreadParameter: HANDLE) -> DWORD {
    let mut stopped = false;
    let looped: crate::common::BOOL = TRUE;
    // The original waits forever until `WM_QUIT`; the shimmed wait therefore
    // also checks the recorded quit request.
    while !stopped && !dev::bgm_thread_stop_requested() {
        let handles = [with_sound_player(|p| p.backgroundMusicUpdateEvent)];
        let waitObj = dev::msg_wait_for_multiple_objects(
            1,
            handles.as_ptr(),
            FALSE,
            dev::INFINITE,
            dev::QS_ALLEVENTS,
        );
        if with_sound_player(|p| p.backgroundMusic.is_none()) {
            stopped = true;
        }
        match waitObj {
            dev::WAIT_OBJECT_0 => {
                with_sound_player(|p| {
                    if let Some(bgm) = p.backgroundMusic.as_deref_mut() {
                        let _res = bgm.HandleWaveStreamNotification(looped);
                    }
                });
            }
            dev::WAIT_OBJECT_0_PLUS_1 => {
                let mut msg = crate::common::MSG::default();
                while dev::peek_message(&mut msg, ptr::null_mut(), 0, 0, crate::common::PM_REMOVE)
                    != 0
                {
                    if msg.message == dev::WM_QUIT {
                        stopped = true;
                    }
                }
            }
            _ => {}
        }
        if dev::bgm_thread_stop_requested() {
            stopped = true;
        }
    }
    0
}

// `static SoundPlayer g_SoundPlayer;`
thread_local! {
    static G_SOUND_PLAYER: std::cell::RefCell<SoundPlayer> =
        std::cell::RefCell::new(SoundPlayer::default());
}

/// Applies `f` to the global `g_SoundPlayer`.
pub fn with_sound_player<R>(f: impl FnOnce(&mut SoundPlayer) -> R) -> R {
    G_SOUND_PLAYER.with(|cell| f(&mut cell.borrow_mut()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sound_idx_discriminants_match_sound_effects() {
        assert_eq!(SoundIdx::NoSound as i32, -1);
        assert_eq!(SoundIdx::SoundShoot as i32, 0);
        assert_eq!(SoundIdx::SoundItemCollect as i32, 21);
        assert_eq!(SoundIdx::SoundExtend as i32, 28);
        assert_eq!(SoundIdx::SoundPowerup as i32, 31);
        assert_eq!(SoundIdx::SoundGraze as i32, 30);
    }

    #[test]
    fn sound_effect_data_layout_and_table() {
        assert_eq!(G_SOUND_EFFECTS.len(), 32);
        assert_eq!(
            G_SOUND_EFFECTS[0],
            SoundEffectData {
                fileIdx: 0,
                volume: -1500,
                unk: 0
            }
        );
        assert_eq!(
            G_SOUND_EFFECTS[21],
            SoundEffectData {
                fileIdx: 18,
                volume: -900,
                unk: 0
            }
        );
        assert_eq!(
            G_SOUND_EFFECTS[31],
            SoundEffectData {
                fileIdx: 25,
                volume: -1000,
                unk: 90
            }
        );
        assert_eq!(G_SOUND_EFFECT_FILES.len(), 26);
        assert_eq!(G_SOUND_EFFECT_FILES[0], "data/wav/plst00.wav");
        assert_eq!(G_SOUND_EFFECT_FILES[25], "data/wav/powerup.wav");
    }

    #[test]
    fn get_wav_format_data_skips_chunks_and_reports_size() {
        // RIFF cursor: 'JUNK'(4), then 'fmt '(16), then 'data'(8).
        let mut data = Vec::new();
        data.extend_from_slice(b"JUNK");
        data.extend_from_slice(&4u32.to_le_bytes());
        data.extend_from_slice(&[0xaa; 4]);
        data.extend_from_slice(b"fmt ");
        data.extend_from_slice(&16u32.to_le_bytes());
        data.extend_from_slice(&[0x11; 16]);
        data.extend_from_slice(b"data");
        data.extend_from_slice(&8u32.to_le_bytes());
        data.extend_from_slice(&[0x22; 8]);

        assert_eq!(get_wav_format_data(&data, b"JUNK", 60), Some((8, 4)));
        assert_eq!(get_wav_format_data(&data, b"fmt ", 52), Some((20, 16)));
        assert_eq!(get_wav_format_data(&data, b"data", 60), Some((44, 8)));
        assert_eq!(get_wav_format_data(&data, b"xxxx", 60), None);
        assert_eq!(get_wav_format_data(&data, b"fmt ", 0), None);
    }

    #[test]
    fn parse_waveformatex_decodes_every_field() {
        let mut raw = vec![0u8; 18];
        raw[0..2].copy_from_slice(&1u16.to_le_bytes());
        raw[2..4].copy_from_slice(&2u16.to_le_bytes());
        raw[4..8].copy_from_slice(&44100u32.to_le_bytes());
        raw[8..12].copy_from_slice(&176400u32.to_le_bytes());
        raw[12..14].copy_from_slice(&4u16.to_le_bytes());
        raw[14..16].copy_from_slice(&16u16.to_le_bytes());
        raw[16..18].copy_from_slice(&2u16.to_le_bytes());
        let wfx = parse_waveformatex(&raw).expect("18-byte WAVEFORMATEX");
        // Copy the packed fields out so `assert_eq!` does not take a reference
        // to a potentially unaligned field.
        let (tag, channels, rate, avg, align, bits, cb) = (
            wfx.wFormatTag,
            wfx.nChannels,
            wfx.nSamplesPerSec,
            wfx.nAvgBytesPerSec,
            wfx.nBlockAlign,
            wfx.wBitsPerSample,
            wfx.cbSize,
        );
        assert_eq!(tag, WAVE_FORMAT_PCM);
        assert_eq!(channels, 2);
        assert_eq!(rate, 44_100);
        assert_eq!(avg, 176_400);
        assert_eq!(align, 4);
        assert_eq!(bits, 16);
        assert_eq!(cb, 2);
        assert!(parse_waveformatex(&raw[..17]).is_none());
    }

    #[test]
    fn sound_player_default_initializes_queue_and_unk408() {
        let player = SoundPlayer::default();
        assert!(player.manager.is_none());
        assert!(player.unk408.iter().all(|&v| v == -1));
        assert!(player.soundBuffersToPlay.iter().all(|&v| v == 0));
        assert_eq!(player.soundBuffers.len(), SOUND_EFFECT_COUNT);
        assert_eq!(player.duplicateSoundBuffers.len(), SOUND_EFFECT_COUNT);
    }

    #[test]
    fn play_sound_id_queues_and_deduplicates() {
        let mut player = SoundPlayer::default();
        // `LoadSounds` fills the queue with NO_SOUND; the constructor
        // itself leaves it zeroed like `ZERO_MEMORY(this)`.
        player.soundBuffersToPlay.fill(SoundIdx::NoSound as i32);
        player.QueueSound(SoundIdx::SoundShoot as i32, 0);
        player.QueueSound(SoundIdx::SoundItemCollect as i32, 0);
        player.QueueSound(SoundIdx::SoundShoot as i32, 0);
        player.QueueSound(-1, 0);
        assert_eq!(player.soundBuffersToPlay[0], SoundIdx::SoundShoot as i32);
        assert_eq!(
            player.soundBuffersToPlay[1],
            SoundIdx::SoundItemCollect as i32
        );
        assert_eq!(player.soundBuffersToPlay[2], SoundIdx::NoSound as i32);
        assert_eq!(player.unk408[SoundIdx::SoundShoot as usize], 0);
        assert_eq!(player.unk408[SoundIdx::SoundItemCollect as usize], 0);
    }
}

}

pub use midi_output::*;
pub use shims::*;
pub use sound_player::*;
