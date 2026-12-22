//! Support modules shared by the crate. The base files (`timer`, `rng`,
//! `utils`, `chain`) live at the crate root in Cirno source order and are
//! re-exported here for convenience.

pub mod build_version {
//! `BuildVersion.hpp` — this translation targets the 1.02h release.

pub const BUILD_VERSION: u32 = BUILD_VERSION_102H;
pub const GAME_VERSION: u32 = 0x0102;

pub const BUILD_VERSION_008P: u32 = 0x00081;
pub const BUILD_VERSION_013: u32 = 0x00130;
pub const BUILD_VERSION_013A: u32 = 0x00131;
pub const BUILD_VERSION_100: u32 = 0x01000;
pub const BUILD_VERSION_101: u32 = 0x01010;
pub const BUILD_VERSION_102: u32 = 0x01020;
pub const BUILD_VERSION_102B: u32 = 0x01022;
pub const BUILD_VERSION_102C: u32 = 0x01023;
pub const BUILD_VERSION_102D: u32 = 0x01024;
pub const BUILD_VERSION_102F: u32 = 0x01026;
pub const BUILD_VERSION_102G: u32 = 0x01027;
pub const BUILD_VERSION_102H: u32 = 0x01028;

pub const BUILD_ORDER_008P: i32 = 0;
pub const BUILD_ORDER_100: i32 = 1;
pub const BUILD_ORDER_101: i32 = 2;
pub const BUILD_ORDER_102: i32 = 3;
pub const BUILD_ORDER_102B: i32 = 4;
pub const BUILD_ORDER_102C: i32 = 5;
pub const BUILD_ORDER_013: i32 = 6;
pub const BUILD_ORDER_102D: i32 = 7;
pub const BUILD_ORDER_102F: i32 = 8;
pub const BUILD_ORDER_013A: i32 = 9;
pub const BUILD_ORDER_102G: i32 = 10;
pub const BUILD_ORDER_102H: i32 = 11;

pub const BUILD_ORDER: i32 = BUILD_ORDER_102H;

#[must_use]
pub const fn built_before(version_order: i32) -> bool {
    BUILD_ORDER < version_order
}

#[must_use]
pub const fn built_since(version_order: i32) -> bool {
    BUILD_ORDER >= version_order
}

}
pub mod chain_priorities {
//! `ChainPriorities.hpp` — the 1.02h chain slot assignments.

pub const TH_CHAIN_PRIO_CALC_SUPERVISOR: i32 = 0;
pub const TH_CHAIN_PRIO_CALC_ASCIIMANAGER: i32 = 1;
pub const TH_CHAIN_PRIO_CALC_MAINMENU: i32 = 2;
pub const TH_CHAIN_PRIO_CALC_ENDING: i32 = 3;
pub const TH_CHAIN_PRIO_CALC_GAMEMANAGER: i32 = 4;
pub const TH_CHAIN_PRIO_CALC_REPLAYMANAGER_PLAYBACK: i32 = 5;
pub const TH_CHAIN_PRIO_CALC_STAGE: i32 = 6;
pub const TH_CHAIN_PRIO_CALC_PLAYER: i32 = 7;
pub const TH_CHAIN_PRIO_CALC_ENEMYMANAGER: i32 = 9;
pub const TH_CHAIN_PRIO_CALC_EFFECTMANAGER: i32 = 10;
pub const TH_CHAIN_PRIO_CALC_BULLETMANAGER: i32 = 11;
pub const TH_CHAIN_PRIO_CALC_GUI: i32 = 12;
pub const TH_CHAIN_PRIO_CALC_RESULTSCREEN: i32 = 13;
pub const TH_CHAIN_PRIO_CALC_SCREENEFFECT: i32 = 14;
pub const TH_CHAIN_PRIO_CALC_REPLAYMANAGER_RECORD: i32 = 15;
pub const TH_CHAIN_PRIO_CALC_REPLAYMANAGER_PLAYBACK_FAST_FORWARD: i32 = 16;

pub const TH_CHAIN_PRIO_DRAW_MAINMENU: i32 = 0;
pub const TH_CHAIN_PRIO_DRAW_ENDING: i32 = 1;
pub const TH_CHAIN_PRIO_DRAW_GAMEMANAGER: i32 = 2;
pub const TH_CHAIN_PRIO_DRAW_HIGH_PRIO_STAGE: i32 = 3;
pub const TH_CHAIN_PRIO_DRAW_LOW_PRIO_STAGE: i32 = 4;
pub const TH_CHAIN_PRIO_DRAW_LOW_PRIO_PLAYER: i32 = 5;
pub const TH_CHAIN_PRIO_DRAW_ENEMYMANAGER: i32 = 6;
pub const TH_CHAIN_PRIO_DRAW_HIGH_PRIO_PLAYER: i32 = 7;
pub const TH_CHAIN_PRIO_DRAW_EFFECTMANAGER: i32 = 8;
pub const TH_CHAIN_PRIO_DRAW_BULLETMANAGER: i32 = 9;
pub const TH_CHAIN_PRIO_DRAW_ASCIIMANAGER_POPUPS: i32 = 10;
pub const TH_CHAIN_PRIO_DRAW_GUI: i32 = 11;
pub const TH_CHAIN_PRIO_DRAW_RESULTSCREEN: i32 = 12;
pub const TH_CHAIN_PRIO_DRAW_REPLAYMANAGER: i32 = 13;
pub const TH_CHAIN_PRIO_DRAW_SUPERVISOR: i32 = 14;
pub const TH_CHAIN_PRIO_DRAW_ASCIIMANAGER_MENUS: i32 = 15;
pub const TH_CHAIN_PRIO_DRAW_SCREENEFFECT: i32 = 16;

}
pub mod debug_print {
//! `DebugPrint.hpp` — no-op in release builds, like the original.

/// Mirrors `DebugPrint(fmt, ...)`; only emits output in debug builds.
pub fn debug_print(args: std::fmt::Arguments<'_>) {
    #[cfg(debug_assertions)]
    println!("DEBUG: {args}");
    #[cfg(not(debug_assertions))]
    let _ = args;
}

#[macro_export]
macro_rules! debug_print {
    ($($arg:tt)*) => {
        $crate::core::debug_print::debug_print(format_args!($($arg)*))
    };
}

}
pub mod memory {
//! `ZunMemory` from `Global.hpp`, plus the allocation macros as helpers.

use crate::compat::{BOOL, FALSE};

#[repr(C)]
pub struct ZunMemory {
    pub b_registry_in_use: BOOL,
}

impl Default for ZunMemory {
    fn default() -> Self {
        Self::new()
    }
}

impl ZunMemory {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            b_registry_in_use: FALSE,
        }
    }

    /// The original registry is a no-op; kept so call sites read like C++.
    pub fn add_to_registry<T>(&mut self, ptr: *mut T, _size: usize, _name: &str) -> *mut T {
        ptr
    }

    pub fn remove_from_registry<T>(&mut self, _ptr: *mut T) {}
}

}
pub mod midi {
//! `MidiSub.hpp` — Standard MIDI File structures and opcode constants.

use crate::compat::BOOL;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SMFHeader {
    pub magic: u32,
    pub size: u32,
}
pub type MidiHeader = SMFHeader;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SMFMainInfo {
    pub format: u16,
    pub num_tracks: u16,
    pub divisions: u16,
}
pub type MidiInfo = SMFMainInfo;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SMFTrack {
    pub magic: u32,
    pub length: u32,
}
pub type MidiTrackHeader = SMFTrack;

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MidiOpcode {
    Channel1 = 0x01,
    Channel2 = 0x02,
    Channel3 = 0x03,
    Channel4 = 0x04,
    Channel5 = 0x05,
    Channel6 = 0x06,
    Channel7 = 0x07,
    Channel8 = 0x08,
    Channel9 = 0x09,
    ChannelA = 0x0a,
    ChannelB = 0x0b,
    ChannelC = 0x0c,
    ChannelD = 0x0d,
    ChannelE = 0x0e,
    ChannelF = 0x0f,
    NoteOff = 0x80,
    NoteOn = 0x90,
    PolyphonicAftertouch = 0xa0,
    ControlChange = 0xb0,
    ProgramChange = 0xc0,
    ChannelAftertouch = 0xd0,
    PitchBendChange = 0xe0,
    SystemExclusive = 0xf0,
    MidiTimeCodeQtrFrame = 0xf1,
    SongPositionPointer = 0xf2,
    SongSelect = 0xf3,
    ReservedF4 = 0xf4,
    ReservedF5 = 0xf5,
    TuneRequest = 0xf6,
    EndOfSysex = 0xf7,
    TimingClock = 0xf8,
    ReservedF9 = 0xf9,
    Start = 0xfa,
    Continue = 0xfb,
    Stop = 0xfc,
    ReservedFd = 0xfd,
    ActiveSensing = 0xfe,
    SystemReset = 0xff,
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MidiMetaEvent {
    EndOfTrack = 0x2f,
    TempoChange = 0x51,
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MidiCC {
    BankSelectMsb = 0,
    BreathControl = 2,
    FootPedal = 4,
    Volume = 7,
    Pan = 10,
    ReverbDepth = 91,
    ChorusDepth = 93,
}

#[repr(C)]
pub struct MidiTrack {
    pub is_playing: BOOL,
    pub time: i32,
    pub length: u32,
    pub opcode: u8,
    /// Original `alignment_padding(0x3)`.
    pub padding: [u8; 3],
    pub data: *mut u8,
    pub read_cursor: *mut u8,
    pub loop_point_cursor: *mut u8,
    pub loop_point_time: i32,
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<MidiTrack>() == 0x20);

}
pub mod result {
//! `ZunResult.hpp`

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZunResult {
    ZunSuccess = 0,
    ZunError = -1,
}

impl ZunResult {
    #[must_use]
    pub const fn is_success(self) -> bool {
        matches!(self, Self::ZunSuccess)
    }
    #[must_use]
    pub const fn is_error(self) -> bool {
        matches!(self, Self::ZunError)
    }
}

impl From<bool> for ZunResult {
    fn from(ok: bool) -> Self {
        if ok {
            Self::ZunSuccess
        } else {
            Self::ZunError
        }
    }
}

}
pub mod zun_color {
//! `ZunColor.hpp` — D3DCOLOR helpers and the game's palette constants.

pub const COLOR_RGB_MASK: u32 = 0x00ff_ffff;
pub const COLOR_ALPHA_MASK: u32 = 0xff00_0000;
pub const COLOR_ALPHA_SHIFT: u32 = 24;

#[must_use]
pub const fn color_rgb(color: u32) -> u32 {
    color & COLOR_RGB_MASK
}

#[must_use]
pub const fn color_alpha(color: u32) -> u32 {
    (color & COLOR_ALPHA_MASK) >> COLOR_ALPHA_SHIFT
}

#[must_use]
pub const fn color_set_alpha(color: u32, alpha: u32) -> u32 {
    (alpha << COLOR_ALPHA_SHIFT) | color_rgb(color)
}

#[must_use]
pub const fn color_combine_alpha(color: u32, alpha: u32) -> u32 {
    (alpha & COLOR_ALPHA_MASK) | color_rgb(color)
}

#[must_use]
pub const fn color_set_unmasked(color: u32, alpha: u32) -> u32 {
    (alpha << COLOR_ALPHA_SHIFT) | color
}

#[must_use]
pub const fn color_greyscale(shade: u32) -> u32 {
    COLOR_ALPHA_MASK | (shade << 16) | (shade << 8) | shade
}

pub const COLOR_BLACK: u32 = color_greyscale(0x00);
pub const COLOR_DARK_GREY: u32 = color_greyscale(0x50);
pub const COLOR_ASHEN_GREY: u32 = color_greyscale(0x60);
pub const COLOR_GREY: u32 = color_greyscale(0x80);
pub const COLOR_MEDIUM_GREY: u32 = color_greyscale(0xa0);
pub const COLOR_LIGHT_GREY: u32 = color_greyscale(0xc0);
pub const COLOR_WHITE: u32 = color_greyscale(0xff);

pub const COLOR_TRANSPARENT_WHITE: u32 = 0x80ff_ffff;
pub const COLOR_RED: u32 = 0xffff_0000;
pub const COLOR_BLUE: u32 = 0xff00_00ff;
pub const COLOR_YELLOW: u32 = 0xffff_ff00;
pub const COLOR_LIGHT_RED: u32 = 0xffff_8080;
pub const COLOR_PASTEL_RED: u32 = 0xffff_6060;
pub const COLOR_PASTEL_BLUE: u32 = 0xffc0_c0ff;
pub const COLOR_PASTEL_YELLOW: u32 = 0xffff_ffc0;
pub const COLOR_SUNSHINEYELLOW: u32 = 0xffff_ff40;
pub const COLOR_PINK: u32 = 0xffff_e0e0;
pub const COLOR_LIGHTCYAN: u32 = 0xffe0_ffff;
pub const COLOR_LAVENDER: u32 = 0xffe0_e0ff;
pub const COLOR_BABY_BLUE: u32 = 0xff80_c0ff;
pub const COLOR_LIGHTBLUE: u32 = 0xffd0_d0ff;
pub const COLOR_LIGHT_YELLOW: u32 = 0xffff_ff80;
pub const COLOR_PALEBLUE: u32 = 0xffc0_b0ff;
pub const COLOR_NEONBLUE: u32 = 0xff40_40ff;
pub const COLOR_DEEPBLUE: u32 = 0xff30_30ff;
pub const COLOR_GUI_1: u32 = 0xffe8_f0ff;
pub const COLOR_GUI_2: u32 = 0xffff_e8f0;
pub const COLOR_BARELY_BLUE: u32 = 0xfff0_f0ff;
pub const COLOR_BARELY_RED: u32 = 0xffff_f0f0;
pub const COLOR_DIRTY_PALE_RED: u32 = 0xffc0_a0a0;

pub const COLOR_NONE: u32 = 0x0000_0000;
pub const COLOR_TRANSPARENT: u32 = 0x0000_0000;
pub const COLOR_MENU_ACTIVE_BACKGROUND: u32 = 0x4000_0000;
pub const COLOR_START_MENU_ITEM_INACTIVE: u32 = 0x8030_0000;
pub const COLOR_MENU_ITEM_HIGHLIGHT: u32 = 0x8000_00ff;
pub const COLOR_MENU_ITEM_DEFAULT: u32 = 0x8020_2050;

pub const COLOR_END_TEXT_SHADOW: u32 = 0x00c0_d0d0;
pub const COLOR_MUSIC_ROOM_SONG_TITLE_TEXT: u32 = 0x00c0_e0ff;
pub const COLOR_MUSIC_ROOM_SONG_TITLE_SHADOW: u32 = 0x0030_2080;
pub const COLOR_MUSIC_ROOM_SONG_DESC_TEXT: u32 = 0x00ff_e0c0;
pub const COLOR_MUSIC_ROOM_SONG_DESC_SHADOW: u32 = 0x0030_0000;

// D3DCOLOR is 0xAARRGGBB but stored as BGRA bytes on x86.
pub const COLOR_BLUE_BYTE_IDX: usize = 0;
pub const COLOR_GREEN_BYTE_IDX: usize = 1;
pub const COLOR_RED_BYTE_IDX: usize = 2;
pub const COLOR_ALPHA_BYTE_IDX: usize = 3;

#[must_use]
pub const fn color_channel(color: u32, channel: usize) -> u8 {
    ((color >> (channel * 8)) & 0xff) as u8
}

#[must_use]
pub const fn blue(color: u32) -> u8 {
    color_channel(color, COLOR_BLUE_BYTE_IDX)
}
#[must_use]
pub const fn green(color: u32) -> u8 {
    color_channel(color, COLOR_GREEN_BYTE_IDX)
}
#[must_use]
pub const fn red(color: u32) -> u8 {
    color_channel(color, COLOR_RED_BYTE_IDX)
}
#[must_use]
pub const fn alpha(color: u32) -> u8 {
    color_channel(color, COLOR_ALPHA_BYTE_IDX)
}

}

pub use build_version::*;
pub use chain_priorities::*;
pub use debug_print::*;
pub use memory::*;
pub use midi::*;
pub use result::*;
pub use zun_color::*;

pub use crate::chain::*;
pub use crate::rng::*;
pub use crate::system::global::*;
pub use crate::timer::*;
pub use crate::utils::*;
