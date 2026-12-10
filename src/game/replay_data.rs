//! `ReplayData.hpp` — on-disk replay file structures.

use std::ffi::c_char;

pub const MAX_NAME_LENGTH: usize = 8;

/// `struct ReplayInputData` (0x8 bytes on the original 32-bit build).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReplayInputData {
    pub frame_num: i32,
    pub input_key: u16,
    /// `alignment_padding(0x2)` in the C++ struct.
    pub alignment_padding: [u8; 2],
}

/// `struct ReplayStageData` (0x10-byte header on the original 32-bit build).
///
/// The C++ `ReplayInputData replayInputs[]` is a flexible array member. Rust
/// models it as a `[ReplayInputData; 0]` field; the actual entries follow this
/// header in the replay buffer and are reached through [`Self::replay_inputs`].
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct ReplayStageData {
    pub score: i32,
    pub random_seed: i16,
    pub point_items_collected: i16,
    pub power: u8,
    pub lives_remaining: i8,
    pub bombs_remaining: i8,
    pub rank: u8,
    pub full_power_score_idx: i8,
    /// `alignment_padding(0x3)` in the C++ struct.
    pub alignment_padding: [u8; 3],
    /// Flexible-array placeholder; entries begin at this offset.
    pub replay_inputs: [ReplayInputData; 0],
}

impl ReplayStageData {
    /// Offset of the first variable-length `ReplayInputData` entry.
    pub const HEADER_SIZE: usize = 0x10;

    /// Address of the first `ReplayInputData` entry after the header.
    #[must_use]
    pub fn replay_inputs_ptr(&self) -> *const ReplayInputData {
        self.replay_inputs.as_ptr()
    }

    /// Views `count` trailing replay inputs.
    ///
    /// # Safety
    /// `count` initialized, contiguous `ReplayInputData` values must follow
    /// this header directly in memory, and the backing buffer must outlive the
    /// returned slice.
    #[must_use]
    pub unsafe fn replay_inputs(&self, count: usize) -> &[ReplayInputData] {
        // SAFETY: caller guarantees `count` initialized entries follow the
        // header and the replay buffer outlives the returned slice.
        std::slice::from_raw_parts(self.replay_inputs.as_ptr(), count)
    }
}

impl Default for ReplayStageData {
    fn default() -> Self {
        Self {
            score: 0,
            random_seed: 0,
            point_items_collected: 0,
            power: 0,
            lives_remaining: 0,
            bombs_remaining: 0,
            rank: 0,
            full_power_score_idx: 0,
            alignment_padding: [0; 3],
            replay_inputs: [],
        }
    }
}

/// `struct ReplayData` (0x50 bytes on the original 32-bit build).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct ReplayData {
    /// `"T6RP"` in the replay files.
    pub magic: [c_char; 4],
    pub version: u16,
    pub shottype_id: u8,
    pub difficulty: u8,
    pub checksum: i32,
    pub rng_value_1: u8,
    pub rng_value_2: u8,
    pub key: i8,
    pub rng_value_3: i8,
    pub date: [c_char; 9],
    pub name: [c_char; MAX_NAME_LENGTH + 1],
    /// `alignment_padding(0x2)` in the C++ struct.
    pub alignment_padding: [u8; 2],
    pub score: i32,
    pub slowdown_rate_2: f32,
    pub slowdown_rate: f32,
    pub slowdown_rate_3: f32,
    /// C++: `ReplayStageData *stageReplayData[7]`.
    /// TODO(port): use `STAGE_COUNT` once `GameManager.hpp` is ported.
    pub stage_replay_data: [*mut ReplayStageData; 7],
}

impl ReplayData {
    /// Name bytes up to the first NUL terminator, matching C string semantics.
    #[must_use]
    pub fn name_bytes(&self) -> Vec<u8> {
        self.name
            .iter()
            .take_while(|&&c| c != 0)
            .map(|&c| c as u8)
            .collect()
    }

    /// Date bytes up to the first NUL terminator, matching C string semantics.
    #[must_use]
    pub fn date_bytes(&self) -> Vec<u8> {
        self.date
            .iter()
            .take_while(|&&c| c != 0)
            .map(|&c| c as u8)
            .collect()
    }
}

impl Default for ReplayData {
    fn default() -> Self {
        Self {
            magic: [0; 4],
            version: 0,
            shottype_id: 0,
            difficulty: 0,
            checksum: 0,
            rng_value_1: 0,
            rng_value_2: 0,
            key: 0,
            rng_value_3: 0,
            date: [0; 9],
            name: [0; MAX_NAME_LENGTH + 1],
            alignment_padding: [0; 2],
            score: 0,
            slowdown_rate_2: 0.0,
            slowdown_rate: 0.0,
            slowdown_rate_3: 0.0,
            // SAFETY: a null pointer is a valid value for every `*mut T`.
            stage_replay_data: [std::ptr::null_mut(); 7],
        }
    }
}

#[cfg(test)]
mod tests {
    use std::mem::offset_of;
    #[cfg(target_pointer_width = "32")]
    use std::mem::size_of;

    use super::*;

    #[test]
    fn input_data_layout() {
        assert_eq!(offset_of!(ReplayInputData, frame_num), 0);
        assert!(offset_of!(ReplayInputData, frame_num) < offset_of!(ReplayInputData, input_key));
        assert!(
            offset_of!(ReplayInputData, input_key) < offset_of!(ReplayInputData, alignment_padding)
        );
    }

    #[test]
    fn stage_data_field_order() {
        assert_eq!(offset_of!(ReplayStageData, score), 0);
        assert!(offset_of!(ReplayStageData, score) < offset_of!(ReplayStageData, random_seed));
        assert!(
            offset_of!(ReplayStageData, random_seed)
                < offset_of!(ReplayStageData, point_items_collected)
        );
        assert!(
            offset_of!(ReplayStageData, point_items_collected) < offset_of!(ReplayStageData, power)
        );
        assert!(offset_of!(ReplayStageData, power) < offset_of!(ReplayStageData, lives_remaining));
        assert!(
            offset_of!(ReplayStageData, lives_remaining)
                < offset_of!(ReplayStageData, bombs_remaining)
        );
        assert!(offset_of!(ReplayStageData, bombs_remaining) < offset_of!(ReplayStageData, rank));
        assert!(
            offset_of!(ReplayStageData, rank) < offset_of!(ReplayStageData, full_power_score_idx)
        );
        assert!(
            offset_of!(ReplayStageData, full_power_score_idx)
                < offset_of!(ReplayStageData, alignment_padding)
        );
        assert!(
            offset_of!(ReplayStageData, alignment_padding)
                < offset_of!(ReplayStageData, replay_inputs)
        );
        assert_eq!(ReplayStageData::HEADER_SIZE, 0x10);
    }

    #[test]
    fn replay_data_field_order() {
        assert_eq!(offset_of!(ReplayData, magic), 0);
        assert!(offset_of!(ReplayData, magic) < offset_of!(ReplayData, version));
        assert!(offset_of!(ReplayData, version) < offset_of!(ReplayData, shottype_id));
        assert!(offset_of!(ReplayData, shottype_id) < offset_of!(ReplayData, difficulty));
        assert!(offset_of!(ReplayData, difficulty) < offset_of!(ReplayData, checksum));
        assert!(offset_of!(ReplayData, checksum) < offset_of!(ReplayData, rng_value_1));
        assert!(offset_of!(ReplayData, rng_value_2) < offset_of!(ReplayData, key));
        assert!(offset_of!(ReplayData, key) < offset_of!(ReplayData, rng_value_3));
        assert!(offset_of!(ReplayData, rng_value_3) < offset_of!(ReplayData, date));
        assert!(offset_of!(ReplayData, date) < offset_of!(ReplayData, name));
        assert!(offset_of!(ReplayData, name) < offset_of!(ReplayData, alignment_padding));
        assert!(offset_of!(ReplayData, alignment_padding) < offset_of!(ReplayData, score));
        assert!(offset_of!(ReplayData, score) < offset_of!(ReplayData, slowdown_rate_2));
        assert!(offset_of!(ReplayData, slowdown_rate_2) < offset_of!(ReplayData, slowdown_rate));
        assert!(offset_of!(ReplayData, slowdown_rate) < offset_of!(ReplayData, slowdown_rate_3));
        assert!(
            offset_of!(ReplayData, slowdown_rate_3) < offset_of!(ReplayData, stage_replay_data)
        );
        assert_eq!(MAX_NAME_LENGTH, 8);
    }

    #[test]
    fn c_strings_stop_at_nul() {
        let mut replay = ReplayData::default();
        replay.name[..3].copy_from_slice(&[b'A' as c_char, b'B' as c_char, b'C' as c_char]);
        assert_eq!(replay.name_bytes(), b"ABC");
        replay.date[..2].copy_from_slice(&[b'0' as c_char, b'1' as c_char]);
        assert_eq!(replay.date_bytes(), b"01");
        assert!(replay.stage_replay_data.iter().all(|p| p.is_null()));
    }

    #[cfg(target_pointer_width = "32")]
    #[test]
    fn original_sizes() {
        assert_eq!(size_of::<ReplayInputData>(), 0x8);
        assert_eq!(size_of::<ReplayStageData>(), 0x10);
        assert_eq!(size_of::<ReplayData>(), 0x50);
    }
}
