//! Placeholders for types that are not ported yet.
//!
//! The bullet/bomb/enemy modules keep the original gameplay control flow, but
//! the systems they talk to (player, GUI, items, effects, renderer, audio) are
//! not available in this crate yet. Everything here is an inert stand-in with
//! the same call sequence as the C++ code. Every such item is marked
//! `TODO(port)`; replacing one of these shims with the real type must not
//! require changing the ported gameplay logic.

#![allow(non_snake_case)]

use std::cell::RefCell;

use crate::compat::{BOOL, D3DCOLOR, D3DXVECTOR3, FALSE, TRUE};
use crate::core::{Float2, ZunResult, ZunTimer};
use crate::game::AnmVm;

// ---------------------------------------------------------------------------
// Animation manager (delegated to `crate::anm::anm_manager`)
// ---------------------------------------------------------------------------

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct AnmManager {
    pub unused: u8,
}

impl AnmManager {
    pub fn SetScript(&mut self, vm: &mut AnmVm, script: i32) {
        crate::anm::anm_manager(|m| m.set_script(vm, script));
    }

    pub fn SetNewScript(&mut self, vm: &mut AnmVm, script: i32) {
        crate::anm::anm_manager(|m| m.set_new_script(vm, script));
    }

    pub fn SetSprite(&mut self, vm: &mut AnmVm, sprite: i32) {
        crate::anm::anm_manager(|m| {
            let _ = m.set_sprite(vm, sprite);
        });
    }

    pub fn SetNewSprite(&mut self, vm: &mut AnmVm, sprite: i32) {
        crate::anm::anm_manager(|m| m.set_new_sprite(vm, sprite));
    }

    #[must_use]
    pub fn RunAnm(&mut self, vm: &mut AnmVm) -> i32 {
        crate::anm::anm_manager(|m| m.run_anm(vm))
    }

    pub fn Draw3D(&mut self, vm: &AnmVm) {
        crate::anm::anm_manager(|m| {
            let _ = m.draw_3d(vm);
        });
    }

    pub fn Draw2D(&mut self, vm: &AnmVm) {
        crate::anm::anm_manager(|m| {
            let _ = m.draw_2d(vm);
        });
    }

    pub fn Draw3DRotated(&mut self, vm: &AnmVm) {
        crate::anm::anm_manager(|m| {
            let _ = m.draw_3d_rotated(vm);
        });
    }

    pub fn Draw2DRotated(&mut self, vm: &AnmVm) {
        crate::anm::anm_manager(|m| {
            let _ = m.draw_2d_rotated(vm);
        });
    }

    pub fn LoadAnm(&mut self, file: i32, path: &str, offset: i32) -> ZunResult {
        crate::anm::anm_manager(|m| m.load_anm(file, path, offset))
    }

    pub fn UnloadAnm(&mut self, file: i32) {
        crate::anm::anm_manager(|m| m.unload_anm(file));
    }
}

/// The only `RunAnm` status the ported managers distinguish.
pub const SCRIPT_RUNNING: i32 = 0;

// ---------------------------------------------------------------------------
// Player (unified with real `crate::player::player::Player`)
// ---------------------------------------------------------------------------

pub use crate::player::player::{BombCallback, BombInfo, Player, PlayerRect};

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

/// TODO(port): replace with the real `Catk` from `ResultScreen.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Catk {
    pub base: [u8; 0xc],
    pub capture_score: i32,
    pub idx: u16,
    pub name_csum: u8,
    pub recent_shot_types: [u8; 5],
    pub name: [u8; 34],
    pub unreferenced: [u8; 2],
    pub attempts: u16,
    pub captures: u16,
}

impl Default for Catk {
    fn default() -> Self {
        Self {
            base: [0; 0xc],
            capture_score: 0,
            idx: 0,
            name_csum: 0,
            recent_shot_types: [0; 5],
            name: [0; 34],
            unreferenced: [0; 2],
            attempts: 0,
            captures: 0,
        }
    }
}

pub const MAX_SPELL_ATTEMPTS: i32 = 9999;
pub const CATK_COUNT: usize = 64;

/// TODO(port): replace with the real `GameManager` from `GameManager.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct GameManager {
    pub score: u32,
    pub difficulty: i32,
    pub graze_in_stage: i32,
    pub graze_in_total: i32,
    pub is_in_replay: BOOL,
    pub deaths: i32,
    pub bombs_used: i32,
    pub spellcards_captured: i32,
    pub is_time_stopped: BOOL,
    pub catk: [Catk; CATK_COUNT],
    pub current_power: i32,
    pub point_items_collected_in_stage: i32,
    pub point_items_collected: i32,
    pub lives_remaining: i32,
    pub bombs_remaining: i32,
    pub character: i32,
    pub shot_type: i32,
    pub gameplay_ticks: i32,
    pub current_stage: i32,
    pub game_region_position: Float2,
    pub game_region_size: Float2,
    pub player_movement_area_size: Float2,
    pub rank: i32,
    pub sub_rank: i32,
}

impl Default for GameManager {
    fn default() -> Self {
        Self {
            score: 0,
            difficulty: Difficulty::Normal as i32,
            graze_in_stage: 0,
            graze_in_total: 0,
            is_in_replay: FALSE,
            deaths: 0,
            bombs_used: 0,
            spellcards_captured: 0,
            is_time_stopped: FALSE,
            catk: [Catk::default(); CATK_COUNT],
            current_power: 0,
            point_items_collected_in_stage: 0,
            point_items_collected: 0,
            lives_remaining: 0,
            bombs_remaining: 0,
            character: 0,
            shot_type: 0,
            gameplay_ticks: 0,
            current_stage: StageNumber::DummyStage as i32,
            game_region_position: Float2 {
                x: GAME_REGION_POS_X,
                y: GAME_REGION_POS_Y,
            },
            game_region_size: Float2 {
                x: GAME_REGION_WIDTH,
                y: GAME_REGION_HEIGHT,
            },
            player_movement_area_size: Float2 {
                x: GAME_REGION_WIDTH - 32.0,
                y: GAME_REGION_HEIGHT - 32.0,
            },
            rank: 0,
            sub_rank: 0,
        }
    }
}

impl GameManager {
    pub fn AddScore(&mut self, points: i32) {
        self.score = crate::system::game_manager::with_game_manager(|real| {
            real.add_score(points);
            real.score
        });
    }

    pub fn IncreaseSubrank(&mut self, amount: i32) {
        let (rank, sub_rank) = crate::system::game_manager::with_game_manager(|real| {
            real.increase_subrank(amount);
            (real.rank, real.sub_rank)
        });
        self.rank = rank;
        self.sub_rank = sub_rank;
    }

    pub fn DecreaseSubrank(&mut self, amount: i32) {
        let (rank, sub_rank) = crate::system::game_manager::with_game_manager(|real| {
            real.decrease_subrank(amount);
            (real.rank, real.sub_rank)
        });
        self.rank = rank;
        self.sub_rank = sub_rank;
    }

    #[must_use]
    pub fn GetLives(&self) -> i32 {
        self.lives_remaining
    }

    /// Ported from `GameManager::IsInBounds` (1.02h).
    #[must_use]
    pub fn IsInBounds(&self, x: f32, y: f32, width: f32, height: f32) -> BOOL {
        if width / 2.0 + x < GAME_REGION_LEFT || x - width / 2.0 > self.game_region_size.x {
            return FALSE;
        }
        if height / 2.0 + y < GAME_REGION_TOP || y - height / 2.0 > self.game_region_size.y {
            return FALSE;
        }
        TRUE
    }

    #[must_use]
    pub fn RankLerpInt(&self, min_val: i32, max_val: i32) -> i32 {
        self.rank * (max_val - min_val) / 32 + min_val
    }

    #[must_use]
    pub fn RankLerpFloat(&self, min_val: f32, max_val: f32) -> f32 {
        self.rank as f32 * (max_val - min_val) / 32.0 + min_val
    }
}

/// TODO(port): replace with the real `Gui` from `Gui.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Gui {
    /// Mirrors `Gui::bossHealthBarValue`, written by `ECL_OPCODE_BOSS_SET`.
    pub boss_health_bar_value: f32,
}

impl Gui {
    pub fn EndPlayerSpellcard(&mut self) {
        crate::ui::gui::with_gui(|g| g.end_player_spellcard());
    }
    pub fn ShowBombNamePortrait(&mut self, script: i32, name: &str) {
        crate::ui::gui::with_gui(|g| g.show_bomb_name_portrait(script as u32, name));
    }
    pub fn ShowBonusScore(&mut self, score: i32) {
        crate::ui::gui::with_gui(|g| g.show_bonus_score(score.max(0) as u32));
    }
    #[must_use]
    pub fn IsMsgActive(&self) -> BOOL {
        crate::ui::gui::with_gui(|g| g.is_msg_active())
    }
    #[must_use]
    pub fn IsBossPresent(&self) -> BOOL {
        crate::ui::gui::with_gui(|g| g.boss_present as BOOL)
    }
    pub fn SetSpellcardSeconds(&mut self, seconds: i32) {
        crate::ui::gui::with_gui(|g| g.spellcard_seconds_remaining = seconds);
    }
    pub fn MsgRead(&mut self, script: i32) {
        crate::ui::gui::with_gui(|g| g.msg_read(script));
    }
    #[must_use]
    pub fn MsgWait(&mut self) -> BOOL {
        crate::ui::gui::with_gui(|g| g.msg_wait())
    }
    pub fn SetBossPresent(&mut self, present: BOOL) {
        crate::ui::gui::with_gui(|g| g.boss_present = present != FALSE);
    }
    pub fn SetBossHealthBar(&mut self, percent: f32) {
        self.boss_health_bar_value = percent;
        crate::ui::gui::with_gui(|g| g.boss_health_bar_value = percent);
    }
    pub fn ShowSpellcard(&mut self, sprite: i32, name: &[u8]) {
        let len = name.iter().position(|&b| b == 0).unwrap_or(name.len());
        let s = crate::compat::decode_shift_jis(&name[..len]);
        crate::ui::gui::with_gui(|g| g.show_spellcard(sprite, &s));
    }
    pub fn EndEnemySpellcard(&mut self) {
        crate::ui::gui::with_gui(|g| g.end_enemy_spellcard());
    }
    #[must_use]
    pub fn SpellcardSecondsRemaining(&self) -> i32 {
        crate::ui::gui::with_gui(|g| g.spellcard_seconds_remaining)
    }
    pub fn ShowSpellcardBonus(&mut self, score: i32) {
        crate::ui::gui::with_gui(|g| g.show_spellcard_bonus(score.max(0) as u32));
    }
    pub fn SetLives(&mut self, lives: i32) {
        crate::ui::gui::with_gui(|g| g.boss_life_count = lives);
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ItemManager {
    pub next_index: i32,
    pub item_count: u32,
}

impl ItemManager {
    pub fn SpawnItem(&mut self, position: &D3DXVECTOR3, item_type: i32, state: i32) {
        crate::game::item_manager::item_manager(|m| m.spawn_item(position, item_type, state));
    }
    pub fn OnUpdate(&mut self) {
        crate::game::item_manager::item_manager(|m| m.on_update());
    }
    pub fn OnDraw(&mut self) {
        crate::game::item_manager::item_manager(|m| m.on_draw());
    }
    pub fn MagnetAllItems(&mut self) {
        crate::game::item_manager::item_manager(|m| m.magnet_all_items());
    }

    pub fn Reset(&mut self) {
        self.next_index = 0;
        self.item_count = 0;
        crate::game::item_manager::item_manager(|m| {
            *m = crate::game::item_manager::ItemManager::default();
        });
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EffectManager {
    pub next_index: i32,
    pub active_effects: i32,
    pub effects: [crate::game::Effect; MAX_EFFECT_COUNT + 1],
}

pub const MAX_EFFECT_COUNT: usize = 512;

impl Default for EffectManager {
    fn default() -> Self {
        Self {
            next_index: 0,
            active_effects: 0,
            effects: [crate::game::Effect::default(); MAX_EFFECT_COUNT + 1],
        }
    }
}

impl EffectManager {
    #[must_use]
    pub fn SpawnParticles(
        &mut self,
        effect_id: i32,
        pos: &D3DXVECTOR3,
        count: i32,
        tint: D3DCOLOR,
    ) -> usize {
        crate::game::effect_manager::effect_manager(|m| {
            m.spawn_particles(effect_id, pos, count, tint)
        })
    }
}

pub fn with_effect<R>(handle: usize, f: impl FnOnce(&mut crate::game::Effect) -> R) -> Option<R> {
    crate::game::effect_manager::with_effect(handle, f)
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SoundPlayer {
    pub last_sound_id: i32,
}

impl SoundPlayer {
    pub fn PlaySoundId(&mut self, id: i32) {
        self.last_sound_id = id;
        crate::sound::sound_player::with_sound_player(|p| p.PlaySoundId(id, 0));
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Stage {
    pub spellcard_state: i32,
    pub spellcard_ticks: i32,
    pub unpause_flag: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct AsciiManager {
    pub last_color: D3DCOLOR,
}

impl AsciiManager {
    pub fn CreateScorePopup(&mut self, pos: &D3DXVECTOR3, score: i32, color: D3DCOLOR) {
        self.last_color = color;
        crate::ui::ascii_manager::with_ascii_manager(|am| am.create_score_popup(pos, score, color));
    }
}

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
#[derive(Clone, Copy, Debug, Default)]
pub struct ScreenEffectShim {
    pub effect_type: i32,
    pub duration: u32,
    pub generic_param: u32,
    pub shakiness_param: u32,
    pub timer: ZunTimer,
}

// ---------------------------------------------------------------------------
// Globals. `LocalKey::with` cannot hand a `RefMut` out of its closure, so
// every accessor applies the caller's closure while the borrow is alive.
// ---------------------------------------------------------------------------

thread_local! {
    pub static GAME_MANAGER: RefCell<GameManager> = RefCell::new(GameManager::default());
    pub static GUI: RefCell<Gui> = const { RefCell::new(Gui { boss_health_bar_value: 0.0 }) };
    pub static ANM_MANAGER: RefCell<AnmManager> = const { RefCell::new(AnmManager { unused: 0 }) };
    pub static ITEM_MANAGER: RefCell<ItemManager> =
        const { RefCell::new(ItemManager { next_index: 0, item_count: 0 }) };
    pub static EFFECT_MANAGER: RefCell<EffectManager> = RefCell::new(EffectManager::default());
    pub static SOUND_PLAYER: RefCell<SoundPlayer> =
        const { RefCell::new(SoundPlayer { last_sound_id: 0 }) };
    pub static STAGE: RefCell<Stage> =
        const { RefCell::new(Stage { spellcard_state: 0, spellcard_ticks: 0, unpause_flag: 0 }) };
    pub static SUPERVISOR: RefCell<SupervisorShim> = RefCell::new(SupervisorShim::default());
    pub static ASCII_MANAGER: RefCell<AsciiManager> =
        const { RefCell::new(AsciiManager { last_color: 0 }) };
    pub static EFFECTS_COLOR_TABLE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn copy_catk_to_shim(src: &crate::system::game_manager::Catk, dst: &mut Catk) {
    dst.base[..4].copy_from_slice(&src.base.magic.to_le_bytes());
    dst.base[4..6].copy_from_slice(&src.base.unk_len.to_le_bytes());
    dst.base[6..8].copy_from_slice(&src.base.length.to_le_bytes());
    dst.base[8] = src.base.version;
    dst.capture_score = src.capture_score;
    dst.idx = src.idx;
    dst.name_csum = src.name_csum;
    dst.recent_shot_types = src.recent_shot_types;
    for (d, &s) in dst.name.iter_mut().zip(src.name.iter()) {
        *d = s as u8;
    }
    dst.unreferenced = src.unreferenced;
    dst.attempts = src.attempts;
    dst.captures = src.captures;
}

fn copy_catk_from_shim(src: &Catk, dst: &mut crate::system::game_manager::Catk) {
    dst.base.magic = u32::from_le_bytes([src.base[0], src.base[1], src.base[2], src.base[3]]);
    dst.base.unk_len = u16::from_le_bytes([src.base[4], src.base[5]]);
    dst.base.length = u16::from_le_bytes([src.base[6], src.base[7]]);
    dst.base.version = src.base[8];
    dst.capture_score = src.capture_score;
    dst.idx = src.idx;
    dst.name_csum = src.name_csum;
    dst.recent_shot_types = src.recent_shot_types;
    for (d, &s) in dst.name.iter_mut().zip(src.name.iter()) {
        *d = s as std::ffi::c_char;
    }
    dst.unreferenced = src.unreferenced;
    dst.attempts = src.attempts;
    dst.captures = src.captures;
}

pub fn player<R>(f: impl FnOnce(&mut Player) -> R) -> R {
    crate::player::player::with_player(f)
}
pub fn game_manager<R>(f: impl FnOnce(&mut GameManager) -> R) -> R {
    GAME_MANAGER.with(|cell| {
        let mut g = cell.borrow_mut();
        crate::system::game_manager::with_game_manager(|real| {
            g.score = real.score;
            g.difficulty = real.difficulty;
            g.graze_in_stage = real.graze_in_stage;
            g.graze_in_total = real.graze_in_total;
            g.is_in_replay = real.is_in_replay;
            g.deaths = real.deaths;
            g.bombs_used = real.bombs_used;
            g.spellcards_captured = real.spellcards_captured;
            g.is_time_stopped = real.is_time_stopped as BOOL;
            for (dst, src) in g.catk.iter_mut().zip(real.catk.iter()) {
                copy_catk_to_shim(src, dst);
            }
            g.current_power = i32::from(real.current_power);
            g.point_items_collected_in_stage = i32::from(real.point_items_collected_in_stage);
            g.point_items_collected = i32::from(real.point_items_collected);
            g.lives_remaining = i32::from(real.lives_remaining);
            g.bombs_remaining = i32::from(real.bombs_remaining);
            g.character = i32::from(real.character);
            g.shot_type = i32::from(real.shot_type);
            g.gameplay_ticks = real.gameplay_ticks;
            g.current_stage = real.current_stage;
            g.game_region_position = real.game_region_position;
            g.game_region_size = real.game_region_size;
            g.player_movement_area_size = real.player_movement_area_size;
            g.rank = real.rank;
            g.sub_rank = real.sub_rank;
        });

        let res = f(&mut g);

        crate::system::game_manager::with_game_manager(|real| {
            real.score = g.score;
            real.difficulty = g.difficulty;
            real.graze_in_stage = g.graze_in_stage;
            real.graze_in_total = g.graze_in_total;
            real.deaths = g.deaths;
            real.bombs_used = g.bombs_used;
            real.spellcards_captured = g.spellcards_captured;
            real.is_time_stopped = (g.is_time_stopped != FALSE) as i8;
            for (src, dst) in g.catk.iter().zip(real.catk.iter_mut()) {
                copy_catk_from_shim(src, dst);
            }
            real.current_power = g.current_power.clamp(0, i32::from(u16::MAX)) as u16;
            real.point_items_collected_in_stage = g
                .point_items_collected_in_stage
                .clamp(0, i32::from(u16::MAX)) as u16;
            real.point_items_collected =
                g.point_items_collected.clamp(0, i32::from(u16::MAX)) as u16;
            real.lives_remaining = g.lives_remaining.clamp(-128, 127) as i8;
            real.bombs_remaining = g.bombs_remaining.clamp(-128, 127) as i8;
            real.gameplay_ticks = g.gameplay_ticks;
            real.rank = g.rank;
            real.sub_rank = g.sub_rank;
        });
        res
    })
}
pub fn gui<R>(f: impl FnOnce(&mut Gui) -> R) -> R {
    let initial_bar = crate::ui::gui::with_gui(|real| real.boss_health_bar_value);
    let (res, new_bar) = GUI.with(|cell| {
        let mut g = cell.borrow_mut();
        g.boss_health_bar_value = initial_bar;
        let res = f(&mut g);
        (res, g.boss_health_bar_value)
    });
    if new_bar.to_bits() != initial_bar.to_bits() {
        crate::ui::gui::with_gui(|real| {
            real.boss_health_bar_value = new_bar;
        });
    }
    res
}
pub fn anm_manager<R>(f: impl FnOnce(&mut AnmManager) -> R) -> R {
    ANM_MANAGER.with(|cell| f(&mut cell.borrow_mut()))
}
pub fn item_manager<R>(f: impl FnOnce(&mut ItemManager) -> R) -> R {
    ITEM_MANAGER.with(|cell| f(&mut cell.borrow_mut()))
}
pub fn effect_manager<R>(f: impl FnOnce(&mut EffectManager) -> R) -> R {
    EFFECT_MANAGER.with(|cell| f(&mut cell.borrow_mut()))
}
pub fn sound_player<R>(f: impl FnOnce(&mut SoundPlayer) -> R) -> R {
    SOUND_PLAYER.with(|cell| f(&mut cell.borrow_mut()))
}
pub fn stage<R>(f: impl FnOnce(&mut Stage) -> R) -> R {
    let (spellcard_state, spellcard_ticks, unpause_flag) = crate::player::stage::with_stage(|real| {
        (real.spellcard_state, real.spellcard_ticks, real.unpause_flag as i32)
    });
    let (res, new_state, new_ticks, new_unpause) = STAGE.with(|cell| {
        let mut s = cell.borrow_mut();
        s.spellcard_state = spellcard_state;
        s.spellcard_ticks = spellcard_ticks;
        s.unpause_flag = unpause_flag;
        let res = f(&mut s);
        (res, s.spellcard_state, s.spellcard_ticks, s.unpause_flag as u8)
    });
    crate::player::stage::with_stage(|real| {
        real.spellcard_state = new_state;
        real.spellcard_ticks = new_ticks;
        real.unpause_flag = new_unpause;
    });
    res
}
pub fn supervisor<R>(f: impl FnOnce(&mut SupervisorShim) -> R) -> R {
    let (game_speed, hw_vp) = crate::system::supervisor::with_supervisor(|real| {
        (
            if real.game_speed == 0.0 {
                1.0
            } else {
                real.game_speed
            },
            real.has_d3d_hardware_vertex_processing as BOOL,
        )
    });
    SUPERVISOR.with(|cell| {
        let mut s = cell.borrow_mut();
        s.game_speed = game_speed;
        s.has_d3d_hardware_vertex_processing = hw_vp;
        f(&mut s)
    })
}
pub fn ascii_manager<R>(f: impl FnOnce(&mut AsciiManager) -> R) -> R {
    ASCII_MANAGER.with(|cell| f(&mut cell.borrow_mut()))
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

/// TODO(port): from `GameManager.hpp`.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Difficulty {
    Easy = 0,
    Normal = 1,
    Hard = 2,
    Lunatic = 3,
    Extra = 4,
}

/// TODO(port): from `GameManager.hpp`.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StageNumber {
    DummyStage = 0,
    Stage1 = 1,
    Stage2 = 2,
    Stage3 = 3,
    Stage4 = 4,
    Stage5 = 5,
    Stage6 = 6,
    ExtraStage = 7,
}

/// TODO(port): from `ItemManager.hpp`.
#[repr(i32)]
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

pub const ITEM_RANDOM_ITEM: i32 = ItemType::RandomItem as i32;
pub const ITEM_POWER_SMALL: i32 = ItemType::PowerSmall as i32;
pub const ITEM_POINT: i32 = ItemType::Point as i32;
pub const ITEM_POWER_BIG: i32 = ItemType::PowerBig as i32;
pub const ITEM_STAR: i32 = ItemType::Star as i32;

/// TODO(port): from `ItemManager.hpp`.
pub const ITEM_STATE_FALLING: i32 = 0;
pub const ITEM_STATE_MAGNETED: i32 = 1;
pub const ITEM_STATE_SPAWNED_BY_PLAYER_DEATH: i32 = 2;
pub const ITEM_DROP_RANGE: f32 = 144.0;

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

/// TODO(port): from `SoundPlayer.hpp`.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundIdx {
    NoSound = -1,
    SoundShoot = 0,
    SoundShoot2 = 1,
    SoundEnemyDie = 2,
    SoundEnemyDie2 = 3,
    SoundPichun = 4,
    SoundCharge = 5,
    SoundCharge2 = 6,
    SoundBullet = 7,
    SoundBullet2 = 8,
    SoundBullet3 = 9,
    SoundMenuSelect = 10,
    SoundMenuCancel = 11,
    SoundMoveCursor = 12,
    SoundFantasySealStart = 13,
    SoundSpellcard = 14,
    SoundFantasySealAttack = 15,
    SoundLaser = 16,
    SoundLaser2 = 17,
    SoundBossDie = 18,
    SoundMasterSpark = 19,
    SoundEnemyHit = 20,
    SoundItemCollect = 21,
    SoundBullet4 = 22,
    SoundBullet5 = 23,
    SoundBullet6 = 24,
    SoundSparkle = 25,
    SoundSparkle2 = 26,
    SoundSparkle3 = 27,
    SoundExtend = 28,
    SoundTimerWarning = 29,
    SoundGraze = 30,
    SoundPowerup = 31,
}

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
    crate::game::screen_effect::screen_effect_register_chain(
        effect_type,
        duration,
        effect_param1,
        effect_param2,
        unused_effect_param,
    )
}

pub fn ScreenEffect_DrawRect(rect: &crate::core::FloatRect, color: D3DCOLOR) {
    crate::game::screen_effect::screen_effect_draw_rect(rect, color);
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

/// TODO(port): from `Global.hpp` / `AnmManager.hpp`.
pub const TH_ERR_ECLMANAGER_ENEMY_DATA_CORRUPT: &str = "eclmanager: enemy data corrupt";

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
    let gs = crate::system::supervisor::with_supervisor(|s| s.game_speed);
    if gs == 0.0 {
        1.0
    } else {
        gs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(gm.IsInBounds(192.0, 224.0, 16.0, 16.0), TRUE);
        assert_eq!(gm.IsInBounds(-10.0, 224.0, 16.0, 16.0), FALSE);
        assert_eq!(gm.IsInBounds(192.0, 500.0, 16.0, 16.0), FALSE);
        assert_eq!(gm.RankLerpInt(0, 32), 0);
    }
}
