//! `Supervisor.hpp` + `Supervisor.cpp` (1.02h).
//!
//! The supervisor owns the global configuration, frame timing, the PBG3
//! archives, the chain state machine and audio selection. Layouts are
//! `#[repr(C)]` with the original field order; Win32/DirectX/DirectInput and
//! the not-yet-ported game objects are no-op shims from [`super::shims`].

use std::ffi::{c_char, c_void};

use crate::compat::{BOOL, D3DVIEWPORT8, D3DXMATRIX, DWORD, FALSE, HINSTANCE, HWND, TRUE};
use crate::core::{
    built_since, file_system, func_chain, set_count_frames_inputs_were_held, set_frame_input,
    set_read_file_size, ChainAddedCallback, ChainCallback, ChainCallbackResult,
    ChainDeletedCallback, ControllerMapping, ZunResult, BUILD_ORDER_102F, BUILD_ORDER_102G,
    GAME_VERSION,
};
use crate::archive::Pbg3Archive;

use super::game_manager::{
    cut_chain as game_manager_cut_chain, register_chain as game_manager_register_chain,
};
use super::shims::{
    self, c_string_eq, copy_c_string, D3dCaps, D3dDeviceShim, D3dInterfaceShim,
    D3dPresentParameters, DidevCaps, DinputDeviceShim, DinputShim, DipropRange,
    MidiOutputShim,
};

// ---------------------------------------------------------------------------
// Constants from Supervisor.hpp and the 1.02h i18n template.
// ---------------------------------------------------------------------------

/// `CONFIG_VERSION` for 1.02h (`GAME_VERSION`).
pub const CONFIG_VERSION: u32 = GAME_VERSION;
/// `REPLAY_VERSION` for 1.02h (`GAME_VERSION`).
pub const REPLAY_VERSION: u32 = GAME_VERSION;

pub const GAME_WINDOW_WIDTH: i32 = 640;
pub const GAME_WINDOW_HEIGHT: i32 = 480;
pub const GAME_REGION_POS_X: f32 = 32.0;
pub const GAME_REGION_POS_Y: f32 = 16.0;
pub const GAME_REGION_WIDTH: f32 = 384.0;
pub const GAME_REGION_HEIGHT: f32 = 448.0;
pub const GAME_REGION_POS_RIGHT: f32 = GAME_REGION_POS_X + GAME_REGION_WIDTH;
pub const GAME_REGION_POS_BOTTOM: f32 = GAME_REGION_POS_Y + GAME_REGION_HEIGHT;
pub const GAME_REGION_LEFT: f32 = 0.0;
pub const GAME_REGION_TOP: f32 = 0.0;
pub const GAME_REGION_RIGHT: f32 = GAME_REGION_LEFT + GAME_REGION_WIDTH;
pub const GAME_REGION_BOTTOM: f32 = GAME_REGION_TOP + GAME_REGION_HEIGHT;
pub const GAME_REGION_CENTER_X: f32 = (GAME_REGION_RIGHT - GAME_REGION_LEFT) / 2.0;
pub const GAME_REGION_CENTER_Y: f32 = (GAME_REGION_BOTTOM - GAME_REGION_TOP) / 2.0;

pub const DEFAULT_LIFE_COUNT: u8 = 2;
pub const DEFAULT_BOMB_COUNT: u8 = 3;

pub const IN_PBG3_INDEX: i32 = 0;
pub const MD_PBG3_INDEX: i32 = 1;
pub const ST_PBG3_INDEX: i32 = 2;
pub const TL_PBG3_INDEX: i32 = 3;
pub const CM_PBG3_INDEX: i32 = 4;
pub const ED_PBG3_INDEX: i32 = 5;
pub const PBG3_ARCHIVE_COUNT: usize = 16;
pub const PBG3_ARCHIVE_NAME_LEN: usize = 32;

const GWL_HINSTANCE: i32 = -6;

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MusicMode {
    Off = 0,
    Wav = 1,
    Midi = 2,
}

impl MusicMode {
    #[must_use]
    pub const fn from_raw(value: u8) -> Self {
        match value {
            1 => Self::Wav,
            2 => Self::Midi,
            _ => Self::Off,
        }
    }
}

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SupervisorState {
    Init = 0,
    MainMenu = 1,
    GameManager = 2,
    NextStage = 3,
    ExitSuccess = 4,
    ExitError = 5,
    ResultScreen = 6,
    ResultScreenFromGame = 7,
    MainMenuReplay = 8,
    MusicRoom = 9,
    Ending = 10,
}

impl SupervisorState {
    #[must_use]
    pub const fn try_from_raw(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::Init),
            1 => Some(Self::MainMenu),
            2 => Some(Self::GameManager),
            3 => Some(Self::NextStage),
            4 => Some(Self::ExitSuccess),
            5 => Some(Self::ExitError),
            6 => Some(Self::ResultScreen),
            7 => Some(Self::ResultScreenFromGame),
            8 => Some(Self::MainMenuReplay),
            9 => Some(Self::MusicRoom),
            10 => Some(Self::Ending),
            _ => None,
        }
    }

    #[must_use]
    pub const fn from_raw(value: i32) -> Self {
        match Self::try_from_raw(value) {
            Some(state) => state,
            None => Self::Init,
        }
    }
}

// Bit positions of `GameConfigOpts`; the original has twenty unnamed bits.
pub(super) const OPT_USE_SW_TEXTURE_BLENDING: u32 = 0;
const OPT_DONT_USE_VERTEX_BUF: u32 = 1;
const OPT_FORCE_16BIT_COLOR_MODE: u32 = 2;
const OPT_CLEAR_BACKBUFFER_ON_REFRESH: u32 = 3;
const OPT_DISPLAY_MINIMUM_GRAPHICS: u32 = 4;
const OPT_SUPPRESS_GOROUD_SHADING: u32 = 5;
pub(crate) const OPT_DISABLE_DEPTH_TEST: u32 = 6;
const OPT_FORCE_60FPS: u32 = 7;
pub(crate) const OPT_DISABLE_COLOR_COMPOSITING: u32 = 8;
const OPT_REFERENCE_RASTERIZER_MODE: u32 = 9;
const OPT_DISABLE_FOG: u32 = 10;
const OPT_DONT_USE_DIRECT_INPUT: u32 = 11;

/// `struct GameConfigOpts` — a packed `u32` bitfield.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GameConfigOpts {
    pub bits: u32,
}

impl GameConfigOpts {
    #[must_use]
    pub const fn get(self, bit: u32) -> BOOL {
        ((self.bits >> bit) & 1) as BOOL
    }
    pub fn set(&mut self, bit: u32, value: BOOL) {
        let mask = 1u32 << bit;
        if value != FALSE {
            self.bits |= mask;
        } else {
            self.bits &= !mask;
        }
    }

    #[must_use]
    pub const fn use_sw_texture_blending(self) -> BOOL {
        self.get(OPT_USE_SW_TEXTURE_BLENDING)
    }
    #[must_use]
    pub const fn dont_use_vertex_buf(self) -> BOOL {
        self.get(OPT_DONT_USE_VERTEX_BUF)
    }
    #[must_use]
    pub const fn force_16bit_color_mode(self) -> BOOL {
        self.get(OPT_FORCE_16BIT_COLOR_MODE)
    }
    #[must_use]
    pub const fn clear_back_buffer_on_refresh(self) -> BOOL {
        self.get(OPT_CLEAR_BACKBUFFER_ON_REFRESH)
    }
    #[must_use]
    pub const fn display_minimum_graphics(self) -> BOOL {
        self.get(OPT_DISPLAY_MINIMUM_GRAPHICS)
    }
    #[must_use]
    pub const fn suppress_gouroud_shading(self) -> BOOL {
        self.get(OPT_SUPPRESS_GOROUD_SHADING)
    }
    #[must_use]
    pub const fn disable_depth_test(self) -> BOOL {
        self.get(OPT_DISABLE_DEPTH_TEST)
    }
    #[must_use]
    pub const fn force_60fps(self) -> BOOL {
        self.get(OPT_FORCE_60FPS)
    }
    #[must_use]
    pub const fn disable_color_compositing(self) -> BOOL {
        self.get(OPT_DISABLE_COLOR_COMPOSITING)
    }
    #[must_use]
    pub const fn reference_rasterizer_mode(self) -> BOOL {
        self.get(OPT_REFERENCE_RASTERIZER_MODE)
    }
    #[must_use]
    pub const fn disable_fog(self) -> BOOL {
        self.get(OPT_DISABLE_FOG)
    }
    #[must_use]
    pub const fn dont_use_direct_input(self) -> BOOL {
        self.get(OPT_DONT_USE_DIRECT_INPUT)
    }
}

const _: () = assert!(std::mem::size_of::<GameConfigOpts>() == 0x4);

/// `struct GameConfiguration`, 1.02h layout (0x38 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct GameConfiguration {
    pub controller_mapping: ControllerMapping,
    /// Two implicit alignment bytes between `controllerMapping` and `version`.
    /// The C++ struct assignment copies them verbatim, so preserve them here.
    pub alignment_padding: [u8; 2],
    pub version: i32,
    pub life_count: u8,
    pub bomb_count: u8,
    pub color_mode_16bit: u8,
    pub music_mode: u8,
    pub play_sounds: u8,
    pub default_difficulty: u8,
    pub windowed: u8,
    /// 0 = fullspeed, 1 = 1/2 speed, 2 = 1/4 speed.
    pub frameskip_config: u8,
    pub pad_x_axis: i16,
    pub pad_y_axis: i16,
    /// Original `unreferenced_fields(0x10)` (fixed 16-byte padding on 32-bit x86).
    pub unreferenced: [u32; 4],
    pub opts: GameConfigOpts,
}

const _: () = assert!(std::mem::size_of::<GameConfiguration>() == 0x38);

impl GameConfiguration {
    #[must_use]
    pub const fn zeroed() -> Self {
        Self {
            controller_mapping: ControllerMapping {
                shoot_button: 0,
                bomb_button: 0,
                focus_button: 0,
                menu_button: 0,
                up_button: 0,
                down_button: 0,
                left_button: 0,
                right_button: 0,
                skip_button: 0,
            },
            alignment_padding: [0; 2],
            version: 0,
            life_count: 0,
            bomb_count: 0,
            color_mode_16bit: 0,
            music_mode: 0,
            play_sounds: 0,
            default_difficulty: 0,
            windowed: 0,
            frameskip_config: 0,
            pad_x_axis: 0,
            pad_y_axis: 0,
            unreferenced: [0; 4],
            opts: GameConfigOpts { bits: 0 },
        }
    }

    /// Decodes the 0x38-byte on-disk `th06.cfg` layout.
    #[must_use]
    pub fn from_bytes(data: &[u8]) -> Option<Self> {
        if data.len() < 0x38 {
            return None;
        }
        let i16_at = |off: usize| i16::from_le_bytes([data[off], data[off + 1]]);
        let u32_at = |off: usize| {
            u32::from_le_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]])
        };
        Some(Self {
            controller_mapping: ControllerMapping {
                shoot_button: i16_at(0x00),
                bomb_button: i16_at(0x02),
                focus_button: i16_at(0x04),
                menu_button: i16_at(0x06),
                up_button: i16_at(0x08),
                down_button: i16_at(0x0a),
                left_button: i16_at(0x0c),
                right_button: i16_at(0x0e),
                skip_button: i16_at(0x10),
            },
            alignment_padding: [data[0x12], data[0x13]],
            version: u32_at(0x14) as i32,
            life_count: data[0x18],
            bomb_count: data[0x19],
            color_mode_16bit: data[0x1a],
            music_mode: data[0x1b],
            play_sounds: data[0x1c],
            default_difficulty: data[0x1d],
            windowed: data[0x1e],
            frameskip_config: data[0x1f],
            pad_x_axis: i16_at(0x20),
            pad_y_axis: i16_at(0x22),
            unreferenced: [u32_at(0x24), u32_at(0x28), u32_at(0x2c), u32_at(0x30)],
            opts: GameConfigOpts {
                bits: u32_at(0x34),
            },
        })
    }

    /// Encodes the 0x38-byte on-disk `th06.cfg` layout.
    #[must_use]
    pub fn to_bytes(&self) -> [u8; 0x38] {
        let mut out = [0u8; 0x38];
        let write_i16 = |buf: &mut [u8], off: usize, v: i16| {
            buf[off..off + 2].copy_from_slice(&v.to_le_bytes());
        };
        let write_u32 = |buf: &mut [u8], off: usize, v: u32| {
            buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
        };
        write_i16(&mut out, 0x00, self.controller_mapping.shoot_button);
        write_i16(&mut out, 0x02, self.controller_mapping.bomb_button);
        write_i16(&mut out, 0x04, self.controller_mapping.focus_button);
        write_i16(&mut out, 0x06, self.controller_mapping.menu_button);
        write_i16(&mut out, 0x08, self.controller_mapping.up_button);
        write_i16(&mut out, 0x0a, self.controller_mapping.down_button);
        write_i16(&mut out, 0x0c, self.controller_mapping.left_button);
        write_i16(&mut out, 0x0e, self.controller_mapping.right_button);
        write_i16(&mut out, 0x10, self.controller_mapping.skip_button);
        out[0x12..0x14].copy_from_slice(&self.alignment_padding);
        write_u32(&mut out, 0x14, self.version as u32);
        out[0x18] = self.life_count;
        out[0x19] = self.bomb_count;
        out[0x1a] = self.color_mode_16bit;
        out[0x1b] = self.music_mode;
        out[0x1c] = self.play_sounds;
        out[0x1d] = self.default_difficulty;
        out[0x1e] = self.windowed;
        out[0x1f] = self.frameskip_config;
        write_i16(&mut out, 0x20, self.pad_x_axis);
        write_i16(&mut out, 0x22, self.pad_y_axis);
        write_u32(&mut out, 0x24, self.unreferenced[0]);
        write_u32(&mut out, 0x28, self.unreferenced[1]);
        write_u32(&mut out, 0x2c, self.unreferenced[2]);
        write_u32(&mut out, 0x30, self.unreferenced[3]);
        write_u32(&mut out, 0x34, self.opts.bits);
        out
    }

    /// The values written when the config file is missing or corrupted.
    pub fn set_defaults(&mut self, music_mode: MusicMode) {
        self.life_count = DEFAULT_LIFE_COUNT;
        self.bomb_count = DEFAULT_BOMB_COUNT;
        self.color_mode_16bit = 0xff;
        self.version = CONFIG_VERSION as i32;
        self.pad_x_axis = 600;
        self.pad_y_axis = 600;
        self.music_mode = music_mode as u8;
        self.play_sounds = 1;
        self.default_difficulty = crate::system::game_manager::Difficulty::Normal as u8;
        self.windowed = 0;
        self.frameskip_config = 0;
        self.controller_mapping = shims::controller_mapping();
        self.opts = GameConfigOpts::default();
        self.opts.set(OPT_USE_SW_TEXTURE_BLENDING, TRUE);
    }
}

impl Default for GameConfiguration {
    fn default() -> Self {
        let mut this = Self::zeroed();
        this.set_defaults(MusicMode::Midi);
        this
    }
}

/// Mirrors the `if (lifeCount >= 5 || ...)` validation chain in `LoadConfig`.
#[must_use]
pub fn is_config_corrupt(cfg: &GameConfiguration, read_file_size: i32) -> bool {
    cfg.life_count >= 5
        || cfg.bomb_count >= 4
        || cfg.color_mode_16bit >= 2
        || cfg.music_mode >= 3
        || cfg.default_difficulty >= 5
        || cfg.play_sounds >= 2
        || cfg.windowed >= 2
        || cfg.frameskip_config >= 3
        || cfg.version != CONFIG_VERSION as i32
        || read_file_size != std::mem::size_of::<GameConfiguration>() as i32
}

/// Result of one input update (the four globals touched by `Supervisor_OnUpdate`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameInputState {
    pub previous: u16,
    pub current: u16,
    pub eighth: u16,
    pub held_count: u16,
}

/// Pure form of the input/repeat block at the top of `Supervisor_OnUpdate`.
#[must_use]
pub fn update_frame_input(
    old_current: u16,
    controller_input: u16,
    held_count: u16,
) -> FrameInputState {
    let previous = old_current;
    let current = controller_input;
    if previous == current {
        let eighth = if held_count >= 30 && held_count.is_multiple_of(8) {
            1
        } else {
            0
        };
        let base = if held_count >= 38 { 30 } else { held_count };
        FrameInputState {
            previous,
            current,
            eighth,
            held_count: base.wrapping_add(1),
        }
    } else {
        FrameInputState {
            previous,
            current,
            eighth: 0,
            held_count: 0,
        }
    }
}

/// Pure form of `Supervisor::TickTimer`.
pub fn tick_timer_with(
    framerate_multiplier: f32,
    game_speed: f32,
    frames: &mut i32,
    subframes: &mut f32,
) {
    if framerate_multiplier <= 0.99 {
        *subframes += game_speed;
        if *subframes >= 1.0 {
            *frames += 1;
            *subframes -= 1.0;
        }
    } else {
        *frames += 1;
    }
}

/// Pure form of `ZunTimer::Increment`.
pub fn timer_increment_with(
    framerate_multiplier: f32,
    game_speed: f32,
    timer: &mut crate::core::ZunTimer,
    value: i32,
) {
    if framerate_multiplier > 0.99 {
        timer.current = timer.current.wrapping_add(value);
    } else if value < 0 {
        timer_decrement_with(framerate_multiplier, game_speed, timer, -value);
    } else {
        timer.previous = timer.current;
        timer.sub_frame += game_speed * value as f32;
        while timer.sub_frame >= 1.0 {
            timer.current += 1;
            timer.sub_frame -= 1.0;
        }
    }
}

/// Pure form of `ZunTimer::Decrement`.
pub fn timer_decrement_with(
    framerate_multiplier: f32,
    game_speed: f32,
    timer: &mut crate::core::ZunTimer,
    value: i32,
) {
    if framerate_multiplier > 0.99 {
        timer.current = timer.current.wrapping_sub(value);
    } else if value < 0 {
        timer_increment_with(framerate_multiplier, game_speed, timer, -value);
    } else {
        timer.previous = timer.current;
        timer.sub_frame -= game_speed * value as f32;
        while timer.sub_frame < 0.0 {
            timer.current -= 1;
            timer.sub_frame += 1.0;
        }
    }
}

// ---------------------------------------------------------------------------
// Supervisor struct.
// ---------------------------------------------------------------------------

#[repr(C)]
pub struct Supervisor {
    pub h_instance: HINSTANCE,
    pub d3d_iface: Option<Box<D3dInterfaceShim>>,
    pub d3d_device: Option<Box<D3dDeviceShim>>,
    pub dinput_iface: Option<Box<DinputShim>>,
    pub keyboard: Option<Box<DinputDeviceShim>>,
    pub controller: Option<Box<DinputDeviceShim>>,
    pub controller_caps: DidevCaps,
    pub hwnd_game_window: HWND,
    pub view_matrix: D3DXMATRIX,
    pub projection_matrix: D3DXMATRIX,
    pub viewport: D3DVIEWPORT8,
    pub present_parameters: D3dPresentParameters,
    pub cfg: GameConfiguration,
    /// Present in 1.02g and later; not a default configuration.
    pub default_config: GameConfiguration,
    pub calc_count: i32,
    pub wanted_state: i32,
    pub cur_state: i32,
    pub prev_state: i32,
    /// Original `unreferenced_fields(0x4)`.
    pub unreferenced: [*mut c_void; 1],
    pub force_redraw_frames: i32,
    pub is_in_ending: BOOL,
    pub vsync_enabled: BOOL,
    pub last_frame_time: i32,
    pub game_speed: f32,
    pub framerate_multiplier: f32,
    pub midi_output: Option<Box<MidiOutputShim>>,
    pub effective_total_frame_time: f32,
    pub target_total_frame_time: f32,
    pub pbg3_archives: [Option<Box<Pbg3Archive>>; PBG3_ARCHIVE_COUNT],
    pub pbg3_archive_names: [[c_char; PBG3_ARCHIVE_NAME_LEN]; PBG3_ARCHIVE_COUNT],
    pub has_d3d_hardware_vertex_processing: u8,
    pub lockable_backbuffer: u8,
    pub color_mode_16_bits: u8,
    /// Original `alignment_padding(0x1)`.
    pub alignment_padding: [u8; 1],
    pub startup_time_before_menu_music: u32,
    pub d3d_caps: D3dCaps,
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<Supervisor>() == 0x4d8);

impl Supervisor {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            h_instance: std::ptr::null_mut(),
            d3d_iface: None,
            d3d_device: None,
            dinput_iface: None,
            keyboard: None,
            controller: None,
            controller_caps: DidevCaps {
                dwSize: 0,
                dwFlags: 0,
                dwDevType: 0,
                dwAxes: 0,
                dwButtons: 0,
                dwPOV: 0,
                dwMinPollInterval: 0,
                dwMaxPollInterval: 0,
                dwReserved1: 0,
                dwReserved2: 0,
                dwFFSamplePeriod: 0,
                dwFFMinTimeResolution: 0,
                dwFirmwareRevision: 0,
                dwHardwareRevision: 0,
                dwFFDriverVersion: 0,
            },
            hwnd_game_window: std::ptr::null_mut(),
            view_matrix: D3DXMATRIX::identity(),
            projection_matrix: D3DXMATRIX::identity(),
            viewport: D3DVIEWPORT8 {
                x: 0,
                y: 0,
                width: 0,
                height: 0,
                minZ: 0.0,
                maxZ: 0.0,
            },
            present_parameters: D3dPresentParameters {
                BackBufferWidth: 0,
                BackBufferHeight: 0,
                BackBufferFormat: 0,
                BackBufferCount: 0,
                MultiSampleType: 0,
                MultiSampleQuality: 0,
                SwapEffect: 0,
                hDeviceWindow: std::ptr::null_mut(),
                Windowed: FALSE,
                EnableAutoDepthStencil: FALSE,
                AutoDepthStencilFormat: 0,
                Flags: 0,
                FullScreen_RefreshRateInHz: 0,
                FullScreen_PresentationInterval: 0,
            },
            cfg: GameConfiguration::zeroed(),
            default_config: GameConfiguration::zeroed(),
            calc_count: 0,
            wanted_state: 0,
            cur_state: 0,
            prev_state: 0,
            unreferenced: [std::ptr::null_mut()],
            force_redraw_frames: 0,
            is_in_ending: FALSE,
            vsync_enabled: FALSE,
            last_frame_time: 0,
            game_speed: 0.0,
            framerate_multiplier: 0.0,
            midi_output: None,
            effective_total_frame_time: 0.0,
            target_total_frame_time: 0.0,
            pbg3_archives: [const { None }; PBG3_ARCHIVE_COUNT],
            pbg3_archive_names: [[0; PBG3_ARCHIVE_NAME_LEN]; PBG3_ARCHIVE_COUNT],
            has_d3d_hardware_vertex_processing: 0,
            lockable_backbuffer: 0,
            color_mode_16_bits: 0,
            alignment_padding: [0],
            startup_time_before_menu_music: 0,
            d3d_caps: D3dCaps::zeroed(),
        }
    }

    #[must_use]
    pub const fn is_forced_60_fps(&self) -> BOOL {
        self.cfg.opts.force_60fps()
    }
    #[must_use]
    pub const fn is_reference_rasterizer_mode(&self) -> BOOL {
        self.cfg.opts.reference_rasterizer_mode()
    }
    #[must_use]
    pub const fn is_fog_disabled(&self) -> BOOL {
        self.cfg.opts.disable_fog()
    }
    #[must_use]
    pub const fn is_shading_disabled(&self) -> BOOL {
        self.cfg.opts.suppress_gouroud_shading()
    }
    #[must_use]
    pub const fn is_vertex_buffer_disabled(&self) -> BOOL {
        self.cfg.opts.dont_use_vertex_buf()
    }
    #[must_use]
    pub const fn is_16bit_color_mode(&self) -> BOOL {
        self.cfg.opts.force_16bit_color_mode()
    }
    #[must_use]
    pub const fn is_minimum_graphics_mode(&self) -> BOOL {
        self.cfg.opts.display_minimum_graphics()
    }
    #[must_use]
    pub const fn is_depth_test_disabled(&self) -> BOOL {
        self.cfg.opts.disable_depth_test()
    }
    #[must_use]
    pub const fn is_color_compositing_disabled(&self) -> BOOL {
        self.cfg.opts.disable_color_compositing()
    }
    #[must_use]
    pub const fn is_dinput_disabled(&self) -> BOOL {
        self.cfg.opts.dont_use_direct_input()
    }
    /// `clearBackBufferOnRefresh | displayMinimumGraphics` (bitwise OR).
    #[must_use]
    pub const fn should_force_backbuffer_clear(&self) -> BOOL {
        self.cfg.opts.clear_back_buffer_on_refresh() | self.cfg.opts.display_minimum_graphics()
    }
    /// `disableColorCompositing | useSwTextureBlending` (bitwise OR).
    #[must_use]
    pub const fn is_software_texturing(&self) -> BOOL {
        self.cfg.opts.disable_color_compositing() | self.cfg.opts.use_sw_texture_blending()
    }
    #[must_use]
    pub const fn is_hardware_blending_disabled(&self) -> BOOL {
        self.cfg.opts.use_sw_texture_blending()
    }
    #[must_use]
    pub const fn should_run_at_60fps(&self) -> BOOL {
        (built_since(BUILD_ORDER_102F)
            && self.is_forced_60_fps() != FALSE
            && self.vsync_enabled != FALSE) as BOOL
    }
    #[must_use]
    pub const fn is_windowed(&self) -> BOOL {
        self.cfg.windowed as BOOL
    }
    #[must_use]
    pub const fn is_not_loading_next_stage(&self) -> BOOL {
        (self.cur_state != SupervisorState::NextStage as i32) as BOOL
    }

    pub fn tick_timer(&self, frames: &mut i32, subframes: &mut f32) {
        tick_timer_with(
            self.framerate_multiplier,
            self.game_speed,
            frames,
            subframes,
        );
    }

    /// `Supervisor::ReleasePbg3` — the original double-releases the archive;
    /// here the destructor is called once and the slot is nulled twice.
    pub fn release_pbg3(&mut self, idx: i32) {
        if idx < 0 || idx as usize >= PBG3_ARCHIVE_COUNT {
            return;
        }
        let slot = idx as usize;
        if let Some(mut archive) = self.pbg3_archives[slot].take() {
            // TODO(port): the original calls Release() explicitly and the PBG3
            // destructor calls it again (double free). Only one release is done.
            archive.Release();
        }
    }

    /// `Supervisor::LoadPbg3`; returns `TRUE` on failure, like the original.
    pub fn load_pbg3(&mut self, idx: i32, filename: &str) -> BOOL {
        if idx < 0 || idx as usize >= PBG3_ARCHIVE_COUNT {
            return TRUE;
        }
        let slot = idx as usize;
        if self.pbg3_archives[slot].is_none()
            || !c_string_eq(&self.pbg3_archive_names[slot], filename)
        {
            self.release_pbg3(idx);
            let mut archive = Box::new(Pbg3Archive::new());
            crate::debug_print!("{} open ...\n", filename);
            let resolved = crate::assets::resolve_path(filename);
            let path_name = resolved
                .as_deref()
                .and_then(std::path::Path::to_str)
                .unwrap_or(filename);
            let load_result = archive.Load(path_name);
            if load_result != FALSE {
                copy_c_string(&mut self.pbg3_archive_names[slot], filename);
                let ver_path = format!("ver{ver:04x}.dat", ver = GAME_VERSION);
                let res = archive.FindEntry(&ver_path);
                self.pbg3_archives[slot] = Some(archive);
                if res < 0 {
                    fatal(shims::ERR_WRONG_DATA_VERSION);
                    return TRUE;
                }
            } else {
                archive.Release();
            }
        }
        FALSE
    }

    /// `Supervisor::LoadConfig`. Zeroes `cfg`, reads the file, validates it,
    /// then writes the resulting configuration back to disk.
    pub fn load_config(&mut self, path: &str) -> ZunResult {
        self.cfg = GameConfiguration::zeroed();
        self.cfg.opts.set(OPT_USE_SW_TEXTURE_BLENDING, TRUE);

        let bytes = file_system::open_path(path, TRUE);
        match bytes {
            Some(data) => {
                set_read_file_size(data.len() as i32);
                match GameConfiguration::from_bytes(&data) {
                    None => {
                        self.cfg.set_defaults(default_music_mode());
                        log(shims::ERR_CONFIG_CORRUPTED);
                    }
                    Some(parsed) => {
                        self.cfg = parsed;
                        if is_config_corrupt(&self.cfg, data.len() as i32) {
                            self.cfg.set_defaults(default_music_mode());
                            log(shims::ERR_CONFIG_CORRUPTED);
                        }
                        // Keep the loaded mapping verbatim for on-disk parity;
                        // the Linux gamepad backend sanitizes legacy placeholder
                        // mappings at input-poll time.
                    }
                }
                shims::set_controller_mapping(self.cfg.controller_mapping);
            }
            None => {
                set_read_file_size(0);
                self.cfg.set_defaults(default_music_mode());
                log(shims::ERR_CONFIG_NOT_FOUND);
            }
        }

        let opts = self.cfg.opts;
        if opts.dont_use_vertex_buf() != FALSE {
            log(shims::ERR_NO_VERTEX_BUFFER);
        }
        if opts.disable_fog() != FALSE {
            log(shims::ERR_NO_FOG);
        }
        if opts.force_16bit_color_mode() != FALSE {
            log(shims::ERR_USE_16BIT_TEXTURES);
        }
        if self.should_force_backbuffer_clear() != FALSE {
            log(shims::ERR_FORCE_BACKBUFFER_CLEAR);
        }
        if opts.display_minimum_graphics() != FALSE {
            log(shims::ERR_DONT_RENDER_ITEMS);
        }
        if opts.suppress_gouroud_shading() != FALSE {
            log(shims::ERR_NO_GOURAUD_SHADING);
        }
        if opts.disable_depth_test() != FALSE {
            log(shims::ERR_NO_DEPTH_TESTING);
        }
        if opts.force_60fps() != FALSE {
            log(shims::ERR_FORCE_60FPS_MODE);
            self.vsync_enabled = FALSE;
        }
        if opts.disable_color_compositing() != FALSE {
            log(shims::ERR_NO_TEXTURE_COLOR_COMPOSITING);
        }
        // Preserves the original duplicate condition (which tests the same
        // option twice and logs the windowed-mode message in that case).
        if opts.disable_color_compositing() != FALSE {
            log(shims::ERR_LAUNCH_WINDOWED);
        }
        if opts.reference_rasterizer_mode() != FALSE {
            log(shims::ERR_FORCE_REFERENCE_RASTERIZER);
        }
        if opts.dont_use_direct_input() != FALSE {
            log(shims::ERR_DO_NOT_USE_DIRECTINPUT);
        }

        let bytes = self.cfg.to_bytes();
        if file_system::write_data_to_file(path, &bytes) != 0 {
            crate::core::GAME_ERROR_CONTEXT.with(|ctx| {
                ctx.borrow_mut()
                    .fatal_fmt_str(shims::ERR_FILE_CANNOT_BE_EXPORTED, &[&path])
            });
            fatal(shims::ERR_FOLDER_HAS_WRITE_PROTECT_OR_DISK_FULL);
            return ZunResult::ZunError;
        }
        ZunResult::ZunSuccess
    }

    /// `Supervisor::ReadMidiFile`, with the original inverted return value.
    pub fn read_midi_file(&mut self, midi_file_idx: u32, path: &str) -> BOOL {
        if MusicMode::from_raw(self.cfg.music_mode) == MusicMode::Midi {
            if let Some(midi) = self.midi_output.as_deref_mut() {
                midi.read_file_data(midi_file_idx, path);
            }
            return FALSE;
        }
        TRUE
    }

    /// `Supervisor::PlayMidiFile`, with the original inverted return value.
    pub fn play_midi_file(&mut self, midi_file_idx: i32) -> BOOL {
        if MusicMode::from_raw(self.cfg.music_mode) == MusicMode::Midi {
            if let Some(midi) = self.midi_output.as_deref_mut() {
                midi.play_file(midi_file_idx);
            }
            // Fall back to WAV stage/boss tracks when WAV assets are present on disk.
            if crate::assets::resolve_path("bgm/th06_01.wav").is_some() {
                return TRUE;
            }
            return FALSE;
        }
        TRUE
    }

    pub fn setup_midi_playback(&self, _path: &str) -> ZunResult {
        match MusicMode::from_raw(self.cfg.music_mode) {
            MusicMode::Midi | MusicMode::Wav => ZunResult::ZunSuccess,
            MusicMode::Off => ZunResult::ZunError,
        }
    }

    /// `Supervisor::PlayAudio`; the original replaces the extension in-place.
    pub fn play_audio(&mut self, path: &str) -> ZunResult {
        let (wav_path, pos_path) = shims::audio_paths(path);
        match MusicMode::from_raw(self.cfg.music_mode) {
            MusicMode::Midi => {
                if let Some(midi) = self.midi_output.as_deref_mut() {
                    midi.load_and_play(path);
                }
                if crate::assets::resolve_path(&wav_path).is_some() {
                    shims::sound_player(|player| {
                        player.load_wav(&wav_path);
                        if player.load_pos(&pos_path) < ZunResult::ZunSuccess as i32 {
                            player.play_bgm(FALSE);
                        } else {
                            player.play_bgm(TRUE);
                        }
                    });
                }
                ZunResult::ZunSuccess
            }
            MusicMode::Wav => {
                shims::sound_player(|player| {
                    player.load_wav(&wav_path);
                    if player.load_pos(&pos_path) < ZunResult::ZunSuccess as i32 {
                        player.play_bgm(FALSE);
                    } else {
                        player.play_bgm(TRUE);
                    }
                });
                ZunResult::ZunSuccess
            }
            MusicMode::Off => ZunResult::ZunError,
        }
    }

    pub fn stop_audio(&mut self) -> ZunResult {
        match MusicMode::from_raw(self.cfg.music_mode) {
            MusicMode::Midi => {
                if let Some(midi) = self.midi_output.as_deref_mut() {
                    midi.stop_playback();
                }
                ZunResult::ZunSuccess
            }
            MusicMode::Wav => {
                shims::sound_player(|player| player.stop_bgm());
                ZunResult::ZunSuccess
            }
            MusicMode::Off => ZunResult::ZunError,
        }
    }

    pub fn fade_out_music(&mut self, fade_out_seconds: f32) -> ZunResult {
        match MusicMode::from_raw(self.cfg.music_mode) {
            MusicMode::Midi => {
                if let Some(midi) = self.midi_output.as_deref_mut() {
                    midi.set_fade_out(1000.0 * fade_out_seconds);
                }
                ZunResult::ZunSuccess
            }
            MusicMode::Wav => {
                let seconds = if self.game_speed == 0.0 || self.game_speed > 1.0 {
                    fade_out_seconds
                } else {
                    fade_out_seconds / self.game_speed
                };
                shims::sound_player(|player| player.fade_out(seconds));
                ZunResult::ZunSuccess
            }
            MusicMode::Off => ZunResult::ZunError,
        }
    }
}

impl Default for Supervisor {
    fn default() -> Self {
        Self::new()
    }
}

thread_local! {
    static G_SUPERVISOR: std::cell::RefCell<Supervisor> =
        const { std::cell::RefCell::new(Supervisor::new()) };
}

/// Applies `f` to the global `g_Supervisor`.
pub fn with_supervisor<R>(f: impl FnOnce(&mut Supervisor) -> R) -> R {
    G_SUPERVISOR.with(|cell| f(&mut cell.borrow_mut()))
}

/// Safe global wrapper for `Supervisor::PlayAudio` that drops `G_SUPERVISOR`
/// before calling into `MidiOutput` / `SoundPlayer` (both read supervisor config).
pub fn play_audio(path: &str) -> ZunResult {
    let (wav_path, pos_path) = shims::audio_paths(path);
    let (mode, mut midi) = with_supervisor(|s| {
        let mode = MusicMode::from_raw(s.cfg.music_mode);
        let midi = if mode == MusicMode::Midi {
            s.midi_output.take()
        } else {
            None
        };
        (mode, midi)
    });
    if let Some(m) = midi.as_deref_mut() {
        m.load_and_play(path);
    }
    if midi.is_some() {
        with_supervisor(|s| s.midi_output = midi);
    }
    match mode {
        MusicMode::Midi => {
            if crate::assets::resolve_path(&wav_path).is_some() {
                shims::sound_player(|player| {
                    player.load_wav(&wav_path);
                    if player.load_pos(&pos_path) < ZunResult::ZunSuccess as i32 {
                        player.play_bgm(FALSE);
                    } else {
                        player.play_bgm(TRUE);
                    }
                });
            }
            ZunResult::ZunSuccess
        }
        MusicMode::Wav => {
            shims::sound_player(|player| {
                player.load_wav(&wav_path);
                if player.load_pos(&pos_path) < ZunResult::ZunSuccess as i32 {
                    player.play_bgm(FALSE);
                } else {
                    player.play_bgm(TRUE);
                }
            });
            ZunResult::ZunSuccess
        }
        MusicMode::Off => ZunResult::ZunError,
    }
}

/// Safe global wrapper for `Supervisor::StopAudio`.
pub fn stop_audio() -> ZunResult {
    let (mode, mut midi) = with_supervisor(|s| {
        let mode = MusicMode::from_raw(s.cfg.music_mode);
        let midi = if mode == MusicMode::Midi {
            s.midi_output.take()
        } else {
            None
        };
        (mode, midi)
    });
    if let Some(m) = midi.as_deref_mut() {
        m.stop_playback();
    }
    if midi.is_some() {
        with_supervisor(|s| s.midi_output = midi);
    }
    match mode {
        MusicMode::Midi => {
            shims::sound_player(|player| player.stop_bgm());
            ZunResult::ZunSuccess
        }
        MusicMode::Wav => {
            shims::sound_player(|player| player.stop_bgm());
            ZunResult::ZunSuccess
        }
        MusicMode::Off => ZunResult::ZunError,
    }
}

/// Safe global wrapper for `Supervisor::FadeOutMusic`.
pub fn fade_out_music(fade_out_seconds: f32) -> ZunResult {
    let (mode, game_speed, mut midi) = with_supervisor(|s| {
        let mode = MusicMode::from_raw(s.cfg.music_mode);
        let midi = if mode == MusicMode::Midi {
            s.midi_output.take()
        } else {
            None
        };
        (mode, s.game_speed, midi)
    });
    if let Some(m) = midi.as_deref_mut() {
        m.set_fade_out(1000.0 * fade_out_seconds);
    }
    if midi.is_some() {
        with_supervisor(|s| s.midi_output = midi);
    }
    match mode {
        MusicMode::Midi => {
            let seconds = if game_speed == 0.0 || game_speed > 1.0 {
                fade_out_seconds
            } else {
                fade_out_seconds / game_speed
            };
            shims::sound_player(|player| player.fade_out(seconds));
            ZunResult::ZunSuccess
        }
        MusicMode::Wav => {
            let seconds = if game_speed == 0.0 || game_speed > 1.0 {
                fade_out_seconds
            } else {
                fade_out_seconds / game_speed
            };
            shims::sound_player(|player| player.fade_out(seconds));
            ZunResult::ZunSuccess
        }
        MusicMode::Off => ZunResult::ZunError,
    }
}

/// Safe global wrapper for `Supervisor::PlayMidiFile` (drops `G_SUPERVISOR`
/// around `MidiOutput` calls).
pub fn play_midi_file(midi_file_idx: i32) -> BOOL {
    let (is_midi, mut midi) = with_supervisor(|s| {
        let is_midi = MusicMode::from_raw(s.cfg.music_mode) == MusicMode::Midi;
        let midi = if is_midi { s.midi_output.take() } else { None };
        (is_midi, midi)
    });
    if is_midi {
        if let Some(m) = midi.as_deref_mut() {
            m.play_file(midi_file_idx);
        }
        if midi.is_some() {
            with_supervisor(|s| s.midi_output = midi);
        }
        if crate::assets::resolve_path("bgm/th06_01.wav").is_some() {
            return TRUE;
        }
        return FALSE;
    }
    TRUE
}

/// Safe global wrapper for `Supervisor::ReadMidiFile` (drops `G_SUPERVISOR`
/// around `MidiOutput` calls).
pub fn read_midi_file(midi_file_idx: u32, path: &str) -> BOOL {
    let (is_midi, mut midi) = with_supervisor(|s| {
        let is_midi = MusicMode::from_raw(s.cfg.music_mode) == MusicMode::Midi;
        let midi = if is_midi { s.midi_output.take() } else { None };
        (is_midi, midi)
    });
    if is_midi {
        if let Some(m) = midi.as_deref_mut() {
            m.read_file_data(midi_file_idx, path);
        }
        if midi.is_some() {
            with_supervisor(|s| s.midi_output = midi);
        }
        return FALSE;
    }
    TRUE
}

/// Safe global wrapper for `Supervisor::SetupMidiPlayback`.
pub fn setup_midi_playback(path: &str) -> ZunResult {
    with_supervisor(|s| s.setup_midi_playback(path))
}

fn log(message: &str) {
    crate::core::GAME_ERROR_CONTEXT.with(|ctx| ctx.borrow_mut().log(message));
}
fn fatal(message: &str) {
    crate::core::GAME_ERROR_CONTEXT.with(|ctx| ctx.borrow_mut().fatal(message));
}
fn debug_print_str(message: &str) {
    crate::debug_print!("{}", message);
}

// ---------------------------------------------------------------------------
// Chain callbacks.
// ---------------------------------------------------------------------------

fn reinit_main_menu(from_replay: bool) -> Option<ChainCallbackResult> {
    with_supervisor(|s| {
        s.cur_state = SupervisorState::MainMenu as i32;
        d3d_device_discard(s);
    });
    let result = shims::main_menu_register_chain(if from_replay { TRUE } else { FALSE });
    if result.is_error() {
        Some(ChainCallbackResult::ExitGameSuccess)
    } else {
        None
    }
}

fn return_to_menu_from_game() -> Option<ChainCallbackResult> {
    game_manager_cut_chain();
    with_supervisor(|s| {
        s.cur_state = SupervisorState::Init as i32;
    });
    shims::save_replay("", b"");
    reinit_main_menu(false)
}

fn d3d_device_discard(s: &mut Supervisor) {
    if let Some(dev) = s.d3d_device.as_deref_mut() {
        dev.resource_manager_discard_bytes(0);
    }
}

fn d3d_device_present_and_reset() {
    with_supervisor(|s| {
        let params = s.present_parameters;
        if let Some(dev) = s.d3d_device.as_deref_mut()
            && crate::compat::failed(dev.present()) {
                let _ = dev.reset(&params);
            }
    });
}

fn update_input_state() {
    shims::sound_player(|player| player.update_fades());
    let state = update_frame_input(
        crate::core::cur_frame_input(),
        shims::controller_get_input(),
        crate::core::count_frames_inputs_were_held(),
    );
    set_frame_input(state.previous, state.current, state.eighth);
    set_count_frames_inputs_were_held(state.held_count);
}

/// The values used when a config file is missing or corrupt and the game has
/// to probe for the stage-1 WAV track before selecting the fallback music mode.
fn default_music_mode() -> MusicMode {
    if crate::assets::resolve_path("bgm/th06_01.wav").is_some() {
        MusicMode::Wav
    } else {
        debug_print_str(shims::ERR_NO_WAVE_FILE);
        MusicMode::Midi
    }
}

/// `Supervisor_OnUpdate` — the global state machine.
pub extern "C" fn supervisor_on_update(arg: *mut c_void) -> ChainCallbackResult {
    if arg.is_null() {
        return ChainCallbackResult::Continue;
    }
    update_input_state();

    // Verification-only direct state entry used by `verify_gameplay` to
    // exercise the real ending loader/script with real ED/TL assets without
    // replaying a full six-stage run. Normal runs never set this variable.
    if with_supervisor(|s| s.cur_state == -1)
        && std::env::var_os("TH06_VERIFY_START_ENDING").is_some()
    {
        crate::system::game_manager::with_game_manager(|gm| {
            gm.difficulty = crate::system::game_manager::Difficulty::Normal as i32;
            gm.character = 0;
            gm.shot_type = 0;
            gm.current_stage = crate::system::game_manager::StageNumber::Stage6 as i32;
            gm.is_in_practice_mode = 0;
            gm.is_in_replay = FALSE;
            gm.continues_used = 0;
            gm.current_power = 0;
            gm.is_game_completed = 0;
        });
        with_supervisor(|s| {
            s.cur_state = SupervisorState::Ending as i32;
            s.wanted_state = s.cur_state;
        });
        if shims::ending_register_chain().is_error() {
            return ChainCallbackResult::ExitGameSuccess;
        }
        return ChainCallbackResult::Continue;
    }

    let transition = with_supervisor(|s| {
        if s.wanted_state != s.cur_state {
            s.prev_state = s.wanted_state;
            Some((s.wanted_state, s.cur_state))
        } else {
            None
        }
    });

    if let Some((wanted_raw, current_raw)) = transition {
        let wanted = SupervisorState::try_from_raw(wanted_raw);
        let current = SupervisorState::from_raw(current_raw);
        let early = match wanted {
            Some(SupervisorState::Init) => reinit_main_menu(false),
            Some(SupervisorState::MainMenu) => match current {
                SupervisorState::ExitSuccess => Some(ChainCallbackResult::ExitGameSuccess),
                SupervisorState::GameManager => {
                    if game_manager_register_chain().is_error() {
                        Some(ChainCallbackResult::ExitGameSuccess)
                    } else {
                        None
                    }
                }
                SupervisorState::ExitError => Some(ChainCallbackResult::ExitGameError),
                SupervisorState::ResultScreen => {
                    if shims::result_screen_register_chain(false).is_error() {
                        Some(ChainCallbackResult::ExitGameSuccess)
                    } else {
                        None
                    }
                }
                SupervisorState::MusicRoom => {
                    if shims::music_room_register_chain().is_error() {
                        Some(ChainCallbackResult::ExitGameSuccess)
                    } else {
                        None
                    }
                }
                SupervisorState::Ending => {
                    game_manager_cut_chain();
                    if shims::ending_register_chain().is_error() {
                        Some(ChainCallbackResult::ExitGameSuccess)
                    } else {
                        None
                    }
                }
                _ => None,
            },
            Some(SupervisorState::ResultScreen) => match current {
                SupervisorState::ExitSuccess => Some(ChainCallbackResult::ExitGameSuccess),
                SupervisorState::MainMenu => {
                    with_supervisor(|s| s.cur_state = SupervisorState::Init as i32);
                    reinit_main_menu(false)
                }
                _ => None,
            },
            Some(SupervisorState::GameManager) => match current {
                SupervisorState::ExitSuccess => Some(ChainCallbackResult::ExitGameSuccess),
                SupervisorState::MainMenu => return_to_menu_from_game(),
                SupervisorState::ResultScreenFromGame => {
                    game_manager_cut_chain();
                    if shims::result_screen_register_chain(true).is_error() {
                        Some(ChainCallbackResult::ExitGameSuccess)
                    } else {
                        None
                    }
                }
                SupervisorState::NextStage => {
                    game_manager_cut_chain();
                    if game_manager_register_chain().is_error() {
                        Some(ChainCallbackResult::ExitGameSuccess)
                    } else if built_since(BUILD_ORDER_102G)
                        && with_supervisor(|s| s.cur_state == SupervisorState::MainMenu as i32)
                    {
                        return_to_menu_from_game()
                    } else {
                        with_supervisor(|s| s.cur_state = SupervisorState::GameManager as i32);
                        None
                    }
                }
                SupervisorState::MainMenuReplay => {
                    game_manager_cut_chain();
                    with_supervisor(|s| s.cur_state = SupervisorState::Init as i32);
                    shims::save_replay("", b"");
                    with_supervisor(|s| {
                        s.cur_state = SupervisorState::MainMenu as i32;
                        d3d_device_discard(s);
                    });
                    if shims::main_menu_register_chain(TRUE).is_error() {
                        Some(ChainCallbackResult::ExitGameSuccess)
                    } else {
                        None
                    }
                }
                SupervisorState::Ending => {
                    game_manager_cut_chain();
                    if shims::ending_register_chain().is_error() {
                        Some(ChainCallbackResult::ExitGameSuccess)
                    } else {
                        None
                    }
                }
                _ => None,
            },
            Some(SupervisorState::ResultScreenFromGame) => match current {
                SupervisorState::ExitSuccess => {
                    shims::save_replay("", b"");
                    Some(ChainCallbackResult::ExitGameSuccess)
                }
                SupervisorState::MainMenu => {
                    with_supervisor(|s| s.cur_state = SupervisorState::Init as i32);
                    shims::save_replay("", b"");
                    reinit_main_menu(false)
                }
                _ => None,
            },
            Some(SupervisorState::MusicRoom) => match current {
                SupervisorState::ExitSuccess => Some(ChainCallbackResult::ExitGameSuccess),
                SupervisorState::MainMenu => {
                    with_supervisor(|s| s.cur_state = SupervisorState::Init as i32);
                    reinit_main_menu(false)
                }
                _ => None,
            },
            Some(SupervisorState::Ending) => match current {
                SupervisorState::ExitSuccess => Some(ChainCallbackResult::ExitGameSuccess),
                SupervisorState::MainMenu => {
                    with_supervisor(|s| s.cur_state = SupervisorState::Init as i32);
                    reinit_main_menu(false)
                }
                SupervisorState::ResultScreenFromGame => {
                    if shims::result_screen_register_chain(true).is_error() {
                        Some(ChainCallbackResult::ExitGameSuccess)
                    } else {
                        None
                    }
                }
                _ => None,
            },
            Some(
                SupervisorState::NextStage
                | SupervisorState::ExitSuccess
                | SupervisorState::ExitError
                | SupervisorState::MainMenuReplay,
            )
            | None => None,
        };
        if let Some(result) = early {
            return result;
        }
        set_frame_input(0, 0, 0);
    }

    with_supervisor(|s| {
        s.wanted_state = s.cur_state;
        s.calc_count = s.calc_count.wrapping_add(1);
    });
    ChainCallbackResult::Continue
}

thread_local! {
    // C++ `static DWORD g_LastTime = timeGetTime();` initializes on the first
    // call, not to zero (which is the machine uptime on the first frame).
    static FPS_LAST_TIME: std::cell::Cell<Option<DWORD>> = const { std::cell::Cell::new(None) };
    static FPS_FRAMES: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    static LAST_FPS_TEXT: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// `DrawFpsCounter`, adapted from the original fps_disp sample.
pub fn draw_fps_counter() {
    let cur_time = shims::time_get_time();
    let last_time = FPS_LAST_TIME.with(|c| c.get().unwrap_or_else(|| {
        c.set(Some(cur_time));
        cur_time
    }));
    let frameskip = with_supervisor(|s| s.cfg.frameskip_config as u32);
    let frames = FPS_FRAMES.with(|c| {
        let value = c.get() + 1 + frameskip;
        c.set(value);
        value
    });
    // Preserve the original comparison order (`500 <= curTime - lastTime`).
    if 500u32 <= cur_time.wrapping_sub(last_time) {
        let elapsed = cur_time.wrapping_sub(last_time) as f32 / 1000.0;
        let fps = frames as f32 / elapsed;
        FPS_LAST_TIME.with(|c| c.set(Some(cur_time)));
        FPS_FRAMES.with(|c| c.set(0));
        LAST_FPS_TEXT.with(|cell| {
            *cell.borrow_mut() = format!("{fps:.2}fps");
        });
        let in_gameplay = crate::system::game_manager::with_game_manager(|gm| gm.is_in_gameplay);
        if in_gameplay != 0 {
            with_supervisor(|s| {
                let frame_time = 60.0 / s.framerate_multiplier;
                s.target_total_frame_time += frame_time;
                if frame_time * 0.9 < fps {
                    s.effective_total_frame_time += frame_time;
                } else if frame_time * 0.7 < fps {
                    s.effective_total_frame_time += frame_time * 0.8;
                } else if fps > frame_time * 0.5 {
                    s.effective_total_frame_time += frame_time * 0.6;
                } else {
                    s.effective_total_frame_time += frame_time * 0.5;
                }
            });
        }
    }
    if with_supervisor(|s| s.is_in_ending == FALSE) {
        LAST_FPS_TEXT.with(|cell| {
            let text = cell.borrow();
            crate::ui::ascii_manager::with_ascii_manager(|am| {
                am.add_string(&crate::compat::D3DXVECTOR3::new(512.0, 464.0, 0.0), &text);
            });
        });
    }
}

/// `Supervisor_OnDraw`.
pub extern "C" fn supervisor_on_draw(_arg: *mut c_void) -> ChainCallbackResult {
    shims::anm_manager(|anm| {
        anm.clear_vertex_shader();
        anm.clear_sprite();
        anm.clear_texture();
        anm.clear_color_op();
        anm.clear_blend_mode();
        anm.clear_z_write();
    });
    draw_fps_counter();
    ChainCallbackResult::Continue
}

/// `EnumGameControllerDevicesCallback` for DirectInput. TODO(port): the shim
/// reports no attached devices, so the callback is never invoked in this build.
#[allow(dead_code)]
fn enum_game_controller_devices_callback(_device: *const c_void, s: &mut Supervisor) -> BOOL {
    if s.controller.is_none() {
        let mut device: Option<Box<DinputDeviceShim>> = None;
        let result = match s.dinput_iface.as_deref() {
            None => crate::compat::E_FAIL,
            Some(dinput) => dinput.create_device(1, &mut device, std::ptr::null_mut()),
        };
        if crate::compat::failed(result) {
            return TRUE;
        }
        s.controller = device;
        return FALSE;
    }
    TRUE
}

/// `EnumGameControllerObjectsCallback` — sets the axis range from -1000..1000.
#[allow(dead_code)]
fn enum_game_controller_objects_callback(object_type: DWORD, context: *mut c_void) -> BOOL {
    let _ = context;
    if object_type & shims::DIDFT_AXIS == 0 {
        return TRUE;
    }
    let range = DipropRange::for_axis(object_type);
    // TODO(port): DirectInput is a no-op shim, so SetProperty cannot fail.
    let _ = range;
    TRUE
}

fn release_dinput_device(device: &mut Option<Box<DinputDeviceShim>>) {
    if let Some(dev) = device.take() {
        dev.unacquire();
    }
}

/// `SetupDInput`; all Win32/DirectInput calls are documented no-ops.
pub fn setup_dinput(s: &mut Supervisor) -> ZunResult {
    let _h_inst = shims::get_window_long(s.hwnd_game_window, GWL_HINSTANCE);
    if built_since(BUILD_ORDER_102G) && s.is_dinput_disabled() != FALSE {
        return ZunResult::ZunError;
    }
    let mut dinput: Option<Box<DinputShim>> = None;
    if crate::compat::failed(shims::direct_input8_create(
        std::ptr::null_mut(),
        shims::DIRECTINPUT_VERSION,
        std::ptr::null(),
        &mut dinput,
        std::ptr::null_mut(),
    )) {
        s.dinput_iface = None;
        log(shims::ERR_DIRECTINPUT_NOT_AVAILABLE);
        return ZunResult::ZunError;
    }
    s.dinput_iface = dinput;

    let mut keyboard: Option<Box<DinputDeviceShim>> = None;
    let create_res = match s.dinput_iface.as_deref() {
        Some(di) => di.create_device(shims::GUID_SYS_KEYBOARD, &mut keyboard, std::ptr::null_mut()),
        None => crate::compat::E_FAIL,
    };
    if crate::compat::failed(create_res) {
        release_dinput_interface(s);
        log(shims::ERR_DIRECTINPUT_NOT_AVAILABLE);
        return ZunResult::ZunError;
    }
    if keyboard.is_none() {
        release_dinput_interface(s);
        log(shims::ERR_DIRECTINPUT_NOT_AVAILABLE);
        return ZunResult::ZunError;
    }
    s.keyboard = keyboard;

    let data_format_res = s
        .keyboard
        .as_deref()
        .map_or(crate::compat::E_FAIL, |kb| kb.set_data_format(std::ptr::null()));
    if crate::compat::failed(data_format_res) {
        release_dinput_device(&mut s.keyboard);
        release_dinput_interface(s);
        log(shims::ERR_DIRECTINPUT_SETDATAFORMAT_NOT_AVAILABLE);
        return ZunResult::ZunError;
    }
    let coop_res = s.keyboard.as_deref().map_or(crate::compat::E_FAIL, |kb| {
        kb.set_cooperative_level(
            s.hwnd_game_window,
            shims::DISCL_NONEXCLUSIVE | shims::DISCL_FOREGROUND | shims::DISCL_NOWINKEY,
        )
    });
    if crate::compat::failed(coop_res) {
        release_dinput_device(&mut s.keyboard);
        release_dinput_interface(s);
        log(shims::ERR_DIRECTINPUT_SETCOOPERATIVELEVEL_NOT_AVAILABLE);
        return ZunResult::ZunError;
    }
    // Since 1.02 the original ignores the Acquire result.
    if let Some(kb) = s.keyboard.as_deref() {
        let _ = kb.acquire();
    }
    log(shims::ERR_DIRECTINPUT_INITIALIZED);

    // TODO(port): the no-op `EnumDevices` does not create a controller; keep
    // the callback registered so the original call sequence is visible.
    let s_ptr = s as *mut Supervisor as *mut c_void;
    if let Some(di) = s.dinput_iface.as_deref() {
        let _ = di.enum_devices(
            shims::DI8DEVCLASS_GAMECTRL,
            enum_game_controller_devices_callback as *const () as usize,
            s_ptr,
            shims::DIEDFL_ATTACHEDONLY,
        );
    }
    let hwnd = s.hwnd_game_window;
    if let Some(ctrl) = s.controller.as_deref() {
        let _ = ctrl.set_data_format(std::ptr::null());
        let _ = ctrl.set_cooperative_level(hwnd, shims::DISCL_EXCLUSIVE | shims::DISCL_FOREGROUND);
        s.controller_caps = DidevCaps::default();
        s.controller_caps.dwSize = std::mem::size_of::<DidevCaps>() as DWORD;
        ctrl.get_capabilities(&mut s.controller_caps);
        let _ = ctrl.enum_objects(
            enum_game_controller_objects_callback as *const () as usize,
            std::ptr::null_mut(),
            shims::DIDFT_ALL,
        );
        log(shims::ERR_PAD_FOUND);
    }
    ZunResult::ZunSuccess
}

fn release_dinput_interface(s: &mut Supervisor) {
    s.dinput_iface = None;
}

/// `Supervisor_AddedCallback`.
pub extern "C" fn supervisor_added_callback(_arg: *mut c_void) -> ZunResult {
    let failed_in = with_supervisor(|s| {
        for archive in s.pbg3_archives.iter_mut() {
            *archive = None;
        }
        s.load_pbg3(IN_PBG3_INDEX, shims::IN_DAT_FILE) != FALSE
    });
    if failed_in {
        return ZunResult::ZunError;
    }
    shims::anm_manager(|anm| {
        let _ = anm.load_surface(0, "data/title/th06logo.jpg");
        anm.copy_surface_to_back_buffer(0, 0, 0, 0, 0);
    });
    d3d_device_present_and_reset();
    shims::anm_manager(|anm| anm.copy_surface_to_back_buffer(0, 0, 0, 0, 0));
    d3d_device_present_and_reset();
    shims::anm_manager(|anm| anm.unload_surface(0));

    let startup_time = shims::time_get_time();
    with_supervisor(|s| {
        s.startup_time_before_menu_music = startup_time;
        let _ = setup_dinput(s);
        s.midi_output = Some(Box::new(MidiOutputShim::default()));
    });
    // C++ calls `timeGetTime()` again for `g_Rng.Initialize`.
    crate::core::init_rng(shims::time_get_time() as u16);
    shims::sound_player(|player| player.init_sound_buffers());
    if shims::anm_manager(|anm| {
        anm.load_anm(
            crate::game::AnmFileIdx::AnmFileText as i32,
            "data/text.anm",
            crate::game::ANM_OFFSET_TEXT,
        )
    })
    .is_error()
    {
        return ZunResult::ZunError;
    }
    if shims::ascii_manager_register_chain().is_error() {
        log(shims::ERR_ASCIIMANAGER_INIT_FAILED);
        return ZunResult::ZunError;
    }
    with_supervisor(|s| s.force_redraw_frames = 0);
    shims::anm_manager(|anm| anm.setup_vertex_buffer());
    shims::text_helper_create_text_buffer();
    let failed_md = with_supervisor(|s| {
        s.release_pbg3(IN_PBG3_INDEX);
        s.load_pbg3(MD_PBG3_INDEX, shims::MD_DAT_FILE) != FALSE
    });
    if failed_md {
        return ZunResult::ZunError;
    }
    ZunResult::ZunSuccess
}

/// `Supervisor_DeletedCallback`.
pub extern "C" fn supervisor_deleted_callback(_arg: *mut c_void) -> ZunResult {
    shims::anm_manager(|anm| anm.release_vertex_buffer());
    with_supervisor(|s| {
        for idx in 0..PBG3_ARCHIVE_COUNT as i32 {
            s.release_pbg3(idx);
        }
    });
    shims::anm_manager(|anm| anm.unload_anm(0));
    shims::ascii_manager_cut_chain();
    shims::sound_player(|player| player.stop_bgm());
    let midi = with_supervisor(|s| s.midi_output.take());
    if let Some(mut midi) = midi {
        midi.stop_playback();
    }
    shims::save_replay("", b"");
    shims::text_helper_release_text_buffer();
    with_supervisor(|s| {
        release_dinput_device(&mut s.keyboard);
        release_dinput_device(&mut s.controller);
        release_dinput_interface(s);
    });
    ZunResult::ZunSuccess
}

/// `Supervisor_RegisterChain`.
pub fn supervisor_register_chain() -> ZunResult {
    install_timer_hooks();
    with_supervisor(|s| {
        s.wanted_state = 0;
        s.cur_state = -1;
        s.calc_count = 0;
    });

    let chain_mgr = func_chain();
    let sentinel = std::ptr::dangling_mut::<c_void>();
    let calc = chain_mgr.create_elem_with(
        supervisor_on_update as ChainCallback,
        sentinel,
        Some(supervisor_added_callback as ChainAddedCallback),
        Some(supervisor_deleted_callback as ChainDeletedCallback),
    );
    if chain_mgr
        .add_to_calc_chain(calc, crate::core::TH_CHAIN_PRIO_CALC_SUPERVISOR)
        .is_error()
    {
        return ZunResult::ZunError;
    }

    let draw =
        chain_mgr.create_elem_with(supervisor_on_draw as ChainCallback, sentinel, None, None);
    let _ = chain_mgr.add_to_draw_chain(draw, crate::core::TH_CHAIN_PRIO_DRAW_SUPERVISOR);
    ZunResult::ZunSuccess
}

/// `ZunTimer::Initialize` (the C++ version starts `previous` at -1).
pub fn timer_initialize(timer: &mut crate::core::ZunTimer) {
    timer.previous = -1;
    timer.sub_frame = 0.0;
    timer.current = 0;
}

/// `ZunTimer::Increment`, using the live supervisor's frame pacing settings.
pub fn timer_increment(timer: &mut crate::core::ZunTimer, value: i32) {
    let (mult, speed) = with_supervisor(|s| (s.framerate_multiplier, s.game_speed));
    timer_increment_with(mult, speed, timer, value);
}

/// `ZunTimer::Decrement`, using the live supervisor's frame pacing settings.
pub fn timer_decrement(timer: &mut crate::core::ZunTimer, value: i32) {
    let (mult, speed) = with_supervisor(|s| (s.framerate_multiplier, s.game_speed));
    timer_decrement_with(mult, speed, timer, value);
}

/// Installs the supervisor's `Timer` hooks in the crate-root `timer` module.
pub fn install_timer_hooks() {
    fn tick(frames: &mut i32, subframes: &mut f32) {
        let (mult, speed) = with_supervisor(|s| (s.framerate_multiplier, s.game_speed));
        tick_timer_with(mult, speed, frames, subframes);
    }
    fn increment(timer: &mut crate::core::ZunTimer, value: i32) {
        timer_increment(timer, value);
    }
    fn decrement(timer: &mut crate::core::ZunTimer, value: i32) {
        timer_decrement(timer, value);
    }
    crate::core::set_tick_timer(tick);
    crate::core::set_timer_increment_hook(increment);
    crate::core::set_timer_decrement_hook(decrement);
}

#[cfg(test)]
mod tests {
    use std::mem::offset_of;

    use super::*;

    #[test]
    fn version_constants() {
        assert_eq!(CONFIG_VERSION, 0x0102);
        assert_eq!(REPLAY_VERSION, GAME_VERSION);
        assert_eq!(
            crate::replay::file_format::ReplayFileHeader::default().version,
            0x0102
        );
    }

    #[test]
    fn enum_discriminants() {
        assert_eq!(MusicMode::Off as i32, 0);
        assert_eq!(MusicMode::Wav as i32, 1);
        assert_eq!(MusicMode::Midi as i32, 2);
        assert_eq!(SupervisorState::Init as i32, 0);
        assert_eq!(SupervisorState::MainMenu as i32, 1);
        assert_eq!(SupervisorState::Ending as i32, 10);
        assert_eq!(
            SupervisorState::from_raw(8),
            SupervisorState::MainMenuReplay
        );
        assert_eq!(SupervisorState::from_raw(-1), SupervisorState::Init);
        assert_eq!(SupervisorState::try_from_raw(-1), None);
        assert_eq!(SupervisorState::try_from_raw(11), None);
        assert_eq!(
            SupervisorState::try_from_raw(7),
            Some(SupervisorState::ResultScreenFromGame)
        );
        assert_eq!(MusicMode::from_raw(99), MusicMode::Off);
    }

    #[test]
    fn config_roundtrip_preserves_alignment_padding() {
        let mut cfg = GameConfiguration::zeroed();
        cfg.alignment_padding = [0x12, 0x34];
        cfg.life_count = 3;
        cfg.opts.set(OPT_USE_SW_TEXTURE_BLENDING, TRUE);
        let bytes = cfg.to_bytes();
        assert_eq!(&bytes[0x12..0x14], &[0x12, 0x34]);
        let parsed = GameConfiguration::from_bytes(&bytes).expect("full config");
        assert_eq!(parsed.alignment_padding, [0x12, 0x34]);
        assert_eq!(parsed.life_count, 3);
        assert_eq!(parsed.opts, cfg.opts);
        assert_eq!(parsed.to_bytes(), bytes);
    }

    #[test]
    fn config_bitfields() {
        let mut opts = GameConfigOpts::default();
        assert_eq!(opts.use_sw_texture_blending(), FALSE);
        opts.set(OPT_USE_SW_TEXTURE_BLENDING, TRUE);
        opts.set(OPT_FORCE_60FPS, TRUE);
        assert_eq!(opts.use_sw_texture_blending(), TRUE);
        assert_eq!(opts.force_60fps(), TRUE);
        assert_eq!(opts.disable_fog(), FALSE);
        opts.set(OPT_FORCE_60FPS, FALSE);
        assert_eq!(opts.bits, 1);
    }

    #[test]
    fn config_corruption_checks() {
        let size = std::mem::size_of::<GameConfiguration>() as i32;
        let mut cfg = GameConfiguration::zeroed();
        cfg.set_defaults(MusicMode::Midi);
        // The default 0xff color mode is the original's "auto" marker and is
        // deliberately rejected by the validation chain on a subsequent load.
        assert!(is_config_corrupt(&cfg, size));
        cfg.color_mode_16bit = 0;
        assert!(!is_config_corrupt(&cfg, size));
        cfg.life_count = 5;
        assert!(is_config_corrupt(&cfg, size));
        cfg.life_count = 2;
        assert!(is_config_corrupt(&cfg, size - 1));
        assert!(!is_config_corrupt(&cfg, size));
    }

    #[test]
    fn input_repeat_helper() {
        let state = update_frame_input(0x0001, 0x0001, 29);
        assert_eq!(state.eighth, 0);
        assert_eq!(state.held_count, 30);
        let state = update_frame_input(1, 1, 32);
        assert_eq!(state.eighth, 1);
        let state = update_frame_input(1, 1, 38);
        assert_eq!(state.eighth, 0);
        assert_eq!(state.held_count, 31);
        let state = update_frame_input(1, 2, 38);
        assert_eq!(state.previous, 1);
        assert_eq!(state.current, 2);
        assert_eq!(state.held_count, 0);
    }

    #[test]
    fn frame_timing_helpers() {
        let mut frames = 5;
        let mut sub = 0.0;
        tick_timer_with(1.0, 1.0, &mut frames, &mut sub);
        assert_eq!(frames, 6);
        tick_timer_with(0.5, 0.5, &mut frames, &mut sub);
        assert_eq!(frames, 6);
        assert!((sub - 0.5).abs() < 1e-6);
        tick_timer_with(0.5, 0.5, &mut frames, &mut sub);
        assert_eq!(frames, 7);
        assert!(sub.abs() < 1e-6);
    }

    #[test]
    fn timer_helpers_respect_framerate_multiplier() {
        let mut timer = crate::core::ZunTimer::new();
        timer.current = 10;
        timer_increment_with(1.0, 1.0, &mut timer, 3);
        assert_eq!(timer.current, 13);
        timer_increment_with(0.5, 1.0, &mut timer, 2);
        assert_eq!(timer.current, 15);
        assert!((timer.sub_frame - 0.0).abs() < 1e-6);
        timer_decrement_with(0.5, 1.0, &mut timer, 1);
        assert_eq!(timer.current, 14);
        assert!((timer.sub_frame - 0.0).abs() < 1e-6);
    }

    #[test]
    fn supervisor_accessors_and_field_order() {
        let s = Supervisor::new();
        assert_eq!(s.cur_state, 0);
        assert_eq!(s.framerate_multiplier, 0.0);
        assert!(offset_of!(Supervisor, h_instance) < offset_of!(Supervisor, d3d_device));
        assert!(offset_of!(Supervisor, cfg) < offset_of!(Supervisor, default_config));
        assert!(offset_of!(Supervisor, pbg3_archives) < offset_of!(Supervisor, pbg3_archive_names));
        assert!(
            offset_of!(Supervisor, startup_time_before_menu_music)
                < offset_of!(Supervisor, d3d_caps)
        );
    }

    #[test]
    fn supervisor_predicates() {
        let mut s = Supervisor::new();
        assert_eq!(s.is_not_loading_next_stage(), TRUE);
        s.cur_state = SupervisorState::NextStage as i32;
        assert_eq!(s.is_not_loading_next_stage(), FALSE);
        s.cfg.windowed = 1;
        assert_eq!(s.is_windowed(), TRUE);
        s.cfg.opts.set(OPT_CLEAR_BACKBUFFER_ON_REFRESH, TRUE);
        assert_eq!(s.should_force_backbuffer_clear(), TRUE);
        s.vsync_enabled = TRUE;
        s.cfg.opts.set(OPT_FORCE_60FPS, TRUE);
        assert_eq!(s.should_run_at_60fps(), TRUE);
        s.vsync_enabled = FALSE;
        assert_eq!(s.should_run_at_60fps(), FALSE);
    }

    #[cfg(target_pointer_width = "32")]
    #[test]
    fn original_sizes() {
        assert_eq!(std::mem::size_of::<GameConfigOpts>(), 0x4);
        assert_eq!(std::mem::size_of::<GameConfiguration>(), 0x38);
        assert_eq!(std::mem::size_of::<Supervisor>(), 0x4d8);
    }
}
