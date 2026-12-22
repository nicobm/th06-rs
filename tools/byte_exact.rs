//! Golden vectors for the on-disk formats, independent of the modules that
//! produce them. These are the byte-level guarantees of the Rust port.

use th06::audio::{parse_pcm_wave_format, WAVE_FORMAT_PCM};
use th06::compat::{FILETIME, PBG3_MAGIC, TRUE};
use th06::archive::{LzEncode, MemoryPbg3Reader, Pbg3Archive};
use th06::replay::{
    replay_checksum, replay_obfuscate, validate_replay_data, ReplayFileHeader, OFF_CHECKSUM,
    OFF_KEY, OFF_RNG_VALUE_3, REPLAY_HEADER_SIZE,
};
use th06::resultscreen::{CATK_MAGIC, CLRD_MAGIC, HSCR_MAGIC, PSCR_MAGIC, TH6K_MAGIC};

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

    let result = validate_replay_data(&mut image);
    assert_eq!(result, th06::core::ZunResult::ZunSuccess);
}

#[test]
fn pbg3_and_score_magic_are_byte_exact() {
    assert_eq!(PBG3_MAGIC, u32::from_le_bytes(*b"PBG3"));
    // The C++ header defines these as multi-character literals like `'K6HT'`;
    // on disk (little-endian u32) they appear as "TH6K", "HSCR", etc.
    assert_eq!(TH6K_MAGIC, u32::from_be_bytes(*b"K6HT"));
    assert_eq!(TH6K_MAGIC.to_le_bytes(), *b"TH6K");
    assert_eq!(HSCR_MAGIC.to_le_bytes(), *b"HSCR");
    assert_eq!(CLRD_MAGIC.to_le_bytes(), *b"CLRD");
    assert_eq!(PSCR_MAGIC.to_le_bytes(), *b"PSCR");
    assert_eq!(CATK_MAGIC.to_le_bytes(), *b"CATK");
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

/// Independent golden archive produced by transcribing the original
/// `LzEncode.cpp` / `LzssTree.hpp` / `Pbg3Writer.cpp` bit-writer into a small
/// standalone C program and compiling it with the host C compiler. It pins
/// the full PBG3 header, LZSS bitstream, per-entry checksum, varint table and
/// padding bytes for a two-entry archive.
#[test]
fn pbg3_lzss_archive_matches_cpp_golden_bytes() {
    const GOLDEN: &[u8] = &[
        0x50, 0x42, 0x47, 0x33, 0x00, 0x85, 0xe0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xba, 0x5a,
        0x2c, 0xb2, 0x0b, 0x8d, 0xd6, 0xd3, 0x63, 0xb5, 0xc8, 0x2c, 0x57, 0x2b, 0x7d, 0xde, 0xdd,
        0x20, 0xb3, 0x5b, 0xef, 0x12, 0x0b, 0x55, 0xd6, 0xdb, 0x70, 0xb9, 0xc8, 0x2d, 0xf7, 0x6b,
        0x2d, 0xca, 0x40, 0x00, 0x08, 0xdb, 0x2c, 0x37, 0xab, 0xcc, 0x82, 0xc9, 0x6f, 0xb3, 0xcb,
        0x80, 0x1f, 0x20, 0x01, 0x7c, 0x01, 0x7f, 0x00, 0xa4, 0x60, 0x00, 0x00, 0x00, 0xa0, 0xd0,
        0x80, 0x01, 0x9a, 0x1d, 0x10, 0x00, 0xf5, 0x80, 0x40, 0x60, 0x50, 0x30, 0x07, 0x0a, 0xf1,
        0x79, 0xbd, 0x00, 0x00, 0xc0, 0x74, 0x00, 0x00, 0x31, 0x23, 0x45, 0x67, 0x84, 0x6a, 0x94,
        0x0d, 0x16, 0x9d, 0x19, 0x5c, 0xdd, 0x0b, 0x98, 0x9a, 0x5b, 0x80, 0x30, 0x1d, 0x00, 0x00,
        0x1e, 0x6a, 0xf3, 0x7b, 0xc1, 0x07, 0x85, 0x12, 0x42, 0x47, 0x36, 0x56, 0x36, 0xf6, 0xe6,
        0x42, 0xe6, 0x46, 0x17, 0x40, 0x00,
    ];
    let payload1 =
        b"the quick brown fox jumps over the lazy dog. the quick brown fox jumps over the lazy dog.\0";
    let payload2 = b"ABABABABABABABCDCDCDCDCD\x00\x01\x02\x03\x03\x03\x03\x03\x03xyz";
    let path = std::env::temp_dir().join(format!("th06_pbg3_golden_{}.pbg3", std::process::id()));
    let path_str = path.to_string_lossy().into_owned();

    let mut input1 = MemoryPbg3Reader::new();
    assert_eq!(
        input1.Attach(
            payload1,
            Some(FILETIME {
                dwLowDateTime: 0x1234_5678,
                dwHighDateTime: 0x01d0_0000,
            })
        ),
        TRUE
    );
    let mut input2 = MemoryPbg3Reader::new();
    assert_eq!(
        input2.Attach(
            payload2,
            Some(FILETIME {
                dwLowDateTime: 0x9abc_def0,
                dwHighDateTime: 0x01d0_0001,
            })
        ),
        TRUE
    );

    let mut encoder = LzEncode::new();
    assert_eq!(encoder.Open(&path_str), TRUE);
    assert_eq!(encoder.Encode(&mut input1, "test.bin"), TRUE);
    assert_eq!(encoder.Encode(&mut input2, "second.dat"), TRUE);
    assert_eq!(encoder.Close(), TRUE);

    let produced = std::fs::read(&path).expect("read golden archive");
    assert_eq!(produced, GOLDEN);

    let mut archive = Pbg3Archive::new();
    assert_eq!(archive.Load(&path_str), TRUE);
    assert_eq!(archive.GetNumFiles(), 2);
    assert_eq!(
        archive.ReadDecompressEntry(0, "test.bin").as_deref(),
        Some(&payload1[..])
    );
    assert_eq!(
        archive.ReadDecompressEntry(1, "second.dat").as_deref(),
        Some(&payload2[..])
    );
    assert_eq!(archive.Release(), TRUE);
    let _ = std::fs::remove_file(path);
}

fn hex_decode(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).expect("valid hex byte"))
        .collect()
}
