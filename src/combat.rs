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

use crate::compat::{BOOL, D3DCOLOR, FALSE};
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
    use crate::compat::TRUE;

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
