//! `EnemyManager.hpp` / `EnemyManager.cpp` — enemy slots, the stage ECL
//! timeline, spellcard state and the update/draw chain callbacks.
//!
//! The manager is a thread-local boxed global. Callbacks use a raw pointer to
//! it (like the C++ `&g_EnemyManager`) so nested calls from `Enemy`'s
//! callbacks can reach the same manager without a re-entrant `RefCell` borrow.

#![allow(non_snake_case)]

use std::ffi::c_char;
use std::ptr::null_mut;

use crate::compat::{c_void, BOOL, D3DXVECTOR3, FALSE};
use crate::core::{
    func_chain, with_rng, ChainCallbackResult, ChainElem, ZunResult, ZunTimer, COLOR_WHITE,
    TH_CHAIN_PRIO_CALC_ENEMYMANAGER, TH_CHAIN_PRIO_DRAW_ENEMYMANAGER,
};
use crate::game::AnmAutoRotate;

use super::bullet::{self, BULLET_CLEAR};
use super::ecl_manager::{
    self, ecl_manager, TimelineEnemyCreateArgs, TimelineInstr, TimelineOpcode,
};
use super::enemy::{self, Enemy, EnemyDeathMode, NO_SUB};
use super::shims::*;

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
    pub bosses: [*mut Enemy; MAX_BOSS_COUNT],
    pub random_item_spawn_index: u16,
    pub random_item_table_index: u16,
    pub enemy_count: i32,
    pub unreferenced0: [u8; 4],
    pub spellcard: Spellcard,
    pub unreferenced1: [u8; 4],
    pub timeline_instr: *mut TimelineInstr,
    pub timeline_time: ZunTimer,
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<EnemyManager>() == 0xee5ec);
#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<Spellcard>() == 0x14);

impl Default for EnemyManager {
    fn default() -> Self {
        // SAFETY: `EnemyManager` is >1 MiB; `mem::zeroed()` zeroes the return
        // slot in-place without overflowing 2 MiB test-thread stacks.
        unsafe { std::mem::zeroed() }
    }
}

impl EnemyManager {
    /// `void EnemyManager::Initialize()`.
    pub fn Initialize(&mut self) {
        self.stg_enm_anm_filename = null_mut();
        self.stg_enm2_anm_filename = null_mut();
        self.enemy_template = Enemy::default();
        for enemy in &mut self.enemies {
            *enemy = Enemy::default();
        }
        self.bosses.fill(null_mut());
        self.random_item_spawn_index = 0;
        self.random_item_table_index = 0;
        self.enemy_count = 0;
        self.unreferenced0 = [0; 4];
        self.spellcard = Spellcard::default();
        self.unreferenced1 = [0; 4];
        self.timeline_instr = null_mut();
        self.timeline_time = ZunTimer::default();
        let e = &mut self.enemy_template;
        for vm in e.vms.iter_mut() {
            vm.script_id = crate::game::NO_SCRIPT as i16;
        }
        e.flags.set_is_slot_occupied(true);
        e.phase_timer.set_current(0);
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
        e.shoot_interval_timer.set_current(0);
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
        let mut this = Box::new(Self::default());
        this.Initialize();
        this
    }

    /// `EnemyManager::EnemyManager()`.
    pub fn new() -> Self {
        let mut this = Self::default();
        this.Initialize();
        this
    }

    /// Safe helper returning `&mut Enemy` for internal callers.
    fn spawn_enemy_ref(
        &mut self,
        ecl_sub_id: i32,
        pos: &D3DXVECTOR3,
        life: i16,
        item_drop: i16,
        score: i32,
    ) -> &mut Enemy {
        let mut slot = MAX_ENEMY_COUNT;
        for i in 0..MAX_ENEMY_COUNT {
            if !self.enemies[i].flags.is_slot_occupied() {
                slot = i;
                break;
            }
        }
        if slot < MAX_ENEMY_COUNT {
            let template = self.enemy_template;
            let new_enemy = &mut self.enemies[slot];
            *new_enemy = template;
            if life >= 0 {
                new_enemy.life = life as i32;
            }
            new_enemy.position = *pos;
            ecl_manager::set_context_sub(new_enemy, ecl_sub_id as i16);
            ecl_manager::run_ecl(new_enemy);
            new_enemy.color = new_enemy.primary_vm.color;
            new_enemy.item_drop = item_drop as i8;
            if life >= 0 {
                new_enemy.life = life as i32;
            }
            if score >= 0 {
                new_enemy.score = score;
            }
            new_enemy.max_life = new_enemy.life;
            return new_enemy;
        }
        // The dummy slot at the end is returned for a failed spawn.
        &mut self.enemies[MAX_ENEMY_COUNT]
    }

    /// `Enemy *EnemyManager::SpawnEnemy(i32, D3DXVECTOR3 *, i16, i16, i32)`.
    pub fn SpawnEnemy(
        &mut self,
        ecl_sub_id: i32,
        pos: &D3DXVECTOR3,
        life: i16,
        item_drop: i16,
        score: i32,
    ) -> *mut Enemy {
        self.spawn_enemy_ref(ecl_sub_id, pos, life, item_drop, score) as *mut Enemy
    }

    /// `void EnemyManager::RunEclTimeline()`.
    pub fn RunEclTimeline(&mut self) {
        if self.timeline_instr.is_null() {
            self.timeline_instr = ecl_manager(|mgr| mgr.timeline);
        }
        if self.timeline_instr.is_null() {
            return;
        }
        let msg_active = gui(|g| g.IsMsgActive());
        if msg_active == FALSE {
            let lives = game_manager(|g| g.GetLives());
            let subrank_increase_frame = 10 * 4 * 60 - lives * 4 * 60;
            if subrank_increase_frame != 0
                && self.timeline_time.has_ticked()
                && self.timeline_time.current % subrank_increase_frame == 0
            {
                game_manager(|g| g.IncreaseSubrank(100));
            }
        }

        while !self.timeline_instr.is_null() {
            // SAFETY: `timelineInstr` walks a loaded ECL timeline whose
            // instructions are 8-byte headers followed by typed arguments.
            let instr = unsafe { &*self.timeline_instr };
            if instr.time < 0 {
                break;
            }
            if self.timeline_time.current == instr.time as i32 {
                match TimelineOpcode::from_raw(instr.op_code as i32) {
                    Some(TimelineOpcode::EnemyCreate) => {
                        if gui(|g| g.IsBossPresent()) == FALSE {
                            // SAFETY: raw ECL pointers and thread-local globals stay live for
                            // the duration of this call; see the module-level notes above.
                            let args = unsafe {
                                timeline_args::<TimelineEnemyCreateArgs>(self.timeline_instr)
                            };
                            self.SpawnEnemy(
                                instr.arg0 as i32,
                                &args.pos,
                                args.sub_life as i16,
                                args.item_drop as i16,
                                args.score as i32,
                            );
                        }
                    }
                    Some(TimelineOpcode::DummyCreate) => {
                        if gui(|g| g.IsBossPresent()) == FALSE {
                            // SAFETY: raw ECL pointers and thread-local globals stay live for
                            // the duration of this call; see the module-level notes above.
                            let pos = unsafe { timeline_pos(self.timeline_instr) };
                            self.SpawnEnemy(
                                instr.arg0 as i32,
                                &pos,
                                -1,
                                ITEM_RANDOM_ITEM as i16,
                                -1,
                            );
                        }
                    }
                    Some(TimelineOpcode::EnemyCreateMirror) => {
                        if gui(|g| g.IsBossPresent()) == FALSE {
                            // SAFETY: raw ECL pointers and thread-local globals stay live for
                            // the duration of this call; see the module-level notes above.
                            let args = unsafe {
                                timeline_args::<TimelineEnemyCreateArgs>(self.timeline_instr)
                            };
                            let e = self.spawn_enemy_ref(
                                instr.arg0 as i32,
                                &args.pos,
                                args.sub_life as i16,
                                args.item_drop as i16,
                                args.score as i32,
                            );
                            e.flags.set_mirrored(true);
                        }
                    }
                    Some(TimelineOpcode::DummyCreateMirror) => {
                        if gui(|g| g.IsBossPresent()) == FALSE {
                            // SAFETY: raw ECL pointers and thread-local globals stay live for
                            // the duration of this call; see the module-level notes above.
                            let pos = unsafe { timeline_pos(self.timeline_instr) };
                            let e = self.spawn_enemy_ref(
                                instr.arg0 as i32,
                                &pos,
                                -1,
                                ITEM_RANDOM_ITEM as i16,
                                -1,
                            );
                            e.flags.set_mirrored(true);
                        }
                    }
                    Some(TimelineOpcode::EnemyCreateRandom) => {
                        if gui(|g| g.IsBossPresent()) == FALSE {
                            // SAFETY: raw ECL pointers and thread-local globals stay live for
                            // the duration of this call; see the module-level notes above.
                            let args = unsafe {
                                timeline_args::<TimelineEnemyCreateArgs>(self.timeline_instr)
                            };
                            let pos = randomize_pos(args.pos);
                            self.SpawnEnemy(
                                instr.arg0 as i32,
                                &pos,
                                args.sub_life as i16,
                                args.item_drop as i16,
                                args.score as i32,
                            );
                        }
                    }
                    Some(TimelineOpcode::DummyCreateRandom) => {
                        if gui(|g| g.IsBossPresent()) == FALSE {
                            // SAFETY: raw ECL pointers and thread-local globals stay live for
                            // the duration of this call; see the module-level notes above.
                            let pos = randomize_pos(unsafe { timeline_pos(self.timeline_instr) });
                            self.SpawnEnemy(
                                instr.arg0 as i32,
                                &pos,
                                -1,
                                ITEM_RANDOM_ITEM as i16,
                                -1,
                            );
                        }
                    }
                    Some(TimelineOpcode::EnemyCreateMirrorRandom) => {
                        if gui(|g| g.IsBossPresent()) == FALSE {
                            // SAFETY: raw ECL pointers and thread-local globals stay live for
                            // the duration of this call; see the module-level notes above.
                            let args = unsafe {
                                timeline_args::<TimelineEnemyCreateArgs>(self.timeline_instr)
                            };
                            let pos = randomize_pos(args.pos);
                            let e = self.spawn_enemy_ref(
                                instr.arg0 as i32,
                                &pos,
                                args.sub_life as i16,
                                args.item_drop as i16,
                                args.score as i32,
                            );
                            e.flags.set_mirrored(true);
                        }
                    }
                    Some(TimelineOpcode::DummyCreateMirrorRandom) => {
                        if gui(|g| g.IsBossPresent()) == FALSE {
                            // SAFETY: raw ECL pointers and thread-local globals stay live for
                            // the duration of this call; see the module-level notes above.
                            let pos = randomize_pos(unsafe { timeline_pos(self.timeline_instr) });
                            let e = self.spawn_enemy_ref(
                                instr.arg0 as i32,
                                &pos,
                                -1,
                                ITEM_RANDOM_ITEM as i16,
                                -1,
                            );
                            e.flags.set_mirrored(true);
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
                        gui(|g| g.MsgRead(MSG_SCRIPT_ID(character, num)));
                    }
                    Some(TimelineOpcode::MsgWait) => {
                        if gui(|g| g.MsgWait()) != FALSE {
                            self.timeline_time.decrement(1);
                            return;
                        }
                    }
                    Some(TimelineOpcode::BossInterrupt) => {
                        // SAFETY: raw ECL pointers and thread-local globals stay live for
                        // the duration of this call; see the module-level notes above.
                        let (id, sub) = unsafe {
                            (
                                timeline_u32(self.timeline_instr, 0) as usize,
                                timeline_u32(self.timeline_instr, 1) as i32,
                            )
                        };
                        if let Some(boss) = self.bosses.get(id).copied() {
                            if !boss.is_null() {
                                // SAFETY: raw ECL pointers and thread-local globals stay live for
                                // the duration of this call; see the module-level notes above.
                                unsafe { (*boss).pending_interrupt = sub };
                            }
                        }
                    }
                    Some(TimelineOpcode::PlayerPower) => {
                        game_manager(|g| g.current_power = instr.arg0 as i32)
                    }
                    Some(TimelineOpcode::BossWait) => {
                        let id = instr.arg0 as usize;
                        if let Some(boss) = self.bosses.get(id).copied() {
                            // SAFETY: raw ECL pointers and thread-local globals stay live for
                            // the duration of this call; see the module-level notes above.
                            if !boss.is_null() && unsafe { (*boss).flags.is_slot_occupied() } {
                                self.timeline_time.decrement(1);
                                return;
                            }
                        }
                    }
                    None => {}
                }
            } else if self.timeline_time.current < instr.time as i32 {
                break;
            }
            if instr.size <= 0 {
                break;
            }
            // SAFETY: raw ECL pointers and thread-local globals stay live for
            // the duration of this call; see the module-level notes above.
            self.timeline_instr = unsafe { timeline_advance(self.timeline_instr, instr.size) };
        }
        if gui(|g| g.IsMsgActive()) == FALSE {
            game_manager(|g| g.gameplay_ticks += 1);
        }
    }
}

#[must_use]
pub fn new() -> EnemyManager {
    EnemyManager::new()
}

thread_local! {
    /// `g_EnemyManager`, boxed because it is ~0xee5ec bytes.
    pub static ENEMY_MANAGER: std::cell::UnsafeCell<Box<EnemyManager>> =
        std::cell::UnsafeCell::new(EnemyManager::new_boxed());
    /// `g_EnemyManagerCalcChain`.
    static CALC_CHAIN: std::cell::UnsafeCell<ChainElem> =
        std::cell::UnsafeCell::new(ChainElem::new());
    /// `g_EnemyDrawChain`.
    static DRAW_CHAIN: std::cell::UnsafeCell<ChainElem> =
        std::cell::UnsafeCell::new(ChainElem::new());
}

pub fn enemy_manager<R>(f: impl FnOnce(&mut EnemyManager) -> R) -> R {
    // SAFETY: single-threaded game session.
    ENEMY_MANAGER.with(|cell| f(unsafe { (&mut *cell.get()).as_mut() }))
}

/// Returns a stable raw pointer to the global manager, as the C++ callbacks
/// receive via `ChainElem::arg`.
fn manager_ptr() -> *mut EnemyManager {
    // SAFETY: single-threaded game session; `ENEMY_MANAGER` outlives callbacks.
    ENEMY_MANAGER.with(|cell| unsafe { (&mut *cell.get()).as_mut() as *mut EnemyManager })
}

// ---------------------------------------------------------------------------
// Timeline argument readers
// ---------------------------------------------------------------------------

unsafe fn timeline_args<T: Copy>(instr: *const TimelineInstr) -> T {
    let ptr = (instr as *const u8).add(std::mem::size_of::<TimelineInstr>()) as *const T;
    // SAFETY: the timeline instruction's `size` covers its argument block.
    ptr.read_unaligned()
}

// SAFETY: raw ECL pointers and thread-local globals stay live for
// the duration of this call; see the module-level notes above.
unsafe fn timeline_pos(instr: *const TimelineInstr) -> D3DXVECTOR3 {
    timeline_args::<D3DXVECTOR3>(instr)
}

unsafe fn timeline_u32(instr: *const TimelineInstr, n: usize) -> u32 {
    let ptr = (instr as *const u8).add(std::mem::size_of::<TimelineInstr>() + n * 4) as *const u32;
    // SAFETY: see `timeline_args`.
    ptr.read_unaligned()
}

unsafe fn timeline_advance(instr: *const TimelineInstr, size: i16) -> *mut TimelineInstr {
    // SAFETY: `size` is the byte size of the current instruction.
    (instr as *mut u8).add(size as usize) as *mut TimelineInstr
}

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

/// The manager-wide loop from `Enemy::HandleLifeCallback` and
/// `Enemy::HandleTimerCallback`: kill all non-boss enemies and run any pending
/// death callbacks.
pub fn kill_nonboss_enemies() {
    let mgr = manager_ptr();
    // SAFETY: `mgr` is the boxed global; this loop only touches its enemy
    // slots through raw pointers, like the original C++.
    unsafe {
        for i in 0..MAX_ENEMY_COUNT {
            let e = std::ptr::addr_of_mut!((*mgr).enemies[i]);
            if !(*e).flags.is_slot_occupied() || (*e).flags.is_boss() {
                continue;
            }
            (*e).life = 0;
            if !(*e).flags.is_interactable()
                && super::enemy::IS_VALID_SUB_ID((*e).death_callback_sub)
            {
                ecl_manager::set_context_sub(&mut *e, (*e).death_callback_sub as i16);
                (*e).death_callback_sub = NO_SUB;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Chain callbacks
// ---------------------------------------------------------------------------

extern "C" fn on_update(_arg: *mut c_void) -> ChainCallbackResult {
    enemy_manager(update_impl)
}

extern "C" fn on_draw(_arg: *mut c_void) -> ChainCallbackResult {
    enemy_manager(draw_impl)
}

pub fn update() -> ChainCallbackResult {
    enemy_manager(update_impl)
}

pub fn draw() -> ChainCallbackResult {
    enemy_manager(draw_impl)
}

fn update_impl(mgr: &mut EnemyManager) -> ChainCallbackResult {
    mgr.RunEclTimeline();
    let mut hit_by_bomb: BOOL;
    let mut count = 0i32;
    let enemies_ptr = mgr.enemies.as_mut_ptr();

    for i in 0..MAX_ENEMY_COUNT {
        // SAFETY: each slot is visited exactly once; every access below is
        // through the raw pointer or short-lived `&mut` to that slot.
        let cur = unsafe { &mut *enemies_ptr.add(i) };
        if !cur.flags.is_slot_occupied() {
            continue;
        }
        count += 1;
        cur.Move();
        cur.ClampPos();
        let sprite_width = super::bullet::sprite_width(&cur.primary_vm);
        let sprite_height = super::bullet::sprite_height(&cur.primary_vm);
        let in_bounds = game_manager(|g| {
            g.IsInBounds(cur.position.x, cur.position.y, sprite_width, sprite_height)
        });
        if cur.flags.has_been_in_bounds() == false && in_bounds != FALSE {
            cur.flags.set_has_been_in_bounds(true);
        }
        if cur.flags.has_been_in_bounds() && in_bounds == FALSE {
            cur.flags.set_is_slot_occupied(false);
            cur.Despawn();
            continue;
        }
        if cur.life_callback_threshold >= 0 {
            cur.HandleLifeCallback();
        }
        if cur.timer_callback_threshold >= 0 {
            cur.HandleTimerCallback();
        }
        if ecl_manager::run_ecl(cur) == ZunResult::ZunError {
            cur.flags.set_is_slot_occupied(false);
            cur.Despawn();
            continue;
        }
        cur.ClampPos();
        cur.primary_vm.color = cur.color;
        anm_manager(|anm| anm.RunAnm(&mut cur.primary_vm));
        cur.color = cur.primary_vm.color;
        for j in 0..enemy::ENEMY_ANM_SLOTS {
            if enemy::valid_script(cur.vms[j].script_id)
                && anm_manager(|anm| anm.RunAnm(&mut cur.vms[j])) != SCRIPT_RUNNING
            {
                cur.vms[j].script_id = crate::game::NO_SCRIPT as i16;
            }
        }
        hit_by_bomb = FALSE;
        if cur.flags.has_been_in_bounds() && !cur.flags.is_invisible() {
            let enemy_life_before_dmg = cur.life;
            if cur.flags.has_contact_hitbox() && cur.flags.is_interactable() {
                let hitbox = cur.hitbox_size / 1.5;
                if player(|p| p.CheckCollision(&cur.position, &hitbox)) as i32 == COLLISION_HIT
                    && cur.flags.is_interactable()
                    && !cur.flags.is_boss()
                {
                    cur.life -= 10;
                }
            }
            if cur.flags.is_interactable() {
                let mut damage = player(|p| {
                    p.CalcDamageToEnemy(&cur.position, &cur.hitbox_size, &mut hit_by_bomb)
                });
                if damage >= 70 {
                    damage = 70;
                }
                game_manager(|g| g.score = g.score.wrapping_add(((damage / 5) * 10) as u32));
                let ticks = mgr.spellcard.ticks_active;
                if ticks != 0 {
                    if hit_by_bomb == FALSE {
                        if damage > 7 {
                            damage /= 7;
                        } else if damage != 0 {
                            damage = 1;
                        }
                    } else {
                        let used_bomb_tick = mgr.spellcard.used_bomb_tick;
                        if used_bomb_tick != 0 {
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
                match cur.flags.death_mode() {
                    EnemyDeathMode::SetHpTo1 => {
                        cur.life = 1;
                        cur.flags.set_is_damageable(false);
                        cur.flags.set_death_mode(EnemyDeathMode::DespawnNoCallback);
                        gui(|g| g.SetBossPresent(FALSE));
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
                    EnemyDeathMode::DisableInteraction => {
                        game_manager(|g| g.AddScore(cur.score));
                        cur.flags.set_is_interactable(false);
                        run_boss_logic = true;
                    }
                    EnemyDeathMode::DespawnNoCallback => {
                        game_manager(|g| g.AddScore(cur.score));
                        cur.flags.set_is_slot_occupied(false);
                        run_boss_logic = true;
                    }
                    EnemyDeathMode::DropItemsOnly => {}
                }
                if drop_items {
                    if run_boss_logic && cur.flags.is_boss() {
                        gui(|g| g.SetBossPresent(FALSE));
                        enemy::ResetSpellEffects(cur);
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
                        // SAFETY: raw ECL pointers and thread-local globals stay live for
                        // the duration of this call; see the module-level notes above.
                        let spawn_index = mgr.random_item_spawn_index;
                        if spawn_index % ITEM_SPAWNS == 0 {
                            effect_manager(|e| {
                                let _ = e.SpawnParticles(
                                    cur.death_spark_particle as i32 + PARTICLE_SPARK,
                                    &cur.position,
                                    6,
                                    COLOR_WHITE,
                                );
                            });
                            // SAFETY: raw ECL pointers and thread-local globals stay live for
                            // the duration of this call; see the module-level notes above.
                            let table_index = mgr.random_item_table_index as usize;
                            let item = RANDOM_ITEMS[table_index.min(RANDOM_ITEMS.len() - 1)] as i32;
                            item_manager(|im| im.SpawnItem(&cur.position, item, hit_by_bomb));
                            // SAFETY: raw ECL pointers and thread-local globals stay live for
                            // the duration of this call; see the module-level notes above.
                            let next = mgr.random_item_table_index + 1;
                            let next = if next as usize >= RANDOM_ITEMS.len() {
                                0
                            } else {
                                next
                            };
                            // SAFETY: raw ECL pointers and thread-local globals stay live for
                            // the duration of this call; see the module-level notes above.
                            mgr.random_item_table_index = next;
                        }
                        // SAFETY: raw ECL pointers and thread-local globals stay live for
                        // the duration of this call; see the module-level notes above.
                        mgr.random_item_spawn_index += 1;
                    }
                    // SAFETY: raw ECL pointers and thread-local globals stay live for
                    // the duration of this call; see the module-level notes above.
                    let boss_ticks = mgr.spellcard.ticks_active;
                    if cur.flags.is_boss() && boss_ticks == 0 {
                        bullet::despawn_bullets_for_score(12800, BULLET_CLEAR);
                    }
                    cur.life = 0;
                }
                sound_player(|s| s.PlaySoundId((i % 2) as i32 + SOUND_ENEMY_DIE));
                effect_manager(|e| {
                    let _ =
                        e.SpawnParticles(cur.death_particle as i32, &cur.position, 1, COLOR_WHITE);
                    let _ = e.SpawnParticles(
                        cur.death_spark_particle as i32 + PARTICLE_SPARK,
                        &cur.position,
                        4,
                        COLOR_WHITE,
                    );
                });
                if super::enemy::IS_VALID_SUB_ID(cur.death_callback_sub) {
                    cur.ResetRank();
                    cur.stack_depth = 0;
                    ecl_manager::set_context_sub(cur, cur.death_callback_sub as i16);
                    cur.death_callback_sub = NO_SUB;
                }
            }
            if cur.flags.is_boss() && gui(|g| g.IsMsgActive()) == FALSE {
                gui(|g| g.SetBossHealthBar(cur.LifePercent()));
            }
            if cur.hit_effect_delay != 0 {
                cur.hit_effect_delay -= 1;
                cur.primary_vm.flags.set_color_op_bit(false);
            } else if enemy_life_before_dmg > cur.life {
                sound_player(|s| s.PlaySoundId(SOUND_ENEMY_HIT));
                cur.primary_vm.flags.set_color_op_bit(true);
                cur.hit_effect_delay = 4;
            } else {
                cur.primary_vm.flags.set_color_op_bit(false);
            }
        }
        enemy::update_spell_effects(cur);
        if game_manager(|g| g.is_time_stopped) == FALSE {
            cur.phase_timer.tick();
        }
    }
    mgr.enemy_count = count;
    mgr.timeline_time.tick();
    ChainCallbackResult::Continue
}

fn draw_impl(mgr: &mut EnemyManager) -> ChainCallbackResult {
    let enemies_ptr = mgr.enemies.as_mut_ptr();
    for i in 0..MAX_ENEMY_COUNT {
        // SAFETY: each slot is visited once; VM pointers are non-owning.
        let cur = unsafe { &mut *enemies_ptr.add(i) };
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

extern "C" fn added_callback(_arg: *mut c_void) -> ZunResult {
    let (first, second) = enemy_manager(|mgr| {
        let first = if mgr.stg_enm_anm_filename.is_null() {
            None
        } else {
            // SAFETY: the filename is a NUL-terminated string passed to
            // `EnemyManager_RegisterChain`.
            Some(
                unsafe { std::ffi::CStr::from_ptr(mgr.stg_enm_anm_filename) }
                    .to_string_lossy()
                    .into_owned(),
            )
        };
        let second = if mgr.stg_enm2_anm_filename.is_null() {
            None
        } else {
            // SAFETY: see `first`.
            Some(
                unsafe { std::ffi::CStr::from_ptr(mgr.stg_enm2_anm_filename) }
                    .to_string_lossy()
                    .into_owned(),
            )
        };
        (first, second)
    });
    for (file, path) in [(8i32, first), (9i32, second)] {
        if let Some(path) = path {
            if path.is_empty() || path == "dummy" {
                continue;
            }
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
        mgr.timeline_instr = null_mut();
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

/// `ZunResult EnemyManager_RegisterChain(const char *, const char *)`.
pub fn register_chain(stg_enm1: *const c_char, stg_enm2: *const c_char) -> ZunResult {
    let ptr = manager_ptr();
    // SAFETY: the boxed global lives for the whole thread.
    unsafe {
        (*ptr).Initialize();
        (*ptr).stg_enm_anm_filename = stg_enm1;
        (*ptr).stg_enm2_anm_filename = stg_enm2;
    }
    let result = CALC_CHAIN.with(|cell| {
        // SAFETY: single-threaded chain registration.
        let elem = unsafe { &mut *cell.get() };
        elem.set_callback(on_update);
        elem.added_callback = Some(added_callback);
        elem.deleted_callback = Some(deleted_callback);
        elem.arg = ptr as *mut c_void;
        func_chain().add_to_calc_chain(elem as *mut ChainElem, TH_CHAIN_PRIO_CALC_ENEMYMANAGER)
    });
    if result != ZunResult::ZunSuccess {
        return result;
    }

    DRAW_CHAIN.with(|cell| {
        // SAFETY: single-threaded chain registration.
        let elem = unsafe { &mut *cell.get() };
        elem.set_callback(on_draw);
        elem.arg = ptr as *mut c_void;
        func_chain().add_to_draw_chain(elem as *mut ChainElem, TH_CHAIN_PRIO_DRAW_ENEMYMANAGER)
    });
    ZunResult::ZunSuccess
}

/// `void EnemyManager_CutChain()`.
pub fn cut_chain() {
    CALC_CHAIN.with(|cell| {
        // SAFETY: single-threaded chain teardown.
        let ptr = unsafe { &mut *cell.get() as *mut ChainElem };
        func_chain().cut(ptr);
    });
    DRAW_CHAIN.with(|cell| {
        // SAFETY: single-threaded chain teardown.
        let ptr = unsafe { &mut *cell.get() as *mut ChainElem };
        func_chain().cut(ptr);
    });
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
