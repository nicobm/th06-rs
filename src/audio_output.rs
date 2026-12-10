//! Real audio output via `cpal`. Pure Rust; on Linux it links ALSA
//! dynamically (no compiler or build tools are needed).

use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, StreamConfig};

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

thread_local! {
    // The stream must outlive `start_bgm`; dropping it would stop the music.
    static BGM_STREAM: std::cell::RefCell<Option<cpal::Stream>> =
        const { std::cell::RefCell::new(None) };
}

/// Starts looping the first music track as BGM on the default output device.
pub fn start_bgm() -> Result<(), String> {
    let bytes = crate::assets::with_assets(|index| index.open("bgm/th06_01.wav"))
        .ok_or_else(|| "bgm/th06_01.wav not found".to_owned())?;
    let (rate, channels, samples) =
        parse_pcm_wav(&bytes).ok_or_else(|| "bgm is not 8/16-bit PCM".to_owned())?;
    let device = cpal::default_host()
        .default_output_device()
        .ok_or_else(|| "no default output device".to_owned())?;
    let config = StreamConfig {
        channels,
        sample_rate: rate,
        buffer_size: BufferSize::Default,
    };
    let mut cursor = samples.into_iter().cycle();
    let stream = device
        .build_output_stream(
            config,
            move |data: &mut [i16], _| {
                for sample in data {
                    *sample = cursor.next().unwrap_or(0);
                }
            },
            |error| eprintln!("BGM stream error: {error}"),
            None,
        )
        .map_err(|error| format!("build BGM stream: {error}"))?;
    stream
        .play()
        .map_err(|error| format!("start BGM stream: {error}"))?;
    BGM_STREAM.with(|cell| *cell.borrow_mut() = Some(stream));
    crate::debug_print!("BGM started\n");
    Ok(())
}

/// Loads a SFX from the asset index and plays it on the default output device.
pub fn play_asset_sfx(path: &str) -> Result<(), String> {
    let bytes = crate::assets::with_assets(|index| index.open(path))
        .ok_or_else(|| format!("{path} not found"))?;
    let (rate, channels, samples) =
        parse_pcm_wav(&bytes).ok_or_else(|| format!("{path} is not 8/16-bit PCM"))?;
    play_pcm_i16(&samples, rate, channels)
}
