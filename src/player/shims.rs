//! TODO(port): stand-ins for the managers that `Player.cpp` and `Stage.cpp`
//! talk to but which are not part of this translation unit yet
//! (`AnmManager`, `BulletManager`, `EnemyManager`, `GameManager`, `Gui`,
//! `SoundPlayer`, `EffectManager`, `ItemManager`, `Supervisor`).
//!
//! The gameplay logic in `player.rs` / `stage.rs` is real: every call below is
//! made in the original order with the original arguments. The bodies only
//! record the call (in a few fields, useful for tests) and return the same
//! values the original C++ would for a neutral, empty game world. Replace
//! each body with the corresponding manager port when those modules land.
//!
//! D3D draw/state calls are deliberately documented no-ops here; gameplay
//! state computed around them is untouched.

use std::alloc::Layout;
use std::cell::{RefCell, UnsafeCell};
use std::ffi::c_char;

use crate::compat::{
    d3dx_matrix_look_at_lh, d3dx_matrix_perspective_fov_lh, BOOL, D3DCOLOR, D3DVIEWPORT8,
    D3DXMATRIX, D3DXVECTOR3, FALSE, TRUE,
};
use crate::core::{Float2, ZunResult};
use crate::game::{AnmLoadedSprite, AnmVm};

// ---------------------------------------------------------------------------
// Constants from headers that are not ported yet (values are the 1.02h ones).
// ---------------------------------------------------------------------------

/// TODO(port): `SCRIPT_RUNNING` from `AnmManager.hpp`.
pub const SCRIPT_RUNNING: i32 = 0;

/// TODO(port): `IS_VALID_SFX` from `SoundPlayer.hpp`.
#[must_use]
pub const fn is_valid_sfx(sfx: i16) -> bool {
    sfx >= 0
}

// `SoundIdx` from `SoundPlayer.hpp` (BUILT_SINCE(100)).
/// TODO(port): from `SoundPlayer.hpp`.
pub const NO_SOUND: i32 = -1;
/// TODO(port): from `SoundPlayer.hpp`.
pub const SOUND_PICHUN: i32 = 4;
/// TODO(port): from `SoundPlayer.hpp`.
pub const SOUND_ITEM_COLLECT: i32 = 21;
/// TODO(port): from `SoundPlayer.hpp`.
pub const SOUND_EXTEND: i32 = 28;
/// TODO(port): from `SoundPlayer.hpp`.
pub const SOUND_GRAZE: i32 = 30;
/// TODO(port): from `SoundPlayer.hpp`.
pub const SOUND_POWERUP: i32 = 31;

// `ParticleEffects` from `EffectManager.hpp`.
/// TODO(port): from `EffectManager.hpp`.
pub const PARTICLE_SPARK_RED: i32 = 5;
/// TODO(port): from `EffectManager.hpp`.
pub const PARTICLE_SPARK_GREEN: i32 = 6;
/// TODO(port): from `EffectManager.hpp`.
pub const PARTICLE_SPARK_SMALL: i32 = 8;
/// TODO(port): from `EffectManager.hpp`.
pub const PARTICLE_FLASH: i32 = 12;
/// TODO(port): from `EffectManager.hpp`.
pub const PARTICLE_BOMB_FLASH: i32 = 3;

// `ItemType` / `ItemState` from `ItemManager.hpp`.
/// TODO(port): from `ItemManager.hpp`.
pub const ITEM_POWER_SMALL: i32 = 0;
/// TODO(port): from `ItemManager.hpp`.
pub const ITEM_POWER_BIG: i32 = 2;
/// TODO(port): from `ItemManager.hpp`.
pub const ITEM_FULL_POWER: i32 = 4;
/// TODO(port): from `ItemManager.hpp`.
pub const ITEM_STATE_SPAWNED_BY_PLAYER_DEATH: i32 = 2;

/// TODO(port): `BULLET_CLEAR` from `BulletManager.hpp`.
pub const BULLET_CLEAR: BOOL = 0;

/// TODO(port): `D3DRS_FOGCOLOR` from `d3d8.h`.
pub const D3DRS_FOGCOLOR: u32 = 34;
/// TODO(port): `D3DRS_FOGSTART` from `d3d8.h`.
pub const D3DRS_FOGSTART: u32 = 65;
/// TODO(port): `D3DRS_FOGEND` from `d3d8.h`.
pub const D3DRS_FOGEND: u32 = 66;

/// TODO(port): from `Supervisor.hpp`.
pub const GAME_REGION_POS_X: f32 = 32.0;
/// TODO(port): from `Supervisor.hpp`.
pub const GAME_REGION_POS_Y: f32 = 16.0;
/// TODO(port): from `Supervisor.hpp`.
pub const GAME_REGION_POS_RIGHT: f32 = GAME_REGION_POS_X + 384.0;
/// TODO(port): from `Supervisor.hpp`.
pub const GAME_REGION_POS_BOTTOM: f32 = GAME_REGION_POS_Y + 448.0;
/// TODO(port): from `Supervisor.hpp`.
pub const DEFAULT_BOMB_COUNT: u8 = 3;

/// TODO(port): from `GameManager.hpp` (`enum Difficulty`).
pub const EXTRA: i32 = 4;
/// TODO(port): from `GameManager.hpp`.
pub const POWER_PER_LEVEL: i32 = 16;
/// TODO(port): from `GameManager.hpp`.
pub const LEVEL_1: i32 = POWER_PER_LEVEL / 2;
/// TODO(port): from `GameManager.hpp`.
pub const LEVEL_UNREACHABLE: i32 = 999;

/// TODO(port): error message from `Global.hpp`.
pub const TH_ERR_STAGE_DATA_CORRUPTED: &str = "TH_ERR_STAGE_DATA_CORRUPTED";

// ---------------------------------------------------------------------------
// A neutral sprite for VMs whose script was "loaded" by the shim manager.
// The real manager hands out `AnmLoadedSprite` objects from its ANM archive.
// ---------------------------------------------------------------------------

thread_local! {
    static DUMMY_SPRITE: UnsafeCell<AnmLoadedSprite> = UnsafeCell::new(AnmLoadedSprite {
        width: 1.0,
        height: 1.0,
        ..AnmLoadedSprite::default()
    });
}

/// TODO(port): return the real sprite that `AnmManager::SetScript` installs.
#[must_use]
pub fn dummy_sprite() -> *mut AnmLoadedSprite {
    DUMMY_SPRITE.with(|cell| {
        // SAFETY: the thread-local sprite outlives every VM that points at
        // it; callers only read `width`/`height`, never write through it.
        cell.get()
    })
}

/// Reads a VM's sprite size without dereferencing a null pointer.
/// TODO(port): the real manager always sets a sprite with every script.
#[must_use]
pub fn sprite_size(vm: &AnmVm) -> (f32, f32) {
    if vm.sprite.is_null() {
        (1.0, 1.0)
    } else {
        // SAFETY: `sprite` is owned by the ANM manager and outlives the VM.
        unsafe { ((*vm.sprite).width, (*vm.sprite).height) }
    }
}

// ---------------------------------------------------------------------------
// Manager stand-ins. Field order is irrelevant for these (they are replaced
// wholesale by real ports); the method signatures mirror the C++ calls.
// ---------------------------------------------------------------------------

/// TODO(port): replace with the real `AnmManager` from `AnmManager.hpp`.
#[derive(Clone, Copy, Debug)]
pub struct AnmManagerShim {
    pub last_script: i32,
    pub run_anm_calls: i32,
    pub draw_calls: i32,
}

impl Default for AnmManagerShim {
    fn default() -> Self {
        Self {
            last_script: -1,
            run_anm_calls: 0,
            draw_calls: 0,
        }
    }
}

impl AnmManagerShim {
    fn install_script(&mut self, vm: &mut AnmVm, script: i32) {
        self.last_script = script;
        vm.script_id = script as i16;
        // TODO(port): real manager resolves the script's first sprite.
        vm.sprite = dummy_sprite();
        vm.current_instruction = std::ptr::null_mut();
        vm.base.script_time.set_current(0);
    }

    /// TODO(port): real `AnmManager::SetScript`.
    pub fn set_script(&mut self, vm: &mut AnmVm, script: i32) {
        self.install_script(vm, script);
    }

    /// TODO(port): real `AnmManager::SetNewScript`.
    pub fn set_new_script(&mut self, vm: &mut AnmVm, script: i32) {
        self.install_script(vm, script);
    }

    /// TODO(port): real `AnmManager::RunAnm`. Returns `SCRIPT_RUNNING` so the
    /// bullet-life and object-VM branches in the gameplay code stay live.
    #[must_use]
    pub fn run_anm(&mut self, _vm: &mut AnmVm) -> i32 {
        self.run_anm_calls += 1;
        SCRIPT_RUNNING
    }

    /// TODO(port): real `AnmManager::Draw2D`.
    pub fn draw_2d(&mut self, _vm: &AnmVm) {
        self.draw_calls += 1;
    }

    /// TODO(port): real `AnmManager::Draw2DRotated`.
    pub fn draw_2d_rotated(&mut self, _vm: &AnmVm) {
        self.draw_calls += 1;
    }

    /// TODO(port): real `AnmManager::Draw2DSmooth`.
    pub fn draw_2d_smooth(&mut self, _vm: &AnmVm) {
        self.draw_calls += 1;
    }

    /// TODO(port): real `AnmManager::Draw3D`.
    pub fn draw_3d(&mut self, _vm: &AnmVm) {
        self.draw_calls += 1;
    }

    /// TODO(port): real `AnmManager::Draw3DRotated`.
    pub fn draw_3d_rotated(&mut self, _vm: &AnmVm) {
        self.draw_calls += 1;
    }

    /// TODO(port): real `AnmManager::LoadAnm`.
    pub fn load_anm(&mut self, _file: i32, _path: &str, _offset: i32) -> ZunResult {
        ZunResult::ZunSuccess
    }

    /// TODO(port): real `AnmManager::UnloadAnm`.
    pub fn unload_anm(&mut self, _file: i32) {}
}

/// TODO(port): replace with the real `GameManager` from `GameManager.hpp`.
/// Only the fields read by the player and stage code are present.
#[derive(Clone, Copy, Debug)]
pub struct GameManagerShim {
    pub difficulty: i32,
    pub graze_in_stage: i32,
    pub graze_in_total: i32,
    pub deaths: i32,
    pub bombs_used: i32,
    pub current_power: u16,
    pub lives_remaining: i8,
    pub bombs_remaining: i8,
    pub lives_earned: i8,
    pub full_power_score_idx: i8,
    pub character: u8,
    pub shot_type: u8,
    pub is_in_retry_menu: BOOL,
    pub is_in_practice_mode: BOOL,
    pub is_time_stopped: BOOL,
    pub current_stage: i32,
    pub game_region_position: Float2,
    pub game_region_size: Float2,
    pub player_movement_area_top_left_pos: Float2,
    pub player_movement_area_size: Float2,
    pub stage_camera_facing_dir: D3DXVECTOR3,
    pub camera_distance: f32,
    pub score: u32,
    pub sub_rank: i32,
}

impl Default for GameManagerShim {
    fn default() -> Self {
        Self {
            difficulty: 1,
            graze_in_stage: 0,
            graze_in_total: 0,
            deaths: 0,
            bombs_used: 0,
            current_power: 0,
            lives_remaining: 2,
            bombs_remaining: 3,
            lives_earned: 0,
            full_power_score_idx: 0,
            character: 0,
            shot_type: 0,
            is_in_retry_menu: FALSE,
            is_in_practice_mode: FALSE,
            is_time_stopped: FALSE,
            current_stage: 0,
            game_region_position: Float2 {
                x: GAME_REGION_POS_X,
                y: GAME_REGION_POS_Y,
            },
            game_region_size: Float2 { x: 384.0, y: 448.0 },
            player_movement_area_top_left_pos: Float2 { x: 8.0, y: 16.0 },
            player_movement_area_size: Float2 { x: 368.0, y: 416.0 },
            stage_camera_facing_dir: D3DXVECTOR3::new(0.0, 0.0, 1.0),
            camera_distance: 0.0,
            score: 0,
            sub_rank: 0,
        }
    }
}

impl GameManagerShim {
    /// `CURRENT_SHOTTYPE()` from `GameManager.hpp`.
    #[must_use]
    pub fn current_shottype(&self) -> i32 {
        (self.character as i32) * 2 + (self.shot_type as i32)
    }

    /// TODO(port): real `GameManager::AddScore`.
    pub fn add_score(&mut self, points: i32) {
        self.score = self.score.wrapping_add(points as u32);
    }

    /// TODO(port): real `GameManager::IncreaseSubrank`.
    pub fn increase_subrank(&mut self, amount: i32) {
        self.sub_rank = self.sub_rank.wrapping_add(amount);
    }

    /// TODO(port): real `GameManager::DecreaseSubrank`.
    pub fn decrease_subrank(&mut self, amount: i32) {
        self.sub_rank = self.sub_rank.wrapping_sub(amount);
    }

    /// Mirrors `GameManager::IsInBounds` exactly (it uses the *local* game
    /// region width/height, not `gameRegionPosition`).
    #[must_use]
    pub fn is_in_bounds(&self, x: f32, y: f32, width: f32, height: f32) -> BOOL {
        if width / 2.0 + x < 0.0 {
            return FALSE;
        }
        if x - width / 2.0 > self.game_region_size.x {
            return FALSE;
        }
        if height / 2.0 + y < 0.0 {
            return FALSE;
        }
        if y - height / 2.0 > self.game_region_size.y {
            return FALSE;
        }
        TRUE
    }
}

/// TODO(port): the `Gui::redrawFrames` bitfield structure. Each counter is a
/// plain `u32` here instead of a 2-bit field.
#[derive(Clone, Copy, Debug, Default)]
pub struct RedrawFramesShim {
    pub life_icons: u32,
    pub bomb_icons: u32,
    pub power_gauge: u32,
    pub graze_counter: u32,
    pub point_item_counter: u32,
}

/// TODO(port): replace with the real `Gui` from `Gui.hpp`.
#[derive(Clone, Copy, Debug, Default)]
pub struct GuiShim {
    pub redraw_frames: RedrawFramesShim,
    pub is_msg_active: BOOL,
    pub is_stage_finished: BOOL,
}

impl GuiShim {
    /// TODO(port): real `Gui::IsMsgActive`.
    #[must_use]
    pub fn is_msg_active(&self) -> BOOL {
        self.is_msg_active
    }

    /// TODO(port): real `Gui::IsStageFinished`.
    #[must_use]
    pub fn is_stage_finished(&self) -> BOOL {
        self.is_stage_finished
    }
}

/// TODO(port): replace with the real `D3DPRESENT_PARAMETERS`.
#[derive(Clone, Copy, Debug, Default)]
pub struct D3dPresentParametersShim {
    /// TODO(port): real fields.
    pub unused: u8,
}

/// A small documented no-op shim for `IDirect3DDevice8`.
#[derive(Clone, Copy, Debug, Default)]
pub struct D3dDeviceShim {
    /// Last fog colour written by `SetRenderState` (useful in tests).
    pub last_fog_color: D3DCOLOR,
    /// Last value written for `D3DRS_FOGSTART`.
    pub last_fog_start: u32,
    /// Last value written for `D3DRS_FOGEND`.
    pub last_fog_end: u32,
}

impl D3dDeviceShim {
    /// TODO(port): `IDirect3DDevice8::SetRenderState`; the state is recorded
    /// but no D3D call is made.
    pub fn set_render_state(&mut self, state: u32, value: u32) {
        match state {
            D3DRS_FOGCOLOR => self.last_fog_color = value,
            D3DRS_FOGSTART => self.last_fog_start = value,
            D3DRS_FOGEND => self.last_fog_end = value,
            _ => {}
        }
    }

    /// TODO(port): `IDirect3DDevice8::SetViewport`.
    pub fn set_viewport(&mut self, _viewport: &D3DVIEWPORT8) {}
}

/// TODO(port): replace with the real `GameConfiguration` from `Supervisor.hpp`.
#[derive(Clone, Copy, Debug)]
pub struct GameConfigShim {
    pub bomb_count: u8,
    pub frameskip_config: u8,
}

impl Default for GameConfigShim {
    fn default() -> Self {
        Self {
            bomb_count: DEFAULT_BOMB_COUNT,
            frameskip_config: 0,
        }
    }
}

/// TODO(port): replace with the real `Supervisor` from `Supervisor.hpp`.
#[derive(Clone, Copy, Debug)]
pub struct SupervisorShim {
    pub game_speed: f32,
    pub viewport: D3DVIEWPORT8,
    pub projection_matrix: D3DXMATRIX,
    pub view_matrix: D3DXMATRIX,
    pub d3d_device: D3dDeviceShim,
    pub cfg: GameConfigShim,
    pub default_config: GameConfigShim,
    pub is_not_loading_next_stage: BOOL,
    pub present_parameters: D3dPresentParametersShim,
}

impl Default for SupervisorShim {
    fn default() -> Self {
        Self {
            game_speed: 1.0,
            viewport: D3DVIEWPORT8 {
                x: 0,
                y: 0,
                width: 640,
                height: 480,
                minZ: 0.0,
                maxZ: 1.0,
            },
            projection_matrix: D3DXMATRIX::identity(),
            view_matrix: D3DXMATRIX::identity(),
            d3d_device: D3dDeviceShim::default(),
            cfg: GameConfigShim::default(),
            default_config: GameConfigShim::default(),
            is_not_loading_next_stage: TRUE,
            present_parameters: D3dPresentParametersShim::default(),
        }
    }
}

impl SupervisorShim {
    /// TODO(port): real `Supervisor::IsNotLoadingNextStage`.
    #[must_use]
    pub fn is_not_loading_next_stage(&self) -> BOOL {
        self.is_not_loading_next_stage
    }

    /// TODO(port): real `Supervisor::TickTimer`; a single tick per call keeps
    /// standalone use deterministic.
    pub fn tick_timer(&mut self, current: &mut i32, sub_frame: &mut f32) {
        *current += 1;
        *sub_frame = 0.0;
    }
}

/// TODO(port): replace with the real `BulletManager` from `BulletManager.hpp`.
#[derive(Clone, Copy, Debug, Default)]
pub struct BulletManagerShim {
    pub last_despawn_flag: BOOL,
}

impl BulletManagerShim {
    /// TODO(port): real `BulletManager::DespawnBullets`.
    pub fn despawn_bullets(&mut self, spawn_cancel_items: BOOL) {
        self.last_despawn_flag = spawn_cancel_items;
    }
}

/// TODO(port): replace with the real `SoundPlayer` from `SoundPlayer.hpp`.
#[derive(Clone, Copy, Debug, Default)]
pub struct SoundPlayerShim {
    pub last_sound_id: i32,
}

impl SoundPlayerShim {
    /// TODO(port): real `SoundPlayer::PlaySoundId`.
    pub fn play_sound_id(&mut self, id: i32) {
        self.last_sound_id = id;
    }
}

/// TODO(port): replace with the real `EffectManager` from `EffectManager.hpp`.
#[derive(Clone, Copy, Debug, Default)]
pub struct EffectManagerShim {
    pub spawn_calls: i32,
}

impl EffectManagerShim {
    /// TODO(port): real `EffectManager::SpawnParticles`.
    pub fn spawn_particles(&mut self, _id: i32, _pos: &D3DXVECTOR3, _count: i32, _tint: D3DCOLOR) {
        self.spawn_calls += 1;
    }
}

/// TODO(port): replace with the real `ItemManager` from `ItemManager.hpp`.
#[derive(Clone, Copy, Debug, Default)]
pub struct ItemManagerShim {
    pub spawn_calls: i32,
}

impl ItemManagerShim {
    /// TODO(port): real `ItemManager::SpawnItem`.
    pub fn spawn_item(&mut self, _pos: &D3DXVECTOR3, _item_type: i32, _state: i32) {
        self.spawn_calls += 1;
    }
}

/// TODO(port): the spellcard substructure of `EnemyManager`.
#[derive(Clone, Copy, Debug, Default)]
pub struct SpellcardShim {
    pub is_capturing: BOOL,
    pub ticks_active: u32,
    pub used_bomb_tick: u32,
}

/// TODO(port): replace with the real `EnemyManager` from `EnemyManager.hpp`.
#[derive(Clone, Copy, Debug, Default)]
pub struct EnemyManagerShim {
    pub spellcard: SpellcardShim,
}

/// TODO(port): replace with the real `ScreenEffect_DrawRect` from
/// `ScreenEffect.cpp`. No pixels are drawn.
pub fn screen_effect_draw_rect(_rect: &crate::core::FloatRect, _color: D3DCOLOR) {}

/// Mirrors `SetupCameraStageBackground` from `GameManager.cpp`. The real D3D
/// `SetTransform` calls are no-ops in [`D3dDeviceShim`].
/// TODO(port): replace the shim device with the real renderer.
pub fn setup_camera_stage_background(extra_render_distance: f32) {
    supervisor(|sup| {
        let middle_width = sup.viewport.width as f32 / 2.0;
        let middle_height = sup.viewport.height as f32 / 2.0;
        let aspect = sup.viewport.width as f32 / sup.viewport.height as f32;
        let fov = crate::compat::d3dx_to_radian(30.0);
        let distance = middle_height / f32::tan(fov / 2.0);

        sup.view_matrix = d3dx_matrix_look_at_lh(
            &D3DXVECTOR3::new(middle_width, -middle_height, -distance),
            &D3DXVECTOR3::new(middle_width, -middle_height, 0.0),
            &D3DXVECTOR3::new(0.0, 1.0, 0.0),
        );
        sup.projection_matrix =
            d3dx_matrix_perspective_fov_lh(fov, aspect, 100.0, 10000.0 + extra_render_distance);
        game_manager(|gm| gm.camera_distance = distance.abs());
    });
}

// ---------------------------------------------------------------------------
// Singleton accessors. The originals are process-wide C++ globals; `UnsafeCell`
// in thread-local storage gives the same single-threaded, mutable semantics
// without ever leaking a `RefMut` out of a `with` closure.
// ---------------------------------------------------------------------------

thread_local! {
    static G_ANM_MANAGER: UnsafeCell<AnmManagerShim> = UnsafeCell::new(AnmManagerShim::default());
    static G_GAME_MANAGER: UnsafeCell<GameManagerShim> = UnsafeCell::new(GameManagerShim::default());
    static G_GUI: UnsafeCell<GuiShim> = UnsafeCell::new(GuiShim::default());
    static G_SUPERVISOR: UnsafeCell<SupervisorShim> = UnsafeCell::new(SupervisorShim::default());
    static G_BULLET_MANAGER: UnsafeCell<BulletManagerShim> = UnsafeCell::new(BulletManagerShim::default());
    static G_SOUND_PLAYER: UnsafeCell<SoundPlayerShim> = UnsafeCell::new(SoundPlayerShim::default());
    static G_EFFECT_MANAGER: UnsafeCell<EffectManagerShim> = UnsafeCell::new(EffectManagerShim::default());
    static G_ITEM_MANAGER: UnsafeCell<ItemManagerShim> = UnsafeCell::new(ItemManagerShim::default());
    static G_ENEMY_MANAGER: UnsafeCell<EnemyManagerShim> = UnsafeCell::new(EnemyManagerShim::default());
}

/// TODO(port): apply `f` to the `AnmManager` stand-in.
pub fn anm_manager<R>(f: impl FnOnce(&mut AnmManagerShim) -> R) -> R {
    G_ANM_MANAGER.with(|cell| f(&mut unsafe_cell(cell)))
}

/// TODO(port): apply `f` to the `GameManager` stand-in.
pub fn game_manager<R>(f: impl FnOnce(&mut GameManagerShim) -> R) -> R {
    G_GAME_MANAGER.with(|cell| f(&mut unsafe_cell(cell)))
}

/// TODO(port): apply `f` to the `Gui` stand-in.
pub fn gui<R>(f: impl FnOnce(&mut GuiShim) -> R) -> R {
    G_GUI.with(|cell| f(&mut unsafe_cell(cell)))
}

/// TODO(port): apply `f` to the `Supervisor` stand-in.
pub fn supervisor<R>(f: impl FnOnce(&mut SupervisorShim) -> R) -> R {
    G_SUPERVISOR.with(|cell| f(&mut unsafe_cell(cell)))
}

/// TODO(port): apply `f` to the `BulletManager` stand-in.
pub fn bullet_manager<R>(f: impl FnOnce(&mut BulletManagerShim) -> R) -> R {
    G_BULLET_MANAGER.with(|cell| f(&mut unsafe_cell(cell)))
}

/// TODO(port): apply `f` to the `SoundPlayer` stand-in.
pub fn sound_player<R>(f: impl FnOnce(&mut SoundPlayerShim) -> R) -> R {
    G_SOUND_PLAYER.with(|cell| f(&mut unsafe_cell(cell)))
}

/// TODO(port): apply `f` to the `EffectManager` stand-in.
pub fn effect_manager<R>(f: impl FnOnce(&mut EffectManagerShim) -> R) -> R {
    G_EFFECT_MANAGER.with(|cell| f(&mut unsafe_cell(cell)))
}

/// TODO(port): apply `f` to the `ItemManager` stand-in.
pub fn item_manager<R>(f: impl FnOnce(&mut ItemManagerShim) -> R) -> R {
    G_ITEM_MANAGER.with(|cell| f(&mut unsafe_cell(cell)))
}

/// TODO(port): apply `f` to the `EnemyManager` stand-in.
pub fn enemy_manager<R>(f: impl FnOnce(&mut EnemyManagerShim) -> R) -> R {
    G_ENEMY_MANAGER.with(|cell| f(&mut unsafe_cell(cell)))
}

fn unsafe_cell<T>(cell: &UnsafeCell<T>) -> &mut T {
    // SAFETY: th06 has one game loop per thread and every caller holds the
    // logical ownership of its manager while running a callback, just as the
    // original process-wide C++ globals did.
    unsafe { &mut *cell.get() }
}

// ---------------------------------------------------------------------------
// Owning buffers for STD data. `Stage` only stores raw pointers (as in C++),
// so the allocations are registered here and released by
// `Stage_DeletedCallback` (`ZUN_SAFE_FREE` in the original).
// ---------------------------------------------------------------------------

struct StageBuffer {
    ptr: *mut u8,
    layout: Layout,
}

thread_local! {
    static STAGE_BUFFERS: RefCell<Vec<StageBuffer>> = const { RefCell::new(Vec::new()) };
}

fn register_buffer(ptr: *mut u8, layout: Layout) {
    STAGE_BUFFERS.with(|buffers| buffers.borrow_mut().push(StageBuffer { ptr, layout }));
}

/// TODO(port): `FileSystem::OpenPath` returns an owning `Vec<u8>` in the port;
/// the original keeps a raw pointer into a memory-mapped/allocated file.
/// Allocates 4-byte-aligned storage and copies the file into it.
pub fn alloc_std_file(bytes: &[u8]) -> Option<*mut u8> {
    if bytes.is_empty() {
        return None;
    }
    let layout = Layout::from_size_align(bytes.len(), 4).ok()?;
    // SAFETY: `layout` has a non-zero size because `bytes` is not empty.
    let ptr = unsafe { std::alloc::alloc(layout) };
    if ptr.is_null() {
        return None;
    }
    // SAFETY: `ptr` was just allocated with `layout` and `bytes.len()` bytes
    // fit in it; the two regions do not overlap.
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len()) };
    register_buffer(ptr, layout);
    Some(ptr)
}

/// Allocates a zeroed, properly aligned array of POD values.
///
/// # Safety
/// `T` must be a plain-old-data type for which an all-zero bit pattern is
/// valid (all types in `Stage`/`AnmVm` qualify).
pub fn alloc_pod_array<T>(count: usize) -> Option<*mut T> {
    if count == 0 {
        return None;
    }
    let layout = Layout::array::<T>(count).ok()?;
    // SAFETY: `layout` is guaranteed non-zero-sized because `count > 0` and
    // all `T` used here have a non-zero size.
    let ptr = unsafe { std::alloc::alloc_zeroed(layout) } as *mut T;
    if ptr.is_null() {
        return None;
    }
    register_buffer(ptr as *mut u8, layout);
    Some(ptr)
}

/// Frees every buffer registered by [`alloc_std_file`] / [`alloc_pod_array`].
pub fn free_stage_buffers() {
    STAGE_BUFFERS.with(|buffers| {
        for buffer in buffers.borrow_mut().drain(..) {
            // SAFETY: each pointer/layout pair came from one of the two
            // allocation helpers above and is deallocated exactly once here.
            unsafe { std::alloc::dealloc(buffer.ptr, buffer.layout) };
        }
    });
}

/// TODO(port): from `AnmIdx.hpp` (the file index, used by the ANM shim).
pub const ANM_FILE_STAGEBG: i32 = 4;
/// TODO(port): from `AnmIdx.hpp` (the file index, used by the ANM shim).
pub const ANM_FILE_PLAYER: i32 = 5;

/// Kept so the `c_char` import is used even if the stage-file table changes.
#[allow(dead_code)]
fn _assert_c_char(_: *const c_char) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shim_defaults_match_the_game() {
        let gm = GameManagerShim::default();
        assert_eq!(gm.difficulty, 1);
        assert_eq!(gm.game_region_size.x, 384.0);
        assert_eq!(gm.is_time_stopped, FALSE);
        let sup = SupervisorShim::default();
        assert_eq!(sup.game_speed, 1.0);
        assert_eq!(sup.default_config.bomb_count, 3);
    }

    #[test]
    fn bounds_check_matches_cpp() {
        let gm = GameManagerShim::default();
        assert_eq!(gm.is_in_bounds(192.0, 224.0, 10.0, 10.0), TRUE);
        assert_eq!(gm.is_in_bounds(0.0, 224.0, 10.0, 10.0), TRUE);
        assert_eq!(gm.is_in_bounds(-10.0, 224.0, 10.0, 10.0), FALSE);
        // The C++ compares `x - width/2 > regionWidth`, so 384 is still in.
        assert_eq!(gm.is_in_bounds(384.0, 224.0, 10.0, 10.0), TRUE);
        assert_eq!(gm.is_in_bounds(400.0, 224.0, 10.0, 10.0), FALSE);
    }

    #[test]
    fn dummy_sprite_has_unit_size() {
        let sprite = dummy_sprite();
        // SAFETY: the leaked dummy sprite is process-lifetime and valid.
        unsafe {
            assert_eq!((*sprite).width, 1.0);
            assert_eq!((*sprite).height, 1.0);
        }
    }
}
