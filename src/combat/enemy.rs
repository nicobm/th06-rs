//! `Enemy.hpp` — enemy slots, ECL contexts, shooters and their flags.
//!
//! C++ bitfields are represented by byte arrays with explicit accessors so
//! the original 3-byte layout is kept. `ExInsn` mirrors the C++ function
//! pointer typedef and is stored in [`EclContext::func_set_func`].

#![allow(non_snake_case)]

use crate::compat::{BOOL, D3DCOLOR, D3DXVECTOR3, FALSE, TRUE};
use crate::core::{FloatRect, ZunTimer, ZUN_PI};
use crate::game::{is_valid_script_id, AnmVm, NO_SCRIPT};

use super::ecl_manager::ExInsn;
use super::shims::*;
use super::{bullet, ecl_manager, enemy_manager};

/// `NO_SUB` / `IS_VALID_SUB_ID` from `EclManager.hpp`.
pub const NO_SUB: i32 = -1;
#[must_use]
pub const fn IS_VALID_SUB_ID(sub: i32) -> bool {
    sub >= 0
}

pub const ENEMY_ANM_SLOTS: usize = 8;
pub const ENEMY_INTERRUPT_SLOTS: usize = 8;
pub const MAX_ENEMY_SPELL_EFFECTS: usize = 12;
pub const MAX_ECL_STACK_DEPTH: usize = 7;
pub const MAX_LASERS_PER_ENEMY: usize = 32;

/// `struct EnemyShooter` (0x54 bytes on the original 32-bit build).
///
/// The two anonymous unions are kept as fixed arrays; the named members from
/// the C++ struct have accessor methods below.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EnemyShooter {
    pub sprite: i16,
    pub color: i16,
    pub position: D3DXVECTOR3,
    pub angle1: f32,
    pub angle2: f32,
    pub speed1: f32,
    pub speed2: f32,
    /// `union { f32 exFloats[4]; struct { startOffset, endOffset, maxLength, maxWidth }; }`.
    pub ex_floats: [f32; 4],
    /// `union { i32 exInts[4]; struct { startTime, duration, despawnDuration, hitboxStartTime, hitboxEndDelay }; }`
    /// — the struct is 5 words, so the union is 0x14 bytes.
    pub ex_ints: [i32; 5],
    pub count1: i16,
    pub count2: i16,
    pub aim_mode: u16,
    pub unk_4a: u16,
    pub flags: u32,
    pub shoot_sfx: i32,
}

impl EnemyShooter {
    pub const ZERO: Self = Self {
        sprite: 0,
        color: 0,
        position: D3DXVECTOR3::new(0.0, 0.0, 0.0),
        angle1: 0.0,
        angle2: 0.0,
        speed1: 0.0,
        speed2: 0.0,
        ex_floats: [0.0; 4],
        ex_ints: [0; 5],
        count1: 0,
        count2: 0,
        aim_mode: 0,
        unk_4a: 0,
        flags: 0,
        shoot_sfx: 0,
    };
}

impl Default for EnemyShooter {
    fn default() -> Self {
        Self {
            sprite: 0,
            color: 0,
            position: D3DXVECTOR3::default(),
            angle1: 0.0,
            angle2: 0.0,
            speed1: 0.0,
            speed2: 0.0,
            ex_floats: [0.0; 4],
            ex_ints: [0; 5],
            count1: 0,
            count2: 0,
            aim_mode: 0,
            unk_4a: 0,
            flags: 0,
            shoot_sfx: 0,
        }
    }
}

impl EnemyShooter {
    #[must_use]
    pub const fn start_offset(&self) -> f32 {
        self.ex_floats[0]
    }
    pub fn set_start_offset(&mut self, value: f32) {
        self.ex_floats[0] = value;
    }
    #[must_use]
    pub const fn end_offset(&self) -> f32 {
        self.ex_floats[1]
    }
    pub fn set_end_offset(&mut self, value: f32) {
        self.ex_floats[1] = value;
    }
    #[must_use]
    pub const fn max_length(&self) -> f32 {
        self.ex_floats[2]
    }
    pub fn set_max_length(&mut self, value: f32) {
        self.ex_floats[2] = value;
    }
    #[must_use]
    pub const fn max_width(&self) -> f32 {
        self.ex_floats[3]
    }
    pub fn set_max_width(&mut self, value: f32) {
        self.ex_floats[3] = value;
    }
    #[must_use]
    pub const fn start_time(&self) -> i32 {
        self.ex_ints[0]
    }
    pub fn set_start_time(&mut self, value: i32) {
        self.ex_ints[0] = value;
    }
    #[must_use]
    pub const fn duration(&self) -> i32 {
        self.ex_ints[1]
    }
    pub fn set_duration(&mut self, value: i32) {
        self.ex_ints[1] = value;
    }
    #[must_use]
    pub const fn despawn_duration(&self) -> i32 {
        self.ex_ints[2]
    }
    pub fn set_despawn_duration(&mut self, value: i32) {
        self.ex_ints[2] = value;
    }
    #[must_use]
    pub const fn hitbox_start_time(&self) -> i32 {
        self.ex_ints[3]
    }
    pub fn set_hitbox_start_time(&mut self, value: i32) {
        self.ex_ints[3] = value;
    }
    #[must_use]
    pub const fn hitbox_end_delay(&self) -> i32 {
        self.ex_ints[4]
    }
    pub fn set_hitbox_end_delay(&mut self, value: i32) {
        self.ex_ints[4] = value;
    }
}

/// `typedef void (*ExInsn)(Enemy *, EclRawInstr *)`
pub type ExInsnFn = extern "C" fn(*mut Enemy, usize);

/// `struct EclContext` (0x4c bytes on the original 32-bit build).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EclContext {
    pub current_instr: usize,
    pub time: ZunTimer,
    pub func_set_func: ExInsn,
    pub int0: i32,
    pub int1: i32,
    pub int2: i32,
    pub int3: i32,
    pub float0: f32,
    pub float1: f32,
    pub float2: f32,
    pub float3: f32,
    pub counter0: i32,
    pub counter1: i32,
    pub counter2: i32,
    pub counter3: i32,
    pub compare_register: i32,
    pub sub_id: u16,
    /// Implicit tail padding (2 bytes) to keep the C++ alignment.
    pub alignment_padding: [u8; 2],
}

impl EclContext {
    pub const ZERO: Self = Self {
        current_instr: 0,
        time: ZunTimer { previous: 0, sub_frame: 0.0, current: 0 },
        func_set_func: None,
        int0: 0,
        int1: 0,
        int2: 0,
        int3: 0,
        float0: 0.0,
        float1: 0.0,
        float2: 0.0,
        float3: 0.0,
        counter0: 0,
        counter1: 0,
        counter2: 0,
        counter3: 0,
        compare_register: 0,
        sub_id: 0,
        alignment_padding: [0; 2],
    };
}

impl Default for EclContext {
    fn default() -> Self {
        Self {
            current_instr: 0,
            time: ZunTimer::default(),
            func_set_func: None,
            int0: 0,
            int1: 0,
            int2: 0,
            int3: 0,
            float0: 0.0,
            float1: 0.0,
            float2: 0.0,
            float3: 0.0,
            counter0: 0,
            counter1: 0,
            counter2: 0,
            counter3: 0,
            compare_register: 0,
            sub_id: 0,
            alignment_padding: [0; 2],
        }
    }
}

/// `enum EnemyMoveMode`
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnemyMoveMode {
    AxisSpeed = 0,
    Velocity = 1,
    Interp = 2,
}

/// `enum EnemyInterpMode`
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnemyInterpMode {
    Linear = 0,
    Decelerate = 1,
    DecelerateFast = 2,
    Accelerate = 3,
    AccelerateFast = 4,
}

/// `enum EnemyDeathMode`
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnemyDeathMode {
    DespawnNoCallback = 0,
    DisableInteraction = 1,
    DropItemsOnly = 2,
    SetHpTo1 = 3,
}

/// `enum EclValueType`
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EclValueType {
    Int = 0,
    Float = 1,
    Readonly = 2,
    Undefined = 3,
}

/// `enum EnemyPose`
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnemyPose {
    Default = 0xff,
    Neutral = 0,
    Left = 1,
    Right = 2,
}

/// `struct EnemyFlags` — three byte-sized bitfield groups.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EnemyFlags {
    pub bits: [u8; 3],
}

impl EnemyFlags {
    const fn get(self, byte: usize, bit: u32, mask: u8) -> u8 {
        (self.bits[byte] >> bit) & mask
    }
    fn set(&mut self, byte: usize, bit: u32, mask: u8, value: u8) {
        self.bits[byte] = (self.bits[byte] & !(mask << bit)) | ((value & mask) << bit);
    }

    #[must_use]
    pub const fn movement_mode(self) -> EnemyMoveMode {
        match self.get(0, 0, 0x3) {
            0 => EnemyMoveMode::AxisSpeed,
            1 => EnemyMoveMode::Velocity,
            _ => EnemyMoveMode::Interp,
        }
    }
    pub fn set_movement_mode(&mut self, value: EnemyMoveMode) {
        self.set(0, 0, 0x3, value as u8);
    }

    #[must_use]
    pub const fn move_interp_mode(self) -> EnemyInterpMode {
        match self.get(0, 2, 0x7) {
            0 => EnemyInterpMode::Linear,
            1 => EnemyInterpMode::Decelerate,
            2 => EnemyInterpMode::DecelerateFast,
            3 => EnemyInterpMode::Accelerate,
            _ => EnemyInterpMode::AccelerateFast,
        }
    }
    pub fn set_move_interp_mode(&mut self, value: EnemyInterpMode) {
        self.set(0, 2, 0x7, value as u8);
    }

    #[must_use]
    pub const fn shooting_disabled(self) -> bool {
        self.get(0, 5, 1) != 0
    }
    pub fn set_shooting_disabled(&mut self, value: bool) {
        self.set(0, 5, 1, value as u8);
    }

    #[must_use]
    pub const fn mirrored(self) -> bool {
        self.get(0, 6, 1) != 0
    }
    pub fn set_mirrored(&mut self, value: bool) {
        self.set(0, 6, 1, value as u8);
    }

    #[must_use]
    pub const fn is_slot_occupied(self) -> bool {
        self.get(0, 7, 1) != 0
    }
    pub fn set_is_slot_occupied(&mut self, value: bool) {
        self.set(0, 7, 1, value as u8);
    }

    #[must_use]
    pub const fn is_interactable(self) -> bool {
        self.get(1, 0, 1) != 0
    }
    pub fn set_is_interactable(&mut self, value: bool) {
        self.set(1, 0, 1, value as u8);
    }

    #[must_use]
    pub const fn has_contact_hitbox(self) -> bool {
        self.get(1, 1, 1) != 0
    }
    pub fn set_has_contact_hitbox(&mut self, value: bool) {
        self.set(1, 1, 1, value as u8);
    }

    #[must_use]
    pub const fn has_been_in_bounds(self) -> bool {
        self.get(1, 2, 1) != 0
    }
    pub fn set_has_been_in_bounds(&mut self, value: bool) {
        self.set(1, 2, 1, value as u8);
    }

    #[must_use]
    pub const fn is_boss(self) -> bool {
        self.get(1, 3, 1) != 0
    }
    pub fn set_is_boss(&mut self, value: bool) {
        self.set(1, 3, 1, value as u8);
    }

    #[must_use]
    pub const fn is_damageable(self) -> bool {
        self.get(1, 4, 1) != 0
    }
    pub fn set_is_damageable(&mut self, value: bool) {
        self.set(1, 4, 1, value as u8);
    }

    #[must_use]
    pub const fn death_mode_raw(self) -> u8 {
        self.get(1, 5, 0x7)
    }
    pub fn set_death_mode_raw(&mut self, value: u8) {
        self.set(1, 5, 0x7, value);
    }
    #[must_use]
    pub const fn death_mode(self) -> Option<EnemyDeathMode> {
        match self.death_mode_raw() {
            0 => Some(EnemyDeathMode::DespawnNoCallback),
            1 => Some(EnemyDeathMode::DisableInteraction),
            2 => Some(EnemyDeathMode::DropItemsOnly),
            3 => Some(EnemyDeathMode::SetHpTo1),
            _ => None,
        }
    }
    pub fn set_death_mode(&mut self, value: EnemyDeathMode) {
        self.set_death_mode_raw(value as u8);
    }

    #[must_use]
    pub const fn has_movement_bounds(self) -> bool {
        self.get(2, 0, 1) != 0
    }
    pub fn set_has_movement_bounds(&mut self, value: bool) {
        self.set(2, 0, 1, value as u8);
    }

    #[must_use]
    pub const fn rotate_anm(self) -> bool {
        self.get(2, 1, 1) != 0
    }
    pub fn set_rotate_anm(&mut self, value: bool) {
        self.set(2, 1, 1, value as u8);
    }

    #[must_use]
    pub const fn disable_call_stack(self) -> bool {
        self.get(2, 2, 1) != 0
    }
    pub fn set_disable_call_stack(&mut self, value: bool) {
        self.set(2, 2, 1, value as u8);
    }

    #[must_use]
    pub const fn is_invisible(self) -> bool {
        self.get(2, 3, 1) != 0
    }
    pub fn set_is_invisible(&mut self, value: bool) {
        self.set(2, 3, 1, value as u8);
    }

    #[must_use]
    pub const fn is_timeout_spell(self) -> bool {
        self.get(2, 4, 1) != 0
    }
    pub fn set_is_timeout_spell(&mut self, value: bool) {
        self.set(2, 4, 1, value as u8);
    }
}

/// `struct Enemy` (0xec8 bytes on the original 32-bit build, 1.02h).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Enemy {
    pub primary_vm: AnmVm,
    pub vms: [AnmVm; ENEMY_ANM_SLOTS],
    pub current_context: EclContext,
    pub saved_context_stack: [EclContext; MAX_ECL_STACK_DEPTH + 1],
    pub stack_depth: i32,
    pub unreferenced: [u8; 4],
    pub death_callback_sub: i32,
    pub interrupts: [i32; ENEMY_INTERRUPT_SLOTS],
    pub pending_interrupt: i32,
    pub position: D3DXVECTOR3,
    pub hitbox_size: D3DXVECTOR3,
    pub axis_speed: D3DXVECTOR3,
    pub angle: f32,
    pub angular_velocity: f32,
    pub speed: f32,
    pub acceleration: f32,
    pub shoot_offset: D3DXVECTOR3,
    pub move_interp_offset: D3DXVECTOR3,
    pub move_interp_initial_pos: D3DXVECTOR3,
    pub move_interp_time: ZunTimer,
    pub move_interp_duration: i32,
    pub bullet_rank_speed_low: f32,
    pub bullet_rank_speed_high: f32,
    pub bullet_rank_amount1_low: i16,
    pub bullet_rank_amount1_high: i16,
    pub bullet_rank_amount2_low: i16,
    pub bullet_rank_amount2_high: i16,
    pub life: i32,
    pub max_life: i32,
    pub score: i32,
    pub phase_timer: ZunTimer,
    pub color: D3DCOLOR,
    pub bullet_props: EnemyShooter,
    pub shoot_interval: i32,
    pub shoot_interval_timer: ZunTimer,
    pub laser_props: EnemyShooter,
    pub lasers: [usize; MAX_LASERS_PER_ENEMY],
    pub laser_store: i32,
    pub death_particle: u8,
    pub death_spark_particle: u8,
    pub unk_particle: u8,
    pub item_drop: i8,
    pub boss_id: u8,
    pub hit_effect_delay: u8,
    pub alignment_padding: [u8; 2],
    pub transform_timer: ZunTimer,
    pub flags: EnemyFlags,
    pub anm_pose_current: u8,
    pub anm_pose_default: i16,
    pub anm_pose_neutral_from_left: i16,
    pub anm_pose_neutral_from_right: i16,
    pub anm_pose_left: i16,
    pub anm_pose_right: i16,
    pub move_limit: FloatRect,
    pub spell_effects: [usize; MAX_ENEMY_SPELL_EFFECTS],
    pub spell_effect_count: i32,
    pub spell_effect_radius: f32,
    pub life_callback_threshold: i32,
    pub life_callback_sub: i32,
    pub timer_callback_threshold: i32,
    pub timer_callback_sub: i32,
    pub bat_wing_effect_angle: f32,
    pub bat_wing_effect_timer: ZunTimer,
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<EnemyShooter>() == 0x54);
#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<EclContext>() == 0x4c);
#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<EnemyFlags>() == 0x3);
#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<Enemy>() == 0xec8);

impl Enemy {
    pub const ZERO: Self = Self {
        primary_vm: AnmVm::ZERO,
        vms: [AnmVm::ZERO; ENEMY_ANM_SLOTS],
        current_context: EclContext::ZERO,
        saved_context_stack: [EclContext::ZERO; MAX_ECL_STACK_DEPTH + 1],
        stack_depth: 0,
        unreferenced: [0; 4],
        death_callback_sub: 0,
        interrupts: [0; ENEMY_INTERRUPT_SLOTS],
        pending_interrupt: 0,
        position: D3DXVECTOR3::new(0.0, 0.0, 0.0),
        hitbox_size: D3DXVECTOR3::new(0.0, 0.0, 0.0),
        axis_speed: D3DXVECTOR3::new(0.0, 0.0, 0.0),
        angle: 0.0,
        angular_velocity: 0.0,
        speed: 0.0,
        acceleration: 0.0,
        shoot_offset: D3DXVECTOR3::new(0.0, 0.0, 0.0),
        move_interp_offset: D3DXVECTOR3::new(0.0, 0.0, 0.0),
        move_interp_initial_pos: D3DXVECTOR3::new(0.0, 0.0, 0.0),
        move_interp_time: ZunTimer { previous: 0, sub_frame: 0.0, current: 0 },
        move_interp_duration: 0,
        bullet_rank_speed_low: 0.0,
        bullet_rank_speed_high: 0.0,
        bullet_rank_amount1_low: 0,
        bullet_rank_amount1_high: 0,
        bullet_rank_amount2_low: 0,
        bullet_rank_amount2_high: 0,
        life: 0,
        max_life: 0,
        score: 0,
        phase_timer: ZunTimer { previous: 0, sub_frame: 0.0, current: 0 },
        color: 0,
        bullet_props: EnemyShooter::ZERO,
        shoot_interval: 0,
        shoot_interval_timer: ZunTimer { previous: 0, sub_frame: 0.0, current: 0 },
        laser_props: EnemyShooter::ZERO,
        lasers: [0; MAX_LASERS_PER_ENEMY],
        laser_store: 0,
        death_particle: 0,
        death_spark_particle: 0,
        unk_particle: 0,
        item_drop: 0,
        boss_id: 0,
        hit_effect_delay: 0,
        alignment_padding: [0; 2],
        transform_timer: ZunTimer { previous: 0, sub_frame: 0.0, current: 0 },
        flags: EnemyFlags { bits: [0; 3] },
        anm_pose_current: 0,
        anm_pose_default: 0,
        anm_pose_neutral_from_left: 0,
        anm_pose_neutral_from_right: 0,
        anm_pose_left: 0,
        anm_pose_right: 0,
        move_limit: FloatRect { left: 0.0, top: 0.0, right: 0.0, bottom: 0.0 },
        spell_effects: [0; MAX_ENEMY_SPELL_EFFECTS],
        spell_effect_count: 0,
        spell_effect_radius: 0.0,
        life_callback_threshold: 0,
        life_callback_sub: 0,
        timer_callback_threshold: 0,
        timer_callback_sub: 0,
        bat_wing_effect_angle: 0.0,
        bat_wing_effect_timer: ZunTimer { previous: 0, sub_frame: 0.0, current: 0 },
    };
}

impl Default for Enemy {
    fn default() -> Self {
        Self {
            primary_vm: AnmVm::default(),
            vms: [AnmVm::default(); ENEMY_ANM_SLOTS],
            current_context: EclContext::default(),
            saved_context_stack: [EclContext::default(); MAX_ECL_STACK_DEPTH + 1],
            stack_depth: 0,
            unreferenced: [0; 4],
            death_callback_sub: 0,
            interrupts: [0; ENEMY_INTERRUPT_SLOTS],
            pending_interrupt: 0,
            position: D3DXVECTOR3::default(),
            hitbox_size: D3DXVECTOR3::default(),
            axis_speed: D3DXVECTOR3::default(),
            angle: 0.0,
            angular_velocity: 0.0,
            speed: 0.0,
            acceleration: 0.0,
            shoot_offset: D3DXVECTOR3::default(),
            move_interp_offset: D3DXVECTOR3::default(),
            move_interp_initial_pos: D3DXVECTOR3::default(),
            move_interp_time: ZunTimer::default(),
            move_interp_duration: 0,
            bullet_rank_speed_low: 0.0,
            bullet_rank_speed_high: 0.0,
            bullet_rank_amount1_low: 0,
            bullet_rank_amount1_high: 0,
            bullet_rank_amount2_low: 0,
            bullet_rank_amount2_high: 0,
            life: 0,
            max_life: 0,
            score: 0,
            phase_timer: ZunTimer::default(),
            color: 0,
            bullet_props: EnemyShooter::default(),
            shoot_interval: 0,
            shoot_interval_timer: ZunTimer::default(),
            laser_props: EnemyShooter::default(),
            lasers: [0; MAX_LASERS_PER_ENEMY],
            laser_store: 0,
            death_particle: 0,
            death_spark_particle: 0,
            unk_particle: 0,
            item_drop: 0,
            boss_id: 0,
            hit_effect_delay: 0,
            alignment_padding: [0; 2],
            transform_timer: ZunTimer::default(),
            flags: EnemyFlags { bits: [0; 3] },
            anm_pose_current: 0,
            anm_pose_default: 0,
            anm_pose_neutral_from_left: 0,
            anm_pose_neutral_from_right: 0,
            anm_pose_left: 0,
            anm_pose_right: 0,
            move_limit: FloatRect::default(),
            spell_effects: [0; MAX_ENEMY_SPELL_EFFECTS],
            spell_effect_count: 0,
            spell_effect_radius: 0.0,
            life_callback_threshold: 0,
            life_callback_sub: 0,
            timer_callback_threshold: 0,
            timer_callback_sub: 0,
            bat_wing_effect_angle: 0.0,
            bat_wing_effect_timer: ZunTimer::default(),
        }
    }
}

impl Enemy {
    /// `Enemy::Move()` — inline in `Enemy.hpp`.
    pub fn Move(&mut self) {
        if !self.flags.mirrored() {
            self.position.x += game_speed() * self.axis_speed.x;
        } else {
            self.position.x -= game_speed() * self.axis_speed.x;
        }
        self.position.y += game_speed() * self.axis_speed.y;
        self.position.z += game_speed() * self.axis_speed.z;
    }

    /// `Enemy::LifePercent()` — inline in `Enemy.hpp`.
    #[must_use]
    pub fn LifePercent(&self) -> f32 {
        self.life as f32 / self.max_life as f32
    }

    /// `Enemy::ResetRank()` — inline in `Enemy.hpp`.
    pub fn ResetRank(&mut self) {
        self.bullet_rank_speed_low = -0.5;
        self.bullet_rank_speed_high = 0.5;
        self.bullet_rank_amount1_low = 0;
        self.bullet_rank_amount1_high = 0;
        self.bullet_rank_amount2_low = 0;
        self.bullet_rank_amount2_high = 0;
    }

    pub fn ClampPos(&mut self) {
        if self.flags.has_movement_bounds() {
            if self.position.x < self.move_limit.left {
                self.position.x = self.move_limit.left;
            } else if self.position.x > self.move_limit.right {
                self.position.x = self.move_limit.right;
            }
            if self.position.y < self.move_limit.top {
                self.position.y = self.move_limit.top;
            } else if self.position.y > self.move_limit.bottom {
                self.position.y = self.move_limit.bottom;
            }
        }
    }

    /// `BOOL Enemy::HandleLifeCallback()`.
    ///
    /// The manager-wide loop over enemies is implemented in
    /// [`enemy_manager::kill_nonboss_enemies`] so it can use the manager's
    /// storage without re-borrowing the thread-local `RefCell`.
    pub fn HandleLifeCallback(&mut self) -> BOOL {
        if self.life < self.life_callback_threshold {
            self.life = self.life_callback_threshold;
            ecl_manager::set_context_sub(self, self.life_callback_sub as i16);
            self.life_callback_threshold = -1;
            // BUG: life callbacks run before timer callbacks in the same
            // tick, so copying the death sub here can trigger the death
            // callback when both thresholds are crossed at once.
            self.timer_callback_sub = self.death_callback_sub;
            self.ResetRank();
            self.stack_depth = 0;
            enemy_manager::kill_nonboss_enemies(self);
            return TRUE;
        }
        FALSE
    }

    /// `BOOL Enemy::HandleTimerCallback()`.
    pub fn HandleTimerCallback(&mut self) -> BOOL {
        if self.flags.is_boss() {
            gui(|g| {
                g.SetSpellcardSeconds(
                    (self.timer_callback_threshold - self.phase_timer.current) / 60,
                )
            });
        }
        if self.phase_timer.current >= self.timer_callback_threshold {
            if self.life_callback_threshold > 0 {
                self.life = self.life_callback_threshold;
                self.life_callback_threshold = -1;
            }
            ecl_manager::set_context_sub(self, self.timer_callback_sub as i16);
            self.timer_callback_threshold = -1;
            self.timer_callback_sub = self.death_callback_sub;
            // C++ `phaseTimer = 0` uses `ZunTimer::SetCurrent(0)`.
            self.phase_timer.set_current(0);
            if !self.flags.is_timeout_spell() {
                enemy_manager(|mgr| {
                    mgr.spellcard.is_capturing = FALSE;
                    if mgr.spellcard.ticks_active != 0 {
                        mgr.spellcard.ticks_active += 1;
                    }
                });
                bullet::despawn_bullets(FALSE);
            }
            enemy_manager::kill_nonboss_enemies(self);
            self.ResetRank();
            self.stack_depth = 0;
            return TRUE;
        }
        FALSE
    }

    /// `void Enemy::Despawn()`.
    pub fn Despawn(&mut self) {
        if self.flags.death_mode_raw() == EnemyDeathMode::DespawnNoCallback as u8 {
            self.flags.set_is_slot_occupied(false);
        } else {
            self.flags.set_is_interactable(false);
        }
        if self.flags.is_boss() {
            gui(|g| g.SetBossPresent(FALSE));
        }
        if self.spell_effect_count != 0 {
            ResetSpellEffects(self);
        }
    }
}

/// `void ResetSpellEffects(Enemy *enemy)`.
pub fn ResetSpellEffects(enemy: &mut Enemy) {
    for i in 0..(enemy.spell_effect_count.max(0) as usize).min(MAX_ENEMY_SPELL_EFFECTS) {
        crate::combat::shims::with_effect(enemy.spell_effects[i], |effect| {
            effect.is_fading_out = 1;
        });
        enemy.spell_effects[i] = 0;
    }
    enemy.spell_effect_count = 0;
}

/// `void UpdateSpellEffects(Enemy *enemy)`.
pub fn update_spell_effects(enemy: &mut Enemy) {
    for i in 0..(enemy.spell_effect_count.max(0) as usize).min(MAX_ENEMY_SPELL_EFFECTS) {
        crate::combat::shims::with_effect(enemy.spell_effects[i], |effect| {
            effect.offset = enemy.position;
            if effect.radius < enemy.spell_effect_radius {
                effect.radius += 0.3;
            }
            effect.angle = crate::core::reduce_angle_add(effect.angle, ZUN_PI / 100.0);
        });
    }
}

/// `IS_VALID_SCRIPT_ID` / `NO_SCRIPT` re-exports used by the manager modules.
#[must_use]
pub const fn valid_script(script: i16) -> bool {
    is_valid_script_id(script as i32)
}
pub const NO_ANM_SCRIPT: i16 = NO_SCRIPT as i16;
pub const UNUSED_SHOOTER: EnemyShooter = EnemyShooter {
    sprite: 0,
    color: 0,
    position: D3DXVECTOR3 {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    },
    angle1: 0.0,
    angle2: 0.0,
    speed1: 0.0,
    speed2: 0.0,
    ex_floats: [0.0; 4],
    ex_ints: [0; 5],
    count1: 0,
    count2: 0,
    aim_mode: 0,
    unk_4a: 0,
    flags: 0,
    shoot_sfx: 0,
};

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{offset_of, size_of};

    #[test]
    fn shooter_union_layout() {
        assert_eq!(offset_of!(EnemyShooter, ex_floats), 0x20);
        assert_eq!(offset_of!(EnemyShooter, ex_ints), 0x30);
        assert_eq!(size_of::<EnemyShooter>(), 0x54);
        let mut s = EnemyShooter::default();
        s.set_start_offset(1.0);
        assert_eq!(s.ex_floats[0], s.start_offset());
        s.set_hitbox_end_delay(7);
        assert_eq!(s.ex_ints[4], 7);
    }

    #[test]
    fn flags_round_trip() {
        let mut f = EnemyFlags::default();
        f.set_movement_mode(EnemyMoveMode::Interp);
        f.set_move_interp_mode(EnemyInterpMode::AccelerateFast);
        f.set_shooting_disabled(true);
        f.set_mirrored(true);
        f.set_is_slot_occupied(true);
        f.set_is_interactable(true);
        f.set_has_contact_hitbox(true);
        f.set_has_been_in_bounds(true);
        f.set_is_boss(true);
        f.set_is_damageable(true);
        f.set_death_mode(EnemyDeathMode::SetHpTo1);
        f.set_has_movement_bounds(true);
        f.set_rotate_anm(true);
        f.set_disable_call_stack(true);
        f.set_is_invisible(true);
        f.set_is_timeout_spell(true);
        assert_eq!(f.movement_mode(), EnemyMoveMode::Interp);
        assert_eq!(f.move_interp_mode(), EnemyInterpMode::AccelerateFast);
        assert_eq!(f.death_mode(), Some(EnemyDeathMode::SetHpTo1));
        assert!(f.shooting_disabled() && f.mirrored() && f.is_slot_occupied());
        assert!(f.is_interactable() && f.has_contact_hitbox() && f.has_been_in_bounds());
        assert!(f.is_boss() && f.is_damageable() && f.has_movement_bounds());
        assert!(
            f.rotate_anm() && f.disable_call_stack() && f.is_invisible() && f.is_timeout_spell()
        );
    }

    #[test]
    fn enemy_field_order() {
        assert_eq!(offset_of!(Enemy, primary_vm), 0);
        assert!(offset_of!(Enemy, vms) < offset_of!(Enemy, current_context));
        assert!(offset_of!(Enemy, current_context) < offset_of!(Enemy, saved_context_stack));
        assert!(offset_of!(Enemy, saved_context_stack) < offset_of!(Enemy, stack_depth));
        assert!(offset_of!(Enemy, position) < offset_of!(Enemy, hitbox_size));
        assert!(offset_of!(Enemy, bullet_props) < offset_of!(Enemy, laser_props));
        assert!(offset_of!(Enemy, spell_effects) < offset_of!(Enemy, spell_effect_count));
        assert!(
            offset_of!(Enemy, bat_wing_effect_angle) < offset_of!(Enemy, bat_wing_effect_timer)
        );
        assert_eq!(size_of::<EnemyFlags>(), 3);
    }

    #[test]
    fn constants() {
        assert_eq!(NO_SUB, -1);
        assert!(IS_VALID_SUB_ID(0));
        assert!(!IS_VALID_SUB_ID(NO_SUB));
        assert_eq!(EnemyPose::Default as u8, 0xff);
        assert_eq!(EnemyPose::Right as u8, 2);
    }
}
