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
    pub fn set_script(&mut self, vm: &mut AnmVm, script: i32) {
        crate::anm::anm_manager(|m| m.set_script(vm, script));
    }

    #[must_use]
    pub fn run_anm(&mut self, vm: &mut AnmVm) -> i32 {
        crate::anm::anm_manager(|m| m.run_anm(vm))
    }

    pub fn draw_2d(&mut self, vm: &AnmVm) {
        crate::anm::anm_manager(|m| {
            let _ = m.draw_2d(vm);
        });
    }

    pub fn draw_3d_rotated(&mut self, vm: &AnmVm) {
        crate::anm::anm_manager(|m| {
            let _ = m.draw_3d_rotated(vm);
        });
    }

    pub fn set_new_sprite(&mut self, vm: &mut AnmVm, sprite: i32) {
        crate::anm::anm_manager(|m| m.set_new_sprite(vm, sprite));
    }

    pub fn set_sprite(&mut self, vm: &mut AnmVm, sprite: i32) {
        crate::anm::anm_manager(|m| {
            let _ = m.set_sprite(vm, sprite);
        });
    }

    pub fn load_anm(&mut self, file: i32, path: &str, offset: i32) -> ZunResult {
        crate::anm::anm_manager(|m| m.load_anm(file, path, offset))
    }

    pub fn unload_anm(&mut self, file: i32) {
        crate::anm::anm_manager(|m| m.unload_anm(file));
    }

    pub fn load_surface(&mut self, surface: i32, path: &str) -> ZunResult {
        crate::anm::anm_manager(|m| m.load_surface(surface, path))
    }

    pub fn unload_surface(&mut self, surface: i32) {
        crate::anm::anm_manager(|m| m.unload_surface(surface));
    }

    pub fn draw_text_to_texture_left(
        &mut self,
        vm: &mut AnmVm,
        text_color: D3DCOLOR,
        shadow_color: D3DCOLOR,
        text: &[u8],
    ) {
        let len = text.iter().position(|&b| b == 0).unwrap_or(text.len());
        let s = crate::compat::decode_shift_jis(&text[..len]);
        crate::anm::anm_manager(|m| {
            m.draw_text_to_texture_left(vm, text_color, shadow_color, &s);
        });
    }

    pub fn copy_surface_to_back_buffer(
        &mut self,
        file: i32,
        src_x: i32,
        src_y: i32,
        dst_x: i32,
        dst_y: i32,
    ) {
        crate::anm::anm_manager(|m| {
            m.copy_surface_to_back_buffer(file, src_x, src_y, dst_x, dst_y)
        });
    }

    pub fn clear_vertex_shader(&mut self) {
        crate::anm::anm_manager(|m| m.clear_vertex_shader());
    }
    pub fn clear_sprite(&mut self) {
        crate::anm::anm_manager(|m| m.clear_sprite());
    }
    pub fn clear_texture(&mut self) {
        crate::anm::anm_manager(|m| m.clear_texture());
    }
    pub fn clear_color_op(&mut self) {
        crate::anm::anm_manager(|m| m.clear_color_op());
    }
    pub fn clear_blend_mode(&mut self) {
        crate::anm::anm_manager(|m| m.clear_blend_mode());
    }
    pub fn clear_z_write(&mut self) {
        crate::anm::anm_manager(|m| m.clear_z_write());
    }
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
    pub fn clear(
        &mut self,
        _count: u32,
        _rects: *const crate::compat::c_void,
        flags: u32,
        color: D3DCOLOR,
        _z: f32,
        _stencil: u32,
    ) {
        #[cfg(feature = "vulkan")]
        crate::platform::clear(flags, color);
        #[cfg(not(feature = "vulkan"))]
        let _ = (flags, color);
    }

    #[must_use]
    pub fn present(&mut self) -> HRESULT {
        if self.present_result != 0 {
            return self.present_result;
        }
        #[cfg(feature = "vulkan")]
        crate::platform::present();
        0
    }

    pub fn reset(&mut self, _params: &D3dPresentParametersShim) {}

    pub fn set_viewport(&mut self, viewport: &D3DVIEWPORT8) {
        #[cfg(feature = "vulkan")]
        crate::platform::set_viewport(
            viewport.x,
            viewport.y,
            viewport.width,
            viewport.height,
            viewport.minZ,
            viewport.maxZ,
        );
        #[cfg(not(feature = "vulkan"))]
        let _ = viewport;
    }

    pub fn set_texture_stage_state(&mut self, _stage: u32, _state: u32, _value: u32) {}

    pub fn set_render_state(&mut self, state: u32, value: u32) {
        #[cfg(feature = "vulkan")]
        match state {
            crate::system::shims::D3DRS_ZFUNC => {
                crate::platform::set_z_test(value != crate::system::shims::D3DCMP_ALWAYS);
            }
            crate::system::shims::D3DRS_ZWRITEENABLE => {
                crate::platform::set_z_write(value != 0);
            }
            _ => {}
        }
        #[cfg(not(feature = "vulkan"))]
        let _ = (state, value);
    }

    pub fn set_vertex_shader(&mut self, _shader: u32) {}

    pub fn draw_primitive_up(
        &mut self,
        primitive_type: u32,
        primitive_count: u32,
        vertices: &[crate::game::VertexDiffuseXyzrwh],
    ) {
        let quad: Vec<_> = vertices
            .iter()
            .map(|v| (v.position.x, v.position.y, v.position.z, v.diffuse))
            .collect();
        crate::system::shims::queue_d3d_primitive_up(primitive_type, primitive_count, &quad);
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
    #[must_use]
    pub fn is_color_compositing_disabled(&self) -> BOOL {
        crate::system::supervisor::with_supervisor(|s| s.is_color_compositing_disabled())
    }

    #[must_use]
    pub fn is_depth_test_disabled(&self) -> BOOL {
        crate::system::supervisor::with_supervisor(|s| s.is_depth_test_disabled())
    }

    pub fn play_audio(&mut self, path: &[u8]) {
        let len = path.iter().position(|&b| b == 0).unwrap_or(path.len());
        let s = String::from_utf8_lossy(&path[..len]);
        let _ = crate::system::supervisor::play_audio(&s);
    }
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
    pub fn add_score(&mut self, score: i32) {
        crate::system::game_manager::with_game_manager(|g| g.add_score(score));
    }
    pub fn increase_subrank(&mut self, amount: i32) {
        crate::system::game_manager::with_game_manager(|g| g.increase_subrank(amount));
    }
    pub fn decrease_subrank(&mut self, amount: i32) {
        crate::system::game_manager::with_game_manager(|g| g.decrease_subrank(amount));
    }
}

/// TODO(port): replace with the real `Player` from `Player.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct PlayerShim {
    pub position: D3DXVECTOR3,
    pub bomb: BombShim,
}

impl PlayerShim {
    #[must_use]
    pub fn angle_to_player(&self, position: &D3DXVECTOR3) -> f32 {
        crate::player::player::with_player(|p| p.AngleToPlayer(position))
    }

    #[must_use]
    pub fn calc_item_box_collision(&self, position: &D3DXVECTOR3, size: &D3DXVECTOR3) -> BOOL {
        crate::player::player::with_player(|p| p.CalcItemBoxCollision(position, size))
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
    pub fn cancel_all_bullets(&mut self) {
        crate::combat::bullet::bullet_manager(|m| m.CancelAllBullets());
    }
}

/// TODO(port): replace with the real `SoundPlayer` from `SoundPlayer.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SoundPlayerShim {
    /// Last id requested, kept so callers can be tested without audio.
    pub last_sound_id: i32,
}

impl SoundPlayerShim {
    pub fn play_sound_id(&mut self, id: i32) {
        self.last_sound_id = id;
        crate::sound::sound_player::with_sound_player(|p| p.PlaySoundId(id, 0));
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
    pub fn show_full_power_mode(&mut self, frames: i32) {
        crate::ui::gui::with_gui(|g| g.show_full_power_mode(frames));
    }
}

/// TODO(port): replace with the real `AsciiManager` from `AsciiManager.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct AsciiManagerShim {
    pub last_color: D3DCOLOR,
}

impl AsciiManagerShim {
    pub fn set_color(&mut self, color: D3DCOLOR) {
        self.last_color = color;
        crate::ui::ascii_manager::with_ascii_manager(|am| am.set_color(color));
    }
    pub fn add_string(&mut self, pos: &D3DXVECTOR3, text: &[u8]) {
        crate::ui::ascii_manager::with_ascii_manager(|am| am.add_bytes(pos, text));
    }
    pub fn add_format_text(&mut self, pos: &D3DXVECTOR3, fmt: &str, value: i32) {
        crate::ui::ascii_manager::with_ascii_manager(|am| {
            am.add_format_text(pos, fmt, &[crate::ui::shims::FormatArg::from(value)]);
        });
    }
    pub fn create_score_popup(&mut self, pos: &D3DXVECTOR3, score: i32, color: D3DCOLOR) {
        crate::ui::ascii_manager::with_ascii_manager(|am| am.create_score_popup(pos, score, color));
    }
    pub fn create_power_up_popup(&mut self, pos: &D3DXVECTOR3, color: D3DCOLOR) {
        crate::ui::ascii_manager::with_ascii_manager(|am| am.create_power_up_popup(pos, color));
    }
    pub fn create_star_popup(&mut self, pos: &D3DXVECTOR3, score: i32, color: D3DCOLOR) {
        crate::ui::ascii_manager::with_ascii_manager(|am| am.create_star_popup(pos, score, color));
    }
}

thread_local! {
    pub static ANM_MANAGER_SHIM: RefCell<AnmManager> =
        const { RefCell::new(AnmManager { unused: 0 }) };
    pub static SUPERVISOR_SHIM: RefCell<SupervisorShim> = RefCell::new(SupervisorShim::default());
    pub static GAME_MANAGER_SHIM: RefCell<GameManagerShim> =
        RefCell::new(GameManagerShim::default());
    pub static PLAYER_SHIM: RefCell<PlayerShim> = RefCell::new(PlayerShim {
        position: D3DXVECTOR3 { x: 0.0, y: 0.0, z: 0.0 },
        bomb: BombShim { is_active: FALSE },
    });
    pub static BULLET_MANAGER_SHIM: RefCell<BulletManagerShim> =
        const { RefCell::new(BulletManagerShim { unused: 0 }) };
    pub static SOUND_PLAYER_SHIM: RefCell<SoundPlayerShim> =
        const { RefCell::new(SoundPlayerShim { last_sound_id: 0 }) };
    pub static GUI_SHIM: RefCell<GuiShim> = RefCell::new(GuiShim::default());
    pub static ASCII_MANAGER_SHIM: RefCell<AsciiManagerShim> =
        const { RefCell::new(AsciiManagerShim { last_color: 0 }) };
}

pub fn anm_manager<R>(f: impl FnOnce(&mut AnmManager) -> R) -> R {
    ANM_MANAGER_SHIM.with(|cell| f(&mut cell.borrow_mut()))
}

pub fn supervisor<R>(f: impl FnOnce(&mut SupervisorShim) -> R) -> R {
    let (viewport, game_speed, cur_state, color_disabled, depth_disabled) =
        crate::system::supervisor::with_supervisor(|real| {
            (
                real.viewport,
                real.game_speed,
                real.cur_state,
                real.is_color_compositing_disabled(),
                real.is_depth_test_disabled(),
            )
        });
    let (res, new_viewport, new_cur_state) = SUPERVISOR_SHIM.with(|cell| {
        let mut s = cell.borrow_mut();
        s.viewport = viewport;
        s.game_speed = game_speed;
        s.cur_state = cur_state;
        s.color_compositing_disabled = color_disabled;
        s.depth_test_disabled = depth_disabled;
        let res = f(&mut s);
        (res, s.viewport, s.cur_state)
    });
    crate::system::supervisor::with_supervisor(|real| {
        real.viewport = new_viewport;
        real.cur_state = new_cur_state;
    });
    res
}

pub fn game_manager<R>(f: impl FnOnce(&mut GameManagerShim) -> R) -> R {
    GAME_MANAGER_SHIM.with(|cell| {
        let mut g = cell.borrow_mut();
        crate::system::game_manager::with_game_manager(|real| {
            g.game_region_position = real.game_region_position;
            g.game_region_size = real.game_region_size;
            g.is_time_stopped = real.is_time_stopped as BOOL;
            g.current_stage = real.current_stage;
            g.difficulty = real.difficulty;
            g.current_power = i32::from(real.current_power);
            g.full_power_score_idx = i32::from(real.full_power_score_idx);
            g.bombs_remaining = i32::from(real.bombs_remaining);
            g.lives_remaining = i32::from(real.lives_remaining);
            g.point_items_collected_in_stage = i32::from(real.point_items_collected_in_stage);
            g.point_items_collected = i32::from(real.point_items_collected);
            g.graze_in_stage = real.graze_in_stage;
        });
        let res = f(&mut g);
        crate::system::game_manager::with_game_manager(|real| {
            real.current_power = g.current_power.clamp(0, i32::from(u16::MAX)) as u16;
            real.full_power_score_idx = g.full_power_score_idx.clamp(-128, 127) as i8;
            real.bombs_remaining = g.bombs_remaining.clamp(-128, 127) as i8;
            real.lives_remaining = g.lives_remaining.clamp(-128, 127) as i8;
            real.point_items_collected_in_stage = g
                .point_items_collected_in_stage
                .clamp(0, i32::from(u16::MAX)) as u16;
            real.point_items_collected =
                g.point_items_collected.clamp(0, i32::from(u16::MAX)) as u16;
            real.graze_in_stage = g.graze_in_stage;
        });
        res
    })
}

pub fn player<R>(f: impl FnOnce(&mut PlayerShim) -> R) -> R {
    let (position, bomb_active) =
        crate::player::player::with_player(|real| (real.position, real.bomb.is_active));
    PLAYER_SHIM.with(|cell| {
        let mut p = cell.borrow_mut();
        p.position = position;
        p.bomb.is_active = bomb_active;
        f(&mut p)
    })
}

pub fn bullet_manager<R>(f: impl FnOnce(&mut BulletManagerShim) -> R) -> R {
    BULLET_MANAGER_SHIM.with(|cell| f(&mut cell.borrow_mut()))
}

pub fn sound_player<R>(f: impl FnOnce(&mut SoundPlayerShim) -> R) -> R {
    SOUND_PLAYER_SHIM.with(|cell| f(&mut cell.borrow_mut()))
}

pub fn gui<R>(f: impl FnOnce(&mut GuiShim) -> R) -> R {
    let (res, redraw) = GUI_SHIM.with(|cell| {
        let mut g = cell.borrow_mut();
        g.redraw_frames.power_gauge = 0;
        g.redraw_frames.point_item_counter = 0;
        g.redraw_frames.bomb_icons = 0;
        g.redraw_frames.life_icons = 0;
        let res = f(&mut g);
        (res, g.redraw_frames)
    });
    if redraw.power_gauge != 0
        || redraw.point_item_counter != 0
        || redraw.bomb_icons != 0
        || redraw.life_icons != 0
    {
        crate::ui::gui::with_gui(|real| {
            if redraw.power_gauge != 0 {
                real.redraw_frames
                    .set_power_gauge(redraw.power_gauge as u32);
            }
            if redraw.point_item_counter != 0 {
                real.redraw_frames
                    .set_point_item_counter(redraw.point_item_counter as u32);
            }
            if redraw.bomb_icons != 0 {
                real.redraw_frames.set_bomb_icons(redraw.bomb_icons as u32);
            }
            if redraw.life_icons != 0 {
                real.redraw_frames.set_life_icons(redraw.life_icons as u32);
            }
        });
    }
    res
}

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
