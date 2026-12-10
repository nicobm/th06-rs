//! Golden vectors for the on-disk formats, independent of the modules that
//! produce them. These are the byte-level guarantees of the Rust port.

use th06::audio::{parse_pcm_wave_format, WAVE_FORMAT_PCM};
use th06::compat::PBG3_MAGIC;
use th06::game::ReplayData;
use th06::replay::{
    replay_checksum, replay_obfuscate, validate_replay_data, ReplayFileHeader, OFF_CHECKSUM,
    OFF_KEY, OFF_RNG_VALUE_3, REPLAY_HEADER_SIZE,
};
use th06::screens::TH6K_MAGIC;

fn replay_image() -> Vec<u8> {
    let mut b = vec![0u8; REPLAY_HEADER_SIZE];
    b[0..4].copy_from_slice(b"T6RP");
    b[4..6].copy_from_slice(&0x0102u16.to_le_bytes());
    b[OFF_KEY] = 100;
    b[OFF_RNG_VALUE_3] = 7;
    b[0x24..0x28].copy_from_slice(&123_456i32.to_le_bytes());
    b[0x34..0x38].copy_from_slice(&(REPLAY_HEADER_SIZE as u32).to_le_bytes());
    b.extend_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
    b
}

#[test]
fn replay_header_is_exactly_0x50_bytes() {
    assert_eq!(REPLAY_HEADER_SIZE, 0x50);
    let header = ReplayFileHeader::default();
    let bytes = header.to_bytes();
    assert_eq!(bytes.len(), 0x50);
    assert_eq!(&bytes[0..4], b"T6RP");
    assert_eq!(&bytes[4..6], &0x0102u16.to_le_bytes());
    assert_eq!(ReplayFileHeader::from_bytes(&bytes), Some(header));
}

#[test]
fn replay_checksum_matches_independent_golden_value() {
    let image = replay_image();
    assert_eq!(replay_checksum(&image), 0x3f00_051a);
}

#[test]
fn replay_obfuscation_matches_independent_golden_bytes() {
    const GOLDEN: &str = concat!(
        "5436525002010000000000000000646b6b727980878e959ca3aab1b8bfc6cdd4dbe2e9f037e0",
        "060c131a21282f363d444b525960b76e757c838a91989fa6adb4bbc2c9d0d7dee5ecf3fa01080f",
        "161d242c343c444c545c64"
    );
    let mut image = replay_image();
    let key = image[OFF_KEY];
    replay_obfuscate(&mut image, key, false);
    let expected = hex_decode(GOLDEN);
    assert_eq!(image, expected);

    replay_obfuscate(&mut image, 100, true);
    assert_eq!(image, replay_image());
}

#[test]
fn obfuscated_replay_with_golden_checksum_validates() {
    let mut image = replay_image();
    let checksum = replay_checksum(&image);
    image[OFF_CHECKSUM..OFF_CHECKSUM + 4].copy_from_slice(&checksum.to_le_bytes());
    let key = image[OFF_KEY];
    replay_obfuscate(&mut image, key, false);

    let result = validate_replay_data(image.as_mut_ptr() as *mut ReplayData, image.len() as i32);
    assert_eq!(result, th06::core::ZunResult::ZunSuccess);
}

#[test]
fn pbg3_and_score_magic_are_byte_exact() {
    assert_eq!(PBG3_MAGIC, u32::from_le_bytes(*b"PBG3"));
    let fourcc = |s: &[u8; 4]| u32::from_le_bytes(*s);
    assert_eq!(TH6K_MAGIC, fourcc(b"K6HT"));
}

#[test]
fn wave_fmt_chunk_is_byte_exact() {
    let fmt: [u8; 16] = [
        0x01, 0x00, 0x02, 0x00, 0x44, 0xac, 0x00, 0x00, 0x10, 0xb1, 0x02, 0x00, 0x04, 0x00, 0x10,
        0x00,
    ];
    let pcm = parse_pcm_wave_format(&fmt).expect("16-byte PCM fmt chunk");
    // Copy packed fields into aligned locals before comparing.
    let (tag, channels, rate, avg, align, bits) = (
        pcm.wf.wFormatTag,
        pcm.wf.nChannels,
        pcm.wf.nSamplesPerSec,
        pcm.wf.nAvgBytesPerSec,
        pcm.wf.nBlockAlign,
        pcm.wBitsPerSample,
    );
    assert_eq!(tag, WAVE_FORMAT_PCM);
    assert_eq!(channels, 2);
    assert_eq!(rate, 44_100);
    assert_eq!(avg, 176_400);
    assert_eq!(align, 4);
    assert_eq!(bits, 16);
}

fn hex_decode(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).expect("valid hex byte"))
        .collect()
}
