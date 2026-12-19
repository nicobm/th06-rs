//! On-disk `.t6rp` header, byte-exact to the 1.02h original.
//!
//! The C++ `ReplayData` has pointer-sized fields, but in a replay file those
//! slots hold 32-bit offsets. This module fixes the layout at 0x50 bytes so a
//! 64-bit host writes exactly the same bytes as the original 32-bit game.

pub const REPLAY_HEADER_SIZE: usize = 0x50;
pub const REPLAY_MAGIC: &[u8; 4] = b"T6RP";
pub const REPLAY_CHECKSUM_SEED: u32 = 0x3f00_0318;
pub const STAGE_COUNT: usize = 7;

pub const OFF_MAGIC: usize = 0x00;
pub const OFF_VERSION: usize = 0x04;
pub const OFF_SHOTTYPE_ID: usize = 0x06;
pub const OFF_DIFFICULTY: usize = 0x07;
pub const OFF_CHECKSUM: usize = 0x08;
pub const OFF_RNG_VALUE_1: usize = 0x0c;
pub const OFF_RNG_VALUE_2: usize = 0x0d;
pub const OFF_KEY: usize = 0x0e;
pub const OFF_RNG_VALUE_3: usize = 0x0f;
pub const OFF_DATE: usize = 0x10;
pub const OFF_NAME: usize = 0x19;
pub const OFF_SCORE: usize = 0x24;
pub const OFF_SLOWDOWN_RATE_2: usize = 0x28;
pub const OFF_SLOWDOWN_RATE: usize = 0x2c;
pub const OFF_SLOWDOWN_RATE_3: usize = 0x30;
pub const OFF_STAGE_REPLAY_DATA: usize = 0x34;

#[derive(Clone, Debug, PartialEq)]
pub struct ReplayFileHeader {
    pub magic: [u8; 4],
    pub version: u16,
    pub shottype_id: u8,
    pub difficulty: u8,
    pub checksum: i32,
    pub rng_value_1: u8,
    pub rng_value_2: u8,
    pub key: u8,
    pub rng_value_3: u8,
    pub date: [u8; 9],
    pub name: [u8; 9],
    pub score: i32,
    pub slowdown_rate_2: f32,
    pub slowdown_rate: f32,
    pub slowdown_rate_3: f32,
    pub stage_replay_data: [u32; STAGE_COUNT],
}

impl Default for ReplayFileHeader {
    fn default() -> Self {
        Self {
            magic: *REPLAY_MAGIC,
            version: 0x0102,
            shottype_id: 0,
            difficulty: 0,
            checksum: 0,
            rng_value_1: 0,
            rng_value_2: 0,
            key: 0,
            rng_value_3: 0,
            date: [0; 9],
            name: [0; 9],
            score: 0,
            slowdown_rate_2: 0.0,
            slowdown_rate: 0.0,
            slowdown_rate_3: 0.0,
            stage_replay_data: [0; STAGE_COUNT],
        }
    }
}

impl ReplayFileHeader {
    #[must_use]
    pub fn to_bytes(&self) -> [u8; REPLAY_HEADER_SIZE] {
        let mut bytes = [0u8; REPLAY_HEADER_SIZE];
        bytes[OFF_MAGIC..OFF_MAGIC + 4].copy_from_slice(&self.magic);
        bytes[OFF_VERSION..OFF_VERSION + 2].copy_from_slice(&self.version.to_le_bytes());
        bytes[OFF_SHOTTYPE_ID] = self.shottype_id;
        bytes[OFF_DIFFICULTY] = self.difficulty;
        bytes[OFF_CHECKSUM..OFF_CHECKSUM + 4].copy_from_slice(&self.checksum.to_le_bytes());
        bytes[OFF_RNG_VALUE_1] = self.rng_value_1;
        bytes[OFF_RNG_VALUE_2] = self.rng_value_2;
        bytes[OFF_KEY] = self.key;
        bytes[OFF_RNG_VALUE_3] = self.rng_value_3;
        bytes[OFF_DATE..OFF_DATE + 9].copy_from_slice(&self.date);
        bytes[OFF_NAME..OFF_NAME + 9].copy_from_slice(&self.name);
        bytes[OFF_SCORE..OFF_SCORE + 4].copy_from_slice(&self.score.to_le_bytes());
        bytes[OFF_SLOWDOWN_RATE_2..OFF_SLOWDOWN_RATE_2 + 4]
            .copy_from_slice(&self.slowdown_rate_2.to_le_bytes());
        bytes[OFF_SLOWDOWN_RATE..OFF_SLOWDOWN_RATE + 4]
            .copy_from_slice(&self.slowdown_rate.to_le_bytes());
        bytes[OFF_SLOWDOWN_RATE_3..OFF_SLOWDOWN_RATE_3 + 4]
            .copy_from_slice(&self.slowdown_rate_3.to_le_bytes());
        for (i, offset) in self.stage_replay_data.iter().enumerate() {
            bytes[OFF_STAGE_REPLAY_DATA + i * 4..OFF_STAGE_REPLAY_DATA + i * 4 + 4]
                .copy_from_slice(&offset.to_le_bytes());
        }
        bytes
    }

    #[must_use]
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < REPLAY_HEADER_SIZE {
            return None;
        }
        let le_u16 = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
        let le_i32 = |at: usize| {
            i32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
        };
        let le_f32 = |at: usize| {
            f32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
        };
        let le_u32 = |at: usize| {
            u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
        };
        let mut magic = [0u8; 4];
        magic.copy_from_slice(&bytes[OFF_MAGIC..OFF_MAGIC + 4]);
        let mut date = [0u8; 9];
        date.copy_from_slice(&bytes[OFF_DATE..OFF_DATE + 9]);
        let mut name = [0u8; 9];
        name.copy_from_slice(&bytes[OFF_NAME..OFF_NAME + 9]);
        let mut stage_replay_data = [0u32; STAGE_COUNT];
        for (i, slot) in stage_replay_data.iter_mut().enumerate() {
            *slot = le_u32(OFF_STAGE_REPLAY_DATA + i * 4);
        }
        Some(Self {
            magic,
            version: le_u16(OFF_VERSION),
            shottype_id: bytes[OFF_SHOTTYPE_ID],
            difficulty: bytes[OFF_DIFFICULTY],
            checksum: le_i32(OFF_CHECKSUM),
            rng_value_1: bytes[OFF_RNG_VALUE_1],
            rng_value_2: bytes[OFF_RNG_VALUE_2],
            key: bytes[OFF_KEY],
            rng_value_3: bytes[OFF_RNG_VALUE_3],
            date,
            name,
            score: le_i32(OFF_SCORE),
            slowdown_rate_2: le_f32(OFF_SLOWDOWN_RATE_2),
            slowdown_rate: le_f32(OFF_SLOWDOWN_RATE),
            slowdown_rate_3: le_f32(OFF_SLOWDOWN_RATE_3),
            stage_replay_data,
        })
    }
}

/// Sum of every byte from `key` to the end of the file image.
#[must_use]
pub fn replay_checksum(bytes: &[u8]) -> u32 {
    let mut checksum = REPLAY_CHECKSUM_SEED;
    for byte in bytes.iter().skip(OFF_KEY) {
        checksum = checksum.wrapping_add(*byte as u32);
    }
    checksum
}

/// The C++ `obfuscateCursor` loop: `key`, then `+7` per byte, starting at
/// `rng_value_3`. `decrypt = true` subtracts instead of adding.
pub fn replay_obfuscate(bytes: &mut [u8], key: u8, decrypt: bool) {
    let mut offset = key;
    for byte in bytes.iter_mut().skip(OFF_RNG_VALUE_3) {
        *byte = if decrypt {
            byte.wrapping_sub(offset)
        } else {
            byte.wrapping_add(offset)
        };
        offset = offset.wrapping_add(7);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_layout_is_0x50() {
        assert_eq!(REPLAY_HEADER_SIZE, 0x50);
        assert_eq!(OFF_STAGE_REPLAY_DATA + STAGE_COUNT * 4, 0x50);
        assert_eq!(OFF_KEY, 0x0e);
        assert_eq!(OFF_RNG_VALUE_3, 0x0f);
        assert_eq!(OFF_CHECKSUM, 0x08);
    }

    #[test]
    fn header_round_trip_is_byte_identical() {
        let mut header = ReplayFileHeader {
            shottype_id: 3,
            difficulty: 2,
            key: 0x51,
            rng_value_3: 0xa7,
            score: 123_456,
            slowdown_rate: 99.5,
            ..Default::default()
        };
        header.name[0..4].copy_from_slice(b"TARO");
        header.stage_replay_data[0] = 0x50;
        header.stage_replay_data[6] = 0x1234;

        let bytes = header.to_bytes();
        let parsed = ReplayFileHeader::from_bytes(&bytes).expect("parse replay header");
        assert_eq!(parsed, header);
        assert_eq!(parsed.to_bytes(), bytes);
    }

    #[test]
    fn checksum_and_obfuscation_round_trip() {
        let mut header = ReplayFileHeader {
            key: 100,
            rng_value_3: 7,
            score: 0x1122_3344,
            ..Default::default()
        };
        header.stage_replay_data[0] = 0x50;
        let mut image = header.to_bytes().to_vec();
        image.extend_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]); // stage record bytes

        let checksum = replay_checksum(&image);
        header.checksum = checksum as i32;
        image[OFF_CHECKSUM..OFF_CHECKSUM + 4].copy_from_slice(&checksum.to_le_bytes());
        let plain = image.clone();

        replay_obfuscate(&mut image, header.key, false);
        assert_ne!(image, plain);
        replay_obfuscate(&mut image, header.key, true);
        assert_eq!(image, plain);
        assert_eq!(replay_checksum(&image) as i32, header.checksum);
    }
}
