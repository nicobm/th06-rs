#![allow(non_snake_case)]
//! `SoundPlayer.hpp` / `SoundPlayer.cpp` for the 1.02h build.
//!
//! Field order and control flow follow the C++ source. The DirectSound side
//! uses the inert objects in [`crate::audio`]; the WAV parsing, sound-effect
//! table, SFX queue and mixing logic are fully ported.

use std::ffi::CString;
use std::ptr;

use crate::audio::dsound_shim::{
    safe_delete, safe_release, DSBCAPS_CTRLPOSITIONNOTIFY, DSBCAPS_CTRLVOLUME,
    DSBCAPS_GETCURRENTPOSITION2, DSBCAPS_GLOBALFOCUS, DSBCAPS_LOCSOFTWARE, DSBPLAY_LOOPING,
    DSBUFFERDESC, GUID, WAVEFORMATEX, WAVE_FORMAT_PCM,
};
use crate::audio::{CSoundManager, CStreamingSound, CWaveFile, WAVEFILE_READ};
use crate::compat::{c_void, failed, DWORD, FALSE, HANDLE, HWND, LPSTR, TRUE};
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
    pub dsoundHdl: crate::audio::LPDIRECTSOUND,
    /// `unreferenced_fields(0x4)` — possibly a primary sound buffer.
    pub unused_004: [u8; 4],
    pub soundBuffers: [crate::audio::LPDIRECTSOUNDBUFFER; SOUND_EFFECT_COUNT],
    pub duplicateSoundBuffers: [crate::audio::LPDIRECTSOUNDBUFFER; SOUND_EFFECT_COUNT],
    pub unk408: [i32; SOUND_EFFECT_COUNT],
    pub initSoundBuffer: crate::audio::LPDIRECTSOUNDBUFFER,
    pub gameWindow: HWND,
    pub manager: *mut CSoundManager,
    pub backgroundMusicThreadId: DWORD,
    pub backgroundMusicThreadHandle: HANDLE,
    /// `unreferenced_fields(0x4)`.
    pub unused_5f0: [u8; 4],
    pub soundBuffersToPlay: [i32; SFX_QUEUE_LENGTH],
    pub backgroundMusic: *mut CStreamingSound,
    pub backgroundMusicUpdateEvent: HANDLE,
    pub isLooping: crate::compat::BOOL,
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<SoundPlayer>() == 0x638);

impl Default for SoundPlayer {
    /// `SoundPlayer()` — `ZERO_MEMORY(this)` then `unk408[i] = -1`.
    fn default() -> Self {
        Self {
            dsoundHdl: ptr::null_mut(),
            unused_004: [0; 4],
            soundBuffers: [ptr::null_mut(); SOUND_EFFECT_COUNT],
            duplicateSoundBuffers: [ptr::null_mut(); SOUND_EFFECT_COUNT],
            unk408: [-1; SOUND_EFFECT_COUNT],
            initSoundBuffer: ptr::null_mut(),
            gameWindow: ptr::null_mut(),
            manager: ptr::null_mut(),
            backgroundMusicThreadId: 0,
            backgroundMusicThreadHandle: ptr::null_mut(),
            unused_5f0: [0; 4],
            soundBuffersToPlay: [SoundIdx::NoSound as i32; SFX_QUEUE_LENGTH],
            backgroundMusic: ptr::null_mut(),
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
    /// `SoundPlayer::InitializeDSound(HWND)`
    pub fn InitializeDSound(&mut self, game_window: HWND) -> ZunResult {
        self.manager = Box::into_raw(Box::new(CSoundManager::new()));

        // SAFETY: `manager` was just allocated and is dropped only in `Release`.
        let hr = unsafe { (*self.manager).Initialize(game_window, 2, 2, 44100, 16) };
        if failed(hr) {
            dev::log_error(dev::TH_ERR_SOUNDPLAYER_FAILED_TO_INITIALIZE_OBJECT, None);
            safe_delete(&mut self.manager);
            return ZunResult::ZunError;
        }
        // SAFETY: `Initialize` succeeded, so `m_pDS` is live.
        self.dsoundHdl = unsafe { (*self.manager).GetDirectSound() };

        self.backgroundMusicThreadHandle = ptr::null_mut();
        let mut bufDesc = DSBUFFERDESC::default();
        bufDesc.dwSize = std::mem::size_of::<DSBUFFERDESC>() as DWORD;
        bufDesc.dwFlags = DSBCAPS_GLOBALFOCUS | DSBCAPS_LOCSOFTWARE;
        bufDesc.dwBufferBytes = BACKGROUND_MUSIC_BUFFER_SIZE;
        let mut wavFormat = WAVEFORMATEX::default();
        wavFormat.cbSize = 0;
        wavFormat.wFormatTag = WAVE_FORMAT_PCM;
        wavFormat.nChannels = BACKGROUND_MUSIC_WAV_NUM_CHANNELS as u16;
        wavFormat.nSamplesPerSec = 44100;
        wavFormat.nAvgBytesPerSec = 176400;
        wavFormat.nBlockAlign = BACKGROUND_MUSIC_WAV_BLOCK_ALIGN as u16;
        wavFormat.wBitsPerSample = BACKGROUND_MUSIC_WAV_BITS_PER_SAMPLE as u16;
        bufDesc.lpwfxFormat = &mut wavFormat;

        if self.dsoundHdl.is_null() {
            return ZunResult::ZunError;
        }
        // SAFETY: `dsoundHdl` was checked above; the out param is a field.
        if failed(unsafe {
            (*self.dsoundHdl).CreateSoundBuffer(
                &bufDesc,
                &mut self.initSoundBuffer,
                ptr::null_mut(),
            )
        }) {
            return ZunResult::ZunError;
        }
        if self.initSoundBuffer.is_null() {
            return ZunResult::ZunError;
        }
        let mut audioBuffer1Start: *mut c_void = ptr::null_mut();
        let mut audioBuffer1Len: DWORD = 0;
        let mut audioBuffer2Start: *mut c_void = ptr::null_mut();
        let mut audioBuffer2Len: DWORD = 0;
        // SAFETY: the buffer was created above; all out params are locals.
        if failed(unsafe {
            (*self.initSoundBuffer).Lock(
                0,
                BACKGROUND_MUSIC_BUFFER_SIZE,
                &mut audioBuffer1Start,
                &mut audioBuffer1Len,
                &mut audioBuffer2Start,
                &mut audioBuffer2Len,
                0,
            )
        }) {
            return ZunResult::ZunError;
        }
        // SAFETY: the locked region is `BACKGROUND_MUSIC_BUFFER_SIZE` bytes.
        unsafe {
            ptr::write_bytes(
                audioBuffer1Start.cast::<u8>(),
                0,
                BACKGROUND_MUSIC_BUFFER_SIZE as usize,
            );
            (*self.initSoundBuffer).Unlock(
                audioBuffer1Start,
                audioBuffer1Len,
                audioBuffer2Start,
                audioBuffer2Len,
            );
            (*self.initSoundBuffer).Play(0, 0, DSBPLAY_LOOPING);
        }

        dev::set_timer(game_window, 0, 250, None);
        self.gameWindow = game_window;
        #[cfg(not(test))]
        crate::audio::output::init_mixer();
        dev::log_error(dev::TH_DBG_SOUNDPLAYER_INIT_SUCCESS, None);
        ZunResult::ZunSuccess
    }

    /// `SoundPlayer::Release()`
    pub fn Release(&mut self) -> ZunResult {
        crate::audio::output::stop_bgm();
        if self.manager.is_null() {
            return ZunResult::ZunSuccess;
        }
        for i in 0..SOUND_EFFECT_COUNT {
            safe_release(&mut self.duplicateSoundBuffers[i]);
            safe_release(&mut self.soundBuffers[i]);
        }
        dev::kill_timer(self.gameWindow, 1);
        self.StopBGM();
        self.dsoundHdl = ptr::null_mut();
        if !self.initSoundBuffer.is_null() {
            // SAFETY: slot was created in `InitializeDSound` and not yet freed.
            unsafe { (*self.initSoundBuffer).Stop() };
            safe_release(&mut self.initSoundBuffer);
        }
        safe_delete(&mut self.backgroundMusic);
        safe_delete(&mut self.manager);
        ZunResult::ZunSuccess
    }

    /// `SoundPlayer::LoadSound(i32 idx, const char *path)`
    pub fn LoadSound(&mut self, idx: usize, path: &str) -> ZunResult {
        if self.manager.is_null() || idx >= SOUND_EFFECT_COUNT {
            return ZunResult::ZunSuccess;
        }
        safe_release(&mut self.soundBuffers[idx]);

        let bytes = match crate::core::file_system::open_path(path, FALSE) {
            Some(bytes) => bytes,
            None => return ZunResult::ZunError,
        };
        crate::audio::output::store_sfx_wav(idx, &bytes);
        if bytes.len() < 12 || &bytes[0..4] != b"RIFF" {
            dev::log_error(dev::TH_ERR_NOT_A_WAV_FILE_A, Some(path));
            return ZunResult::ZunError;
        }
        let file_size = i32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
        if &bytes[8..12] != b"WAVE" {
            dev::log_error(dev::TH_ERR_NOT_A_WAV_FILE_B, Some(path));
            return ZunResult::ZunError;
        }
        let cursor = &bytes[12..];
        let remaining = file_size.wrapping_sub(12);
        let (fmt_offset, _fmt_size) = match get_wav_format_data(cursor, b"fmt ", remaining) {
            Some(v) => v,
            None => {
                dev::log_error(dev::TH_ERR_NOT_A_WAV_FILE_B, Some(path));
                return ZunResult::ZunError;
            }
        };
        let wavData = match parse_waveformatex(cursor.get(fmt_offset..).unwrap_or(&[])) {
            Some(wav) => wav,
            None => {
                dev::log_error(dev::TH_ERR_NOT_A_WAV_FILE_B, Some(path));
                return ZunResult::ZunError;
            }
        };
        let (data_offset, format_size) = match get_wav_format_data(cursor, b"data", remaining) {
            Some(v) => v,
            None => {
                dev::log_error(dev::TH_ERR_NOT_A_WAV_FILE_B, Some(path));
                return ZunResult::ZunError;
            }
        };
        let wav_bytes = cursor
            .get(data_offset..data_offset + format_size)
            .unwrap_or(&[]);

        let mut dsBuffer = DSBUFFERDESC::default();
        dsBuffer.dwSize = std::mem::size_of::<DSBUFFERDESC>() as DWORD;
        dsBuffer.dwFlags = DSBCAPS_GLOBALFOCUS | DSBCAPS_CTRLVOLUME | DSBCAPS_LOCSOFTWARE;
        dsBuffer.dwBufferBytes = format_size as DWORD;
        dsBuffer.lpwfxFormat = &wavData as *const WAVEFORMATEX as *mut WAVEFORMATEX;

        if self.dsoundHdl.is_null() {
            return ZunResult::ZunError;
        }
        // SAFETY: `dsoundHdl` was checked above; the out param is an owned slot.
        let hr = unsafe {
            (*self.dsoundHdl).CreateSoundBuffer(
                &dsBuffer,
                &mut self.soundBuffers[idx],
                ptr::null_mut(),
            )
        };
        if failed(hr) || self.soundBuffers[idx].is_null() {
            return ZunResult::ZunError;
        }
        let mut audioPtr1: *mut c_void = ptr::null_mut();
        let mut audioSize1: DWORD = 0;
        let mut audioPtr2: *mut c_void = ptr::null_mut();
        let mut audioSize2: DWORD = 0;
        // SAFETY: the buffer was just created; all out params are locals.
        if failed(unsafe {
            (*self.soundBuffers[idx]).Lock(
                0,
                format_size as DWORD,
                &mut audioPtr1,
                &mut audioSize1,
                &mut audioPtr2,
                &mut audioSize2,
                0,
            )
        }) {
            return ZunResult::ZunError;
        }
        // SAFETY: `audioPtr1`/`audioPtr2` point into the locked region with
        // `audioSize1`/`audioSize2` writable bytes; `wav_bytes` is the file data.
        unsafe {
            if !audioPtr1.is_null() {
                let n = (audioSize1 as usize).min(wav_bytes.len());
                ptr::copy_nonoverlapping(wav_bytes.as_ptr(), audioPtr1.cast::<u8>(), n);
            }
            if audioSize2 != 0 && !audioPtr2.is_null() {
                let tail = wav_bytes.get(audioSize1 as usize..).unwrap_or(&[]);
                let n = (audioSize2 as usize).min(tail.len());
                ptr::copy_nonoverlapping(tail.as_ptr(), audioPtr2.cast::<u8>(), n);
            }
            (*self.soundBuffers[idx]).Unlock(audioPtr1, audioSize1, audioPtr2, audioSize2);
        }
        ZunResult::ZunSuccess
    }

    /// `SoundPlayer::LoadWav(char *path)`
    pub fn LoadWav(&mut self, path: &str) -> ZunResult {
        if self.manager.is_null() {
            return ZunResult::ZunError;
        }
        if dev::supervisor(|s| s.cfg.play_sounds) == 0 {
            return ZunResult::ZunError;
        }
        if self.dsoundHdl.is_null() {
            return ZunResult::ZunError;
        }
        self.StopBGM();
        dev::debug("load BGM\n");

        let resolved_path = crate::assets::resolve_path(path)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.to_owned());
        let _ = crate::audio::output::load_bgm_wav(&resolved_path);

        let path_c = match CString::new(resolved_path.as_str()) {
            Ok(p) => p,
            Err(_) => return ZunResult::ZunError,
        };
        let mut waveFile = CWaveFile::new();
        // `path_c` is a valid NUL-terminated string for the duration of the
        // call; `pwfx` is null on the READ path in the original.
        let res = waveFile.Open(path_c.as_ptr() as LPSTR, ptr::null_mut(), WAVEFILE_READ);
        if failed(res) {
            dev::debug("error : wav file load error %s\n");
            waveFile.Close();
            return ZunResult::ZunError;
        }
        if waveFile.GetSize() == 0 {
            waveFile.Close();
            return ZunResult::ZunError;
        }
        // TODO(port): 100ms `timeGetTime()` wait in 1.01/1.02h; no timers.
        waveFile.Close();
        // SAFETY: `Open` filled `m_pwfx` on success; `CWaveFile` keeps it alive
        // until the end of this function.
        let (blockAlign, numSamplesPerSec) = unsafe {
            let wfx = waveFile.m_pwfx;
            if wfx.is_null() {
                return ZunResult::ZunError;
            }
            ((*wfx).nBlockAlign as DWORD, (*wfx).nSamplesPerSec)
        };
        if blockAlign == 0 {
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

        // SAFETY: `manager` is live (checked above) and `path_c` outlives the
        // call; `CreateStreaming` takes over the event handle.
        let res = unsafe {
            (*self.manager).CreateStreaming(
                &mut self.backgroundMusic,
                path_c.as_ptr() as LPSTR,
                DSBCAPS_GETCURRENTPOSITION2 | DSBCAPS_CTRLPOSITIONNOTIFY,
                GUID::default(),
                BACKGROUND_MUSIC_STREAM_NOTIFICATIONS,
                notifySize,
                self.backgroundMusicUpdateEvent,
            )
        };
        if failed(res) {
            dev::debug(dev::TH_ERR_SOUNDPLAYER_FAILED_TO_CREATE_BGM_SOUND_BUFFER);
            return ZunResult::ZunError;
        }
        dev::debug("comp\n");
        ZunResult::ZunSuccess
    }

    /// `SoundPlayer::LoadPos(const char *path)`
    pub fn LoadPos(&mut self, path: &str) -> ZunResult {
        if self.manager.is_null() {
            return ZunResult::ZunError;
        }
        if dev::supervisor(|s| s.cfg.play_sounds) == 0 {
            return ZunResult::ZunError;
        }
        if self.backgroundMusic.is_null() {
            return ZunResult::ZunError;
        }
        let bytes = match crate::core::file_system::open_path(path, FALSE) {
            Some(bytes) => bytes,
            None => return ZunResult::ZunError,
        };
        if bytes.len() < std::mem::size_of::<PosFile>() {
            return ZunResult::ZunError;
        }
        let loop_start = i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        let loop_end = i32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
        crate::audio::output::set_bgm_loop(loop_start, loop_end);
        // SAFETY: `backgroundMusic` was checked above; `GetWaveFile` returns
        // the `CWaveFile` owned by that streaming sound.
        let bgmFile = unsafe { (*self.backgroundMusic).base.GetWaveFile() };
        if bgmFile.is_null() {
            return ZunResult::ZunError;
        }
        // SAFETY: the wave file belongs to the live streaming sound.
        unsafe { (*bgmFile).SetLoopPoints(loop_start.wrapping_mul(4), loop_end.wrapping_mul(4)) };
        ZunResult::ZunSuccess
    }

    /// `SoundPlayer::PlayBGM(BOOL isLooping)`
    pub fn PlayBGM(&mut self, isLooping: crate::compat::BOOL) -> ZunResult {
        dev::debug("play BGM\n");
        if self.backgroundMusic.is_null() {
            return ZunResult::ZunError;
        }
        // SAFETY: `backgroundMusic` was checked above.
        if failed(unsafe { (*self.backgroundMusic).Reset() }) {
            return ZunResult::ZunError;
        }
        // SAFETY: slot 0 of a live `CStreamingSound`.
        let buffer = unsafe { (*self.backgroundMusic).base.GetBuffer(0) };
        if failed(unsafe {
            (*self.backgroundMusic)
                .base
                .FillBufferWithSound(buffer, isLooping)
        }) {
            return ZunResult::ZunError;
        }
        if failed(unsafe { (*self.backgroundMusic).base.Play(0, DSBPLAY_LOOPING) }) {
            return ZunResult::ZunError;
        }
        crate::audio::output::play_bgm(isLooping != FALSE);
        dev::debug("comp\n");
        self.isLooping = isLooping;
        ZunResult::ZunSuccess
    }

    /// `SoundPlayer::StopBGM()`
    pub fn StopBGM(&mut self) {
        crate::audio::output::stop_bgm();
        if self.backgroundMusic.is_null() {
            return;
        }
        // SAFETY: `backgroundMusic` owns the streaming buffer.
        unsafe { (*self.backgroundMusic).base.Stop() };
        if !self.backgroundMusicThreadHandle.is_null() {
            dev::post_thread_message(self.backgroundMusicThreadId, dev::WM_QUIT, 0, 0);
            dev::debug("stop m_dwNotifyThreadID\n");
            dev::wait_for_single_object(self.backgroundMusicThreadHandle, dev::INFINITE);
            dev::debug("comp\n");
            dev::close_handle(self.backgroundMusicThreadHandle);
            dev::close_handle(self.backgroundMusicUpdateEvent);
            self.backgroundMusicThreadHandle = ptr::null_mut();
        }
        safe_delete(&mut self.backgroundMusic);
        dev::debug("stop BGM\n");
    }

    /// `SoundPlayer::InitSoundBuffers()`
    pub fn InitSoundBuffers(&mut self) -> ZunResult {
        if self.manager.is_null() {
            return ZunResult::ZunError;
        } else if self.dsoundHdl.is_null() {
            return ZunResult::ZunSuccess;
        }
        for slot in &mut self.soundBuffersToPlay {
            *slot = SoundIdx::NoSound as i32;
        }
        for (i, path) in G_SOUND_EFFECT_FILES.iter().enumerate() {
            if self.LoadSound(i, path) != ZunResult::ZunSuccess {
                dev::log_error(
                    dev::TH_ERR_SOUNDPLAYER_FAILED_TO_LOAD_SOUND_FILE,
                    Some(path),
                );
                return ZunResult::ZunError;
            }
        }
        let sound_effects = G_SOUND_EFFECTS;
        for (i, effect) in sound_effects.iter().enumerate() {
            let idx = effect.fileIdx as usize;
            if idx >= SOUND_EFFECT_COUNT || self.soundBuffers[idx].is_null() {
                continue;
            }
            // SAFETY: `dsoundHdl` was checked and both slots are owned here.
            unsafe {
                (*self.dsoundHdl).DuplicateSoundBuffer(
                    self.soundBuffers[idx],
                    &mut self.duplicateSoundBuffers[i],
                );
                if !self.duplicateSoundBuffers[i].is_null() {
                    (*self.duplicateSoundBuffers[i]).SetCurrentPosition(0);
                    (*self.duplicateSoundBuffers[i]).SetVolume(effect.volume as i32);
                }
            }
        }
        ZunResult::ZunSuccess
    }

    /// `SoundPlayer::PlaySoundId(i32 sound, i32 unused)`
    pub fn PlaySoundId(&mut self, sound: i32, _unused: i32) {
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

    /// `SoundPlayer::PlaySounds()`
    pub fn PlaySounds(&mut self) {
        if self.manager.is_null() {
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
            if sndBufIdx < G_SOUND_EFFECTS.len() {
                let eff = G_SOUND_EFFECTS[sndBufIdx];
                if eff.fileIdx >= 0 {
                    crate::audio::output::play_sfx(eff.fileIdx as usize, eff.volume as i32);
                }
            }
            if self.duplicateSoundBuffers[sndBufIdx].is_null() {
                continue;
            }
            // SAFETY: the slot was checked above and is owned by this player.
            unsafe {
                let buffer = self.duplicateSoundBuffers[sndBufIdx];
                (*buffer).Stop();
                (*buffer).SetCurrentPosition(0);
                (*buffer).Play(0, 0, 0);
            }
        }
    }

    /// `SoundPlayer::UpdateFades()`
    pub fn UpdateFades(&mut self) {
        // SAFETY: `backgroundMusic` may be null; checked before dereference.
        unsafe {
            if !self.backgroundMusic.is_null() {
                (*self.backgroundMusic).UpdateFadeOut();
            }
        }
    }

    /// `SoundPlayer::FadeOut(float seconds)`
    pub fn FadeOut(&mut self, seconds: f32) {
        crate::audio::output::fade_out_bgm(seconds);
        // SAFETY: see `UpdateFades`.
        unsafe {
            if !self.backgroundMusic.is_null() {
                (*self.backgroundMusic).StartFadeOut(seconds);
            }
        }
    }
}

/// `static DWORD WINAPI SoundPlayer_BackgroundMusicPlayerThread(LPVOID)`
///
/// The shimmed message queue never signals an event, so a `WM_QUIT` request
/// (recorded by `post_thread_message`) is what ends the loop.
pub fn sound_player_background_music_player_thread(_lpThreadParameter: HANDLE) -> DWORD {
    let mut stopped = false;
    let looped: crate::compat::BOOL = TRUE;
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
        if with_sound_player(|p| p.backgroundMusic.is_null()) {
            stopped = true;
        }
        match waitObj {
            dev::WAIT_OBJECT_0 => {
                with_sound_player(|p| {
                    if !p.backgroundMusic.is_null() {
                        // SAFETY: checked above; the streaming sound is live.
                        let _res =
                            unsafe { (*p.backgroundMusic).HandleWaveStreamNotification(looped) };
                    }
                });
            }
            dev::WAIT_OBJECT_0_PLUS_1 => {
                let mut msg: crate::compat::MSG = unsafe { std::mem::zeroed() };
                while dev::peek_message(&mut msg, ptr::null_mut(), 0, 0, crate::compat::PM_REMOVE)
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
    static G_SOUND_PLAYER: std::cell::UnsafeCell<SoundPlayer> =
        std::cell::UnsafeCell::new(SoundPlayer::default());
}

/// Applies `f` to the global `g_SoundPlayer`.
pub fn with_sound_player<R>(f: impl FnOnce(&mut SoundPlayer) -> R) -> R {
    // SAFETY: single-threaded game session; allows re-entrant manager access.
    G_SOUND_PLAYER.with(|cell| f(unsafe { &mut *cell.get() }))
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
        assert!(player.manager.is_null());
        assert!(player.unk408.iter().all(|&v| v == -1));
        assert!(player
            .soundBuffersToPlay
            .iter()
            .all(|&v| v == SoundIdx::NoSound as i32));
        assert_eq!(player.soundBuffers.len(), SOUND_EFFECT_COUNT);
        assert_eq!(player.duplicateSoundBuffers.len(), SOUND_EFFECT_COUNT);
    }

    #[test]
    fn play_sound_id_queues_and_deduplicates() {
        let mut player = SoundPlayer::default();
        player.PlaySoundId(SoundIdx::SoundShoot as i32, 0);
        player.PlaySoundId(SoundIdx::SoundItemCollect as i32, 0);
        player.PlaySoundId(SoundIdx::SoundShoot as i32, 0);
        player.PlaySoundId(-1, 0);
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
