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
// Animation manager
// ---------------------------------------------------------------------------

/// TODO(port): replace with the real `AnmManager` from `AnmManager.hpp`.
/// No method touches the renderer or the sprite table; `sprite` pointers on
/// `AnmVm` therefore stay null in this build.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct AnmManager {
    /// TODO(port): real fields.
    pub unused: u8,
}

impl AnmManager {
    /// TODO(port): real `AnmManager::SetScript`.
    pub fn SetScript(&mut self, vm: &mut AnmVm, script: i32) {
        vm.script_id = script as i16;
    }

    /// TODO(port): real `AnmManager::SetNewScript`.
    pub fn SetNewScript(&mut self, vm: &mut AnmVm, script: i32) {
        vm.script_id = script as i16;
    }

    /// TODO(port): real `AnmManager::SetSprite`.
    pub fn SetSprite(&mut self, vm: &mut AnmVm, sprite: i32) {
        vm.sprite_id = sprite as i16;
    }

    /// TODO(port): real `AnmManager::SetNewSprite`.
    pub fn SetNewSprite(&mut self, vm: &mut AnmVm, sprite: i32) {
        vm.sprite_id = sprite as i16;
    }

    /// TODO(port): real `AnmManager::RunAnm`; the real manager returns a
    /// finished status once the script ends. Returning `0` keeps scripts
    /// "running" forever, which is the same behaviour as the game shim.
    #[must_use]
    pub fn RunAnm(&mut self, _vm: &mut AnmVm) -> i32 {
        SCRIPT_RUNNING
    }

    /// TODO(port): real `AnmManager::Draw3D`.
    pub fn Draw3D(&mut self, _vm: &AnmVm) {}

    /// TODO(port): real `AnmManager::Draw2D`.
    pub fn Draw2D(&mut self, _vm: &AnmVm) {}

    /// TODO(port): real `AnmManager::Draw3DRotated`.
    pub fn Draw3DRotated(&mut self, _vm: &AnmVm) {}

    /// TODO(port): real `AnmManager::Draw2DRotated`.
    pub fn Draw2DRotated(&mut self, _vm: &AnmVm) {}

    /// TODO(port): real `AnmManager::LoadAnm`.
    pub fn LoadAnm(&mut self, _file: i32, _path: &str, _offset: i32) -> ZunResult {
        ZunResult::ZunSuccess
    }

    /// TODO(port): real `AnmManager::UnloadAnm`.
    pub fn UnloadAnm(&mut self, _file: i32) {}
}

/// The only `RunAnm` status the ported managers distinguish.
pub const SCRIPT_RUNNING: i32 = 0;

// ---------------------------------------------------------------------------
// Player
// ---------------------------------------------------------------------------

/// TODO(port): replace with the real `BombCallback` typedef.
pub type BombCallback = Option<extern "C" fn(*mut Player)>;

pub const MAX_BOMB_PROJECTILES: usize = 8;
pub const VMS_PER_BOMB_PROJECTILE: usize = 4;
pub const REIMU_A_BOMB_PROJECTILES: usize = 8;
pub const REIMU_B_BOMB_PROJECTILES: usize = 4;
pub const MARISA_A_BOMB_PROJECTILES: usize = 8;
pub const MARISA_B_BOMB_PROJECTILES: usize = 4;
pub const MAX_DAMAGE_REGION_COUNT: usize = 32;
pub const MAX_CANCEL_REGION_COUNT: usize = 16;

/// TODO(port): replace with the real `PlayerRect` from `Player.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlayerRect {
    pub pos: Float2,
    pub size: Float2,
}

/// TODO(port): replace with the real `BombInfo` from `Player.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct BombInfo {
    pub is_active: BOOL,
    pub duration: i32,
    pub timer: ZunTimer,
    pub calc: BombCallback,
    pub draw: BombCallback,
    pub projectile_state: [i32; MAX_BOMB_PROJECTILES],
    pub projectile_custom: [f32; MAX_BOMB_PROJECTILES],
    pub projectile_position: [D3DXVECTOR3; MAX_BOMB_PROJECTILES],
    pub projectile_velocity: [D3DXVECTOR3; MAX_BOMB_PROJECTILES],
    pub vms: [AnmVm; MAX_BOMB_PROJECTILES * VMS_PER_BOMB_PROJECTILE],
}

impl Default for BombInfo {
    fn default() -> Self {
        // SAFETY: every field is a POD scalar, a repr(C) struct/array, or an
        // optional function pointer whose zero bit pattern is `None`.
        unsafe { std::mem::zeroed() }
    }
}

/// TODO(port): the parts of `Player` (`Player.hpp`) that the ported combat
/// modules read and write. Field order follows the original struct where the
/// field exists there; the damage/cancel region arrays are kept in full.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Player {
    pub vm: AnmVm,
    pub position: D3DXVECTOR3,
    pub hitbox_top_left: D3DXVECTOR3,
    pub hitbox_bottom_right: D3DXVECTOR3,
    pub hitbox_size: D3DXVECTOR3,
    pub option_position: [D3DXVECTOR3; 2],
    pub damage_region_position: [D3DXVECTOR3; MAX_DAMAGE_REGION_COUNT],
    pub damage_region_size: [D3DXVECTOR3; MAX_DAMAGE_REGION_COUNT],
    pub damage_region_damage: [i32; MAX_DAMAGE_REGION_COUNT],
    pub damage_region_damage_dealt: [i32; MAX_DAMAGE_REGION_COUNT],
    pub cancel_regions: [PlayerRect; MAX_CANCEL_REGION_COUNT],
    pub shot_timer: [ZunTimer; 2],
    pub speed_multiplier_during_bomb: Float2,
    pub respawn_timer: i32,
    pub bullet_grace_period: i32,
    pub player_state: i8,
    pub orb_state: i8,
    pub is_focused: i8,
    pub particle_timer: u8,
    pub alignment_padding: [u8; 3],
    pub position_of_last_enemy_hit: D3DXVECTOR3,
    pub fire_bullet_timer: ZunTimer,
    pub state_timer: ZunTimer,
    pub bomb: BombInfo,
}

impl Default for Player {
    fn default() -> Self {
        // SAFETY: all fields are POD / repr(C) arrays, function pointers are
        // optional and `None` is represented by a null pointer.
        unsafe { std::mem::zeroed() }
    }
}

impl Player {
    /// TODO(port): real `Player::AngleToPlayer`.
    #[must_use]
    pub fn AngleToPlayer(&self, _position: &D3DXVECTOR3) -> f32 {
        0.0
    }

    /// TODO(port): real `Player::AngleFromPlayer`.
    #[must_use]
    pub fn AngleFromPlayer(&self, _position: &D3DXVECTOR3) -> f32 {
        0.0
    }

    /// TODO(port): real `Player::CheckGraze`.
    #[must_use]
    pub fn CheckGraze(&self, _position: &D3DXVECTOR3, _size: &D3DXVECTOR3) -> i32 {
        COLLISION_NONE
    }

    /// TODO(port): real `Player::CheckCollision`.
    #[must_use]
    pub fn CheckCollision(&self, _position: &D3DXVECTOR3, _size: &D3DXVECTOR3) -> i32 {
        COLLISION_NONE
    }

    /// TODO(port): real `Player::CalcLaserHitbox`.
    #[must_use]
    pub fn CalcLaserHitbox(
        &self,
        _laser_center: &D3DXVECTOR3,
        _laser_size: &D3DXVECTOR3,
        _laser_position: &D3DXVECTOR3,
        _angle: f32,
        _can_graze: BOOL,
    ) -> i32 {
        COLLISION_NONE
    }

    /// TODO(port): real `Player::CalcDamageToEnemy`.
    #[must_use]
    pub fn CalcDamageToEnemy(
        &self,
        _enemy_pos: &D3DXVECTOR3,
        _enemy_size: &D3DXVECTOR3,
        _hit_by_bomb: &mut BOOL,
    ) -> i32 {
        0
    }
}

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
        // SAFETY: all fields are POD arrays/scalars; `[u8; 34]` also has a
        // valid all-zero representation.
        unsafe { std::mem::zeroed() }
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
    /// TODO(port): real `GameManager::AddScore`.
    pub fn AddScore(&mut self, points: i32) {
        self.score = self.score.wrapping_add(points as u32);
    }

    /// TODO(port): real `GameManager::IncreaseSubrank`.
    pub fn IncreaseSubrank(&mut self, amount: i32) {
        self.sub_rank += amount;
    }

    /// TODO(port): real `GameManager::DecreaseSubrank`.
    pub fn DecreaseSubrank(&mut self, amount: i32) {
        self.sub_rank -= amount;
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
    /// TODO(port): real `Gui::EndPlayerSpellcard`.
    pub fn EndPlayerSpellcard(&mut self) {}
    /// TODO(port): real `Gui::ShowBombNamePortrait`.
    pub fn ShowBombNamePortrait(&mut self, _script: i32, _name: &str) {}
    /// TODO(port): real `Gui::ShowBonusScore`.
    pub fn ShowBonusScore(&mut self, _score: i32) {}
    /// TODO(port): real `Gui::IsMsgActive`.
    #[must_use]
    pub fn IsMsgActive(&self) -> BOOL {
        FALSE
    }
    /// TODO(port): real `Gui::IsBossPresent`.
    #[must_use]
    pub fn IsBossPresent(&self) -> BOOL {
        FALSE
    }
    /// TODO(port): real `Gui::SetSpellcardSeconds`.
    pub fn SetSpellcardSeconds(&mut self, _seconds: i32) {}
    /// TODO(port): real `Gui::MsgRead`.
    pub fn MsgRead(&mut self, _script: i32) {}
    /// TODO(port): real `Gui::MsgWait`.
    #[must_use]
    pub fn MsgWait(&mut self) -> BOOL {
        FALSE
    }
    /// TODO(port): real `Gui::SetBossPresent`.
    pub fn SetBossPresent(&mut self, _present: BOOL) {}
    /// TODO(port): real `Gui::SetBossHealthBar`.
    pub fn SetBossHealthBar(&mut self, _percent: f32) {}
    /// TODO(port): real `Gui::ShowSpellcard`.
    pub fn ShowSpellcard(&mut self, _sprite: i32, _name: &[u8]) {}
    /// TODO(port): real `Gui::EndEnemySpellcard`.
    pub fn EndEnemySpellcard(&mut self) {}
    /// TODO(port): real `Gui::SpellcardSecondsRemaining`.
    #[must_use]
    pub fn SpellcardSecondsRemaining(&self) -> i32 {
        0
    }
    /// TODO(port): real `Gui::ShowSpellcardBonus`.
    pub fn ShowSpellcardBonus(&mut self, _score: i32) {}
    /// TODO(port): real `Gui::SetLives`.
    pub fn SetLives(&mut self, _lives: i32) {}
}

/// TODO(port): replace with the real `ItemManager` from `ItemManager.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ItemManager {
    pub next_index: i32,
    pub item_count: u32,
}

impl ItemManager {
    /// TODO(port): real `ItemManager::SpawnItem`.
    pub fn SpawnItem(&mut self, _position: &D3DXVECTOR3, _item_type: i32, _state: i32) {}
    /// TODO(port): real `ItemManager::OnUpdate`.
    pub fn OnUpdate(&mut self) {}
    /// TODO(port): real `ItemManager::OnDraw`.
    pub fn OnDraw(&mut self) {}
    /// TODO(port): real `ItemManager::MagnetAllItems`.
    pub fn MagnetAllItems(&mut self) {}

    /// Mirrors `ZERO_MEMORY(&g_ItemManager)`.
    pub fn Reset(&mut self) {
        self.next_index = 0;
        self.item_count = 0;
    }
}

/// TODO(port): replace with the real `EffectManager` from `EffectManager.hpp`.
/// A fixed slot array lets `SpawnParticles` hand out a stable `*mut Effect`,
/// matching the C++ return type.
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
    /// TODO(port): real `EffectManager::SpawnParticles`; the slot and the
    /// effect's animation are not initialized yet, but its position and tint
    /// are so callers can keep mutating the returned effect like the C++ does.
    #[must_use]
    pub fn SpawnParticles(
        &mut self,
        _effect_id: i32,
        pos: &D3DXVECTOR3,
        _count: i32,
        _tint: D3DCOLOR,
    ) -> *mut crate::game::Effect {
        let idx = (self.next_index as usize) % self.effects.len();
        self.next_index = self.next_index.wrapping_add(1);
        self.effects[idx].position = *pos;
        &mut self.effects[idx] as *mut crate::game::Effect
    }
}

/// TODO(port): replace with the real `SoundPlayer` from `SoundPlayer.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SoundPlayer {
    /// Last id requested, kept so tests can inspect the call sequence.
    pub last_sound_id: i32,
}

impl SoundPlayer {
    /// TODO(port): real `SoundPlayer::PlaySoundId`.
    pub fn PlaySoundId(&mut self, id: i32) {
        self.last_sound_id = id;
    }
}

/// TODO(port): replace with the real `Stage` from `Stage.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Stage {
    pub spellcard_state: i32,
    pub spellcard_ticks: i32,
    pub unpause_flag: i32,
}

/// TODO(port): replace with the real `AsciiManager` from `AsciiManager.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct AsciiManager {
    pub last_color: D3DCOLOR,
}

impl AsciiManager {
    /// TODO(port): real `AsciiManager::CreateScorePopup`.
    pub fn CreateScorePopup(&mut self, _pos: &D3DXVECTOR3, _score: i32, color: D3DCOLOR) {
        self.last_color = color;
    }
}

/// TODO(port): a documented no-op stand-in for `IDirect3DDevice8`.
///
/// Draw calls keep the original call sequence but change no render state;
/// gameplay logic never reads the result.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct D3dDeviceShim {
    pub last_render_state: u32,
    pub last_render_value: u32,
}

impl D3dDeviceShim {
    /// TODO(port): real `IDirect3DDevice8::SetRenderState`.
    pub fn SetRenderState(&mut self, state: u32, value: u32) {
        self.last_render_state = state;
        self.last_render_value = value;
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
    /// TODO(port): real `g_Player`.
    pub static PLAYER: RefCell<Player> = RefCell::new(Player::default());
    /// TODO(port): real `g_GameManager`.
    pub static GAME_MANAGER: RefCell<GameManager> = RefCell::new(GameManager::default());
    /// TODO(port): real `g_Gui`.
    pub static GUI: RefCell<Gui> = RefCell::new(Gui::default());
    /// TODO(port): real `g_AnmManager`.
    pub static ANM_MANAGER: RefCell<AnmManager> = RefCell::new(AnmManager::default());
    /// TODO(port): real `g_ItemManager`.
    pub static ITEM_MANAGER: RefCell<ItemManager> = RefCell::new(ItemManager::default());
    /// TODO(port): real `g_EffectManager`.
    pub static EFFECT_MANAGER: RefCell<EffectManager> = RefCell::new(EffectManager::default());
    /// TODO(port): real `g_SoundPlayer`.
    pub static SOUND_PLAYER: RefCell<SoundPlayer> = RefCell::new(SoundPlayer::default());
    /// TODO(port): real `g_Stage`.
    pub static STAGE: RefCell<Stage> = RefCell::new(Stage::default());
    /// TODO(port): real `g_Supervisor`.
    pub static SUPERVISOR: RefCell<SupervisorShim> = RefCell::new(SupervisorShim::default());
    /// TODO(port): real `g_AsciiManager`.
    pub static ASCII_MANAGER: RefCell<AsciiManager> = RefCell::new(AsciiManager::default());
    /// Active `g_EffectsColor` table (0 = with texture blending).
    pub static EFFECTS_COLOR_TABLE: RefCell<usize> = const { RefCell::new(0) };
}

pub fn player<R>(f: impl FnOnce(&mut Player) -> R) -> R {
    PLAYER.with(|cell| f(&mut cell.borrow_mut()))
}
pub fn game_manager<R>(f: impl FnOnce(&mut GameManager) -> R) -> R {
    GAME_MANAGER.with(|cell| f(&mut cell.borrow_mut()))
}
pub fn gui<R>(f: impl FnOnce(&mut Gui) -> R) -> R {
    GUI.with(|cell| f(&mut cell.borrow_mut()))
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
    STAGE.with(|cell| f(&mut cell.borrow_mut()))
}
pub fn supervisor<R>(f: impl FnOnce(&mut SupervisorShim) -> R) -> R {
    SUPERVISOR.with(|cell| f(&mut cell.borrow_mut()))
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

/// TODO(port): real `ScreenEffect_RegisterChain`.
#[must_use]
pub fn ScreenEffect_RegisterChain(
    effect_type: i32,
    duration: u32,
    effect_param1: u32,
    effect_param2: u32,
    _unused_effect_param: u32,
) -> *mut ScreenEffectShim {
    // The caller never dereferences this pointer in the ported code; a real
    // implementation will own one effect per registered chain element.
    Box::into_raw(Box::new(ScreenEffectShim {
        effect_type,
        duration,
        generic_param: effect_param1,
        shakiness_param: effect_param2,
        timer: ZunTimer::default(),
    }))
}

/// TODO(port): real `ScreenEffect_DrawRect`.
pub fn ScreenEffect_DrawRect(_rect: &crate::core::FloatRect, _color: D3DCOLOR) {}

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

/// TODO(port): from `Director.hpp`.
#[must_use]
pub const fn IsNotLoadingNextStage() -> bool {
    true
}

/// TODO(port): from `Supervisor.hpp` (stubbed: hardware vertex processing off).
#[must_use]
pub const fn HasD3dHardwareVertexProcessing() -> bool {
    false
}

/// TODO(port): from `Supervisor.hpp` (stubbed: blending enabled).
#[must_use]
pub const fn IsHardwareBlendingDisabled() -> bool {
    false
}

/// TODO(port): from `Supervisor.hpp` (`g_Supervisor.gameSpeed`).
#[must_use]
pub const fn game_speed() -> f32 {
    1.0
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
