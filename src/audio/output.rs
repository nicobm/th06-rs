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
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use oxisound::{OutputStream, OxiSoundError, StreamConfig};
use oxisound_pulse::{PulseDevice, PulseDeviceRole};

const MAX_SFX_SLOTS: usize = 32;
const MAX_ACTIVE_SFX_VOICES: usize = 32;
const MIXER_SAMPLE_RATE: u32 = 44_100;
const CHUNK_FRAMES: usize = 512;
const STREAM_BUFFER_SECS: f32 = 0.08;

/// Opens the default PulseAudio/PipeWire sink with the game's visible title as
/// both the client `application.name` and stream `node.name`.
fn open_output_stream(
    config: StreamConfig,
) -> Result<oxisound_pulse::PulseOutputStream, OxiSoundError> {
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

fn start_audio_thread(mixer: Arc<Mutex<MixerState>>) {
    if cfg!(test) {
        return;
    }
    if let Some(capture_path) = std::env::var_os("TH06_AUDIO_CAPTURE") {
        let max_frames = std::env::var("TH06_AUDIO_CAPTURE_FRAMES")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .filter(|&frames| frames > 0)
            .unwrap_or(44_100 * 4);
        let capture_path = std::path::PathBuf::from(capture_path);
        let _ = std::thread::Builder::new()
            .name("th06-audio-capture".to_owned())
            .spawn(move || {
                let Ok(mut file) = std::fs::File::create(&capture_path) else {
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
                    if file.write_all(&bytes).is_err() {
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
        return;
    }
    let config = StreamConfig::builder()
        .sample_rate(MIXER_SAMPLE_RATE)
        .channels(2)
        .buffer_size(CHUNK_FRAMES as u32)
        .buffer_capacity_secs(STREAM_BUFFER_SECS)
        .build();
    let Ok(mut stream) = open_output_stream(config) else {
        return;
    };
    let _ = std::thread::Builder::new()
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
                        Err(_) => return,
                    }
                }
            }
        });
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
    record_audio_event(&format!("bgm_load {path}"));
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
    if let Ok(mut guard) = engine().mixer.lock()
        && guard.bgm.clip.is_some() {
            guard.bgm.playing = true;
            guard.bgm.looping = is_looping;
            guard.bgm.cursor = 0.0;
            guard.bgm.gain = 1.0;
            guard.bgm.fade_step_per_sample = 0.0;
            record_audio_event(&format!("bgm_play looping={is_looping}"));
        }
}

/// Stops BGM playback immediately.
pub fn stop_bgm() {
    if let Some(eng) = ENGINE.get()
        && let Ok(mut guard) = eng.mixer.lock() {
            guard.bgm.playing = false;
            guard.bgm.fade_step_per_sample = 0.0;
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
