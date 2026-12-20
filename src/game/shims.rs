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

/// `SCRIPT_RUNNING` from `AnmManager.hpp`.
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

// `AsciiManager.hpp`
/// TODO(port): from `AsciiManager.hpp`.
pub const TEXT_RIGHT_ARROW: u8 = 0x7f;
