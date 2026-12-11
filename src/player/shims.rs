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
    D3DXVECTOR3,
};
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
pub const D3DRS_FOGSTART: u32 = 36;
/// TODO(port): `D3DRS_FOGEND` from `d3d8.h`.
pub const D3DRS_FOGEND: u32 = 37;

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
// Manager accessors. The C++ globals are process-wide singletons; these
// wrappers point at the real manager ports so gameplay, rendering and state
// transitions share one source of truth.
// ---------------------------------------------------------------------------

pub fn anm_manager<R>(f: impl FnOnce(&mut crate::anm::anm_manager::AnmManager) -> R) -> R {
    crate::anm::anm_manager::anm_manager(f)
}

pub fn bullet_manager<R>(f: impl FnOnce(&mut crate::combat::bullet::BulletManager) -> R) -> R {
    crate::combat::bullet::bullet_manager(f)
}

pub fn enemy_manager<R>(f: impl FnOnce(&mut crate::combat::enemy_manager::EnemyManager) -> R) -> R {
    crate::combat::enemy_manager::enemy_manager(f)
}

pub fn effect_manager<R>(
    f: impl FnOnce(&mut crate::game::effect_manager::EffectManager) -> R,
) -> R {
    crate::game::effect_manager::effect_manager(f)
}

pub fn item_manager<R>(f: impl FnOnce(&mut crate::game::item_manager::ItemManager) -> R) -> R {
    crate::game::item_manager::item_manager(f)
}

pub fn game_manager<R>(f: impl FnOnce(&mut crate::system::game_manager::GameManager) -> R) -> R {
    f(crate::system::game_manager::game_manager())
}

pub fn supervisor<R>(f: impl FnOnce(&mut crate::system::supervisor::Supervisor) -> R) -> R {
    f(crate::system::supervisor::supervisor())
}

pub fn gui<R>(f: impl FnOnce(&mut crate::ui::gui::Gui) -> R) -> R {
    f(crate::ui::gui::gui())
}

/// Applies `f` to the global `g_SoundPlayer`.
pub fn sound_player<R>(f: impl FnOnce(&mut crate::sound::sound_player::SoundPlayer) -> R) -> R {
    crate::sound::sound_player::with_sound_player(f)
}

/// `IDirect3DDevice8::SetRenderState` on the live device, when one exists.
pub fn d3d_set_render_state(state: u32, value: u32) {
    let s = crate::system::supervisor::supervisor();
    if !s.d3d_device.is_null() {
        // SAFETY: the device is owned by the supervisor and the game is
        // single-threaded.
        unsafe { (*s.d3d_device).set_render_state(state, value) };
    }
}

/// `IDirect3DDevice8::SetViewport` on the live device, when one exists.
pub fn d3d_set_viewport(viewport: &D3DVIEWPORT8) {
    let s = crate::system::supervisor::supervisor();
    if !s.d3d_device.is_null() {
        // SAFETY: see `d3d_set_render_state`.
        unsafe { (*s.d3d_device).set_viewport(viewport) };
    }
}

/// `ScreenEffect_DrawRect`.
pub fn screen_effect_draw_rect(rect: &crate::core::FloatRect, color: D3DCOLOR) {
    crate::game::screen_effect::screen_effect_draw_rect(rect, color);
}

/// Mirrors `SetupCameraStageBackground` from `GameManager.cpp`.
pub fn setup_camera_stage_background(extra_render_distance: f32) {
    supervisor(|sup| {
        let width = sup.viewport.width.max(1) as f32;
        let height = sup.viewport.height.max(1) as f32;
        let middle_width = width / 2.0;
        let middle_height = height / 2.0;
        let aspect = width / height;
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
    use crate::compat::{FALSE, TRUE};

    #[test]
    fn bounds_check_matches_cpp() {
        let mut gm = crate::system::game_manager::GameManager::new();
        gm.game_region_size = crate::core::Float2 { x: 384.0, y: 448.0 };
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
