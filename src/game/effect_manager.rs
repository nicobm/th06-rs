//! `EffectManager.hpp` / `EffectManager.cpp` — the fixed particle pool and
//! its update/draw chain jobs.

use std::cell::RefCell;

use crate::compat::{c_void, D3DCOLOR, D3DXMATRIX, D3DXVECTOR3};
use crate::compat::{d3dx_vec3_length_sq, d3dx_vec3_normalize, d3dx_vec3_transform_coord};
use crate::core::{
    color_set_alpha, func_chain, ramp_down, ChainCallbackResult, ChainElem, ZunResult,
    TH_CHAIN_PRIO_CALC_EFFECTMANAGER, TH_CHAIN_PRIO_DRAW_EFFECTMANAGER, ZUN_2PI, ZUN_PI,
};

use super::anm_idx::{
    AnmFileIdx, AnmScriptBullet4, ANM_OFFSET_EFFECTS, ANM_SCRIPT_EFFECTS_SPELLCARD_BACKGROUND,
};
use super::effect::{Effect, EffectCallbackResult, EffectInfo};
use super::shims::{anm_manager, game_manager, supervisor, StageNumber, SCRIPT_RUNNING};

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
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// `Effect *EffectManager::SpawnParticles(i32 effectId, D3DXVECTOR3 *pos,
    /// i32 count, D3DCOLOR tint)`.
    #[must_use]
    pub fn spawn_particles(
        &mut self,
        effect_id: i32,
        pos: &D3DXVECTOR3,
        count: i32,
        tint: D3DCOLOR,
    ) -> *mut Effect {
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

                anm_manager(|m| m.set_script(&mut effect.vm, info.anm_script));
                effect.vm.color = tint;
                effect.update_callback = info.update_callback;
                effect.timer.current = 0;
                effect.timer.previous = -999;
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
            &mut self.effects[MAX_EFFECT_COUNT] as *mut Effect
        } else {
            &mut self.effects[current] as *mut Effect
        }
    }
}

// `EffectManager g_EffectManager`, `ChainElem g_EffectManagerExecChain` and
// `ChainElem g_EffectManagerDrawChain`
thread_local! {
    pub static G_EFFECT_MANAGER: RefCell<EffectManager> = RefCell::new(EffectManager::default());
    static EFFECT_MANAGER_EXEC_CHAIN: RefCell<ChainElem> = RefCell::new(ChainElem::new());
    static EFFECT_MANAGER_DRAW_CHAIN: RefCell<ChainElem> = RefCell::new(ChainElem::new());
}

/// TODO(port): apply `f` to the global `EffectManager` stand-in.
pub fn effect_manager<R>(f: impl FnOnce(&mut EffectManager) -> R) -> R {
    G_EFFECT_MANAGER.with(|x| f(&mut x.borrow_mut()))
}

/// `EffectCallbackResult Effect_RandomSpray(Effect *effect)`
#[must_use]
pub fn effect_random_spray(effect: &mut Effect) -> EffectCallbackResult {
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
pub fn effect_random_spray_large(effect: &mut Effect) -> EffectCallbackResult {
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
pub fn effect_move(effect: &mut Effect) -> EffectCallbackResult {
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
pub fn effect_spell_orbit(effect: &mut Effect) -> EffectCallbackResult {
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
pub fn effect_random_attract(effect: &mut Effect) -> EffectCallbackResult {
    if effect.timer == 0 && effect.timer.has_ticked() {
        effect.offset = effect.position;

        let temp = RNG.with(|r| r.borrow_mut().get_random_f32_in_range(ZUN_2PI)) - ZUN_PI;
        effect.direction.x = temp.cos();
        effect.direction.y = temp.sin();
        effect.direction.z = 0.0;
    }

    let temp = ramp_down(256.0, effect.timer.value_f32(), 60.0);
    effect.position = effect.direction * temp + effect.offset;

    EffectCallbackResult::EffectCallbackResultDone
}

/// `EffectCallbackResult Effect_RandomAttractSlow(Effect *effect)`
#[must_use]
pub fn effect_random_attract_slow(effect: &mut Effect) -> EffectCallbackResult {
    if effect.timer == 0 && effect.timer.has_ticked() {
        effect.offset = effect.position;

        let temp = RNG.with(|r| r.borrow_mut().get_random_f32_in_range(ZUN_2PI)) - ZUN_PI;
        effect.direction.x = temp.cos();
        effect.direction.y = temp.sin();
        effect.direction.z = 0.0;
    }

    let temp = ramp_down(256.0, effect.timer.value_f32(), 240.0);
    effect.position = effect.direction * temp + effect.offset;

    EffectCallbackResult::EffectCallbackResultDone
}

// The C++ functions are plain functions cast to `EffectUpdateCallback`. Rust
// needs explicitly C-ABI wrappers for the cast; each one forwards to the
// same-typed safe function above.
macro_rules! effect_callback {
    ($safe:ident, $wrapper:ident) => {
        extern "C" fn $wrapper(effect: *mut Effect) -> EffectCallbackResult {
            // SAFETY: the effect manager only passes slots from its own pool.
            $safe(unsafe { &mut *effect })
        }
    };
}

effect_callback!(effect_random_spray, effect_random_spray_cb);
effect_callback!(effect_random_spray_large, effect_random_spray_large_cb);
effect_callback!(effect_move, effect_move_cb);
effect_callback!(effect_spell_orbit, effect_spell_orbit_cb);
effect_callback!(effect_random_attract, effect_random_attract_cb);
effect_callback!(effect_random_attract_slow, effect_random_attract_slow_cb);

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
        update_callback: Some(effect_random_spray_large_cb),
    },
    EffectInfo {
        anm_script: script(AnmScriptBullet4::AnmScriptParticleSpark),
        update_callback: Some(effect_random_spray_cb),
    },
    EffectInfo {
        anm_script: script(AnmScriptBullet4::AnmScriptParticleSparkRed),
        update_callback: Some(effect_random_spray_cb),
    },
    EffectInfo {
        anm_script: script(AnmScriptBullet4::AnmScriptParticleSparkGreen),
        update_callback: Some(effect_random_spray_cb),
    },
    EffectInfo {
        anm_script: script(AnmScriptBullet4::AnmScriptParticleSparkBlue),
        update_callback: Some(effect_random_spray_cb),
    },
    EffectInfo {
        anm_script: script(AnmScriptBullet4::AnmScriptParticleSmallSpark),
        update_callback: Some(effect_random_spray_cb),
    },
    EffectInfo {
        anm_script: script(AnmScriptBullet4::AnmScriptParticleSmallSparkRed),
        update_callback: Some(effect_random_spray_cb),
    },
    EffectInfo {
        anm_script: script(AnmScriptBullet4::AnmScriptParticleSmallSparkGreen),
        update_callback: Some(effect_random_spray_cb),
    },
    EffectInfo {
        anm_script: script(AnmScriptBullet4::AnmScriptParticleSmallSparkBlue),
        update_callback: Some(effect_random_spray_cb),
    },
    EffectInfo {
        anm_script: script(AnmScriptBullet4::AnmScriptParticleFlash),
        update_callback: None,
    },
    EffectInfo {
        anm_script: script(AnmScriptBullet4::AnmScriptParticleSpellOrbit),
        update_callback: Some(effect_spell_orbit_cb),
    },
    EffectInfo {
        anm_script: script(AnmScriptBullet4::AnmScriptParticleSpellOrbit),
        update_callback: Some(effect_spell_orbit_cb),
    },
    EffectInfo {
        anm_script: script(AnmScriptBullet4::AnmScriptParticleSpellOrbit),
        update_callback: Some(effect_spell_orbit_cb),
    },
    EffectInfo {
        anm_script: ANM_SCRIPT_EFFECTS_SPELLCARD_BACKGROUND,
        update_callback: None,
    },
    EffectInfo {
        anm_script: script(AnmScriptBullet4::AnmScriptParticleGlow),
        update_callback: Some(effect_random_attract_cb),
    },
    EffectInfo {
        anm_script: script(AnmScriptBullet4::AnmScriptParticleDimGlow),
        update_callback: Some(effect_random_attract_slow_cb),
    },
    EffectInfo {
        anm_script: script(AnmScriptBullet4::AnmScriptParticleDimSpark),
        update_callback: Some(effect_move_cb),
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
        if let Some(callback) = effect.update_callback {
            if callback(effect as *mut Effect) != EffectCallbackResult::EffectCallbackResultDone {
                effect.in_use_flag = 0;
            }
        }

        if anm_manager(|m| m.run_anm(&mut effect.vm)) != SCRIPT_RUNNING {
            effect.in_use_flag = 0;
        }

        effect.timer += 1;
    }

    ChainCallbackResult::Continue
}

extern "C" fn effect_manager_on_update_chain(arg: *mut c_void) -> ChainCallbackResult {
    // SAFETY: `arg` points at the global `EffectManager` installed below.
    effect_manager_on_update(unsafe { &mut *(arg as *mut EffectManager) })
}

/// `ChainCallbackResult EffectManager_OnDraw(EffectManager *mgr)`
#[must_use]
pub fn effect_manager_on_draw(mgr: &mut EffectManager) -> ChainCallbackResult {
    for effect in mgr.effects.iter_mut().take(MAX_EFFECT_COUNT) {
        if effect.in_use_flag == 0 {
            continue;
        }

        effect.vm.pos = effect.position;
        anm_manager(|m| m.draw_3d_rotated(&effect.vm));
    }

    ChainCallbackResult::Continue
}

extern "C" fn effect_manager_on_draw_chain(arg: *mut c_void) -> ChainCallbackResult {
    // SAFETY: `arg` points at the global `EffectManager` installed below.
    effect_manager_on_draw(unsafe { &mut *(arg as *mut EffectManager) })
}

/// `ZunResult EffectManager_AddedCallback(EffectManager *mgr)`
#[must_use]
pub fn effect_manager_added_callback(mgr: &mut EffectManager) -> ZunResult {
    mgr.reset();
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
            anm_manager(|m| m.load_anm(AnmFileIdx::AnmFileEffects as i32, path, ANM_OFFSET_EFFECTS))
        }
        None => ZunResult::ZunSuccess,
    }
}

extern "C" fn effect_manager_added_callback_chain(arg: *mut c_void) -> ZunResult {
    // SAFETY: `arg` points at the global `EffectManager` installed below.
    effect_manager_added_callback(unsafe { &mut *(arg as *mut EffectManager) })
}

/// `ZunResult EffectManager_DeletedCallback(EffectManager *p)`
#[must_use]
pub fn effect_manager_deleted_callback() -> ZunResult {
    anm_manager(|m| m.unload_anm(AnmFileIdx::AnmFileEffects as i32));
    ZunResult::ZunSuccess
}

extern "C" fn effect_manager_deleted_callback_chain(_arg: *mut c_void) -> ZunResult {
    effect_manager_deleted_callback()
}

/// `ZunResult EffectManager_RegisterChain()`
#[must_use]
pub fn effect_manager_register_chain() -> ZunResult {
    effect_manager(|m| m.reset());

    let mgr_ptr = G_EFFECT_MANAGER.with(|m| &mut *m.borrow_mut() as *mut EffectManager);
    let exec_ptr = EFFECT_MANAGER_EXEC_CHAIN.with(|e| &mut *e.borrow_mut() as *mut ChainElem);
    let draw_ptr = EFFECT_MANAGER_DRAW_CHAIN.with(|e| &mut *e.borrow_mut() as *mut ChainElem);

    // SAFETY: these are thread-local statics that outlive every chain job;
    // the chain never takes ownership of them (`is_heap_allocated == 0`).
    unsafe {
        (*exec_ptr).set_callback(effect_manager_on_update_chain);
        (*exec_ptr).added_callback = Some(effect_manager_added_callback_chain);
        (*exec_ptr).deleted_callback = Some(effect_manager_deleted_callback_chain);
        (*exec_ptr).arg = mgr_ptr as *mut c_void;
    }

    if func_chain().add_to_calc_chain(exec_ptr, TH_CHAIN_PRIO_CALC_EFFECTMANAGER)
        != ZunResult::ZunSuccess
    {
        return ZunResult::ZunError;
    }

    // SAFETY: see above.
    unsafe {
        (*draw_ptr).set_callback(effect_manager_on_draw_chain);
        (*draw_ptr).arg = mgr_ptr as *mut c_void;
    }
    func_chain().add_to_draw_chain(draw_ptr, TH_CHAIN_PRIO_DRAW_EFFECTMANAGER);

    ZunResult::ZunSuccess
}

/// `void EffectManager_CutChain()`
pub fn effect_manager_cut_chain() {
    let exec_ptr = EFFECT_MANAGER_EXEC_CHAIN.with(|e| &mut *e.borrow_mut() as *mut ChainElem);
    let draw_ptr = EFFECT_MANAGER_DRAW_CHAIN.with(|e| &mut *e.borrow_mut() as *mut ChainElem);
    let chain = func_chain();
    chain.cut(exec_ptr);
    chain.cut(draw_ptr);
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
        let p = mgr.spawn_particles(0, &pos, 2, crate::core::COLOR_WHITE);
        assert!(!p.is_null());
        assert_eq!(mgr.effects[0].in_use_flag, 1);
        assert_eq!(mgr.effects[1].in_use_flag, 1);
        assert_eq!(mgr.next_index, 2);

        // Fill every slot with one call; the pool then returns the dummy slot.
        let mut mgr = EffectManager::default();
        let p = mgr.spawn_particles(1, &pos, 1, crate::core::COLOR_WHITE);
        assert!(!p.is_null());
        assert_eq!(mgr.next_index, 1);
        let p = mgr.spawn_particles(1, &pos, MAX_EFFECT_COUNT as i32, crate::core::COLOR_WHITE);
        assert!(!p.is_null());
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
        let mut effect = Effect::default();
        effect.is_fading_out = 1;
        effect.fade_out_timer = 15;
        assert_eq!(
            effect_spell_orbit(&mut effect),
            EffectCallbackResult::EffectCallbackResultStop
        );

        let mut effect = Effect::default();
        effect.fade_out_timer = 0;
        effect.is_fading_out = 1;
        assert_eq!(
            effect_spell_orbit(&mut effect),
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
