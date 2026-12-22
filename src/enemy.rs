//! `Enemy.hpp` — enemy slots, ECL contexts, shooters and their flags.
//!
//! C++ bitfields are represented by byte arrays with explicit accessors so
//! the original 3-byte layout is kept. `ExInsn` mirrors the C++ function
//! pointer typedef and is stored in [`EclContext::func_set_func`].

#![allow(non_snake_case)]

use crate::compat::{BOOL, D3DCOLOR, D3DXVECTOR3, FALSE, TRUE};
use crate::core::{FloatRect, Timer, ZUN_PI};
use crate::game::{is_valid_script_id, AnmVm, NO_SCRIPT};

use crate::enemyscript::ExInsn;
use crate::combat::shims::*;
use crate::enemy_manager::enemy_manager;
use crate::{bullet, enemyscript as ecl_manager};

/// `NO_SUB` / `IS_VALID_SUB_ID` from `enemyscript.h`.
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
    pub time: Timer,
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
        time: Timer { previous: 0, sub_frame: 0.0, current: 0 },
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
        Self::ZERO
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
    pub move_interp_time: Timer,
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
    pub phase_timer: Timer,
    pub color: D3DCOLOR,
    pub bullet_props: EnemyShooter,
    pub shoot_interval: i32,
    pub shoot_interval_timer: Timer,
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
    pub transform_timer: Timer,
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
    pub bat_wing_effect_timer: Timer,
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
        move_interp_time: Timer { previous: 0, sub_frame: 0.0, current: 0 },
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
        phase_timer: Timer { previous: 0, sub_frame: 0.0, current: 0 },
        color: 0,
        bullet_props: EnemyShooter::ZERO,
        shoot_interval: 0,
        shoot_interval_timer: Timer { previous: 0, sub_frame: 0.0, current: 0 },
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
        transform_timer: Timer { previous: 0, sub_frame: 0.0, current: 0 },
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
        bat_wing_effect_timer: Timer { previous: 0, sub_frame: 0.0, current: 0 },
    };
}

impl Default for Enemy {
    fn default() -> Self {
        Self::ZERO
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

    /// `BOOL Enemy::CheckLifeCallback()`.
    ///
    /// The manager-wide loop over enemies is implemented in
    /// [`enemy_manager::kill_nonboss_enemies`] so it can use the manager's
    /// storage without re-borrowing the thread-local `RefCell`.
    pub fn CheckLifeCallback(&mut self) -> BOOL {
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

    /// `BOOL Enemy::CheckTimerCallback()`.
    pub fn CheckTimerCallback(&mut self) -> BOOL {
        if self.flags.is_boss() {
            gui(|g| {
                g.SetBossTimer(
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
            // C++ `phaseTimer = 0` uses `Timer::SetCurrent(0)`.
            self.phase_timer.set(0);
            if !self.flags.is_timeout_spell() {
                enemy_manager(|mgr| {
                    mgr.spellcard.is_capturing = FALSE;
                    if mgr.spellcard.ticks_active != 0 {
                        mgr.spellcard.ticks_active += 1;
                    }
                });
                bullet::bullet_manager(|mgr| mgr.ClearAll(FALSE));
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
            gui(|g| g.boss_present = false);
        }
        if self.spell_effect_count != 0 {
            ReleaseEnemyEffects(self);
        }
    }
}

/// `void ReleaseEnemyEffects(Enemy *enemy)`.
pub fn ReleaseEnemyEffects(enemy: &mut Enemy) {
    for i in 0..(enemy.spell_effect_count.max(0) as usize).min(MAX_ENEMY_SPELL_EFFECTS) {
        crate::combat::shims::with_effect(enemy.spell_effects[i], |effect| {
            effect.is_fading_out = 1;
        });
        enemy.spell_effects[i] = 0;
    }
    enemy.spell_effect_count = 0;
}

/// `void UpdateSpellEffects(Enemy *enemy)`.
pub fn MoveEnemyEffects(enemy: &mut Enemy) {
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

pub mod enemy_manager {
//! `EnemyManager.hpp` / `EnemyManager.cpp` — enemy slots, the stage ECL
//! timeline, spellcard state and the update/draw chain callbacks.
//!
//! The manager is stored in a thread-local boxed `RefCell`. Per-enemy updates
//! and spawns copy the active enemy slot out while running callbacks so nested
//! `enemy_manager(...)` calls never violate `RefCell` borrow rules.

#![allow(non_snake_case)]

use std::ffi::c_char;
use std::ptr::null_mut;

use crate::compat::{c_void, BOOL, D3DXVECTOR3, FALSE};
use crate::core::{
    func_chain, with_rng, ChainCallbackResult, ChainElem, ZunResult, Timer, COLOR_WHITE,
    TH_CHAIN_PRIO_CALC_ENEMYMANAGER, TH_CHAIN_PRIO_DRAW_ENEMYMANAGER,
};
use crate::game::AnmAutoRotate;

use crate::bullet::{self, BULLET_CLEAR};
use crate::enemyscript as ecl_manager;
use crate::enemyscript::TimelineOpcode;
use crate::enemy::{self, Enemy, EnemyDeathMode, NO_SUB};
use crate::combat::shims::*;

pub const MAX_ENEMY_COUNT: usize = 256;
pub const MAX_BOSS_COUNT: usize = 8;
const ITEM_SPAWNS: u16 = 3;
const ITEM_TABLES: u16 = 8;

/// `struct Spellcard` (0x14 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Spellcard {
    pub is_capturing: BOOL,
    pub ticks_active: u32,
    pub capture_score: i32,
    pub id: u32,
    pub used_bomb_tick: u32,
}

/// `g_RandomItems` from `EnemyManager.cpp`.
pub const RANDOM_ITEMS: [u8; 32] = [
    ITEM_POWER_SMALL as u8,
    ITEM_POWER_SMALL as u8,
    ITEM_POINT as u8,
    ITEM_POWER_SMALL as u8,
    ITEM_POINT as u8,
    ITEM_POWER_SMALL as u8,
    ITEM_POWER_SMALL as u8,
    ITEM_POINT as u8,
    ITEM_POINT as u8,
    ITEM_POINT as u8,
    ITEM_POWER_SMALL as u8,
    ITEM_POWER_SMALL as u8,
    ITEM_POWER_SMALL as u8,
    ITEM_POINT as u8,
    ITEM_POINT as u8,
    ITEM_POWER_SMALL as u8,
    ITEM_POINT as u8,
    ITEM_POWER_SMALL as u8,
    ITEM_POINT as u8,
    ITEM_POWER_SMALL as u8,
    ITEM_POINT as u8,
    ITEM_POWER_SMALL as u8,
    ITEM_POINT as u8,
    ITEM_POWER_SMALL as u8,
    ITEM_POINT as u8,
    ITEM_POWER_SMALL as u8,
    ITEM_POWER_SMALL as u8,
    ITEM_POINT as u8,
    ITEM_POINT as u8,
    ITEM_POINT as u8,
    ITEM_POWER_SMALL as u8,
    ITEM_POWER_BIG as u8,
];

/// `struct EnemyManager` (0xee5ec bytes on the original 32-bit build).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EnemyManager {
    pub stg_enm_anm_filename: *const c_char,
    pub stg_enm2_anm_filename: *const c_char,
    pub enemy_template: Enemy,
    /// +1 dummy slot so failed spawns never return null.
    pub enemies: [Enemy; MAX_ENEMY_COUNT + 1],
    pub bosses: [usize; MAX_BOSS_COUNT],
    pub random_item_spawn_index: u16,
    pub random_item_table_index: u16,
    pub enemy_count: i32,
    pub unreferenced0: [u8; 4],
    pub spellcard: Spellcard,
    pub unreferenced1: [u8; 4],
    pub timeline_instr: usize,
    pub timeline_time: Timer,
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<EnemyManager>() == 0xee5ec);
#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<Spellcard>() == 0x14);

impl EnemyManager {
    pub const ZERO: Self = Self {
        stg_enm_anm_filename: null_mut(),
        stg_enm2_anm_filename: null_mut(),
        enemy_template: Enemy::ZERO,
        enemies: [Enemy::ZERO; MAX_ENEMY_COUNT + 1],
        bosses: [0; MAX_BOSS_COUNT],
        random_item_spawn_index: 0,
        random_item_table_index: 0,
        enemy_count: 0,
        unreferenced0: [0; 4],
        spellcard: Spellcard {
            is_capturing: 0,
            ticks_active: 0,
            capture_score: 0,
            id: 0,
            used_bomb_tick: 0,
        },
        unreferenced1: [0; 4],
        timeline_instr: 0,
        timeline_time: Timer { previous: 0, sub_frame: 0.0, current: 0 },
    };
}

impl Default for EnemyManager {
    fn default() -> Self {
        Self::ZERO
    }
}

impl EnemyManager {
    /// `void EnemyManager::Initialize()`.
    pub fn Initialize(&mut self) {
        // C++ `ZERO_MEMORY(this)` resets every slot and timer to zero before
        // populating the enemy template.
        *self = Self::ZERO;
        let e = &mut self.enemy_template;
        for vm in e.vms.iter_mut() {
            vm.script_id = crate::game::NO_SCRIPT as i16;
        }
        e.flags.set_is_slot_occupied(true);
        e.phase_timer.set(0);
        e.flags.set_is_interactable(true);
        e.flags.set_has_contact_hitbox(true);
        e.flags.set_has_been_in_bounds(false);
        e.hitbox_size = D3DXVECTOR3::new(12.0, 12.0, 12.0);
        e.axis_speed = D3DXVECTOR3::new(0.0, 0.0, 0.0);
        e.angular_velocity = 0.0;
        e.angle = 0.0;
        e.acceleration = 0.0;
        e.speed = 0.0;
        e.flags.set_movement_mode(enemy::EnemyMoveMode::AxisSpeed);
        e.flags.set_shooting_disabled(false);
        e.flags.set_mirrored(false);
        e.flags.set_is_boss(false);
        e.stack_depth = 0;
        e.life = 1;
        e.score = 100;
        e.death_particle = PARTICLE_POP as u8;
        e.death_spark_particle = SPARK_TYPE_WHITE as u8;
        e.unk_particle = 0;
        e.shoot_interval = 0;
        e.shoot_interval_timer.set(0);
        e.shoot_offset = D3DXVECTOR3::new(0.0, 0.0, 0.0);
        e.anm_pose_left = crate::game::NO_SCRIPT as i16;
        e.anm_pose_right = crate::game::NO_SCRIPT as i16;
        e.anm_pose_default = crate::game::NO_SCRIPT as i16;
        e.flags.set_is_damageable(true);
        e.flags.set_death_mode(EnemyDeathMode::DespawnNoCallback);
        e.death_callback_sub = NO_SUB;
        e.flags.set_has_movement_bounds(false);
        e.spell_effect_count = 0;
        e.pending_interrupt = -1;
        e.life_callback_threshold = -1;
        e.timer_callback_threshold = -1;
        e.laser_store = 0;
        e.hit_effect_delay = 0;
        e.flags.set_rotate_anm(false);
        e.bullet_rank_speed_low = -0.5;
        e.bullet_rank_speed_high = 0.5;
    }

    /// `EnemyManager::EnemyManager()` allocated directly on the heap.
    pub fn new_boxed() -> Box<Self> {
        let mut this = Box::new(Self::ZERO);
        this.Initialize();
        this
    }

    /// `EnemyManager::EnemyManager()`.
    pub fn new() -> Self {
        let mut this = Self::default();
        this.Initialize();
        this
    }
}

#[must_use]
pub fn new() -> EnemyManager {
    EnemyManager::new()
}

thread_local! {
    /// `g_EnemyManager`, boxed because it is ~0xee5ec bytes.
    pub static ENEMY_MANAGER: std::cell::RefCell<Box<EnemyManager>> =
        std::cell::RefCell::new(EnemyManager::new_boxed());
    /// Slot index of the enemy currently executing ECL or callbacks.
    static CURRENT_ENEMY_SLOT: std::cell::Cell<Option<usize>> =
        const { std::cell::Cell::new(None) };
    /// `g_EnemyManagerCalcChain`.
    static CALC_CHAIN: std::cell::RefCell<ChainElem> =
        std::cell::RefCell::new(ChainElem::new());
    /// `g_EnemyDrawChain`.
    static DRAW_CHAIN: std::cell::RefCell<ChainElem> =
        std::cell::RefCell::new(ChainElem::new());
}

pub fn enemy_manager<R>(f: impl FnOnce(&mut EnemyManager) -> R) -> R {
    ENEMY_MANAGER.with(|cell| f(cell.borrow_mut().as_mut()))
}

/// Slot index of the enemy currently being spawned or updated, if any.
#[must_use]
pub fn current_enemy_slot() -> Option<usize> {
    CURRENT_ENEMY_SLOT.with(|c| c.get())
}

/// Flushes a locally checked-out enemy back into its manager slot before a
/// nested operation that may inspect or mutate that slot (for example a child
/// ECL script executing `ENEMY_KILL_ALL`).
pub fn sync_checked_out_enemy(enemy: &Enemy) {
    if let Some(slot) = current_enemy_slot() {
        enemy_manager(|mgr| {
            if let Some(dst) = mgr.enemies.get_mut(slot) {
                *dst = *enemy;
            }
        });
    }
}

/// Reloads externally applied changes (such as an `ENEMY_KILL_ALL` from a
/// nested child ECL) into the locally checked-out enemy.
pub fn reload_checked_out_enemy(enemy: &mut Enemy) {
    if let Some(slot) = current_enemy_slot()
        && let Some(src) = enemy_manager(|mgr| mgr.enemies.get(slot).copied())
    {
        *enemy = src;
    }
}

/// `Enemy *EnemyManager::SpawnEnemy(i32, D3DXVECTOR3 *, i16, i16, i32)`.
/// Returns the spawned slot index (`MAX_ENEMY_COUNT` for the dummy slot).
pub fn Spawn(
    ecl_sub_id: i32,
    pos: &D3DXVECTOR3,
    life: i16,
    item_drop: i16,
    score: i32,
) -> usize {
    let maybe_slot = enemy_manager(|mgr| {
        for i in 0..MAX_ENEMY_COUNT {
            if !mgr.enemies[i].flags.is_slot_occupied() {
                let template = mgr.enemy_template;
                mgr.enemies[i] = template;
                return Some((i, template));
            }
        }
        None
    });

    let Some((slot, mut new_enemy)) = maybe_slot else {
        return MAX_ENEMY_COUNT;
    };

    if life >= 0 {
        new_enemy.life = life as i32;
    }
    new_enemy.position = *pos;
    ecl_manager::set_context_sub(&mut new_enemy, ecl_sub_id as i16);

    let prev_slot = CURRENT_ENEMY_SLOT.with(|c| c.replace(Some(slot)));
    ecl_manager::run_ecl(&mut new_enemy);
    CURRENT_ENEMY_SLOT.with(|c| c.set(prev_slot));

    new_enemy.color = new_enemy.primary_vm.color;
    new_enemy.item_drop = item_drop as i8;
    if life >= 0 {
        new_enemy.life = life as i32;
    }
    if score >= 0 {
        new_enemy.score = score;
    }
    new_enemy.max_life = new_enemy.life;
    enemy_manager(|mgr| {
        mgr.enemies[slot] = new_enemy;
    });
    slot
}

/// `void EnemyManager::RunEclTimeline()`.
pub fn RunTimeline() {
    let mut timeline_instr = enemy_manager(|mgr| {
        if mgr.timeline_instr == 0 {
            mgr.timeline_instr = ecl_manager::timeline_offset();
        }
        mgr.timeline_instr
    });
    if timeline_instr == 0 {
        return;
    }
    let msg_active = gui(|g| g.IsMsgRunning());
    if msg_active == FALSE {
        let lives = game_manager(|g| g.get_lives());
        let subrank_increase_frame = 10 * 4 * 60 - lives * 4 * 60;
        let should_increase = enemy_manager(|mgr| {
            subrank_increase_frame != 0
                && mgr.timeline_time.has_ticked()
                && mgr.timeline_time.current % subrank_increase_frame == 0
        });
        if should_increase {
            game_manager(|g| g.AddSubRank(100));
        }
    }

    while timeline_instr != 0 {
        let Some(instr) = ecl_manager::timeline_header(timeline_instr) else {
            break;
        };
        if instr.time < 0 {
            break;
        }
        let timeline_current = enemy_manager(|mgr| mgr.timeline_time.current);
        if timeline_current == instr.time as i32 {
            match TimelineOpcode::from_raw(instr.op_code as i32) {
                Some(
                    op @ (TimelineOpcode::EnemyCreate
                    | TimelineOpcode::EnemyCreateMirror
                    | TimelineOpcode::EnemyCreateRandom
                    | TimelineOpcode::EnemyCreateMirrorRandom),
                ) => {
                    if gui(|g| g.IsBossPresent()) == FALSE {
                        let args = ecl_manager::timeline_enemy_create_args(timeline_instr);
                        let random = matches!(
                            op,
                            TimelineOpcode::EnemyCreateRandom
                                | TimelineOpcode::EnemyCreateMirrorRandom
                        );
                        let mirrored = matches!(
                            op,
                            TimelineOpcode::EnemyCreateMirror
                                | TimelineOpcode::EnemyCreateMirrorRandom
                        );
                        let pos = if random {
                            randomize_pos(args.pos)
                        } else {
                            args.pos
                        };
                        let slot = Spawn(
                            instr.arg0 as i32,
                            &pos,
                            args.sub_life as i16,
                            args.item_drop as i16,
                            args.score as i32,
                        );
                        if mirrored {
                            enemy_manager(|mgr| {
                                mgr.enemies[slot].flags.set_mirrored(true);
                            });
                        }
                    }
                }
                Some(
                    op @ (TimelineOpcode::DummyCreate
                    | TimelineOpcode::DummyCreateMirror
                    | TimelineOpcode::DummyCreateRandom
                    | TimelineOpcode::DummyCreateMirrorRandom),
                ) => {
                    if gui(|g| g.IsBossPresent()) == FALSE {
                        let raw_pos = ecl_manager::timeline_pos(timeline_instr);
                        let random = matches!(
                            op,
                            TimelineOpcode::DummyCreateRandom
                                | TimelineOpcode::DummyCreateMirrorRandom
                        );
                        let mirrored = matches!(
                            op,
                            TimelineOpcode::DummyCreateMirror
                                | TimelineOpcode::DummyCreateMirrorRandom
                        );
                        let pos = if random {
                            randomize_pos(raw_pos)
                        } else {
                            raw_pos
                        };
                        let slot = Spawn(
                            instr.arg0 as i32,
                            &pos,
                            -1,
                            ITEM_RANDOM_ITEM as i16,
                            -1,
                        );
                        if mirrored {
                            enemy_manager(|mgr| {
                                mgr.enemies[slot].flags.set_mirrored(true);
                            });
                        }
                    }
                }
                Some(TimelineOpcode::MsgRead) => {
                    let (character, difficulty, stage) =
                        game_manager(|g| (g.character, g.difficulty, g.current_stage));
                    let num = if difficulty == Difficulty::Easy as i32
                        && stage == StageNumber::Stage5 as i32
                        && instr.arg0 == 1
                    {
                        3
                    } else {
                        instr.arg0 as i32
                    };
                    gui(|g| g.StartMsg(MSG_SCRIPT_ID(i32::from(character), num)));
                }
                Some(TimelineOpcode::MsgWait) => {
                    if gui(|g| g.MsgHoldsTimeline()) != FALSE {
                        enemy_manager(|mgr| {
                            mgr.timeline_instr = timeline_instr;
                            mgr.timeline_time.sub(1);
                        });
                        return;
                    }
                }
                Some(TimelineOpcode::BossInterrupt) => {
                    let (id, sub) = (
                        ecl_manager::timeline_u32(timeline_instr, 0) as usize,
                        ecl_manager::timeline_u32(timeline_instr, 1) as i32,
                    );
                    enemy_manager(|mgr| {
                        if let Some(&slot) = mgr.bosses.get(id)
                            && let Some(idx) = slot.checked_sub(1)
                                && let Some(boss) = mgr.enemies.get_mut(idx) {
                                    boss.pending_interrupt = sub;
                                }
                    });
                }
                Some(TimelineOpcode::PlayerPower) => {
                    game_manager(|g| g.current_power = instr.arg0 as u16)
                }
                Some(TimelineOpcode::BossWait) => {
                    let id = instr.arg0 as usize;
                    let waiting = enemy_manager(|mgr| {
                        if let Some(&slot) = mgr.bosses.get(id)
                            && let Some(idx) = slot.checked_sub(1)
                                && let Some(boss) = mgr.enemies.get(idx)
                                    && boss.flags.is_slot_occupied() {
                                        mgr.timeline_instr = timeline_instr;
                                        mgr.timeline_time.sub(1);
                                        return true;
                                    }
                        false
                    });
                    if waiting {
                        return;
                    }
                }
                None => {}
            }
        } else if timeline_current < instr.time as i32 {
            break;
        }
        if instr.size <= 0 {
            break;
        }
        timeline_instr = ecl_manager::timeline_advance(timeline_instr, instr.size);
        enemy_manager(|mgr| {
            mgr.timeline_instr = timeline_instr;
        });
    }
    enemy_manager(|mgr| {
        mgr.timeline_instr = timeline_instr;
    });
    if gui(|g| g.IsMsgRunning()) == FALSE {
        game_manager(|g| g.gameplay_ticks += 1);
    }
}

// ---------------------------------------------------------------------------
// Timeline argument readers
// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn randomize_pos(mut pos: D3DXVECTOR3) -> D3DXVECTOR3 {
    let size = game_manager(|g| g.player_movement_area_size);
    if pos.x <= -990.0 {
        pos.x = with_rng(|rng| rng.get_random_f32_in_range(size.x));
    }
    if pos.y <= -990.0 {
        pos.y = with_rng(|rng| rng.get_random_f32_in_range(size.y));
    }
    if pos.z <= -990.0 {
        pos.z = with_rng(|rng| rng.get_random_f32_in_range(800.0));
    }
    pos
}

/// The manager-wide loop from `Enemy::CheckLifeCallback`,
/// `Enemy::CheckTimerCallback`, and `ECL_OPCODE_ENEMY_KILL_ALL`: kill all
/// non-boss enemies and run any pending death callbacks.
///
/// The enemy currently checked out of the manager is passed explicitly so it
/// is updated immediately (its manager slot still holds the pre-update copy).
pub fn kill_nonboss_enemies(current_enemy: &mut Enemy) {
    let current_slot = current_enemy_slot();
    if current_enemy.flags.is_slot_occupied() && !current_enemy.flags.is_boss() {
        current_enemy.life = 0;
        if !current_enemy.flags.is_interactable()
            && crate::enemy::IS_VALID_SUB_ID(current_enemy.death_callback_sub)
        {
            ecl_manager::set_context_sub(
                current_enemy,
                current_enemy.death_callback_sub as i16,
            );
            current_enemy.death_callback_sub = NO_SUB;
        }
    }
    enemy_manager(|mgr| {
        for (idx, e) in mgr.enemies[..MAX_ENEMY_COUNT].iter_mut().enumerate() {
            if Some(idx) == current_slot {
                continue;
            }
            if !e.flags.is_slot_occupied() || e.flags.is_boss() {
                continue;
            }
            e.life = 0;
            if !e.flags.is_interactable() && crate::enemy::IS_VALID_SUB_ID(e.death_callback_sub) {
                ecl_manager::set_context_sub(e, e.death_callback_sub as i16);
                e.death_callback_sub = NO_SUB;
            }
        }
    });
}

// ---------------------------------------------------------------------------
// Chain callbacks
// ---------------------------------------------------------------------------

extern "C" fn on_update(_arg: *mut c_void) -> ChainCallbackResult {
    update_impl()
}

extern "C" fn on_draw(_arg: *mut c_void) -> ChainCallbackResult {
    enemy_manager(draw_impl)
}

pub fn OnUpdate() -> ChainCallbackResult {
    update_impl()
}

pub fn OnDraw() -> ChainCallbackResult {
    enemy_manager(draw_impl)
}

fn update_enemy_slot(i: usize, cur: &mut Enemy) {
    cur.Move();
    cur.ClampPos();
    let sprite_width = crate::bullet::sprite_width(&cur.primary_vm);
    let sprite_height = crate::bullet::sprite_height(&cur.primary_vm);
    let in_bounds = game_manager(|g| {
        g.IsInPlayArea(cur.position.x, cur.position.y, sprite_width, sprite_height)
    });
    if !cur.flags.has_been_in_bounds() && in_bounds != FALSE {
        cur.flags.set_has_been_in_bounds(true);
    }
    if cur.flags.has_been_in_bounds() && in_bounds == FALSE {
        cur.flags.set_is_slot_occupied(false);
        cur.Despawn();
        return;
    }
    if cur.life_callback_threshold >= 0 {
        cur.CheckLifeCallback();
    }
    if cur.timer_callback_threshold >= 0 {
        cur.CheckTimerCallback();
    }
    let ecl_res = ecl_manager::run_ecl(cur);
    if ecl_res == ZunResult::ZunError {
        cur.flags.set_is_slot_occupied(false);
        cur.Despawn();
        return;
    }
    cur.ClampPos();
    cur.primary_vm.color = cur.color;
    anm_manager(|anm| anm.RunAnm(&mut cur.primary_vm));
    cur.color = cur.primary_vm.color;
    for vm in &mut cur.vms {
        if enemy::valid_script(vm.script_id) && anm_manager(|anm| anm.RunAnm(vm)) != SCRIPT_RUNNING
        {
            vm.script_id = crate::game::NO_SCRIPT as i16;
        }
    }
    let mut hit_by_bomb = FALSE;
    if cur.flags.has_been_in_bounds() && !cur.flags.is_invisible() {
        let enemy_life_before_dmg = cur.life;
        if cur.flags.has_contact_hitbox() && cur.flags.is_interactable() {
            let hitbox = cur.hitbox_size / 1.5;
            if player(|p| p.CheckHit(&cur.position, &hitbox)) as i32 == COLLISION_HIT
                && cur.flags.is_interactable()
                && !cur.flags.is_boss()
            {
                cur.life -= 10;
            }
        }
        if cur.flags.is_interactable() {
            let mut damage = player(|p| {
                p.CalcDamage(&cur.position, &cur.hitbox_size, &mut hit_by_bomb)
            });
            if damage >= 70 {
                damage = 70;
            }
            game_manager(|g| g.score = g.score.wrapping_add(((damage / 5) * 10) as u32));
            let (ticks, used_bomb_tick) =
                enemy_manager(|mgr| (mgr.spellcard.ticks_active, mgr.spellcard.used_bomb_tick));
            if ticks != 0 {
                if hit_by_bomb == FALSE {
                    if damage > 7 {
                        damage /= 7;
                    } else if damage != 0 {
                        damage = 1;
                    }
                } else if used_bomb_tick != 0 {
                    if damage > 3 {
                        damage /= 3;
                    } else if damage != 0 {
                        damage = 1;
                    }
                } else {
                    // Bombs used before the spell do no damage.
                    damage = 0;
                }
            }
            if cur.flags.is_damageable() {
                cur.life -= damage;
            }
            let last_hit_y = player(|p| p.position_of_last_enemy_hit.y);
            if last_hit_y < cur.position.y {
                player(|p| p.position_of_last_enemy_hit = cur.position);
            }
        }
        if cur.life <= 0 && cur.flags.is_interactable() {
            cur.life_callback_threshold = -1;
            cur.timer_callback_threshold = -1;
            let mut drop_items = true;
            let mut run_boss_logic = false;
            match cur.flags.death_mode_raw() {
                x if x == EnemyDeathMode::SetHpTo1 as u8 => {
                    cur.life = 1;
                    cur.flags.set_is_damageable(false);
                    cur.flags.set_death_mode(EnemyDeathMode::DespawnNoCallback);
                    gui(|g| g.boss_present = false);
                    for _ in 0..3 {
                        effect_manager(|e| {
                            let _ = e.SpawnParticles(
                                cur.death_particle as i32,
                                &cur.position,
                                1,
                                COLOR_WHITE,
                            );
                        });
                    }
                    drop_items = false;
                }
                x if x == EnemyDeathMode::DisableInteraction as u8 => {
                    game_manager(|g| g.AddScore(cur.score));
                    cur.flags.set_is_interactable(false);
                    run_boss_logic = true;
                }
                x if x == EnemyDeathMode::DespawnNoCallback as u8 => {
                    game_manager(|g| g.AddScore(cur.score));
                    cur.flags.set_is_slot_occupied(false);
                    run_boss_logic = true;
                }
                x if x == EnemyDeathMode::DropItemsOnly as u8 => {}
                _ => {
                    drop_items = false;
                }
            }
            if drop_items {
                if run_boss_logic && cur.flags.is_boss() {
                    gui(|g| g.boss_present = false);
                    enemy::ReleaseEnemyEffects(cur);
                }
                if cur.item_drop >= 0 {
                    effect_manager(|e| {
                        let _ = e.SpawnParticles(
                            cur.death_spark_particle as i32 + PARTICLE_SPARK,
                            &cur.position,
                            3,
                            COLOR_WHITE,
                        );
                    });
                    item_manager(|im| {
                        im.SpawnItem(&cur.position, cur.item_drop as i32, hit_by_bomb)
                    });
                } else if cur.item_drop == ITEM_RANDOM_ITEM as i8 {
                    let spawn_index = enemy_manager(|mgr| mgr.random_item_spawn_index);
                    if spawn_index % ITEM_SPAWNS == 0 {
                        effect_manager(|e| {
                            let _ = e.SpawnParticles(
                                cur.death_spark_particle as i32 + PARTICLE_SPARK,
                                &cur.position,
                                6,
                                COLOR_WHITE,
                            );
                        });
                        let item = enemy_manager(|mgr| {
                            let table_index = mgr.random_item_table_index as usize;
                            let item =
                                RANDOM_ITEMS[table_index.min(RANDOM_ITEMS.len() - 1)] as i32;
                            let next = mgr.random_item_table_index + 1;
                            mgr.random_item_table_index = if next as usize >= RANDOM_ITEMS.len() {
                                0
                            } else {
                                next
                            };
                            item
                        });
                        item_manager(|im| im.SpawnItem(&cur.position, item, hit_by_bomb));
                    }
                    enemy_manager(|mgr| {
                        mgr.random_item_spawn_index += 1;
                    });
                }
                let boss_ticks = enemy_manager(|mgr| mgr.spellcard.ticks_active);
                if cur.flags.is_boss() && boss_ticks == 0 {
                    bullet::bullet_manager(|mgr| mgr.ClearAllWithBonus(12800, BULLET_CLEAR));
                }
                cur.life = 0;
            }
            sound_player(|s| s.QueueSound((i % 2) as i32 + SOUND_ENEMY_DIE, 0));
            effect_manager(|e| {
                let _ = e.SpawnParticles(cur.death_particle as i32, &cur.position, 1, COLOR_WHITE);
                let _ = e.SpawnParticles(
                    cur.death_spark_particle as i32 + PARTICLE_SPARK,
                    &cur.position,
                    4,
                    COLOR_WHITE,
                );
            });
            if crate::enemy::IS_VALID_SUB_ID(cur.death_callback_sub) {
                cur.ResetRank();
                cur.stack_depth = 0;
                ecl_manager::set_context_sub(cur, cur.death_callback_sub as i16);
                cur.death_callback_sub = NO_SUB;
            }
        }
        if cur.flags.is_boss() && gui(|g| g.IsMsgRunning()) == FALSE {
            gui(|g| g.SetBossHealth(cur.LifePercent()));
        }
        if cur.hit_effect_delay != 0 {
            cur.hit_effect_delay -= 1;
            cur.primary_vm.flags.set_color_op_bit(false);
        } else if enemy_life_before_dmg > cur.life {
            sound_player(|s| s.QueueSound(SOUND_ENEMY_HIT, 0));
            cur.primary_vm.flags.set_color_op_bit(true);
            cur.hit_effect_delay = 4;
        } else {
            cur.primary_vm.flags.set_color_op_bit(false);
        }
    }
    enemy::MoveEnemyEffects(cur);
    if game_manager(|g| g.is_time_stopped) == 0 {
        cur.phase_timer.tick();
    }
}

fn update_impl() -> ChainCallbackResult {
    RunTimeline();
    let mut count = 0i32;

    for i in 0..MAX_ENEMY_COUNT {
        let Some(mut cur) = enemy_manager(|mgr| {
            let e = mgr.enemies[i];
            e.flags.is_slot_occupied().then_some(e)
        }) else {
            continue;
        };
        count += 1;
        let prev_slot = CURRENT_ENEMY_SLOT.with(|c| c.replace(Some(i)));
        update_enemy_slot(i, &mut cur);
        CURRENT_ENEMY_SLOT.with(|c| c.set(prev_slot));
        enemy_manager(|mgr| {
            mgr.enemies[i] = cur;
        });
    }
    enemy_manager(|mgr| {
        mgr.enemy_count = count;
        mgr.timeline_time.tick();
    });
    ChainCallbackResult::Continue
}

fn draw_impl(mgr: &mut EnemyManager) -> ChainCallbackResult {
    for cur in &mut mgr.enemies[..MAX_ENEMY_COUNT] {
        if !cur.flags.is_slot_occupied() || cur.flags.is_invisible() {
            continue;
        }
        for j in 0..enemy::ENEMY_ANM_SLOTS / 2 {
            let vm = &mut cur.vms[j];
            if enemy::valid_script(vm.script_id) {
                if vm.auto_rotate != AnmAutoRotate::AnmAutoRotateOff as i16 {
                    vm.rotation.z = cur.angle;
                }
                vm.pos = cur.position + vm.offset;
                vm.pos.z = 0.495;
                anm_manager(|anm| anm.Draw3D(vm));
            }
        }
        if cur.flags.rotate_anm() {
            cur.primary_vm.rotation.z = cur.angle;
        }
        cur.primary_vm.pos = cur.position + cur.primary_vm.offset;
        cur.primary_vm.pos.z = 0.494;
        anm_manager(|anm| anm.Draw3D(&cur.primary_vm));
        for j in enemy::ENEMY_ANM_SLOTS / 2..enemy::ENEMY_ANM_SLOTS {
            let vm = &mut cur.vms[j];
            if enemy::valid_script(vm.script_id) {
                if vm.auto_rotate != AnmAutoRotate::AnmAutoRotateOff as i16 {
                    vm.rotation.z = cur.angle;
                }
                vm.pos = cur.position + vm.offset;
                vm.pos.z = 0.495;
                anm_manager(|anm| anm.Draw3D(vm));
            }
        }
    }
    ChainCallbackResult::Continue
}

thread_local! {
    static ENEMY_STAGE_ANM_PATHS: std::cell::RefCell<(Option<String>, Option<String>)> =
        const { std::cell::RefCell::new((None, None)) };
}

extern "C" fn added_callback(_arg: *mut c_void) -> ZunResult {
    let (first, second) = ENEMY_STAGE_ANM_PATHS.with(|cell| cell.borrow().clone());
    for (file, path) in [(8i32, first), (9i32, second)] {
        if let Some(path) = path {
            let ok = anm_manager(|anm| anm.LoadAnm(file, &path, 0x100) == ZunResult::ZunSuccess);
            if !ok {
                return ZunResult::ZunError;
            }
        }
    }
    let (a, b) = with_rng(|rng| {
        (
            rng.get_random_u16_in_range(ITEM_SPAWNS),
            rng.get_random_u16_in_range(ITEM_TABLES),
        )
    });
    enemy_manager(|mgr| {
        mgr.random_item_spawn_index = a;
        mgr.random_item_table_index = b;
        mgr.spellcard.ticks_active = 0;
        mgr.timeline_instr = 0;
    });
    ZunResult::ZunSuccess
}

extern "C" fn deleted_callback(_arg: *mut c_void) -> ZunResult {
    anm_manager(|anm| {
        anm.UnloadAnm(9);
        anm.UnloadAnm(8);
    });
    ZunResult::ZunSuccess
}

thread_local! {
    static ENEMY_CALC_HANDLE: std::cell::Cell<*mut ChainElem> =
        const { std::cell::Cell::new(std::ptr::null_mut()) };
    static ENEMY_DRAW_HANDLE: std::cell::Cell<*mut ChainElem> =
        const { std::cell::Cell::new(std::ptr::null_mut()) };
}

/// `ZunResult EnemyManager_RegisterChain(const char *, const char *)`.
pub fn RegisterChain(stg_enm1: Option<&str>, stg_enm2: Option<&str>) -> ZunResult {
    ENEMY_STAGE_ANM_PATHS.with(|cell| {
        *cell.borrow_mut() = (
            stg_enm1.map(ToOwned::to_owned),
            stg_enm2.map(ToOwned::to_owned),
        );
    });
    enemy_manager(|mgr| {
        mgr.Initialize();
        mgr.stg_enm_anm_filename = null_mut();
        mgr.stg_enm2_anm_filename = null_mut();
    });
    let calc_ptr = func_chain().create_elem_with(
        on_update,
        std::ptr::null_mut(),
        Some(added_callback),
        Some(deleted_callback),
    );
    ENEMY_CALC_HANDLE.with(|c| c.set(calc_ptr));
    let result = func_chain().add_to_calc_chain(calc_ptr, TH_CHAIN_PRIO_CALC_ENEMYMANAGER);
    if result != ZunResult::ZunSuccess {
        return result;
    }

    let draw_ptr = func_chain().create_elem_with(on_draw, std::ptr::null_mut(), None, None);
    ENEMY_DRAW_HANDLE.with(|c| c.set(draw_ptr));
    if func_chain().add_to_draw_chain(draw_ptr, TH_CHAIN_PRIO_DRAW_ENEMYMANAGER)
        != ZunResult::ZunSuccess
    {
        return ZunResult::ZunError;
    }
    ZunResult::ZunSuccess
}

/// `void EnemyManager_CutChain()`.
pub fn RemoveChain() {
    func_chain().remove(ENEMY_CALC_HANDLE.with(|c| c.replace(std::ptr::null_mut())));
    func_chain().remove(ENEMY_DRAW_HANDLE.with(|c| c.replace(std::ptr::null_mut())));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{offset_of, size_of};

    #[test]
    fn spellcard_layout() {
        assert_eq!(size_of::<Spellcard>(), 0x14);
        assert_eq!(offset_of!(Spellcard, is_capturing), 0);
        assert!(offset_of!(Spellcard, ticks_active) < offset_of!(Spellcard, capture_score));
        assert!(offset_of!(Spellcard, id) < offset_of!(Spellcard, used_bomb_tick));
        assert_eq!(RANDOM_ITEMS.len(), 32);
    }

    #[test]
    fn initialize_template() {
        let mgr = EnemyManager::new_boxed();
        assert!(mgr.enemy_template.flags.is_slot_occupied());
        assert!(mgr.enemy_template.flags.is_interactable());
        assert_eq!(mgr.enemy_template.life, 1);
        assert_eq!(mgr.enemy_template.score, 100);
        assert_eq!(mgr.enemy_template.hitbox_size.x, 12.0);
        assert_eq!(mgr.enemy_template.life_callback_threshold, -1);
        assert_eq!(mgr.enemies.len(), MAX_ENEMY_COUNT + 1);
    }

    #[test]
    fn manager_field_order() {
        assert_eq!(offset_of!(EnemyManager, stg_enm_anm_filename), 0);
        assert!(offset_of!(EnemyManager, enemy_template) < offset_of!(EnemyManager, enemies));
        assert!(offset_of!(EnemyManager, enemies) < offset_of!(EnemyManager, bosses));
        assert!(offset_of!(EnemyManager, spellcard) < offset_of!(EnemyManager, timeline_instr));
    }
}

}
