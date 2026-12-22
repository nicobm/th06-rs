//! `BulletManager.hpp` / `BulletManager.cpp` — enemy bullets and lasers.
//!
//! The update/draw logic is a direct translation: bullet slot allocation,
//! aim modes, the EX flag state machine (speedup/acceleration/velocity/angle/
//! bounce), laser phases, graze/cancel item spawning and the two draw passes.
//! Direct3D calls are no-ops; see [`crate::combat::shims::D3dDeviceShim`].

#![allow(non_snake_case)]

use std::ffi::c_char;

use crate::compat::{c_void, BOOL, D3DCOLOR, D3DXVECTOR3, FALSE, TRUE};
use crate::core::{
    color_combine_alpha, color_set_alpha, fsincos_wrapper, func_chain, ramp_down, ramp_up,
    reduce_angle, reduce_angle_add, sincosmul, with_rng, ChainCallbackResult, ChainElem, ZunResult,
    Timer, COLOR_WHITE, COLOR_YELLOW, TH_CHAIN_PRIO_CALC_BULLETMANAGER,
    TH_CHAIN_PRIO_DRAW_BULLETMANAGER, ZUN_2PI, ZUN_HALF_PI, ZUN_PI,
};
use crate::game::{AnmAutoRotate, AnmVm, ANM_SPRITE_BULLET_SPAWN_BIG_BALL};

use crate::enemy::EnemyShooter;
use crate::combat::shims::*;

pub const MAX_ENEMY_BULLET_TYPES: usize = 16;
pub const MAX_ENEMY_BULLETS: usize = 640;
pub const MAX_ENEMY_LASERS: usize = 64;

pub const BULLET_SIZE_TINY: u8 = 8;
pub const BULLET_SIZE_SMALL: u8 = 16;
pub const BULLET_SIZE_MEDIUM: u8 = 30;
pub const BULLET_SIZE_LARGE: u8 = 32;
pub const BULLET_SIZE_HUGE: u8 = 64;

/// `enum BulletAimMode`
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BulletAimMode {
    FanAimed = 0,
    Fan = 1,
    CircleAimed = 2,
    Circle = 3,
    OffsetCircleAimed = 4,
    OffsetCircle = 5,
    RandomAngle = 6,
    RandomSpeed = 7,
    Random = 8,
}

impl BulletAimMode {
    #[must_use]
    pub const fn from_raw(raw: i32) -> Option<Self> {
        match raw {
            0 => Some(Self::FanAimed),
            1 => Some(Self::Fan),
            2 => Some(Self::CircleAimed),
            3 => Some(Self::Circle),
            4 => Some(Self::OffsetCircleAimed),
            5 => Some(Self::OffsetCircle),
            6 => Some(Self::RandomAngle),
            7 => Some(Self::RandomSpeed),
            8 => Some(Self::Random),
            _ => None,
        }
    }
}

/// `enum LaserAimMode`
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaserAimMode {
    Aimed = 0,
    Unaimed = 1,
}

/// `enum BulletType`
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BulletType {
    Pellet = 0,
    RingBall = 1,
    Rice = 2,
    Ball = 3,
    Kunai = 4,
    Shard = 5,
    BigBall = 6,
    Fireball = 7,
    Dagger = 8,
    Bubble = 9,
    Count = 10,
}

/// `enum LaserSprite`
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaserSprite {
    Line = 0,
    Beam = 1,
}

/// `enum BulletColor16`
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BulletColor16 {
    Gray = 0,
    DarkRed = 1,
    Red = 2,
    DarkPurple = 3,
    Purple = 4,
    DarkBlue = 5,
    Blue = 6,
    DarkCyan = 7,
    Cyan = 8,
    DarkGreen = 9,
    Green = 10,
    Lime = 11,
    DarkYellow = 12,
    Yellow = 13,
    Orange = 14,
    White = 15,
}

/// `enum BulletColor8`
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BulletColor8 {
    Gray8 = 0,
    Red8 = 1,
    Purple8 = 2,
    Blue8 = 3,
    Cyan8 = 4,
    Green8 = 5,
    Yellow8 = 6,
    White8 = 7,
}

/// `enum BulletColor4`
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BulletColor4 {
    Red4 = 0,
    Blue4 = 1,
    Green4 = 2,
    Yellow4 = 3,
}

/// `enum BulletState`
#[repr(u16)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BulletState {
    Inactive = 0,
    Fired = 1,
    SpawningFast = 2,
    SpawningNormal = 3,
    SpawningSlow = 4,
    Despawning = 5,
}

/// `enum LaserState`
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LaserState {
    StartDelay = 0,
    Active = 1,
    Despawning = 2,
}

/// `enum BulletEffectType` — bit flags on `Bullet::ex_flags` and
/// `EnemyShooter::flags`.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BulletEffectType {
    Speedup = 0x1,
    SpawnEffectShort = 0x2,
    SpawnEffect = 0x4,
    SpawnEffectLong = 0x8,
    Acceleration = 0x10,
    Velocity = 0x20,
    AngleAdd = 0x40,
    AnglePlayer = 0x80,
    AngleSet = 0x100,
    SpawnSound = 0x200,
    BounceTblr = 0x400,
    BounceTlr = 0x800,
}

pub const EX_SPEEDUP: u32 = BulletEffectType::Speedup as u32;
pub const EX_SPAWN_EFFECT_SHORT: u32 = BulletEffectType::SpawnEffectShort as u32;
pub const EX_SPAWN_EFFECT: u32 = BulletEffectType::SpawnEffect as u32;
pub const EX_SPAWN_EFFECT_LONG: u32 = BulletEffectType::SpawnEffectLong as u32;
pub const EX_ACCELERATION: u32 = BulletEffectType::Acceleration as u32;
pub const EX_VELOCITY: u32 = BulletEffectType::Velocity as u32;
pub const EX_ANGLE_ADD: u32 = BulletEffectType::AngleAdd as u32;
pub const EX_ANGLE_PLAYER: u32 = BulletEffectType::AnglePlayer as u32;
pub const EX_ANGLE_SET: u32 = BulletEffectType::AngleSet as u32;
pub const EX_SPAWN_SOUND: u32 = BulletEffectType::SpawnSound as u32;
pub const EX_BOUNCE_TBLR: u32 = BulletEffectType::BounceTblr as u32;
pub const EX_BOUNCE_TLR: u32 = BulletEffectType::BounceTlr as u32;
pub const EX_ANGLE: u32 = EX_ANGLE_ADD | EX_ANGLE_PLAYER | EX_ANGLE_SET;
pub const EX_BOUNCE: u32 = EX_BOUNCE_TBLR | EX_BOUNCE_TLR;

/// `enum LaserFlags`
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaserFlags {
    FadeInOut = 0x1,
    Unused = 0x2,
}
pub const LASER_FLAG_FADE_IN_OUT: u32 = LaserFlags::FadeInOut as u32;
pub const LASER_FLAG_UNUSED: u32 = LaserFlags::Unused as u32;

/// `enum CancelType`
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CancelType {
    Clear = 0,
    Cancel = 1,
}
pub const BULLET_CLEAR: BOOL = CancelType::Clear as BOOL;
pub const BULLET_CANCEL: BOOL = CancelType::Cancel as BOOL;

/// `enum SpawnEffectColors` from `BulletManager.cpp`.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpawnEffectColors {
    White = 0,
    Red = 1,
    Blue = 2,
    Green = 3,
    Yellow = 4,
}
pub const SPAWN_EFFECT_WHITE: i32 = SpawnEffectColors::White as i32;
pub const SPAWN_EFFECT_RED: i32 = SpawnEffectColors::Red as i32;
pub const SPAWN_EFFECT_BLUE: i32 = SpawnEffectColors::Blue as i32;
pub const SPAWN_EFFECT_GREEN: i32 = SpawnEffectColors::Green as i32;
pub const SPAWN_EFFECT_YELLOW: i32 = SpawnEffectColors::Yellow as i32;

/// `struct BulletBase` (0x560 bytes on the original 32-bit build).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
#[derive(Default)]
pub struct BulletBase {
    pub vm: AnmVm,
    pub spawn_effect_fast: AnmVm,
    pub spawn_effect_normal: AnmVm,
    pub spawn_effect_slow: AnmVm,
    pub despawn_effect: AnmVm,
    pub graze_size: D3DXVECTOR3,
    /// Possibly an old width field.
    pub unk_55c: u8,
    pub height: u8,
    pub alignment_padding: [u8; 2],
}

impl BulletBase {
    pub const ZERO: Self = Self {
        vm: AnmVm::ZERO,
        spawn_effect_fast: AnmVm::ZERO,
        spawn_effect_normal: AnmVm::ZERO,
        spawn_effect_slow: AnmVm::ZERO,
        despawn_effect: AnmVm::ZERO,
        graze_size: D3DXVECTOR3::new(0.0, 0.0, 0.0),
        unk_55c: 0,
        height: 0,
        alignment_padding: [0; 2],
    };
}


/// `struct Bullet : BulletBase` (0x5c4 bytes on the original 32-bit build).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Bullet {
    pub base: BulletBase,
    pub pos: D3DXVECTOR3,
    pub velocity: D3DXVECTOR3,
    pub ex_acceleration: D3DXVECTOR3,
    pub speed: f32,
    pub ex_velocity: f32,
    pub ex_speed: f32,
    pub angle: f32,
    pub ex_angular_velocity: f32,
    pub ex_angle: f32,
    pub timer: Timer,
    pub ex_duration: i32,
    pub ex_interval: i32,
    pub ex_count: i32,
    pub ex_count_max: i32,
    pub ex_flags: u16,
    pub color: i16,
    pub unreferenced: [u8; 2],
    pub state: BulletState,
    pub out_of_bounds_time: u16,
    pub unk_5c2: u8,
    pub is_grazed: u8,
}

impl Bullet {
    pub const ZERO: Self = Self {
        base: BulletBase::ZERO,
        pos: D3DXVECTOR3::new(0.0, 0.0, 0.0),
        velocity: D3DXVECTOR3::new(0.0, 0.0, 0.0),
        ex_acceleration: D3DXVECTOR3::new(0.0, 0.0, 0.0),
        speed: 0.0,
        ex_velocity: 0.0,
        ex_speed: 0.0,
        angle: 0.0,
        ex_angular_velocity: 0.0,
        ex_angle: 0.0,
        timer: Timer {
            previous: 0,
            sub_frame: 0.0,
            current: 0,
        },
        ex_duration: 0,
        ex_interval: 0,
        ex_count: 0,
        ex_count_max: 0,
        ex_flags: 0,
        color: 0,
        unreferenced: [0; 2],
        state: BulletState::Inactive,
        out_of_bounds_time: 0,
        unk_5c2: 0,
        is_grazed: 0,
    };
}

impl Default for Bullet {
    fn default() -> Self {
        Self {
            base: BulletBase::default(),
            pos: D3DXVECTOR3::default(),
            velocity: D3DXVECTOR3::default(),
            ex_acceleration: D3DXVECTOR3::default(),
            speed: 0.0,
            ex_velocity: 0.0,
            ex_speed: 0.0,
            angle: 0.0,
            ex_angular_velocity: 0.0,
            ex_angle: 0.0,
            timer: Timer::default(),
            ex_duration: 0,
            ex_interval: 0,
            ex_count: 0,
            ex_count_max: 0,
            ex_flags: 0,
            color: 0,
            unreferenced: [0; 2],
            state: BulletState::Inactive,
            out_of_bounds_time: 0,
            unk_5c2: 0,
            is_grazed: 0,
        }
    }
}

impl std::ops::Deref for Bullet {
    type Target = BulletBase;
    fn deref(&self) -> &Self::Target {
        &self.base
    }
}
impl std::ops::DerefMut for Bullet {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.base
    }
}

/// `struct Laser` (0x270 bytes on the original 32-bit build).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Laser {
    pub vm: AnmVm,
    pub base_glow_vm: AnmVm,
    pub pos: D3DXVECTOR3,
    pub angle: f32,
    pub start_offset: f32,
    pub end_offset: f32,
    pub max_length: f32,
    pub max_width: f32,
    pub speed: f32,
    pub start_time: i32,
    pub hitbox_start_time: i32,
    pub duration: i32,
    pub despawn_duration: i32,
    pub hitbox_end_delay: i32,
    pub in_use: BOOL,
    pub timer: Timer,
    pub flags: u16,
    pub color: i16,
    pub state: LaserState,
    pub alignment_padding: [u8; 3],
}

impl Laser {
    pub const ZERO: Self = Self {
        vm: AnmVm::ZERO,
        base_glow_vm: AnmVm::ZERO,
        pos: D3DXVECTOR3::new(0.0, 0.0, 0.0),
        angle: 0.0,
        start_offset: 0.0,
        end_offset: 0.0,
        max_length: 0.0,
        max_width: 0.0,
        speed: 0.0,
        start_time: 0,
        hitbox_start_time: 0,
        duration: 0,
        despawn_duration: 0,
        hitbox_end_delay: 0,
        in_use: FALSE,
        timer: Timer {
            previous: 0,
            sub_frame: 0.0,
            current: 0,
        },
        flags: 0,
        color: 0,
        state: LaserState::StartDelay,
        alignment_padding: [0; 3],
    };
}

impl Default for Laser {
    fn default() -> Self {
        Self {
            vm: AnmVm::default(),
            base_glow_vm: AnmVm::default(),
            pos: D3DXVECTOR3::default(),
            angle: 0.0,
            start_offset: 0.0,
            end_offset: 0.0,
            max_length: 0.0,
            max_width: 0.0,
            speed: 0.0,
            start_time: 0,
            hitbox_start_time: 0,
            duration: 0,
            despawn_duration: 0,
            hitbox_end_delay: 0,
            in_use: FALSE,
            timer: Timer::default(),
            flags: 0,
            color: 0,
            state: LaserState::StartDelay,
            alignment_padding: [0; 3],
        }
    }
}

/// `struct BulletManager` (0xf5c18 bytes on the original 32-bit build).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct BulletManager {
    pub bullet_templates: [BulletBase; MAX_ENEMY_BULLET_TYPES],
    pub bullets: [Bullet; MAX_ENEMY_BULLETS],
    pub lasers: [Laser; MAX_ENEMY_LASERS],
    pub next_bullet_index: i32,
    pub bullet_count: i32,
    pub time: Timer,
    pub bullet_anm_path: *const c_char,
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<BulletBase>() == 0x560);
#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<Bullet>() == 0x5c4);
#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<Laser>() == 0x270);
#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<BulletManager>() == 0xf5c18);

impl BulletManager {
    pub const ZERO: Self = Self {
        bullet_templates: [BulletBase::ZERO; MAX_ENEMY_BULLET_TYPES],
        bullets: [Bullet::ZERO; MAX_ENEMY_BULLETS],
        lasers: [Laser::ZERO; MAX_ENEMY_LASERS],
        next_bullet_index: 0,
        bullet_count: 0,
        time: Timer {
            previous: 0,
            sub_frame: 0.0,
            current: 0,
        },
        bullet_anm_path: std::ptr::null(),
    };

    /// Allocates `BulletManager` directly on the heap without staging a
    /// ~1 MiB temporary on the caller's stack.
    #[must_use]
    pub fn new_boxed() -> Box<Self> {
        Box::new(Self::ZERO)
    }
}

impl Default for BulletManager {
    fn default() -> Self {
        Self {
            bullet_templates: [BulletBase::default(); MAX_ENEMY_BULLET_TYPES],
            bullets: [Bullet::default(); MAX_ENEMY_BULLETS],
            lasers: [Laser::default(); MAX_ENEMY_LASERS],
            next_bullet_index: 0,
            bullet_count: 0,
            time: Timer::default(),
            bullet_anm_path: std::ptr::null(),
        }
    }
}

/// `struct BulletSpriteInfo` from `BulletManager.cpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BulletSpriteInfo {
    pub bullet: u32,
    pub spawn_effect_fast: u32,
    pub spawn_effect_normal: u32,
    pub spawn_effect_slow: u32,
    pub despawn_effect: u32,
}

/// `g_BulletAnmScripts` — script ids for the ten bullet types.
pub const BULLET_ANM_SCRIPTS: [BulletSpriteInfo; 10] = [
    BulletSpriteInfo {
        bullet: 0x200,
        spawn_effect_fast: 0x20e,
        spawn_effect_normal: 0x20f,
        spawn_effect_slow: 0x210,
        despawn_effect: 0x20b,
    }, // pellet / tiny
    BulletSpriteInfo {
        bullet: 0x201,
        spawn_effect_fast: 0x211,
        spawn_effect_normal: 0x212,
        spawn_effect_slow: 0x213,
        despawn_effect: 0x20c,
    }, // ring ball / small
    BulletSpriteInfo {
        bullet: 0x202,
        spawn_effect_fast: 0x211,
        spawn_effect_normal: 0x212,
        spawn_effect_slow: 0x213,
        despawn_effect: 0x20c,
    }, // rice
    BulletSpriteInfo {
        bullet: 0x203,
        spawn_effect_fast: 0x211,
        spawn_effect_normal: 0x212,
        spawn_effect_slow: 0x213,
        despawn_effect: 0x20c,
    }, // ball
    BulletSpriteInfo {
        bullet: 0x204,
        spawn_effect_fast: 0x211,
        spawn_effect_normal: 0x212,
        spawn_effect_slow: 0x213,
        despawn_effect: 0x20c,
    }, // kunai
    BulletSpriteInfo {
        bullet: 0x205,
        spawn_effect_fast: 0x211,
        spawn_effect_normal: 0x212,
        spawn_effect_slow: 0x213,
        despawn_effect: 0x20c,
    }, // shard
    BulletSpriteInfo {
        bullet: 0x206,
        spawn_effect_fast: 0x214,
        spawn_effect_normal: 0x214,
        spawn_effect_slow: 0x214,
        despawn_effect: 0x20d,
    }, // big ball / large
    BulletSpriteInfo {
        bullet: 0x207,
        spawn_effect_fast: 0x214,
        spawn_effect_normal: 0x214,
        spawn_effect_slow: 0x214,
        despawn_effect: 0x20d,
    }, // fireball
    BulletSpriteInfo {
        bullet: 0x208,
        spawn_effect_fast: 0x214,
        spawn_effect_normal: 0x214,
        spawn_effect_slow: 0x214,
        despawn_effect: 0x20d,
    }, // dagger
    BulletSpriteInfo {
        bullet: 0x29a,
        spawn_effect_fast: 0x29c,
        spawn_effect_normal: 0x29c,
        spawn_effect_slow: 0x29c,
        despawn_effect: 0x29b,
    }, // bubble / huge
];

pub const EFFECTS_COLOR_WITH_TEXTURE_BLENDING: [D3DCOLOR; 28] = [
    0xff000000, 0xff303030, 0xff606060, 0xff500000, 0xff900000, 0xffff2020, 0xff400040, 0xff800080,
    0xffff30ff, 0xff000050, 0xff000090, 0xff2020ff, 0xff203060, 0xff304090, 0xff3080ff, 0xff005000,
    0xff009000, 0xff20ff20, 0xff206000, 0xff409010, 0xff80ff20, 0xff505000, 0xff909000, 0xffffff20,
    0xff603000, 0xff904010, 0xfff08020, 0xffffffff,
];

pub const EFFECTS_COLOR_WITHOUT_TEXTURE_BLENDING: [D3DCOLOR; 28] = [
    0xfff0f0f0, 0xfff0f0f0, 0xffffffff, 0xffffe0e0, 0xffffe0e0, 0xffffe0e0, 0xffffe0ff, 0xffffe0ff,
    0xffffe0ff, 0xffe0e0ff, 0xffe0e0ff, 0xffe0e0ff, 0xffe0ffff, 0xffe0ffff, 0xffe0ffff, 0xffe0ffe0,
    0xffe0ffe0, 0xffe0ffe0, 0xffe0ffe0, 0xffe0ffe0, 0xffe0ffe0, 0xffffffe0, 0xffffffe0, 0xffffffe0,
    0xffffe0e0, 0xffffe0e0, 0xffffe0e0, 0xffffffff,
];

pub const BULLET_SPAWN_EFFECTS_16_COLORS: [i32; 16] = [
    SPAWN_EFFECT_WHITE,
    SPAWN_EFFECT_RED,
    SPAWN_EFFECT_RED,
    SPAWN_EFFECT_RED,
    SPAWN_EFFECT_RED,
    SPAWN_EFFECT_BLUE,
    SPAWN_EFFECT_BLUE,
    SPAWN_EFFECT_BLUE,
    SPAWN_EFFECT_BLUE,
    SPAWN_EFFECT_GREEN,
    SPAWN_EFFECT_GREEN,
    SPAWN_EFFECT_GREEN,
    SPAWN_EFFECT_YELLOW,
    SPAWN_EFFECT_YELLOW,
    SPAWN_EFFECT_YELLOW,
    SPAWN_EFFECT_WHITE,
];

pub const BULLET_SPAWN_EFFECTS_8_COLORS: [i32; 8] = [
    SPAWN_EFFECT_WHITE,
    SPAWN_EFFECT_RED,
    SPAWN_EFFECT_RED,
    SPAWN_EFFECT_BLUE,
    SPAWN_EFFECT_BLUE,
    SPAWN_EFFECT_GREEN,
    SPAWN_EFFECT_YELLOW,
    SPAWN_EFFECT_WHITE,
];

thread_local! {
    /// `g_BulletManager`. Boxed because the original object is ~1 MiB.
    pub static BULLET_MANAGER: std::cell::RefCell<Box<BulletManager>> =
        std::cell::RefCell::new(BulletManager::new_boxed());
    /// `g_BulletManagerCalcChainElem`.
    static CALC_CHAIN_ELEM: std::cell::RefCell<ChainElem> =
        std::cell::RefCell::new(ChainElem::new());
    /// `g_BulletManagerDrawChainElem`.
    static DRAW_CHAIN_ELEM: std::cell::RefCell<ChainElem> =
        std::cell::RefCell::new(ChainElem::new());
}

/// Applies `f` to `g_BulletManager`.
pub fn bullet_manager<R>(f: impl FnOnce(&mut BulletManager) -> R) -> R {
    BULLET_MANAGER.with(|cell| f(cell.borrow_mut().as_mut()))
}

/// `g_EffectsColor` — selects one of the two tint tables.
#[must_use]
pub fn effects_color(index: usize) -> D3DCOLOR {
    let idx = index.min(27);
    let active = EFFECTS_COLOR_TABLE.with(|table| table.get());
        if active == 0 {
            EFFECTS_COLOR_WITH_TEXTURE_BLENDING[idx]
        } else {
            EFFECTS_COLOR_WITHOUT_TEXTURE_BLENDING[idx]
        }
}

fn set_effects_color_table(with_texture_blending: bool) {
    EFFECTS_COLOR_TABLE.with(|table| {
        table.set(if with_texture_blending { 0 } else { 1 });
    });
}

/// The height of an animation's current sprite. The shimmed `SpriteEngine`
/// never sets `AnmVm::sprite`, so this falls back to zero like a null pointer
/// would in the original code.
#[must_use]
pub fn sprite_height(vm: &AnmVm) -> f32 {
    crate::spriteengine::anm_manager::sprite_ref(vm).map_or(0.0, |s| s.height)
}

/// Clamps a bullet colour before indexing one of the colour tables. C++ uses
/// the raw `i16` as an index; clamping avoids a Rust panic on malformed ECL.
#[must_use]
pub fn color_index(color: i16, len: usize) -> usize {
    (color as i32).clamp(0, len.saturating_sub(1) as i32) as usize
}

#[must_use]
fn template_index(sprite: i16) -> usize {
    color_index(sprite, MAX_ENEMY_BULLET_TYPES)
}

/// Mirrors the repeated "pick a spawn-effect sprite by bullet size" block.
fn set_spawn_sprite(vm: &AnmVm, effect: &mut AnmVm, color: i16) {
    let height = sprite_height(vm);
    let sprite = if height <= BULLET_SIZE_SMALL as f32 {
        effect.sprite_id as i32 + BULLET_SPAWN_EFFECTS_16_COLORS[color_index(color, 16)]
    } else if height <= BULLET_SIZE_LARGE as f32 {
        if vm.script_id != 0x207 {
            effect.sprite_id as i32 + BULLET_SPAWN_EFFECTS_8_COLORS[color_index(color, 8)]
        } else {
            effect.sprite_id as i32 + SPAWN_EFFECT_RED
        }
    } else {
        effect.sprite_id as i32 + color as i32
    };
    anm_manager(|mgr| mgr.SetSprite(effect, sprite));
}

impl BulletManager {
    /// `BulletManager::Reset()` — `ZERO_MEMORY(this)`.
    pub fn Reset(&mut self) {
        *self = BulletManager::ZERO;
    }

    /// `u32 BulletManager::SpawnBullet(EnemyShooter *, i32, i32, f32)`.
    pub fn SpawnBullet(
        &mut self,
        bullet_props: &EnemyShooter,
        bullet_idx1: i32,
        bullet_idx2: i32,
        angle: f32,
    ) -> u32 {
        let mut i = 0i32;
        let mut slot = self.next_bullet_index as usize;
        while i < MAX_ENEMY_BULLETS as i32 {
            self.next_bullet_index += 1;
            if self.next_bullet_index >= MAX_ENEMY_BULLETS as i32 {
                self.next_bullet_index = 0;
            }
            if self.bullets[slot].state != BulletState::Inactive {
                slot += 1;
                if self.next_bullet_index == 0 {
                    slot = 0;
                }
            } else {
                break;
            }
            i += 1;
        }
        if i >= MAX_ENEMY_BULLETS as i32 {
            return 1;
        }

        let bullet = &mut self.bullets[slot];
        let mut bullet_angle = 0.0f32;
        let mut bullet_speed = bullet_props.speed1
            - (bullet_props.speed1 - bullet_props.speed2) * bullet_idx2 as f32
                / bullet_props.count2 as f32;

        match BulletAimMode::from_raw(bullet_props.aim_mode as i32) {
            Some(BulletAimMode::FanAimed) | Some(BulletAimMode::Fan) => {
                if bullet_props.count1 & 1 != 0 {
                    bullet_angle += ((bullet_idx1 + 1) / 2) as f32 * bullet_props.angle2;
                } else {
                    bullet_angle +=
                        (bullet_idx1 / 2) as f32 * bullet_props.angle2 + bullet_props.angle2 * 0.5;
                }
                if bullet_idx1 & 1 != 0 {
                    bullet_angle *= -1.0;
                }
                if bullet_props.aim_mode == BulletAimMode::FanAimed as u16 {
                    bullet_angle += angle;
                }
                bullet_angle += bullet_props.angle1;
            }
            Some(BulletAimMode::CircleAimed) => {
                bullet_angle += angle;
                bullet_angle += bullet_idx1 as f32 * ZUN_2PI / bullet_props.count1 as f32;
                bullet_angle += bullet_idx2 as f32 * bullet_props.angle2 + bullet_props.angle1;
            }
            Some(BulletAimMode::Circle) => {
                bullet_angle += bullet_idx1 as f32 * ZUN_2PI / bullet_props.count1 as f32;
                bullet_angle += bullet_idx2 as f32 * bullet_props.angle2 + bullet_props.angle1;
            }
            Some(BulletAimMode::OffsetCircleAimed) => {
                bullet_angle += angle;
                bullet_angle += ZUN_PI / bullet_props.count1 as f32;
                bullet_angle += bullet_idx1 as f32 * ZUN_2PI / bullet_props.count1 as f32;
                bullet_angle += bullet_props.angle1;
            }
            Some(BulletAimMode::OffsetCircle) => {
                bullet_angle += ZUN_PI / bullet_props.count1 as f32;
                bullet_angle += bullet_idx1 as f32 * ZUN_2PI / bullet_props.count1 as f32;
                bullet_angle += bullet_props.angle1;
            }
            Some(BulletAimMode::RandomAngle) => {
                bullet_angle = with_rng(|rng| {
                    rng.get_random_f32_in_range(bullet_props.angle1 - bullet_props.angle2)
                }) + bullet_props.angle2;
            }
            Some(BulletAimMode::RandomSpeed) => {
                bullet_speed = with_rng(|rng| {
                    rng.get_random_f32_in_range(bullet_props.speed1 - bullet_props.speed2)
                }) + bullet_props.speed2;
                bullet_angle += bullet_idx1 as f32 * ZUN_2PI / bullet_props.count1 as f32;
                bullet_angle += bullet_idx2 as f32 * bullet_props.angle2 + bullet_props.angle1;
            }
            Some(BulletAimMode::Random) => {
                bullet_angle = with_rng(|rng| {
                    rng.get_random_f32_in_range(bullet_props.angle1 - bullet_props.angle2)
                }) + bullet_props.angle2;
                bullet_speed = with_rng(|rng| {
                    rng.get_random_f32_in_range(bullet_props.speed1 - bullet_props.speed2)
                }) + bullet_props.speed2;
            }
            None => {}
        }

        bullet.state = BulletState::Fired;
        bullet.unk_5c2 = 1;
        bullet.speed = bullet_speed;
        bullet.angle = reduce_angle(bullet_angle);
        bullet.pos = bullet_props.position;
        bullet.pos.z = 0.1;
        // 1.02h: normalize the angle before building the velocity vector.
        sincosmul(&mut bullet.velocity, bullet.angle, bullet_speed);
        bullet.ex_flags = bullet_props.flags as u16;
        bullet.color = bullet_props.color;
        bullet.vm = self.bullet_templates[template_index(bullet_props.sprite)].vm;
        bullet.despawn_effect =
            self.bullet_templates[template_index(bullet_props.sprite)].despawn_effect;
        bullet.graze_size = self.bullet_templates[template_index(bullet_props.sprite)].graze_size;
        bullet.unk_55c = self.bullet_templates[template_index(bullet_props.sprite)].unk_55c;
        bullet.height = self.bullet_templates[template_index(bullet_props.sprite)].height;

        // Copy the bullet VM so `set_spawn_sprite` can read it without
        // overlapping the mutable borrow of one of the effect VMs.
        let vm_copy = bullet.vm;
        let color = bullet.color;
        if bullet.ex_flags as u32 & EX_SPAWN_EFFECT_SHORT != 0 {
            bullet.spawn_effect_fast =
                self.bullet_templates[template_index(bullet_props.sprite)].spawn_effect_fast;
            set_spawn_sprite(&vm_copy, &mut bullet.spawn_effect_fast, color);
            bullet.state = BulletState::SpawningFast;
        } else if bullet.ex_flags as u32 & EX_SPAWN_EFFECT != 0 {
            bullet.spawn_effect_normal =
                self.bullet_templates[template_index(bullet_props.sprite)].spawn_effect_normal;
            set_spawn_sprite(&vm_copy, &mut bullet.spawn_effect_normal, color);
            bullet.state = BulletState::SpawningNormal;
        } else if bullet.ex_flags as u32 & EX_SPAWN_EFFECT_LONG != 0 {
            bullet.spawn_effect_slow =
                self.bullet_templates[template_index(bullet_props.sprite)].spawn_effect_slow;
            set_spawn_sprite(&vm_copy, &mut bullet.spawn_effect_slow, color);
            bullet.state = BulletState::SpawningSlow;
        }

        anm_manager(|mgr| {
            let sprite = bullet.vm.sprite_id as i32 + bullet.color as i32;
            mgr.SetSprite(&mut bullet.vm, sprite);
            let despawn_sprite = bullet.despawn_effect.sprite_id as i32 + bullet.color as i32;
            let height = sprite_height(&bullet.vm);
            let despawn_sprite = if height <= BULLET_SIZE_SMALL as f32 {
                despawn_sprite - bullet.color as i32
                    + BULLET_SPAWN_EFFECTS_16_COLORS[color_index(bullet.color, 16)]
            } else if height <= BULLET_SIZE_LARGE as f32 {
                if bullet.vm.script_id != 0x207 {
                    despawn_sprite - bullet.color as i32
                        + BULLET_SPAWN_EFFECTS_8_COLORS[color_index(bullet.color, 8)]
                } else {
                    despawn_sprite - bullet.color as i32 + SPAWN_EFFECT_RED
                }
            } else {
                despawn_sprite
            };
            mgr.SetSprite(&mut bullet.despawn_effect, despawn_sprite);
        });

        if bullet.ex_flags as u32 & EX_ACCELERATION != 0 {
            if bullet_props.ex_floats[1] <= -999.0 {
                sincosmul(
                    &mut bullet.ex_acceleration,
                    bullet_angle,
                    bullet_props.ex_floats[0],
                );
            } else {
                sincosmul(
                    &mut bullet.ex_acceleration,
                    bullet_props.ex_floats[1],
                    bullet_props.ex_floats[0],
                );
            }
            bullet.ex_duration = if bullet_props.ex_ints[0] > 0 {
                bullet_props.ex_ints[0]
            } else {
                99999
            };
            bullet.ex_acceleration.z = 0.0;
        } else if bullet.ex_flags as u32 & EX_VELOCITY != 0 {
            bullet.ex_velocity = bullet_props.ex_floats[0];
            bullet.ex_angular_velocity = bullet_props.ex_floats[1];
            bullet.ex_duration = bullet_props.ex_ints[0];
        }

        if bullet.ex_flags as u32 & EX_ANGLE != 0 {
            bullet.ex_angle = bullet_props.ex_floats[0];
            bullet.ex_speed = if bullet_props.ex_floats[1] >= 0.0 {
                bullet_props.ex_floats[1]
            } else {
                bullet_speed
            };
            bullet.ex_interval = bullet_props.ex_ints[0];
            bullet.ex_count_max = bullet_props.ex_ints[1];
            bullet.ex_count = 0;
        }

        if bullet.ex_flags as u32 & EX_BOUNCE != 0 {
            bullet.ex_speed = if bullet_props.ex_floats[0] >= 0.0 {
                bullet_props.ex_floats[0]
            } else {
                bullet_speed
            };
            bullet.ex_count_max = bullet_props.ex_ints[0];
            bullet.ex_count = 0;
        }
        0
    }

    /// `ZunResult BulletManager::FirePattern(EnemyShooter *)`.
    pub fn FirePattern(&mut self, bullet_props: &EnemyShooter) -> ZunResult {
        let angle = player(|p| p.AngleTo(&bullet_props.position));
        'outer: for idx1 in 0..bullet_props.count2 as i32 {
            for idx2 in 0..bullet_props.count1 as i32 {
                if self.SpawnBullet(bullet_props, idx2, idx1, angle) != 0 {
                    break 'outer;
                }
            }
        }
        if bullet_props.flags & EX_SPAWN_SOUND != 0 {
            sound_player(|s| s.QueueSound(bullet_props.shoot_sfx, 0));
        }
        ZunResult::ZunSuccess
    }

    /// `Laser *BulletManager::SpawnLaser(EnemyShooter *)`.
    pub fn SpawnLaser(&mut self, bullet_props: &EnemyShooter) -> usize {
        for (idx, laser) in self.lasers.iter_mut().enumerate() {
            if laser.in_use != FALSE {
                continue;
            }
            let script = bullet_props.sprite as i32 + 0x209; // ANM_SCRIPT_BULLET_LINE_LASER
            let glow = BULLET_SPAWN_EFFECTS_16_COLORS[color_index(bullet_props.color, 16)]
                + ANM_SPRITE_BULLET_SPAWN_BIG_BALL;
            anm_manager(|mgr| {
                mgr.SetScript(&mut laser.vm, script);
                let sprite = laser.vm.sprite_id as i32 + bullet_props.color as i32;
                mgr.SetSprite(&mut laser.vm, sprite);
                mgr.SetNewSprite(&mut laser.base_glow_vm, glow);
            });
            laser.base_glow_vm.flags.set_blend_mode_bit(true);
            laser.pos = bullet_props.position;
            laser.color = bullet_props.color;
            laser.in_use = TRUE;
            laser.angle = bullet_props.angle1;
            if bullet_props.aim_mode == LaserAimMode::Aimed as u16 {
                let aimed = player(|p| p.AngleTo(&bullet_props.position));
                laser.angle += aimed;
            }
            laser.flags = bullet_props.flags as u16;
            laser.timer.set(0);
            laser.start_offset = bullet_props.start_offset();
            laser.end_offset = bullet_props.end_offset();
            laser.max_length = bullet_props.max_length();
            laser.max_width = bullet_props.max_width();
            laser.speed = bullet_props.speed1;
            laser.start_time = bullet_props.start_time();
            laser.duration = bullet_props.duration();
            laser.despawn_duration = bullet_props.despawn_duration();
            laser.hitbox_start_time = bullet_props.hitbox_start_time();
            laser.hitbox_end_delay = bullet_props.hitbox_end_delay();
            laser.state = if laser.start_time == 0 {
                LaserState::Active
            } else {
                LaserState::StartDelay
            };
            return idx + 1;
        }
        // The original returns a pointer one past the end (a non-null dummy)
        // when every slot is occupied. Handles are 1-based and 0 means null,
        // so the dummy must not collide with the last valid handle.
        self.lasers.len() + 1
    }

    /// `void BulletManager::ClearAll(BOOL spawnCancelItems)`.
    pub fn ClearAll(&mut self, spawn_cancel_items: BOOL) {
        despawn_bullets_impl(&mut self.bullets, &mut self.lasers, spawn_cancel_items);
    }

    /// `void BulletManager::ClearAllToItems()`.
    pub fn ClearAllToItems(&mut self) {
        self.ClearAll(BULLET_CANCEL);
    }

    /// `i32 BulletManager::ClearAllWithBonus(i32, BOOL)`.
    pub fn ClearAllWithBonus(
        &mut self,
        max_bonus_score: i32,
        spawn_cancel_items: BOOL,
    ) -> i32 {
        despawn_bullets_for_score_impl(
            &mut self.bullets,
            &mut self.lasers,
            max_bonus_score,
            spawn_cancel_items,
        )
    }

    /// `ChainCallbackResult BulletManager_OnUpdate(BulletManager *)`.
    pub fn OnUpdate(&mut self) -> ChainCallbackResult {
        if game_manager(|g| g.is_time_stopped) != 0 {
            return ChainCallbackResult::Continue;
        }
        self.bullet_count = 0;
        let mut active_count = 0i32;

        for cur in &mut self.bullets {
            if cur.state == BulletState::Inactive {
                continue;
            }
            active_count += 1;
            let mut spawn_done = false;
            match cur.state {
                BulletState::SpawningFast => {
                    cur.pos += cur.velocity / 2.0 * game_speed();
                    if anm_manager(|mgr| mgr.RunAnm(&mut cur.spawn_effect_fast)) != SCRIPT_RUNNING {
                        spawn_done = true;
                    }
                }
                BulletState::SpawningNormal => {
                    cur.pos += cur.velocity / 2.5 * game_speed();
                    if anm_manager(|mgr| mgr.RunAnm(&mut cur.spawn_effect_normal)) != SCRIPT_RUNNING
                    {
                        spawn_done = true;
                    }
                }
                BulletState::SpawningSlow => {
                    cur.pos += cur.velocity / 3.0 * game_speed();
                    if anm_manager(|mgr| mgr.RunAnm(&mut cur.spawn_effect_slow)) != SCRIPT_RUNNING {
                        spawn_done = true;
                    }
                }
                _ => {}
            }
            if spawn_done {
                cur.state = BulletState::Fired;
                cur.timer.set(0);
            }

            if cur.state == BulletState::Fired {
                if cur.ex_flags != 0 {
                    let flags = cur.ex_flags as u32;
                    if flags & EX_SPEEDUP != 0 {
                        if cur.timer.current <= 16 {
                            let speed = ramp_down(5.0, cur.timer.as_float(), 16.0);
                            sincosmul(&mut cur.velocity, cur.angle, speed + cur.speed);
                        } else {
                            cur.ex_flags ^= EX_SPEEDUP as u16;
                        }
                    } else if flags & EX_ACCELERATION != 0 {
                        if cur.timer.current >= cur.ex_duration {
                            cur.ex_flags &= !(EX_ACCELERATION as u16);
                        } else {
                            cur.velocity += cur.ex_acceleration * game_speed();
                            cur.angle = cur.velocity.y.atan2(cur.velocity.x);
                        }
                    } else if flags & EX_VELOCITY != 0 {
                        if cur.timer.current >= cur.ex_duration {
                            cur.ex_flags &= !(EX_VELOCITY as u16);
                        } else {
                            cur.angle =
                                reduce_angle_add(cur.angle, cur.ex_angular_velocity * game_speed());
                            cur.speed += cur.ex_velocity * game_speed();
                            sincosmul(&mut cur.velocity, cur.angle, cur.speed);
                        }
                    }

                    let flags = cur.ex_flags as u32;
                    if flags & EX_ANGLE_ADD != 0 {
                        apply_angle_change(cur, AngleChangeKind::Add);
                    } else if flags & EX_ANGLE_SET != 0 {
                        apply_angle_change(cur, AngleChangeKind::Set);
                    } else if flags & EX_ANGLE_PLAYER != 0 {
                        apply_angle_change(cur, AngleChangeKind::Player);
                    } else if flags & EX_BOUNCE_TBLR != 0 {
                        apply_bounce(cur, true);
                    } else if flags & EX_BOUNCE_TLR != 0 {
                        apply_bounce(cur, false);
                    }
                }

                cur.pos += cur.velocity * game_speed();
                let in_bounds = game_manager(|g| {
                    g.IsInPlayArea(
                        cur.pos.x,
                        cur.pos.y,
                        sprite_width(&cur.vm),
                        sprite_height(&cur.vm),
                    )
                });
                if in_bounds == FALSE {
                    let flags = cur.ex_flags as u32;
                    let may_return = flags & EX_ANGLE_ADD != 0
                        || flags & EX_ANGLE_SET != 0
                        || flags & EX_ANGLE_PLAYER != 0
                        || flags & EX_BOUNCE_TBLR != 0
                        || flags & EX_BOUNCE_TLR != 0;
                    if !may_return && cur.out_of_bounds_time == 0 {
                        *cur = Bullet::ZERO; // C++ `ZERO_MEMORY(curBullet)`
                        continue;
                    } else {
                        cur.out_of_bounds_time += 1;
                        if cur.out_of_bounds_time >= 256 {
                            *cur = Bullet::ZERO; // C++ `ZERO_MEMORY(curBullet)`
                            continue;
                        }
                    }
                } else {
                    cur.out_of_bounds_time = 0;
                }

                if cur.is_grazed == 0 {
                    let check = player(|p| p.CheckGraze(&cur.pos, &cur.graze_size)) as i32;
                    if check == GRAZE_TRUE {
                        cur.is_grazed = TRUE as u8;
                    } else if check == CANCELED_BY_BOMB {
                        cur.state = BulletState::Despawning;
                        item_manager(|mgr| mgr.SpawnItem(&cur.pos, ITEM_STAR, ITEM_STATE_MAGNETED));
                    }
                }
                if cur.is_grazed != 0 {
                    let check = player(|p| p.CheckHit(&cur.pos, &cur.graze_size)) as i32;
                    if check != COLLISION_NONE {
                        cur.state = BulletState::Despawning;
                        if check == COLLISION_GRAZE {
                            item_manager(|mgr| {
                                mgr.SpawnItem(&cur.pos, ITEM_STAR, ITEM_STATE_MAGNETED)
                            });
                        }
                    }
                }
                anm_manager(|mgr| mgr.RunAnm(&mut cur.vm));
            } else if cur.state == BulletState::Despawning {
                cur.pos += cur.velocity / 2.0 * game_speed();
                if anm_manager(|mgr| mgr.RunAnm(&mut cur.despawn_effect)) != SCRIPT_RUNNING {
                    *cur = Bullet::ZERO; // C++ `ZERO_MEMORY(curBullet)`
                    continue;
                }
            }
            cur.timer.tick();
        }
        self.bullet_count = active_count;

        for i in 0..MAX_ENEMY_LASERS {
            self.update_laser(i);
        }
        self.time.tick();
        ChainCallbackResult::Continue
    }

    fn update_laser(&mut self, i: usize) {
        const LASER_GRAZE_RATE: i32 = 12;
        let cur = &mut self.lasers[i];
        if cur.in_use == FALSE {
            return;
        }
        cur.end_offset += cur.speed * game_speed();
        if cur.max_length < laser_length(cur) {
            cur.start_offset = cur.end_offset - cur.max_length;
        }
        if cur.start_offset < 0.0 {
            cur.start_offset = 0.0;
        }

        let mut laser_size = D3DXVECTOR3 {
            x: laser_length(cur),
            y: cur.max_width / 2.0,
            ..Default::default()
        };
        let laser_center = D3DXVECTOR3 {
            x: cur.pos.x + (cur.start_offset + laser_length(cur) / 2.0),
            y: cur.pos.y,
            ..Default::default()
        };
        cur.vm.scale_x = cur.max_width / sprite_width(&cur.vm);
        let mut size = laser_length(cur);
        cur.vm.scale_y = size / sprite_height(&cur.vm);
        cur.vm.rotation.z = ZUN_HALF_PI - cur.angle;

        if cur.state == LaserState::StartDelay {
            if cur.flags as u32 & LASER_FLAG_FADE_IN_OUT != 0 {
                let mut laser_alpha =
                    ramp_up(255.0, cur.timer.as_float(), cur.start_time as f32) as i32;
                if laser_alpha > 255 {
                    laser_alpha = 255;
                }
                // BUG: overwrites the whole colour, not just alpha.
                cur.vm.color = (laser_alpha as u32) << crate::core::COLOR_ALPHA_SHIFT;
            } else {
                let res = cur.start_time.min(30);
                size = if cur.start_time - res < cur.timer.current {
                    ramp_up(
                        cur.max_width,
                        cur.timer.as_float(),
                        cur.start_time as f32,
                    )
                } else {
                    1.2
                };
                cur.vm.scale_x = size / 16.0;
                laser_size.x = size / 2.0;
            }
            if cur.timer.current >= cur.hitbox_start_time {
                player(|p| {
                    let _ = p.CheckLaserHit(
                        &laser_center,
                        &laser_size,
                        &cur.pos,
                        cur.angle,
                        (cur.timer.current % LASER_GRAZE_RATE == 0) as BOOL,
                    );
                });
            }
            if cur.timer.current < cur.start_time {
                finish_laser_frame(cur);
                return;
            }
            cur.timer.set(0);
            cur.state = LaserState::Active;
        }

        if cur.state == LaserState::Active {
            player(|p| {
                let _ = p.CheckLaserHit(
                    &laser_center,
                    &laser_size,
                    &cur.pos,
                    cur.angle,
                    (cur.timer.current % LASER_GRAZE_RATE == 0) as BOOL,
                );
            });
            if cur.timer.current < cur.duration {
                finish_laser_frame(cur);
                return;
            }
            cur.timer.set(0);
            cur.state = LaserState::Despawning;
            if cur.despawn_duration == 0 {
                cur.in_use = FALSE;
                return;
            }
        }

        if cur.state == LaserState::Despawning {
            if cur.flags as u32 & LASER_FLAG_FADE_IN_OUT != 0 {
                let mut laser_alpha =
                    ramp_up(255.0, cur.timer.as_float(), cur.start_time as f32) as i32;
                if laser_alpha > 255 {
                    laser_alpha = 255;
                }
                cur.vm.color = (laser_alpha as u32) << crate::core::COLOR_ALPHA_SHIFT;
            } else if cur.despawn_duration > 0 {
                size = ramp_down(
                    cur.max_width,
                    cur.timer.as_float(),
                    cur.despawn_duration as f32,
                );
                cur.vm.scale_x = size / 16.0;
                laser_size.x = size / 2.0;
            }
            if cur.timer.current < cur.hitbox_end_delay {
                player(|p| {
                    let _ = p.CheckLaserHit(
                        &laser_center,
                        &laser_size,
                        &cur.pos,
                        cur.angle,
                        (cur.timer.current % LASER_GRAZE_RATE == 0) as BOOL,
                    );
                });
            }
            if cur.timer.current < cur.despawn_duration {
                finish_laser_frame(cur);
                return;
            }
            cur.in_use = FALSE;
            return;
        }

        finish_laser_frame(cur);
    }

    /// `ChainCallbackResult BulletManager_OnDraw(BulletManager *)`.
    pub fn OnDraw(&mut self) -> ChainCallbackResult {
        supervisor(|s| {
            s.d3d_device.SetRenderState(
                crate::system::shims::D3DRS_ZFUNC,
                crate::system::shims::D3DCMP_ALWAYS,
            )
        });
        for cur in &mut self.lasers {
            if cur.in_use == FALSE {
                continue;
            }
            let (mut sine, mut cosine) = (0.0f32, 0.0f32);
            fsincos_wrapper(&mut sine, &mut cosine, cur.angle);
            let laser_center_offset = laser_length(cur) / 2.0 + cur.start_offset;
            cur.vm.pos.x = cosine * laser_center_offset + cur.pos.x;
            cur.vm.pos.y = sine * laser_center_offset + cur.pos.y;
            cur.vm.pos.z = 0.0;
            cur.color = color_combine_alpha(COLOR_WHITE, cur.color as u32) as i16;
            anm_manager(|mgr| mgr.Draw3DRotated(&cur.vm));

            if cur.start_offset < 16.0 || cur.speed == 0.0 {
                cur.base_glow_vm.pos.x = cosine * cur.start_offset + cur.pos.x;
                cur.base_glow_vm.pos.y = sine * cur.start_offset + cur.pos.y;
                cur.base_glow_vm.pos.z = 0.0;
                cur.base_glow_vm.color = color_set_alpha(cur.vm.color, 0xff);
                cur.base_glow_vm.flags.set_color_op_bit(true);
                let mut scale = (cur.max_width / 10.0) * ((16.0 - cur.start_offset) / 16.0);
                if scale < 0.0 {
                    scale = cur.max_width / 10.0;
                }
                cur.base_glow_vm.scale_x = scale;
                cur.base_glow_vm.scale_y = scale;
                anm_manager(|mgr| mgr.Draw3DRotated(&cur.base_glow_vm));
            }
        }
        item_manager(|mgr| mgr.DrawItems());

        if HasD3dHardwareVertexProcessing() {
            for b in &mut self.bullets {
                if b.state != BulletState::Inactive && b.height > BULLET_SIZE_SMALL {
                    DrawBullet(b);
                }
            }
            for b in &mut self.bullets {
                if b.state != BulletState::Inactive
                    && b.height == BULLET_SIZE_SMALL
                    && (b.vm.script_id == 0x201 || b.vm.script_id == 0x203)
                {
                    DrawBullet(b);
                }
            }
            for b in &mut self.bullets {
                if b.state != BulletState::Inactive
                    && b.height == BULLET_SIZE_SMALL
                    && b.vm.script_id != 0x201
                    && b.vm.script_id != 0x203
                {
                    DrawBullet(b);
                }
            }
            for b in &mut self.bullets {
                if b.state != BulletState::Inactive && b.height == BULLET_SIZE_TINY {
                    DrawBullet(b);
                }
            }
        } else {
            for b in &mut self.bullets {
                if b.state != BulletState::Inactive && b.height > BULLET_SIZE_SMALL {
                    DrawBulletNoHwVertex(b);
                }
            }
            for b in &mut self.bullets {
                if b.state != BulletState::Inactive
                    && b.height == BULLET_SIZE_SMALL
                    && (b.vm.script_id == 0x201 || b.vm.script_id == 0x203)
                {
                    DrawBulletNoHwVertex(b);
                }
            }
            for b in &mut self.bullets {
                if b.state != BulletState::Inactive
                    && b.height == BULLET_SIZE_SMALL
                    && b.vm.script_id != 0x201
                    && b.vm.script_id != 0x203
                {
                    DrawBulletNoHwVertex(b);
                }
            }
            for b in &mut self.bullets {
                if b.state != BulletState::Inactive && b.height == BULLET_SIZE_TINY {
                    DrawBulletNoHwVertex(b);
                }
            }
        }
        supervisor(|s| {
            s.d3d_device.SetRenderState(
                crate::system::shims::D3DRS_ZFUNC,
                crate::system::shims::D3DCMP_LESSEQUAL,
            )
        });
        ChainCallbackResult::Continue
    }
}

#[derive(Clone, Copy)]
enum AngleChangeKind {
    Add,
    Set,
    Player,
}

fn apply_angle_change(bullet: &mut Bullet, kind: AngleChangeKind) {
    let flags = bullet.ex_flags as u32;
    let interval = bullet.ex_interval;
    let count = bullet.ex_count;
    if bullet.timer.current >= interval * (count + 1) {
        bullet.ex_count += 1;
        let flag = match kind {
            AngleChangeKind::Add => EX_ANGLE_ADD,
            AngleChangeKind::Set => EX_ANGLE_SET,
            AngleChangeKind::Player => EX_ANGLE_PLAYER,
        };
        if bullet.ex_count >= bullet.ex_count_max {
            bullet.ex_flags &= !(flag as u16);
        }
        bullet.angle = match kind {
            AngleChangeKind::Add => bullet.angle + bullet.ex_angle,
            AngleChangeKind::Set => bullet.ex_angle,
            AngleChangeKind::Player => {
                let aimed = player(|p| p.AngleTo(&bullet.pos));
                aimed + bullet.ex_angle
            }
        };
        bullet.speed = bullet.ex_speed;
        sincosmul(&mut bullet.velocity, bullet.angle, bullet.speed);
    } else {
        let speed = ramp_down(
            bullet.speed,
            bullet.timer.as_float() - (interval * count) as f32,
            interval as f32,
        );
        sincosmul(&mut bullet.velocity, bullet.angle, speed);
    }
    let _ = flags;
}

fn apply_bounce(bullet: &mut Bullet, top_left_right_bottom: bool) {
    let in_bounds = game_manager(|g| {
        g.IsInPlayArea(
            bullet.pos.x,
            bullet.pos.y,
            sprite_width(&bullet.vm),
            sprite_height(&bullet.vm),
        )
    });
    if in_bounds != FALSE {
        return;
    }
    if bullet.pos.x < GAME_REGION_LEFT || bullet.pos.x >= GAME_REGION_RIGHT {
        bullet.angle = reduce_angle(-bullet.angle - ZUN_PI);
    }
    if bullet.pos.y < GAME_REGION_TOP
        || (top_left_right_bottom && bullet.pos.y >= GAME_REGION_BOTTOM)
    {
        bullet.angle = -bullet.angle;
    }
    bullet.speed = bullet.ex_speed;
    sincosmul(&mut bullet.velocity, bullet.angle, bullet.speed);
    bullet.ex_count += 1;
    let flag = if top_left_right_bottom {
        EX_BOUNCE_TBLR
    } else {
        EX_BOUNCE_TLR
    };
    if bullet.ex_count >= bullet.ex_count_max {
        bullet.ex_flags &= !(flag as u16);
    }
}

fn laser_length(laser: &Laser) -> f32 {
    laser.end_offset - laser.start_offset
}

/// Shared tail of the C++ `BulletManager_OnUpdate` laser loop: the
/// out-of-bounds despawn check runs every frame a live laser remains in its
/// current state, followed by `timer++` and `RunAnm`.
fn finish_laser_frame(laser: &mut Laser) {
    // BUG(?): compares a screen coordinate with GAME_WINDOW_WIDTH; the
    // game region is much narrower, so this rarely triggers.
    if laser.start_offset >= GAME_WINDOW_WIDTH as f32 {
        laser.in_use = FALSE;
    }
    laser.timer.tick();
    anm_manager(|mgr| mgr.RunAnm(&mut laser.vm));
}

#[must_use]
pub fn sprite_width(vm: &AnmVm) -> f32 {
    crate::spriteengine::anm_manager::sprite_ref(vm).map_or(0.0, |s| s.width)
}

fn draw_vm_for_state(bullet: &mut Bullet) -> &mut AnmVm {
    match bullet.state {
        BulletState::SpawningFast => &mut bullet.spawn_effect_fast,
        BulletState::SpawningNormal => &mut bullet.spawn_effect_normal,
        BulletState::SpawningSlow => &mut bullet.spawn_effect_slow,
        BulletState::Despawning => &mut bullet.despawn_effect,
        _ => &mut bullet.vm,
    }
}

fn DrawBullet(bullet: &mut Bullet) {
    let pos = bullet.pos;
    let angle = bullet.angle;
    let anmVm = draw_vm_for_state(bullet);
    anmVm.pos.x = pos.x;
    anmVm.pos.y = pos.y;
    anmVm.pos.z = 0.0;
    anmVm.color = color_combine_alpha(COLOR_WHITE, anmVm.color);
    if anmVm.auto_rotate != AnmAutoRotate::AnmAutoRotateOff as i16 {
        anmVm.rotation.z = ZUN_HALF_PI - angle;
    }
    anm_manager(|mgr| mgr.Draw3D(anmVm));
}

fn DrawBulletNoHwVertex(bullet: &mut Bullet) {
    let pos = bullet.pos;
    let angle = bullet.angle;
    let anmVm = draw_vm_for_state(bullet);
    let region = game_manager(|g| g.game_region_position);
    anmVm.pos.x = region.x + pos.x;
    anmVm.pos.y = region.y + pos.y;
    anmVm.pos.z = 0.0;
    anmVm.color = color_combine_alpha(COLOR_WHITE, anmVm.color);
    if anmVm.auto_rotate != AnmAutoRotate::AnmAutoRotateOff as i16 {
        anmVm.rotation.z = ZUN_HALF_PI - angle;
    }
    anm_manager(|mgr| mgr.Draw2DRotated(anmVm));
}

fn despawn_bullets_impl(
    bullets: &mut [Bullet; MAX_ENEMY_BULLETS],
    lasers: &mut [Laser; MAX_ENEMY_LASERS],
    spawn_cancel_items: BOOL,
) {
    for bullet in bullets.iter_mut() {
        if bullet.state == BulletState::Inactive || bullet.state == BulletState::Despawning {
            continue;
        }
        if spawn_cancel_items != FALSE {
            item_manager(|mgr| mgr.SpawnItem(&bullet.pos, ITEM_STAR, ITEM_STATE_MAGNETED));
            *bullet = Bullet::ZERO; // C++ `ZERO_MEMORY(bullet)`
        } else {
            bullet.state = BulletState::Despawning;
        }
    }
    for laser in lasers.iter_mut() {
        if laser.in_use == FALSE {
            continue;
        }
        if laser.state < LaserState::Despawning {
            laser.state = LaserState::Despawning;
            laser.timer.set(0);
            if spawn_cancel_items != FALSE {
                let mut offset = laser.start_offset;
                let (mut sine, mut cosine) = (0.0f32, 0.0f32);
                fsincos_wrapper(&mut sine, &mut cosine, laser.angle);
                while laser.end_offset > offset {
                    let item_pos = D3DXVECTOR3::new(
                        cosine * offset + laser.pos.x,
                        sine * offset + laser.pos.y,
                        0.0,
                    );
                    item_manager(|mgr| mgr.SpawnItem(&item_pos, ITEM_STAR, ITEM_STATE_MAGNETED));
                    offset += 32.0;
                }
            }
        }
        laser.hitbox_end_delay = 0;
    }
}

fn despawn_bullets_for_score_impl(
    bullets: &mut [Bullet; MAX_ENEMY_BULLETS],
    lasers: &mut [Laser; MAX_ENEMY_LASERS],
    max_bonus_score: i32,
    spawn_cancel_items: BOOL,
) -> i32 {
    let mut total_bonus_score = 0;
    let mut bullet_score = 2000;
    for bullet in bullets.iter_mut() {
        if bullet.state == BulletState::Inactive {
            continue;
        }
        if spawn_cancel_items != FALSE {
            item_manager(|mgr| mgr.SpawnItem(&bullet.pos, ITEM_STAR, ITEM_STATE_MAGNETED));
        }
        ascii_manager(|mgr| {
            mgr.AddPopup(
                &bullet.pos,
                bullet_score,
                if bullet_score >= max_bonus_score {
                    COLOR_YELLOW
                } else {
                    COLOR_WHITE
                },
            );
        });
        total_bonus_score += bullet_score;
        bullet_score += 10;
        if bullet_score > max_bonus_score {
            bullet_score = max_bonus_score;
        }
        bullet.state = BulletState::Despawning;
    }
    for laser in lasers.iter_mut() {
        if laser.in_use == FALSE {
            continue;
        }
        if laser.state < LaserState::Despawning {
            laser.state = LaserState::Despawning;
            laser.timer.set(0);
            if spawn_cancel_items != FALSE {
                // 1.02h: spawn an extra item at the laser origin before the
                // items spaced along its length.
                item_manager(|mgr| mgr.SpawnItem(&laser.pos, ITEM_STAR, ITEM_STATE_MAGNETED));
                let mut offset = laser.start_offset;
                let (mut sine, mut cosine) = (0.0f32, 0.0f32);
                fsincos_wrapper(&mut sine, &mut cosine, laser.angle);
                while laser.end_offset > offset {
                    let item_pos = D3DXVECTOR3::new(
                        cosine * offset + laser.pos.x,
                        sine * offset + laser.pos.y,
                        0.0,
                    );
                    item_manager(|mgr| mgr.SpawnItem(&item_pos, ITEM_STAR, ITEM_STATE_MAGNETED));
                    offset += 32.0;
                }
            }
        }
        laser.hitbox_end_delay = 0;
    }
    game_manager(|g| g.AddScore(total_bonus_score));
    if total_bonus_score != 0 {
        gui(|g| g.ShowBonusPopup(total_bonus_score));
    }
    total_bonus_score
}

// ---------------------------------------------------------------------------
// Bullet access helpers.
// ---------------------------------------------------------------------------

pub fn with_laser<R>(handle: usize, f: impl FnOnce(&mut Laser) -> R) -> Option<R> {
    let idx = handle.checked_sub(1)?;
    bullet_manager(|mgr| mgr.lasers.get_mut(idx).map(f))
}

// ---------------------------------------------------------------------------
// Chain registration
// ---------------------------------------------------------------------------

extern "C" fn on_update(_arg: *mut c_void) -> ChainCallbackResult {
    if game_manager(|g| g.is_time_stopped) != 0 {
        return ChainCallbackResult::Continue;
    }
    crate::item::on_update_global();
    bullet_manager(|mgr| mgr.OnUpdate())
}

extern "C" fn on_draw(_arg: *mut c_void) -> ChainCallbackResult {
    bullet_manager(|mgr| mgr.OnDraw())
}

extern "C" fn added_callback(_arg: *mut c_void) -> ZunResult {
    if IsNotLoadingNextStage() {
        let loaded = anm_manager(|mgr| {
            if mgr.LoadAnm(6, "data/etama3.anm", ANM_OFFSET_BULLET3_VALUE) != ZunResult::ZunSuccess
            {
                return false;
            }
            if mgr.LoadAnm(7, "data/etama4.anm", ANM_OFFSET_BULLET4_VALUE) != ZunResult::ZunSuccess
            {
                return false;
            }
            true
        });
        if !loaded {
            return ZunResult::ZunError;
        }
    }

    bullet_manager(|mgr| {
        for i in 0..BulletType::Count as usize {
            let scripts = BULLET_ANM_SCRIPTS[i];
            let template = &mut mgr.bullet_templates[i];
            anm_manager(|anm| {
                anm.SetScript(&mut template.vm, scripts.bullet as i32);
                anm.SetScript(
                    &mut template.spawn_effect_fast,
                    scripts.spawn_effect_fast as i32,
                );
                anm.SetScript(
                    &mut template.spawn_effect_normal,
                    scripts.spawn_effect_normal as i32,
                );
                anm.SetScript(
                    &mut template.spawn_effect_slow,
                    scripts.spawn_effect_slow as i32,
                );
                anm.SetScript(&mut template.despawn_effect, scripts.despawn_effect as i32);
            });
            template.vm.base_sprite_id = template.vm.sprite_id;
            template.height = sprite_height(&template.vm) as u8;
            let height = sprite_height(&template.vm);
            if height <= BULLET_SIZE_TINY as f32 {
                template.graze_size.x = 4.0;
                template.graze_size.y = 4.0;
            } else if height <= BULLET_SIZE_SMALL as f32 {
                let graze = match scripts.bullet {
                    0x202 | 0x205 => 4.0, // rice, shard
                    0x204 => 5.0,         // kunai
                    _ => 6.0,
                };
                template.graze_size.x = graze;
                template.graze_size.y = graze;
            } else if height <= BULLET_SIZE_LARGE as f32 {
                let graze = match scripts.bullet {
                    0x207 => 11.0, // fireball
                    0x208 => 9.0,  // dagger
                    _ => 16.0,     // big ball
                };
                template.graze_size.x = graze;
                template.graze_size.y = graze;
            } else {
                template.graze_size.x = 32.0;
                template.graze_size.y = 32.0;
            }
        }
    });
    item_manager(|mgr| *mgr = crate::item::ItemManager::default());
    ZunResult::ZunSuccess
}

extern "C" fn deleted_callback(_arg: *mut c_void) -> ZunResult {
    if IsNotLoadingNextStage() {
        anm_manager(|mgr| {
            mgr.UnloadAnm(6);
            mgr.UnloadAnm(7);
        });
    }
    ZunResult::ZunSuccess
}

const ANM_OFFSET_BULLET3_VALUE: i32 = 0x200;
const ANM_OFFSET_BULLET4_VALUE: i32 = 0x29a;

thread_local! {
    static BULLET_CALC_HANDLE: std::cell::Cell<*mut ChainElem> =
        const { std::cell::Cell::new(std::ptr::null_mut()) };
    static BULLET_DRAW_HANDLE: std::cell::Cell<*mut ChainElem> =
        const { std::cell::Cell::new(std::ptr::null_mut()) };
}

/// `int BulletManager::RegisterChain(char *bulletAnmPath)`.
pub fn RegisterChain(bullet_anm_path: *const c_char) -> ZunResult {
    set_effects_color_table(!IsHardwareBlendingDisabled());
    bullet_manager(|mgr| {
        mgr.Reset();
        mgr.bullet_anm_path = bullet_anm_path;
    });

    let calc_ptr = func_chain().create_elem_with(
        on_update,
        std::ptr::null_mut(),
        Some(added_callback),
        Some(deleted_callback),
    );
    BULLET_CALC_HANDLE.with(|c| c.set(calc_ptr));
    let result = func_chain().add_to_calc_chain(calc_ptr, TH_CHAIN_PRIO_CALC_BULLETMANAGER);
    if result != ZunResult::ZunSuccess {
        return result;
    }

    let draw_ptr = func_chain().create_elem_with(on_draw, std::ptr::null_mut(), None, None);
    BULLET_DRAW_HANDLE.with(|c| c.set(draw_ptr));
    func_chain().add_to_draw_chain(draw_ptr, TH_CHAIN_PRIO_DRAW_BULLETMANAGER);
    ZunResult::ZunSuccess
}

/// `void BulletManager::RemoveChain()`.
pub fn RemoveChain() {
    func_chain().remove(BULLET_CALC_HANDLE.with(|c| c.replace(std::ptr::null_mut())));
    func_chain().remove(BULLET_DRAW_HANDLE.with(|c| c.replace(std::ptr::null_mut())));
}

// A tiny no-op stand-in for the D3D types used by `Laser` drawing.
// TODO(port): use `AnmScriptBullet3` / `AnmSpriteBullet` constants once the
// generated `AnmIdx` aliases are available here.

/// `ANM_SCRIPT_BULLET_FIREBALL` from `AnmIdx.hpp`.
pub const ANM_SCRIPT_BULLET_FIREBALL: i32 = 0x207;
/// `ANM_SCRIPT_BULLET_RING_BALL` from `AnmIdx.hpp`.
pub const ANM_SCRIPT_BULLET_RING_BALL: i32 = 0x201;
/// `ANM_SCRIPT_BULLET_BALL` from `AnmIdx.hpp`.
pub const ANM_SCRIPT_BULLET_BALL: i32 = 0x203;

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{offset_of, size_of};

    #[test]
    fn enums_and_flags() {
        assert_eq!(BulletType::Count as i32, 10);
        assert_eq!(BulletState::Despawning as u16, 5);
        assert_eq!(LaserState::Despawning as u8, 2);
        assert_eq!(EX_ANGLE, 0x40 | 0x80 | 0x100);
        assert_eq!(EX_BOUNCE, 0x400 | 0x800);
        assert_eq!(BULLET_CLEAR, 0);
        assert_eq!(BULLET_CANCEL, 1);
        assert_eq!(BulletAimMode::from_raw(8), Some(BulletAimMode::Random));
        assert_eq!(BulletAimMode::from_raw(9), None);
    }

    #[test]
    fn field_order() {
        assert_eq!(offset_of!(Bullet, base), 0);
        assert!(offset_of!(Bullet, pos) >= size_of::<BulletBase>());
        assert!(offset_of!(Bullet, velocity) < offset_of!(Bullet, ex_acceleration));
        assert!(offset_of!(Bullet, ex_acceleration) < offset_of!(Bullet, speed));
        assert!(offset_of!(Bullet, timer) < offset_of!(Bullet, ex_duration));
        assert!(offset_of!(Bullet, ex_flags) < offset_of!(Bullet, state));
        assert!(offset_of!(Laser, vm) == 0);
        assert!(offset_of!(Laser, base_glow_vm) < offset_of!(Laser, pos));
        assert!(offset_of!(Laser, in_use) < offset_of!(Laser, timer));
        assert!(offset_of!(BulletManager, bullet_templates) == 0);
        assert!(offset_of!(BulletManager, bullets) < offset_of!(BulletManager, lasers));
    }

    #[test]
    fn sprite_tables() {
        assert_eq!(BULLET_ANM_SCRIPTS.len(), 10);
        assert_eq!(BULLET_ANM_SCRIPTS[0].bullet, 0x200);
        assert_eq!(BULLET_ANM_SCRIPTS[9].despawn_effect, 0x29b);
        assert_eq!(EFFECTS_COLOR_WITH_TEXTURE_BLENDING.len(), 28);
        assert_eq!(effects_color(0), 0xff000000);
        assert_eq!(BULLET_SPAWN_EFFECTS_16_COLORS[15], SPAWN_EFFECT_WHITE);
    }
}

pub mod bullet_data {
//! `BulletData.hpp` / `BulletData.cpp` — player shot tables.
//!
//! The four characters/shottypes each have nine power levels. Every
//! `ShtEntry` and `PowerData` value is transcribed from the 1.02h data;
//! symbolic C++ macros become the constants in [`crate::combat::shims`].

#![allow(non_snake_case)]

use crate::core::Float2;

use crate::combat::shims::*;

/// `ANGLE_UP` from `BulletData.cpp`.
pub const ANGLE_UP: f32 = -std::f32::consts::PI / 2.0;

/// Const form of `ZunMath::radians`, used in the static tables.
#[must_use]
pub const fn radians(degrees: f32) -> f32 {
    degrees * std::f32::consts::PI / 180.0
}

/// `struct ShtEntry` (0x24 bytes on the original 32-bit build).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShtEntry {
    pub fire_rate: i16,
    pub delay: i16,
    pub offset: Float2,
    pub size: Float2,
    pub angle: f32,
    pub speed: f32,
    pub damage: u16,
    pub spawn_position_idx: u8,
    pub bullet_type: u8,
    pub anm_script: i16,
    pub shoot_sfx: i16,
}

/// `struct PowerData` (0xc bytes on the original 32-bit build).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct PowerData {
    pub num_entries: i32,
    pub next_power_threshold: i32,
    /// 1-based index into `POWER_ENTRY_TABLES` (`0` = null/empty).
    pub entries: usize,
}

impl PowerData {
    #[must_use]
    pub fn entries_slice(&self) -> &'static [ShtEntry] {
        self.entries
            .checked_sub(1)
            .and_then(|idx| POWER_ENTRY_TABLES.get(idx).copied())
            .unwrap_or(&[])
    }
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<ShtEntry>() == 0x24);
#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<PowerData>() == 0xc);

// clang-format off
pub static G_REIMU_A_LEVEL0: [ShtEntry; 1] = [ShtEntry {
    fire_rate: 5,
    delay: 0,
    offset: Float2 { x: 0.0, y: 0.0 },
    size: Float2 { x: 12.0, y: 12.0 },
    angle: ANGLE_UP,
    speed: 12.0,
    damage: 48,
    spawn_position_idx: SPAWN_FROM_PLAYER,
    bullet_type: PLAYER_BULLET_DEFAULT,
    anm_script: ANM_SCRIPT_REIMU_TALISMAN,
    shoot_sfx: (SOUND_SHOOT) as i16,
}];

pub static G_REIMU_A_LEVEL1: [ShtEntry; 3] = [
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP,
        speed: 12.0,
        damage: 48,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (SOUND_SHOOT) as i16,
    },
    ShtEntry {
        fire_rate: 30,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(30.0),
        speed: 10.0,
        damage: 14,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_HOMING,
        anm_script: ANM_SCRIPT_REIMU_HOMING_AMULET,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 30,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(30.0),
        speed: 10.0,
        damage: 14,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_HOMING,
        anm_script: ANM_SCRIPT_REIMU_HOMING_AMULET,
        shoot_sfx: (NO_SOUND) as i16,
    },
];

pub static G_REIMU_A_LEVEL2: [ShtEntry; 4] = [
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: -4.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(1.0),
        speed: 12.0,
        damage: 30,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 4.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(1.0),
        speed: 12.0,
        damage: 30,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 30,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(30.0),
        speed: 10.0,
        damage: 14,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_HOMING,
        anm_script: ANM_SCRIPT_REIMU_HOMING_AMULET,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 30,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(30.0),
        speed: 10.0,
        damage: 14,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_HOMING,
        anm_script: ANM_SCRIPT_REIMU_HOMING_AMULET,
        shoot_sfx: (NO_SOUND) as i16,
    },
];

pub static G_REIMU_A_LEVEL3: [ShtEntry; 5] = [
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(6.0),
        speed: 12.0,
        damage: 24,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (SOUND_SHOOT) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP,
        speed: 12.0,
        damage: 30,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(6.0),
        speed: 12.0,
        damage: 24,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 30,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(30.0),
        speed: 10.0,
        damage: 14,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_HOMING,
        anm_script: ANM_SCRIPT_REIMU_HOMING_AMULET,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 30,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(30.0),
        speed: 10.0,
        damage: 14,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_HOMING,
        anm_script: ANM_SCRIPT_REIMU_HOMING_AMULET,
        shoot_sfx: (NO_SOUND) as i16,
    },
];

pub static G_REIMU_A_LEVEL4: [ShtEntry; 5] = [
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(7.0),
        speed: 12.0,
        damage: 24,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (SOUND_SHOOT) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP,
        speed: 12.0,
        damage: 30,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(7.0),
        speed: 12.0,
        damage: 24,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 15,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(30.0),
        speed: 10.0,
        damage: 12,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_HOMING,
        anm_script: ANM_SCRIPT_REIMU_HOMING_AMULET,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 15,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(30.0),
        speed: 10.0,
        damage: 12,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_HOMING,
        anm_script: ANM_SCRIPT_REIMU_HOMING_AMULET,
        shoot_sfx: (NO_SOUND) as i16,
    },
];

pub static G_REIMU_A_LEVEL5: [ShtEntry; 7] = [
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(7.0),
        speed: 12.0,
        damage: 24,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (SOUND_SHOOT) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP,
        speed: 12.0,
        damage: 29,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(7.0),
        speed: 12.0,
        damage: 24,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 15,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(30.0),
        speed: 10.0,
        damage: 9,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_HOMING,
        anm_script: ANM_SCRIPT_REIMU_HOMING_AMULET,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 15,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(30.0),
        speed: 10.0,
        damage: 9,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_HOMING,
        anm_script: ANM_SCRIPT_REIMU_HOMING_AMULET,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 30,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(60.0),
        speed: 10.0,
        damage: 12,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_HOMING,
        anm_script: ANM_SCRIPT_REIMU_HOMING_AMULET,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 30,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(60.0),
        speed: 10.0,
        damage: 12,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_HOMING,
        anm_script: ANM_SCRIPT_REIMU_HOMING_AMULET,
        shoot_sfx: (NO_SOUND) as i16,
    },
];

pub static G_REIMU_A_LEVEL6: [ShtEntry; 9] = [
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(7.0),
        speed: 12.0,
        damage: 24,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (SOUND_SHOOT) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP,
        speed: 12.0,
        damage: 28,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(7.0),
        speed: 12.0,
        damage: 24,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 30,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(20.0),
        speed: 10.0,
        damage: 10,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_HOMING,
        anm_script: ANM_SCRIPT_REIMU_HOMING_AMULET,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 30,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(20.0),
        speed: 10.0,
        damage: 10,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_HOMING,
        anm_script: ANM_SCRIPT_REIMU_HOMING_AMULET,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 30,
        delay: 10,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(40.0),
        speed: 10.0,
        damage: 9,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_HOMING,
        anm_script: ANM_SCRIPT_REIMU_HOMING_AMULET,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 30,
        delay: 10,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(40.0),
        speed: 10.0,
        damage: 9,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_HOMING,
        anm_script: ANM_SCRIPT_REIMU_HOMING_AMULET,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 30,
        delay: 20,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(60.0),
        speed: 10.0,
        damage: 11,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_HOMING,
        anm_script: ANM_SCRIPT_REIMU_HOMING_AMULET,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 30,
        delay: 20,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(60.0),
        speed: 10.0,
        damage: 11,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_HOMING,
        anm_script: ANM_SCRIPT_REIMU_HOMING_AMULET,
        shoot_sfx: (NO_SOUND) as i16,
    },
];

pub static G_REIMU_A_LEVEL7: [ShtEntry; 9] = [
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(7.0),
        speed: 12.0,
        damage: 24,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (SOUND_SHOOT) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP,
        speed: 12.0,
        damage: 28,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(7.0),
        speed: 12.0,
        damage: 24,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 15,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(20.0),
        speed: 10.0,
        damage: 8,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_HOMING,
        anm_script: ANM_SCRIPT_REIMU_HOMING_AMULET,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 15,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(20.0),
        speed: 10.0,
        damage: 8,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_HOMING,
        anm_script: ANM_SCRIPT_REIMU_HOMING_AMULET,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 15,
        delay: 5,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(40.0),
        speed: 10.0,
        damage: 8,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_HOMING,
        anm_script: ANM_SCRIPT_REIMU_HOMING_AMULET,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 15,
        delay: 5,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(40.0),
        speed: 10.0,
        damage: 8,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_HOMING,
        anm_script: ANM_SCRIPT_REIMU_HOMING_AMULET,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 15,
        delay: 10,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(60.0),
        speed: 10.0,
        damage: 8,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_HOMING,
        anm_script: ANM_SCRIPT_REIMU_HOMING_AMULET,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 15,
        delay: 10,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(60.0),
        speed: 10.0,
        damage: 8,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_HOMING,
        anm_script: ANM_SCRIPT_REIMU_HOMING_AMULET,
        shoot_sfx: (NO_SOUND) as i16,
    },
];

pub static G_REIMU_A_LEVEL8: [ShtEntry; 12] = [
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: -8.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(7.0),
        speed: 12.0,
        damage: 23,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (SOUND_SHOOT) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: -8.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP,
        speed: 12.0,
        damage: 24,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 8.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP,
        speed: 12.0,
        damage: 24,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 8.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(7.0),
        speed: 12.0,
        damage: 23,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 16,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(20.0),
        speed: 10.0,
        damage: 10,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_HOMING,
        anm_script: ANM_SCRIPT_REIMU_HOMING_AMULET,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 16,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(20.0),
        speed: 10.0,
        damage: 10,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_HOMING,
        anm_script: ANM_SCRIPT_REIMU_HOMING_AMULET,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 16,
        delay: 4,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(40.0),
        speed: 10.0,
        damage: 8,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_HOMING,
        anm_script: ANM_SCRIPT_REIMU_HOMING_AMULET,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 16,
        delay: 4,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(40.0),
        speed: 10.0,
        damage: 8,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_HOMING,
        anm_script: ANM_SCRIPT_REIMU_HOMING_AMULET,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 16,
        delay: 8,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(60.0),
        speed: 10.0,
        damage: 7,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_HOMING,
        anm_script: ANM_SCRIPT_REIMU_HOMING_AMULET,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 16,
        delay: 8,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(60.0),
        speed: 10.0,
        damage: 7,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_HOMING,
        anm_script: ANM_SCRIPT_REIMU_HOMING_AMULET,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 16,
        delay: 12,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(80.0),
        speed: 10.0,
        damage: 10,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_HOMING,
        anm_script: ANM_SCRIPT_REIMU_HOMING_AMULET,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 16,
        delay: 12,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(80.0),
        speed: 10.0,
        damage: 10,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_HOMING,
        anm_script: ANM_SCRIPT_REIMU_HOMING_AMULET,
        shoot_sfx: (NO_SOUND) as i16,
    },
];

pub static G_REIMU_B_LEVEL0: [ShtEntry; 1] = [ShtEntry {
    fire_rate: 5,
    delay: 0,
    offset: Float2 { x: 0.0, y: 0.0 },
    size: Float2 { x: 12.0, y: 12.0 },
    angle: ANGLE_UP,
    speed: 12.0,
    damage: 48,
    spawn_position_idx: SPAWN_FROM_PLAYER,
    bullet_type: PLAYER_BULLET_DEFAULT,
    anm_script: ANM_SCRIPT_REIMU_TALISMAN,
    shoot_sfx: (SOUND_SHOOT) as i16,
}];

pub static G_REIMU_B_LEVEL1: [ShtEntry; 3] = [
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP,
        speed: 12.0,
        damage: 48,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (SOUND_SHOOT) as i16,
    },
    ShtEntry {
        fire_rate: 15,
        delay: 0,
        offset: Float2 { x: 0.0, y: -16.0 },
        size: Float2 { x: 12.0, y: 40.0 },
        angle: ANGLE_UP,
        speed: 22.0,
        damage: 12,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_NEEDLE,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 15,
        delay: 0,
        offset: Float2 { x: 0.0, y: -16.0 },
        size: Float2 { x: 12.0, y: 40.0 },
        angle: ANGLE_UP,
        speed: 22.0,
        damage: 12,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_NEEDLE,
        shoot_sfx: (NO_SOUND) as i16,
    },
];

pub static G_REIMU_B_LEVEL2: [ShtEntry; 4] = [
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: -4.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(1.0),
        speed: 12.0,
        damage: 32,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (SOUND_SHOOT) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 4.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(1.0),
        speed: 12.0,
        damage: 32,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 10,
        delay: 0,
        offset: Float2 { x: 0.0, y: -16.0 },
        size: Float2 { x: 12.0, y: 40.0 },
        angle: ANGLE_UP,
        speed: 22.0,
        damage: 12,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_NEEDLE,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 10,
        delay: 0,
        offset: Float2 { x: 0.0, y: -16.0 },
        size: Float2 { x: 12.0, y: 40.0 },
        angle: ANGLE_UP,
        speed: 22.0,
        damage: 12,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_NEEDLE,
        shoot_sfx: (NO_SOUND) as i16,
    },
];

pub static G_REIMU_B_LEVEL3: [ShtEntry; 4] = [
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: -4.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(1.0),
        speed: 12.0,
        damage: 30,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (SOUND_SHOOT) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 4.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(1.0),
        speed: 12.0,
        damage: 30,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 8,
        delay: 0,
        offset: Float2 { x: 0.0, y: -16.0 },
        size: Float2 { x: 12.0, y: 40.0 },
        angle: ANGLE_UP,
        speed: 22.0,
        damage: 12,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_NEEDLE,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 8,
        delay: 0,
        offset: Float2 { x: 0.0, y: -16.0 },
        size: Float2 { x: 12.0, y: 40.0 },
        angle: ANGLE_UP,
        speed: 22.0,
        damage: 12,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_NEEDLE,
        shoot_sfx: (NO_SOUND) as i16,
    },
];

pub static G_REIMU_B_LEVEL4: [ShtEntry; 5] = [
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(7.0),
        speed: 12.0,
        damage: 20,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (SOUND_SHOOT) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP,
        speed: 12.0,
        damage: 28,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(7.0),
        speed: 12.0,
        damage: 20,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 8,
        delay: 0,
        offset: Float2 { x: 0.0, y: -16.0 },
        size: Float2 { x: 12.0, y: 40.0 },
        angle: ANGLE_UP,
        speed: 22.0,
        damage: 12,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_NEEDLE,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 8,
        delay: 0,
        offset: Float2 { x: 0.0, y: -16.0 },
        size: Float2 { x: 12.0, y: 40.0 },
        angle: ANGLE_UP,
        speed: 22.0,
        damage: 12,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_NEEDLE,
        shoot_sfx: (NO_SOUND) as i16,
    },
];

pub static G_REIMU_B_LEVEL5: [ShtEntry; 7] = [
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(7.0),
        speed: 12.0,
        damage: 16,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (SOUND_SHOOT) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP,
        speed: 12.0,
        damage: 27,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(7.0),
        speed: 12.0,
        damage: 16,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 8.0, y: -16.0 },
        size: Float2 { x: 12.0, y: 40.0 },
        angle: ANGLE_UP,
        speed: 22.0,
        damage: 12,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_NEEDLE,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 8.0, y: -16.0 },
        size: Float2 { x: 12.0, y: 40.0 },
        angle: ANGLE_UP,
        speed: 22.0,
        damage: 12,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_NEEDLE,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 8,
        delay: 0,
        offset: Float2 { x: -8.0, y: -16.0 },
        size: Float2 { x: 12.0, y: 40.0 },
        angle: ANGLE_UP,
        speed: 22.0,
        damage: 10,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_NEEDLE,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 8,
        delay: 0,
        offset: Float2 { x: -8.0, y: -16.0 },
        size: Float2 { x: 12.0, y: 40.0 },
        angle: ANGLE_UP,
        speed: 22.0,
        damage: 10,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_NEEDLE,
        shoot_sfx: (NO_SOUND) as i16,
    },
];

pub static G_REIMU_B_LEVEL6: [ShtEntry; 7] = [
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(8.0),
        speed: 12.0,
        damage: 16,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (SOUND_SHOOT) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP,
        speed: 12.0,
        damage: 22,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(8.0),
        speed: 12.0,
        damage: 16,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 3,
        delay: 0,
        offset: Float2 { x: 8.0, y: -16.0 },
        size: Float2 { x: 12.0, y: 40.0 },
        angle: ANGLE_UP,
        speed: 22.0,
        damage: 10,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_NEEDLE,
        shoot_sfx: (SOUND_SHOOT) as i16,
    },
    ShtEntry {
        fire_rate: 3,
        delay: 0,
        offset: Float2 { x: 8.0, y: -16.0 },
        size: Float2 { x: 12.0, y: 40.0 },
        angle: ANGLE_UP,
        speed: 22.0,
        damage: 10,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_NEEDLE,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: -8.0, y: -16.0 },
        size: Float2 { x: 12.0, y: 40.0 },
        angle: ANGLE_UP,
        speed: 22.0,
        damage: 10,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_NEEDLE,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: -8.0, y: -16.0 },
        size: Float2 { x: 12.0, y: 40.0 },
        angle: ANGLE_UP,
        speed: 22.0,
        damage: 10,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_NEEDLE,
        shoot_sfx: (NO_SOUND) as i16,
    },
];

pub static G_REIMU_B_LEVEL7: [ShtEntry; 11] = [
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(16.0),
        speed: 12.0,
        damage: 9,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (SOUND_SHOOT) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(8.0),
        speed: 12.0,
        damage: 17,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP,
        speed: 12.0,
        damage: 20,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(8.0),
        speed: 12.0,
        damage: 17,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(16.0),
        speed: 12.0,
        damage: 9,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 3,
        delay: 0,
        offset: Float2 { x: 12.0, y: -16.0 },
        size: Float2 { x: 12.0, y: 40.0 },
        angle: ANGLE_UP,
        speed: 22.0,
        damage: 10,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_NEEDLE,
        shoot_sfx: (SOUND_SHOOT) as i16,
    },
    ShtEntry {
        fire_rate: 3,
        delay: 0,
        offset: Float2 { x: 12.0, y: -16.0 },
        size: Float2 { x: 12.0, y: 40.0 },
        angle: ANGLE_UP,
        speed: 22.0,
        damage: 10,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_NEEDLE,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: -12.0, y: -16.0 },
        size: Float2 { x: 12.0, y: 40.0 },
        angle: ANGLE_UP,
        speed: 22.0,
        damage: 10,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_NEEDLE,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: -12.0, y: -16.0 },
        size: Float2 { x: 12.0, y: 40.0 },
        angle: ANGLE_UP,
        speed: 22.0,
        damage: 10,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_NEEDLE,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 10,
        delay: 0,
        offset: Float2 { x: 0.0, y: -16.0 },
        size: Float2 { x: 12.0, y: 40.0 },
        angle: ANGLE_UP,
        speed: 22.0,
        damage: 10,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_NEEDLE,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 10,
        delay: 0,
        offset: Float2 { x: 0.0, y: -16.0 },
        size: Float2 { x: 12.0, y: 40.0 },
        angle: ANGLE_UP,
        speed: 22.0,
        damage: 10,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_NEEDLE,
        shoot_sfx: (NO_SOUND) as i16,
    },
];

pub static G_REIMU_B_LEVEL8: [ShtEntry; 11] = [
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(16.0),
        speed: 12.0,
        damage: 9,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (SOUND_SHOOT) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(8.0),
        speed: 12.0,
        damage: 17,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP,
        speed: 12.0,
        damage: 20,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(8.0),
        speed: 12.0,
        damage: 17,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(16.0),
        speed: 12.0,
        damage: 9,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_TALISMAN,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 3,
        delay: 0,
        offset: Float2 { x: 12.0, y: -16.0 },
        size: Float2 { x: 12.0, y: 40.0 },
        angle: ANGLE_UP,
        speed: 22.0,
        damage: 10,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_NEEDLE,
        shoot_sfx: (SOUND_SHOOT) as i16,
    },
    ShtEntry {
        fire_rate: 3,
        delay: 0,
        offset: Float2 { x: 12.0, y: -16.0 },
        size: Float2 { x: 12.0, y: 40.0 },
        angle: ANGLE_UP,
        speed: 22.0,
        damage: 10,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_NEEDLE,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 3,
        delay: 0,
        offset: Float2 { x: -12.0, y: -16.0 },
        size: Float2 { x: 12.0, y: 40.0 },
        angle: ANGLE_UP,
        speed: 22.0,
        damage: 10,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_NEEDLE,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 3,
        delay: 0,
        offset: Float2 { x: -12.0, y: -16.0 },
        size: Float2 { x: 12.0, y: 40.0 },
        angle: ANGLE_UP,
        speed: 22.0,
        damage: 10,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_NEEDLE,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: -16.0 },
        size: Float2 { x: 12.0, y: 40.0 },
        angle: ANGLE_UP,
        speed: 22.0,
        damage: 10,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_NEEDLE,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: -16.0 },
        size: Float2 { x: 12.0, y: 40.0 },
        angle: ANGLE_UP,
        speed: 22.0,
        damage: 10,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_REIMU_NEEDLE,
        shoot_sfx: (NO_SOUND) as i16,
    },
];

pub static G_MARISA_A_LEVEL0: [ShtEntry; 1] = [ShtEntry {
    fire_rate: 5,
    delay: 0,
    offset: Float2 { x: 0.0, y: -8.0 },
    size: Float2 { x: 12.0, y: 24.0 },
    angle: ANGLE_UP,
    speed: 12.0,
    damage: 48,
    spawn_position_idx: SPAWN_FROM_PLAYER,
    bullet_type: PLAYER_BULLET_DEFAULT,
    anm_script: ANM_SCRIPT_MARISA_MAGIC,
    shoot_sfx: (SOUND_SHOOT) as i16,
}];

pub static G_MARISA_A_LEVEL1: [ShtEntry; 3] = [
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: -8.0 },
        size: Float2 { x: 12.0, y: 24.0 },
        angle: ANGLE_UP,
        speed: 12.0,
        damage: 36,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_MARISA_MAGIC,
        shoot_sfx: (SOUND_SHOOT) as i16,
    },
    ShtEntry {
        fire_rate: 30,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP,
        speed: 3.0,
        damage: 18,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_ACCELERATE,
        anm_script: ANM_SCRIPT_MARISA_MISSILE_TINY,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 30,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP,
        speed: 3.0,
        damage: 18,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_ACCELERATE,
        anm_script: ANM_SCRIPT_MARISA_MISSILE_TINY,
        shoot_sfx: (NO_SOUND) as i16,
    },
];

pub static G_MARISA_A_LEVEL2: [ShtEntry; 5] = [
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: -8.0 },
        size: Float2 { x: 12.0, y: 24.0 },
        angle: ANGLE_UP,
        speed: 12.0,
        damage: 32,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_MARISA_MAGIC,
        shoot_sfx: (SOUND_SHOOT) as i16,
    },
    ShtEntry {
        fire_rate: 30,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(5.0),
        speed: 3.0,
        damage: 16,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_ACCELERATE,
        anm_script: ANM_SCRIPT_MARISA_MISSILE_TINY,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 30,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(5.0),
        speed: 3.0,
        damage: 16,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_ACCELERATE,
        anm_script: ANM_SCRIPT_MARISA_MISSILE_TINY,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 30,
        delay: 15,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(5.0),
        speed: 3.0,
        damage: 10,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_ACCELERATE,
        anm_script: ANM_SCRIPT_MARISA_MISSILE_TINY,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 30,
        delay: 15,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(5.0),
        speed: 3.0,
        damage: 10,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_ACCELERATE,
        anm_script: ANM_SCRIPT_MARISA_MISSILE_TINY,
        shoot_sfx: (NO_SOUND) as i16,
    },
];

pub static G_MARISA_A_LEVEL3: [ShtEntry; 5] = [
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: -8.0 },
        size: Float2 { x: 12.0, y: 24.0 },
        angle: ANGLE_UP,
        speed: 12.0,
        damage: 32,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_MARISA_MAGIC,
        shoot_sfx: (SOUND_SHOOT) as i16,
    },
    ShtEntry {
        fire_rate: 15,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(5.0),
        speed: 3.0,
        damage: 15,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_ACCELERATE,
        anm_script: ANM_SCRIPT_MARISA_MISSILE_TINY,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 15,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(5.0),
        speed: 3.0,
        damage: 15,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_ACCELERATE,
        anm_script: ANM_SCRIPT_MARISA_MISSILE_TINY,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 15,
        delay: 15,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(5.0),
        speed: 3.0,
        damage: 10,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_ACCELERATE,
        anm_script: ANM_SCRIPT_MARISA_MISSILE_TINY,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 15,
        delay: 15,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(5.0),
        speed: 3.0,
        damage: 10,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_ACCELERATE,
        anm_script: ANM_SCRIPT_MARISA_MISSILE_TINY,
        shoot_sfx: (NO_SOUND) as i16,
    },
];

pub static G_MARISA_A_LEVEL4: [ShtEntry; 5] = [
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: -8.0 },
        size: Float2 { x: 12.0, y: 24.0 },
        angle: ANGLE_UP,
        speed: 12.0,
        damage: 32,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_MARISA_MAGIC,
        shoot_sfx: (SOUND_SHOOT) as i16,
    },
    ShtEntry {
        fire_rate: 15,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(5.0),
        speed: 3.0,
        damage: 16,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_ACCELERATE,
        anm_script: ANM_SCRIPT_MARISA_MISSILE_SMALL,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 15,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(5.0),
        speed: 3.0,
        damage: 16,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_ACCELERATE,
        anm_script: ANM_SCRIPT_MARISA_MISSILE_SMALL,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 15,
        delay: 20,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(5.0),
        speed: 3.0,
        damage: 11,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_ACCELERATE,
        anm_script: ANM_SCRIPT_MARISA_MISSILE_SMALL,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 15,
        delay: 20,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(5.0),
        speed: 3.0,
        damage: 11,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_ACCELERATE,
        anm_script: ANM_SCRIPT_MARISA_MISSILE_SMALL,
        shoot_sfx: (NO_SOUND) as i16,
    },
];

pub static G_MARISA_A_LEVEL5: [ShtEntry; 6] = [
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: -8.0, y: -8.0 },
        size: Float2 { x: 12.0, y: 24.0 },
        angle: ANGLE_UP,
        speed: 12.0,
        damage: 16,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_MARISA_MAGIC,
        shoot_sfx: (SOUND_SHOOT) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 8.0, y: -8.0 },
        size: Float2 { x: 12.0, y: 24.0 },
        angle: ANGLE_UP,
        speed: 12.0,
        damage: 16,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_MARISA_MAGIC,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 10,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(5.0),
        speed: 3.0,
        damage: 16,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_ACCELERATE,
        anm_script: ANM_SCRIPT_MARISA_MISSILE_SMALL,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 10,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(5.0),
        speed: 3.0,
        damage: 16,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_ACCELERATE,
        anm_script: ANM_SCRIPT_MARISA_MISSILE_SMALL,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 15,
        delay: 5,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(5.0),
        speed: 3.0,
        damage: 10,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_ACCELERATE,
        anm_script: ANM_SCRIPT_MARISA_MISSILE_SMALL,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 15,
        delay: 5,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(5.0),
        speed: 3.0,
        damage: 10,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_ACCELERATE,
        anm_script: ANM_SCRIPT_MARISA_MISSILE_SMALL,
        shoot_sfx: (NO_SOUND) as i16,
    },
];

pub static G_MARISA_A_LEVEL6: [ShtEntry; 6] = [
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: -8.0, y: -8.0 },
        size: Float2 { x: 12.0, y: 24.0 },
        angle: ANGLE_UP,
        speed: 12.0,
        damage: 13,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_MARISA_MAGIC,
        shoot_sfx: (SOUND_SHOOT) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 8.0, y: -8.0 },
        size: Float2 { x: 12.0, y: 24.0 },
        angle: ANGLE_UP,
        speed: 12.0,
        damage: 13,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_MARISA_MAGIC,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 10,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(8.0),
        speed: 3.0,
        damage: 16,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_ACCELERATE,
        anm_script: ANM_SCRIPT_MARISA_MISSILE_MEDIUM,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 10,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(8.0),
        speed: 3.0,
        damage: 16,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_ACCELERATE,
        anm_script: ANM_SCRIPT_MARISA_MISSILE_MEDIUM,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 10,
        delay: 5,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(8.0),
        speed: 3.0,
        damage: 10,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_ACCELERATE,
        anm_script: ANM_SCRIPT_MARISA_MISSILE_MEDIUM,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 10,
        delay: 5,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(8.0),
        speed: 3.0,
        damage: 10,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_ACCELERATE,
        anm_script: ANM_SCRIPT_MARISA_MISSILE_MEDIUM,
        shoot_sfx: (NO_SOUND) as i16,
    },
];

pub static G_MARISA_A_LEVEL7: [ShtEntry; 9] = [
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(4.0),
        speed: 12.0,
        damage: 8,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_MARISA_MAGIC,
        shoot_sfx: (SOUND_SHOOT) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP,
        speed: 12.0,
        damage: 12,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_MARISA_MAGIC,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(4.0),
        speed: 12.0,
        damage: 8,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_MARISA_MAGIC,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 10,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(8.0),
        speed: 3.0,
        damage: 15,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_ACCELERATE,
        anm_script: ANM_SCRIPT_MARISA_MISSILE_MEDIUM,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 10,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(8.0),
        speed: 3.0,
        damage: 15,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_ACCELERATE,
        anm_script: ANM_SCRIPT_MARISA_MISSILE_MEDIUM,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 10,
        delay: 5,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(8.0),
        speed: 3.0,
        damage: 10,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_ACCELERATE,
        anm_script: ANM_SCRIPT_MARISA_MISSILE_MEDIUM,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 10,
        delay: 5,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(8.0),
        speed: 3.0,
        damage: 10,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_ACCELERATE,
        anm_script: ANM_SCRIPT_MARISA_MISSILE_MEDIUM,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 15,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(12.0),
        speed: 3.0,
        damage: 9,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_ACCELERATE,
        anm_script: ANM_SCRIPT_MARISA_MISSILE_MEDIUM,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 15,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(12.0),
        speed: 3.0,
        damage: 9,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_ACCELERATE,
        anm_script: ANM_SCRIPT_MARISA_MISSILE_MEDIUM,
        shoot_sfx: (NO_SOUND) as i16,
    },
];

pub static G_MARISA_A_LEVEL8: [ShtEntry; 9] = [
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(4.0),
        speed: 12.0,
        damage: 8,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_MARISA_MAGIC,
        shoot_sfx: (SOUND_SHOOT) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP,
        speed: 12.0,
        damage: 12,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_MARISA_MAGIC,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(4.0),
        speed: 12.0,
        damage: 8,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_MARISA_MAGIC,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 10,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(8.0),
        speed: 3.0,
        damage: 14,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_ACCELERATE,
        anm_script: ANM_SCRIPT_MARISA_MISSILE_LARGE,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 10,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(8.0),
        speed: 3.0,
        damage: 14,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_ACCELERATE,
        anm_script: ANM_SCRIPT_MARISA_MISSILE_LARGE,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 10,
        delay: 5,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(8.0),
        speed: 3.0,
        damage: 10,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_ACCELERATE,
        anm_script: ANM_SCRIPT_MARISA_MISSILE_LARGE,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 10,
        delay: 5,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(8.0),
        speed: 3.0,
        damage: 10,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_ACCELERATE,
        anm_script: ANM_SCRIPT_MARISA_MISSILE_LARGE,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 10,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(15.0),
        speed: 3.0,
        damage: 10,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_BULLET_ACCELERATE,
        anm_script: ANM_SCRIPT_MARISA_MISSILE_LARGE,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 10,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(15.0),
        speed: 3.0,
        damage: 10,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_BULLET_ACCELERATE,
        anm_script: ANM_SCRIPT_MARISA_MISSILE_LARGE,
        shoot_sfx: (NO_SOUND) as i16,
    },
];

pub static G_MARISA_B_LEVEL0: [ShtEntry; 1] = [ShtEntry {
    fire_rate: 5,
    delay: 0,
    offset: Float2 { x: 0.0, y: -8.0 },
    size: Float2 { x: 12.0, y: 24.0 },
    angle: ANGLE_UP,
    speed: 12.0,
    damage: 48,
    spawn_position_idx: SPAWN_FROM_PLAYER,
    bullet_type: PLAYER_BULLET_DEFAULT,
    anm_script: ANM_SCRIPT_MARISA_MAGIC,
    shoot_sfx: (SOUND_SHOOT) as i16,
}];

pub static G_MARISA_B_LEVEL1: [ShtEntry; 3] = [
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: -8.0 },
        size: Float2 { x: 12.0, y: 24.0 },
        angle: ANGLE_UP,
        speed: 12.0,
        damage: 32,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_MARISA_MAGIC,
        shoot_sfx: (SOUND_SHOOT) as i16,
    },
    ShtEntry {
        fire_rate: 120,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 {
            x: 10.0,
            y: GAME_WINDOW_HEIGHT as f32,
        },
        angle: ANGLE_UP,
        speed: 3.0,
        damage: 3,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_LASER,
        anm_script: ANM_SCRIPT_MARISA_LASER_SMALL,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 120,
        delay: 1,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 {
            x: 10.0,
            y: GAME_WINDOW_HEIGHT as f32,
        },
        angle: ANGLE_UP,
        speed: 3.0,
        damage: 3,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_LASER,
        anm_script: ANM_SCRIPT_MARISA_LASER_SMALL,
        shoot_sfx: (NO_SOUND) as i16,
    },
];

pub static G_MARISA_B_LEVEL2: [ShtEntry; 3] = [
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: -8.0 },
        size: Float2 { x: 12.0, y: 24.0 },
        angle: ANGLE_UP,
        speed: 12.0,
        damage: 32,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_MARISA_MAGIC,
        shoot_sfx: (SOUND_SHOOT) as i16,
    },
    ShtEntry {
        fire_rate: 170,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 {
            x: 10.0,
            y: GAME_WINDOW_HEIGHT as f32,
        },
        angle: ANGLE_UP,
        speed: 3.0,
        damage: 3,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_LASER,
        anm_script: ANM_SCRIPT_MARISA_LASER_SMALL,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 170,
        delay: 1,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 {
            x: 10.0,
            y: GAME_WINDOW_HEIGHT as f32,
        },
        angle: ANGLE_UP,
        speed: 3.0,
        damage: 3,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_LASER,
        anm_script: ANM_SCRIPT_MARISA_LASER_SMALL,
        shoot_sfx: (NO_SOUND) as i16,
    },
];

pub static G_MARISA_B_LEVEL3: [ShtEntry; 4] = [
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: -8.0, y: -8.0 },
        size: Float2 { x: 12.0, y: 24.0 },
        angle: ANGLE_UP - radians(2.0),
        speed: 12.0,
        damage: 22,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_MARISA_MAGIC,
        shoot_sfx: (SOUND_SHOOT) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 8.0, y: -8.0 },
        size: Float2 { x: 12.0, y: 24.0 },
        angle: ANGLE_UP + radians(2.0),
        speed: 12.0,
        damage: 22,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_MARISA_MAGIC,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 200,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 {
            x: 10.0,
            y: GAME_WINDOW_HEIGHT as f32,
        },
        angle: ANGLE_UP,
        speed: 3.0,
        damage: 3,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_LASER,
        anm_script: ANM_SCRIPT_MARISA_LASER_SMALL,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 200,
        delay: 1,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 {
            x: 10.0,
            y: GAME_WINDOW_HEIGHT as f32,
        },
        angle: ANGLE_UP,
        speed: 3.0,
        damage: 3,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_LASER,
        anm_script: ANM_SCRIPT_MARISA_LASER_SMALL,
        shoot_sfx: (NO_SOUND) as i16,
    },
];

pub static G_MARISA_B_LEVEL4: [ShtEntry; 4] = [
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: -8.0, y: -8.0 },
        size: Float2 { x: 12.0, y: 24.0 },
        angle: ANGLE_UP - radians(2.0),
        speed: 12.0,
        damage: 22,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_MARISA_MAGIC,
        shoot_sfx: (SOUND_SHOOT) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 8.0, y: -8.0 },
        size: Float2 { x: 12.0, y: 24.0 },
        angle: ANGLE_UP + radians(2.0),
        speed: 12.0,
        damage: 22,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_MARISA_MAGIC,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 210,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 {
            x: 10.0,
            y: GAME_WINDOW_HEIGHT as f32,
        },
        angle: ANGLE_UP,
        speed: 3.0,
        damage: 3,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_LASER,
        anm_script: ANM_SCRIPT_MARISA_LASER_MEDIUM,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 210,
        delay: 1,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 {
            x: 10.0,
            y: GAME_WINDOW_HEIGHT as f32,
        },
        angle: ANGLE_UP,
        speed: 3.0,
        damage: 3,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_LASER,
        anm_script: ANM_SCRIPT_MARISA_LASER_MEDIUM,
        shoot_sfx: (NO_SOUND) as i16,
    },
];

pub static G_MARISA_B_LEVEL5: [ShtEntry; 4] = [
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: -8.0, y: -8.0 },
        size: Float2 { x: 12.0, y: 24.0 },
        angle: ANGLE_UP - radians(2.0),
        speed: 12.0,
        damage: 20,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_MARISA_MAGIC,
        shoot_sfx: (SOUND_SHOOT) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 8.0, y: -8.0 },
        size: Float2 { x: 12.0, y: 24.0 },
        angle: ANGLE_UP + radians(2.0),
        speed: 12.0,
        damage: 20,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_MARISA_MAGIC,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 230,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 {
            x: 15.0,
            y: GAME_WINDOW_HEIGHT as f32,
        },
        angle: ANGLE_UP,
        speed: 3.0,
        damage: 4,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_LASER,
        anm_script: ANM_SCRIPT_MARISA_LASER_MEDIUM,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 230,
        delay: 1,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 {
            x: 15.0,
            y: GAME_WINDOW_HEIGHT as f32,
        },
        angle: ANGLE_UP,
        speed: 3.0,
        damage: 4,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_LASER,
        anm_script: ANM_SCRIPT_MARISA_LASER_MEDIUM,
        shoot_sfx: (NO_SOUND) as i16,
    },
];

pub static G_MARISA_B_LEVEL6: [ShtEntry; 5] = [
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(5.0),
        speed: 12.0,
        damage: 15,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_MARISA_MAGIC,
        shoot_sfx: (SOUND_SHOOT) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP,
        speed: 12.0,
        damage: 20,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_MARISA_MAGIC,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(5.0),
        speed: 12.0,
        damage: 15,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_MARISA_MAGIC,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 250,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 {
            x: 15.0,
            y: GAME_WINDOW_HEIGHT as f32,
        },
        angle: ANGLE_UP,
        speed: 3.0,
        damage: 4,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_LASER,
        anm_script: ANM_SCRIPT_MARISA_LASER_MEDIUM,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 250,
        delay: 1,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 {
            x: 15.0,
            y: GAME_WINDOW_HEIGHT as f32,
        },
        angle: ANGLE_UP,
        speed: 3.0,
        damage: 4,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_LASER,
        anm_script: ANM_SCRIPT_MARISA_LASER_MEDIUM,
        shoot_sfx: (NO_SOUND) as i16,
    },
];

pub static G_MARISA_B_LEVEL7: [ShtEntry; 5] = [
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(5.0),
        speed: 12.0,
        damage: 15,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_MARISA_MAGIC,
        shoot_sfx: (SOUND_SHOOT) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP,
        speed: 12.0,
        damage: 20,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_MARISA_MAGIC,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(5.0),
        speed: 12.0,
        damage: 15,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_MARISA_MAGIC,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 270,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 {
            x: 20.0,
            y: GAME_WINDOW_HEIGHT as f32,
        },
        angle: ANGLE_UP,
        speed: 3.0,
        damage: 5,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_LASER,
        anm_script: ANM_SCRIPT_MARISA_LASER_LARGE,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 270,
        delay: 1,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 {
            x: 20.0,
            y: GAME_WINDOW_HEIGHT as f32,
        },
        angle: ANGLE_UP,
        speed: 3.0,
        damage: 5,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_LASER,
        anm_script: ANM_SCRIPT_MARISA_LASER_LARGE,
        shoot_sfx: (NO_SOUND) as i16,
    },
];

pub static G_MARISA_B_LEVEL8: [ShtEntry; 7] = [
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(10.0),
        speed: 12.0,
        damage: 12,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_MARISA_MAGIC,
        shoot_sfx: (SOUND_SHOOT) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP - radians(5.0),
        speed: 12.0,
        damage: 15,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_MARISA_MAGIC,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP,
        speed: 12.0,
        damage: 20,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_MARISA_MAGIC,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(5.0),
        speed: 12.0,
        damage: 15,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_MARISA_MAGIC,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 5,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 { x: 12.0, y: 12.0 },
        angle: ANGLE_UP + radians(10.0),
        speed: 12.0,
        damage: 12,
        spawn_position_idx: SPAWN_FROM_PLAYER,
        bullet_type: PLAYER_BULLET_DEFAULT,
        anm_script: ANM_SCRIPT_MARISA_MAGIC,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 330,
        delay: 0,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 {
            x: 20.0,
            y: GAME_WINDOW_HEIGHT as f32,
        },
        angle: ANGLE_UP,
        speed: 3.0,
        damage: 6,
        spawn_position_idx: SPAWN_FROM_OPTION(0),
        bullet_type: PLAYER_LASER,
        anm_script: ANM_SCRIPT_MARISA_LASER_LARGE,
        shoot_sfx: (NO_SOUND) as i16,
    },
    ShtEntry {
        fire_rate: 330,
        delay: 1,
        offset: Float2 { x: 0.0, y: 0.0 },
        size: Float2 {
            x: 20.0,
            y: GAME_WINDOW_HEIGHT as f32,
        },
        angle: ANGLE_UP,
        speed: 3.0,
        damage: 6,
        spawn_position_idx: SPAWN_FROM_OPTION(1),
        bullet_type: PLAYER_LASER,
        anm_script: ANM_SCRIPT_MARISA_LASER_LARGE,
        shoot_sfx: (NO_SOUND) as i16,
    },
];

pub static POWER_ENTRY_TABLES: [&[ShtEntry]; 36] = [
    &G_REIMU_A_LEVEL0,
    &G_REIMU_A_LEVEL1,
    &G_REIMU_A_LEVEL2,
    &G_REIMU_A_LEVEL3,
    &G_REIMU_A_LEVEL4,
    &G_REIMU_A_LEVEL5,
    &G_REIMU_A_LEVEL6,
    &G_REIMU_A_LEVEL7,
    &G_REIMU_A_LEVEL8,
    &G_REIMU_B_LEVEL0,
    &G_REIMU_B_LEVEL1,
    &G_REIMU_B_LEVEL2,
    &G_REIMU_B_LEVEL3,
    &G_REIMU_B_LEVEL4,
    &G_REIMU_B_LEVEL5,
    &G_REIMU_B_LEVEL6,
    &G_REIMU_B_LEVEL7,
    &G_REIMU_B_LEVEL8,
    &G_MARISA_A_LEVEL0,
    &G_MARISA_A_LEVEL1,
    &G_MARISA_A_LEVEL2,
    &G_MARISA_A_LEVEL3,
    &G_MARISA_A_LEVEL4,
    &G_MARISA_A_LEVEL5,
    &G_MARISA_A_LEVEL6,
    &G_MARISA_A_LEVEL7,
    &G_MARISA_A_LEVEL8,
    &G_MARISA_B_LEVEL0,
    &G_MARISA_B_LEVEL1,
    &G_MARISA_B_LEVEL2,
    &G_MARISA_B_LEVEL3,
    &G_MARISA_B_LEVEL4,
    &G_MARISA_B_LEVEL5,
    &G_MARISA_B_LEVEL6,
    &G_MARISA_B_LEVEL7,
    &G_MARISA_B_LEVEL8,
];

pub static G_POWER_DATA_REIMU_A: [PowerData; 9] = [
    PowerData {
        num_entries: G_REIMU_A_LEVEL0.len() as i32,
        next_power_threshold: LEVEL_1,
        entries: 1,
    },
    PowerData {
        num_entries: G_REIMU_A_LEVEL1.len() as i32,
        next_power_threshold: LEVEL_2,
        entries: 2,
    },
    PowerData {
        num_entries: G_REIMU_A_LEVEL2.len() as i32,
        next_power_threshold: LEVEL_3,
        entries: 3,
    },
    PowerData {
        num_entries: G_REIMU_A_LEVEL3.len() as i32,
        next_power_threshold: LEVEL_4,
        entries: 4,
    },
    PowerData {
        num_entries: G_REIMU_A_LEVEL4.len() as i32,
        next_power_threshold: LEVEL_5,
        entries: 5,
    },
    PowerData {
        num_entries: G_REIMU_A_LEVEL5.len() as i32,
        next_power_threshold: LEVEL_6,
        entries: 6,
    },
    PowerData {
        num_entries: G_REIMU_A_LEVEL6.len() as i32,
        next_power_threshold: LEVEL_7,
        entries: 7,
    },
    PowerData {
        num_entries: G_REIMU_A_LEVEL7.len() as i32,
        next_power_threshold: LEVEL_8,
        entries: 8,
    },
    PowerData {
        num_entries: G_REIMU_A_LEVEL8.len() as i32,
        next_power_threshold: LEVEL_UNREACHABLE,
        entries: 9,
    },
];

pub static G_POWER_DATA_REIMU_B: [PowerData; 9] = [
    PowerData {
        num_entries: G_REIMU_B_LEVEL0.len() as i32,
        next_power_threshold: LEVEL_1,
        entries: 10,
    },
    PowerData {
        num_entries: G_REIMU_B_LEVEL1.len() as i32,
        next_power_threshold: LEVEL_2,
        entries: 11,
    },
    PowerData {
        num_entries: G_REIMU_B_LEVEL2.len() as i32,
        next_power_threshold: LEVEL_3,
        entries: 12,
    },
    PowerData {
        num_entries: G_REIMU_B_LEVEL3.len() as i32,
        next_power_threshold: LEVEL_4,
        entries: 13,
    },
    PowerData {
        num_entries: G_REIMU_B_LEVEL4.len() as i32,
        next_power_threshold: LEVEL_5,
        entries: 14,
    },
    PowerData {
        num_entries: G_REIMU_B_LEVEL5.len() as i32,
        next_power_threshold: LEVEL_6,
        entries: 15,
    },
    PowerData {
        num_entries: G_REIMU_B_LEVEL6.len() as i32,
        next_power_threshold: LEVEL_7,
        entries: 16,
    },
    PowerData {
        num_entries: G_REIMU_B_LEVEL7.len() as i32,
        next_power_threshold: LEVEL_8,
        entries: 17,
    },
    PowerData {
        num_entries: G_REIMU_B_LEVEL8.len() as i32,
        next_power_threshold: LEVEL_UNREACHABLE,
        entries: 18,
    },
];

pub static G_POWER_DATA_MARISA_A: [PowerData; 9] = [
    PowerData {
        num_entries: G_MARISA_A_LEVEL0.len() as i32,
        next_power_threshold: LEVEL_1,
        entries: 19,
    },
    PowerData {
        num_entries: G_MARISA_A_LEVEL1.len() as i32,
        next_power_threshold: LEVEL_2,
        entries: 20,
    },
    PowerData {
        num_entries: G_MARISA_A_LEVEL2.len() as i32,
        next_power_threshold: LEVEL_3,
        entries: 21,
    },
    PowerData {
        num_entries: G_MARISA_A_LEVEL3.len() as i32,
        next_power_threshold: LEVEL_4,
        entries: 22,
    },
    PowerData {
        num_entries: G_MARISA_A_LEVEL4.len() as i32,
        next_power_threshold: LEVEL_5,
        entries: 23,
    },
    PowerData {
        num_entries: G_MARISA_A_LEVEL5.len() as i32,
        next_power_threshold: LEVEL_6,
        entries: 24,
    },
    PowerData {
        num_entries: G_MARISA_A_LEVEL6.len() as i32,
        next_power_threshold: LEVEL_7,
        entries: 25,
    },
    PowerData {
        num_entries: G_MARISA_A_LEVEL7.len() as i32,
        next_power_threshold: LEVEL_8,
        entries: 26,
    },
    PowerData {
        num_entries: G_MARISA_A_LEVEL8.len() as i32,
        next_power_threshold: LEVEL_UNREACHABLE,
        entries: 27,
    },
];

pub static G_POWER_DATA_MARISA_B: [PowerData; 9] = [
    PowerData {
        num_entries: G_MARISA_B_LEVEL0.len() as i32,
        next_power_threshold: LEVEL_1,
        entries: 28,
    },
    PowerData {
        num_entries: G_MARISA_B_LEVEL1.len() as i32,
        next_power_threshold: LEVEL_2,
        entries: 29,
    },
    PowerData {
        num_entries: G_MARISA_B_LEVEL2.len() as i32,
        next_power_threshold: LEVEL_3,
        entries: 30,
    },
    PowerData {
        num_entries: G_MARISA_B_LEVEL3.len() as i32,
        next_power_threshold: LEVEL_4,
        entries: 31,
    },
    PowerData {
        num_entries: G_MARISA_B_LEVEL4.len() as i32,
        next_power_threshold: LEVEL_5,
        entries: 32,
    },
    PowerData {
        num_entries: G_MARISA_B_LEVEL5.len() as i32,
        next_power_threshold: LEVEL_6,
        entries: 33,
    },
    PowerData {
        num_entries: G_MARISA_B_LEVEL6.len() as i32,
        next_power_threshold: LEVEL_7,
        entries: 34,
    },
    PowerData {
        num_entries: G_MARISA_B_LEVEL7.len() as i32,
        next_power_threshold: LEVEL_8,
        entries: 35,
    },
    PowerData {
        num_entries: G_MARISA_B_LEVEL8.len() as i32,
        next_power_threshold: LEVEL_UNREACHABLE,
        entries: 36,
    },
];

// clang-format on

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::AnmScriptReimu;
    use std::mem::offset_of;

    #[test]
    fn sht_entry_field_order() {
        assert_eq!(offset_of!(ShtEntry, fire_rate), 0);
        assert!(offset_of!(ShtEntry, fire_rate) < offset_of!(ShtEntry, delay));
        assert!(offset_of!(ShtEntry, delay) < offset_of!(ShtEntry, offset));
        assert!(offset_of!(ShtEntry, offset) < offset_of!(ShtEntry, size));
        assert!(offset_of!(ShtEntry, size) < offset_of!(ShtEntry, angle));
        assert!(offset_of!(ShtEntry, angle) < offset_of!(ShtEntry, speed));
        assert!(offset_of!(ShtEntry, speed) < offset_of!(ShtEntry, damage));
        assert!(offset_of!(ShtEntry, damage) < offset_of!(ShtEntry, spawn_position_idx));
        assert!(offset_of!(ShtEntry, spawn_position_idx) < offset_of!(ShtEntry, bullet_type));
        assert!(offset_of!(ShtEntry, bullet_type) < offset_of!(ShtEntry, anm_script));
        assert!(offset_of!(ShtEntry, anm_script) < offset_of!(ShtEntry, shoot_sfx));
        assert_eq!(offset_of!(PowerData, num_entries), 0);
        assert!(offset_of!(PowerData, num_entries) < offset_of!(PowerData, entries));
    }

    #[test]
    fn power_table_shape() {
        assert_eq!(G_POWER_DATA_REIMU_A.len(), 9);
        assert_eq!(G_POWER_DATA_REIMU_B.len(), 9);
        assert_eq!(G_POWER_DATA_MARISA_A.len(), 9);
        assert_eq!(G_POWER_DATA_MARISA_B.len(), 9);
        assert_eq!(G_POWER_DATA_REIMU_A[0].next_power_threshold, LEVEL_1);
        assert_eq!(
            G_POWER_DATA_REIMU_A[8].next_power_threshold,
            LEVEL_UNREACHABLE
        );
        assert_eq!(G_REIMU_A_LEVEL0.len(), 1);
        assert_eq!(G_REIMU_A_LEVEL0[0].damage, 48);
        assert_eq!(G_REIMU_A_LEVEL0[0].bullet_type, PLAYER_BULLET_DEFAULT);
        assert_eq!(G_REIMU_A_LEVEL1[1].spawn_position_idx, SPAWN_FROM_OPTION(0));
        assert_eq!(
            G_REIMU_A_LEVEL0[0].anm_script,
            AnmScriptReimu::AnmScriptReimuTalisman as i16
        );
    }
}

}
