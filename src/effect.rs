//! `Effect.hpp` — generic effect slots and their update callbacks.

use crate::compat::{D3DXQUATERNION, D3DXVECTOR3};
use crate::core::Timer;

use crate::spriteengine::anm_vm::AnmVm;

/// `enum EffectCallbackResult`
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectCallbackResult {
    EffectCallbackResultStop = 0,
    EffectCallbackResultDone = 1,
}

/// `typedef EffectCallbackResult (*EffectUpdateCallback)(Effect *)`
///
/// `Option<extern "C" fn ...>` preserves the nullable function pointer:
/// `None` is the null representation (niche optimization), so it has the same
/// size as a raw function pointer on both 32- and 64-bit targets.
pub type EffectUpdateCallback = Option<fn(&mut Effect) -> EffectCallbackResult>;

/// `struct Effect` (0x17c bytes on the original 32-bit build).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Effect {
    pub vm: AnmVm,
    pub position: D3DXVECTOR3,
    pub velocity: D3DXVECTOR3,
    pub acceleration: D3DXVECTOR3,
    pub offset: D3DXVECTOR3,
    pub direction: D3DXVECTOR3,
    pub quaternion: D3DXQUATERNION,
    pub radius: f32,
    pub angle: f32,
    pub timer: Timer,
    /// `unreferenced_fields(0x4)` in the C++ struct.
    pub unreferenced: [u8; 4],
    pub update_callback: EffectUpdateCallback,
    pub in_use_flag: i8,
    pub effect_id: i8,
    pub is_fading_out: i8,
    pub fade_out_timer: i8,
}

impl Default for Effect {
    fn default() -> Self {
        Self {
            vm: AnmVm::ZERO,
            position: D3DXVECTOR3::default(),
            velocity: D3DXVECTOR3::default(),
            acceleration: D3DXVECTOR3::default(),
            offset: D3DXVECTOR3::default(),
            direction: D3DXVECTOR3::default(),
            quaternion: D3DXQUATERNION::default(),
            radius: 0.0,
            angle: 0.0,
            timer: Timer::ZERO,
            unreferenced: [0; 4],
            update_callback: None,
            in_use_flag: 0,
            effect_id: 0,
            is_fading_out: 0,
            fade_out_timer: 0,
        }
    }
}

/// `struct EffectInfo` (0x8 bytes on the original 32-bit build).
#[repr(C)]
// No `PartialEq`: comparing function pointers is unreliable and `Timer`
// in `Effect` deliberately implements only `PartialEq<i32>`.
#[derive(Clone, Copy, Debug, Default)]
pub struct EffectInfo {
    pub anm_script: i32,
    pub update_callback: EffectUpdateCallback,
}

#[cfg(test)]
mod tests {
    use std::mem::offset_of;
    #[cfg(target_pointer_width = "32")]
    use std::mem::size_of;

    use super::*;

    #[test]
    fn callback_results() {
        assert_eq!(EffectCallbackResult::EffectCallbackResultStop as i32, 0);
        assert_eq!(EffectCallbackResult::EffectCallbackResultDone as i32, 1);
    }

    #[test]
    fn field_order() {
        assert_eq!(offset_of!(Effect, vm), 0);
        assert!(offset_of!(Effect, position) < offset_of!(Effect, velocity));
        assert!(offset_of!(Effect, velocity) < offset_of!(Effect, acceleration));
        assert!(offset_of!(Effect, acceleration) < offset_of!(Effect, offset));
        assert!(offset_of!(Effect, offset) < offset_of!(Effect, direction));
        assert!(offset_of!(Effect, direction) < offset_of!(Effect, quaternion));
        assert!(offset_of!(Effect, quaternion) < offset_of!(Effect, radius));
        assert!(offset_of!(Effect, radius) < offset_of!(Effect, angle));
        assert!(offset_of!(Effect, angle) < offset_of!(Effect, timer));
        assert!(offset_of!(Effect, timer) < offset_of!(Effect, unreferenced));
        assert!(offset_of!(Effect, unreferenced) < offset_of!(Effect, update_callback));
        assert!(offset_of!(Effect, update_callback) < offset_of!(Effect, in_use_flag));
        assert!(offset_of!(Effect, in_use_flag) < offset_of!(Effect, effect_id));
        assert!(offset_of!(Effect, effect_id) < offset_of!(Effect, is_fading_out));
        assert!(offset_of!(Effect, is_fading_out) < offset_of!(Effect, fade_out_timer));

        assert_eq!(offset_of!(EffectInfo, anm_script), 0);
        assert!(offset_of!(EffectInfo, anm_script) < offset_of!(EffectInfo, update_callback));
    }

    #[test]
    fn default_callback_is_none() {
        let effect = Effect::default();
        assert!(effect.update_callback.is_none());
        assert_eq!(effect.vm.sprite_id, 0);
        assert_eq!(effect.timer.previous, 0);
    }

    #[cfg(target_pointer_width = "32")]
    #[test]
    fn original_sizes() {
        assert_eq!(size_of::<Effect>(), 0x17c);
        assert_eq!(size_of::<EffectInfo>(), 0x8);
    }
}

pub mod effect_manager {
//! `EffectManager.hpp` / `EffectManager.cpp` — the fixed particle pool and
//! its update/draw chain jobs.

#![allow(non_snake_case)]

use crate::compat::{c_void, D3DCOLOR, D3DXMATRIX, D3DXVECTOR3};
use crate::compat::{d3dx_vec3_length_sq, d3dx_vec3_normalize, d3dx_vec3_transform_coord};
use crate::core::{
    color_set_alpha, func_chain, ramp_down, ChainCallbackResult, ChainElem, ZunResult,
    TH_CHAIN_PRIO_CALC_EFFECTMANAGER, TH_CHAIN_PRIO_DRAW_EFFECTMANAGER, ZUN_2PI, ZUN_PI,
};

use crate::spriteengine::anm_idx::{
    AnmFileIdx, AnmScriptBullet4, ANM_OFFSET_EFFECTS, ANM_SCRIPT_EFFECTS_SPELLCARD_BACKGROUND,
};
use crate::effect::{Effect, EffectCallbackResult, EffectInfo};
use crate::game::shims::{StageNumber, SCRIPT_RUNNING};
use crate::spriteengine::anm_manager;
use crate::gamemanager::with_game_manager as game_manager;
use crate::system::supervisor::with_supervisor as supervisor;

use crate::core::RNG;

/// `enum ParticleEffects`
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParticleEffects {
    Pop = 0,
    Swirl = 1,
    PopLarge = 2,
    BombFlash = 3,
    Spark = 4,
    SparkRed = 5,
    SparkGreen = 6,
    SparkBlue = 7,
    SparkSmall = 8,
    SparkRedSmall = 9,
    SparkGreenSmall = 10,
    SparkBlueSmall = 11,
    Flash = 12,
    SpellOrbit = 13,
    SpellOrbitDupe = 14,
    SpellOrbitDupe2 = 15,
    SpellBackground = 16,
    Glow = 17,
    DimGlow = 18,
    DimSpark = 19,
}

/// `enum SparkEffects` — offsets into [`ParticleEffects`] by four.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SparkEffects {
    White = 0,
    Red = 1,
    Green = 2,
    Blue = 3,
    WhiteSmall = 4,
    RedSmall = 5,
    GreenSmall = 6,
    BlueSmall = 7,
}

/// `MAX_EFFECT_COUNT`
pub const MAX_EFFECT_COUNT: usize = 512;

/// `struct EffectManager` (0x2f984 bytes on the original 32-bit build).
#[repr(C)]
pub struct EffectManager {
    pub next_index: i32,
    pub active_effects: i32,
    /// +1 dummy slot, so a failed spawn can be returned without a null check.
    pub effects: [Effect; MAX_EFFECT_COUNT + 1],
}

impl Default for EffectManager {
    fn default() -> Self {
        Self {
            next_index: 0,
            active_effects: 0,
            effects: std::array::from_fn(|_| Effect::default()),
        }
    }
}

impl EffectManager {
    /// `EffectManager()` / `void EffectManager::Reset()` (`ZERO_MEMORY(this)`).
    pub fn Reset(&mut self) {
        *self = Self::default();
    }

    /// `Effect *EffectManager::SpawnParticles(i32 effectId, D3DXVECTOR3 *pos,
    /// i32 count, D3DCOLOR tint)`. Returns a 1-based slot handle into `effects`.
    #[must_use]
    pub fn SpawnParticles(
        &mut self,
        effect_id: i32,
        pos: &D3DXVECTOR3,
        count: i32,
        tint: D3DCOLOR,
    ) -> usize {
        let mut current = self.next_index.clamp(0, MAX_EFFECT_COUNT as i32) as usize;
        let mut count = count;
        let mut i = 0usize;

        while i < MAX_EFFECT_COUNT {
            self.next_index += 1;
            if self.next_index >= MAX_EFFECT_COUNT as i32 {
                self.next_index = 0;
            }

            if self.effects[current].in_use_flag != 0 {
                current = if self.next_index == 0 { 0 } else { current + 1 };
                i += 1;
                continue;
            }

            // Out-of-range ids are undefined in C++; keep the nearest safe
            // behaviour instead of panicking.
            let info = G_EFFECTS
                .get(effect_id as usize)
                .copied()
                .unwrap_or(EffectInfo::default());
            {
                let effect = &mut self.effects[current];
                effect.in_use_flag = 1;
                effect.effect_id = effect_id as i8;
                effect.position = *pos;

                anm_manager(|m| m.SetScript(&mut effect.vm, info.anm_script));
                effect.vm.color = tint;
                effect.update_callback = info.update_callback;
                // `effect->timer = 0` invokes `Timer::SetCurrent(0)`.
                effect.timer.set(0);
                effect.is_fading_out = 0;
                effect.fade_out_timer = 0;
            }

            count -= 1;
            if count == 0 {
                break;
            }

            current = if self.next_index == 0 { 0 } else { current + 1 };
            i += 1;
        }

        if i >= MAX_EFFECT_COUNT {
            MAX_EFFECT_COUNT + 1
        } else {
            current + 1
        }
    }

    pub fn effect_mut(&mut self, handle: usize) -> Option<&mut Effect> {
        let idx = handle.checked_sub(1)?;
        self.effects.get_mut(idx)
    }
}

/// Cirno `EffectManager` chain entry points.
#[allow(non_snake_case)]
impl EffectManager {
    pub fn OnUpdate(mgr: &mut Self) -> ChainCallbackResult {
        effect_manager_on_update(mgr)
    }

    pub fn OnDraw(mgr: &mut Self) -> ChainCallbackResult {
        effect_manager_on_draw(mgr)
    }

    pub fn AddedCallback(mgr: &mut Self) -> ZunResult {
        effect_manager_added_callback(mgr)
    }

    pub fn DeletedCallback() -> ZunResult {
        effect_manager_deleted_callback()
    }

    pub fn RegisterChain() -> ZunResult {
        effect_manager_register_chain()
    }

    pub fn RemoveChain() {
        effect_manager_cut_chain();
    }
}

pub fn with_effect<R>(handle: usize, f: impl FnOnce(&mut Effect) -> R) -> Option<R> {
    let idx = handle.checked_sub(1)?;
    effect_manager(|mgr| mgr.effects.get_mut(idx).map(f))
}

// `EffectManager g_EffectManager`, `ChainElem g_EffectManagerExecChain` and
// `ChainElem g_EffectManagerDrawChain`
thread_local! {
    pub static G_EFFECT_MANAGER: std::cell::RefCell<EffectManager> =
        std::cell::RefCell::new(EffectManager::default());
    static EFFECT_MANAGER_EXEC_CHAIN: std::cell::RefCell<ChainElem> =
        std::cell::RefCell::new(ChainElem::new());
    static EFFECT_MANAGER_DRAW_CHAIN: std::cell::RefCell<ChainElem> =
        std::cell::RefCell::new(ChainElem::new());
}

/// Applies `f` to the global `EffectManager`.
pub fn effect_manager<R>(f: impl FnOnce(&mut EffectManager) -> R) -> R {
    G_EFFECT_MANAGER.with(|x| f(&mut x.borrow_mut()))
}

/// `EffectCallbackResult Effect_RandomSpray(Effect *effect)`
#[must_use]
pub fn EffectUpdateDrift(effect: &mut Effect) -> EffectCallbackResult {
    if effect.timer == 0 && effect.timer.has_ticked() {
        effect.velocity.x =
            (RNG.with(|r| r.borrow_mut().get_random_f32_in_range(256.0)) - 128.0) / 12.0;
        effect.velocity.y =
            (RNG.with(|r| r.borrow_mut().get_random_f32_in_range(256.0)) - 128.0) / 12.0;
        effect.velocity.z = 0.0;

        effect.acceleration = -effect.velocity / 19.0;
    }

    let game_speed = supervisor(|s| s.game_speed);
    effect.position += effect.velocity * game_speed;
    effect.velocity += effect.acceleration * game_speed;

    EffectCallbackResult::EffectCallbackResultDone
}

/// `EffectCallbackResult Effect_RandomSprayLarge(Effect *effect)`
#[must_use]
pub fn EffectUpdateDriftFast(effect: &mut Effect) -> EffectCallbackResult {
    if effect.timer == 0 && effect.timer.has_ticked() {
        effect.velocity.x =
            (RNG.with(|r| r.borrow_mut().get_random_f32_in_range(256.0)) - 128.0) * 4.0 / 33.0;
        effect.velocity.y =
            (RNG.with(|r| r.borrow_mut().get_random_f32_in_range(256.0)) - 128.0) * 4.0 / 33.0;
        effect.velocity.z = 0.0;

        effect.acceleration = -effect.velocity / 20.0;
    }

    let game_speed = supervisor(|s| s.game_speed);
    effect.position += effect.velocity * game_speed;
    effect.velocity += effect.acceleration * game_speed;

    EffectCallbackResult::EffectCallbackResultDone
}

/// `EffectCallbackResult Effect_Move(Effect *effect)`
#[must_use]
pub fn EffectUpdateMove(effect: &mut Effect) -> EffectCallbackResult {
    let game_speed = supervisor(|s| s.game_speed);
    effect.position += effect.velocity * game_speed;
    effect.velocity += effect.acceleration * game_speed;

    EffectCallbackResult::EffectCallbackResultDone
}

/// `D3DXMatrixRotationQuaternion`, row-major (D3DX's convention).
#[must_use]
fn matrix_rotation_quaternion(q: &crate::compat::D3DXQUATERNION) -> D3DXMATRIX {
    let (x, y, z, w) = (q.x, q.y, q.z, q.w);
    let mut m = D3DXMATRIX::identity();
    m.m[0][0] = 1.0 - 2.0 * (y * y + z * z);
    m.m[0][1] = 2.0 * (x * y + z * w);
    m.m[0][2] = 2.0 * (x * z - y * w);
    m.m[1][0] = 2.0 * (x * y - z * w);
    m.m[1][1] = 1.0 - 2.0 * (x * x + z * z);
    m.m[1][2] = 2.0 * (y * z + x * w);
    m.m[2][0] = 2.0 * (x * z + y * w);
    m.m[2][1] = 2.0 * (y * z - x * w);
    m.m[2][2] = 1.0 - 2.0 * (x * x + y * y);
    m
}

/// `EffectCallbackResult Effect_SpellOrbit(Effect *effect)`
#[must_use]
pub fn EffectUpdateOrbit(effect: &mut Effect) -> EffectCallbackResult {
    // `#pragma var_order(orbit, sine, rotationMatrix, cosine, orbitAxis)`
    let orbit_axis = d3dx_vec3_normalize(&effect.direction);

    let sine = effect.angle.sin();
    let cosine = effect.angle.cos();

    effect.quaternion.x = orbit_axis.x * sine;
    effect.quaternion.y = orbit_axis.y * sine;
    effect.quaternion.z = orbit_axis.z * sine;
    effect.quaternion.w = cosine;
    let rotation_matrix = matrix_rotation_quaternion(&effect.quaternion);

    // Equivalent to `D3DXVec3Cross(&orbit, &orbitAxis, &D3DXVECTOR3(0,0,1))`.
    let mut orbit = D3DXVECTOR3::new(
        orbit_axis.y * 1.0 - orbit_axis.z * 0.0,
        orbit_axis.z * 0.0 - orbit_axis.x * 1.0,
        orbit_axis.x * 0.0 - orbit_axis.y * 0.0,
    );

    if d3dx_vec3_length_sq(&orbit) < 0.00001 {
        // BUG: the original assigns to `orbitAxis` instead of `orbit`.
        let _unused_axis = D3DXVECTOR3::new(1.0, 0.0, 0.0);
    } else {
        orbit = d3dx_vec3_normalize(&orbit);
    }

    orbit = orbit * effect.radius;
    orbit = d3dx_vec3_transform_coord(&orbit, &rotation_matrix);
    orbit.z *= 6.0;

    effect.position = orbit + effect.offset;

    if effect.is_fading_out != 0 {
        effect.fade_out_timer += 1;
        if effect.fade_out_timer >= 16 {
            return EffectCallbackResult::EffectCallbackResultStop;
        }

        let fade = 1.0 - f32::from(effect.fade_out_timer) / 16.0;
        effect.vm.color = color_set_alpha(effect.vm.color, (fade * 255.0) as i32 as u32);
        effect.vm.scale_y = 2.0 - fade;
        effect.vm.scale_x = effect.vm.scale_y;
    }

    EffectCallbackResult::EffectCallbackResultDone
}

/// `EffectCallbackResult Effect_RandomAttract(Effect *effect)`
#[must_use]
pub fn EffectUpdateConverge(effect: &mut Effect) -> EffectCallbackResult {
    if effect.timer == 0 && effect.timer.has_ticked() {
        effect.offset = effect.position;

        let temp = RNG.with(|r| r.borrow_mut().get_random_f32_in_range(ZUN_2PI)) - ZUN_PI;
        effect.direction.x = temp.cos();
        effect.direction.y = temp.sin();
        effect.direction.z = 0.0;
    }

    let temp = ramp_down(256.0, effect.timer.as_float(), 60.0);
    effect.position = effect.direction * temp + effect.offset;

    EffectCallbackResult::EffectCallbackResultDone
}

/// `EffectCallbackResult Effect_RandomAttractSlow(Effect *effect)`
#[must_use]
pub fn EffectUpdateConvergeSlow(effect: &mut Effect) -> EffectCallbackResult {
    if effect.timer == 0 && effect.timer.has_ticked() {
        effect.offset = effect.position;

        let temp = RNG.with(|r| r.borrow_mut().get_random_f32_in_range(ZUN_2PI)) - ZUN_PI;
        effect.direction.x = temp.cos();
        effect.direction.y = temp.sin();
        effect.direction.z = 0.0;
    }

    let temp = ramp_down(256.0, effect.timer.as_float(), 240.0);
    effect.position = effect.direction * temp + effect.offset;

    EffectCallbackResult::EffectCallbackResultDone
}

const fn script(script_id: AnmScriptBullet4) -> i32 {
    script_id as i32
}

/// `EffectInfo g_Effects[]`
const G_EFFECTS: [EffectInfo; 20] = [
    EffectInfo {
        anm_script: script(AnmScriptBullet4::AnmScriptParticlePop),
        update_callback: None,
    },
    EffectInfo {
        anm_script: script(AnmScriptBullet4::AnmScriptParticleSwirl),
        update_callback: None,
    },
    EffectInfo {
        anm_script: script(AnmScriptBullet4::AnmScriptParticlePopLarge),
        update_callback: None,
    },
    EffectInfo {
        anm_script: script(AnmScriptBullet4::AnmScriptParticleFlashLarge),
        update_callback: Some(EffectUpdateDriftFast),
    },
    EffectInfo {
        anm_script: script(AnmScriptBullet4::AnmScriptParticleSpark),
        update_callback: Some(EffectUpdateDrift),
    },
    EffectInfo {
        anm_script: script(AnmScriptBullet4::AnmScriptParticleSparkRed),
        update_callback: Some(EffectUpdateDrift),
    },
    EffectInfo {
        anm_script: script(AnmScriptBullet4::AnmScriptParticleSparkGreen),
        update_callback: Some(EffectUpdateDrift),
    },
    EffectInfo {
        anm_script: script(AnmScriptBullet4::AnmScriptParticleSparkBlue),
        update_callback: Some(EffectUpdateDrift),
    },
    EffectInfo {
        anm_script: script(AnmScriptBullet4::AnmScriptParticleSmallSpark),
        update_callback: Some(EffectUpdateDrift),
    },
    EffectInfo {
        anm_script: script(AnmScriptBullet4::AnmScriptParticleSmallSparkRed),
        update_callback: Some(EffectUpdateDrift),
    },
    EffectInfo {
        anm_script: script(AnmScriptBullet4::AnmScriptParticleSmallSparkGreen),
        update_callback: Some(EffectUpdateDrift),
    },
    EffectInfo {
        anm_script: script(AnmScriptBullet4::AnmScriptParticleSmallSparkBlue),
        update_callback: Some(EffectUpdateDrift),
    },
    EffectInfo {
        anm_script: script(AnmScriptBullet4::AnmScriptParticleFlash),
        update_callback: None,
    },
    EffectInfo {
        anm_script: script(AnmScriptBullet4::AnmScriptParticleSpellOrbit),
        update_callback: Some(EffectUpdateOrbit),
    },
    EffectInfo {
        anm_script: script(AnmScriptBullet4::AnmScriptParticleSpellOrbit),
        update_callback: Some(EffectUpdateOrbit),
    },
    EffectInfo {
        anm_script: script(AnmScriptBullet4::AnmScriptParticleSpellOrbit),
        update_callback: Some(EffectUpdateOrbit),
    },
    EffectInfo {
        anm_script: ANM_SCRIPT_EFFECTS_SPELLCARD_BACKGROUND,
        update_callback: None,
    },
    EffectInfo {
        anm_script: script(AnmScriptBullet4::AnmScriptParticleGlow),
        update_callback: Some(EffectUpdateConverge),
    },
    EffectInfo {
        anm_script: script(AnmScriptBullet4::AnmScriptParticleDimGlow),
        update_callback: Some(EffectUpdateConvergeSlow),
    },
    EffectInfo {
        anm_script: script(AnmScriptBullet4::AnmScriptParticleDimSpark),
        update_callback: Some(EffectUpdateMove),
    },
];

/// `ChainCallbackResult EffectManager_OnUpdate(EffectManager *mgr)`
#[must_use]
pub fn effect_manager_on_update(mgr: &mut EffectManager) -> ChainCallbackResult {
    mgr.active_effects = 0;
    for effect in mgr.effects.iter_mut().take(MAX_EFFECT_COUNT) {
        if effect.in_use_flag == 0 {
            continue;
        }

        mgr.active_effects += 1;
        if let Some(callback) = effect.update_callback
            && callback(effect) != EffectCallbackResult::EffectCallbackResultDone {
                effect.in_use_flag = 0;
            }

        if anm_manager(|m| m.RunAnm(&mut effect.vm)) != SCRIPT_RUNNING {
            effect.in_use_flag = 0;
        }

        // C++ `effect->timer++` calls `Timer::Tick`, which also updates
        // `previous` (unlike `Increment` in fixed-framerate mode).
        effect.timer.tick();
    }

    ChainCallbackResult::Continue
}

extern "C" fn effect_manager_on_update_chain(_arg: *mut c_void) -> ChainCallbackResult {
    effect_manager(effect_manager_on_update)
}

/// `ChainCallbackResult EffectManager_OnDraw(EffectManager *mgr)`
#[must_use]
pub fn effect_manager_on_draw(mgr: &mut EffectManager) -> ChainCallbackResult {
    for effect in mgr.effects.iter_mut().take(MAX_EFFECT_COUNT) {
        if effect.in_use_flag == 0 {
            continue;
        }

        effect.vm.pos = effect.position;
        anm_manager(|m| m.Draw3DRotated(&effect.vm));
    }

    ChainCallbackResult::Continue
}

extern "C" fn effect_manager_on_draw_chain(_arg: *mut c_void) -> ChainCallbackResult {
    effect_manager(effect_manager_on_draw)
}

/// `ZunResult EffectManager_AddedCallback(EffectManager *mgr)`
#[must_use]
pub fn effect_manager_added_callback(mgr: &mut EffectManager) -> ZunResult {
    mgr.Reset();
    let stage = game_manager(|m| m.current_stage);
    // The C++ switch selects one file per stage (Stage6 reuses eff05 and
    // ExtraStage reuses eff04); stages outside the switch load nothing.
    let path = match stage {
        s if s == StageNumber::DummyStage as i32 || s == StageNumber::Stage1 as i32 => {
            Some("data/eff01.anm")
        }
        s if s == StageNumber::Stage2 as i32 => Some("data/eff02.anm"),
        s if s == StageNumber::Stage3 as i32 => Some("data/eff03.anm"),
        s if s == StageNumber::Stage4 as i32 => Some("data/eff04.anm"),
        s if s == StageNumber::Stage5 as i32 || s == StageNumber::Stage6 as i32 => {
            Some("data/eff05.anm")
        }
        s if s == StageNumber::ExtraStage as i32 => Some("data/eff04.anm"),
        _ => None,
    };

    match path {
        Some(path) => {
            anm_manager(|m| m.LoadAnm(AnmFileIdx::AnmFileEffects as i32, path, ANM_OFFSET_EFFECTS))
        }
        None => ZunResult::ZunSuccess,
    }
}

extern "C" fn effect_manager_added_callback_chain(_arg: *mut c_void) -> ZunResult {
    effect_manager(effect_manager_added_callback)
}

/// `ZunResult EffectManager_DeletedCallback(EffectManager *p)`
#[must_use]
pub fn effect_manager_deleted_callback() -> ZunResult {
    anm_manager(|m| m.ReleaseAnm(AnmFileIdx::AnmFileEffects as i32));
    ZunResult::ZunSuccess
}

extern "C" fn effect_manager_deleted_callback_chain(_arg: *mut c_void) -> ZunResult {
    effect_manager_deleted_callback()
}

thread_local! {
    static EFFECT_EXEC_HANDLE: std::cell::Cell<*mut ChainElem> =
        const { std::cell::Cell::new(std::ptr::null_mut()) };
    static EFFECT_DRAW_HANDLE: std::cell::Cell<*mut ChainElem> =
        const { std::cell::Cell::new(std::ptr::null_mut()) };
}

/// `ZunResult EffectManager_RegisterChain()`
#[must_use]
pub fn effect_manager_register_chain() -> ZunResult {
    effect_manager(|m| m.Reset());

    let exec_ptr = func_chain().create_elem_with(
        effect_manager_on_update_chain,
        std::ptr::null_mut(),
        Some(effect_manager_added_callback_chain),
        Some(effect_manager_deleted_callback_chain),
    );
    EFFECT_EXEC_HANDLE.with(|c| c.set(exec_ptr));

    if func_chain().add_to_calc_chain(exec_ptr, TH_CHAIN_PRIO_CALC_EFFECTMANAGER)
        != ZunResult::ZunSuccess
    {
        return ZunResult::ZunError;
    }

    let draw_ptr = func_chain().create_elem_with(
        effect_manager_on_draw_chain,
        std::ptr::null_mut(),
        None,
        None,
    );
    EFFECT_DRAW_HANDLE.with(|c| c.set(draw_ptr));
    func_chain().add_to_draw_chain(draw_ptr, TH_CHAIN_PRIO_DRAW_EFFECTMANAGER);

    ZunResult::ZunSuccess
}

/// `void EffectManager_CutChain()`
pub fn effect_manager_cut_chain() {
    let chain = func_chain();
    chain.remove(EFFECT_EXEC_HANDLE.with(|c| c.replace(std::ptr::null_mut())));
    chain.remove(EFFECT_DRAW_HANDLE.with(|c| c.replace(std::ptr::null_mut())));
}

#[cfg(test)]
mod tests {
    use std::mem::offset_of;
    #[cfg(target_pointer_width = "32")]
    use std::mem::size_of;

    use super::*;

    #[test]
    fn enum_discriminants() {
        assert_eq!(ParticleEffects::Pop as i32, 0);
        assert_eq!(ParticleEffects::BombFlash as i32, 3);
        assert_eq!(ParticleEffects::DimSpark as i32, 19);
        assert_eq!(SparkEffects::White as i32, 0);
        assert_eq!(SparkEffects::BlueSmall as i32, 7);
        assert_eq!(MAX_EFFECT_COUNT, 512);
    }

    #[test]
    fn field_order_and_table() {
        assert_eq!(offset_of!(EffectManager, next_index), 0);
        assert!(offset_of!(EffectManager, next_index) < offset_of!(EffectManager, active_effects));
        assert!(offset_of!(EffectManager, active_effects) < offset_of!(EffectManager, effects));
        assert_eq!(G_EFFECTS.len(), 20);
        assert_eq!(
            G_EFFECTS[0].anm_script,
            AnmScriptBullet4::AnmScriptParticlePop as i32
        );
        assert!(G_EFFECTS[4].update_callback.is_some());
        assert!(G_EFFECTS[0].update_callback.is_none());
        assert_eq!(
            G_EFFECTS[16].anm_script,
            ANM_SCRIPT_EFFECTS_SPELLCARD_BACKGROUND
        );
    }

    #[test]
    fn spawn_uses_dummy_slot_when_full() {
        let mut mgr = EffectManager::default();
        let pos = D3DXVECTOR3::new(1.0, 2.0, 3.0);
        let p = mgr.SpawnParticles(0, &pos, 2, crate::core::COLOR_WHITE);
        assert_ne!(p, 0);
        assert_eq!(mgr.effects[0].in_use_flag, 1);
        assert_eq!(mgr.effects[1].in_use_flag, 1);
        assert_eq!(mgr.next_index, 2);

        // Fill every slot with one call; the pool then returns the dummy slot.
        let mut mgr = EffectManager::default();
        let p = mgr.SpawnParticles(1, &pos, 1, crate::core::COLOR_WHITE);
        assert_ne!(p, 0);
        assert_eq!(mgr.next_index, 1);
        let p = mgr.SpawnParticles(1, &pos, MAX_EFFECT_COUNT as i32, crate::core::COLOR_WHITE);
        assert_ne!(p, 0);
        assert!(mgr
            .effects
            .iter()
            .take(MAX_EFFECT_COUNT)
            .all(|e| e.in_use_flag != 0));
        assert_eq!(mgr.next_index, 1);
    }

    #[test]
    fn update_counts_active_effects() {
        let mut mgr = EffectManager::default();
        let result = effect_manager_on_update(&mut mgr);
        assert_eq!(result, ChainCallbackResult::Continue);
        assert_eq!(mgr.active_effects, 0);

        mgr.effects[3].in_use_flag = 1;
        let _ = effect_manager_on_update(&mut mgr);
        assert_eq!(mgr.active_effects, 1);
        assert_eq!(mgr.effects[3].timer.current, 1);
    }

    #[test]
    fn spell_orbit_fade_stops_after_16_ticks() {
        let mut effect = Effect {
            is_fading_out: 1,
            fade_out_timer: 15,
            ..Default::default()
        };
        assert_eq!(
            EffectUpdateOrbit(&mut effect),
            EffectCallbackResult::EffectCallbackResultStop
        );

        let mut effect = Effect {
            fade_out_timer: 0,
            is_fading_out: 1,
            ..Default::default()
        };
        assert_eq!(
            EffectUpdateOrbit(&mut effect),
            EffectCallbackResult::EffectCallbackResultDone
        );
        assert_eq!(effect.fade_out_timer, 1);
    }

    #[cfg(target_pointer_width = "32")]
    #[test]
    fn original_size() {
        assert_eq!(size_of::<EffectManager>(), 0x2f984);
    }
}

}
