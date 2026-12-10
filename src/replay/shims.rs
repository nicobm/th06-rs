//! Placeholders for globals that `ReplayManager` touches but whose owning
//! modules have not been ported yet.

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
