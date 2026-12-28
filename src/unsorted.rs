//! Rust-only glue and compatibility adapters that Cirno keeps in unassigned/unsorted helpers.

pub mod game {
//! Game data structures translated from the C++ decompilation.
//!
//! C++ inheritance (`AnmVm : AnmVmBase`) is represented by `#[repr(C)]`
//! composition: the base struct is embedded as the first field and exposed
//! through `Deref`, so field order and binary layout stay the same.
//!
//! [`shims`] holds inert placeholders for types that have not been ported yet
//! (renderer, managers and globals); the game logic in the other modules is
//! translated from the C++ source.

pub mod replay_data {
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
#[derive(Default)]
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

}
pub mod shims {
//! Remaining adapters for the ANM/renderer call spelling used by the game
//! modules; gameplay state is owned by the canonical singletons in
//! `system`, `ui`, `player`, `sound` and `combat`.

use crate::common::{BOOL, D3DCOLOR, D3DVIEWPORT8, FALSE, HRESULT};

/// TODO(port): replace with the real `Sprite` from `Sprite.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Sprite {
    /// TODO(port): real fields.
    pub unused: u8,
}

/// `SCRIPT_RUNNING` from `SpriteEngine.hpp`.
pub const SCRIPT_RUNNING: i32 = 0;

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
        _rects: *const crate::common::c_void,
        flags: u32,
        color: D3DCOLOR,
        _z: f32,
        _stencil: u32,
    ) {
        #[cfg(feature = "platform")]
        crate::platform::clear(flags, color);
        #[cfg(not(feature = "platform"))]
        let _ = (flags, color);
    }

    #[must_use]
    pub fn present(&mut self) -> HRESULT {
        if self.present_result != 0 {
            return self.present_result;
        }
        #[cfg(feature = "platform")]
        crate::platform::present();
        0
    }

    pub fn reset(&mut self, _params: &D3dPresentParametersShim) {}

    pub fn set_viewport(&mut self, viewport: &D3DVIEWPORT8) {
        #[cfg(feature = "platform")]
        crate::platform::set_viewport(
            viewport.x,
            viewport.y,
            viewport.width,
            viewport.height,
            viewport.minZ,
            viewport.maxZ,
        );
        #[cfg(not(feature = "platform"))]
        let _ = viewport;
    }

    pub fn set_texture_stage_state(&mut self, _stage: u32, _state: u32, _value: u32) {}

    pub fn set_render_state(&mut self, state: u32, value: u32) {
        #[cfg(feature = "platform")]
        match state {
            crate::system::shims::D3DRS_ZFUNC => {
                crate::platform::set_z_test(value != crate::system::shims::D3DCMP_ALWAYS);
            }
            crate::system::shims::D3DRS_ZWRITEENABLE => {
                crate::platform::set_z_write(value != 0);
            }
            _ => {}
        }
        #[cfg(not(feature = "platform"))]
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

/// Applies `f` to the lightweight supervisor view used by the screen-effect
/// renderer shim, syncing the touched fields back to the real singleton.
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
    let mut s = SupervisorShim {
        viewport,
        game_speed,
        cur_state,
        color_compositing_disabled: color_disabled,
        depth_test_disabled: depth_disabled,
        ..SupervisorShim::default()
    };
    let res = f(&mut s);
    crate::system::supervisor::with_supervisor(|real| {
        real.viewport = s.viewport;
        real.game_speed = s.game_speed;
        real.cur_state = s.cur_state;
        real.cfg.opts.set(
            crate::system::supervisor::OPT_DISABLE_DEPTH_TEST,
            s.depth_test_disabled,
        );
        real.cfg.opts.set(
            crate::system::supervisor::OPT_DISABLE_COLOR_COMPOSITING,
            s.color_compositing_disabled,
        );
    });
    res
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

// `AsciiText.hpp`
/// TODO(port): from `AsciiText.hpp`.
pub const TEXT_RIGHT_ARROW: u8 = 0x7f;

}

pub use replay_data::*;
pub use shims::*;
pub use crate::spriteengine::anm_idx::*;
pub use crate::spriteengine::anm_vm::*;
pub use crate::effect as effect_data;
pub use crate::effect::*;
pub use crate::effect_manager as effect;
pub use crate::effect_manager::*;
pub use crate::item as item_manager;
pub use crate::item::*;
pub use crate::musicscreen as music_room;
pub use crate::musicscreen::*;
pub use crate::screeneffect as screen_effect;
pub use crate::screeneffect::*;

}

pub mod combat {
//! Compatibility facade for the old `combat` module grouping.
//!
//! Cirno's `/src` layout splits these implementations into top-level
//! `bomb.cpp`, `bullet.cpp`, `enemy.cpp`, `enemyscript.cpp` and
//! `enemyscriptpattern.cpp` modules. The Rust-specific cross-module shims
//! remain in [`shims`].

pub mod shims {
//! C++-named adapters and constants used by the translated combat modules.
//!
//! Core managers now point directly at their canonical implementations
//! (`GameManager`, `ItemManager`, `EffectManager`, `Gui`, `AsciiText`,
//! `SoundPlayer` and `Stage`); only the ANM call-name adapter, the renderer
//! state shim and header constants remain here.

#![allow(non_snake_case)]

use crate::common::{BOOL, D3DCOLOR, FALSE};
use crate::core::{ZunResult, Timer};
use crate::game::AnmVm;

// ---------------------------------------------------------------------------
// Animation manager (delegated to `crate::spriteengine::anm_manager`)
// ---------------------------------------------------------------------------

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SpriteEngine {
    pub unused: u8,
}

impl SpriteEngine {
    pub fn SetScript(&mut self, vm: &mut AnmVm, script: i32) {
        crate::spriteengine::anm_manager(|m| m.SetScript(vm, script));
    }

    pub fn SetNewScript(&mut self, vm: &mut AnmVm, script: i32) {
        crate::spriteengine::anm_manager(|m| m.SetNewScript(vm, script));
    }

    pub fn SetSprite(&mut self, vm: &mut AnmVm, sprite: i32) {
        crate::spriteengine::anm_manager(|m| {
            let _ = m.SetSprite(vm, sprite);
        });
    }

    pub fn SetNewSprite(&mut self, vm: &mut AnmVm, sprite: i32) {
        crate::spriteengine::anm_manager(|m| m.set_new_sprite(vm, sprite));
    }

    #[must_use]
    pub fn RunAnm(&mut self, vm: &mut AnmVm) -> i32 {
        crate::spriteengine::anm_manager(|m| m.RunAnm(vm))
    }

    pub fn Draw3D(&mut self, vm: &AnmVm) {
        crate::spriteengine::anm_manager(|m| {
            let _ = m.Draw3D(vm);
        });
    }

    pub fn Draw2D(&mut self, vm: &AnmVm) {
        crate::spriteengine::anm_manager(|m| {
            let _ = m.Draw2D(vm);
        });
    }

    pub fn Draw3DRotated(&mut self, vm: &AnmVm) {
        crate::spriteengine::anm_manager(|m| {
            let _ = m.Draw3DRotated(vm);
        });
    }

    pub fn Draw2DRotated(&mut self, vm: &AnmVm) {
        crate::spriteengine::anm_manager(|m| {
            let _ = m.Draw2DRotated(vm);
        });
    }

    pub fn LoadAnm(&mut self, file: i32, path: &str, offset: i32) -> ZunResult {
        crate::spriteengine::anm_manager(|m| m.LoadAnm(file, path, offset))
    }

    pub fn UnloadAnm(&mut self, file: i32) {
        crate::spriteengine::anm_manager(|m| m.ReleaseAnm(file));
    }
}

/// The only `RunAnm` status the ported managers distinguish.
pub const SCRIPT_RUNNING: i32 = 0;

// ---------------------------------------------------------------------------
// Player (unified with real `crate::player::Player`)
// ---------------------------------------------------------------------------

pub use crate::player::{BombCallback, BombInfo, Player, PlayerRect};

pub const MAX_BOMB_PROJECTILES: usize = 8;
pub const VMS_PER_BOMB_PROJECTILE: usize = 4;
pub const REIMU_A_BOMB_PROJECTILES: usize = 8;
pub const REIMU_B_BOMB_PROJECTILES: usize = 4;
pub const MARISA_A_BOMB_PROJECTILES: usize = 8;
pub const MARISA_B_BOMB_PROJECTILES: usize = 4;
pub const MAX_DAMAGE_REGION_COUNT: usize = 32;
pub const MAX_CANCEL_REGION_COUNT: usize = 16;

// ---------------------------------------------------------------------------
// Game manager, GUI and the remaining manager shims
// ---------------------------------------------------------------------------

// Canonical score/config types and gameplay singletons.
pub use crate::gamemanager::{
    with_game_manager as game_manager, Catk, Difficulty, GameManager, StageNumber, CATK_COUNT,
};
pub const MAX_SPELL_ATTEMPTS: i32 = 9999;

// Real managers backed by their canonical thread-local singletons.
pub use crate::gui::{with_gui as gui, Gui};

pub use crate::effect_manager::{
    effect_manager, with_effect, EffectManager, MAX_EFFECT_COUNT,
};

pub use crate::item::{item_manager, ItemManager};
pub use crate::stage::{with_stage as stage, Stage};
pub use crate::sound::sound_player::{with_sound_player as sound_player, SoundIdx, SoundPlayer};
pub use crate::ascii::{with_ascii_manager as ascii_manager, AsciiText};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct D3dDeviceShim {
    pub last_render_state: u32,
    pub last_render_value: u32,
}

impl D3dDeviceShim {
    pub fn SetRenderState(&mut self, state: u32, value: u32) {
        self.last_render_state = state;
        self.last_render_value = value;
        crate::system::shims::with_d3d_device(|d| d.set_render_state(state, value));
    }
}

/// TODO(port): replace with the real `Supervisor` from `Supervisor.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct SupervisorShim {
    pub d3d_device: D3dDeviceShim,
    pub game_speed: f32,
    pub has_d3d_hardware_vertex_processing: BOOL,
}

impl Default for SupervisorShim {
    fn default() -> Self {
        Self {
            d3d_device: D3dDeviceShim::default(),
            game_speed: 1.0,
            has_d3d_hardware_vertex_processing: FALSE,
        }
    }
}

/// TODO(port): replace with the real `ScreenEffect` from `ScreenEffect.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct ScreenEffectShim {
    pub effect_type: i32,
    pub duration: u32,
    pub generic_param: u32,
    pub shakiness_param: u32,
    pub timer: Timer,
}

impl Default for ScreenEffectShim {
    fn default() -> Self {
        Self {
            effect_type: 0,
            duration: 0,
            generic_param: 0,
            shakiness_param: 0,
            timer: Timer::ZERO,
        }
    }
}

// ---------------------------------------------------------------------------
// Globals. `LocalKey::with` cannot hand a `RefMut` out of its closure, so
// every accessor applies the caller's closure while the borrow is alive.
// ---------------------------------------------------------------------------

thread_local! {
    pub static EFFECTS_COLOR_TABLE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub fn player<R>(f: impl FnOnce(&mut Player) -> R) -> R {
    crate::player::with_player(f)
}
pub fn anm_manager<R>(f: impl FnOnce(&mut SpriteEngine) -> R) -> R {
    let mut shim = SpriteEngine { unused: 0 };
    f(&mut shim)
}
pub fn supervisor<R>(f: impl FnOnce(&mut SupervisorShim) -> R) -> R {
    let (game_speed, hw_vp) = crate::system::supervisor::with_supervisor(|real| {
        (
            real.game_speed,
            real.has_d3d_hardware_vertex_processing as BOOL,
        )
    });
    let mut s = SupervisorShim {
        game_speed,
        has_d3d_hardware_vertex_processing: hw_vp,
        ..SupervisorShim::default()
    };
    let res = f(&mut s);
    crate::system::supervisor::with_supervisor(|real| {
        real.game_speed = s.game_speed;
        real.has_d3d_hardware_vertex_processing = s.has_d3d_hardware_vertex_processing as u8;
    });
    res
}
// ---------------------------------------------------------------------------
// Constants from headers that are not ported yet (all values are 1.02h).
// ---------------------------------------------------------------------------

/// TODO(port): from `Gui.hpp`.
pub const MSG_SCRIPTS_PER_CHARACTER: i32 = 10;
/// TODO(port): `MSG_SCRIPT_ID`.
#[must_use]
pub const fn MSG_SCRIPT_ID(character: i32, num: i32) -> i32 {
    num + character * MSG_SCRIPTS_PER_CHARACTER
}

/// TODO(port): from `ResultScreen.hpp`.
pub const POWER_PER_LEVEL: i32 = 16;
pub const LEVEL_1: i32 = POWER_PER_LEVEL / 2;
pub const LEVEL_2: i32 = POWER_PER_LEVEL;
pub const LEVEL_3: i32 = POWER_PER_LEVEL * 2;
pub const LEVEL_4: i32 = POWER_PER_LEVEL * 3;
pub const LEVEL_5: i32 = POWER_PER_LEVEL * 4;
pub const LEVEL_6: i32 = POWER_PER_LEVEL * 5;
pub const LEVEL_7: i32 = POWER_PER_LEVEL * 6;
pub const LEVEL_8: i32 = POWER_PER_LEVEL * 8 - 1;
pub const LEVEL_UNREACHABLE: i32 = 999;
pub const MAX_POWER: i32 = POWER_PER_LEVEL * 8;

/// `ItemManager.hpp` item enums (canonical definitions).
pub use crate::item::{ItemState, ItemType};

pub const ITEM_RANDOM_ITEM: i32 = ItemType::RandomItem as i32;
pub const ITEM_POWER_SMALL: i32 = ItemType::PowerSmall as i32;
pub const ITEM_POINT: i32 = ItemType::Point as i32;
pub const ITEM_POWER_BIG: i32 = ItemType::PowerBig as i32;
pub const ITEM_STAR: i32 = ItemType::Star as i32;

pub const ITEM_STATE_FALLING: i32 = ItemState::Falling as i32;
pub const ITEM_STATE_MAGNETED: i32 = ItemState::Magneted as i32;
pub const ITEM_STATE_SPAWNED_BY_PLAYER_DEATH: i32 =
    ItemState::SpawnedByPlayerDeath as i32;
pub const ITEM_DROP_RANGE: f32 = crate::item::ITEM_DROP_RANGE;

/// TODO(port): from `EffectManager.hpp`.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParticleEffects {
    ParticlePop = 0,
    ParticleSwirl = 1,
    ParticlePopLarge = 2,
    ParticleBombFlash = 3,
    ParticleSpark = 4,
    ParticleSparkRed = 5,
    ParticleSparkGreen = 6,
    ParticleSparkBlue = 7,
    ParticleSparkSmall = 8,
    ParticleSparkRedSmall = 9,
    ParticleSparkGreenSmall = 10,
    ParticleSparkBlueSmall = 11,
    ParticleFlash = 12,
    ParticleSpellOrbit = 13,
    ParticleSpellOrbitDupe = 14,
    ParticleSpellOrbitDupe2 = 15,
    ParticleSpellBackground = 16,
    ParticleGlow = 17,
    ParticleDimGlow = 18,
    ParticleDimSpark = 19,
}

pub const PARTICLE_POP: i32 = ParticleEffects::ParticlePop as i32;
pub const PARTICLE_SPARK: i32 = ParticleEffects::ParticleSpark as i32;
pub const PARTICLE_FLASH: i32 = ParticleEffects::ParticleFlash as i32;
pub const PARTICLE_SPELL_ORBIT: i32 = ParticleEffects::ParticleSpellOrbit as i32;
pub const PARTICLE_DIM_SPARK: i32 = ParticleEffects::ParticleDimSpark as i32;

/// TODO(port): from `EffectManager.hpp` (`deathSparkParticle` offset).
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SparkEffects {
    SparkTypeWhite = 0,
    SparkTypeRed = 1,
    SparkTypeGreen = 2,
    SparkTypeBlue = 3,
    SparkTypeWhiteSmall = 4,
    SparkTypeRedSmall = 5,
    SparkTypeGreenSmall = 6,
    SparkTypeBlueSmall = 7,
}
pub const SPARK_TYPE_WHITE: i32 = SparkEffects::SparkTypeWhite as i32;

pub const NO_SOUND: i32 = SoundIdx::NoSound as i32;
pub const SOUND_SHOOT: i32 = SoundIdx::SoundShoot as i32;
pub const SOUND_ENEMY_DIE: i32 = SoundIdx::SoundEnemyDie as i32;
pub const SOUND_CHARGE_2: i32 = SoundIdx::SoundCharge2 as i32;
pub const SOUND_BULLET: i32 = SoundIdx::SoundBullet as i32;
pub const SOUND_BULLET_4: i32 = SoundIdx::SoundBullet4 as i32;
pub const SOUND_FANTASY_SEAL_START: i32 = SoundIdx::SoundFantasySealStart as i32;
pub const SOUND_FANTASY_SEAL_ATTACK: i32 = SoundIdx::SoundFantasySealAttack as i32;
pub const SOUND_MASTER_SPARK: i32 = SoundIdx::SoundMasterSpark as i32;
pub const SOUND_ENEMY_HIT: i32 = SoundIdx::SoundEnemyHit as i32;
#[must_use]
pub const fn IS_VALID_SFX(sfx: i32) -> bool {
    sfx >= 0
}

/// TODO(port): from `ScreenEffect.hpp`.
pub const SCREEN_EFFECT_FADE_IN: i32 = 0;
pub const SCREEN_EFFECT_SHAKE: i32 = 1;
pub const SCREEN_EFFECT_FADE_OUT: i32 = 2;

#[must_use]
pub fn ScreenEffect_RegisterChain(
    effect_type: i32,
    duration: u32,
    effect_param1: u32,
    effect_param2: u32,
    unused_effect_param: u32,
) -> usize {
    crate::screeneffect::StartEffect(
        effect_type,
        duration,
        effect_param1,
        effect_param2,
        unused_effect_param,
    )
}

pub fn ScreenEffect_DrawRect(rect: &crate::core::FloatRect, color: D3DCOLOR) {
    crate::screeneffect::DrawColorRect(rect, color);
}

/// TODO(port): from `Stage.hpp`.
pub const SPELL_STATE_NOT_ACTIVE: i32 = 0;
pub const SPELL_STATE_FADING_IN: i32 = 1;

/// TODO(port): from `Supervisor.hpp`.
pub const GAME_REGION_LEFT: f32 = 0.0;
pub const GAME_REGION_TOP: f32 = 0.0;
pub const GAME_REGION_POS_X: f32 = 32.0;
pub const GAME_REGION_POS_Y: f32 = 16.0;
pub const GAME_REGION_WIDTH: f32 = 384.0;
pub const GAME_REGION_HEIGHT: f32 = 448.0;
pub const GAME_REGION_RIGHT: f32 = GAME_REGION_LEFT + GAME_REGION_WIDTH;
pub const GAME_REGION_BOTTOM: f32 = GAME_REGION_TOP + GAME_REGION_HEIGHT;
pub const GAME_REGION_CENTER_X: f32 = (GAME_REGION_RIGHT - GAME_REGION_LEFT) / 2.0;
pub const GAME_REGION_CENTER_Y: f32 = (GAME_REGION_BOTTOM - GAME_REGION_TOP) / 2.0;
pub const GAME_WINDOW_WIDTH: i32 = 640;
pub const GAME_WINDOW_HEIGHT: i32 = 480;
pub const GAME_REGION_POS_RIGHT: f32 = GAME_REGION_POS_X + GAME_REGION_WIDTH;
pub const GAME_REGION_POS_BOTTOM: f32 = GAME_REGION_POS_Y + GAME_REGION_HEIGHT;

// `Player.hpp`
pub const PLAYER_BULLET_DEFAULT: u8 = 0;
pub const PLAYER_BULLET_HOMING: u8 = 1;
pub const PLAYER_BULLET_ACCELERATE: u8 = 2;
pub const PLAYER_LASER: u8 = 3;
pub const SPAWN_FROM_PLAYER: u8 = 0;
#[must_use]
pub const fn SPAWN_FROM_OPTION(idx: u8) -> u8 {
    idx + 1
}

/// Script ids referenced by `BulletData.cpp` (values from `AnmIdx.hpp`).
pub const ANM_SCRIPT_REIMU_TALISMAN: i16 = 0x440;
pub const ANM_SCRIPT_REIMU_HOMING_AMULET: i16 = 0x441;
pub const ANM_SCRIPT_REIMU_NEEDLE: i16 = 0x442;
pub const ANM_SCRIPT_MARISA_MAGIC: i16 = 0x440;
pub const ANM_SCRIPT_MARISA_MISSILE_TINY: i16 = 0x441;
pub const ANM_SCRIPT_MARISA_MISSILE_SMALL: i16 = 0x442;
pub const ANM_SCRIPT_MARISA_MISSILE_MEDIUM: i16 = 0x443;
pub const ANM_SCRIPT_MARISA_MISSILE_LARGE: i16 = 0x444;
pub const ANM_SCRIPT_MARISA_LASER_SMALL: i16 = 0x445;
pub const ANM_SCRIPT_MARISA_LASER_MEDIUM: i16 = 0x446;
pub const ANM_SCRIPT_MARISA_LASER_LARGE: i16 = 0x447;

/// TODO(port): from `i18n.tpl` (the Japanese 1.02h strings).
pub const TH_REIMU_A_BOMB_NAME: &str = "霊符「夢想封印」";
pub const TH_REIMU_B_BOMB_NAME: &str = "夢符「封魔陣」";
pub const TH_MARISA_A_BOMB_NAME: &str = "魔符「スターダストレヴァリエ」";
pub const TH_MARISA_B_BOMB_NAME: &str = "恋符「マスタースパーク」";

/// Collision results from `Player.hpp`.
pub const COLLISION_NONE: i32 = 0;
pub const COLLISION_HIT: i32 = 1;
pub const COLLISION_GRAZE: i32 = 2;
pub const GRAZE_FALSE: i32 = 0;
pub const GRAZE_TRUE: i32 = 1;
pub const CANCELED_BY_BOMB: i32 = 2;

/// TODO(port): from `Player.hpp`.
pub const PLAYER_STATE_INVULNERABLE: i8 = 3;

/// TODO(port): from `Global.hpp` / `SpriteEngine.hpp`.
pub const TH_ERR_ECLMANAGER_ENEMY_DATA_CORRUPT: &str =
    "敵データの読み込みに失敗しました、データが壊れてるか失われています\n";

#[must_use]
pub fn IsNotLoadingNextStage() -> bool {
    crate::system::supervisor::with_supervisor(|s| s.is_not_loading_next_stage() != FALSE)
}

#[must_use]
pub fn HasD3dHardwareVertexProcessing() -> bool {
    crate::system::supervisor::with_supervisor(|s| {
        i32::from(s.has_d3d_hardware_vertex_processing) != FALSE
    })
}

#[must_use]
pub fn IsHardwareBlendingDisabled() -> bool {
    crate::system::supervisor::with_supervisor(|s| s.is_hardware_blending_disabled() != FALSE)
}

#[must_use]
pub fn game_speed() -> f32 {
    crate::system::supervisor::with_supervisor(|s| s.game_speed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::TRUE;

    #[test]
    fn enum_values() {
        assert_eq!(Difficulty::Easy as i32, 0);
        assert_eq!(Difficulty::Extra as i32, 4);
        assert_eq!(StageNumber::ExtraStage as i32, 7);
        assert_eq!(ITEM_STAR, 6);
        assert_eq!(PARTICLE_FLASH, 12);
        assert_eq!(SOUND_FANTASY_SEAL_START, 13);
        assert_eq!(SCREEN_EFFECT_SHAKE, 1);
        assert_eq!(LEVEL_8, 127);
    }

    #[test]
    fn helpers() {
        assert_eq!(SPAWN_FROM_OPTION(0), 1);
        assert_eq!(SPAWN_FROM_OPTION(1), 2);
        assert_eq!(MSG_SCRIPT_ID(1, 3), 13);
        assert!(IS_VALID_SFX(0));
        assert!(!IS_VALID_SFX(NO_SOUND));
    }

    #[test]
    fn game_manager_in_bounds() {
        let gm = GameManager::default();
        assert_eq!(gm.IsInPlayArea(192.0, 224.0, 16.0, 16.0), TRUE);
        assert_eq!(gm.IsInPlayArea(-10.0, 224.0, 16.0, 16.0), FALSE);
        assert_eq!(gm.IsInPlayArea(192.0, 500.0, 16.0, 16.0), FALSE);
        assert_eq!(gm.RankLerpInt(0, 32), 0);
    }
}

}

pub use crate::bomb as bomb_data;
pub use crate::bullet;
pub use crate::bullet_data;
pub use crate::enemy;
pub use crate::enemy_manager;
pub use crate::enemyscript as ecl_manager;
pub use crate::enemyscriptpattern as enemy_ecl_instr;
pub use shims::*;

pub use crate::bomb::*;
pub use crate::bullet::{
    bullet_manager, color_index, effects_color, sprite_height, sprite_width, Bullet, BulletAimMode,
    BulletBase, BulletColor16, BulletColor4, BulletColor8, BulletEffectType, BulletManager,
    BulletSpriteInfo, BulletState, BulletType, CancelType, Laser, LaserAimMode, LaserFlags,
    LaserSprite, LaserState, SpawnEffectColors, ANM_SCRIPT_BULLET_BALL,
    ANM_SCRIPT_BULLET_FIREBALL, ANM_SCRIPT_BULLET_RING_BALL, BULLET_ANM_SCRIPTS, BULLET_CANCEL,
    BULLET_CLEAR, BULLET_MANAGER, BULLET_SIZE_HUGE, BULLET_SIZE_LARGE, BULLET_SIZE_MEDIUM,
    BULLET_SIZE_SMALL, BULLET_SIZE_TINY, BULLET_SPAWN_EFFECTS_16_COLORS,
    BULLET_SPAWN_EFFECTS_8_COLORS, EFFECTS_COLOR_WITHOUT_TEXTURE_BLENDING,
    EFFECTS_COLOR_WITH_TEXTURE_BLENDING, EX_ACCELERATION, EX_ANGLE, EX_ANGLE_ADD,
    EX_ANGLE_PLAYER, EX_ANGLE_SET, EX_BOUNCE, EX_BOUNCE_TBLR, EX_BOUNCE_TLR, EX_SPAWN_EFFECT,
    EX_SPAWN_EFFECT_LONG, EX_SPAWN_EFFECT_SHORT, EX_SPAWN_SOUND, EX_SPEEDUP, EX_VELOCITY,
    LASER_FLAG_FADE_IN_OUT, LASER_FLAG_UNUSED, MAX_ENEMY_BULLETS, MAX_ENEMY_BULLET_TYPES,
    MAX_ENEMY_LASERS, SPAWN_EFFECT_BLUE, SPAWN_EFFECT_GREEN, SPAWN_EFFECT_RED, SPAWN_EFFECT_WHITE,
    SPAWN_EFFECT_YELLOW,
};
pub use crate::bullet_data::*;
pub use crate::enemyscript::*;
pub use crate::enemy::*;
pub use crate::enemyscriptpattern::*;
pub use crate::enemy_manager::{
    enemy_manager, kill_nonboss_enemies, EnemyManager, Spellcard, ENEMY_MANAGER, MAX_BOSS_COUNT,
    MAX_ENEMY_COUNT, RANDOM_ITEMS,
};

}

pub mod screens {
//! Compatibility facade for the old `screens` module grouping.
//!
//! Cirno's `/src` layout has top-level `mainmenu.cpp`, `resultscreen.cpp`
//! and `ending.cpp`; their implementations now live in the corresponding
//! crate-root modules. Shared screen shims remain in [`shims`].

pub mod shims {
//! No-op stand-ins and constants used by the three screen modules.
//!
//! Nothing in this file renders, plays audio or performs real asset I/O: every
//! such item is marked `// TODO(port):`. The surrounding menu, score and ending
//! logic is real and keeps the C++ control flow. Only the types that the
//! screens need are mirrored here; do not edit shims in other directories.

#![allow(non_snake_case)]

use std::cell::Cell;
use std::ffi::c_char;
use std::ptr;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::common::{BOOL, D3DCOLOR, D3DXVECTOR3, TRUE};
use crate::core::{
    button, file_system, read_file_size, set_read_file_size, ControllerButton, ControllerMapping,
    FloatRect, ZunResult,
};
use crate::game::{AnmVm, AnmVmAnchor, ReplayData, ReplayStageData, DEFAULT_ANM_FONT_SIZE};
use crate::replay::{ValidateReplay, ReplayFileHeader};

// ---------------------------------------------------------------------------
// Constants from headers that are not ported yet (all values are 1.02h).
// ---------------------------------------------------------------------------

/// TODO(port): from `Supervisor.hpp`.
pub const GAME_WINDOW_WIDTH: i32 = 640;
/// TODO(port): from `Supervisor.hpp`.
pub const GAME_WINDOW_HEIGHT: i32 = 480;
/// TODO(port): from `Supervisor.hpp`.
pub const DEFAULT_LIFE_COUNT: i32 = 2;
/// TODO(port): from `Supervisor.hpp`.
pub const DEFAULT_BOMB_COUNT: i32 = 3;
/// TODO(port): from `Supervisor.hpp`.
pub const DEFAULT_HIGH_SCORE_NAME: &str = "Nanashi ";
/// TODO(port): from `Supervisor.hpp`.
pub const MUSIC_MODE_OFF: i32 = 0;
/// TODO(port): from `Supervisor.hpp`.
pub const MUSIC_MODE_WAV: i32 = 1;
/// TODO(port): from `Supervisor.hpp`.
pub const MUSIC_MODE_MIDI: i32 = 2;
/// TODO(port): from `Supervisor.hpp`.
pub const SUPERVISOR_STATE_INIT: i32 = 0;
/// TODO(port): from `Supervisor.hpp`.
pub const SUPERVISOR_STATE_MAINMENU: i32 = 1;
/// TODO(port): from `Supervisor.hpp`.
pub const SUPERVISOR_STATE_GAMEMANAGER: i32 = 2;
/// TODO(port): from `Supervisor.hpp`.
pub const SUPERVISOR_STATE_NEXT_STAGE: i32 = 3;
/// TODO(port): from `Supervisor.hpp`.
pub const SUPERVISOR_STATE_EXITSUCCESS: i32 = 4;
/// TODO(port): from `Supervisor.hpp`.
pub const SUPERVISOR_STATE_EXITERROR: i32 = 5;
/// TODO(port): from `Supervisor.hpp`.
pub const SUPERVISOR_STATE_RESULTSCREEN: i32 = 6;
/// TODO(port): from `Supervisor.hpp`.
pub const SUPERVISOR_STATE_RESULTSCREEN_FROMGAME: i32 = 7;
/// TODO(port): from `Supervisor.hpp`.
pub const SUPERVISOR_STATE_MUSICROOM: i32 = 9;
/// TODO(port): from `Supervisor.hpp`.
pub const TL_PBG3_INDEX: i32 = 3;
/// TODO(port): from `Supervisor.hpp`.
pub const ED_PBG3_INDEX: i32 = 5;
/// TODO(port): from `Supervisor.hpp`.
pub const REPLAY_VERSION: u16 = 0x0102;
/// TODO(port): from `ResultScreen.hpp`.
pub const ALL_CLEARED: i32 = 99;
/// TODO(port): from `ResultScreen.hpp`.
pub const CATK_COUNT: usize = 64;
/// TODO(port): from `ResultScreen.hpp`.
pub const HSCR_NUM_DIFFICULTIES: usize = 5;
/// TODO(port): from `ResultScreen.hpp`.
pub const HSCR_NUM_SCORES_SLOTS: usize = 10;
/// TODO(port): from `ResultScreen.hpp`.
pub const PSCR_NUM_STAGES: usize = 6;
/// TODO(port): from `ResultScreen.hpp`.
pub const PSCR_NUM_DIFFICULTIES: usize = 4;
/// TODO(port): from `ResultScreen.hpp`.
pub const CLRD_NUM_DIFFICULTIES: usize = 5;
/// TODO(port): from `ResultScreen.hpp`.
pub const TH6K_VERSION: u8 = 16;
/// TODO(port): from `ResultScreen.hpp`.
pub const SCORE_DAT_FILE_BUFFER_SIZE: usize = 0xa0000;
/// TODO(port): from `MainMenu.hpp`.
pub const REPLAYS_PER_PAGE: usize = 15;
/// TODO(port): from `MainMenu.hpp`.
pub const USER_REPLAY_PAGES: usize = 3;
/// TODO(port): from `MainMenu.hpp`.
pub const NORMAL_REPLAY_COUNT: usize = REPLAYS_PER_PAGE;
/// TODO(port): from `MainMenu.hpp`.
pub const USER_REPLAY_COUNT: usize = USER_REPLAY_PAGES * REPLAYS_PER_PAGE;
/// TODO(port): from `MainMenu.hpp`.
pub const TOTAL_REPLAY_COUNT: usize = NORMAL_REPLAY_COUNT + USER_REPLAY_COUNT;
/// TODO(port): from `SoundPlayer.hpp`.
pub const SOUND_MENU_SELECT: i32 = 10;
/// TODO(port): from `SoundPlayer.hpp`.
pub const SOUND_MENU_CANCEL: i32 = 11;
/// TODO(port): from `SoundPlayer.hpp`.
pub const SOUND_MOVE_CURSOR: i32 = 12;
/// TODO(port): from `SoundPlayer.hpp`.
pub const SOUND_EXTEND: i32 = 28;
/// `TH_JP_TL_DAT_FILE` from `i18n.tpl` (original Japanese build).
pub const TH_TL_DAT_FILE: &str = "紅魔郷TL.dat";
/// `TH_JP_ED_DAT_FILE` from `i18n.tpl` (original Japanese build).
pub const TH_ED_DAT_FILE: &str = "紅魔郷ED.dat";

// ---------------------------------------------------------------------------
// Small renderer/audio/asset shims.
// ---------------------------------------------------------------------------

/// TODO(port): replace with the real `SpriteEngine`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AnmManagerShim {
    /// `TRUE` so animation loops behave like the game's normal render path.
    pub should_draw_result: BOOL,
}

impl Default for AnmManagerShim {
    fn default() -> Self {
        Self {
            should_draw_result: TRUE,
        }
    }
}

fn with_real_anm<R>(f: impl FnOnce(&mut crate::spriteengine::SpriteEngine) -> R) -> R {
    crate::spriteengine::anm_manager(f)
}

impl AnmManagerShim {
    pub fn SetNewScript(&self, vm: &mut AnmVm, script: i32) {
        with_real_anm(|m| m.SetNewScript(vm, script))
    }
    pub fn SetScript(&self, vm: &mut AnmVm, script: i32) {
        with_real_anm(|m| m.SetScript(vm, script))
    }
    pub fn set_new_sprite(&self, vm: &mut AnmVm, sprite: i32) {
        with_real_anm(|m| m.set_new_sprite(vm, sprite))
    }
    pub fn SetSprite(&self, vm: &mut AnmVm, sprite: i32) {
        let _ = with_real_anm(|m| m.SetSprite(vm, sprite));
    }
    #[must_use]
    pub fn RunAnm(&self, vm: &mut AnmVm) -> i32 {
        with_real_anm(|m| m.RunAnm(vm))
    }
    #[must_use]
    pub fn should_draw(&self, vm: &AnmVm) -> BOOL {
        with_real_anm(|m| m.should_draw(vm))
    }
    pub fn Draw2D(&self, vm: &mut AnmVm) {
        let _ = with_real_anm(|m| m.Draw2D(vm));
    }
    pub fn Draw2DRotated(&self, vm: &mut AnmVm) {
        let _ = with_real_anm(|m| m.Draw2DRotated(vm));
    }
    pub fn draw_text_to_texture_center(
        &self,
        vm: &mut AnmVm,
        text_color: D3DCOLOR,
        shadow_color: D3DCOLOR,
        text: &[u8],
    ) {
        let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
        let text_str = crate::common::decode_shift_jis(&text[..end]);
        with_real_anm(|m| m.draw_text_to_texture_center(vm, text_color, shadow_color, &text_str));
    }
    pub fn draw_text_to_texture_left(
        &self,
        vm: &mut AnmVm,
        text_color: D3DCOLOR,
        shadow_color: D3DCOLOR,
        text: &[u8],
    ) {
        let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
        let text_str = crate::common::decode_shift_jis(&text[..end]);
        with_real_anm(|m| m.draw_text_to_texture_left(vm, text_color, shadow_color, &text_str));
    }
    pub fn LoadSurface(&self, surface: i32, path: &str) -> ZunResult {
        with_real_anm(|m| m.LoadSurface(surface, path))
    }
    pub fn ReleaseSurface(&self, surface: i32) {
        with_real_anm(|m| m.ReleaseSurface(surface))
    }
    pub fn LoadAnm(&self, file: i32, path: &str, offset: i32) -> ZunResult {
        with_real_anm(|m| m.LoadAnm(file, path, offset))
    }
    pub fn ReleaseAnm(&self, file: i32) {
        with_real_anm(|m| m.ReleaseAnm(file))
    }
    pub fn clear_script_range(&self, start: i32, count: i32) {
        with_real_anm(|m| m.clear_script_range(start, count))
    }
    pub fn ClearTexture(&self) {
        with_real_anm(|m| m.ClearTexture())
    }
    pub fn ClearSpriteData(&self) {
        with_real_anm(|m| m.ClearSpriteData())
    }
    pub fn ClearBlendMode(&self) {
        with_real_anm(|m| m.ClearBlendMode())
    }
    pub fn ClearVertexFormat(&self) {
        with_real_anm(|m| m.ClearVertexFormat())
    }
    pub fn CopySurfaceToBackBuffer(
        &self,
        file: i32,
        src_x: i32,
        src_y: i32,
        dst_x: i32,
        dst_y: i32,
    ) {
        with_real_anm(|m| m.CopySurfaceToBackBuffer(file, src_x, src_y, dst_x, dst_y))
    }
    #[allow(clippy::too_many_arguments)]
    pub fn copy_surface_to_back_buffer_rect(
        &self,
        file: i32,
        src_x: i32,
        src_y: i32,
        dst_x: f32,
        dst_y: f32,
        width: i32,
        height: i32,
    ) {
        with_real_anm(|m| {
            m.copy_surface_to_back_buffer_sized(
                file,
                dst_x as i32,
                dst_y as i32,
                src_x,
                src_y,
                width,
                height,
            )
        })
    }
}

/// TODO(port): replace with the real `SoundPlayer`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SoundPlayerShim {
    /// Last id requested, so the shim can be inspected in tests.
    pub last_sound_id: i32,
}

#[allow(non_snake_case)]
impl SoundPlayerShim {
    pub fn QueueSound(&self, id: i32, _unused: i32) {
        crate::sound::sound_player::with_sound_player(|p| p.QueueSound(id, 0));
    }
}

// The `supervisor` / `game_manager` / `d3d_device` stand-ins have been removed:
// `supervisor()` and `game_manager()` below now return the real singletons from
// `crate::system`. The screen modules call them with the same field names.

/// `ScreenEffect_DrawRect`.
pub fn DrawColorRect(rect: &FloatRect, color: D3DCOLOR) {
    crate::screeneffect::DrawColorRect(rect, color);
}

/// `SCREEN_EFFECT_FADE_IN`.
pub fn screen_effect_fade_in(duration: i32, color: D3DCOLOR) {
    let _ = crate::screeneffect::screen_effect_fade_in(duration.max(0) as u32, color);
}

/// TODO(port): replace with the real `AsciiText`.
#[repr(C)]
#[derive(Clone, Debug, Default)]
pub struct AsciiManagerShim {
    pub color: D3DCOLOR,
    pub is_selected: BOOL,
    pub scale_x: f32,
    pub scale_y: f32,
    /// Formatted strings, kept for tests until the real text renderer exists.
    pub rendered: Vec<String>,
}

/// Converts a C `char` buffer to bytes for the ASCII shim.
#[must_use]
pub fn c_char_bytes(buf: &[c_char]) -> Vec<u8> {
    buf.iter()
        .take_while(|&&c| c != 0)
        .map(|&c| c as u8)
        .collect()
}

/// TODO(port): real `AsciiText::AddFormatText` argument formatting.
#[derive(Clone, Debug)]
pub enum FormatArg {
    Int(i32),
    Uint(u32),
    Float(f32),
    Str(Vec<u8>),
}

impl FormatArg {
    fn bytes(&self, spec: &str) -> Vec<u8> {
        let spec_bytes = spec.as_bytes();
        let mut i = 0usize;
        let mut left_align = false;
        let mut zero_pad = false;
        while i < spec_bytes.len() {
            match spec_bytes[i] {
                b'-' => left_align = true,
                b'0' => zero_pad = true,
                _ => break,
            }
            i += 1;
        }
        let width_start = i;
        while i < spec_bytes.len() && spec_bytes[i].is_ascii_digit() {
            i += 1;
        }
        let width: usize = spec[width_start..i].parse().unwrap_or(0);
        let mut precision: Option<usize> = None;
        if i < spec_bytes.len() && spec_bytes[i] == b'.' {
            i += 1;
            let precision_start = i;
            while i < spec_bytes.len() && spec_bytes[i].is_ascii_digit() {
                i += 1;
            }
            precision = Some(if i > precision_start {
                spec[precision_start..i].parse().unwrap_or(0)
            } else {
                0
            });
        }
        match self {
            Self::Int(v) => format_int_bytes(
                &v.to_string(),
                width,
                precision,
                left_align,
                zero_pad,
            ),
            Self::Uint(v) => format_int_bytes(
                &v.to_string(),
                width,
                precision,
                left_align,
                zero_pad,
            ),
            Self::Float(v) => {
                let text = format!("{v:.*}", precision.unwrap_or(6));
                pad_number_bytes(text.into_bytes(), width, zero_pad, left_align)
            }
            Self::Str(bytes) => {
                let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
                let raw = &bytes[..end];
                let raw = precision.map_or(raw, |limit| &raw[..raw.len().min(limit)]);
                // `printf("%Ns", ...)` pads by byte count; the original
                // strings are raw Shift-JIS bytes.
                if width > raw.len() {
                    let mut out = Vec::with_capacity(width);
                    let pad = width - raw.len();
                    if left_align {
                        out.extend_from_slice(raw);
                        out.resize(width, b' ');
                    } else {
                        out.resize(pad, b' ');
                        out.extend_from_slice(raw);
                    }
                    out
                } else {
                    raw.to_vec()
                }
            }
        }
    }
}

fn format_int_bytes(
    raw: &str,
    width: usize,
    precision: Option<usize>,
    left_align: bool,
    zero_pad: bool,
) -> Vec<u8> {
    let (sign, digits) = match raw.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", raw),
    };
    let zero_digits = precision.unwrap_or(0).saturating_sub(digits.len());
    let content_len = sign.len() + zero_digits + digits.len();
    let pad = width.saturating_sub(content_len);
    let mut out = Vec::with_capacity(width.max(content_len));
    if left_align {
        out.extend_from_slice(sign.as_bytes());
        out.resize(out.len() + zero_digits, b'0');
        out.extend_from_slice(digits.as_bytes());
        out.resize(out.len() + pad, b' ');
    } else if zero_pad && precision.is_none() {
        out.extend_from_slice(sign.as_bytes());
        out.resize(out.len() + pad, b'0');
        out.extend_from_slice(digits.as_bytes());
    } else {
        out.resize(pad, b' ');
        out.extend_from_slice(sign.as_bytes());
        out.resize(out.len() + zero_digits, b'0');
        out.extend_from_slice(digits.as_bytes());
    }
    out
}

fn pad_number_bytes(raw: Vec<u8>, width: usize, zero_pad: bool, left_align: bool) -> Vec<u8> {
    if width <= raw.len() {
        return raw;
    }
    let pad = width - raw.len();
    let (sign, digits) = if raw.first() == Some(&b'-') {
        (&raw[..1], &raw[1..])
    } else {
        (&raw[..0], &raw[..])
    };
    let mut out = Vec::with_capacity(width);
    if left_align {
        out.extend_from_slice(&raw);
        out.resize(width, b' ');
    } else if zero_pad {
        out.extend_from_slice(sign);
        out.resize(out.len() + pad, b'0');
        out.extend_from_slice(digits);
    } else {
        out.resize(pad, b' ');
        out.extend_from_slice(&raw);
    }
    out
}

fn format_ascii_bytes(fmt: &str, args: &[FormatArg]) -> Vec<u8> {
    let bytes = fmt.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    let mut arg_idx = 0usize;
    while i < bytes.len() {
        if bytes[i] != b'%' {
            let ch = fmt[i..].chars().next();
            if let Some(ch) = ch {
                out.extend_from_slice(&bytes[i..i + ch.len_utf8()]);
                i += ch.len_utf8();
            } else {
                break;
            }
            continue;
        }
        i += 1;
        if i >= bytes.len() {
            out.push(b'%');
            break;
        }
        if bytes[i] == b'%' {
            out.push(b'%');
            i += 1;
            continue;
        }
        let spec_start = i;
        while i < bytes.len() && !matches!(bytes[i], b's' | b'd' | b'f' | b'u') {
            i += 1;
        }
        if i >= bytes.len() {
            out.extend_from_slice(&bytes[spec_start - 1..]);
            break;
        }
        let spec = std::str::from_utf8(&bytes[spec_start..i]).unwrap_or("");
        i += 1;
        if let Some(arg) = args.get(arg_idx) {
            out.extend_from_slice(&arg.bytes(spec));
            arg_idx += 1;
        }
    }
    out
}

impl AsciiManagerShim {
    pub fn set_color(&mut self, color: D3DCOLOR) {
        self.color = color;
        crate::ascii::with_ascii_manager(|am| am.SetColor(color));
    }
    pub fn AddString(&mut self, pos: &D3DXVECTOR3, text: &[u8]) {
        let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
        let text_str = crate::common::decode_shift_jis(&text[..end]);
        self.rendered
            .push(format!("@({:.0},{:.0}) {}", pos.x, pos.y, text_str));
        crate::ascii::with_ascii_manager(|am| am.add_bytes(pos, &text[..end]));
    }
    pub fn AddFormat(&mut self, pos: &D3DXVECTOR3, fmt: &str, args: &[FormatArg]) {
        let out = format_ascii_bytes(fmt, args);
        let rendered = crate::common::decode_shift_jis(&out);
        self.rendered
            .push(format!("@({:.0},{:.0}) {}", pos.x, pos.y, rendered));
        crate::ascii::with_ascii_manager(|am| am.add_bytes(pos, &out));
    }
    pub fn SetScale(&mut self, x: f32, y: f32) {
        self.scale_x = x;
        self.scale_y = y;
        crate::ascii::with_ascii_manager(|am| am.SetScale(x, y));
    }
    pub fn SetHighlight(&mut self, value: BOOL) {
        self.is_selected = value;
        crate::ascii::with_ascii_manager(|am| am.SetHighlight(value));
    }
}

/// Stateless handle forwarding screen text calls to the real `AsciiText`.
#[derive(Clone, Copy, Debug, Default)]
pub struct AsciiManagerHandle;

impl AsciiManagerHandle {
    pub fn SetColor(&self, color: D3DCOLOR) {
        crate::ascii::with_ascii_manager(|am| am.SetColor(color));
    }
    pub fn AddString(&self, pos: &D3DXVECTOR3, text: &[u8]) {
        let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
        crate::ascii::with_ascii_manager(|am| am.add_bytes(pos, &text[..end]));
    }
    pub fn AddFormat(&self, pos: &D3DXVECTOR3, fmt: &str, args: &[FormatArg]) {
        let out = format_ascii_bytes(fmt, args);
        crate::ascii::with_ascii_manager(|am| am.add_bytes(pos, &out));
    }
    pub fn SetScale(&self, x: f32, y: f32) {
        crate::ascii::with_ascii_manager(|am| am.SetScale(x, y));
    }
    pub fn SetHighlight(&self, value: BOOL) {
        crate::ascii::with_ascii_manager(|am| am.SetHighlight(value));
    }
}

// ---------------------------------------------------------------------------
// Controller / timer shims.
// ---------------------------------------------------------------------------

thread_local! {
    static CONTROLLER_STATE: Cell<[u8; 32]> = const { Cell::new([0; 32]) };
    /// The static key-config joystick latch (initialised to DOWN).
    static LAST_JOYSTICK_INPUT: Cell<ControllerButton> =
        const { Cell::new(button::TH_BUTTON_DOWN as ControllerButton) };
}

/// Returns live 32-button joystick state (`0x80` bit set when pressed), or the
/// test override when set via [`set_controller_state`].
pub fn controller_get_state() -> [u8; 32] {
    let override_state = CONTROLLER_STATE.with(Cell::get);
    if override_state.iter().any(|&b| b != 0) {
        return override_state;
    }
    crate::system::shims::controller_get_state()
}

/// Test hook for `Controller::GetControllerState`.
pub fn set_controller_state(state: [u8; 32]) {
    CONTROLLER_STATE.with(|c| c.set(state));
}

/// Reads the canonical `g_ControllerMapping` in `crate::system::shims`.
#[must_use]
pub fn controller_mapping() -> ControllerMapping {
    crate::system::shims::controller_mapping()
}

/// Mutates the canonical `g_ControllerMapping` in `crate::system::shims`.
pub fn with_controller_mapping<R>(f: impl FnOnce(&mut ControllerMapping) -> R) -> R {
    let mut mapping = crate::system::shims::controller_mapping();
    let res = f(&mut mapping);
    crate::system::shims::set_controller_mapping(mapping);
    res
}

/// Sets the canonical `g_ControllerMapping` in `crate::system::shims`.
pub fn set_controller_mapping(mapping: ControllerMapping) {
    crate::system::shims::set_controller_mapping(mapping);
}

/// Static key-config joystick latch (initialised to DOWN like the original).
#[must_use]
pub fn last_joystick_input() -> ControllerButton {
    LAST_JOYSTICK_INPUT.with(Cell::get)
}

/// Sets the static key-config joystick latch.
pub fn set_last_joystick_input(button: ControllerButton) {
    LAST_JOYSTICK_INPUT.with(|c| c.set(button));
}

/// Shared `timeGetTime` clock from [`crate::system::shims`] so menu timing,
/// tests and supervisor frame pacing observe the same monotonic source.
pub fn time_get_time() -> u32 {
    crate::system::shims::time_get_time()
}

/// `timeBeginPeriod` (no-op on Linux; kept for call parity).
pub fn time_begin_period(period: u32) {
    crate::system::shims::time_begin_period(period);
}
/// `timeEndPeriod` (no-op on Linux; kept for call parity).
pub fn time_end_period(period: u32) {
    crate::system::shims::time_end_period(period);
}

// ---------------------------------------------------------------------------
// Replay-file helpers.
// ---------------------------------------------------------------------------

thread_local! {
    static REPLAY_STAGE_CACHE: std::cell::RefCell<Vec<ReplayStageData>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

fn parse_replay_stage_header(bytes: &[u8], off: usize) -> Option<ReplayStageData> {
    let b = bytes.get(off..off + ReplayStageData::HEADER_SIZE)?;
    Some(ReplayStageData {
        score: i32::from_le_bytes([b[0], b[1], b[2], b[3]]),
        random_seed: i16::from_le_bytes([b[4], b[5]]),
        point_items_collected: i16::from_le_bytes([b[6], b[7]]),
        power: b[8],
        lives_remaining: b[9] as i8,
        bombs_remaining: b[10] as i8,
        rank: b[11],
        full_power_score_idx: b[12] as i8,
        alignment_padding: [b[13], b[14], b[15]],
        replay_inputs: [],
    })
}

/// Looks up a parsed [`ReplayStageData`] header by the handle stored in
/// `ReplayData::stage_replay_data`.
#[must_use]
pub fn get_replay_stage(handle: *const ReplayStageData) -> Option<ReplayStageData> {
    let idx = (handle as usize).checked_sub(1)?;
    REPLAY_STAGE_CACHE.with(|cache| cache.borrow().get(idx).copied())
}

/// Releases all cached replay-stage headers from previously opened menus/
/// result screens so repeated menu visits do not grow the cache forever.
pub fn clear_replay_stage_cache() {
    REPLAY_STAGE_CACHE.with(|cache| cache.borrow_mut().clear());
}

/// TODO(port): replace with the real file object returned by `FileSystem::OpenPath`.
///
/// Validation de-obfuscates the bytes in place.
pub struct ReplayFileBuffer {
    bytes: Vec<u8>,
    pub len: usize,
    pub path: String,
}

impl ReplayFileBuffer {
    /// `FileSystem::OpenPath(path, EXTERNAL_FILE)` plus `g_ReadFileSize`.
    #[must_use]
    pub fn open(path: &str) -> Option<Self> {
        let bytes = file_system::open_path(path, TRUE)?;
        let len = bytes.len();
        set_read_file_size(len as i32);
        Some(Self {
            bytes,
            len,
            path: path.to_string(),
        })
    }

    /// The (possibly de-obfuscated) file bytes.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Copies the validated header into a `ReplayData` and resolves its seven
    /// stage-data handles against `REPLAY_STAGE_CACHE`.
    #[must_use]
    pub fn to_replay_data(&self) -> Option<ReplayData> {
        let header = ReplayFileHeader::from_bytes(self.bytes())?;
        let mut data = ReplayData {
            magic: header.magic.map(|b| b as c_char),
            version: header.version,
            shottype_id: header.shottype_id,
            difficulty: header.difficulty,
            checksum: header.checksum,
            rng_value_1: header.rng_value_1,
            rng_value_2: header.rng_value_2,
            key: header.key as i8,
            rng_value_3: header.rng_value_3 as i8,
            date: header.date.map(|b| b as c_char),
            name: header.name.map(|b| b as c_char),
            score: header.score,
            slowdown_rate_2: header.slowdown_rate_2,
            slowdown_rate: header.slowdown_rate,
            slowdown_rate_3: header.slowdown_rate_3,
            ..Default::default()
        };
        for (slot, offset) in header.stage_replay_data.iter().enumerate() {
            data.stage_replay_data[slot] = if *offset == 0 {
                ptr::null_mut()
            } else if let Some(stage) = parse_replay_stage_header(self.bytes(), *offset as usize) {
                let handle = REPLAY_STAGE_CACHE.with(|cache| {
                    let mut list = cache.borrow_mut();
                    list.push(stage);
                    list.len()
                });
                handle as *mut ReplayStageData
            } else {
                ptr::null_mut()
            };
        }
        Some(data)
    }

    /// Validates the buffer with the ported replay checker.
    #[must_use]
    pub fn validate(&mut self) -> ZunResult {
        let len = (read_file_size().max(0) as usize).min(self.len);
        ValidateReplay(&mut self.bytes[..len])
    }
}

/// TODO(port): real `_mkdir("./replay")` / `FindFirstFile("th6_ud????.rpy")`.
#[must_use]
pub fn find_user_replay_paths() -> Vec<String> {
    let _ = std::fs::create_dir_all("./replay");
    let mut paths = Vec::new();
    if let Ok(entries) = std::fs::read_dir("./replay") {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if is_user_replay_name(&name) {
                paths.push(format!("./replay/{name}"));
            }
        }
    }
    // `FindFirstFile` on Windows/NTFS returns directory entries in filename
    // order; Linux `read_dir` order is filesystem-dependent, so sort to keep
    // user replay slots deterministic and matching the original.
    paths.sort();
    paths
}

/// `th6_ud????.rpy` pattern check (the four `?` are any characters).
#[must_use]
pub fn is_user_replay_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    bytes.len() == 14 && &bytes[..6] == b"th6_ud" && &bytes[10..] == b".rpy"
}

/// TODO(port): real `FileSystem::OpenPath`.
pub fn file_bytes(path: &str) -> Option<Vec<u8>> {
    file_system::open_path(path, TRUE)
}

/// TODO(port): real `FileSystem::WriteDataToFile`.
pub fn write_file(path: &str, data: &[u8]) {
    let _ = file_system::write_data_to_file(path, data);
}

fn be_u32(bytes: &[u8], at: usize) -> Option<u32> {
    let b = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

fn be_i32(bytes: &[u8], at: usize) -> Option<i32> {
    be_u32(bytes, at).map(|v| v as i32)
}

fn be_i64(bytes: &[u8], at: usize) -> Option<i64> {
    let b = bytes.get(at..at.checked_add(8)?)?;
    Some(i64::from_be_bytes([
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
    ]))
}

#[derive(Clone, Copy)]
struct TzifCounts {
    timecnt: usize,
    typecnt: usize,
    charcnt: usize,
    leapcnt: usize,
    isstdcnt: usize,
    isutcnt: usize,
}

fn tzif_counts(bytes: &[u8], header: usize) -> Option<TzifCounts> {
    if bytes.get(header..header.checked_add(4)?)? != b"TZif" {
        return None;
    }
    // Header layout: magic[4], version[1], reserved[15], then six u32
    // counts (isutcnt, isstdcnt, leapcnt, timecnt, typecnt, charcnt).
    let field = |slot: usize| be_u32(bytes, header + 20 + slot * 4);
    Some(TzifCounts {
        isutcnt: usize::try_from(field(0)?).ok()?,
        isstdcnt: usize::try_from(field(1)?).ok()?,
        leapcnt: usize::try_from(field(2)?).ok()?,
        timecnt: usize::try_from(field(3)?).ok()?,
        typecnt: usize::try_from(field(4)?).ok()?,
        charcnt: usize::try_from(field(5)?).ok()?,
    })
}

fn tzif_block_len(counts: TzifCounts, time_size: usize, leap_size: usize) -> Option<usize> {
    counts
        .timecnt
        .checked_mul(time_size.checked_add(1)?)?
        .checked_add(counts.typecnt.checked_mul(6)?)?
        .checked_add(counts.charcnt)?
        .checked_add(counts.leapcnt.checked_mul(leap_size)?)?
        .checked_add(counts.isstdcnt)?
        .checked_add(counts.isutcnt)
}

/// Parses a TZif v1/v2/v3 file and returns the UTC offset (seconds east) in
/// effect at `unix_secs`.
fn tzif_utc_offset(bytes: &[u8], unix_secs: i64) -> Option<i32> {
    let version = *bytes.get(4)?;
    let first = tzif_counts(bytes, 0)?;
    let (counts, block_data, time_size) = if matches!(version, b'2' | b'3' | b'4') {
        let first_len = tzif_block_len(first, 4, 8)?;
        let second_header = 44usize.checked_add(first_len)?;
        let second = tzif_counts(bytes, second_header)?;
        (second, second_header.checked_add(44)?, 8usize)
    } else {
        (first, 44usize, 4usize)
    };
    if counts.typecnt == 0 {
        return None;
    }
    let transitions = block_data;
    let indices = transitions.checked_add(counts.timecnt.checked_mul(time_size)?)?;
    let types = indices.checked_add(counts.timecnt)?;
    let types_end = types.checked_add(counts.typecnt.checked_mul(6)?)?;
    if types_end > bytes.len() {
        return None;
    }
    let mut type_index = 0usize;
    if counts.timecnt != 0 {
        let mut found = None;
        for i in 0..counts.timecnt {
            let at = transitions.checked_add(i.checked_mul(time_size)?)?;
            let timestamp = if time_size == 8 {
                be_i64(bytes, at)?
            } else {
                i64::from(be_i32(bytes, at)?)
            };
            if timestamp <= unix_secs {
                found = Some(i);
            } else {
                break;
            }
        }
        if let Some(i) = found {
            type_index = usize::from(*bytes.get(indices.checked_add(i)?)?);
        }
    }
    if type_index >= counts.typecnt {
        type_index = 0;
    }
    let offset = be_i32(bytes, types.checked_add(type_index.checked_mul(6)?)?)?;
    // Reject corrupt offsets outside +/- 24 hours.
    (offset.abs() <= 24 * 60 * 60).then_some(offset)
}

fn local_utc_offset(unix_secs: i64) -> i32 {
    if let Ok(tz) = std::env::var("TZ") {
        let tz = tz.strip_prefix(':').unwrap_or(&tz);
        if matches!(tz, "UTC" | "GMT" | "UTC0" | "GMT0") {
            return 0;
        }
        let path = if tz.starts_with('/') {
            Some(tz.to_owned())
        } else if !tz.is_empty() {
            Some(format!("/usr/share/zoneinfo/{tz}"))
        } else {
            None
        };
        if let Some(path) = path
            && let Ok(bytes) = std::fs::read(path)
            && let Some(offset) = tzif_utc_offset(&bytes, unix_secs)
        {
            return offset;
        }
        return 0;
    }
    std::fs::read("/etc/localtime")
        .ok()
        .and_then(|bytes| tzif_utc_offset(&bytes, unix_secs))
        .unwrap_or(0)
}

fn format_date_secs(secs: i64) -> [c_char; 9] {
    let days = secs.div_euclid(86_400);
    // Howard Hinnant's civil_from_days algorithm.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    if month <= 2 {
        year += 1;
    }
    let text = format!("{month:02}/{day:02}/{:02}", year.rem_euclid(100));
    let mut out = [0 as c_char; 9];
    for (slot, byte) in out.iter_mut().zip(text.as_bytes()) {
        *slot = *byte as c_char;
    }
    out
}

/// `_strdate`: formats the current local date as `MM/DD/YY`.
#[must_use]
pub fn format_date() -> [c_char; 9] {
    let unix_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    format_date_secs(unix_secs + i64::from(local_utc_offset(unix_secs)))
}

// ---------------------------------------------------------------------------
// Singleton accessors.
// ---------------------------------------------------------------------------

/// TODO(port): real `g_AnmManager`.
pub fn anm_manager() -> AnmManagerShim {
    AnmManagerShim::default()
}
/// TODO(port): real `g_SoundPlayer`.
pub fn sound_player() -> SoundPlayerShim {
    SoundPlayerShim::default()
}
/// Applies `f` to the real `g_Supervisor` from `crate::system::supervisor`.
pub fn with_supervisor<R>(f: impl FnOnce(&mut crate::system::supervisor::Supervisor) -> R) -> R {
    crate::system::supervisor::with_supervisor(f)
}
/// Applies `f` to the real `g_GameManager` from `crate::gamemanager`.
pub fn with_game_manager<R>(
    f: impl FnOnce(&mut crate::gamemanager::GameManager) -> R,
) -> R {
    crate::gamemanager::with_game_manager(f)
}
/// TODO(port): real `g_AsciiManager`.
pub fn ascii_manager() -> AsciiManagerHandle {
    AsciiManagerHandle
}

// ---------------------------------------------------------------------------
// i18n strings used by the score keyboard (original Japanese build values).
// ---------------------------------------------------------------------------

/// `TH_JP_KEYBOARD` from `i18n.tpl`; byte 0xA5 is Shift-JIS `･`, preserved so
/// the keyboard's 96 slots keep their original indices.
pub const TH_KEYBOARD: &[u8; 96] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZ.,:;\xA5@abcdefghijklmnopqrstuvwxyz+-/*=%0123456789(){}[]<>#!?'\"$      --";
/// `TH_UNKNOWN_SPELLCARD` from `i18n.tpl`: `"？？？？？"` in CP932/Shift-JIS
/// (the original Japanese v1.02h release).
pub const TH_UNKNOWN_SPELLCARD: &[u8] = &[
    0x81, 0x48, 0x81, 0x48, 0x81, 0x48, 0x81, 0x48, 0x81, 0x48,
];
/// `g_CharacterList` from `ResultScreen.cpp`, encoded in Shift-JIS like the
/// original Japanese string literals.
pub const CHARACTER_NAMES: [&[u8]; 6] = [
    // 博麗 霊夢 (霊)
    &[0x94, 0x8e, 0x97, 0xed, 0x20, 0x97, 0xec, 0x96, 0xb2, 0x20, 0x28, 0x97, 0xec, 0x29],
    // 博麗 霊夢 (夢)
    &[0x94, 0x8e, 0x97, 0xed, 0x20, 0x97, 0xec, 0x96, 0xb2, 0x20, 0x28, 0x96, 0xb2, 0x29],
    // 霧雨 魔理沙 (魔)
    &[0x96, 0xb6, 0x89, 0x4a, 0x20, 0x96, 0x82, 0x97, 0x9d, 0x8d, 0xb9, 0x20, 0x28, 0x96, 0x82, 0x29],
    // 霧雨 魔理沙 (恋)
    &[0x96, 0xb6, 0x89, 0x4a, 0x20, 0x96, 0x82, 0x97, 0x9d, 0x8d, 0xb9, 0x20, 0x28, 0x97, 0xf6, 0x29],
    // 冴月 麟 (花)
    &[0x8d, 0xe1, 0x8c, 0x8e, 0x20, 0x97, 0xd9, 0x20, 0x28, 0x89, 0xd4, 0x29],
    // 冴月 麟 (風)
    &[0x8d, 0xe1, 0x8c, 0x8e, 0x20, 0x97, 0xd9, 0x20, 0x28, 0x95, 0x97, 0x29],
];
/// TODO(port): from `AnmIdx.hpp`.
pub const ANM_SCRIPT_TEXT_RESULTSCREEN_CHARACTER_NAME: i32 = 0x708;

/// The default font size used by result-screen text VMs.
pub const RESULT_FONT_SIZE: u8 = DEFAULT_ANM_FONT_SIZE as u8;
/// Anchor used by result-screen text VMs.
pub const RESULT_TEXT_ANCHOR: AnmVmAnchor = AnmVmAnchor::AnmVmAnchorTopLeft;

/// TODO(port): from `Ending.cpp` / `MainMenu.cpp`; defined here so the shims
/// module does not need to import the screen modules for these two constants.
pub const RESULT_KEYBOARD_COLUMNS: usize = 16;
/// TODO(port): from `ResultScreen.hpp`.
pub const RESULT_KEYBOARD_ROWS: usize = 6;
/// TODO(port): from `ResultScreen.hpp`.
pub const RESULT_KEYBOARD_CHARACTERS: usize = RESULT_KEYBOARD_COLUMNS * RESULT_KEYBOARD_ROWS;
/// TODO(port): from `ResultScreen.hpp`.
pub const RESULT_KEYBOARD_SPACE: usize = 94;
/// TODO(port): from `ResultScreen.hpp`.
pub const RESULT_KEYBOARD_END: usize = 95;
/// TODO(port): from `ResultScreen.hpp`.
pub const RESULT_KEYBOARD: &[u8; 96] = TH_KEYBOARD;

#[cfg(test)]
mod tests {
    use std::mem::offset_of;

    use super::*;

    #[test]
    fn constants_match_the_original_build() {
        assert_eq!(REPLAY_VERSION, 0x0102);
        assert_eq!(TH6K_VERSION, 16);
        assert_eq!(CATK_COUNT, 64);
        assert_eq!(HSCR_NUM_DIFFICULTIES, 5);
        assert_eq!(HSCR_NUM_SCORES_SLOTS, 10);
        assert_eq!(TOTAL_REPLAY_COUNT, 60);
        assert_eq!(TH_KEYBOARD.len(), RESULT_KEYBOARD_CHARACTERS);
        assert_eq!(TH_KEYBOARD[30], 0xA5);
        assert_eq!(
            crate::common::decode_shift_jis(&TH_KEYBOARD[30..31]),
            "･"
        );
        // The last two keyboard slots show SP/END sprites, so the raw '--'
        // bytes are replaced by the draw code rather than read as characters.
        assert_eq!(TH_KEYBOARD[RESULT_KEYBOARD_SPACE], b'-');
        assert_eq!(TH_KEYBOARD[RESULT_KEYBOARD_END], b'-');
    }

    #[test]
    fn japanese_result_strings_match_i18n_tpl() {
        assert_eq!(
            crate::common::decode_shift_jis(TH_UNKNOWN_SPELLCARD),
            "？？？？？"
        );
        assert_eq!(
            crate::common::decode_shift_jis(CHARACTER_NAMES[0]),
            "博麗 霊夢 (霊)"
        );
        assert_eq!(
            crate::common::decode_shift_jis(CHARACTER_NAMES[3]),
            "霧雨 魔理沙 (恋)"
        );
        assert_eq!(
            crate::common::decode_shift_jis(CHARACTER_NAMES[5]),
            "冴月 麟 (風)"
        );
    }

    #[test]
    fn user_replay_name_pattern() {
        assert!(is_user_replay_name("th6_ud0000.rpy"));
        assert!(is_user_replay_name("th6_udabcd.rpy"));
        assert!(!is_user_replay_name("th6_000.rpy"));
        assert!(!is_user_replay_name("th6_ud00000.rpy"));
        assert!(!is_user_replay_name("TH6_UD0000.rpy"));
    }

    #[test]
    fn format_date_shape() {
        let date = format_date();
        assert_eq!(date[2], b'/' as c_char);
        assert_eq!(date[5], b'/' as c_char);
        assert_eq!(date[8], 0);
    }

    #[test]
    fn format_date_secs_handles_epoch_and_leap_day() {
        let epoch = format_date_secs(0);
        let text: String = epoch[..8].iter().map(|&c| c as u8 as char).collect();
        assert_eq!(text, "01/01/70");
        let leap = format_date_secs(951_782_400); // 2000-02-29 UTC
        let text: String = leap[..8].iter().map(|&c| c as u8 as char).collect();
        assert_eq!(text, "02/29/00");
    }

    #[test]
    fn tzif_utc_offset_reads_v1_ttinfo() {
        let mut bytes = vec![0u8; 44];
        bytes[0..4].copy_from_slice(b"TZif");
        bytes[20..24].copy_from_slice(&0u32.to_be_bytes()); // isutcnt
        bytes[24..28].copy_from_slice(&0u32.to_be_bytes()); // isstdcnt
        bytes[28..32].copy_from_slice(&0u32.to_be_bytes()); // leapcnt
        bytes[32..36].copy_from_slice(&0u32.to_be_bytes()); // timecnt
        bytes[36..40].copy_from_slice(&1u32.to_be_bytes()); // typecnt
        bytes[40..44].copy_from_slice(&1u32.to_be_bytes()); // charcnt
        bytes.extend_from_slice(&(-10_800i32).to_be_bytes());
        bytes.push(0); // isdst
        bytes.push(0); // abbrind
        bytes.push(b'X');
        assert_eq!(tzif_utc_offset(&bytes, 0), Some(-10_800));
    }

    #[test]
    fn ascii_formatter_preserves_arguments() {
        let mut ascii = AsciiManagerShim::default();
        let pos = D3DXVECTOR3::new(1.0, 2.0, 3.0);
        ascii.AddFormat(
            &pos,
            "%2d %.2f%% %8s",
            &[
                FormatArg::Int(7),
                FormatArg::Float(1.234),
                FormatArg::Str(b"AB".to_vec()),
            ],
        );
        assert!(ascii.rendered[0].ends_with(" 7 1.23%       AB"));

        ascii.AddFormat(
            &pos,
            "%05d|%-5d|%.4d",
            &[
                FormatArg::Int(-7),
                FormatArg::Int(7),
                FormatArg::Int(-7),
            ],
        );
        assert!(ascii.rendered[1].ends_with("-0007|7    |-0007"));
    }

    #[test]
    fn ascii_formatter_string_width_counts_shift_jis_bytes() {
        let mut ascii = AsciiManagerShim::default();
        let pos = D3DXVECTOR3::new(1.0, 2.0, 3.0);
        ascii.AddFormat(
            &pos,
            "%8s",
            &[FormatArg::Str(vec![0x8d, 0x67, 0x96, 0x82, 0x8b, 0xbd])],
        );
        // 紅魔郷 is 6 Shift-JIS bytes, so `%8s` pads with two spaces.
        assert!(ascii.rendered[0].ends_with("  紅魔郷"));
        let raw = crate::ascii::with_ascii_manager(|am| am.strings[0].text[..8].to_vec());
        assert_eq!(
            raw,
            vec![
                b' ' as c_char,
                b' ' as c_char,
                0x8d_u8 as c_char,
                0x67,
                0x96_u8 as c_char,
                0x82_u8 as c_char,
                0x8b_u8 as c_char,
                0xbd_u8 as c_char,
            ]
        );
    }

    #[test]
    fn real_manager_field_order() {
        use crate::gamemanager::GameManager;
        use crate::system::supervisor::Supervisor;
        assert!(offset_of!(GameManager, catk) < offset_of!(GameManager, clrd));
        assert!(offset_of!(GameManager, clrd) < offset_of!(GameManager, pscr));
        assert!(offset_of!(Supervisor, cfg) < offset_of!(Supervisor, cur_state));
    }

    #[test]
    fn extra_unlock_logic() {
        let mut gm = crate::gamemanager::GameManager::new();
        assert!(!gm.IsExtraUnlocked(0, 0));
        for slot in gm.clrd[0].stages_cleared_without_continues.iter_mut() {
            *slot = ALL_CLEARED as u8;
        }
        assert!(gm.IsExtraUnlocked(0, 0));
        assert!(!gm.IsExtraUnlocked(1, 0));
    }

    #[test]
    fn replay_path_copy() {
        let mut gm = crate::gamemanager::GameManager::new();
        gm.set_replay_path("./replay/th6_01.rpy");
        assert_eq!(gm.replay_path[0], b'.' as c_char);
        assert_eq!(gm.replay_path[19], 0);
    }
}

}

pub use crate::ending::*;
pub use crate::mainmenu::*;
pub use crate::resultscreen::*;
pub use shims::*;

}

pub mod ui {
//! Compatibility facade for the old `ui` module grouping.
//!
//! Cirno's `/src` layout puts `Gui` in `gui.cpp` and `AsciiText` in
//! `ascii.cpp`; those implementations now live in [`crate::gui`] and
//! [`crate::ascii`]. The winsys/DirectInput helper shims stay here.

pub mod shims {
//! Placeholders for the game-wide objects the UI modules talk to.
//!
//! Only `src/unsorted.rs` may be edited by this port, so `SpriteEngine`, `Sprite`,
//! `DatArchive`, `GameManager`, `Supervisor`, `SoundPlayer` and `Stage` are
//! represented here by small, documented stand-ins. Every DirectX call is a
//! no-op on [`D3dDeviceShim`]; the surrounding game logic is kept faithful.
//!
//! TODO(port): replace each shim with the real module when that module is
//! ported, then delete the duplicate definitions in this file.

#![allow(non_snake_case)]

use crate::common::{BOOL, D3DCOLOR, D3DVIEWPORT8, FALSE, TRUE};
use crate::core::{built_since, color_rgb, Float2, ZunResult, BUILD_ORDER_102G};
use crate::game::AnmVm;

// ---------------------------------------------------------------------------
// Layout/constants from Supervisor.hpp, GameManager.hpp and SpriteEngine.hpp
// ---------------------------------------------------------------------------

pub const GAME_WINDOW_WIDTH: i32 = 640;
pub const GAME_WINDOW_HEIGHT: i32 = 480;
pub const GAME_REGION_POS_X: f32 = 32.0;
pub const GAME_REGION_POS_Y: f32 = 16.0;
pub const GAME_REGION_WIDTH: f32 = 384.0;
pub const GAME_REGION_HEIGHT: f32 = 448.0;
pub const GAME_REGION_POS_RIGHT: f32 = GAME_REGION_POS_X + GAME_REGION_WIDTH;

pub const POWER_PER_LEVEL: i32 = 16;
pub const MAX_POWER: i32 = POWER_PER_LEVEL * 8;
pub const MAX_CONTINUE_CREDITS: i32 = 3;
pub const SCRIPT_RUNNING: i32 = 0;
pub const SCRIPT_STOPPED: i32 = 1;
pub const POWER_UP_DIGIT_HACK: u8 = 10;

/// `TH_SONG_NAME` from the original Japanese build of `i18n.tpl`.
pub const TH_SONG_NAME: &str = "♪%s";

/// `TH_JP_ERR_GUI_MSG_FILE_CORRUPTED` from `i18n.tpl`.
pub const TH_ERR_GUI_MSG_FILE_CORRUPTED: &str =
    "error : メッセージファイル %s が読み込めませんでした\n";

/// `alignof(Gui)/alignof(AsciiText)` on the original build.
pub const UI_ALIGNMENT: usize = 4;

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Difficulty {
    Easy = 0,
    Normal = 1,
    Hard = 2,
    Lunatic = 3,
    Extra = 4,
}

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

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Character {
    Reimu = 0,
    Marisa = 1,
}

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundIdx {
    NoSound = -1,
    SoundShoot = 0,
    SoundShoot2 = 1,
    SoundEnemyDie = 2,
    SoundEnemyDie2 = 3,
    SoundPichun = 4,
    SoundCharge = 5,
    SoundCharge2 = 6,
    SoundBullet = 7,
    SoundBullet2 = 8,
    SoundBullet3 = 9,
    SoundMenuSelect = 10,
    SoundMenuCancel = 11,
    SoundMoveCursor = 12,
    SoundFantasySealStart = 13,
    SoundSpellcard = 14,
    SoundFantasySealAttack = 15,
    SoundLaser = 16,
    SoundLaser2 = 17,
    SoundBossDie = 18,
    SoundMasterSpark = 19,
    SoundEnemyHit = 20,
    SoundItemCollect = 21,
    SoundBullet4 = 22,
    SoundBullet5 = 23,
    SoundBullet6 = 24,
    SoundSparkle = 25,
    SoundSparkle2 = 26,
    SoundSparkle3 = 27,
    SoundExtend = 28,
    SoundTimerWarning = 29,
    SoundGraze = 30,
    SoundPowerup = 31,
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

// ---------------------------------------------------------------------------
// DirectX shim. The constants are the real D3D8 values; all methods are no-ops
// because this translation does not render anything.
// ---------------------------------------------------------------------------

pub const D3DRS_ZWRITEENABLE: u32 = 14;
pub const D3DRS_ZFUNC: u32 = 23;
pub const D3DCMP_LESSEQUAL: u32 = 4;
pub const D3DCMP_ALWAYS: u32 = 8;
pub const D3DTSS_COLOROP: u32 = 1;
pub const D3DTSS_COLORARG1: u32 = 2;
pub const D3DTSS_ALPHAOP: u32 = 4;
pub const D3DTSS_ALPHAARG1: u32 = 5;
pub const D3DTOP_SELECTARG1: u32 = 2;
pub const D3DTOP_MODULATE: u32 = 4;
pub const D3DTA_TEXTURE: u32 = 0x02;
pub const D3DTA_DIFFUSE: u32 = 0;
pub const D3DFVF_XYZRHW: u32 = 0x0004;
pub const D3DFVF_DIFFUSE: u32 = 0x0040;
pub const D3DPT_TRIANGLESTRIP: u32 = 5;

/// Stand-in for `IDirect3DDevice8` forwarding to `crate::platform`.
#[derive(Clone, Copy, Debug, Default)]
pub struct D3dDeviceShim;

impl D3dDeviceShim {
    #[allow(clippy::too_many_arguments)]
    pub fn set_render_state(&mut self, state: u32, value: u32) {
        #[cfg(feature = "platform")]
        match state {
            D3DRS_ZFUNC => crate::platform::set_z_test(value != D3DCMP_ALWAYS),
            D3DRS_ZWRITEENABLE => crate::platform::set_z_write(value != 0),
            _ => {}
        }
        #[cfg(not(feature = "platform"))]
        let _ = (state, value);
    }
    pub fn set_viewport(&mut self, viewport: &D3DVIEWPORT8) {
        #[cfg(feature = "platform")]
        crate::platform::set_viewport(
            viewport.x,
            viewport.y,
            viewport.width,
            viewport.height,
            viewport.minZ,
            viewport.maxZ,
        );
        #[cfg(not(feature = "platform"))]
        let _ = viewport;
    }
    pub fn set_texture_stage_state(&mut self, _stage: u32, _state: u32, _value: u32) {}
    pub fn set_vertex_shader(&mut self, _fvf: u32) {}
    pub fn draw_primitive_up(
        &mut self,
        primitive_type: u32,
        count: u32,
        vertices: &[VertexDiffuseXyzrwh],
    ) {
        let quad: Vec<_> = vertices
            .iter()
            .map(|v| (v.position.x, v.position.y, v.position.z, v.diffuse))
            .collect();
        crate::system::shims::queue_d3d_primitive_up(primitive_type, count, &quad);
    }
}

// ---------------------------------------------------------------------------
// C varargs stand-in. GUI code uses `%d`, `%5d`, `%8d`, `%.2d`, `%.9d` and
// `%s`; this tiny formatter covers exactly those forms.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub enum FormatArg<'a> {
    Int(i64),
    Str(&'a str),
}

impl<'a> From<i32> for FormatArg<'a> {
    fn from(value: i32) -> Self {
        Self::Int(i64::from(value))
    }
}
impl<'a> From<u32> for FormatArg<'a> {
    fn from(value: u32) -> Self {
        // C varargs has no type information: `%d` reads the 32-bit slot as
        // a signed int, so keep the same two's-complement interpretation.
        Self::Int(i64::from(value as i32))
    }
}
impl<'a> From<&'a str> for FormatArg<'a> {
    fn from(value: &'a str) -> Self {
        Self::Str(value)
    }
}

/// Emulates the subset of `vsprintf` used by th06's UI code.
#[must_use]
pub fn format_text(fmt: &str, args: &[FormatArg<'_>]) -> String {
    let bytes = fmt.as_bytes();
    let mut out = String::new();
    let mut i = 0usize;
    let mut arg_index = 0usize;
    while i < bytes.len() {
        if bytes[i] != b'%' {
            let ch = fmt[i..].chars().next();
            if let Some(ch) = ch {
                out.push(ch);
                i += ch.len_utf8();
            } else {
                break;
            }
            continue;
        }
        let spec_start = i;
        i += 1;
        if i >= bytes.len() {
            out.push('%');
            break;
        }
        if bytes[i] == b'%' {
            out.push('%');
            i += 1;
            continue;
        }
        let mut left_align = false;
        let mut zero_pad = false;
        while i < bytes.len() && matches!(bytes[i], b'-' | b'0') {
            if bytes[i] == b'-' {
                left_align = true;
            } else {
                zero_pad = true;
            }
            i += 1;
        }
        let width_start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        let width: usize = if i > width_start {
            fmt[width_start..i].parse().unwrap_or(0)
        } else {
            0
        };
        let mut precision: Option<usize> = None;
        if i < bytes.len() && bytes[i] == b'.' {
            i += 1;
            let precision_start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            precision = Some(if i > precision_start {
                fmt[precision_start..i].parse().unwrap_or(0)
            } else {
                0
            });
        }
        if i >= bytes.len() {
            out.push_str(&fmt[spec_start..]);
            break;
        }
        let spec = bytes[i] as char;
        i += 1;
        let Some(arg) = args.get(arg_index) else {
            out.push_str(&fmt[spec_start..i]);
            continue;
        };
        match (spec, *arg) {
            ('d' | 'i', FormatArg::Int(value)) => {
                let raw = value.to_string();
                let (sign, digits) = if let Some(rest) = raw.strip_prefix('-') {
                    ("-", rest)
                } else {
                    ("", raw.as_str())
                };
                let min_digits = precision.unwrap_or(0);
                let zeros = min_digits.saturating_sub(digits.len());
                let content_len = sign.len() + zeros + digits.len();
                if width > content_len {
                    let pad = width - content_len;
                    if left_align {
                        out.push_str(sign);
                        for _ in 0..zeros {
                            out.push('0');
                        }
                        out.push_str(digits);
                        for _ in 0..pad {
                            out.push(' ');
                        }
                    } else if zero_pad && precision.is_none() {
                        out.push_str(sign);
                        for _ in 0..pad {
                            out.push('0');
                        }
                        out.push_str(digits);
                    } else {
                        for _ in 0..pad {
                            out.push(' ');
                        }
                        out.push_str(sign);
                        for _ in 0..zeros {
                            out.push('0');
                        }
                        out.push_str(digits);
                    }
                } else {
                    out.push_str(sign);
                    for _ in 0..zeros {
                        out.push('0');
                    }
                    out.push_str(digits);
                }
            }
            ('s', FormatArg::Str(text)) => {
                let mut byte_len = 0usize;
                let text = if let Some(limit) = precision {
                    let mut end = text.len();
                    for (idx, ch) in text.char_indices() {
                        let mut buf = [0u8; 4];
                        let n = crate::common::shift_jis_byte_len(ch.encode_utf8(&mut buf));
                        if byte_len + n > limit {
                            end = idx;
                            break;
                        }
                        byte_len += n;
                    }
                    &text[..end]
                } else {
                    byte_len = crate::common::shift_jis_byte_len(text);
                    text
                };
                if width > byte_len {
                    let pad = width - byte_len;
                    if left_align {
                        out.push_str(text);
                        for _ in 0..pad {
                            out.push(' ');
                        }
                    } else {
                        for _ in 0..pad {
                            out.push(' ');
                        }
                        out.push_str(text);
                    }
                } else {
                    out.push_str(text);
                }
            }
            _ => {
                out.push_str(&fmt[spec_start..i]);
            }
        }
        arg_index += 1;
    }
    out
}

// ---------------------------------------------------------------------------
// Placeholder game objects.
// ---------------------------------------------------------------------------

/// TODO(port): replace with the real `Sprite` from `Sprite.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Sprite {
    /// TODO(port): real fields.
    pub unused: u8,
}

/// TODO(port): use `crate::archive::DatArchive`; this is only a name placeholder.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct DatArchive {
    /// TODO(port): real fields.
    pub unused: u8,
}

/// `VertexDiffuseXyzrwh` from `SpriteEngine.hpp` (0x14 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VertexDiffuseXyzrwh {
    pub position: crate::common::D3DXVECTOR3,
    pub position_w: f32,
    pub diffuse: D3DCOLOR,
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<VertexDiffuseXyzrwh>() == 0x14);

/// Stand-in for `g_AnmManager` (TODO(port): real implementation).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AnmManagerShim {
    /// Result returned by `RunAnm`; `SCRIPT_STOPPED` lets the UI's animations
    /// advance in tests. TODO(port): run the real ANM VM.
    pub run_anm_result: i32,
    pub last_script: i32,
    pub last_sprite: i32,
}

impl AnmManagerShim {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            run_anm_result: SCRIPT_STOPPED,
            last_script: crate::game::NO_SCRIPT,
            last_sprite: crate::game::NO_SPRITE,
        }
    }

    pub fn LoadAnm(&self, idx: i32, path: &str, offset: i32) -> ZunResult {
        crate::spriteengine::anm_manager(|m| m.LoadAnm(idx, path, offset))
    }

    pub fn ReleaseAnm(&self, idx: i32) {
        crate::spriteengine::anm_manager(|m| m.ReleaseAnm(idx));
    }

    pub fn SetScript(&self, vm: &mut AnmVm, script: i32) {
        crate::spriteengine::anm_manager(|m| m.SetScript(vm, script));
    }

    pub fn SetSprite(&self, vm: &mut AnmVm, sprite: i32) {
        let _ = crate::spriteengine::anm_manager(|m| m.SetSprite(vm, sprite));
    }

    pub fn set_new_sprite(&self, vm: &mut AnmVm, sprite: i32) {
        crate::spriteengine::anm_manager(|m| m.set_new_sprite(vm, sprite));
    }

    #[must_use]
    pub fn get_sprite(&self, sprite: i32) -> usize {
        crate::spriteengine::anm_manager(|m| m.get_sprite(sprite))
    }

    pub fn RunAnm(&self, vm: &mut AnmVm) -> i32 {
        crate::spriteengine::anm_manager(|m| m.RunAnm(vm))
    }

    pub fn Draw2D(&self, vm: &AnmVm) -> ZunResult {
        crate::spriteengine::anm_manager(|m| m.Draw2D(vm))
    }
    pub fn Draw2DRotated(&self, vm: &AnmVm) -> ZunResult {
        crate::spriteengine::anm_manager(|m| m.Draw2DRotated(vm))
    }
    pub fn Draw3D(&self, vm: &AnmVm) -> ZunResult {
        crate::spriteengine::anm_manager(|m| m.Draw3D(vm))
    }

    pub fn draw_text_to_texture_left(
        &self,
        vm: &mut AnmVm,
        text_color: D3DCOLOR,
        shadow_color: D3DCOLOR,
        fmt: &str,
        args: &[FormatArg<'_>],
    ) {
        let text = format_text(fmt, args);
        crate::spriteengine::anm_manager(|m| m.draw_text_to_texture_left(vm, text_color, shadow_color, &text));
    }
    pub fn draw_text_to_texture_center(
        &self,
        vm: &mut AnmVm,
        text_color: D3DCOLOR,
        shadow_color: D3DCOLOR,
        fmt: &str,
        args: &[FormatArg<'_>],
    ) {
        let text = format_text(fmt, args);
        crate::spriteengine::anm_manager(|m| {
            m.draw_text_to_texture_center(vm, text_color, shadow_color, &text)
        });
    }
    pub fn draw_text_to_texture_right(
        &self,
        vm: &mut AnmVm,
        text_color: D3DCOLOR,
        shadow_color: D3DCOLOR,
        fmt: &str,
        args: &[FormatArg<'_>],
    ) {
        let text = format_text(fmt, args);
        crate::spriteengine::anm_manager(|m| {
            m.draw_text_to_texture_right(vm, text_color, shadow_color, &text)
        });
    }

    pub fn SetPendingCopy(&self, file: i32, x: f32, y: f32, width: f32, height: f32) {
        crate::spriteengine::anm_manager(|m| {
            m.SetPendingCopy(file, x as i32, y as i32, width as i32, height as i32)
        });
    }

    pub fn ClearVertexFormat(&self) {
        crate::spriteengine::anm_manager(|m| m.ClearVertexFormat());
    }
    pub fn ClearColorOp(&self) {
        crate::spriteengine::anm_manager(|m| m.ClearColorOp());
    }
    pub fn ClearBlendMode(&self) {
        crate::spriteengine::anm_manager(|m| m.ClearBlendMode());
    }
    pub fn ClearZWrite(&self) {
        crate::spriteengine::anm_manager(|m| m.ClearZWrite());
    }
}

impl Default for AnmManagerShim {
    fn default() -> Self {
        Self::new()
    }
}

/// Subset of `GameManager` used by the UI (TODO(port): real struct).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct GameManagerShim {
    pub is_time_stopped: BOOL,
    pub current_stage: i32,
    pub current_power: u16,
    pub graze_in_stage: i32,
    pub point_items_collected_in_stage: u16,
    pub difficulty: i32,
    pub is_in_replay: BOOL,
    pub is_in_game_menu: BOOL,
    pub is_in_retry_menu: BOOL,
    pub is_in_practice_mode: BOOL,
    pub is_game_completed: BOOL,
    pub demo_mode: BOOL,
    pub score: u32,
    pub gui_score: u32,
    pub high_score: u32,
    pub next_score_increment: u32,
    pub lives_remaining: i8,
    pub bombs_remaining: i8,
    pub lives_earned: i8,
    pub continues_used: u8,
    pub character: u8,
    pub game_region_position: Float2,
    pub game_region_size: Float2,
}

impl GameManagerShim {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            is_time_stopped: FALSE,
            current_stage: StageNumber::DummyStage as i32,
            current_power: 0,
            graze_in_stage: 0,
            point_items_collected_in_stage: 0,
            difficulty: Difficulty::Easy as i32,
            is_in_replay: FALSE,
            is_in_game_menu: FALSE,
            is_in_retry_menu: FALSE,
            is_in_practice_mode: FALSE,
            is_game_completed: FALSE,
            demo_mode: FALSE,
            score: 0,
            gui_score: 0,
            high_score: 0,
            next_score_increment: 0,
            lives_remaining: 0,
            bombs_remaining: 0,
            lives_earned: 0,
            continues_used: 0,
            character: Character::Reimu as u8,
            game_region_position: Float2 {
                x: GAME_REGION_POS_X,
                y: GAME_REGION_POS_Y,
            },
            game_region_size: Float2 {
                x: GAME_REGION_WIDTH,
                y: GAME_REGION_HEIGHT,
            },
        }
    }

    #[must_use]
    pub fn get_lives(&self) -> i32 {
        i32::from(self.lives_remaining)
    }

    #[must_use]
    pub fn get_bombs(&self) -> i32 {
        i32::from(self.bombs_remaining)
    }

    pub fn AddScore(&mut self, points: i32) {
        self.score = self.score.wrapping_add(points as u32);
    }
}

impl Default for GameManagerShim {
    fn default() -> Self {
        Self::new()
    }
}

/// Subset of `Supervisor` used by the UI (TODO(port): real struct).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct SupervisorShim {
    pub d3d_device: D3dDeviceShim,
    pub viewport: D3DVIEWPORT8,
    pub cur_state: SupervisorState,
    pub is_not_loading_next_stage: BOOL,
    pub force_redraw_frames: i32,
    pub game_speed: f32,
    pub has_d3d_hardware_vertex_processing: BOOL,
    pub lockable_backbuffer: BOOL,
    pub is_minimum_graphics_mode: BOOL,
    pub disable_color_compositing: BOOL,
    pub disable_depth_test: BOOL,
    pub is_software_texturing: BOOL,
    pub life_count: u8,
    pub bomb_count: u8,
}

impl SupervisorShim {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            d3d_device: D3dDeviceShim,
            viewport: D3DVIEWPORT8 {
                x: 0,
                y: 0,
                width: GAME_WINDOW_WIDTH as u32,
                height: GAME_WINDOW_HEIGHT as u32,
                minZ: 0.0,
                maxZ: 1.0,
            },
            cur_state: SupervisorState::GameManager,
            is_not_loading_next_stage: TRUE,
            force_redraw_frames: 0,
            game_speed: 1.0,
            has_d3d_hardware_vertex_processing: TRUE,
            lockable_backbuffer: FALSE,
            is_minimum_graphics_mode: FALSE,
            disable_color_compositing: FALSE,
            disable_depth_test: FALSE,
            is_software_texturing: FALSE,
            life_count: 2,
            bomb_count: 3,
        }
    }

    #[must_use]
    pub const fn is_not_loading_next_stage(&self) -> bool {
        self.is_not_loading_next_stage != FALSE
    }

    #[must_use]
    pub fn play_midi_file(&mut self, music_idx: i32) -> bool {
        crate::system::supervisor::play_midi_file(music_idx) != FALSE
    }

    pub fn play_audio(&mut self, path: &str) {
        let _ = crate::system::supervisor::play_audio(path);
    }

    pub fn fade_out_music(&mut self, seconds: f32) {
        let _ = crate::system::supervisor::fade_out_music(seconds);
    }

    #[must_use]
    pub const fn is_color_compositing_disabled(&self) -> bool {
        self.disable_color_compositing != FALSE
    }
    #[must_use]
    pub const fn is_depth_test_disabled(&self) -> bool {
        self.disable_depth_test != FALSE
    }
    #[must_use]
    pub const fn is_minimum_graphics_mode(&self) -> bool {
        self.is_minimum_graphics_mode != FALSE
    }
    #[must_use]
    pub const fn is_software_texturing(&self) -> bool {
        self.is_software_texturing != FALSE
    }

    /// Both 1.02h and earlier builds force three redraw frames here.
    #[must_use]
    pub const fn should_force_redraw_frames(&self) -> bool {
        built_since(BUILD_ORDER_102G) && self.force_redraw_frames != 0
    }

    /// TODO(port): mirror the real backbuffer-clear heuristic.
    #[must_use]
    pub const fn should_force_backbuffer_clear(&self) -> bool {
        false
    }
}

impl Default for SupervisorShim {
    fn default() -> Self {
        Self::new()
    }
}

/// TODO(port): real `SoundPlayer` and `Stage`/`StdFile` structs.
#[derive(Clone, Copy, Debug, Default)]
pub struct SoundPlayerShim;

#[allow(non_snake_case)]
impl SoundPlayerShim {
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    pub fn QueueSound(&self, sound: i32, _unused: i32) {
        crate::sound::sound_player::with_sound_player(|sp| sp.QueueSound(sound, 0));
    }
}

#[derive(Clone, Copy, Debug)]
pub struct StdFileShim {
    pub stage_name: &'static str,
    pub song_names: [&'static str; 8],
    pub song_paths: [&'static str; 8],
}

impl StdFileShim {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            stage_name: "",
            song_names: ["", "", "", "", "", "", "", ""],
            song_paths: ["", "", "", "", "", "", "", ""],
        }
    }
}

impl Default for StdFileShim {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct StageShim {
    pub std_file: StdFileShim,
}

impl StageShim {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            std_file: StdFileShim::new(),
        }
    }
}

// ---------------------------------------------------------------------------
// Global accessors.
// ---------------------------------------------------------------------------

fn read_stage_cstr(bytes: &[u8]) -> String {
    let len = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    crate::common::decode_shift_jis(&bytes[..len])
}

fn read_stage_ascii_cstr(bytes: &[u8]) -> String {
    let len = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..len]).into_owned()
}

#[must_use]
pub fn anm_manager() -> AnmManagerShim {
    AnmManagerShim::new()
}
pub fn with_game_manager<R>(
    f: impl FnOnce(&mut crate::gamemanager::GameManager) -> R,
) -> R {
    crate::gamemanager::with_game_manager(f)
}
pub fn with_supervisor<R>(f: impl FnOnce(&mut crate::system::supervisor::Supervisor) -> R) -> R {
    crate::system::supervisor::with_supervisor(f)
}
pub fn with_d3d_device<R>(f: impl FnOnce(&mut crate::system::shims::D3dDeviceShim) -> R) -> R {
    crate::system::shims::with_d3d_device(f)
}
#[must_use]
pub fn stage_name() -> String {
    crate::stage::with_stage(|stg| {
        let Some(header) = stg.std_header() else {
            return String::new();
        };
        read_stage_cstr(&header.stage_name)
    })
}
#[must_use]
pub fn stage_song_name(idx: usize) -> Option<String> {
    crate::stage::with_stage(|stg| {
        let header = stg.std_header()?;
        header.song_names.get(idx).map(|b| read_stage_cstr(b))
    })
}
#[must_use]
pub fn stage_song_path(idx: usize) -> Option<String> {
    crate::stage::with_stage(|stg| {
        let header = stg.std_header()?;
        header.song_paths.get(idx).map(|b| read_stage_ascii_cstr(b))
    })
}
#[must_use]
pub fn sound_player() -> SoundPlayerShim {
    SoundPlayerShim::new()
}

/// An empty `ChainElem` usable in a `static` (the struct has no `const fn new`).
#[must_use]
pub const fn empty_chain_elem() -> crate::core::ChainElem {
    crate::core::ChainElem {
        priority: 0,
        allocated: 0,
        callback: None,
        added_callback: None,
        deleted_callback: None,
        prev: std::ptr::null_mut(),
        next: std::ptr::null_mut(),
        self_ptr: std::ptr::null_mut(),
        arg: std::ptr::null_mut(),
    }
}

/// COLOR_RGB(COLOR_GUI_1) style helper, kept here so both UI modules agree.
#[must_use]
pub const fn text_color(color: D3DCOLOR) -> D3DCOLOR {
    color_rgb(color)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_constants_match_the_cpp_headers() {
        assert_eq!(GAME_WINDOW_WIDTH, 640);
        assert_eq!(GAME_WINDOW_HEIGHT, 480);
        assert_eq!(GAME_REGION_WIDTH, 384.0);
        assert_eq!(GAME_REGION_POS_RIGHT, 416.0);
        assert_eq!(MAX_POWER, 128);
        assert_eq!(MAX_CONTINUE_CREDITS, 3);
        assert_eq!(SCRIPT_RUNNING, 0);
        assert_eq!(SCRIPT_STOPPED, 1);
        assert_eq!(POWER_UP_DIGIT_HACK, 10);
    }

    #[test]
    fn enum_discriminants() {
        assert_eq!(Difficulty::Easy as i32, 0);
        assert_eq!(Difficulty::Extra as i32, 4);
        assert_eq!(StageNumber::Stage6 as i32, 6);
        assert_eq!(StageNumber::ExtraStage as i32, 7);
        assert_eq!(Character::Marisa as i32, 1);
        assert_eq!(SoundIdx::NoSound as i32, -1);
        assert_eq!(SoundIdx::SoundSpellcard as i32, 14);
        assert_eq!(SoundIdx::SoundTimerWarning as i32, 29);
        assert_eq!(SupervisorState::Ending as i32, 10);
    }

    #[test]
    fn vsprintf_subset() {
        assert_eq!(format_text("Stage %d", &[5.into()]), "Stage 5");
        assert_eq!(
            format_text("Stage * 1000 = %5d", &[6000.into()]),
            "Stage * 1000 =  6000"
        );
        assert_eq!(format_text("%.2d", &[7.into()]), "07");
        assert_eq!(format_text("%.9d", &[42.into()]), "000000042");
        assert_eq!(format_text("%03d", &[(-1).into()]), "-01");
        assert_eq!(format_text("%-5d", &[7.into()]), "7    ");
        assert_eq!(format_text("%5s", &["ab".into()]), "   ab");
        assert_eq!(format_text("%.1s", &["abc".into()]), "a");
        assert_eq!(format_text("♪%s", &["Title".into()]), "♪Title");
        assert_eq!(format_text("100%%", &[]), "100%");
        assert_eq!(format_text("%d", &[]), "%d");
    }

    #[test]
    fn shim_defaults_are_deterministic() {
        let gm = GameManagerShim::new();
        assert_eq!(gm.game_region_position.x, GAME_REGION_POS_X);
        assert_eq!(gm.game_region_size.y, GAME_REGION_HEIGHT);
        let sup = SupervisorShim::new();
        assert_eq!(sup.viewport.width, 640);
        assert!(sup.is_not_loading_next_stage());
        assert_eq!(sup.life_count, 2);
        assert!(!sup.should_force_redraw_frames());
        let anm = AnmManagerShim::new();
        let mut vm = AnmVm::default();
        assert_eq!(anm.RunAnm(&mut vm), SCRIPT_STOPPED);
    }

    #[test]
    fn vertex_layout() {
        use std::mem::offset_of;
        assert_eq!(offset_of!(VertexDiffuseXyzrwh, position), 0);
        assert_eq!(offset_of!(VertexDiffuseXyzrwh, position_w), 12);
        assert_eq!(offset_of!(VertexDiffuseXyzrwh, diffuse), 16);
    }
}

}

pub use crate::ascii as ascii_manager;
pub use crate::gui;
pub use ascii_manager::*;
pub use gui::*;
pub use shims::*;

}

