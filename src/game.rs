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

use crate::compat::{BOOL, D3DCOLOR, D3DVIEWPORT8, FALSE, HRESULT};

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
