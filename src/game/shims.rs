//! Placeholders for game types that have not been ported yet.
//!
//! None of the four files translated so far (`AnmIdx`, `AnmVm`, `Effect`,
//! `ReplayData`) need these; they exist so later game modules can reference
//! the names without editing anything outside `src/game/`.
//!
//! The `ScreenEffect`, `EffectManager`, `ItemManager` and `MusicRoom` ports
//! additionally need renderer/manager globals. Everything below is a
//! deliberately inert stand-in: the game logic and control flow are real,
//! but no rendering, audio or asset loading happens until those systems are
//! ported. Every such item is marked `TODO(port)`.

use std::cell::RefCell;

use crate::compat::{BOOL, D3DCOLOR, D3DVIEWPORT8, D3DXVECTOR3, FALSE, HRESULT};
use crate::core::{Float2, ZunResult};

use super::anm_vm::AnmVm;

/// TODO(port): replace with the real `Sprite` from `Sprite.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Sprite {
    /// TODO(port): real fields.
    pub unused: u8,
}

/// TODO(port): replace with the real `AnmManager` from `AnmManager.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct AnmManager {
    /// TODO(port): real fields.
    pub unused: u8,
}

/// TODO(port): `SCRIPT_RUNNING` from `AnmManager.hpp` (the only `RunAnm`
/// status the manager code distinguishes).
pub const SCRIPT_RUNNING: i32 = 0;

impl AnmManager {
    /// TODO(port): wire to the real `AnmManager::SetScript`.
    pub fn set_script(&mut self, _vm: &mut AnmVm, _script: i32) {}

    /// TODO(port): wire to the real `AnmManager::RunAnm`; the real manager
    /// advances the VM and can return a finished status.
    #[must_use]
    pub fn run_anm(&mut self, _vm: &mut AnmVm) -> i32 {
        SCRIPT_RUNNING
    }

    /// TODO(port): wire to the real `AnmManager::Draw2D`.
    pub fn draw_2d(&mut self, _vm: &AnmVm) {}

    /// TODO(port): wire to the real `AnmManager::Draw3DRotated`.
    pub fn draw_3d_rotated(&mut self, _vm: &AnmVm) {}

    /// TODO(port): wire to the real `AnmManager::SetNewSprite`.
    pub fn set_new_sprite(&mut self, _vm: &mut AnmVm, _sprite: i32) {}

    /// TODO(port): wire to the real `AnmManager::SetSprite`.
    pub fn set_sprite(&mut self, _vm: &mut AnmVm, _sprite: i32) {}

    /// TODO(port): wire to the real `AnmManager::SetScript` (used by the
    /// effect manager's `SpawnParticles`).
    pub fn load_anm(&mut self, _file: i32, _path: &str, _offset: i32) -> ZunResult {
        ZunResult::ZunSuccess
    }

    /// TODO(port): wire to the real `AnmManager::UnloadAnm`.
    pub fn unload_anm(&mut self, _file: i32) {}

    /// TODO(port): wire to the real `AnmManager::LoadSurface`.
    pub fn load_surface(&mut self, _surface: i32, _path: &str) -> ZunResult {
        ZunResult::ZunSuccess
    }

    /// TODO(port): wire to the real `AnmManager::UnloadSurface`.
    pub fn unload_surface(&mut self, _surface: i32) {}

    /// TODO(port): wire to the real `AnmManager::DrawTextToTextureLeft`.
    /// `text` is a possibly NUL-terminated buffer of ASCII bytes.
    pub fn draw_text_to_texture_left(
        &mut self,
        _vm: &mut AnmVm,
        _text_color: D3DCOLOR,
        _shadow_color: D3DCOLOR,
        _text: &[u8],
    ) {
    }

    /// TODO(port): wire to the real `AnmManager::CopySurfaceToBackBuffer`.
    pub fn copy_surface_to_back_buffer(
        &mut self,
        _file: i32,
        _src_x: i32,
        _src_y: i32,
        _dst_x: i32,
        _dst_y: i32,
    ) {
    }

    /// TODO(port): wire to the real D3D state reset helpers.
    pub fn clear_vertex_shader(&mut self) {}
    /// TODO(port): wire to the real D3D state reset helpers.
    pub fn clear_sprite(&mut self) {}
    /// TODO(port): wire to the real D3D state reset helpers.
    pub fn clear_texture(&mut self) {}
    /// TODO(port): wire to the real D3D state reset helpers.
    pub fn clear_color_op(&mut self) {}
    /// TODO(port): wire to the real D3D state reset helpers.
    pub fn clear_blend_mode(&mut self) {}
    /// TODO(port): wire to the real D3D state reset helpers.
    pub fn clear_z_write(&mut self) {}
}

// ---------------------------------------------------------------------------
// Renderer shims. No methods draw anything; they only preserve the original
// call sequence so the ported game logic stays readable and comparable.
// ---------------------------------------------------------------------------

/// TODO(port): replace with `D3DPRESENT_PARAMETERS` from the DirectX 8 SDK.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct D3dPresentParametersShim {
    /// TODO(port): real fields.
    pub unused: u8,
}

/// A stand-in for `IDirect3DDevice8`.
///
/// TODO(port): replace every method body with the corresponding D3D8 call
/// once a renderer exists. `present` returns `S_OK` so the original
/// failed-present/reset branches stay in the ported control flow.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct D3dDeviceShim {
    /// Result returned by every `present` call; override to exercise the
    /// original `Reset` recovery path.
    pub present_result: HRESULT,
}

impl D3dDeviceShim {
    /// TODO(port): `IDirect3DDevice8::Clear`.
    pub fn clear(
        &mut self,
        _count: u32,
        _rects: *const crate::compat::c_void,
        _flags: u32,
        _color: D3DCOLOR,
        _z: f32,
        _stencil: u32,
    ) {
    }

    /// TODO(port): `IDirect3DDevice8::Present`.
    #[must_use]
    pub fn present(&mut self) -> HRESULT {
        self.present_result
    }

    /// TODO(port): `IDirect3DDevice8::Reset`.
    pub fn reset(&mut self, _params: &D3dPresentParametersShim) {}

    /// TODO(port): `IDirect3DDevice8::SetViewport`.
    pub fn set_viewport(&mut self, _viewport: &D3DVIEWPORT8) {}

    /// TODO(port): `IDirect3DDevice8::SetTextureStageState`.
    pub fn set_texture_stage_state(&mut self, _stage: u32, _state: u32, _value: u32) {}

    /// TODO(port): `IDirect3DDevice8::SetRenderState`.
    pub fn set_render_state(&mut self, _state: u32, _value: u32) {}

    /// TODO(port): `IDirect3DDevice8::SetVertexShader`.
    pub fn set_vertex_shader(&mut self, _shader: u32) {}

    /// TODO(port): `IDirect3DDevice8::DrawPrimitiveUP`.
    pub fn draw_primitive_up(
        &mut self,
        _primitive_type: u32,
        _primitive_count: u32,
        _vertices: *const crate::compat::c_void,
        _vertex_stride: u32,
    ) {
    }
}

/// TODO(port): replace with the real `Supervisor` from `Supervisor.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct SupervisorShim {
    pub viewport: D3DVIEWPORT8,
    pub d3d_device: D3dDeviceShim,
    pub present_parameters: D3dPresentParametersShim,
    pub game_speed: f32,
    pub cur_state: i32,
    pub color_compositing_disabled: BOOL,
    pub depth_test_disabled: BOOL,
}

impl Default for SupervisorShim {
    fn default() -> Self {
        Self {
            viewport: D3DVIEWPORT8::default(),
            d3d_device: D3dDeviceShim::default(),
            present_parameters: D3dPresentParametersShim::default(),
            game_speed: 1.0,
            cur_state: SUPERVISOR_STATE_INIT,
            color_compositing_disabled: FALSE,
            depth_test_disabled: FALSE,
        }
    }
}

impl SupervisorShim {
    /// TODO(port): real `Supervisor::IsColorCompositingDisabled`.
    #[must_use]
    pub fn is_color_compositing_disabled(&self) -> BOOL {
        self.color_compositing_disabled
    }

    /// TODO(port): real `Supervisor::IsDepthTestDisabled`.
    #[must_use]
    pub fn is_depth_test_disabled(&self) -> BOOL {
        self.depth_test_disabled
    }

    /// TODO(port): real `Supervisor::PlayAudio`.
    pub fn play_audio(&mut self, _path: &[u8]) {}
}

/// TODO(port): replace with the real `GameManager` from `GameManager.hpp`.
/// Only the fields read by the ported managers are present.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct GameManagerShim {
    pub game_region_position: Float2,
    pub game_region_size: Float2,
    pub is_time_stopped: BOOL,
    pub current_stage: i32,
    pub difficulty: i32,
    pub current_power: i32,
    pub full_power_score_idx: i32,
    pub bombs_remaining: i32,
    pub lives_remaining: i32,
    pub point_items_collected_in_stage: i32,
    pub point_items_collected: i32,
    pub graze_in_stage: i32,
}

impl Default for GameManagerShim {
    fn default() -> Self {
        Self {
            game_region_position: Float2 {
                x: GAME_REGION_POS_X,
                y: GAME_REGION_POS_Y,
            },
            game_region_size: Float2 {
                x: GAME_REGION_WIDTH,
                y: GAME_REGION_HEIGHT,
            },
            is_time_stopped: FALSE,
            current_stage: StageNumber::DummyStage as i32,
            difficulty: Difficulty::Normal as i32,
            current_power: 0,
            full_power_score_idx: 0,
            bombs_remaining: 0,
            lives_remaining: 0,
            point_items_collected_in_stage: 0,
            point_items_collected: 0,
            graze_in_stage: 0,
        }
    }
}

impl GameManagerShim {
    /// TODO(port): real `GameManager::AddScore`.
    pub fn add_score(&mut self, _score: i32) {}
    /// TODO(port): real `GameManager::IncreaseSubrank`.
    pub fn increase_subrank(&mut self, _amount: i32) {}
    /// TODO(port): real `GameManager::DecreaseSubrank`.
    pub fn decrease_subrank(&mut self, _amount: i32) {}
}

/// TODO(port): replace with the real `Player` from `Player.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct PlayerShim {
    pub position: D3DXVECTOR3,
    pub bomb: BombShim,
}

impl PlayerShim {
    /// TODO(port): real `Player::AngleToPlayer`.
    #[must_use]
    pub fn angle_to_player(&self, _position: &D3DXVECTOR3) -> f32 {
        0.0
    }

    /// TODO(port): real `Player::CalcItemBoxCollision`.
    #[must_use]
    pub fn calc_item_box_collision(&self, _position: &D3DXVECTOR3, _size: &D3DXVECTOR3) -> BOOL {
        FALSE
    }
}

/// TODO(port): the nested `Player::Bomb` type.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct BombShim {
    pub is_active: BOOL,
}

/// TODO(port): replace with the real `BulletManager` from `BulletManager.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct BulletManagerShim {
    pub unused: u8,
}

impl BulletManagerShim {
    /// TODO(port): real `BulletManager::CancelAllBullets`.
    pub fn cancel_all_bullets(&mut self) {}
}

/// TODO(port): replace with the real `SoundPlayer` from `SoundPlayer.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SoundPlayerShim {
    /// Last id requested, kept so callers can be tested without audio.
    pub last_sound_id: i32,
}

impl SoundPlayerShim {
    /// TODO(port): real `SoundPlayer::PlaySoundId`.
    pub fn play_sound_id(&mut self, id: i32) {
        self.last_sound_id = id;
    }
}

/// TODO(port): the `Gui::redrawFrames` substructure.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct RedrawFramesShim {
    pub power_gauge: i32,
    pub point_item_counter: i32,
    pub bomb_icons: i32,
    pub life_icons: i32,
}

/// TODO(port): replace with the real `Gui` from `Gui.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GuiShim {
    pub redraw_frames: RedrawFramesShim,
}

impl GuiShim {
    /// TODO(port): real `Gui::ShowFullPowerMode`.
    pub fn show_full_power_mode(&mut self, _frames: i32) {}
}

/// TODO(port): replace with the real `AsciiManager` from `AsciiManager.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct AsciiManagerShim {
    pub last_color: D3DCOLOR,
}

impl AsciiManagerShim {
    /// TODO(port): real `AsciiManager::SetColor`.
    pub fn set_color(&mut self, color: D3DCOLOR) {
        self.last_color = color;
    }
    /// TODO(port): real `AsciiManager::AddString`.
    pub fn add_string(&mut self, _pos: &D3DXVECTOR3, _text: &[u8]) {}
    /// TODO(port): real variadic `AsciiManager::AddFormatText`.
    pub fn add_format_text(&mut self, _pos: &D3DXVECTOR3, _fmt: &str, _value: i32) {}
    /// TODO(port): real `AsciiManager::CreateScorePopup`.
    pub fn create_score_popup(&mut self, _pos: &D3DXVECTOR3, _score: i32, _color: D3DCOLOR) {}
    /// TODO(port): real `AsciiManager::CreatePowerUpPopup`.
    pub fn create_power_up_popup(&mut self, _pos: &D3DXVECTOR3, _color: D3DCOLOR) {}
    /// TODO(port): real `AsciiManager::CreateStarPopup`.
    pub fn create_star_popup(&mut self, _pos: &D3DXVECTOR3, _score: i32, _color: D3DCOLOR) {}
}

// ---------------------------------------------------------------------------
// Singleton accessors. The original uses process-wide C++ globals; these are
// thread-local stand-ins so tests stay independent.
// ---------------------------------------------------------------------------

thread_local! {
    /// TODO(port): replace with the real `g_AnmManager` global.
    pub static ANM_MANAGER_SHIM: RefCell<AnmManager> = RefCell::new(AnmManager::default());
    /// TODO(port): replace with the real `g_Supervisor` global.
    pub static SUPERVISOR_SHIM: RefCell<SupervisorShim> = RefCell::new(SupervisorShim::default());
    /// TODO(port): replace with the real `g_GameManager` global.
    pub static GAME_MANAGER_SHIM: RefCell<GameManagerShim> = RefCell::new(GameManagerShim::default());
    /// TODO(port): replace with the real `g_Player` global.
    pub static PLAYER_SHIM: RefCell<PlayerShim> = RefCell::new(PlayerShim::default());
    /// TODO(port): replace with the real `g_BulletManager` global.
    pub static BULLET_MANAGER_SHIM: RefCell<BulletManagerShim> = RefCell::new(BulletManagerShim::default());
    /// TODO(port): replace with the real `g_SoundPlayer` global.
    pub static SOUND_PLAYER_SHIM: RefCell<SoundPlayerShim> = RefCell::new(SoundPlayerShim::default());
    /// TODO(port): replace with the real `g_Gui` global.
    pub static GUI_SHIM: RefCell<GuiShim> = RefCell::new(GuiShim::default());
    /// TODO(port): replace with the real `g_AsciiManager` global.
    pub static ASCII_MANAGER_SHIM: RefCell<AsciiManagerShim> = RefCell::new(AsciiManagerShim::default());
}

// `LocalKey::with` cannot hand a `RefMut` out of its closure, so each
// accessor applies the caller's closure while the borrow is alive. This also
// keeps nested borrows of the same global from being possible.

/// TODO(port): apply `f` to the `AnmManager` stand-in.
pub fn anm_manager<R>(f: impl FnOnce(&mut AnmManager) -> R) -> R {
    ANM_MANAGER_SHIM.with(|cell| f(&mut cell.borrow_mut()))
}

/// TODO(port): apply `f` to the `Supervisor` stand-in.
pub fn supervisor<R>(f: impl FnOnce(&mut SupervisorShim) -> R) -> R {
    SUPERVISOR_SHIM.with(|cell| f(&mut cell.borrow_mut()))
}

/// TODO(port): apply `f` to the `GameManager` stand-in.
pub fn game_manager<R>(f: impl FnOnce(&mut GameManagerShim) -> R) -> R {
    GAME_MANAGER_SHIM.with(|cell| f(&mut cell.borrow_mut()))
}

/// TODO(port): apply `f` to the `Player` stand-in.
pub fn player<R>(f: impl FnOnce(&mut PlayerShim) -> R) -> R {
    PLAYER_SHIM.with(|cell| f(&mut cell.borrow_mut()))
}

/// TODO(port): apply `f` to the `BulletManager` stand-in.
pub fn bullet_manager<R>(f: impl FnOnce(&mut BulletManagerShim) -> R) -> R {
    BULLET_MANAGER_SHIM.with(|cell| f(&mut cell.borrow_mut()))
}

/// TODO(port): apply `f` to the `SoundPlayer` stand-in.
pub fn sound_player<R>(f: impl FnOnce(&mut SoundPlayerShim) -> R) -> R {
    SOUND_PLAYER_SHIM.with(|cell| f(&mut cell.borrow_mut()))
}

/// TODO(port): apply `f` to the `Gui` stand-in.
pub fn gui<R>(f: impl FnOnce(&mut GuiShim) -> R) -> R {
    GUI_SHIM.with(|cell| f(&mut cell.borrow_mut()))
}

/// TODO(port): apply `f` to the `AsciiManager` stand-in.
pub fn ascii_manager<R>(f: impl FnOnce(&mut AsciiManagerShim) -> R) -> R {
    ASCII_MANAGER_SHIM.with(|cell| f(&mut cell.borrow_mut()))
}

// ---------------------------------------------------------------------------
// Constants from headers that are not ported yet. Values are the 1.02h ones.
// ---------------------------------------------------------------------------

// `Supervisor.hpp`
/// TODO(port): from `Supervisor.hpp`.
pub const GAME_WINDOW_WIDTH: i32 = 640;
/// TODO(port): from `Supervisor.hpp`.
pub const GAME_WINDOW_HEIGHT: i32 = 480;
/// TODO(port): from `Supervisor.hpp`.
pub const GAME_REGION_POS_X: f32 = 32.0;
/// TODO(port): from `Supervisor.hpp`.
pub const GAME_REGION_POS_Y: f32 = 16.0;
/// TODO(port): from `Supervisor.hpp`.
pub const GAME_REGION_WIDTH: f32 = 384.0;
/// TODO(port): from `Supervisor.hpp`.
pub const GAME_REGION_HEIGHT: f32 = 448.0;
/// TODO(port): from `Supervisor.hpp`.
pub const GAME_REGION_POS_RIGHT: f32 = GAME_REGION_POS_X + GAME_REGION_WIDTH;
/// TODO(port): from `Supervisor.hpp`.
pub const GAME_REGION_POS_BOTTOM: f32 = GAME_REGION_POS_Y + GAME_REGION_HEIGHT;
/// TODO(port): from `Supervisor.hpp`.
pub const SUPERVISOR_STATE_INIT: i32 = 0;
/// TODO(port): from `Supervisor.hpp`.
pub const SUPERVISOR_STATE_MAINMENU: i32 = 1;

// `GameManager.hpp`
/// TODO(port): from `GameManager.hpp`.
pub const POWER_PER_LEVEL: i32 = 16;
/// TODO(port): from `GameManager.hpp`.
pub const MAX_POWER: i32 = POWER_PER_LEVEL * 8;
/// TODO(port): from `GameManager.hpp`.
pub const LEVEL_1: i32 = POWER_PER_LEVEL / 2;
/// TODO(port): from `GameManager.hpp`.
pub const LEVEL_2: i32 = POWER_PER_LEVEL;
/// TODO(port): from `GameManager.hpp`.
pub const LEVEL_3: i32 = POWER_PER_LEVEL * 2;
/// TODO(port): from `GameManager.hpp`.
pub const LEVEL_4: i32 = POWER_PER_LEVEL * 3;
/// TODO(port): from `GameManager.hpp`.
pub const LEVEL_5: i32 = POWER_PER_LEVEL * 4;
/// TODO(port): from `GameManager.hpp`.
pub const LEVEL_6: i32 = POWER_PER_LEVEL * 5;
/// TODO(port): from `GameManager.hpp`.
pub const LEVEL_7: i32 = POWER_PER_LEVEL * 6;
/// TODO(port): from `GameManager.hpp`.
pub const LEVEL_UNREACHABLE: i32 = 999;

/// TODO(port): `enum Difficulty` from `GameManager.hpp`.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Difficulty {
    Easy = 0,
    Normal = 1,
    Hard = 2,
    Lunatic = 3,
    Extra = 4,
}

/// TODO(port): `enum StageNumber` from `GameManager.hpp`.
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

// `SoundPlayer.hpp`
/// TODO(port): from `SoundPlayer.hpp`.
pub const NO_SOUND: i32 = -1;
/// TODO(port): from `SoundPlayer.hpp`.
pub const SOUND_ITEM_COLLECT: i32 = 21;
/// TODO(port): from `SoundPlayer.hpp`.
pub const SOUND_EXTEND: i32 = 28;
/// TODO(port): from `SoundPlayer.hpp`.
pub const SOUND_POWERUP: i32 = 31;

// `AsciiManager.hpp`
/// TODO(port): from `AsciiManager.hpp`.
pub const TEXT_RIGHT_ARROW: u8 = 0x7f;
