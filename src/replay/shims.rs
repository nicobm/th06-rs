//! Placeholders for globals that `ReplayManager` touches but whose owning
//! modules have not been ported yet.

use crate::compat::BOOL;

pub const MAIN_GAME_STAGE_COUNT: usize = 6;

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StageNumber {
    DummyStage = 0,
    Stage1 = 1,
    Stage2 = 2,
    Stage3 = 3,
    Stage4 = 4,
    Stage5 = 5,
    Stage6 = 6,
    ExtraStage = 7,
}

impl TryFrom<i32> for StageNumber {
    type Error = ();

    fn try_from(value: i32) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::DummyStage),
            1 => Ok(Self::Stage1),
            2 => Ok(Self::Stage2),
            3 => Ok(Self::Stage3),
            4 => Ok(Self::Stage4),
            5 => Ok(Self::Stage5),
            6 => Ok(Self::Stage6),
            7 => Ok(Self::ExtraStage),
            _ => Err(()),
        }
    }
}

#[must_use]
pub const fn stage_index(num: StageNumber) -> usize {
    num as usize - 1
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GameManagerShim {
    pub is_in_gameplay: BOOL,
    pub demo_mode: BOOL,
    pub current_stage: i32,
    pub character: i32,
    pub shot_type: i32,
    pub difficulty: i32,
    pub score: i32,
    pub gui_score: i32,
    pub lives_remaining: i8,
    pub bombs_remaining: i8,
    pub current_power: u8,
    pub rank: u8,
    pub point_items_collected: i16,
    pub random_seed: i16,
    pub full_power_score_idx: i8,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct SupervisorShim {
    pub framerate_multiplier: f32,
    pub effective_total_frame_time: f32,
    pub target_total_frame_time: f32,
}

impl Default for SupervisorShim {
    fn default() -> Self {
        Self {
            framerate_multiplier: 1.0,
            effective_total_frame_time: 16.666_666,
            target_total_frame_time: 16.666_666,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GuiShim;

impl GuiShim {
    pub fn is_msg_active(&self) -> BOOL {
        0
    }
    pub fn is_dialogue_skippable(&self) -> BOOL {
        0
    }
}
