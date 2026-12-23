//! `EnemyScripts.hpp` / `EnemyScripts.cpp` — the ECL bytecode VM.
//!
//! The instruction stream is read with unaligned loads from the raw script
//! bytes, exactly like the C++ casts to `EclRawInstr::args`. Control-flow
//! `goto`s are expressed as labeled loop continues; every opcode keeps the
//! original side effects, including the documented ZUN bugs.

#![allow(non_snake_case)]

use std::cell::RefCell;
use std::mem::size_of;
use std::ptr::null_mut;

use crate::common::{D3DCOLOR, D3DXVECTOR3, FALSE, TRUE};
use crate::core::{
    file_system, reduce_angle, reduce_angle_add, sincosmul, with_rng, ZunResult, ZUN_HALF_PI,
    ZUN_PI,
};
use crate::game::is_valid_script_id;

use crate::bullet::{self, effects_color, BULLET_CANCEL};
use crate::enemy::{
    EclValueType, Enemy, EnemyInterpMode, EnemyMoveMode, EnemyPose, ENEMY_ANM_SLOTS,
    MAX_ECL_STACK_DEPTH, MAX_ENEMY_SPELL_EFFECTS, NO_SUB,
};
use crate::enemyscriptpattern as enemy_ecl_instr;
use crate::enemy_manager::{self, enemy_manager};
use crate::combat::shims::*;

// ---------------------------------------------------------------------------
// ECL variable ids and opcodes
// ---------------------------------------------------------------------------

/// `enum EclVarId`
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EclVarId {
    I0 = -10001,
    I1 = -10002,
    I2 = -10003,
    I3 = -10004,
    F0 = -10005,
    F1 = -10006,
    F2 = -10007,
    F3 = -10008,
    Ic0 = -10009,
    Ic1 = -10010,
    Ic2 = -10011,
    Ic3 = -10012,
    Difficulty = -10013,
    Rank = -10014,
    SelfPosX = -10015,
    SelfPosY = -10016,
    SelfPosZ = -10017,
    PlayerPosX = -10018,
    PlayerPosY = -10019,
    PlayerPosZ = -10020,
    PlayerAngle = -10021,
    EnemyTimer = -10022,
    PlayerDistance = -10023,
    EnemyLife = -10024,
    PlayerShot = -10025,
}

#[must_use]
pub const fn is_valid_sub_id(sub: i16) -> bool {
    sub >= 0
}
pub const NO_SUB_ID: i16 = -1;

/// `enum EclOpcode` (the 1.02h layout, including `MATH_LINE_ANGLE`,
/// `LASER_TEST`/`LASER_CANCEL` and `SPELLCARD_FLAG_TIMEOUT`).
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EclOpcode {
    Nop = 0,
    EnemyDelete = 1,
    Jump = 2,
    Loop = 3,
    SetInt = 4,
    SetFloat = 5,
    SetIntRand = 6,
    SetIntRandMin = 7,
    SetFloatRand = 8,
    SetFloatRandMin = 9,
    SetVarSelfX = 10,
    SetVarSelfY = 11,
    SetVarSelfZ = 12,
    MathIntAdd = 13,
    MathIntSub = 14,
    MathIntMul = 15,
    MathIntDiv = 16,
    MathIntMod = 17,
    MathInc = 18,
    MathDec = 19,
    MathFloatAdd = 20,
    MathFloatSub = 21,
    MathFloatMul = 22,
    MathFloatDiv = 23,
    MathFloatMod = 24,
    MathLineAngle = 25,
    MathReduceAngle = 26,
    CmpInt = 27,
    CmpFloat = 28,
    JumpLss = 29,
    JumpLeq = 30,
    JumpEqu = 31,
    JumpGre = 32,
    JumpGeq = 33,
    JumpNeq = 34,
    Call = 35,
    Ret = 36,
    CallLss = 37,
    CallLeq = 38,
    CallEqu = 39,
    CallGre = 40,
    CallGeq = 41,
    CallNeq = 42,
    MovePosition = 43,
    MoveAxisSpeed = 44,
    MoveVelocity = 45,
    MoveAngularVelocity = 46,
    MoveSpeed = 47,
    MoveAcceleration = 48,
    MoveRand = 49,
    MoveRandInBounds = 50,
    MoveTowardsPlayer = 51,
    MoveVelocityInterpDecelerate = 52,
    MoveVelocityInterpDecelerateFast = 53,
    MoveVelocityInterpAccelerate = 54,
    MoveVelocityInterpAccelerateFast = 55,
    MovePositionInterpLinear = 56,
    MovePositionInterpDecelerate = 57,
    MovePositionInterpDecelerateFast = 58,
    MovePositionInterpAccelerate = 59,
    MovePositionInterpAccelerateFast = 60,
    MoveAsInterpDecelerate = 61,
    MoveAsInterpDecelerateFast = 62,
    MoveAsInterpAccelerate = 63,
    MoveAsInterpAccelerateFast = 64,
    MoveBoundsSet = 65,
    MoveBoundsDisable = 66,
    BulletFanAimed = 67,
    BulletFan = 68,
    BulletCircleAimed = 69,
    BulletCircle = 70,
    BulletOffsetCircleAimed = 71,
    BulletOffsetCircle = 72,
    BulletRandomAngle = 73,
    BulletRandomSpeed = 74,
    BulletRandom = 75,
    ShootInterval = 76,
    ShootIntervalDelayed = 77,
    ShootDisable = 78,
    ShootEnable = 79,
    ShootNow = 80,
    ShootOffset = 81,
    BulletEffects = 82,
    BulletCancel = 83,
    BulletSound = 84,
    LaserCreate = 85,
    LaserCreateAimed = 86,
    LaserIndex = 87,
    LaserRotate = 88,
    LaserRotateFromPlayer = 89,
    LaserOffset = 90,
    LaserTest = 91,
    LaserCancel = 92,
    SpellcardStart = 93,
    SpellcardEnd = 94,
    EnemyCreate = 95,
    EnemyKillAll = 96,
    AnmSetMain = 97,
    AnmSetPoses = 98,
    AnmSetSlot = 99,
    AnmDeathEffects = 100,
    BossSet = 101,
    SpellcardEffect = 102,
    EnemySetHitbox = 103,
    EnemyFlagCollision = 104,
    EnemyFlagCanTakeDamage = 105,
    EffectSound = 106,
    EnemyFlagsDeath = 107,
    DeathCallbackSub = 108,
    EnemyInterruptSet = 109,
    EnemyInterrupt = 110,
    EnemyLifeSet = 111,
    PhaseTimerSet = 112,
    LifeCallbackThreshold = 113,
    LifeCallbackSub = 114,
    TimerCallbackThreshold = 115,
    TimerCallbackSub = 116,
    EnemyFlagInteractable = 117,
    EffectParticle = 118,
    DropItems = 119,
    AnmFlagRotation = 120,
    ExInsCall = 121,
    ExInsRepeat = 122,
    EclTimeAdd = 123,
    DropItemId = 124,
    StdUnpause = 125,
    BossSetLifeCount = 126,
    DebugWatch = 127,
    AnmInterruptMain = 128,
    AnmInterruptSlot = 129,
    EnemyFlagDisableCallstack = 130,
    BulletRankInfluence = 131,
    EnemyFlagInvisible = 132,
    PhaseAdvance = 133,
    LaserClearAll = 134,
    SpellcardFlagTimeout = 135,
}

impl EclOpcode {
    #[must_use]
    pub fn from_raw(raw: i32) -> Option<Self> {
        use EclOpcode::*;
        let ops = [
            Nop,
            EnemyDelete,
            Jump,
            Loop,
            SetInt,
            SetFloat,
            SetIntRand,
            SetIntRandMin,
            SetFloatRand,
            SetFloatRandMin,
            SetVarSelfX,
            SetVarSelfY,
            SetVarSelfZ,
            MathIntAdd,
            MathIntSub,
            MathIntMul,
            MathIntDiv,
            MathIntMod,
            MathInc,
            MathDec,
            MathFloatAdd,
            MathFloatSub,
            MathFloatMul,
            MathFloatDiv,
            MathFloatMod,
            MathLineAngle,
            MathReduceAngle,
            CmpInt,
            CmpFloat,
            JumpLss,
            JumpLeq,
            JumpEqu,
            JumpGre,
            JumpGeq,
            JumpNeq,
            Call,
            Ret,
            CallLss,
            CallLeq,
            CallEqu,
            CallGre,
            CallGeq,
            CallNeq,
            MovePosition,
            MoveAxisSpeed,
            MoveVelocity,
            MoveAngularVelocity,
            MoveSpeed,
            MoveAcceleration,
            MoveRand,
            MoveRandInBounds,
            MoveTowardsPlayer,
            MoveVelocityInterpDecelerate,
            MoveVelocityInterpDecelerateFast,
            MoveVelocityInterpAccelerate,
            MoveVelocityInterpAccelerateFast,
            MovePositionInterpLinear,
            MovePositionInterpDecelerate,
            MovePositionInterpDecelerateFast,
            MovePositionInterpAccelerate,
            MovePositionInterpAccelerateFast,
            MoveAsInterpDecelerate,
            MoveAsInterpDecelerateFast,
            MoveAsInterpAccelerate,
            MoveAsInterpAccelerateFast,
            MoveBoundsSet,
            MoveBoundsDisable,
            BulletFanAimed,
            BulletFan,
            BulletCircleAimed,
            BulletCircle,
            BulletOffsetCircleAimed,
            BulletOffsetCircle,
            BulletRandomAngle,
            BulletRandomSpeed,
            BulletRandom,
            ShootInterval,
            ShootIntervalDelayed,
            ShootDisable,
            ShootEnable,
            ShootNow,
            ShootOffset,
            BulletEffects,
            BulletCancel,
            BulletSound,
            LaserCreate,
            LaserCreateAimed,
            LaserIndex,
            LaserRotate,
            LaserRotateFromPlayer,
            LaserOffset,
            LaserTest,
            LaserCancel,
            SpellcardStart,
            SpellcardEnd,
            EnemyCreate,
            EnemyKillAll,
            AnmSetMain,
            AnmSetPoses,
            AnmSetSlot,
            AnmDeathEffects,
            BossSet,
            SpellcardEffect,
            EnemySetHitbox,
            EnemyFlagCollision,
            EnemyFlagCanTakeDamage,
            EffectSound,
            EnemyFlagsDeath,
            DeathCallbackSub,
            EnemyInterruptSet,
            EnemyInterrupt,
            EnemyLifeSet,
            PhaseTimerSet,
            LifeCallbackThreshold,
            LifeCallbackSub,
            TimerCallbackThreshold,
            TimerCallbackSub,
            EnemyFlagInteractable,
            EffectParticle,
            DropItems,
            AnmFlagRotation,
            ExInsCall,
            ExInsRepeat,
            EclTimeAdd,
            DropItemId,
            StdUnpause,
            BossSetLifeCount,
            DebugWatch,
            AnmInterruptMain,
            AnmInterruptSlot,
            EnemyFlagDisableCallstack,
            BulletRankInfluence,
            EnemyFlagInvisible,
            PhaseAdvance,
            LaserClearAll,
            SpellcardFlagTimeout,
        ];
        ops.get(raw as usize).copied()
    }
}

/// `enum TimelineOpcode`
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimelineOpcode {
    EnemyCreate = 0,
    DummyCreate = 1,
    EnemyCreateMirror = 2,
    DummyCreateMirror = 3,
    EnemyCreateRandom = 4,
    DummyCreateRandom = 5,
    EnemyCreateMirrorRandom = 6,
    DummyCreateMirrorRandom = 7,
    MsgRead = 8,
    MsgWait = 9,
    BossInterrupt = 10,
    PlayerPower = 11,
    BossWait = 12,
}

impl TimelineOpcode {
    #[must_use]
    pub fn from_raw(raw: i32) -> Option<Self> {
        use TimelineOpcode::*;
        let ops = [
            EnemyCreate,
            DummyCreate,
            EnemyCreateMirror,
            DummyCreateMirror,
            EnemyCreateRandom,
            DummyCreateRandom,
            EnemyCreateMirrorRandom,
            DummyCreateMirrorRandom,
            MsgRead,
            MsgWait,
            BossInterrupt,
            PlayerPower,
            BossWait,
        ];
        ops.get(raw as usize).copied()
    }
}

// ---------------------------------------------------------------------------
// Raw instruction structures
// ---------------------------------------------------------------------------

/// `struct TimelineEnemyCreateArgs` (0x14 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct TimelineEnemyCreateArgs {
    pub pos: D3DXVECTOR3,
    pub sub_life: u16,
    pub item_drop: u16,
    pub score: u32,
}

/// `struct TimelineInstr` — a 8-byte header followed by `args[]`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct TimelineInstr {
    pub time: i16,
    pub arg0: i16,
    pub op_code: i16,
    pub size: i16,
    pub args: [u8; 0],
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EclRawInstrAnmSetDeathArgs {
    pub death_particle: i8,
    pub death_spark_particle: i8,
    pub unk_particle: i8,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EclRawInstrBulletArgs {
    pub sprite: i16,
    pub color: i16,
    pub count1: i32,
    pub count2: i32,
    pub speed1: f32,
    pub speed2: f32,
    pub angle1: f32,
    pub angle2: f32,
    pub flags: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EclRawInstrLaserArgs {
    pub sprite: i16,
    pub color: i16,
    pub angle: f32,
    pub speed: f32,
    pub start_offset: f32,
    pub end_offset: f32,
    pub max_length: f32,
    pub max_width: f32,
    pub start_time: i32,
    pub duration: i32,
    pub despawn_duration: i32,
    pub hitbox_start_time: i32,
    pub hitbox_end_delay: i32,
    pub flags: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EclRawInstrSpellcardEffectArgs {
    pub color_id: i32,
    pub direction: D3DXVECTOR3,
    pub radius: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EclRawInstrLaserOffsetArgs {
    pub laser_id: i32,
    pub offset: D3DXVECTOR3,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EclRawInstrSpellcardStartArgs {
    pub spellcard_sprite: i16,
    pub spellcard_id: i16,
    pub spellcard_name: [u8; 34],
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EclRawInstrEnemyCreateArgs {
    pub sub_id: i32,
    pub pos: D3DXVECTOR3,
    pub life: i16,
    pub item_drop: i16,
    pub score: i32,
}

/// `struct EclRawInstr` — 0xc-byte header plus flexible `args[]`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EclRawInstr {
    pub time: i32,
    pub op_code: i16,
    pub offset_to_next: i16,
    pub unreferenced0: [u8; 1],
    /// One bit per difficulty: `1` skips the instruction on that difficulty.
    pub skip_for_difficulty: u8,
    pub unreferenced1: [u8; 2],
    pub args: [u8; 0],
}

impl EclRawInstr {
    pub const HEADER_SIZE: usize = 0xc;
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EclRawHeader {
    pub sub_count: i16,
    pub main_count: i16,
    pub timeline_offsets: [*mut TimelineInstr; 3],
    pub sub_offsets: [*mut EclRawInstr; 0],
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(size_of::<EclRawInstr>() == 0xc);
#[cfg(target_pointer_width = "32")]
const _: () = assert!(size_of::<TimelineInstr>() == 0x8);
#[cfg(target_pointer_width = "32")]
const _: () = assert!(size_of::<EclRawInstrBulletArgs>() == 0x20);
#[cfg(target_pointer_width = "32")]
const _: () = assert!(size_of::<EclRawInstrLaserArgs>() == 0x34);
#[cfg(target_pointer_width = "32")]
const _: () = assert!(size_of::<EclRawInstrSpellcardStartArgs>() == 0x26);
#[cfg(target_pointer_width = "32")]
const _: () = assert!(size_of::<EclRawHeader>() == 0x10);

// ---------------------------------------------------------------------------
// Raw argument readers (mirror the GET_*_ARG macros)
// ---------------------------------------------------------------------------

fn le_i16(b: &[u8], off: usize) -> Option<i16> {
    b.get(off..off + 2)
        .and_then(|s| s.try_into().ok())
        .map(i16::from_le_bytes)
}

fn le_u16(b: &[u8], off: usize) -> Option<u16> {
    b.get(off..off + 2)
        .and_then(|s| s.try_into().ok())
        .map(u16::from_le_bytes)
}

fn le_i32(b: &[u8], off: usize) -> Option<i32> {
    b.get(off..off + 4)
        .and_then(|s| s.try_into().ok())
        .map(i32::from_le_bytes)
}

fn le_u32(b: &[u8], off: usize) -> Option<u32> {
    b.get(off..off + 4)
        .and_then(|s| s.try_into().ok())
        .map(u32::from_le_bytes)
}

fn le_f32(b: &[u8], off: usize) -> Option<f32> {
    b.get(off..off + 4)
        .and_then(|s| s.try_into().ok())
        .map(f32::from_le_bytes)
}

fn le_vec3(b: &[u8], off: usize) -> Option<D3DXVECTOR3> {
    Some(D3DXVECTOR3::new(
        le_f32(b, off)?,
        le_f32(b, off + 4)?,
        le_f32(b, off + 8)?,
    ))
}

pub trait EclFromBytes: Sized {
    const BYTE_SIZE: usize;
    fn from_ecl_bytes(b: &[u8]) -> Option<Self>;
}

impl EclFromBytes for D3DXVECTOR3 {
    const BYTE_SIZE: usize = 12;
    fn from_ecl_bytes(b: &[u8]) -> Option<Self> {
        le_vec3(b, 0)
    }
}

impl EclFromBytes for crate::core::Float3 {
    const BYTE_SIZE: usize = 12;
    fn from_ecl_bytes(b: &[u8]) -> Option<Self> {
        Some(Self {
            x: le_f32(b, 0)?,
            y: le_f32(b, 4)?,
            z: le_f32(b, 8)?,
        })
    }
}

impl EclFromBytes for EclRawInstrAnmSetDeathArgs {
    const BYTE_SIZE: usize = 3;
    fn from_ecl_bytes(b: &[u8]) -> Option<Self> {
        Some(Self {
            death_particle: *b.first()? as i8,
            death_spark_particle: *b.get(1)? as i8,
            unk_particle: *b.get(2)? as i8,
        })
    }
}

impl EclFromBytes for EclRawInstrBulletArgs {
    const BYTE_SIZE: usize = 0x20;
    fn from_ecl_bytes(b: &[u8]) -> Option<Self> {
        Some(Self {
            sprite: le_i16(b, 0)?,
            color: le_i16(b, 2)?,
            count1: le_i32(b, 4)?,
            count2: le_i32(b, 8)?,
            speed1: le_f32(b, 12)?,
            speed2: le_f32(b, 16)?,
            angle1: le_f32(b, 20)?,
            angle2: le_f32(b, 24)?,
            flags: le_i32(b, 28)?,
        })
    }
}

impl EclFromBytes for EclRawInstrLaserArgs {
    const BYTE_SIZE: usize = 0x34;
    fn from_ecl_bytes(b: &[u8]) -> Option<Self> {
        Some(Self {
            sprite: le_i16(b, 0)?,
            color: le_i16(b, 2)?,
            angle: le_f32(b, 4)?,
            speed: le_f32(b, 8)?,
            start_offset: le_f32(b, 12)?,
            end_offset: le_f32(b, 16)?,
            max_length: le_f32(b, 20)?,
            max_width: le_f32(b, 24)?,
            start_time: le_i32(b, 28)?,
            duration: le_i32(b, 32)?,
            despawn_duration: le_i32(b, 36)?,
            hitbox_start_time: le_i32(b, 40)?,
            hitbox_end_delay: le_i32(b, 44)?,
            flags: le_i32(b, 48)?,
        })
    }
}

impl EclFromBytes for EclRawInstrSpellcardEffectArgs {
    const BYTE_SIZE: usize = 0x14;
    fn from_ecl_bytes(b: &[u8]) -> Option<Self> {
        Some(Self {
            color_id: le_i32(b, 0)?,
            direction: le_vec3(b, 4)?,
            radius: le_f32(b, 16)?,
        })
    }
}

impl EclFromBytes for EclRawInstrLaserOffsetArgs {
    const BYTE_SIZE: usize = 0x10;
    fn from_ecl_bytes(b: &[u8]) -> Option<Self> {
        Some(Self {
            laser_id: le_i32(b, 0)?,
            offset: le_vec3(b, 4)?,
        })
    }
}

impl EclFromBytes for EclRawInstrSpellcardStartArgs {
    const BYTE_SIZE: usize = 0x26;
    fn from_ecl_bytes(b: &[u8]) -> Option<Self> {
        let mut spellcard_name = [0u8; 34];
        spellcard_name.copy_from_slice(b.get(4..38)?);
        Some(Self {
            spellcard_sprite: le_i16(b, 0)?,
            spellcard_id: le_i16(b, 2)?,
            spellcard_name,
        })
    }
}

impl EclFromBytes for EclRawInstrEnemyCreateArgs {
    const BYTE_SIZE: usize = 0x18;
    fn from_ecl_bytes(b: &[u8]) -> Option<Self> {
        Some(Self {
            sub_id: le_i32(b, 0)?,
            pos: le_vec3(b, 4)?,
            life: le_i16(b, 16)?,
            item_drop: le_i16(b, 18)?,
            score: le_i32(b, 20)?,
        })
    }
}

#[must_use]
pub fn arg_i32(instr: usize, n: usize) -> i32 {
    if instr == 0 {
        return 0;
    }
    with_ecl_bytes(|bytes| le_i32(bytes, instr + EclRawInstr::HEADER_SIZE + n * 4).unwrap_or(0))
}

#[must_use]
pub fn arg_f32(instr: usize, n: usize) -> f32 {
    if instr == 0 {
        return 0.0;
    }
    with_ecl_bytes(|bytes| le_f32(bytes, instr + EclRawInstr::HEADER_SIZE + n * 4).unwrap_or(0.0))
}

#[must_use]
pub fn arg_i16(instr: usize, n: usize) -> i16 {
    if instr == 0 {
        return 0;
    }
    with_ecl_bytes(|bytes| le_i16(bytes, instr + EclRawInstr::HEADER_SIZE + n * 2).unwrap_or(0))
}

#[must_use]
pub fn arg_struct<T: EclFromBytes>(instr: usize, n: usize) -> T {
    with_ecl_bytes(|bytes| {
        let start = instr + EclRawInstr::HEADER_SIZE + n * T::BYTE_SIZE;
        T::from_ecl_bytes(bytes.get(start..).unwrap_or(&[]))
            .expect("ECL instruction argument out of bounds")
    })
}

#[must_use]
fn instr_header(instr: usize) -> Option<EclRawInstr> {
    if instr == 0 {
        return None;
    }
    with_ecl_bytes(|bytes| {
        Some(EclRawInstr {
            time: le_i32(bytes, instr)?,
            op_code: le_i16(bytes, instr + 4)?,
            offset_to_next: le_i16(bytes, instr + 6)?,
            unreferenced0: [*bytes.get(instr + 8)?],
            skip_for_difficulty: *bytes.get(instr + 9)?,
            unreferenced1: [*bytes.get(instr + 10)?, *bytes.get(instr + 11)?],
            args: [],
        })
    })
}

#[must_use]
fn instr_next(instr: usize) -> usize {
    if instr == 0 {
        return 0;
    }
    instr_header(instr)
        .map(|hdr| instr.wrapping_add(hdr.offset_to_next as usize))
        .unwrap_or(0)
}

#[must_use]
fn instr_add(instr: usize, offset: i32) -> usize {
    if instr == 0 {
        return 0;
    }
    instr.wrapping_add(offset as isize as usize)
}

#[must_use]
pub fn timeline_offset() -> usize {
    ECL_STORAGE.with(|s| s.borrow().timeline_offset)
}

#[must_use]
pub fn timeline_header(offset: usize) -> Option<TimelineInstr> {
    if offset == 0 {
        return None;
    }
    with_ecl_bytes(|bytes| {
        Some(TimelineInstr {
            time: le_i16(bytes, offset)?,
            arg0: le_i16(bytes, offset + 2)?,
            op_code: le_i16(bytes, offset + 4)?,
            size: le_i16(bytes, offset + 6)?,
            args: [],
        })
    })
}

#[must_use]
pub fn timeline_enemy_create_args(offset: usize) -> TimelineEnemyCreateArgs {
    with_ecl_bytes(|bytes| {
        let base = offset + size_of::<TimelineInstr>();
        TimelineEnemyCreateArgs {
            pos: le_vec3(bytes, base).unwrap_or(D3DXVECTOR3::new(0.0, 0.0, 0.0)),
            sub_life: le_u16(bytes, base + 12).unwrap_or(0),
            item_drop: le_u16(bytes, base + 14).unwrap_or(0),
            score: le_u32(bytes, base + 16).unwrap_or(0),
        }
    })
}

#[must_use]
pub fn timeline_pos(offset: usize) -> D3DXVECTOR3 {
    with_ecl_bytes(|bytes| {
        le_vec3(bytes, offset + size_of::<TimelineInstr>())
            .unwrap_or(D3DXVECTOR3::new(0.0, 0.0, 0.0))
    })
}

#[must_use]
pub fn timeline_u32(offset: usize, n: usize) -> u32 {
    with_ecl_bytes(|bytes| {
        le_u32(bytes, offset + size_of::<TimelineInstr>() + n * 4).unwrap_or(0)
    })
}

#[must_use]
pub fn timeline_advance(offset: usize, size: i16) -> usize {
    if offset == 0 || size <= 0 {
        return 0;
    }
    offset.wrapping_add(size as usize)
}

// ---------------------------------------------------------------------------
// ECL variables
// ---------------------------------------------------------------------------

/// A resolved ECL variable: either a mutable borrow into the context/enemy
/// or a literal (the C++ code returns `EclVarId *` itself for immediate values).
#[derive(Debug)]
pub enum EclVarRef<'a> {
    Int(&'a mut i32),
    Float(&'a mut f32),
    LiteralInt(i32),
    LiteralFloat(f32),
}

impl EclVarRef<'_> {
    #[must_use]
    pub fn value_type(&self) -> EclValueType {
        match self {
            EclVarRef::Int(_) => EclValueType::Int,
            EclVarRef::Float(_) => EclValueType::Float,
            EclVarRef::LiteralInt(_) => EclValueType::Undefined,
            EclVarRef::LiteralFloat(_) => EclValueType::Undefined,
        }
    }

    #[must_use]
    pub fn as_i32(&self) -> i32 {
        match self {
            EclVarRef::Int(p) => **p,
            EclVarRef::Float(p) => p.to_bits() as i32,
            EclVarRef::LiteralInt(v) => *v,
            EclVarRef::LiteralFloat(v) => v.to_bits() as i32,
        }
    }

    #[must_use]
    pub fn as_f32(&self) -> f32 {
        match self {
            EclVarRef::Int(p) => f32::from_bits(**p as u32),
            EclVarRef::Float(p) => **p,
            EclVarRef::LiteralInt(v) => f32::from_bits(*v as u32),
            EclVarRef::LiteralFloat(v) => *v,
        }
    }

    pub fn set_i32(&mut self, value: i32) {
        match self {
            EclVarRef::Int(p) => **p = value,
            EclVarRef::Float(p) => **p = f32::from_bits(value as u32),
            EclVarRef::LiteralInt(_) | EclVarRef::LiteralFloat(_) => {}
        }
    }

    pub fn set_f32(&mut self, value: f32) {
        self.set_i32(value.to_bits() as i32);
    }
}

/// `static i32 *ResolveOperand(Enemy *, EclVarId *, EclValueType *)`.
pub fn ResolveOperand<'a>(
    enemy: &'a mut Enemy,
    id: i32,
    mut value_type: Option<&mut EclValueType>,
) -> EclVarRef<'a> {
    set_type(&mut value_type, EclValueType::Undefined);
    match id {
        x if x == EclVarId::I0 as i32 => {
            set_type(&mut value_type, EclValueType::Int);
            EclVarRef::Int(&mut enemy.current_context.int0)
        }
        x if x == EclVarId::I1 as i32 => {
            set_type(&mut value_type, EclValueType::Int);
            EclVarRef::Int(&mut enemy.current_context.int1)
        }
        x if x == EclVarId::I2 as i32 => {
            set_type(&mut value_type, EclValueType::Int);
            EclVarRef::Int(&mut enemy.current_context.int2)
        }
        x if x == EclVarId::I3 as i32 => {
            set_type(&mut value_type, EclValueType::Int);
            EclVarRef::Int(&mut enemy.current_context.int3)
        }
        x if x == EclVarId::F0 as i32 => {
            set_type(&mut value_type, EclValueType::Float);
            EclVarRef::Float(&mut enemy.current_context.float0)
        }
        x if x == EclVarId::F1 as i32 => {
            set_type(&mut value_type, EclValueType::Float);
            EclVarRef::Float(&mut enemy.current_context.float1)
        }
        x if x == EclVarId::F2 as i32 => {
            set_type(&mut value_type, EclValueType::Float);
            EclVarRef::Float(&mut enemy.current_context.float2)
        }
        x if x == EclVarId::F3 as i32 => {
            set_type(&mut value_type, EclValueType::Float);
            EclVarRef::Float(&mut enemy.current_context.float3)
        }
        x if x == EclVarId::Ic0 as i32 => {
            set_type(&mut value_type, EclValueType::Int);
            EclVarRef::Int(&mut enemy.current_context.counter0)
        }
        x if x == EclVarId::Ic1 as i32 => {
            set_type(&mut value_type, EclValueType::Int);
            EclVarRef::Int(&mut enemy.current_context.counter1)
        }
        x if x == EclVarId::Ic2 as i32 => {
            set_type(&mut value_type, EclValueType::Int);
            EclVarRef::Int(&mut enemy.current_context.counter2)
        }
        x if x == EclVarId::Ic3 as i32 => {
            set_type(&mut value_type, EclValueType::Int);
            EclVarRef::Int(&mut enemy.current_context.counter3)
        }
        x if x == EclVarId::Difficulty as i32 => {
            set_type(&mut value_type, EclValueType::Readonly);
            EclVarRef::LiteralInt(game_manager(|g| g.difficulty))
        }
        x if x == EclVarId::Rank as i32 => {
            set_type(&mut value_type, EclValueType::Readonly);
            EclVarRef::LiteralInt(game_manager(|g| g.rank))
        }
        x if x == EclVarId::SelfPosX as i32 => {
            set_type(&mut value_type, EclValueType::Float);
            EclVarRef::Float(&mut enemy.position.x)
        }
        x if x == EclVarId::SelfPosY as i32 => {
            set_type(&mut value_type, EclValueType::Float);
            EclVarRef::Float(&mut enemy.position.y)
        }
        x if x == EclVarId::SelfPosZ as i32 => {
            set_type(&mut value_type, EclValueType::Float);
            EclVarRef::Float(&mut enemy.position.z)
        }
        x if x == EclVarId::PlayerPosX as i32
            || x == EclVarId::PlayerPosY as i32
            || x == EclVarId::PlayerPosZ as i32 =>
        {
            set_type(&mut value_type, EclValueType::Readonly);
            let idx = match x {
                v if v == EclVarId::PlayerPosX as i32 => 0,
                v if v == EclVarId::PlayerPosY as i32 => 1,
                _ => 2,
            };
            EclVarRef::LiteralFloat(player(|p| match idx {
                0 => p.position.x,
                1 => p.position.y,
                _ => p.position.z,
            }))
        }
        x if x == EclVarId::PlayerAngle as i32 => {
            set_type(&mut value_type, EclValueType::Readonly);
            EclVarRef::LiteralFloat(player(|p| p.AngleTo(&enemy.position)))
        }
        x if x == EclVarId::EnemyTimer as i32 => {
            set_type(&mut value_type, EclValueType::Int);
            EclVarRef::Int(&mut enemy.phase_timer.current)
        }
        x if x == EclVarId::PlayerDistance as i32 => {
            set_type(&mut value_type, EclValueType::Readonly);
            let pos = player(|p| p.position);
            let delta = pos - enemy.position;
            EclVarRef::LiteralFloat(delta.length())
        }
        x if x == EclVarId::EnemyLife as i32 => {
            set_type(&mut value_type, EclValueType::Int);
            EclVarRef::Int(&mut enemy.life)
        }
        x if x == EclVarId::PlayerShot as i32 => {
            set_type(&mut value_type, EclValueType::Int);
            EclVarRef::LiteralInt(current_shottype())
        }
        _ => EclVarRef::LiteralInt(id),
    }
}

/// C++ `MATH_INC`/`MATH_DEC` mutate the pointer returned by `ResolveOperand` directly,
/// even for readonly variables. Apply those backing-field mutations explicitly.
fn math_inc_dec_readonly(enemy: &mut Enemy, var_id: i32, delta: i32) -> bool {
    let _ = enemy;
    match var_id {
        x if x == EclVarId::Difficulty as i32 => {
            game_manager(|g| g.difficulty = g.difficulty.wrapping_add(delta));
        }
        x if x == EclVarId::Rank as i32 => {
            game_manager(|g| g.rank = g.rank.wrapping_add(delta));
        }
        x if x == EclVarId::PlayerPosX as i32
            || x == EclVarId::PlayerPosY as i32
            || x == EclVarId::PlayerPosZ as i32 =>
        {
            let idx = match x {
                v if v == EclVarId::PlayerPosX as i32 => 0,
                v if v == EclVarId::PlayerPosY as i32 => 1,
                _ => 2,
            };
            player(|p| {
                let field = match idx {
                    0 => &mut p.position.x,
                    1 => &mut p.position.y,
                    _ => &mut p.position.z,
                };
                let bits = (*field).to_bits() as i32;
                *field = f32::from_bits(bits.wrapping_add(delta) as u32);
            });
        }
        _ => return false,
    }
    true
}

fn set_type(value_type: &mut Option<&mut EclValueType>, value: EclValueType) {
    if let Some(out) = value_type.as_deref_mut() {
        *out = value;
    }
}

#[must_use]
pub fn current_shottype() -> i32 {
    game_manager(|g| shottype_id(i32::from(g.character), i32::from(g.shot_type)))
}

#[must_use]
pub fn shottype_id(character: i32, shot_type: i32) -> i32 {
    character * 2 + shot_type
}

/// `static f32 *ResolveFloatOperand(Enemy *, f32 *, EclValueType *)`.
pub fn ResolveFloatOperand<'a>(
    enemy: &'a mut Enemy,
    value: f32,
    value_type: Option<&mut EclValueType>,
) -> EclVarRef<'a> {
    // C++ converts `*eclVarId` from `f32` to `i32` (`i32 varId = *eclVarId;`),
    // so ECL float variable ids are stored as `-10005.0f`..`-10025.0f`, not
    // raw integer bit patterns.
    let var_id = value as i32;
    match ResolveOperand(enemy, var_id, value_type) {
        // Read-only integer variables are backed by real pointers in C++, so
        // reading them through `ResolveFloatOperand` reinterprets those integer
        // bits as a float rather than treating the id as an immediate.
        EclVarRef::LiteralInt(bits)
            if matches!(
                var_id,
                v if v == EclVarId::Difficulty as i32
                    || v == EclVarId::Rank as i32
                    || v == EclVarId::PlayerShot as i32
            ) =>
        {
            EclVarRef::LiteralFloat(f32::from_bits(bits as u32))
        }
        EclVarRef::LiteralInt(_) => EclVarRef::LiteralFloat(value),
        other => other,
    }
}

/// `static void ScriptSet(Enemy *, EclVarId, void *)`.
pub fn ScriptSet(enemy: &mut Enemy, out_id: i32, value: EclVarRef<'_>) {
    let mut out_type = EclValueType::Undefined;
    let mut out = ResolveOperand(enemy, out_id, Some(&mut out_type));
    match out_type {
        EclValueType::Int => out.set_i32(value.as_i32()),
        EclValueType::Float => out.set_f32(value.as_f32()),
        _ => {}
    }
}

fn math_binary(enemy: &mut Enemy, out_id: i32, lhs: i32, rhs: i32, op: u8) {
    let l_i = ResolveOperand(enemy, lhs, None).as_i32();
    let r_i = ResolveOperand(enemy, rhs, None).as_i32();
    let l_f = ResolveFloatOperand(enemy, f32::from_bits(lhs as u32), None).as_f32();
    let r_f = ResolveFloatOperand(enemy, f32::from_bits(rhs as u32), None).as_f32();
    let mut out_type = EclValueType::Undefined;
    let mut out = ResolveOperand(enemy, out_id, Some(&mut out_type));
    match out_type {
        EclValueType::Int => {
            let result = match op {
                0 => l_i.wrapping_add(r_i),
                1 => l_i.wrapping_sub(r_i),
                2 => l_i.wrapping_mul(r_i),
                3 => l_i.wrapping_div(r_i),
                4 => l_i.wrapping_rem(r_i),
                _ => l_i,
            };
            out.set_i32(result);
        }
        EclValueType::Float => {
            let result = match op {
                0 => l_f + r_f,
                1 => l_f - r_f,
                2 => l_f * r_f,
                3 => l_f / r_f,
                4 => l_f % r_f,
                _ => l_f,
            };
            out.set_f32(result);
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// EnemyScripts
// ---------------------------------------------------------------------------

/// `struct EnemyScriptsStar` (0x160 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EnemyScriptsStar {
    pub unreferenced0: [u8; 0x80],
    pub star_angle_table: [f32; 6],
    pub unreferenced1: [u8; 0x68],
    pub coords: [D3DXVECTOR3; 8],
}

impl Default for EnemyScriptsStar {
    fn default() -> Self {
        Self {
            unreferenced0: [0; 0x80],
            star_angle_table: [0.0; 6],
            unreferenced1: [0; 0x68],
            coords: [D3DXVECTOR3::default(); 8],
        }
    }
}

/// `struct EnemyScripts` (0x16c bytes on the original 32-bit build).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EnemyScripts {
    pub ecl_file: *mut EclRawHeader,
    pub sub_table: *mut *mut EclRawInstr,
    pub timeline: *mut TimelineInstr,
    pub extra: EnemyScriptsStar,
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(size_of::<EnemyScriptsStar>() == 0x160);
#[cfg(target_pointer_width = "32")]
const _: () = assert!(size_of::<EnemyScripts>() == 0x16c);

impl Default for EnemyScripts {
    fn default() -> Self {
        Self {
            ecl_file: null_mut(),
            sub_table: null_mut(),
            timeline: null_mut(),
            extra: EnemyScriptsStar::default(),
        }
    }
}

#[derive(Default)]
struct LoadedEcl {
    bytes: Vec<u8>,
    sub_offsets: Vec<usize>,
    timeline_offset: usize,
}

thread_local! {
    static ECL_MANAGER: RefCell<EnemyScripts> =
        RefCell::new(EnemyScripts::default());
    /// Owns the loaded ECL script bytes and relocated sub/timeline byte offsets.
    static ECL_STORAGE: RefCell<LoadedEcl> = const {
        RefCell::new(LoadedEcl {
            bytes: Vec::new(),
            sub_offsets: Vec::new(),
            timeline_offset: 0,
        })
    };
}

fn with_ecl_bytes<R>(f: impl FnOnce(&[u8]) -> R) -> R {
    ECL_STORAGE.with(|s| f(&s.borrow().bytes))
}

pub fn ecl_manager<R>(f: impl FnOnce(&mut EnemyScripts) -> R) -> R {
    ECL_MANAGER.with(|cell| f(&mut cell.borrow_mut()))
}

/// `g_SpellcardScore` — 1.02h values (64 spellcards).
pub const SPELLCARD_SCORE: [i32; 64] = [
    200000, 200000, 200000, 200000, 200000, 200000, 200000, 250000, 250000, 250000, 250000, 250000,
    250000, 250000, 300000, 300000, 300000, 300000, 300000, 300000, 300000, 300000, 300000, 300000,
    300000, 300000, 300000, 300000, 300000, 300000, 300000, 300000, 400000, 400000, 400000, 400000,
    400000, 400000, 400000, 400000, 500000, 500000, 500000, 500000, 500000, 500000, 600000, 600000,
    600000, 600000, 600000, 700000, 700000, 700000, 700000, 700000, 700000, 700000, 700000, 700000,
    700000, 700000, 700000, 700000,
];

/// `ExInsn g_EclExInsn[]`.
/// The second argument is the byte offset of the instruction in `ECL_STORAGE` (or `0`).
pub type ExInsn = Option<fn(&mut Enemy, usize)>;
pub static ECL_EX_INSN: [ExInsn; 17] = [
    Some(enemy_ecl_instr::ScriptFreezeBullets),
    Some(enemy_ecl_instr::ScriptShootFromRandomPoint),
    Some(enemy_ecl_instr::ScriptStarPattern),
    Some(enemy_ecl_instr::ScriptGetShotTypeValues),
    Some(enemy_ecl_instr::ScriptFreezeOrSendOff),
    Some(enemy_ecl_instr::ScriptSideArcFans),
    Some(enemy_ecl_instr::ScriptSparkCircle),
    Some(enemy_ecl_instr::ScriptTwoRingShots),
    Some(enemy_ecl_instr::ScriptShootFromLargeBullets),
    Some(enemy_ecl_instr::ScriptSwirlStoppedBullets),
    Some(enemy_ecl_instr::ScriptSparksAndBombShield),
    Some(enemy_ecl_instr::ScriptScatterStoppedBullets),
    Some(enemy_ecl_instr::ScriptShootFromLasers),
    Some(enemy_ecl_instr::ScriptArenaCircleShots),
    Some(enemy_ecl_instr::ScriptShootAlongLasers),
    Some(enemy_ecl_instr::ScriptBurstAroundLargeBullets),
    Some(enemy_ecl_instr::ScriptFollowLife),
];

impl EnemyScripts {
    /// `ZunResult EnemyScripts::Load(const char *ecl)`.
    pub fn Load(&mut self, ecl_path: &str) -> ZunResult {
        let bytes = match file_system::open_path(ecl_path, FALSE) {
            Some(bytes) => bytes.into_boxed_slice(),
            None => {
                crate::core::GAME_ERROR_CONTEXT
                    .with(|ctx| ctx.borrow_mut().log(TH_ERR_ECLMANAGER_ENEMY_DATA_CORRUPT));
                return ZunResult::ZunError;
            }
        };
        if bytes.len() < 0x10 {
            return ZunResult::ZunError;
        }
        let sub_count_raw = i16::from_le_bytes([bytes[0], bytes[1]]);
        if sub_count_raw < 0 {
            return ZunResult::ZunError;
        }
        let sub_count = sub_count_raw as usize;
        let Some(sub_table_end) = 0x10usize.checked_add(sub_count * 4) else {
            return ZunResult::ZunError;
        };
        if sub_table_end > bytes.len() {
            return ZunResult::ZunError;
        }
        let timeline_off = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
        let len = bytes.len();
        let mut sub_offsets = Vec::with_capacity(sub_count);
        for i in 0..sub_count {
            let pos = 0x10 + i * 4;
            let off = u32::from_le_bytes([
                bytes[pos],
                bytes[pos + 1],
                bytes[pos + 2],
                bytes[pos + 3],
            ]) as usize;
            sub_offsets.push(if off == 0 || off >= len { 0 } else { off });
        }
        let timeline_offset = if timeline_off == 0 || timeline_off >= len {
            0
        } else {
            timeline_off
        };
        ECL_STORAGE.with(|storage| {
            *storage.borrow_mut() = LoadedEcl {
                bytes: bytes.into_vec(),
                sub_offsets,
                timeline_offset,
            };
        });
        self.ecl_file = null_mut();
        self.sub_table = null_mut();
        self.timeline = null_mut();
        ZunResult::ZunSuccess
    }

    /// `void EnemyScripts::Unload()`.
    pub fn Release(&mut self) {
        self.ecl_file = null_mut();
        self.sub_table = null_mut();
        self.timeline = null_mut();
        ECL_STORAGE.with(|storage| *storage.borrow_mut() = LoadedEcl::default());
    }

    /// `ZunResult EnemyScripts::SetContextSub(EclContext *, i16)`.
    pub fn StartSub(&self, ctx: &mut crate::enemy::EclContext, sub_id: i16) {
        if sub_id < 0 {
            ctx.current_instr = 0;
        } else {
            ctx.current_instr = ECL_STORAGE.with(|storage| {
                storage
                    .borrow()
                    .sub_offsets
                    .get(sub_id as usize)
                    .copied()
                    .unwrap_or(0)
            });
        }
        ctx.time.set(0);
        ctx.sub_id = sub_id as u16;
    }

    /// `ZunResult EnemyScripts::RunEcl(Enemy *)`.
    pub fn RunEnemy(&mut self, enemy: &mut Enemy) -> ZunResult {
        run_ecl(enemy)
    }

    /// `void EnemyScripts::DebugWatch(i32)` — dead code in the original.
    pub fn DebugWatch(&mut self, _value: i32) {}
}

/// Helper used by [`Enemy::CheckLifeCallback`] and friends.
pub fn set_context_sub(enemy: &mut Enemy, sub_id: i16) {
    ecl_manager(|mgr| mgr.StartSub(&mut enemy.current_context, sub_id));
}

// ---------------------------------------------------------------------------
// Small opcode helpers
// ---------------------------------------------------------------------------

fn ScriptMoveAngle(enemy: &mut Enemy, instr: usize) {
    let angle = ResolveFloatOperand(enemy, arg_f32(instr, 1), None).as_f32();
    let duration = arg_i32(instr, 0) as f32;
    let amount = arg_f32(instr, 2);
    enemy.move_interp_offset.x = angle.cos() * amount * duration / 2.0;
    enemy.move_interp_offset.y = angle.sin() * amount * duration / 2.0;
    enemy.move_interp_offset.z = 0.0;
    enemy.move_interp_initial_pos = enemy.position;
    enemy.move_interp_duration = arg_i32(instr, 0);
    enemy
        .move_interp_time
        .set(enemy.move_interp_duration);
    enemy.flags.set_movement_mode(EnemyMoveMode::Interp);
}

fn ScriptMovePos(enemy: &mut Enemy, instr: usize) {
    let new_pos = D3DXVECTOR3::new(
        ResolveFloatOperand(enemy, arg_f32(instr, 1), None).as_f32(),
        ResolveFloatOperand(enemy, arg_f32(instr, 2), None).as_f32(),
        ResolveFloatOperand(enemy, arg_f32(instr, 3), None).as_f32(),
    );
    enemy.move_interp_offset = new_pos - enemy.position;
    enemy.move_interp_initial_pos = enemy.position;
    enemy.move_interp_duration = arg_i32(instr, 0);
    enemy
        .move_interp_time
        .set(enemy.move_interp_duration);
    enemy.flags.set_movement_mode(EnemyMoveMode::Interp);
    enemy.axis_speed = D3DXVECTOR3::new(0.0, 0.0, 0.0);
}

fn ScriptMoveTime(enemy: &mut Enemy, instr: usize) {
    let angle = ResolveFloatOperand(enemy, enemy.angle, None).as_f32();
    let duration = arg_i32(instr, 0) as f32;
    enemy.move_interp_offset.x = angle.cos() * enemy.speed * duration / 2.0;
    enemy.move_interp_offset.y = angle.sin() * enemy.speed * duration / 2.0;
    enemy.move_interp_offset.z = 0.0;
    enemy.move_interp_initial_pos = enemy.position;
    enemy.move_interp_duration = arg_i32(instr, 0);
    enemy
        .move_interp_time
        .set(enemy.move_interp_duration);
    enemy.flags.set_movement_mode(EnemyMoveMode::Interp);
}

fn report_ecl_error(_message: &str) {
    // The release build's `ReportEclError` is an empty stub.
}

// ---------------------------------------------------------------------------
// The VM
// ---------------------------------------------------------------------------

/// `ZunResult EnemyScripts::RunEcl(Enemy *enemy)`.
pub fn run_ecl(enemy: &mut Enemy) -> ZunResult {
    'restart_sub_changed: loop {
        let mut cur = enemy.current_context.current_instr;
        if cur == 0 {
            return ZunResult::ZunError;
        }
        if enemy.pending_interrupt >= 0 {
            handle_interrupt(enemy, &mut cur);
            continue 'restart_sub_changed;
        }

        while let Some(hdr) = instr_header(cur) {
            if enemy.current_context.time.current != hdr.time {
                break;
            }
            let skip = hdr.skip_for_difficulty;
            let difficulty = game_manager(|g| g.difficulty);
            if skip & (1 << difficulty) == 0 {
                cur = instr_next(cur);
                enemy.current_context.current_instr = cur;
                continue;
            }

            let op = hdr.op_code as i32;
            let opcode = EclOpcode::from_raw(op);
            let mut do_jump = false;
            let mut do_call: Option<i32> = None;
            let mut do_ret = false;
            let mut do_interrupt = false;
            let mut delete_enemy = false;

            match opcode {
                    Some(EclOpcode::EnemyDelete) => delete_enemy = true,
                    Some(EclOpcode::Loop) => {
                        let mut var = ResolveOperand(enemy, arg_i32(cur, 2), None);
                        let value = var.as_i32() - 1;
                        var.set_i32(value);
                        if value > 0 {
                            do_jump = true;
                        }
                    }
                    Some(EclOpcode::Jump) => do_jump = true,
                    Some(EclOpcode::SetInt) | Some(EclOpcode::SetFloat) => {
                        let bits = ResolveOperand(enemy, arg_i32(cur, 1), None).as_i32();
                        ScriptSet(enemy, arg_i32(cur, 0), EclVarRef::LiteralInt(bits));
                    }
                    Some(EclOpcode::MathReduceAngle) => {
                        let mut var = ResolveOperand(enemy, arg_i32(cur, 0), None);
                        let reduced = reduce_angle(var.as_f32());
                        var.set_f32(reduced);
                    }
                    Some(EclOpcode::SetIntRand) => {
                        let range = ResolveOperand(enemy, arg_i32(cur, 1), None).as_i32() as u32;
                        let value = with_rng(|rng| rng.get_random_u32_in_range(range)) as i32;
                        ScriptSet(enemy, arg_i32(cur, 0), EclVarRef::LiteralInt(value));
                    }
                    Some(EclOpcode::SetIntRandMin) => {
                        let range = ResolveOperand(enemy, arg_i32(cur, 1), None).as_i32() as u32;
                        let minimum = ResolveOperand(enemy, arg_i32(cur, 2), None).as_i32();
                        let value =
                            with_rng(|rng| rng.get_random_u32_in_range(range)) as i32 + minimum;
                        ScriptSet(enemy, arg_i32(cur, 0), EclVarRef::LiteralInt(value));
                    }
                    Some(EclOpcode::SetFloatRand) => {
                        let range = ResolveFloatOperand(enemy, arg_f32(cur, 1), None).as_f32();
                        let value = with_rng(|rng| rng.get_random_f32_in_range(range));
                        ScriptSet(enemy, arg_i32(cur, 0), EclVarRef::LiteralFloat(value));
                    }
                    Some(EclOpcode::SetFloatRandMin) => {
                        let range = ResolveFloatOperand(enemy, arg_f32(cur, 1), None).as_f32();
                        let minimum = ResolveFloatOperand(enemy, arg_f32(cur, 2), None).as_f32();
                        let value = with_rng(|rng| rng.get_random_f32_in_range(range)) + minimum;
                        ScriptSet(enemy, arg_i32(cur, 0), EclVarRef::LiteralFloat(value));
                    }
                    Some(EclOpcode::SetVarSelfX) => {
                        let value = EclVarRef::LiteralFloat(enemy.position.x);
                        ScriptSet(enemy, arg_i32(cur, 0), value);
                    }
                    Some(EclOpcode::SetVarSelfY) => {
                        let value = EclVarRef::LiteralFloat(enemy.position.y);
                        ScriptSet(enemy, arg_i32(cur, 0), value);
                    }
                    Some(EclOpcode::SetVarSelfZ) => {
                        let value = EclVarRef::LiteralFloat(enemy.position.z);
                        ScriptSet(enemy, arg_i32(cur, 0), value);
                    }
                    Some(EclOpcode::MathIntAdd) | Some(EclOpcode::MathFloatAdd) => {
                        math_binary(enemy, arg_i32(cur, 0), arg_i32(cur, 1), arg_i32(cur, 2), 0);
                    }
                    Some(EclOpcode::MathIntSub) | Some(EclOpcode::MathFloatSub) => {
                        math_binary(enemy, arg_i32(cur, 0), arg_i32(cur, 1), arg_i32(cur, 2), 1);
                    }
                    Some(EclOpcode::MathIntMul) | Some(EclOpcode::MathFloatMul) => {
                        math_binary(enemy, arg_i32(cur, 0), arg_i32(cur, 1), arg_i32(cur, 2), 2);
                    }
                    Some(EclOpcode::MathIntDiv) | Some(EclOpcode::MathFloatDiv) => {
                        math_binary(enemy, arg_i32(cur, 0), arg_i32(cur, 1), arg_i32(cur, 2), 3);
                    }
                    Some(EclOpcode::MathIntMod) | Some(EclOpcode::MathFloatMod) => {
                        math_binary(enemy, arg_i32(cur, 0), arg_i32(cur, 1), arg_i32(cur, 2), 4);
                    }
                    Some(EclOpcode::MathLineAngle) => {
                        let x1 = ResolveFloatOperand(enemy, arg_f32(cur, 1), None).as_f32();
                        let y1 = ResolveFloatOperand(enemy, arg_f32(cur, 2), None).as_f32();
                        let y2 = ResolveFloatOperand(enemy, arg_f32(cur, 3), None).as_f32();
                        let x2 = ResolveFloatOperand(enemy, arg_f32(cur, 4), None).as_f32();
                        let mut out = ResolveOperand(enemy, arg_i32(cur, 0), None);
                        // Faithful to EclMathLineAngle's swapped lookups:
                        // atan2(x2 - y1, y2 - x1) with the C++ argument names
                        // (x1/y1/y2/x2 = args 1/2/3/4).
                        if out.value_type() == EclValueType::Float {
                            out.set_f32((x2 - y1).atan2(y2 - x1));
                        }
                    }
                    Some(EclOpcode::MathInc) => {
                        let id = arg_i32(cur, 0);
                        if !math_inc_dec_readonly(enemy, id, 1) {
                            let mut var = ResolveOperand(enemy, id, None);
                            let next = var.as_i32().wrapping_add(1);
                            var.set_i32(next);
                        }
                    }
                    Some(EclOpcode::MathDec) => {
                        let id = arg_i32(cur, 0);
                        if !math_inc_dec_readonly(enemy, id, -1) {
                            let mut var = ResolveOperand(enemy, id, None);
                            let next = var.as_i32().wrapping_sub(1);
                            var.set_i32(next);
                        }
                    }
                    Some(EclOpcode::CmpInt) => {
                        let lhs = ResolveOperand(enemy, arg_i32(cur, 0), None).as_i32();
                        let rhs = ResolveOperand(enemy, arg_i32(cur, 1), None).as_i32();
                        enemy.current_context.compare_register = compare(lhs, rhs);
                    }
                    Some(EclOpcode::CmpFloat) => {
                        let lhs = ResolveFloatOperand(enemy, arg_f32(cur, 0), None).as_f32();
                        let rhs = ResolveFloatOperand(enemy, arg_f32(cur, 1), None).as_f32();
                        enemy.current_context.compare_register = compare(lhs, rhs);
                    }
                    Some(EclOpcode::JumpLss) => {
                        do_jump = enemy.current_context.compare_register < 0
                    }
                    Some(EclOpcode::JumpLeq) => {
                        do_jump = enemy.current_context.compare_register <= 0
                    }
                    Some(EclOpcode::JumpEqu) => {
                        do_jump = enemy.current_context.compare_register == 0
                    }
                    Some(EclOpcode::JumpGre) => {
                        do_jump = enemy.current_context.compare_register > 0
                    }
                    Some(EclOpcode::JumpGeq) => {
                        do_jump = enemy.current_context.compare_register >= 0
                    }
                    Some(EclOpcode::JumpNeq) => {
                        do_jump = enemy.current_context.compare_register != 0
                    }
                    Some(EclOpcode::Call) => do_call = Some(arg_i32(cur, 0)),
                    Some(EclOpcode::CallLss) => {
                        let var = ResolveOperand(enemy, arg_i32(cur, 3), None);
                        if var.as_i32() < arg_i32(cur, 4) {
                            do_call = Some(arg_i32(cur, 0));
                        }
                    }
                    Some(EclOpcode::CallLeq) => {
                        let var = ResolveOperand(enemy, arg_i32(cur, 3), None);
                        if var.as_i32() <= arg_i32(cur, 4) {
                            do_call = Some(arg_i32(cur, 0));
                        }
                    }
                    Some(EclOpcode::CallEqu) => {
                        let var = ResolveOperand(enemy, arg_i32(cur, 3), None);
                        if var.as_i32() == arg_i32(cur, 4) {
                            do_call = Some(arg_i32(cur, 0));
                        }
                    }
                    Some(EclOpcode::CallGre) => {
                        let var = ResolveOperand(enemy, arg_i32(cur, 3), None);
                        if var.as_i32() > arg_i32(cur, 4) {
                            do_call = Some(arg_i32(cur, 0));
                        }
                    }
                    Some(EclOpcode::CallGeq) => {
                        let var = ResolveOperand(enemy, arg_i32(cur, 3), None);
                        if var.as_i32() >= arg_i32(cur, 4) {
                            do_call = Some(arg_i32(cur, 0));
                        }
                    }
                    Some(EclOpcode::CallNeq) => {
                        let var = ResolveOperand(enemy, arg_i32(cur, 3), None);
                        if var.as_i32() != arg_i32(cur, 4) {
                            do_call = Some(arg_i32(cur, 0));
                        }
                    }
                    Some(EclOpcode::Ret) => {
                        if enemy.flags.disable_call_stack() {
                            report_ecl_error("error : no Stack Ret\n");
                        }
                        enemy.stack_depth -= 1;
                        let idx = enemy.stack_depth as usize;
                        enemy.current_context = *enemy
                            .saved_context_stack
                            .get(idx)
                            .unwrap_or(&enemy.current_context);
                        do_ret = true;
                    }
                    Some(EclOpcode::AnmSetMain) => anm_manager(|mgr| {
                        mgr.SetScript(&mut enemy.primary_vm, arg_i32(cur, 0) + 0x100);
                    }),
                    Some(EclOpcode::AnmSetPoses) => {
                        enemy.anm_pose_default = arg_i16(cur, 0);
                        enemy.anm_pose_neutral_from_left = arg_i16(cur, 1);
                        enemy.anm_pose_neutral_from_right = arg_i16(cur, 2);
                        enemy.anm_pose_left = arg_i16(cur, 3);
                        enemy.anm_pose_right = arg_i16(cur, 4);
                        enemy.anm_pose_current = EnemyPose::Default as u8;
                    }
                    Some(EclOpcode::AnmSetSlot) => {
                        let idx = arg_i32(cur, 0);
                        if !(0..ENEMY_ANM_SLOTS as i32).contains(&idx) {
                            report_ecl_error("error : sub anim overflow\n");
                        } else {
                            anm_manager(|mgr| {
                                mgr.SetScript(
                                    &mut enemy.vms[idx as usize],
                                    arg_i32(cur, 1) + 0x100,
                                );
                            });
                        }
                    }
                    Some(EclOpcode::MovePosition) => {
                        let pos = arg_struct::<D3DXVECTOR3>(cur, 0);
                        enemy.position = pos;
                        enemy.position.x = ResolveFloatOperand(enemy, enemy.position.x, None).as_f32();
                        enemy.position.y = ResolveFloatOperand(enemy, enemy.position.y, None).as_f32();
                        enemy.position.z = ResolveFloatOperand(enemy, enemy.position.z, None).as_f32();
                        enemy.ClampPos();
                    }
                    Some(EclOpcode::MoveAxisSpeed) => {
                        enemy.axis_speed = arg_struct::<D3DXVECTOR3>(cur, 0);
                        enemy.axis_speed.x =
                            ResolveFloatOperand(enemy, enemy.axis_speed.x, None).as_f32();
                        enemy.axis_speed.y =
                            ResolveFloatOperand(enemy, enemy.axis_speed.y, None).as_f32();
                        enemy.axis_speed.z =
                            ResolveFloatOperand(enemy, enemy.axis_speed.z, None).as_f32();
                        enemy.flags.set_movement_mode(EnemyMoveMode::AxisSpeed);
                    }
                    Some(EclOpcode::MoveVelocity) => {
                        // BUG: encoded with 2 floats, not 3.
                        let v = arg_struct::<crate::core::Float3>(cur, 0);
                        enemy.angle = ResolveFloatOperand(enemy, v.x, None).as_f32();
                        enemy.speed = ResolveFloatOperand(enemy, v.y, None).as_f32();
                        enemy.flags.set_movement_mode(EnemyMoveMode::Velocity);
                    }
                    Some(EclOpcode::MoveAngularVelocity) => {
                        let v = arg_struct::<crate::core::Float3>(cur, 0);
                        enemy.angular_velocity = ResolveFloatOperand(enemy, v.x, None).as_f32();
                        enemy.flags.set_movement_mode(EnemyMoveMode::Velocity);
                    }
                    Some(EclOpcode::MoveTowardsPlayer) => {
                        let v = arg_struct::<crate::core::Float3>(cur, 0);
                        enemy.angle = player(|p| p.AngleTo(&enemy.position)) + v.x;
                        enemy.speed = ResolveFloatOperand(enemy, v.y, None).as_f32();
                        enemy.flags.set_movement_mode(EnemyMoveMode::Velocity);
                    }
                    Some(EclOpcode::MoveSpeed) => {
                        let v = arg_struct::<crate::core::Float3>(cur, 0);
                        enemy.speed = ResolveFloatOperand(enemy, v.x, None).as_f32();
                        enemy.flags.set_movement_mode(EnemyMoveMode::Velocity);
                    }
                    Some(EclOpcode::MoveAcceleration) => {
                        let v = arg_struct::<crate::core::Float3>(cur, 0);
                        enemy.acceleration = ResolveFloatOperand(enemy, v.x, None).as_f32();
                        enemy.flags.set_movement_mode(EnemyMoveMode::Velocity);
                    }
                    Some(EclOpcode::MoveRand) => {
                        let v = arg_struct::<crate::core::Float3>(cur, 0);
                        enemy.angle = with_rng(|rng| rng.get_random_f32_in_range(v.y - v.x)) + v.x;
                    }
                    Some(EclOpcode::MoveRandInBounds) => {
                        let v = arg_struct::<crate::core::Float3>(cur, 0);
                        enemy.angle = with_rng(|rng| rng.get_random_f32_in_range(v.y - v.x)) + v.x;
                        if enemy.position.x < enemy.move_limit.left + 96.0 {
                            if enemy.angle > ZUN_HALF_PI {
                                enemy.angle = ZUN_PI - enemy.angle;
                            } else if enemy.angle < -ZUN_HALF_PI {
                                enemy.angle = -ZUN_PI - enemy.angle;
                            }
                        }
                        if enemy.position.x > enemy.move_limit.right - 96.0 {
                            if enemy.angle < ZUN_HALF_PI && enemy.angle >= 0.0 {
                                enemy.angle = ZUN_PI - enemy.angle;
                            } else if enemy.angle > -ZUN_HALF_PI && enemy.angle <= 0.0 {
                                enemy.angle = -ZUN_PI - enemy.angle;
                            }
                        }
                        if enemy.position.y < enemy.move_limit.top + 48.0 && enemy.angle < 0.0 {
                            enemy.angle = -enemy.angle;
                        }
                        if enemy.position.y > enemy.move_limit.bottom - 48.0 && enemy.angle > 0.0 {
                            enemy.angle = -enemy.angle;
                        }
                    }
                    Some(EclOpcode::MoveBoundsSet) => {
                        enemy.move_limit.left = arg_f32(cur, 0);
                        enemy.move_limit.top = arg_f32(cur, 1);
                        enemy.move_limit.right = arg_f32(cur, 2);
                        enemy.move_limit.bottom = arg_f32(cur, 3);
                        enemy.flags.set_has_movement_bounds(true);
                    }
                    Some(EclOpcode::MoveBoundsDisable) => {
                        enemy.flags.set_has_movement_bounds(false)
                    }
                    Some(EclOpcode::MoveVelocityInterpDecelerate)
                    | Some(EclOpcode::MoveVelocityInterpDecelerateFast)
                    | Some(EclOpcode::MoveVelocityInterpAccelerate)
                    | Some(EclOpcode::MoveVelocityInterpAccelerateFast) => {
                        ScriptMoveAngle(enemy, cur);
                        let mode = match opcode {
                            Some(EclOpcode::MoveVelocityInterpDecelerate) => {
                                EnemyInterpMode::Decelerate
                            }
                            Some(EclOpcode::MoveVelocityInterpDecelerateFast) => {
                                EnemyInterpMode::DecelerateFast
                            }
                            Some(EclOpcode::MoveVelocityInterpAccelerate) => {
                                EnemyInterpMode::Accelerate
                            }
                            _ => EnemyInterpMode::AccelerateFast,
                        };
                        enemy.flags.set_move_interp_mode(mode);
                    }
                    Some(EclOpcode::MovePositionInterpLinear)
                    | Some(EclOpcode::MovePositionInterpDecelerate)
                    | Some(EclOpcode::MovePositionInterpDecelerateFast)
                    | Some(EclOpcode::MovePositionInterpAccelerate)
                    | Some(EclOpcode::MovePositionInterpAccelerateFast) => {
                        ScriptMovePos(enemy, cur);
                        let mode = match opcode {
                            Some(EclOpcode::MovePositionInterpLinear) => EnemyInterpMode::Linear,
                            Some(EclOpcode::MovePositionInterpDecelerate) => {
                                EnemyInterpMode::Decelerate
                            }
                            Some(EclOpcode::MovePositionInterpDecelerateFast) => {
                                EnemyInterpMode::DecelerateFast
                            }
                            Some(EclOpcode::MovePositionInterpAccelerate) => {
                                EnemyInterpMode::Accelerate
                            }
                            _ => EnemyInterpMode::AccelerateFast,
                        };
                        enemy.flags.set_move_interp_mode(mode);
                    }
                    Some(EclOpcode::MoveAsInterpDecelerate)
                    | Some(EclOpcode::MoveAsInterpDecelerateFast)
                    | Some(EclOpcode::MoveAsInterpAccelerate)
                    | Some(EclOpcode::MoveAsInterpAccelerateFast) => {
                        ScriptMoveTime(enemy, cur);
                        let mode = match opcode {
                            Some(EclOpcode::MoveAsInterpDecelerate) => EnemyInterpMode::Decelerate,
                            Some(EclOpcode::MoveAsInterpDecelerateFast) => {
                                EnemyInterpMode::DecelerateFast
                            }
                            Some(EclOpcode::MoveAsInterpAccelerate) => EnemyInterpMode::Accelerate,
                            _ => EnemyInterpMode::AccelerateFast,
                        };
                        enemy.flags.set_move_interp_mode(mode);
                    }
                    Some(EclOpcode::BulletFanAimed)
                    | Some(EclOpcode::BulletFan)
                    | Some(EclOpcode::BulletCircleAimed)
                    | Some(EclOpcode::BulletCircle)
                    | Some(EclOpcode::BulletOffsetCircleAimed)
                    | Some(EclOpcode::BulletOffsetCircle)
                    | Some(EclOpcode::BulletRandomAngle)
                    | Some(EclOpcode::BulletRandomSpeed)
                    | Some(EclOpcode::BulletRandom) => {
                        let args = arg_struct::<EclRawInstrBulletArgs>(cur, 0);
                        // Resolve every ECL variable before taking the mutable
                        // borrow of `bullet_props` (the C++ reads them in the
                        // same order).
                        let mut count1 = ResolveOperand(enemy, args.count1, None).as_i32() as i16;
                        count1 += game_manager(|g| {
                            g.RankLerpInt(
                                enemy.bullet_rank_amount1_low as i32,
                                enemy.bullet_rank_amount1_high as i32,
                            )
                        }) as i16;
                        if count1 <= 0 {
                            count1 = 1;
                        }
                        let mut count2 = ResolveOperand(enemy, args.count2, None).as_i32() as i16;
                        count2 += game_manager(|g| {
                            g.RankLerpInt(
                                enemy.bullet_rank_amount2_low as i32,
                                enemy.bullet_rank_amount2_high as i32,
                            )
                        }) as i16;
                        if count2 <= 0 {
                            count2 = 1;
                        }
                        let position = enemy.position + enemy.shoot_offset;
                        let angle1 =
                            reduce_angle(ResolveFloatOperand(enemy, args.angle1, None).as_f32());
                        let mut speed1 = ResolveFloatOperand(enemy, args.speed1, None).as_f32();
                        if speed1 != 0.0 {
                            speed1 += game_manager(|g| {
                                g.RankLerpFloat(
                                    enemy.bullet_rank_speed_low,
                                    enemy.bullet_rank_speed_high,
                                )
                            });
                            if speed1 < 0.3 {
                                speed1 = 0.3;
                            }
                        }
                        let angle2 = ResolveFloatOperand(enemy, args.angle2, None).as_f32();
                        let mut speed2 = ResolveFloatOperand(enemy, args.speed2, None).as_f32();
                        speed2 += game_manager(|g| {
                            g.RankLerpFloat(
                                enemy.bullet_rank_speed_low,
                                enemy.bullet_rank_speed_high,
                            )
                        }) / 2.0;
                        if speed2 < 0.3 {
                            speed2 = 0.3;
                        }
                        let color = ResolveOperand(enemy, args.color as i32, None).as_i32() as i16;
                        let shooting_disabled = enemy.flags.shooting_disabled();
                        let shooter = &mut enemy.bullet_props;
                        shooter.sprite = args.sprite;
                        shooter.aim_mode = (op - EclOpcode::BulletFanAimed as i32) as u16;
                        shooter.count1 = count1;
                        shooter.count2 = count2;
                        shooter.position = position;
                        shooter.angle1 = angle1;
                        shooter.speed1 = speed1;
                        shooter.angle2 = angle2;
                        shooter.speed2 = speed2;
                        shooter.unk_4a = 0;
                        shooter.flags = args.flags as u32;
                        shooter.color = color;
                        if !shooting_disabled {
                            bullet::bullet_manager(|mgr| mgr.FirePattern(shooter));
                        }
                    }
                    Some(EclOpcode::BulletEffects) => {
                        for i in 0..4 {
                            enemy.bullet_props.ex_ints[i] =
                                ResolveOperand(enemy, arg_i32(cur, i), None).as_i32();
                        }
                        for i in 0..4 {
                            enemy.bullet_props.ex_floats[i] =
                                ResolveFloatOperand(enemy, arg_f32(cur, 4 + i), None).as_f32();
                        }
                    }
                    Some(EclOpcode::AnmDeathEffects) => {
                        let args = arg_struct::<EclRawInstrAnmSetDeathArgs>(cur, 0);
                        enemy.death_particle = args.death_particle as u8;
                        enemy.death_spark_particle = args.death_spark_particle as u8;
                        enemy.unk_particle = args.unk_particle as u8;
                    }
                    Some(EclOpcode::ShootInterval) => {
                        enemy.shoot_interval = arg_i32(cur, 0);
                        enemy.shoot_interval += game_manager(|g| {
                            g.RankLerpInt(enemy.shoot_interval / 5, -enemy.shoot_interval / 5)
                        });
                        enemy.shoot_interval_timer.set(0);
                    }
                    Some(EclOpcode::ShootIntervalDelayed) => {
                        enemy.shoot_interval = arg_i32(cur, 0);
                        enemy.shoot_interval += game_manager(|g| {
                            g.RankLerpInt(enemy.shoot_interval / 5, -enemy.shoot_interval / 5)
                        });
                        if enemy.shoot_interval != 0 {
                            enemy
                                .shoot_interval_timer
                                .set(with_rng(|rng| {
                                    rng.get_random_u32_in_range(enemy.shoot_interval as u32)
                                }) as i32);
                        }
                    }
                    Some(EclOpcode::ShootDisable) => enemy.flags.set_shooting_disabled(true),
                    Some(EclOpcode::ShootEnable) => enemy.flags.set_shooting_disabled(false),
                    Some(EclOpcode::ShootNow) => {
                        enemy.bullet_props.position = enemy.position + enemy.shoot_offset;
                        bullet::bullet_manager(|mgr| mgr.FirePattern(&enemy.bullet_props));
                    }
                    Some(EclOpcode::ShootOffset) => {
                        let x = ResolveFloatOperand(enemy, arg_f32(cur, 0), None).as_f32();
                        let y = ResolveFloatOperand(enemy, arg_f32(cur, 1), None).as_f32();
                        let z = ResolveFloatOperand(enemy, arg_f32(cur, 2), None).as_f32();
                        enemy.shoot_offset = D3DXVECTOR3::new(x, y, z);
                    }
                    Some(EclOpcode::LaserCreate) | Some(EclOpcode::LaserCreateAimed) => {
                        let args = arg_struct::<EclRawInstrLaserArgs>(cur, 0);
                        let position = enemy.position + enemy.shoot_offset;
                        let angle = ResolveFloatOperand(enemy, args.angle, None).as_f32();
                        let speed = ResolveFloatOperand(enemy, args.speed, None).as_f32();
                        let start_offset = ResolveFloatOperand(enemy, args.start_offset, None).as_f32();
                        let end_offset = ResolveFloatOperand(enemy, args.end_offset, None).as_f32();
                        let max_length = ResolveFloatOperand(enemy, args.max_length, None).as_f32();
                        let shooter = &mut enemy.laser_props;
                        shooter.position = position;
                        shooter.sprite = args.sprite;
                        shooter.color = args.color;
                        shooter.angle1 = angle;
                        shooter.speed1 = speed;
                        shooter.set_start_offset(start_offset);
                        shooter.set_end_offset(end_offset);
                        shooter.set_max_length(max_length);
                        shooter.set_max_width(args.max_width);
                        shooter.set_start_time(args.start_time);
                        shooter.set_duration(args.duration);
                        shooter.set_despawn_duration(args.despawn_duration);
                        shooter.set_hitbox_start_time(args.hitbox_start_time);
                        shooter.set_hitbox_end_delay(args.hitbox_end_delay);
                        shooter.flags = args.flags as u32;
                        shooter.aim_mode = if opcode == Some(EclOpcode::LaserCreateAimed) {
                            0
                        } else {
                            1
                        };
                        let laser = bullet::bullet_manager(|mgr| mgr.SpawnLaser(shooter));
                        if let Some(slot) = enemy.lasers.get_mut(enemy.laser_store as usize) {
                            *slot = laser;
                        }
                    }
                    Some(EclOpcode::LaserIndex) => {
                        enemy.laser_store = ResolveOperand(enemy, arg_i32(cur, 0), None).as_i32();
                    }
                    Some(EclOpcode::LaserRotate) => {
                        let id = arg_i32(cur, 0) as usize;
                        if let Some(&handle) = enemy.lasers.get(id) {
                            let delta = ResolveFloatOperand(enemy, arg_f32(cur, 1), None).as_f32();
                            bullet::with_laser(handle, |laser| laser.angle += delta);
                        }
                    }
                    Some(EclOpcode::LaserRotateFromPlayer) => {
                        let id = arg_i32(cur, 0) as usize;
                        if let Some(&handle) = enemy.lasers.get(id)
                            && let Some(pos) = bullet::with_laser(handle, |laser| laser.pos) {
                                let angle = player(|p| p.AngleTo(&pos))
                                    + ResolveFloatOperand(enemy, arg_f32(cur, 1), None).as_f32();
                                bullet::with_laser(handle, |laser| laser.angle = angle);
                            }
                    }
                    Some(EclOpcode::LaserOffset) => {
                        let args = arg_struct::<EclRawInstrLaserOffsetArgs>(cur, 0);
                        let id = args.laser_id as usize;
                        if let Some(&handle) = enemy.lasers.get(id) {
                            bullet::with_laser(handle, |laser| {
                                laser.pos = enemy.position + args.offset;
                            });
                        }
                    }
                    Some(EclOpcode::LaserTest) => {
                        let id = arg_i32(cur, 0) as usize;
                        let active = enemy
                            .lasers
                            .get(id)
                            .copied()
                            .and_then(|h| bullet::with_laser(h, |l| l.in_use != FALSE))
                            .unwrap_or(false);
                        enemy.current_context.compare_register = if active { 0 } else { 1 };
                    }
                    Some(EclOpcode::LaserCancel) => {
                        let id = arg_i32(cur, 0) as usize;
                        if let Some(&handle) = enemy.lasers.get(id) {
                            bullet::with_laser(handle, |laser| {
                                if laser.in_use != FALSE
                                    && laser.state < crate::combat::bullet::LaserState::Despawning
                                {
                                    laser.state = crate::combat::bullet::LaserState::Despawning;
                                    laser.timer.set(0);
                                }
                            });
                        }
                    }
                    Some(EclOpcode::LaserClearAll) => {
                        enemy.lasers.fill(0);
                    }
                    Some(EclOpcode::BossSet) => {
                        let id = arg_i32(cur, 0);
                        if id >= 0 {
                            if let Some(slot) = enemy_manager::current_enemy_slot() {
                                enemy_manager(|mgr| {
                                    if let Some(entry) = mgr.bosses.get_mut(id as usize) {
                                        *entry = slot + 1;
                                    }
                                });
                            }
                            gui(|g| {
                                g.boss_present = true;
                                g.boss_health_bar_value = 1.0;
                            });
                            enemy.flags.set_is_boss(true);
                            enemy.boss_id = id as u8;
                        } else {
                            gui(|g| g.boss_present = false);
                            enemy_manager(|mgr| {
                                let id = enemy.boss_id as usize;
                                if id < mgr.bosses.len() {
                                    mgr.bosses[id] = 0;
                                }
                            });
                            enemy.flags.set_is_boss(false);
                        }
                    }
                    Some(EclOpcode::SpellcardEffect) => {
                        let args = arg_struct::<EclRawInstrSpellcardEffectArgs>(cur, 0);
                        let tint = effects_color(args.color_id as usize);
                        let effect = effect_manager(|mgr| {
                            
                            mgr.SpawnParticles(PARTICLE_SPELL_ORBIT, &enemy.position, 1, tint)
                        });
                        if effect != 0
                            && enemy.spell_effect_count >= 0
                            && (enemy.spell_effect_count as usize) < MAX_ENEMY_SPELL_EFFECTS
                        {
                            crate::combat::shims::with_effect(effect, |eff| {
                                eff.direction = args.direction;
                            });
                            enemy.spell_effects[enemy.spell_effect_count as usize] = effect;
                        }
                        enemy.spell_effect_radius = args.radius;
                        enemy.spell_effect_count += 1;
                    }
                    Some(EclOpcode::EnemySetHitbox) => {
                        enemy.hitbox_size.x = arg_f32(cur, 0);
                        enemy.hitbox_size.y = arg_f32(cur, 1);
                        enemy.hitbox_size.z = arg_f32(cur, 2);
                    }
                    Some(EclOpcode::EnemyFlagCollision) => {
                        enemy
                            .flags
                            .set_has_contact_hitbox((arg_i32(cur, 0) & 1) != 0);
                    }
                    Some(EclOpcode::EnemyFlagCanTakeDamage) => {
                        enemy
                            .flags
                            .set_is_damageable((arg_i32(cur, 0) & 1) != 0);
                    }
                    Some(EclOpcode::EffectSound) => {
                        sound_player(|s| s.QueueSound(arg_i32(cur, 0), 0))
                    }
                    Some(EclOpcode::EnemyFlagsDeath) => {
                        enemy
                            .flags
                            .set_death_mode_raw((arg_i32(cur, 0) & 7) as u8);
                    }
                    Some(EclOpcode::DeathCallbackSub) => enemy.death_callback_sub = arg_i32(cur, 0),
                    Some(EclOpcode::EnemyInterruptSet) => {
                        let slot = arg_i32(cur, 1) as usize;
                        if slot < enemy.interrupts.len() {
                            enemy.interrupts[slot] = arg_i32(cur, 0);
                        }
                    }
                    Some(EclOpcode::EnemyInterrupt) => {
                        enemy.pending_interrupt = arg_i32(cur, 0);
                        do_interrupt = true;
                    }
                    Some(EclOpcode::EnemyLifeSet) => {
                        enemy.life = arg_i32(cur, 0);
                        enemy.max_life = enemy.life;
                    }
                    Some(EclOpcode::SpellcardStart) => {
                        let name = arg_struct::<EclRawInstrSpellcardStartArgs>(cur, 0);
                        let sprite = name.spellcard_sprite as i32;
                        let cstr: Vec<u8> = name
                            .spellcard_name
                            .iter()
                            .copied()
                            .take_while(|b| *b != 0)
                            .collect();
                        let spellcard_name = crate::common::decode_shift_jis(&cstr);
                        gui(|g| g.ShowSpellCardName(sprite, &spellcard_name));
                        let id = name.spellcard_id as usize;
                        let score = SPELLCARD_SCORE.get(id).copied().unwrap_or(0);
                        enemy_manager(|mgr| {
                            mgr.spellcard.is_capturing = TRUE;
                            mgr.spellcard.ticks_active = 1;
                            mgr.spellcard.id = name.spellcard_id as u32;
                            mgr.spellcard.capture_score = score;
                        });
                        bullet::bullet_manager(|mgr| mgr.ClearAllToItems());
                        stage(|s| {
                            s.spellcard_state = SPELL_STATE_FADING_IN;
                            s.spellcard_ticks = 0;
                        });
                        enemy.ResetRank();
                        let in_replay = game_manager(|g| g.is_in_replay != FALSE);
                        if !in_replay {
                            let id = id.min(CATK_COUNT - 1);
                            game_manager(|g| {
                                let catk = &mut g.catk[id];
                                // C++ `strcpy(catk->name, ...)` copies the string
                                // and its terminator; the checksum walks only
                                // that string (`strlen`), not the stale tail.
                                let copy_len = cstr.len().min(catk.name.len() - 1);
                                for (dst, &byte) in
                                    catk.name[..copy_len].iter_mut().zip(&cstr[..copy_len])
                                {
                                    *dst = byte as std::ffi::c_char;
                                }
                                catk.name[copy_len] = 0;
                                let mut csum = 0u32;
                                for &b in &catk.name[..copy_len] {
                                    csum = csum.wrapping_add(u32::from(b as u8));
                                }
                                if catk.name_csum != csum as u8 {
                                    catk.captures = 0;
                                    catk.attempts = 0;
                                    catk.name_csum = csum as u8;
                                }
                                catk.capture_score = score;
                                if (catk.attempts as i32) < MAX_SPELL_ATTEMPTS {
                                    catk.attempts += 1;
                                }
                            });
                        }
                    }
                    Some(EclOpcode::SpellcardEnd) => {
                        let was_active = enemy_manager(|mgr| mgr.spellcard.ticks_active);
                        if was_active != 0 {
                            gui(|g| g.EndSpellCardName());
                            if was_active == 1 {
                                bullet::bullet_manager(|mgr| mgr.ClearAllWithBonus(12800, BULLET_CANCEL));
                                let (capturing, id, capture_score) = enemy_manager(|mgr| {
                                    (
                                        mgr.spellcard.is_capturing,
                                        mgr.spellcard.id as usize,
                                        mgr.spellcard.capture_score,
                                    )
                                });
                                if capturing != FALSE {
                                    let score = if capture_score >= 500000 {
                                        500000 / 10
                                    } else {
                                        capture_score / 10
                                    };
                                    let seconds = gui(|g| g.GetBossTimer());
                                    let bonus = capture_score + capture_score * seconds / 10;
                                    let _ = score;
                                    gui(|g| g.ShowSpellCardBonus(bonus));
                                    game_manager(|g| {
                                        g.AddScore(bonus);
                                        g.spellcards_captured += 1;
                                    });
                                    let in_replay = game_manager(|g| g.is_in_replay != FALSE);
                                    if !in_replay {
                                        let id = id.min(CATK_COUNT - 1);
                                        game_manager(|g| {
                                            let shottype = g.character * 2 + g.shot_type;
                                            let catk = &mut g.catk[id];
                                            catk.captures = catk.captures.wrapping_add(1);
                                            for j in (1..catk.recent_shot_types.len()).rev() {
                                                catk.recent_shot_types[j] =
                                                    catk.recent_shot_types[j - 1];
                                            }
                                            catk.recent_shot_types[0] = shottype;
                                        });
                                    }
                                }
                            }
                            enemy_manager(|mgr| mgr.spellcard.ticks_active = 0);
                        }
                        stage(|s| s.spellcard_state = SPELL_STATE_NOT_ACTIVE);
                    }
                    Some(EclOpcode::PhaseTimerSet) => {
                        enemy.phase_timer.set(arg_i32(cur, 0))
                    }
                    Some(EclOpcode::LifeCallbackThreshold) => {
                        enemy.life_callback_threshold = arg_i32(cur, 0)
                    }
                    Some(EclOpcode::LifeCallbackSub) => enemy.life_callback_sub = arg_i32(cur, 0),
                    Some(EclOpcode::TimerCallbackThreshold) => {
                        enemy.timer_callback_threshold = arg_i32(cur, 0);
                        enemy.phase_timer.set(0);
                    }
                    Some(EclOpcode::TimerCallbackSub) => enemy.timer_callback_sub = arg_i32(cur, 0),
                    Some(EclOpcode::EnemyFlagInteractable) => {
                        enemy
                            .flags
                            .set_is_interactable((arg_i32(cur, 0) & 1) != 0)
                    }
                    Some(EclOpcode::EffectParticle) => {
                        effect_manager(|mgr| {
                            let _ = mgr.SpawnParticles(
                                arg_i32(cur, 0),
                                &enemy.position,
                                arg_i32(cur, 1),
                                arg_i32(cur, 2) as D3DCOLOR,
                            );
                        });
                    }
                    Some(EclOpcode::DropItems) => {
                        for i in 0..arg_i32(cur, 0) {
                            let mut pos = enemy.position;
                            pos.x += with_rng(|rng| rng.get_random_f32_in_range(ITEM_DROP_RANGE))
                                - ITEM_DROP_RANGE / 2.0;
                            pos.y += with_rng(|rng| rng.get_random_f32_in_range(ITEM_DROP_RANGE))
                                - ITEM_DROP_RANGE / 2.0;
                            let full_power =
                                game_manager(|g| i32::from(g.current_power) >= MAX_POWER);
                            let item = if full_power {
                                ITEM_POINT
                            } else if i == 0 {
                                ITEM_POWER_BIG
                            } else {
                                ITEM_POWER_SMALL
                            };
                            item_manager(|mgr| mgr.SpawnItem(&pos, item, ITEM_STATE_FALLING));
                        }
                    }
                    Some(EclOpcode::AnmFlagRotation) => {
                        enemy
                            .flags
                            .set_rotate_anm((arg_i32(cur, 0) & 1) != 0)
                    }
                    Some(EclOpcode::ExInsCall) => {
                        let idx = arg_i32(cur, 0) as usize;
                        if let Some(func) = ECL_EX_INSN.get(idx).copied().flatten() {
                            func(enemy, cur);
                        }
                    }
                    Some(EclOpcode::ExInsRepeat) => {
                        let idx = arg_i32(cur, 0);
                        enemy.current_context.func_set_func = if idx >= 0 {
                            ECL_EX_INSN.get(idx as usize).copied().flatten()
                        } else {
                            None
                        };
                    }
                    Some(EclOpcode::EclTimeAdd) => {
                        let add = ResolveOperand(enemy, arg_i32(cur, 0), None).as_i32();
                        enemy.current_context.time.add(add);
                    }
                    Some(EclOpcode::DropItemId) => {
                        item_manager(|mgr| {
                            mgr.SpawnItem(&enemy.position, arg_i32(cur, 0), ITEM_STATE_FALLING)
                        });
                    }
                    Some(EclOpcode::StdUnpause) => stage(|s| s.unpause_flag = 1),
                    Some(EclOpcode::BossSetLifeCount) => {
                        gui(|g| g.SetBossLives(arg_i32(cur, 0)));
                        game_manager(|g| g.gameplay_ticks += 1800);
                    }
                    Some(EclOpcode::EnemyCreate) => {
                        let mut args = arg_struct::<EclRawInstrEnemyCreateArgs>(cur, 0);
                        args.pos.x = ResolveFloatOperand(enemy, args.pos.x, None).as_f32();
                        args.pos.y = ResolveFloatOperand(enemy, args.pos.y, None).as_f32();
                        args.pos.z = ResolveFloatOperand(enemy, args.pos.z, None).as_f32();
                        enemy_manager::sync_checked_out_enemy(enemy);
                        let _ = enemy_manager::Spawn(
                            args.sub_id,
                            &args.pos,
                            args.life,
                            args.item_drop,
                            args.score,
                        );
                        enemy_manager::reload_checked_out_enemy(enemy);
                    }
                    Some(EclOpcode::EnemyKillAll) => {
                        enemy_manager::kill_nonboss_enemies(enemy);
                    }
                    Some(EclOpcode::AnmInterruptMain) => {
                        enemy.primary_vm.pending_interrupt = arg_i32(cur, 0) as i16;
                    }
                    Some(EclOpcode::AnmInterruptSlot) => {
                        let idx = arg_i32(cur, 0) as usize;
                        if idx < enemy.vms.len() {
                            enemy.vms[idx].pending_interrupt = arg_i32(cur, 1) as i16;
                        }
                    }
                    Some(EclOpcode::BulletCancel) => bullet::bullet_manager(|mgr| mgr.ClearAllToItems()),
                    Some(EclOpcode::BulletSound) => {
                        let sfx = arg_i32(cur, 0);
                        if IS_VALID_SFX(sfx) {
                            enemy.bullet_props.shoot_sfx = sfx;
                            enemy.bullet_props.flags |= bullet::EX_SPAWN_SOUND;
                        } else {
                            enemy.bullet_props.flags &= !bullet::EX_SPAWN_SOUND;
                        }
                    }
                    Some(EclOpcode::EnemyFlagDisableCallstack) => {
                        enemy
                            .flags
                            .set_disable_call_stack((arg_i32(cur, 0) & 1) != 0)
                    }
                    Some(EclOpcode::BulletRankInfluence) => {
                        enemy.bullet_rank_speed_low = arg_f32(cur, 0);
                        enemy.bullet_rank_speed_high = arg_f32(cur, 1);
                        enemy.bullet_rank_amount1_low = arg_i32(cur, 2) as i16;
                        enemy.bullet_rank_amount1_high = arg_i32(cur, 3) as i16;
                        enemy.bullet_rank_amount2_low = arg_i32(cur, 4) as i16;
                        enemy.bullet_rank_amount2_high = arg_i32(cur, 5) as i16;
                    }
                    Some(EclOpcode::EnemyFlagInvisible) => {
                        enemy
                            .flags
                            .set_is_invisible((arg_i32(cur, 0) & 1) != 0)
                    }
                    Some(EclOpcode::PhaseAdvance) => {
                        enemy.timer_callback_sub = enemy.death_callback_sub;
                        enemy.phase_timer.set(0);
                    }
                    Some(EclOpcode::SpellcardFlagTimeout) => {
                        enemy
                            .flags
                            .set_is_timeout_spell((arg_i32(cur, 0) & 1) != 0)
                    }
                    Some(EclOpcode::Nop) | Some(EclOpcode::DebugWatch) | None => {}
            }

            if delete_enemy {
                return ZunResult::ZunError;
            }
            if do_jump {
                // `handle_jump`: time.current = arg0 (direct field write in
                // C++, preserving subFrame/previous), cur += arg1.
                enemy.current_context.time.current = arg_i32(cur, 0);
                cur = instr_add(cur, arg_i32(cur, 1));
                enemy.current_context.current_instr = cur;
                continue;
            }
            if let Some(sub_id) = do_call {
                handle_call(enemy, cur, sub_id);
                continue 'restart_sub_changed;
            }
            if do_interrupt {
                handle_interrupt(enemy, &mut cur);
                continue 'restart_sub_changed;
            }
            if do_ret {
                continue 'restart_sub_changed;
            }
            cur = instr_next(cur);
            enemy.current_context.current_instr = cur;
            if cur == 0 {
                break;
            }
        }

        // Movement update after the instruction stream for this tick.
        match enemy.flags.movement_mode() {
            EnemyMoveMode::Velocity => {
                enemy.angle = reduce_angle_add(enemy.angle, game_speed() * enemy.angular_velocity);
                enemy.speed += game_speed() * enemy.acceleration;
                sincosmul(&mut enemy.axis_speed, enemy.angle, enemy.speed);
                enemy.axis_speed.z = 0.0;
            }
            EnemyMoveMode::Interp => {
                enemy.move_interp_time.sub(1);
                let mut interp_val =
                    enemy.move_interp_time.as_float() / enemy.move_interp_duration as f32;
                if interp_val >= 1.0 {
                    interp_val = 1.0;
                }
                interp_val = match enemy.flags.move_interp_mode() {
                    EnemyInterpMode::Linear => 1.0 - interp_val,
                    EnemyInterpMode::Decelerate => 1.0 - interp_val * interp_val,
                    EnemyInterpMode::DecelerateFast => {
                        1.0 - interp_val * interp_val * interp_val * interp_val
                    }
                    EnemyInterpMode::Accelerate => (1.0 - interp_val) * (1.0 - interp_val),
                    EnemyInterpMode::AccelerateFast => {
                        let v = 1.0 - interp_val;
                        v * v * v * v
                    }
                };
                enemy.axis_speed = enemy.move_interp_offset * interp_val
                    + enemy.move_interp_initial_pos
                    - enemy.position;
                enemy.angle = enemy.axis_speed.y.atan2(enemy.axis_speed.x);
                if enemy.move_interp_time.current <= 0 {
                    enemy.flags.set_movement_mode(EnemyMoveMode::AxisSpeed);
                    enemy.position = enemy.move_interp_initial_pos + enemy.move_interp_offset;
                    enemy.axis_speed = D3DXVECTOR3::new(0.0, 0.0, 0.0);
                }
            }
            EnemyMoveMode::AxisSpeed => {}
        }

        if enemy.life > 0 {
            if enemy.shoot_interval > 0 {
                enemy.shoot_interval_timer.tick();
                if enemy.shoot_interval_timer.current >= enemy.shoot_interval {
                    enemy.bullet_props.position = enemy.position + enemy.shoot_offset;
                    bullet::bullet_manager(|mgr| mgr.FirePattern(&enemy.bullet_props));
                    enemy.shoot_interval_timer.set(0);
                }
            }
            update_pose(enemy);
            if let Some(func) = enemy.current_context.func_set_func {
                func(enemy, 0);
            }
        }

        enemy.current_context.current_instr = cur;
        enemy.current_context.time.tick();
        return ZunResult::ZunSuccess;
    }
}

fn compare<T: PartialOrd + PartialEq>(lhs: T, rhs: T) -> i32 {
    if lhs == rhs {
        0
    } else if lhs < rhs {
        -1
    } else {
        1
    }
}

/// `handle_call` label from `RunEcl`.
fn handle_call(enemy: &mut Enemy, cur: usize, sub_id: i32) {
    let next = instr_next(cur);
    enemy.current_context.current_instr = next;
    if !enemy.flags.disable_call_stack() && enemy.stack_depth >= 0 {
        let idx = enemy.stack_depth as usize;
        if idx < enemy.saved_context_stack.len() {
            enemy.saved_context_stack[idx] = enemy.current_context;
        }
    }
    set_context_sub(enemy, sub_id as i16);
    if !enemy.flags.disable_call_stack() && (enemy.stack_depth as usize) < MAX_ECL_STACK_DEPTH {
        enemy.stack_depth += 1;
    }
    enemy.current_context.int0 = arg_i32(cur, 1);
    enemy.current_context.float0 = arg_f32(cur, 2);
}

/// `run_interrupt` label from `RunEcl`.
fn handle_interrupt(enemy: &mut Enemy, cur: &mut usize) {
    *cur = instr_next(*cur);
    enemy.current_context.current_instr = *cur;
    if !enemy.flags.disable_call_stack() {
        let idx = enemy.stack_depth as usize;
        if idx < enemy.saved_context_stack.len() {
            enemy.saved_context_stack[idx] = enemy.current_context;
        }
    }
    let slot = enemy.pending_interrupt as usize;
    let sub = enemy.interrupts.get(slot).copied().unwrap_or(NO_SUB);
    set_context_sub(enemy, sub as i16);
    if (enemy.stack_depth as usize) < MAX_ECL_STACK_DEPTH {
        enemy.stack_depth += 1;
    }
    enemy.pending_interrupt = -1;
}

fn update_pose(enemy: &mut Enemy) {
    if !is_valid_script_id(enemy.anm_pose_left as i32) {
        return;
    }
    let mut new_pose = EnemyPose::Neutral;
    if enemy.axis_speed.x < 0.0 {
        new_pose = EnemyPose::Left;
    } else if enemy.axis_speed.x > 0.0 {
        new_pose = EnemyPose::Right;
    }
    if enemy.anm_pose_current == new_pose as u8 {
        return;
    }
    let script = match new_pose {
        EnemyPose::Neutral => match enemy.anm_pose_current {
            x if x == EnemyPose::Default as u8 => enemy.anm_pose_default,
            x if x == EnemyPose::Left as u8 => enemy.anm_pose_neutral_from_left,
            _ => enemy.anm_pose_neutral_from_right,
        },
        EnemyPose::Left => enemy.anm_pose_left,
        EnemyPose::Right => enemy.anm_pose_right,
        EnemyPose::Default => enemy.anm_pose_default,
    };
    anm_manager(|mgr| mgr.SetScript(&mut enemy.primary_vm, script as i32 + 0x100));
    enemy.anm_pose_current = new_pose as u8;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::offset_of;

    #[test]
    fn opcode_discriminants() {
        assert_eq!(EclOpcode::Nop as i32, 0);
        assert_eq!(EclOpcode::MathLineAngle as i32, 25);
        assert_eq!(EclOpcode::BulletFanAimed as i32, 67);
        assert_eq!(EclOpcode::SpellcardFlagTimeout as i32, 135);
        assert_eq!(
            EclOpcode::from_raw(135),
            Some(EclOpcode::SpellcardFlagTimeout)
        );
        assert_eq!(EclOpcode::from_raw(136), None);
        assert_eq!(TimelineOpcode::BossWait as i32, 12);
    }

    #[test]
    fn var_ids() {
        assert_eq!(EclVarId::I0 as i32, -10001);
        assert_eq!(EclVarId::PlayerShot as i32, -10025);
        assert_eq!(SPELLCARD_SCORE.len(), 64);
        assert_eq!(SPELLCARD_SCORE[0], 200000);
        assert_eq!(SPELLCARD_SCORE[45], 500000);
        assert_eq!(SPELLCARD_SCORE[46], 600000);
        assert_eq!(SPELLCARD_SCORE[63], 700000);
    }

    #[test]
    fn variable_refs() {
        let mut value = 7i32;
        let mut r = EclVarRef::Int(&mut value);
        assert_eq!(r.as_i32(), 7);
        r.set_i32(9);
        assert_eq!(value, 9);
        let lit = EclVarRef::LiteralInt(3);
        assert_eq!(lit.as_i32(), 3);
        let f = EclVarRef::LiteralFloat(1.5);
        assert!((f.as_f32() - 1.5).abs() < 1e-6);
    }

    #[cfg(target_pointer_width = "32")]
    #[test]
    fn original_sizes() {
        assert_eq!(size_of::<EclRawInstrAnmSetDeathArgs>(), 3);
        assert_eq!(size_of::<EclRawInstrBulletArgs>(), 0x20);
        assert_eq!(size_of::<EclRawInstrLaserArgs>(), 0x34);
        assert_eq!(size_of::<EclRawInstrSpellcardEffectArgs>(), 0x14);
        assert_eq!(size_of::<EclRawInstrLaserOffsetArgs>(), 0x10);
        assert_eq!(size_of::<EclRawInstrSpellcardStartArgs>(), 0x26);
        assert_eq!(size_of::<EclRawInstrEnemyCreateArgs>(), 0x18);
        assert_eq!(size_of::<EclRawHeader>(), 0x10);
        assert_eq!(size_of::<EnemyScriptsStar>(), 0x160);
        assert_eq!(size_of::<EnemyScripts>(), 0x16c);
    }

    #[test]
    fn field_order() {
        assert_eq!(offset_of!(EclRawInstr, time), 0);
        assert!(offset_of!(EclRawInstr, op_code) < offset_of!(EclRawInstr, offset_to_next));
        assert!(offset_of!(EclRawInstr, skip_for_difficulty) < offset_of!(EclRawInstr, args));
        assert_eq!(offset_of!(EclRawInstr, args), EclRawInstr::HEADER_SIZE);
    }

    #[test]
    fn ecl_get_var_float_resolves_float_variable_ids() {
        let mut enemy = Enemy::default();
        enemy.current_context.float0 = 2.75;
        let resolved = ResolveFloatOperand(&mut enemy, EclVarId::F0 as i32 as f32, None);
        assert!((resolved.as_f32() - 2.75).abs() < 1e-6);
        let literal = ResolveFloatOperand(&mut enemy, 3.25, None);
        assert!((literal.as_f32() - 3.25).abs() < 1e-6);
        crate::gamemanager::with_game_manager(|gm| gm.difficulty = 2);
        let difficulty = ResolveFloatOperand(&mut enemy, EclVarId::Difficulty as i32 as f32, None);
        assert_eq!(difficulty.as_f32().to_bits(), 2);
    }

    #[test]
    fn ecl_player_position_operands_map_to_each_axis() {
        crate::player::with_player(|p| {
            p.position = D3DXVECTOR3::new(12.5, 34.25, 0.75);
        });
        let mut enemy = Enemy::default();
        for (var, expected) in [
            (EclVarId::PlayerPosX, 12.5f32),
            (EclVarId::PlayerPosY, 34.25),
            (EclVarId::PlayerPosZ, 0.75),
        ] {
            let resolved = ResolveOperand(&mut enemy, var as i32, None);
            assert!((resolved.as_f32() - expected).abs() < 1e-6, "{var:?}");
            let float_resolved =
                ResolveFloatOperand(&mut enemy, var as i32 as f32, None).as_f32();
            assert!((float_resolved - expected).abs() < 1e-6, "{var:?}");
        }
        assert!(math_inc_dec_readonly(
            &mut enemy,
            EclVarId::PlayerPosY as i32,
            1
        ));
        crate::player::with_player(|p| assert_eq!(p.position.y.to_bits(), 34.25f32.to_bits() + 1));
    }

    #[test]
    fn enemy_kill_all_clears_current_enemy_immediately() {
        let mut bytes = vec![0u8; 0x10 + 4 + 24];
        bytes[0..2].copy_from_slice(&1u16.to_le_bytes());
        let sub_off: u32 = 0x10 + 4;
        bytes[0x10..0x14].copy_from_slice(&sub_off.to_le_bytes());
        let i0 = sub_off as usize;
        bytes[i0..i0 + 4].copy_from_slice(&0i32.to_le_bytes());
        bytes[i0 + 4..i0 + 6].copy_from_slice(&(EclOpcode::EnemyKillAll as i16).to_le_bytes());
        bytes[i0 + 6..i0 + 8].copy_from_slice(&12i16.to_le_bytes());
        bytes[i0 + 8] = 0xff;
        bytes[i0 + 9] = 0xff;
        let i1 = i0 + 12;
        bytes[i1..i1 + 4].copy_from_slice(&1i32.to_le_bytes());
        bytes[i1 + 4..i1 + 6].copy_from_slice(&(EclOpcode::EnemyDelete as i16).to_le_bytes());
        bytes[i1 + 6..i1 + 8].copy_from_slice(&12i16.to_le_bytes());
        bytes[i1 + 8] = 0xff;
        bytes[i1 + 9] = 0xff;

        ECL_STORAGE.with(|s| {
            *s.borrow_mut() = LoadedEcl {
                bytes,
                sub_offsets: vec![sub_off as usize],
                timeline_offset: 0,
            };
        });

        let mut enemy = Enemy::default();
        enemy.flags.set_is_slot_occupied(true);
        enemy.life = 100;
        enemy.current_context.current_instr = sub_off as usize;
        enemy.current_context.time.set(0);

        assert_eq!(run_ecl(&mut enemy), ZunResult::ZunSuccess);
        assert_eq!(enemy.life, 0);
        assert_eq!(enemy.current_context.time.current, 1);
    }

    #[test]
    fn spellcard_end_capture_does_not_reenter_game_manager() {
        // Minimal ECL binary with one sub containing:
        // - time 0: SpellcardEnd (opcode 94)
        // - time 1: EnemyDelete (opcode 1)
        let mut bytes = vec![0u8; 0x10 + 4 + 24];
        bytes[0..2].copy_from_slice(&1u16.to_le_bytes()); // sub_count = 1
        let sub_off: u32 = 0x10 + 4;
        bytes[0x10..0x14].copy_from_slice(&sub_off.to_le_bytes());
        // Instr 0: time=0, op=SpellcardEnd (94), size=12, diff=0xff, mask=0xff
        let i0 = sub_off as usize;
        bytes[i0..i0 + 4].copy_from_slice(&0i32.to_le_bytes());
        bytes[i0 + 4..i0 + 6].copy_from_slice(&(EclOpcode::SpellcardEnd as i16).to_le_bytes());
        bytes[i0 + 6..i0 + 8].copy_from_slice(&12i16.to_le_bytes());
        bytes[i0 + 8] = 0xff;
        bytes[i0 + 9] = 0xff;
        // Instr 1: time=1, op=EnemyDelete (1), size=12
        let i1 = i0 + 12;
        bytes[i1..i1 + 4].copy_from_slice(&1i32.to_le_bytes());
        bytes[i1 + 4..i1 + 6].copy_from_slice(&(EclOpcode::EnemyDelete as i16).to_le_bytes());
        bytes[i1 + 6..i1 + 8].copy_from_slice(&12i16.to_le_bytes());
        bytes[i1 + 8] = 0xff;
        bytes[i1 + 9] = 0xff;

        ECL_STORAGE.with(|s| {
            *s.borrow_mut() = LoadedEcl {
                bytes,
                sub_offsets: vec![sub_off as usize],
                timeline_offset: 0,
            };
        });
        crate::gamemanager::with_game_manager(|gm| {
            gm.is_in_replay = FALSE;
            gm.character = 1; // Marisa
            gm.shot_type = 0; // MarisaA (shottype = 2)
            gm.difficulty = 1;
            gm.catk[0].captures = 0;
            gm.spellcards_captured = 0;
        });
        enemy_manager(|mgr| {
            mgr.spellcard.ticks_active = 1;
            mgr.spellcard.is_capturing = TRUE;
            mgr.spellcard.id = 0;
            mgr.spellcard.capture_score = 200_000;
        });

        let mut enemy = Enemy::default();
        enemy.current_context.current_instr = sub_off as usize;
        enemy.current_context.time.set(0);

        // Previously panicked during nested manager access (`RefCell already borrowed`)
        // because SpellcardEnd called `current_shottype()` inside `game_manager(|g| ...)`.
        let res = run_ecl(&mut enemy);
        assert_eq!(res, ZunResult::ZunSuccess);

        crate::gamemanager::with_game_manager(|gm| {
            assert_eq!(gm.spellcards_captured, 1);
            assert_eq!(gm.catk[0].captures, 1);
            assert_eq!(gm.catk[0].recent_shot_types[0], 2);
        });
    }
}
