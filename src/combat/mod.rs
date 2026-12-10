//! Bullet, bomb, enemy and ECL gameplay logic translated from the C++ source.
//!
//! C++ inheritance is mirrored by `#[repr(C)]` composition and explicit
//! accessors for bitfields/unions. Direct3D and the not-yet-ported game
//! systems are represented by inert shims in [`shims`], so the gameplay
//! control flow can be compared 1:1 with the original.
//!
//! Re-exports are listed explicitly: `bullet` and `enemy_manager` both define
//! `register_chain`/`cut_chain`, so the two manager entry points are exported
//! under distinct root names while remaining available at their module paths.

pub mod bomb_data;
pub mod bullet;
pub mod bullet_data;
pub mod ecl_manager;
pub mod enemy;
pub mod enemy_ecl_instr;
pub mod enemy_manager;
pub mod shims;

pub use bomb_data::*;
pub use bullet::{
    bullet_manager, cancel_all_bullets, color_index, cut_chain, despawn_bullets,
    despawn_bullets_for_score, effects_color, register_chain, spawn_bullet_pattern,
    spawn_laser_pattern, sprite_height, sprite_width, Bullet, BulletAimMode, BulletBase,
    BulletColor16, BulletColor4, BulletColor8, BulletEffectType, BulletManager, BulletSpriteInfo,
    BulletState, BulletType, CancelType, Laser, LaserAimMode, LaserFlags, LaserSprite, LaserState,
    SpawnEffectColors, ANM_SCRIPT_BULLET_BALL, ANM_SCRIPT_BULLET_FIREBALL,
    ANM_SCRIPT_BULLET_RING_BALL, BULLET_ANM_SCRIPTS, BULLET_CANCEL, BULLET_CLEAR, BULLET_MANAGER,
    BULLET_SIZE_HUGE, BULLET_SIZE_LARGE, BULLET_SIZE_MEDIUM, BULLET_SIZE_SMALL, BULLET_SIZE_TINY,
    BULLET_SPAWN_EFFECTS_16_COLORS, BULLET_SPAWN_EFFECTS_8_COLORS,
    EFFECTS_COLOR_WITHOUT_TEXTURE_BLENDING, EFFECTS_COLOR_WITH_TEXTURE_BLENDING, EX_ACCELERATION,
    EX_ANGLE, EX_ANGLE_ADD, EX_ANGLE_PLAYER, EX_ANGLE_SET, EX_BOUNCE, EX_BOUNCE_TBLR,
    EX_BOUNCE_TLR, EX_SPAWN_EFFECT, EX_SPAWN_EFFECT_LONG, EX_SPAWN_EFFECT_SHORT, EX_SPAWN_SOUND,
    EX_SPEEDUP, EX_VELOCITY, LASER_FLAG_FADE_IN_OUT, LASER_FLAG_UNUSED, MAX_ENEMY_BULLETS,
    MAX_ENEMY_BULLET_TYPES, MAX_ENEMY_LASERS, SPAWN_EFFECT_BLUE, SPAWN_EFFECT_GREEN,
    SPAWN_EFFECT_RED, SPAWN_EFFECT_WHITE, SPAWN_EFFECT_YELLOW,
};
pub use bullet_data::*;
pub use ecl_manager::*;
pub use enemy::*;
pub use enemy_ecl_instr::*;
pub use enemy_manager::{
    cut_chain as enemy_manager_cut_chain, draw, enemy_manager, kill_nonboss_enemies,
    register_chain as enemy_manager_register_chain, update, EnemyManager, Spellcard, ENEMY_MANAGER,
    MAX_BOSS_COUNT, MAX_ENEMY_COUNT, RANDOM_ITEMS,
};
pub use shims::*;
