//! Real audio output via `cpal`. Pure Rust; on Linux it links ALSA
//! dynamically (no compiler or build tools are needed).
//!
//! Provides both the blocking `play_pcm_i16` / `play_asset_sfx` helpers used
//! by `agent_tools/play_sfx.rs` and a real-time, non-blocking stereo mixer used
//! by [`crate::sound::sound_player::SoundPlayer`] for BGM (`.wav` + `.pos` loop
//! points and fade-out) and polyphonic SFX.

use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, SampleFormat, StreamConfig};

const MAX_SFX_SLOTS: usize = 32;
const MAX_ACTIVE_SFX_VOICES: usize = 32;

/// Plays interleaved 16-bit PCM and blocks until the buffer ends.
pub fn play_pcm_i16(samples: &[i16], sample_rate: u32, channels: u16) -> Result<(), String> {
    let device = cpal::default_host()
        .default_output_device()
        .ok_or_else(|| "no default output device".to_owned())?;
    let config = StreamConfig {
        channels,
        sample_rate,
        buffer_size: BufferSize::Default,
    };
    let seconds = samples.len() as f64 / (sample_rate as f64 * channels as f64);
    let owned = samples.to_vec();
    let mut cursor = owned.into_iter();
    let stream = device
        .build_output_stream(
            config,
            move |data: &mut [i16], _| {
                for sample in data {
                    *sample = cursor.next().unwrap_or(0);
                }
            },
            |error| eprintln!("audio stream error: {error}"),
            None,
        )
        .map_err(|error| format!("build output stream: {error}"))?;
    stream
        .play()
        .map_err(|error| format!("start output stream: {error}"))?;
    std::thread::sleep(Duration::from_secs_f64(seconds));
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
    _stream: Option<cpal::Stream>,
}

// SAFETY: `cpal::Stream` is kept alive inside `OnceLock`; all mutations happen
// via `mixer: Arc<Mutex<MixerState>>`. On Linux/ALSA `Stream` is `!Send` on some
// cpal versions, though in 0.18 it is `Send + Sync` — wrap defensively only if needed.
static ENGINE: OnceLock<AudioEngine> = OnceLock::new();

fn build_mixer_stream(mixer: Arc<Mutex<MixerState>>) -> Option<(u32, cpal::Stream)> {
    if cfg!(test) || std::env::var_os("TH06_NO_AUDIO").is_some() {
        return None;
    }
    let device = cpal::default_host().default_output_device()?;
    let supported = device.default_output_config().ok()?;
    let channels = supported.channels();
    let sample_rate = supported.sample_rate();
    let sample_format = supported.sample_format();
    let config = StreamConfig {
        channels,
        sample_rate,
        buffer_size: BufferSize::Default,
    };
    let ch = usize::from(channels.max(1));
    let m_f32 = Arc::clone(&mixer);
    let m_i16 = Arc::clone(&mixer);
    let m_u16 = Arc::clone(&mixer);

    let stream = match sample_format {
        SampleFormat::F32 => device.build_output_stream(
            config,
            move |data: &mut [f32], _| {
                if let Ok(mut guard) = m_f32.try_lock() {
                    for frame in data.chunks_mut(ch) {
                        let (l, r) = guard.mix_stereo_frame();
                        frame[0] = l;
                        if ch > 1 {
                            frame[1] = r;
                            for extra in &mut frame[2..] {
                                *extra = 0.0;
                            }
                        }
                    }
                } else {
                    data.fill(0.0);
                }
            },
            |err| eprintln!("th06 audio error: {err}"),
            None,
        ),
        SampleFormat::I16 => device.build_output_stream(
            config,
            move |data: &mut [i16], _| {
                if let Ok(mut guard) = m_i16.try_lock() {
                    for frame in data.chunks_mut(ch) {
                        let (l, r) = guard.mix_stereo_frame();
                        frame[0] = (l * 32767.0) as i16;
                        if ch > 1 {
                            frame[1] = (r * 32767.0) as i16;
                            for extra in &mut frame[2..] {
                                *extra = 0;
                            }
                        }
                    }
                } else {
                    data.fill(0);
                }
            },
            |err| eprintln!("th06 audio error: {err}"),
            None,
        ),
        SampleFormat::U16 => device.build_output_stream(
            config,
            move |data: &mut [u16], _| {
                if let Ok(mut guard) = m_u16.try_lock() {
                    for frame in data.chunks_mut(ch) {
                        let (l, r) = guard.mix_stereo_frame();
                        frame[0] = ((l * 0.5 + 0.5) * 65535.0) as u16;
                        if ch > 1 {
                            frame[1] = ((r * 0.5 + 0.5) * 65535.0) as u16;
                            for extra in &mut frame[2..] {
                                *extra = 32768;
                            }
                        }
                    }
                } else {
                    data.fill(32768);
                }
            },
            |err| eprintln!("th06 audio error: {err}"),
            None,
        ),
        _ => return None,
    }
    .ok()?;
    stream.play().ok()?;
    Some((sample_rate, stream))
}

fn engine() -> &'static AudioEngine {
    ENGINE.get_or_init(|| {
        let mixer = Arc::new(Mutex::new(MixerState::new(44100)));
        let stream = if let Some((rate, s)) = build_mixer_stream(Arc::clone(&mixer)) {
            if let Ok(mut guard) = mixer.lock() {
                guard.output_rate = rate.max(8000);
            }
            Some(s)
        } else {
            None
        };
        AudioEngine {
            mixer,
            _stream: stream,
        }
    })
}

/// Starts the background non-blocking `cpal` mixer stream (idempotent).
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
