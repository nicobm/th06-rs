//! `ItemManager.hpp` / `ItemManager.cpp` — dropped items, their movement and
//! pick-up effects.

#![allow(non_snake_case)]

use crate::compat::{BOOL, D3DXVECTOR3, FALSE, TRUE};
use crate::core::{color_set_alpha, ramp_up, sincosmul, ZunTimer};

use crate::spriteengine::anm_idx::{
    ANM_SCRIPT_ITEMS_START, ANM_SPRITE_ITEM_INDICATORS_START, ANM_SPRITE_ITEM_START,
};
use crate::spriteengine::anm_vm::AnmVm;
use crate::game::shims::{
    Difficulty, MAX_POWER, POWER_PER_LEVEL, SOUND_EXTEND, SOUND_ITEM_COLLECT, SOUND_POWERUP,
};
use crate::spriteengine::anm_manager;
use crate::system::supervisor::with_supervisor as supervisor;
use crate::combat::bullet::bullet_manager;
use crate::player::with_player as player;
use crate::sound::sound_player::with_sound_player as sound_player;
use crate::gamemanager::with_game_manager as game_manager;
use crate::ascii::with_ascii_manager as ascii_manager;
use crate::gui::with_gui as gui;
use crate::core::COLOR_WHITE;
use crate::core::{COLOR_BABY_BLUE, COLOR_YELLOW};

use crate::core::RNG;

/// `enum ItemType` — one byte on `Enemy`.
#[repr(i8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemType {
    NoItem = -2,
    RandomItem = -1,
    PowerSmall = 0,
    Point = 1,
    PowerBig = 2,
    Bomb = 3,
    FullPower = 4,
    Life = 5,
    Star = 6,
}

/// `enum ItemState`
#[repr(i8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemState {
    Falling = 0,
    Magneted = 1,
    SpawnedByPlayerDeath = 2,
}

/// Continuation data for item pickups whose C++ handler calls
/// `CancelAllBullets` before finishing the pickup effects. The current item
/// stays `is_in_use` during the call so cancel stars cannot reuse its slot.
#[derive(Clone, Copy, Debug)]
enum CancelKind {
    PowerSmall { prev_power_level: usize },
    PowerBig { prev_power_level: usize },
    FullPower,
}

#[derive(Clone, Copy, Debug)]
struct PendingCancel {
    resume_index: usize,
    item_index: usize,
    position: D3DXVECTOR3,
    kind: CancelKind,
}

/// `struct Item` (0x144 bytes on the original 32-bit build).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Item {
    pub vm: AnmVm,
    pub position: D3DXVECTOR3,
    /// Reused for `startPosition` and `velocity`.
    pub start_position_velocity: D3DXVECTOR3,
    pub target_position: D3DXVECTOR3,
    pub timer: ZunTimer,
    pub item_type: i8,
    pub is_in_use: i8,
    pub is_indicator_hidden: i8,
    pub state: i8,
}

impl Item {
    pub const ZERO: Self = Self {
        vm: AnmVm::ZERO,
        position: D3DXVECTOR3::new(0.0, 0.0, 0.0),
        start_position_velocity: D3DXVECTOR3::new(0.0, 0.0, 0.0),
        target_position: D3DXVECTOR3::new(0.0, 0.0, 0.0),
        timer: ZunTimer::ZERO,
        item_type: 0,
        is_in_use: 0,
        is_indicator_hidden: 0,
        state: 0,
    };
}

impl Default for Item {
    fn default() -> Self {
        Self::ZERO
    }
}

/// `MAX_ITEMS`
pub const MAX_ITEMS: usize = 512;
/// `ITEM_DROP_RANGE` — max spawn distance used by `ECL_OPCODE_DROP_ITEMS`.
pub const ITEM_DROP_RANGE: f32 = 144.0;
const PIV_LINE: i32 = 128;
const ITEM_SIZE: f32 = 16.0;
const ITEM_HIT_SIZE: D3DXVECTOR3 = D3DXVECTOR3::new(ITEM_SIZE, ITEM_SIZE, ITEM_SIZE);

/// `struct ItemManager` (0x2894c bytes on the original 32-bit build).
#[repr(C)]
pub struct ItemManager {
    /// +1 dummy slot, so a failed spawn can be returned without a null check.
    pub items: [Item; MAX_ITEMS + 1],
    pub next_index: i32,
    pub item_count: u32,
}

impl Default for ItemManager {
    fn default() -> Self {
        Self {
            items: [Item::ZERO; MAX_ITEMS + 1],
            next_index: 0,
            item_count: 0,
        }
    }
}

impl ItemManager {
    /// `void ItemManager::SpawnItem(D3DXVECTOR3 *position, i32 type, i32 state)`
    pub fn SpawnItem(&mut self, position: &D3DXVECTOR3, item_type: i32, state: i32) {
        let mut i = 0i32;
        let mut current = self.next_index.clamp(0, MAX_ITEMS as i32) as usize;
        while i < MAX_ITEMS as i32 {
            self.next_index += 1;

            if self.items[current].is_in_use != 0 {
                if self.next_index >= MAX_ITEMS as i32 {
                    self.next_index = 0;
                    current = 0;
                } else {
                    current += 1;
                }
                i += 1;
                continue;
            }
            if self.next_index >= MAX_ITEMS as i32 {
                self.next_index = 0;
            }

            {
                let item = &mut self.items[current];
                item.is_in_use = 1;
                item.position = *position;
                item.start_position_velocity.x = 0.0;
                item.start_position_velocity.y = -2.2;
                item.start_position_velocity.z = 0.0;
                item.item_type = item_type as i8;
                item.state = state as i8;
                // `item->timer = 0` invokes `ZunTimer::SetCurrent(0)`.
                item.timer.set_current(0);

                if state == ItemState::SpawnedByPlayerDeath as i32 {
                    // From 48.0f to 336.0f
                    item.target_position.x =
                        RNG.with(|r| r.borrow_mut().get_random_f32_in_range(288.0)) + 48.0;
                    // From -64.0f to 128.0f
                    item.target_position.y =
                        RNG.with(|r| r.borrow_mut().get_random_f32_in_range(192.0)) - 64.0;
                    item.target_position.z = 0.0;
                    // start position
                    item.start_position_velocity = item.position;
                }

                anm_manager(|m| m.set_script(&mut item.vm, ANM_SCRIPT_ITEMS_START + item_type));
                item.vm.color = COLOR_WHITE;
                item.is_indicator_hidden = 1;
            }
            return;
        }
    }

    /// `void ItemManager::OnUpdate()`
    pub fn UpdateItems(&mut self) {
        let mut start = 0usize;
        let mut item_acquired: BOOL = FALSE;
        while let Some(pending) = self.on_update_range(start, &mut item_acquired) {
            bullet_manager(|m| m.CancelAllBullets());
            self.finish_after_cancel(&pending, &mut item_acquired);
            start = pending.resume_index;
        }
        if item_acquired != 0 {
            sound_player(|m| m.play_sound_id(SOUND_ITEM_COLLECT));
        }
    }

    /// Completes the tail of a power pickup after `CancelAllBullets`, matching
    /// the C++ order where the pickup effects follow the cancellation and the
    /// item only becomes reusable afterwards.
    fn finish_after_cancel(&mut self, pending: &PendingCancel, item_acquired: &mut BOOL) {
        match pending.kind {
            CancelKind::PowerSmall { prev_power_level } => {
                gui(|g| g.show_full_power_mode(0));
                let mut power_level = 0usize;
                game_manager(|gm| {
                    gm.add_score(10);
                    while i32::from(gm.current_power) >= G_POWER_UP_THRESHOLDS[power_level] {
                        power_level += 1;
                    }
                });
                gui(|g| g.redraw_frames.set_power_gauge(2));
                if power_level != prev_power_level {
                    ascii_manager(|m| {
                        m.create_power_up_popup(&pending.position, COLOR_BABY_BLUE)
                    });
                    sound_player(|m| m.play_sound_id(SOUND_POWERUP));
                } else {
                    ascii_manager(|m| {
                        m.create_score_popup(&pending.position, 10, COLOR_WHITE)
                    });
                }
                game_manager(|gm| gm.increase_subrank(1));
            }
            CancelKind::PowerBig { prev_power_level } => {
                gui(|g| g.show_full_power_mode(0));
                gui(|g| g.redraw_frames.set_power_gauge(2));
                let mut power_level = 0usize;
                game_manager(|gm| {
                    gm.add_score(10);
                    while i32::from(gm.current_power) >= G_POWER_UP_THRESHOLDS[power_level] {
                        power_level += 1;
                    }
                });
                if power_level != prev_power_level {
                    ascii_manager(|m| {
                        m.create_power_up_popup(&pending.position, COLOR_BABY_BLUE)
                    });
                    sound_player(|m| m.play_sound_id(SOUND_POWERUP));
                } else {
                    ascii_manager(|m| {
                        m.create_score_popup(&pending.position, 10, COLOR_WHITE)
                    });
                }
            }
            CancelKind::FullPower => {
                gui(|g| g.show_full_power_mode(0));
                sound_player(|m| m.play_sound_id(SOUND_POWERUP));
                ascii_manager(|m| {
                    m.create_power_up_popup(&pending.position, COLOR_BABY_BLUE)
                });
                game_manager(|gm| {
                    gm.current_power = MAX_POWER as u16;
                    gm.add_score(1000);
                });
                ascii_manager(|m| {
                    m.create_score_popup(&pending.position, 1000, COLOR_WHITE)
                });
                gui(|g| g.redraw_frames.set_power_gauge(2));
            }
        }
        self.items[pending.item_index].is_in_use = 0;
        *item_acquired = TRUE;
    }

    /// Processes active items from `start_idx..MAX_ITEMS`. Returns a
    /// [`PendingCancel`] when the current item called `CancelAllBullets`, so
    /// callers can drop any `RefCell` borrow on `G_ITEM_MANAGER` before
    /// re-entering it through spawned Star items.
    fn on_update_range(
        &mut self,
        start_idx: usize,
        item_acquired: &mut BOOL,
    ) -> Option<PendingCancel> {
        let game_speed = supervisor(|s| s.game_speed);

        if start_idx == 0 {
            self.item_count = 0;
        }
        for i in start_idx..MAX_ITEMS {
            if self.items[i].is_in_use == 0 {
                continue;
            }
            self.item_count += 1;

            // The slot is borrowed for the rest of this iteration; all other
            // state is reached through the (separate) global shims.
            let cur = &mut self.items[i];
            let mut jumped_to_yolo = false;

            if cur.state == ItemState::SpawnedByPlayerDeath as i8 {
                if cur.timer < 60 {
                    let f = f32::from(cur.timer) / 60.0;
                    // start position
                    cur.position =
                        cur.target_position * f + cur.start_position_velocity * (1.0 - f);
                    // `goto yolo`
                    jumped_to_yolo = true;
                } else if cur.timer == 60 {
                    cur.start_position_velocity = D3DXVECTOR3::new(0.0, 0.0, 0.0);
                }
            } else {
                let magneted = cur.state == ItemState::Magneted as i8
                    || (i32::from(game_manager(|m| m.current_power)) >= MAX_POWER
                        && player(|p| p.position.y) < PIV_LINE as f32);
                if magneted {
                    let player_angle = player(|p| p.AngleToPlayer(&cur.position));
                    sincosmul(&mut cur.start_position_velocity, player_angle, 8.0);
                    cur.state = ItemState::Magneted as i8;
                } else {
                    cur.start_position_velocity.x = 0.0;
                    cur.start_position_velocity.z = 0.0;
                    if cur.start_position_velocity.y < -2.2 {
                        cur.start_position_velocity.y = -2.2;
                    }
                }
            }

            if !jumped_to_yolo {
                cur.position += cur.start_position_velocity * game_speed;
                if game_manager(|m| m.game_region_size.y) + ITEM_SIZE <= cur.position.y {
                    cur.is_in_use = 0;
                    game_manager(|m| m.decrease_subrank(3));
                    continue;
                }
                if cur.start_position_velocity.y < 3.0 {
                    cur.start_position_velocity.y += 0.03 * game_speed;
                } else {
                    cur.start_position_velocity.y = 3.0;
                }
            }

            // yolo:
            if player(|p| p.CalcItemBoxCollision(&cur.position, &ITEM_HIT_SIZE)) != 0 {
                let position = cur.position;
                let item_type = cur.item_type;
                let mut pending_kind: Option<CancelKind> = None;
                game_manager(|gm| {
                    match item_type {
                        t if t == ItemType::PowerSmall as i8 => {
                            if i32::from(gm.current_power) >= MAX_POWER {
                                gm.full_power_score_idx += 1;
                                if i32::from(gm.full_power_score_idx)
                                    >= G_POWER_ITEM_SCORE.len() as i32
                                {
                                    gm.full_power_score_idx =
                                        (G_POWER_ITEM_SCORE.len() as i32 - 1) as i8;
                                }
                                let score =
                                    G_POWER_ITEM_SCORE[gm.full_power_score_idx as u8 as usize];
                                gm.add_score(score);
                                ascii_manager(|m| {
                                    m.create_score_popup(
                                        &position,
                                        score,
                                        if score >= 12800 {
                                            COLOR_YELLOW
                                        } else {
                                            COLOR_WHITE
                                        },
                                    )
                                });
                                gm.increase_subrank(1);
                            } else {
                                // `#pragma var_order(powerLevel, prevPowerLevel)`
                                let mut power_level = 0usize;
                                while i32::from(gm.current_power)
                                    >= G_POWER_UP_THRESHOLDS[power_level]
                                {
                                    power_level += 1;
                                }
                                let prev_power_level = power_level;
                                gm.full_power_score_idx = 0;
                                gm.current_power += 1;
                                if i32::from(gm.current_power) >= MAX_POWER {
                                    gm.current_power = MAX_POWER as u16;
                                    pending_kind = Some(CancelKind::PowerSmall {
                                        prev_power_level,
                                    });
                                } else {
                                    gm.add_score(10);
                                    gui(|g| g.redraw_frames.set_power_gauge(2));
                                    while i32::from(gm.current_power)
                                        >= G_POWER_UP_THRESHOLDS[power_level]
                                    {
                                        power_level += 1;
                                    }
                                    if power_level != prev_power_level {
                                        ascii_manager(|m| {
                                            m.create_power_up_popup(&position, COLOR_BABY_BLUE)
                                        });
                                        sound_player(|m| m.play_sound_id(SOUND_POWERUP));
                                    } else {
                                        ascii_manager(|m| {
                                            m.create_score_popup(&position, 10, COLOR_WHITE)
                                        });
                                    }
                                    gm.increase_subrank(1);
                                }
                            }
                        }
                        t if t == ItemType::Point as i8 => {
                            let score = match gm.difficulty {
                                d if d == Difficulty::Easy as i32
                                    || d == Difficulty::Normal as i32 =>
                                {
                                    calculate_point_score(cur.position.y, 100000, 60000, 100)
                                }
                                d if d == Difficulty::Hard as i32 => {
                                    calculate_point_score(cur.position.y, 150000, 100000, 180)
                                }
                                d if d == Difficulty::Lunatic as i32 => {
                                    calculate_point_score(cur.position.y, 200000, 150000, 270)
                                }
                                d if d == Difficulty::Extra as i32 => {
                                    calculate_point_score(cur.position.y, 300000, 200000, 400)
                                }
                                _ => 0, // the C++ switch has no default
                            };
                            let yellow = match gm.difficulty {
                                d if d == Difficulty::Easy as i32
                                    || d == Difficulty::Normal as i32 =>
                                {
                                    score >= 100000
                                }
                                d if d == Difficulty::Hard as i32 => score >= 150000,
                                d if d == Difficulty::Lunatic as i32 => score >= 200000,
                                d if d == Difficulty::Extra as i32 => score >= 300000,
                                _ => false,
                            };
                            ascii_manager(|m| {
                                m.create_score_popup(
                                    &cur.position,
                                    score,
                                    if yellow { COLOR_YELLOW } else { COLOR_WHITE },
                                )
                            });
                            gm.add_score(score);
                            gm.point_items_collected_in_stage =
                                gm.point_items_collected_in_stage.wrapping_add(1);
                            gm.point_items_collected =
                                gm.point_items_collected.wrapping_add(1);
                            gui(|g| g.redraw_frames.set_point_item_counter(2));
                            if cur.position.y < PIV_LINE as f32 {
                                gm.increase_subrank(30);
                            } else {
                                gm.increase_subrank(3);
                            }
                        }
                        t if t == ItemType::PowerBig as i8 => {
                            if i32::from(gm.current_power) >= MAX_POWER {
                                gm.full_power_score_idx += (POWER_PER_LEVEL / 2) as i8;
                                if i32::from(gm.full_power_score_idx)
                                    >= G_POWER_ITEM_SCORE.len() as i32
                                {
                                    gm.full_power_score_idx =
                                        (G_POWER_ITEM_SCORE.len() as i32 - 1) as i8;
                                }
                                let score =
                                    G_POWER_ITEM_SCORE[gm.full_power_score_idx as u8 as usize];
                                gm.add_score(score);
                                ascii_manager(|m| {
                                    m.create_score_popup(
                                        &position,
                                        score,
                                        if score >= 12800 {
                                            COLOR_YELLOW
                                        } else {
                                            COLOR_WHITE
                                        },
                                    )
                                });
                            } else {
                                let mut power_level = 0usize;
                                while i32::from(gm.current_power)
                                    >= G_POWER_UP_THRESHOLDS[power_level]
                                {
                                    power_level += 1;
                                }
                                let prev_power_level = power_level;
                                // BUG: fullPowerScoreIdx is not reset, unlike
                                // for regular power items.
                                gm.current_power += (POWER_PER_LEVEL / 2) as u16;
                                if i32::from(gm.current_power) >= MAX_POWER {
                                    gm.current_power = MAX_POWER as u16;
                                    pending_kind = Some(CancelKind::PowerBig {
                                        prev_power_level,
                                    });
                                } else {
                                    gui(|g| g.redraw_frames.set_power_gauge(2));
                                    gm.add_score(10);
                                    while i32::from(gm.current_power)
                                        >= G_POWER_UP_THRESHOLDS[power_level]
                                    {
                                        power_level += 1;
                                    }
                                    if power_level != prev_power_level {
                                        ascii_manager(|m| {
                                            m.create_power_up_popup(&position, COLOR_BABY_BLUE)
                                        });
                                        sound_player(|m| m.play_sound_id(SOUND_POWERUP));
                                    } else {
                                        ascii_manager(|m| {
                                            m.create_score_popup(&position, 10, COLOR_WHITE)
                                        });
                                    }
                                }
                            }
                        }
                        t if t == ItemType::Bomb as i8 => {
                            if gm.bombs_remaining < 8 {
                                gm.bombs_remaining += 1;
                                gui(|g| g.redraw_frames.set_bomb_icons(2));
                            }
                            gm.increase_subrank(5);
                        }
                        t if t == ItemType::Life as i8 => {
                            if gm.lives_remaining < 8 {
                                gm.lives_remaining += 1;
                                gui(|g| g.redraw_frames.set_life_icons(2));
                            }
                            gm.increase_subrank(200);
                            sound_player(|m| m.play_sound_id(SOUND_EXTEND));
                        }
                        t if t == ItemType::FullPower as i8 => {
                            if i32::from(gm.current_power) < MAX_POWER {
                                pending_kind = Some(CancelKind::FullPower);
                            } else {
                                gm.current_power = MAX_POWER as u16;
                                gm.add_score(1000);
                                ascii_manager(|m| {
                                    m.create_score_popup(&cur.position, 1000, COLOR_WHITE)
                                });
                                gui(|g| g.redraw_frames.set_power_gauge(2));
                            }
                        }
                        t if t == ItemType::Star as i8 => {
                            let mut score = (gm.graze_in_stage / 3) * 10 + 500;
                            if player(|p| p.bomb.is_active) != 0 {
                                score = 100;
                            }
                            gm.add_score(score);
                            ascii_manager(|m| {
                                m.create_star_popup(&cur.position, score, COLOR_WHITE)
                            });
                        }
                        _ => {}
                    }
                });
                if let Some(kind) = pending_kind {
                    return Some(PendingCancel {
                        resume_index: i + 1,
                        item_index: i,
                        position,
                        kind,
                    });
                }
                cur.is_in_use = 0;
                *item_acquired = TRUE;
                continue;
            }

            cur.timer.tick();
            anm_manager(|m| m.run_anm(&mut cur.vm));
        }

        None
    }

    /// `void ItemManager::MagnetAllItems()`
    pub fn CollectAll(&mut self) {
        for item in self.items.iter_mut().take(MAX_ITEMS) {
            if item.is_in_use == 0 {
                continue;
            }
            item.state = ItemState::Magneted as i8;
        }
    }

    /// `void ItemManager::OnDraw()`
    pub fn DrawItems(&mut self) {
        for cur in self.items.iter_mut().take(MAX_ITEMS) {
            if cur.is_in_use == 0 {
                continue;
            }

            let (region_x, region_y) =
                { game_manager(|gm| (gm.game_region_position.x, gm.game_region_position.y)) };
            cur.vm.pos.x = region_x + cur.position.x;
            cur.vm.pos.y = region_y + cur.position.y;
            cur.vm.pos.z = 0.01;

            if cur.position.y < -(ITEM_SIZE / 2.0) {
                cur.vm.pos.y = (ITEM_SIZE / 2.0) + region_y;
                if cur.is_indicator_hidden != 0 {
                    let sprite = ANM_SPRITE_ITEM_INDICATORS_START + cur.item_type as i32;
                    anm_manager(|m| m.set_sprite(&mut cur.vm, sprite));
                    cur.is_indicator_hidden = 0;
                }
                let mut item_alpha =
                    255 - ramp_up(255.0, (ITEM_SIZE / 2.0) - cur.position.y, 128.0) as i32;
                if item_alpha < 0x40 {
                    item_alpha = 0x40;
                }
                cur.vm.color = color_set_alpha(cur.vm.color, item_alpha as u32);
            } else if cur.is_indicator_hidden == 0 {
                let sprite = ANM_SPRITE_ITEM_START + cur.item_type as i32;
                anm_manager(|m| m.set_sprite(&mut cur.vm, sprite));
                cur.is_indicator_hidden = 1;
                cur.vm.color = COLOR_WHITE;
            }

            anm_manager(|m| m.draw_2d(&cur.vm));
        }
    }
}

/// Gensokyo-era method names kept as compatibility aliases.
#[allow(non_snake_case)]
impl ItemManager {
    pub fn spawn_item(&mut self, position: &D3DXVECTOR3, item_type: i32, state: i32) {
        self.SpawnItem(position, item_type, state);
    }

    pub fn on_update(&mut self) {
        self.UpdateItems();
    }

    pub fn on_draw(&mut self) {
        self.DrawItems();
    }

    pub fn magnet_all_items(&mut self) {
        self.CollectAll();
    }

    pub fn OnDraw(&mut self) {
        self.DrawItems();
    }

    pub fn MagnetAllItems(&mut self) {
        self.CollectAll();
    }

    pub fn Reset(&mut self) {
        *self = Self::default();
    }
}

// `ItemManager g_ItemManager`
thread_local! {
    pub static G_ITEM_MANAGER: std::cell::RefCell<ItemManager> =
        std::cell::RefCell::new(ItemManager::default());
}

/// Applies `f` to the global `ItemManager`.
pub fn item_manager<R>(f: impl FnOnce(&mut ItemManager) -> R) -> R {
    G_ITEM_MANAGER.with(|x| f(&mut x.borrow_mut()))
}

/// Runs `ItemManager::OnUpdate` on the global `G_ITEM_MANAGER`, releasing its
/// `RefCell` borrow around `BulletManager::CancelAllBullets` so star cancel
/// items spawned by reaching Full Power never re-enter `G_ITEM_MANAGER`.
pub fn on_update_global() {
    let mut start = 0usize;
    let mut item_acquired: BOOL = FALSE;
    loop {
        let pending = item_manager(|m| m.on_update_range(start, &mut item_acquired));
        let Some(pending) = pending else { break };
        bullet_manager(|m| m.CancelAllBullets());
        item_manager(|m| m.finish_after_cancel(&pending, &mut item_acquired));
        start = pending.resume_index;
    }
    if item_acquired != 0 {
        sound_player(|m| m.play_sound_id(SOUND_ITEM_COLLECT));
    }
}

// `i32 g_PowerItemScore[]`
const G_POWER_ITEM_SCORE: [i32; 31] = [
    10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 200, 300, 400, 500, 600, 700, 800, 900, 1000, 2000,
    3000, 4000, 5000, 6000, 7000, 8000, 9000, 10000, 11000, 12000, 51200,
];

// `i32 g_PowerUpThresholds[]`
const G_POWER_UP_THRESHOLDS: [i32; 11] = [
    8,   // LEVEL_1
    16,  // LEVEL_2
    32,  // LEVEL_3
    48,  // LEVEL_4
    64,  // LEVEL_5
    80,  // LEVEL_6
    96,  // LEVEL_7
    128, // MAX_POWER
    999, // LEVEL_UNREACHABLE
    1,   // "Why are there a 1 and 0 at the end of this???"
    0,
];

/// `CALCULATE_POINT_SCORE(item, top, bottom, multiplier)`
#[must_use]
pub fn calculate_point_score(y: f32, top: i32, bottom: i32, multiplier: i32) -> i32 {
    if (y as i32) < PIV_LINE {
        top
    } else {
        bottom - ((y as i32 - PIV_LINE) * multiplier)
    }
}

#[cfg(test)]
mod tests {
    use std::mem::offset_of;
    #[cfg(target_pointer_width = "32")]
    use std::mem::size_of;

    use super::*;

    #[test]
    fn enum_discriminants() {
        assert_eq!(ItemType::NoItem as i8, -2);
        assert_eq!(ItemType::RandomItem as i8, -1);
        assert_eq!(ItemType::PowerSmall as i8, 0);
        assert_eq!(ItemType::Star as i8, 6);
        assert_eq!(ItemState::Falling as i8, 0);
        assert_eq!(ItemState::SpawnedByPlayerDeath as i8, 2);
        assert_eq!(MAX_ITEMS, 512);
        assert_eq!(ITEM_DROP_RANGE, 144.0);
    }

    #[test]
    fn field_order() {
        assert_eq!(offset_of!(Item, vm), 0);
        assert!(offset_of!(Item, position) < offset_of!(Item, start_position_velocity));
        assert!(offset_of!(Item, start_position_velocity) < offset_of!(Item, target_position));
        assert!(offset_of!(Item, target_position) < offset_of!(Item, timer));
        assert!(offset_of!(Item, timer) < offset_of!(Item, item_type));
        assert!(offset_of!(Item, item_type) < offset_of!(Item, is_in_use));
        assert!(offset_of!(Item, is_in_use) < offset_of!(Item, is_indicator_hidden));
        assert!(offset_of!(Item, is_indicator_hidden) < offset_of!(Item, state));
        assert_eq!(offset_of!(ItemManager, items), 0);
        assert!(offset_of!(ItemManager, items) < offset_of!(ItemManager, next_index));
        assert!(offset_of!(ItemManager, next_index) < offset_of!(ItemManager, item_count));
    }

    #[test]
    fn score_tables() {
        assert_eq!(G_POWER_ITEM_SCORE.len(), 31);
        assert_eq!(G_POWER_ITEM_SCORE[0], 10);
        assert_eq!(G_POWER_ITEM_SCORE[29], 12000);
        assert_eq!(G_POWER_ITEM_SCORE[30], 51200);
        assert_eq!(
            G_POWER_UP_THRESHOLDS,
            [8, 16, 32, 48, 64, 80, 96, 128, 999, 1, 0]
        );
    }

    #[test]
    fn point_score_macro() {
        assert_eq!(calculate_point_score(127.9, 100000, 60000, 100), 100000);
        assert_eq!(calculate_point_score(128.0, 100000, 60000, 100), 60000);
        assert_eq!(calculate_point_score(228.0, 100000, 60000, 100), 50000);
    }

    #[test]
    fn spawn_and_magnet() {
        let mut mgr = ItemManager::default();
        let pos = D3DXVECTOR3::new(10.0, 20.0, 30.0);
        mgr.spawn_item(&pos, ItemType::PowerSmall as i32, ItemState::Falling as i32);
        assert_eq!(mgr.next_index, 1);
        assert_eq!(mgr.items[0].is_in_use, 1);
        assert_eq!(mgr.items[0].start_position_velocity.y, -2.2);
        assert_eq!(mgr.items[0].position, pos);

        mgr.magnet_all_items();
        assert_eq!(mgr.items[0].state, ItemState::Magneted as i8);

        mgr.on_update();
        assert_eq!(mgr.item_count, 1);
    }

    #[test]
    fn full_power_bullet_cancel_does_not_reenter_item_manager() {
        let player_pos = D3DXVECTOR3::new(192.0, 300.0, 0.0);
        crate::player::with_player(|p| {
            p.position = player_pos;
            p.grab_item_size = D3DXVECTOR3::new(24.0, 24.0, 5.0);
            p.grab_item_top_left = D3DXVECTOR3::new(player_pos.x - 12.0, player_pos.y - 12.0, 0.0);
            p.grab_item_bottom_right =
                D3DXVECTOR3::new(player_pos.x + 12.0, player_pos.y + 12.0, 0.0);
            p.player_state = crate::player::PlayerState::PLAYER_STATE_ALIVE as i8;
        });
        crate::gamemanager::with_game_manager(|gm| {
            gm.current_power = (MAX_POWER - 1) as u16;
            gm.game_region_size = crate::core::Float2 { x: 384.0, y: 448.0 };
        });
        crate::combat::bullet::bullet_manager(|bm| {
            bm.bullets[0].state = crate::combat::bullet::BulletState::Fired;
            bm.bullets[0].pos = D3DXVECTOR3::new(100.0, 100.0, 0.0);
        });
        item_manager(|mgr| {
            for it in &mut mgr.items {
                *it = Item::default();
            }
            mgr.next_index = 0;
            mgr.item_count = 0;
            mgr.spawn_item(
                &player_pos,
                ItemType::PowerSmall as i32,
                ItemState::Falling as i32,
            );
            // SpawnItem advanced nextIndex to 1; wrap it back to 0 so the
            // cancel-star would reuse the collected slot if that slot were
            // freed before CancelAllBullets (as the C++ ordering prevents).
            mgr.next_index = 0;
        });

        // Previously panicked with RefCell BorrowMutError when CancelAllBullets
        // spawned Star items back into G_ITEM_MANAGER.
        on_update_global();

        assert_eq!(
            crate::gamemanager::with_game_manager(|gm| gm.current_power),
            MAX_POWER as u16
        );
        item_manager(|mgr| {
            assert_eq!(mgr.items[0].is_in_use, 0);
            assert_eq!(mgr.items[1].is_in_use, 1);
            assert_eq!(mgr.items[1].item_type, ItemType::Star as i8);
        });
    }

    #[cfg(target_pointer_width = "32")]
    #[test]
    fn original_sizes() {
        assert_eq!(size_of::<Item>(), 0x144);
        assert_eq!(size_of::<ItemManager>(), 0x2894c);
    }
}
