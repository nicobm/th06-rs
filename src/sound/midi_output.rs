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

use crate::compat::{BOOL, DWORD, FALSE, TRUE, WORD};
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

use crate::compat::UINT;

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
