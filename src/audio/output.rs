//! Real audio output via runtime `dlopen("libasound.so.2")`.
//!
//! 100% pure Rust with **zero** build-time ALSA `-devel` headers or `pkg-config`
//! dependencies: `libasound.so.2` is loaded dynamically at runtime when
//! available, matching `winit`'s `wayland-dlopen` design.
//!
//! Provides both the blocking `play_pcm_i16` / `play_asset_sfx` helpers used
//! by `agent_tools/play_sfx.rs` and a real-time stereo mixer used by
//! [`crate::sound::sound_player::SoundPlayer`] for BGM (`.wav` + `.pos` loop
//! points and fade-out) and polyphonic SFX.

use std::ffi::{c_char, c_int, c_long, c_uint, c_ulong, c_void, CString};
use std::ptr;
use std::sync::{Arc, Mutex, OnceLock};

use libloading::Library;

const MAX_SFX_SLOTS: usize = 32;
const MAX_ACTIVE_SFX_VOICES: usize = 32;
const MIXER_SAMPLE_RATE: u32 = 44_100;
const CHUNK_FRAMES: usize = 512;

// Exact constants from `<alsa/pcm.h>`.
const SND_PCM_STREAM_PLAYBACK: c_int = 0;
const SND_PCM_ACCESS_RW_INTERLEAVED: c_int = 3;
const SND_PCM_FORMAT_S16_LE: c_int = 2;

type SndPcmOpenFn = unsafe extern "C" fn(*mut *mut c_void, *const c_char, c_int, c_int) -> c_int;
type SndPcmSetParamsFn =
    unsafe extern "C" fn(*mut c_void, c_int, c_int, c_uint, c_uint, c_int, c_uint) -> c_int;
type SndPcmWriteiFn = unsafe extern "C" fn(*mut c_void, *const c_void, c_ulong) -> c_long;
type SndPcmRecoverFn = unsafe extern "C" fn(*mut c_void, c_int, c_int) -> c_int;
type SndPcmDrainFn = unsafe extern "C" fn(*mut c_void) -> c_int;
type SndPcmCloseFn = unsafe extern "C" fn(*mut c_void) -> c_int;

struct AlsaLib {
    _lib: Library,
    open: SndPcmOpenFn,
    set_params: SndPcmSetParamsFn,
    writei: SndPcmWriteiFn,
    recover: SndPcmRecoverFn,
    drain: SndPcmDrainFn,
    close: SndPcmCloseFn,
}

// SAFETY: loaded symbols live inside `_lib`, which is kept alive for the
// lifetime of the process inside `ALSA_LIB`. All calls use thread-safe ALSA
// handles owned by a single stream or guarded here.
unsafe impl Send for AlsaLib {}
unsafe impl Sync for AlsaLib {}

impl AlsaLib {
    fn load() -> Option<Self> {
        // SAFETY: opening the standard Linux ALSA runtime shared library.
        unsafe {
            let lib = Library::new("libasound.so.2")
                .or_else(|_| Library::new("libasound.so"))
                .ok()?;
            let open = *lib.get::<SndPcmOpenFn>(b"snd_pcm_open\0").ok()?;
            let set_params = *lib.get::<SndPcmSetParamsFn>(b"snd_pcm_set_params\0").ok()?;
            let writei = *lib.get::<SndPcmWriteiFn>(b"snd_pcm_writei\0").ok()?;
            let recover = *lib.get::<SndPcmRecoverFn>(b"snd_pcm_recover\0").ok()?;
            let drain = *lib.get::<SndPcmDrainFn>(b"snd_pcm_drain\0").ok()?;
            let close = *lib.get::<SndPcmCloseFn>(b"snd_pcm_close\0").ok()?;
            Some(Self {
                _lib: lib,
                open,
                set_params,
                writei,
                recover,
                drain,
                close,
            })
        }
    }
}

static ALSA_LIB: OnceLock<Option<AlsaLib>> = OnceLock::new();

fn alsa() -> Option<&'static AlsaLib> {
    ALSA_LIB.get_or_init(AlsaLib::load).as_ref()
}

struct AlsaPcm {
    alsa: &'static AlsaLib,
    handle: *mut c_void,
}

// SAFETY: an `AlsaPcm` owns its `snd_pcm_t*` handle exclusively and is only
// driven from the thread that moves it.
unsafe impl Send for AlsaPcm {}

impl AlsaPcm {
    fn open_default(sample_rate: u32, channels: u16, latency_us: u32) -> Result<Self, String> {
        let alsa = alsa().ok_or_else(|| "libasound.so.2 not available".to_owned())?;
        let name = CString::new("default").map_err(|e| e.to_string())?;
        let mut handle: *mut c_void = ptr::null_mut();
        // SAFETY: `handle` is an out-pointer and `name` is NUL-terminated.
        let rc = unsafe { (alsa.open)(&mut handle, name.as_ptr(), SND_PCM_STREAM_PLAYBACK, 0) };
        if rc < 0 || handle.is_null() {
            return Err(format!("snd_pcm_open failed with error {rc}"));
        }
        // SAFETY: `handle` was just opened successfully.
        let rc = unsafe {
            (alsa.set_params)(
                handle,
                SND_PCM_FORMAT_S16_LE,
                SND_PCM_ACCESS_RW_INTERLEAVED,
                c_uint::from(channels),
                sample_rate,
                1,
                latency_us,
            )
        };
        if rc < 0 {
            // SAFETY: close opened handle on configuration error.
            unsafe { (alsa.close)(handle) };
            return Err(format!("snd_pcm_set_params failed with error {rc}"));
        }
        Ok(Self { alsa, handle })
    }

    fn write_interleaved(&self, samples: &[i16], channels: usize) -> Result<(), c_int> {
        if channels == 0 {
            return Ok(());
        }
        let total_frames = samples.len() / channels;
        let mut offset = 0usize;
        while offset < total_frames {
            let ptr = samples[offset * channels..].as_ptr().cast::<c_void>();
            let remaining = (total_frames - offset) as c_ulong;
            // SAFETY: `ptr` stays valid for `remaining * channels` samples.
            let written = unsafe { (self.alsa.writei)(self.handle, ptr, remaining) };
            if written > 0 {
                offset += written as usize;
            } else if written == 0 {
                break;
            } else {
                // SAFETY: recover from underrun or suspend before retrying.
                let rec = unsafe { (self.alsa.recover)(self.handle, written as c_int, 1) };
                if rec < 0 {
                    return Err(rec);
                }
            }
        }
        Ok(())
    }

    fn drain(&self) {
        // SAFETY: `self.handle` is live until `Drop`.
        unsafe {
            (self.alsa.drain)(self.handle);
        }
    }
}

impl Drop for AlsaPcm {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            // SAFETY: `self.handle` is owned exclusively by this struct.
            unsafe {
                (self.alsa.close)(self.handle);
            }
            self.handle = ptr::null_mut();
        }
    }
}

/// Plays interleaved 16-bit PCM and blocks until the buffer ends.
pub fn play_pcm_i16(samples: &[i16], sample_rate: u32, channels: u16) -> Result<(), String> {
    if samples.is_empty() || sample_rate == 0 || channels == 0 {
        return Ok(());
    }
    let pcm = AlsaPcm::open_default(sample_rate, channels, 50_000)?;
    pcm.write_interleaved(samples, usize::from(channels))
        .map_err(|rc| format!("snd_pcm_writei failed with error {rc}"))?;
    pcm.drain();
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
            .chunks_exact(2)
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

struct MixerState {
    output_rate: u32,
    bgm: BgmState,
    sfx_clips: [Option<StereoClip>; MAX_SFX_SLOTS],
    voices: Vec<SfxVoice>,
}

impl MixerState {
    fn new(output_rate: u32) -> Self {
        Self {
            output_rate: output_rate.max(8000),
            bgm: BgmState::default(),
            sfx_clips: [const { None }; MAX_SFX_SLOTS],
            voices: Vec::with_capacity(MAX_ACTIVE_SFX_VOICES),
        }
    }

    fn mix_stereo_frame(&mut self) -> (f32, f32) {
        let mut out_l = 0.0f32;
        let mut out_r = 0.0f32;
        let out_rate = f64::from(self.output_rate.max(8000));

        if self.bgm.playing {
            if let Some(clip) = &self.bgm.clip {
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

        (out_l.clamp(-1.0, 1.0), out_r.clamp(-1.0, 1.0))
    }
}

struct AudioEngine {
    mixer: Arc<Mutex<MixerState>>,
}

static ENGINE: OnceLock<AudioEngine> = OnceLock::new();

fn start_alsa_thread(mixer: Arc<Mutex<MixerState>>) {
    if cfg!(test) || std::env::var_os("TH06_NO_AUDIO").is_some() {
        return;
    }
    let Ok(pcm) = AlsaPcm::open_default(MIXER_SAMPLE_RATE, 2, 40_000) else {
        return;
    };
    let _ = std::thread::Builder::new()
        .name("th06-audio".to_owned())
        .spawn(move || {
            let mut buf = [0i16; CHUNK_FRAMES * 2];
            loop {
                if let Ok(mut guard) = mixer.lock() {
                    for frame in buf.chunks_exact_mut(2) {
                        let (l, r) = guard.mix_stereo_frame();
                        frame[0] = (l * 32767.0) as i16;
                        frame[1] = (r * 32767.0) as i16;
                    }
                } else {
                    buf.fill(0);
                }
                if pcm.write_interleaved(&buf, 2).is_err() {
                    break;
                }
            }
        });
}

fn engine() -> &'static AudioEngine {
    ENGINE.get_or_init(|| {
        let mixer = Arc::new(Mutex::new(MixerState::new(MIXER_SAMPLE_RATE)));
        start_alsa_thread(Arc::clone(&mixer));
        AudioEngine { mixer }
    })
}

/// Starts the background non-blocking runtime-ALSA mixer thread (idempotent).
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
        return false;
    };
    let Some(clip) = StereoClip::from_wav_bytes(&bytes) else {
        return false;
    };
    let frames = clip.frames;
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
    true
}

/// Installs `.pos` loop sample-frame points for the staged BGM track.
pub fn set_bgm_loop(loop_start_frames: i32, loop_end_frames: i32) {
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
    }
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
        }
    }
}

/// Stops BGM playback immediately.
pub fn stop_bgm() {
    if let Some(eng) = ENGINE.get() {
        if let Ok(mut guard) = eng.mixer.lock() {
            guard.bgm.playing = false;
            guard.bgm.fade_step_per_sample = 0.0;
        }
    }
}

/// Smoothly fades out BGM over `seconds`.
pub fn fade_out_bgm(seconds: f32) {
    if let Some(eng) = ENGINE.get() {
        if let Ok(mut guard) = eng.mixer.lock() {
            if guard.bgm.playing {
                if seconds <= 0.0 {
                    guard.bgm.playing = false;
                    guard.bgm.gain = 0.0;
                } else {
                    let samples = (f64::from(seconds) * f64::from(guard.output_rate)).max(1.0);
                    guard.bgm.fade_step_per_sample = (guard.bgm.gain as f64 / samples) as f32;
                }
            }
        }
    }
}

/// Decodes and caches a WAV sound effect in slot `file_idx`.
pub fn store_sfx_wav(file_idx: usize, wav_bytes: &[u8]) {
    if file_idx >= MAX_SFX_SLOTS {
        return;
    }
    let Some(clip) = StereoClip::from_wav_bytes(wav_bytes) else {
        return;
    };
    if let Ok(mut guard) = engine().mixer.lock() {
        guard.sfx_clips[file_idx] = Some(clip);
    }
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
        let clip = StereoClip::from_wav_bytes(&wav).unwrap();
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
}
