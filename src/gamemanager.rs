//! `GameManager.hpp` + `GameManager.cpp` (1.02h).
//!
//! Holds the score/HUD state, the rank tables, the score.dat records and the
//! chain callbacks that set up and tear down a stage. Managers that have not
//! been ported yet are called through the documented no-ops in
//! [`crate::system::shims`].

#![allow(non_snake_case)]

use std::ffi::c_char;

use crate::compat::{
    c_void, d3dx_matrix_look_at_lh, d3dx_matrix_perspective_fov_lh, d3dx_to_radian, BOOL,
    D3DXVECTOR3, FALSE, TRUE,
};
use crate::core::{
    button, func_chain, was_pressed, with_rng, ChainAddedCallback, ChainCallback,
    ChainCallbackResult, ChainDeletedCallback, ChainElem, Float2, ZunResult,
};

use crate::system::shims;
use crate::system::supervisor::{
    with_supervisor, SupervisorState, GAME_REGION_HEIGHT, GAME_REGION_POS_X, GAME_REGION_POS_Y,
    GAME_REGION_WIDTH,
};

pub const STAGE_COUNT: usize = 7;
pub const MAIN_GAME_STAGE_COUNT: i32 = 6;
pub const POWER_PER_LEVEL: i32 = 16;
pub const MAX_CONTINUE_CREDITS: i32 = 3;
pub const ALL_CLEARED: i32 = 99;
pub const CATK_COUNT: usize = 64;
pub const PSCR_NUM_STAGES: usize = 6;
pub const PSCR_NUM_DIFFICULTIES: usize = 4;
pub const SHOTTYPE_COUNT: usize = 4;

const MAX_SCORE: i32 = 999_999_999;
const DEMO_FADEOUT_FRAMES: i32 = 3600;
const DEMO_FRAMES: i32 = 3720;
const GUI_SCORE_STEP: u32 = 78910;
const MAX_LIVES: i8 = 8;
const CATK_MAGIC: u32 = crate::resultscreen::CATK_MAGIC;
const TH6K_VERSION: u8 = 16;

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Difficulty {
    Easy = 0,
    Normal = 1,
    Hard = 2,
    Lunatic = 3,
    Extra = 4,
}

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

#[must_use]
pub const fn stage_index(num: StageNumber) -> usize {
    num as usize - 1
}

impl TryFrom<i32> for StageNumber {
    type Error = ();

    fn try_from(value: i32) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::DummyStage),
            1 => Ok(Self::Stage1),
            2 => Ok(Self::Stage2),
            3 => Ok(Self::Stage3),
            4 => Ok(Self::Stage4),
            5 => Ok(Self::Stage5),
            6 => Ok(Self::Stage6),
            7 => Ok(Self::ExtraStage),
            _ => Err(()),
        }
    }
}

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerLevels {
    Level0 = 0,
    Level1 = POWER_PER_LEVEL / 2,
    Level2 = POWER_PER_LEVEL,
    Level3 = POWER_PER_LEVEL * 2,
    Level4 = POWER_PER_LEVEL * 3,
    Level5 = POWER_PER_LEVEL * 4,
    Level6 = POWER_PER_LEVEL * 5,
    Level7 = POWER_PER_LEVEL * 6,
    /// Original bug: `POWER_PER_LEVEL * 8 - 1`.
    Level8 = POWER_PER_LEVEL * 8 - 1,
    MaxPower = POWER_PER_LEVEL * 8,
    LevelUnreachable = 999,
}

const _: () = assert!((PowerLevels::MaxPower as i32) < PowerLevels::LevelUnreachable as i32);

// ---------------------------------------------------------------------------
// score.dat records (owned by ResultScreen in the original). Re-exported here
// so the game manager and the result screen share one canonical definition.
// ---------------------------------------------------------------------------

pub use crate::resultscreen::{Catk, Clrd, Pscr, Th6k};

/// `struct DifficultyInfo` (three `u32`s).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DifficultyInfo {
    pub rank: u32,
    pub min_rank: u32,
    pub max_rank: u32,
}
const _: () = assert!(std::mem::size_of::<DifficultyInfo>() == 0xc);

const DIFFICULTY_INFO: [DifficultyInfo; 5] = [
    DifficultyInfo {
        rank: 16,
        min_rank: 12,
        max_rank: 20,
    },
    DifficultyInfo {
        rank: 16,
        min_rank: 10,
        max_rank: 32,
    },
    DifficultyInfo {
        rank: 16,
        min_rank: 10,
        max_rank: 32,
    },
    DifficultyInfo {
        rank: 16,
        min_rank: 10,
        max_rank: 32,
    },
    DifficultyInfo {
        rank: 16,
        min_rank: 14,
        max_rank: 18,
    },
];
const DIFFICULTY_INFO_FOR_REPLAY: [DifficultyInfo; 5] = DIFFICULTY_INFO;

static EXTRA_LIVES_SCORES: [u32; 5] = [
    10_000_000,
    20_000_000,
    40_000_000,
    60_000_000,
    1_900_000_000,
];

static ECL_FILES: [&str; 8] = [
    "dummy",
    "data/ecldata1.ecl",
    "data/ecldata2.ecl",
    "data/ecldata3.ecl",
    "data/ecldata4.ecl",
    "data/ecldata5.ecl",
    "data/ecldata6.ecl",
    "data/ecldata7.ecl",
];
static ANM_STAGE_FILES: [[Option<&str>; 2]; 8] = [
    [Some("dummy"), Some("dummy")],
    [Some("data/stg1enm.anm"), Some("data/stg1enm2.anm")],
    [Some("data/stg2enm.anm"), Some("data/stg2enm2.anm")],
    [Some("data/stg3enm.anm"), None],
    [Some("data/stg4enm.anm"), None],
    [Some("data/stg5enm.anm"), Some("data/stg5enm2.anm")],
    [Some("data/stg6enm.anm"), Some("data/stg6enm2.anm")],
    [Some("data/stg7enm.anm"), Some("data/stg7enm2.anm")],
];

/// `struct GameManager` — original field order, 0x1a80 bytes on 32-bit hosts.
#[repr(C)]
pub struct GameManager {
    pub gui_score: u32,
    pub score: u32,
    pub next_score_increment: u32,
    pub high_score: u32,
    pub difficulty: i32,
    pub graze_in_stage: i32,
    pub graze_in_total: i32,
    pub is_in_replay: BOOL,
    pub deaths: i32,
    pub bombs_used: i32,
    pub spellcards_captured: i32,
    pub is_time_stopped: i8,
    pub alignment_padding: [u8; 3],
    pub catk: [Catk; CATK_COUNT],
    pub clrd: [Clrd; SHOTTYPE_COUNT],
    pub pscr: [[[Pscr; PSCR_NUM_DIFFICULTIES]; PSCR_NUM_STAGES]; SHOTTYPE_COUNT],
    pub current_power: u16,
    pub unreferenced: [u8; 2],
    pub point_items_collected_in_stage: u16,
    pub point_items_collected: u16,
    pub continues_used: u8,
    pub full_power_score_idx: i8,
    pub lives_remaining: i8,
    pub bombs_remaining: i8,
    pub lives_earned: i8,
    pub character: u8,
    pub shot_type: u8,
    pub is_in_game_menu: u8,
    pub is_in_retry_menu: u8,
    pub is_in_gameplay: u8,
    pub is_game_completed: u8,
    pub is_in_practice_mode: u8,
    pub demo_mode: u8,
    pub alignment_padding_2: [u8; 3],
    pub demo_frames: i32,
    pub replay_path: [c_char; 256],
    pub unused_array_field: [c_char; 256],
    pub random_seed: u16,
    pub padding: [u8; 2],
    pub game_frames: u32,
    pub current_stage: i32,
    pub menu_cursor_backup: u32,
    pub game_region_position: Float2,
    pub game_region_size: Float2,
    pub player_movement_area_top_left_pos: Float2,
    pub player_movement_area_size: Float2,
    pub camera_distance: f32,
    pub stage_camera_facing_dir: D3DXVECTOR3,
    pub gameplay_ticks: i32,
    pub rank: i32,
    pub max_rank: i32,
    pub min_rank: i32,
    pub sub_rank: i32,
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<GameManager>() == 0x1a80);

impl GameManager {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            gui_score: 0,
            score: 0,
            next_score_increment: 0,
            high_score: 0,
            difficulty: 0,
            graze_in_stage: 0,
            graze_in_total: 0,
            is_in_replay: FALSE,
            deaths: 0,
            bombs_used: 0,
            spellcards_captured: 0,
            is_time_stopped: 0,
            alignment_padding: [0; 3],
            catk: [Catk::new(); CATK_COUNT],
            clrd: [Clrd::new(); SHOTTYPE_COUNT],
            pscr: [[[Pscr::new(); PSCR_NUM_DIFFICULTIES]; PSCR_NUM_STAGES]; SHOTTYPE_COUNT],
            current_power: 0,
            unreferenced: [0; 2],
            point_items_collected_in_stage: 0,
            point_items_collected: 0,
            continues_used: 0,
            full_power_score_idx: 0,
            lives_remaining: 0,
            bombs_remaining: 0,
            lives_earned: 0,
            character: 0,
            shot_type: 0,
            is_in_game_menu: 0,
            is_in_retry_menu: 0,
            is_in_gameplay: 0,
            is_game_completed: 0,
            is_in_practice_mode: 0,
            demo_mode: 0,
            alignment_padding_2: [0; 3],
            demo_frames: 0,
            replay_path: [0; 256],
            unused_array_field: [0; 256],
            random_seed: 0,
            padding: [0; 2],
            game_frames: 0,
            current_stage: 0,
            menu_cursor_backup: 0,
            game_region_position: Float2 {
                x: GAME_REGION_POS_X,
                y: GAME_REGION_POS_Y,
            },
            game_region_size: Float2 {
                x: GAME_REGION_WIDTH,
                y: GAME_REGION_HEIGHT,
            },
            player_movement_area_top_left_pos: Float2 { x: 0.0, y: 0.0 },
            player_movement_area_size: Float2 { x: 0.0, y: 0.0 },
            camera_distance: 0.0,
            stage_camera_facing_dir: D3DXVECTOR3::new(0.0, 0.0, 0.0),
            gameplay_ticks: 0,
            rank: 0,
            max_rank: 0,
            min_rank: 0,
            sub_rank: 0,
        }
    }

    #[must_use]
    pub fn IsExtraUnlocked(&self, character: i32, shottype: i32) -> bool {
        let idx = crate::core::shottype_id(character, shottype) as usize;
        let cleared = &self.clrd[idx].stages_cleared_without_continues;
        cleared[Difficulty::Normal as usize] == ALL_CLEARED as u8
            || cleared[Difficulty::Hard as usize] == ALL_CLEARED as u8
            || cleared[Difficulty::Lunatic as usize] == ALL_CLEARED as u8
    }
    /// `CURRENT_SHOTTYPE()` — `SHOTTYPE_ID(character, shotType)`.
    #[must_use]
    pub const fn current_shottype(&self) -> i32 {
        crate::core::shottype_id(self.character as i32, self.shot_type as i32)
    }
    /// `strcpy(this->replayPath, path)` (bounded here for safety).
    pub fn set_replay_path(&mut self, path: &str) {
        for (slot, byte) in self.replay_path.iter_mut().zip(path.as_bytes()) {
            *slot = *byte as c_char;
        }
        if path.len() < self.replay_path.len() {
            self.replay_path[path.len()] = 0;
        }
    }
    #[must_use]
    pub const fn get_lives(&self) -> i32 {
        self.lives_remaining as i32
    }
    #[must_use]
    pub const fn get_bombs(&self) -> i32 {
        self.bombs_remaining as i32
    }
    pub fn AddScore(&mut self, points: i32) {
        self.score = self.score.wrapping_add(points as u32);
    }
    #[must_use]
    pub const fn RankLerpInt(&self, min_val: i32, max_val: i32) -> i32 {
        self.rank * (max_val - min_val) / 32 + min_val
    }
    #[must_use]
    pub fn RankLerpFloat(&self, min_val: f32, max_val: f32) -> f32 {
        self.rank as f32 * (max_val - min_val) / 32.0 + min_val
    }
    #[must_use]
    pub fn IsInPlayArea(&self, x: f32, y: f32, width: f32, height: f32) -> BOOL {
        is_in_bounds(
            self.game_region_size.x,
            self.game_region_size.y,
            x,
            y,
            width,
            height,
        )
    }

    pub fn AddSubRank(&mut self, amount: i32) {
        self.sub_rank += amount;
        while self.sub_rank >= 100 {
            self.rank += 1;
            self.sub_rank -= 100;
        }
        if self.rank > self.max_rank {
            self.rank = self.max_rank;
        }
    }

    pub fn SubSubRank(&mut self, amount: i32) {
        self.sub_rank -= amount;
        while self.sub_rank < 0 {
            self.rank -= 1;
            self.sub_rank += 100;
        }
        if self.rank < self.min_rank {
            self.rank = self.min_rank;
        }
    }

    fn reset_rank(&mut self, difficulty: i32) {
        let info = DIFFICULTY_INFO[difficulty as usize];
        self.rank = info.rank as i32;
        self.min_rank = info.min_rank as i32;
        self.max_rank = info.max_rank as i32;
    }
}

/// Gensokyo-era method and helper names kept for existing call sites.
#[allow(non_snake_case)]
impl GameManager {
    #[must_use]
    pub fn has_extra_unlocked(&self, character: i32, shottype: i32) -> bool {
        self.IsExtraUnlocked(character, shottype)
    }

    pub fn add_score(&mut self, points: i32) {
        self.AddScore(points);
    }

    pub fn increase_subrank(&mut self, amount: i32) {
        self.AddSubRank(amount);
    }

    pub fn decrease_subrank(&mut self, amount: i32) {
        self.SubSubRank(amount);
    }

    pub fn IncreaseSubrank(&mut self, amount: i32) {
        self.AddSubRank(amount);
    }

    pub fn DecreaseSubrank(&mut self, amount: i32) {
        self.SubSubRank(amount);
    }

    #[must_use]
    pub const fn GetLives(&self) -> i32 {
        self.lives_remaining as i32
    }

    #[must_use]
    pub fn IsInBounds(&self, x: f32, y: f32, width: f32, height: f32) -> BOOL {
        self.IsInPlayArea(x, y, width, height)
    }

    #[must_use]
    pub fn is_in_bounds(&self, x: f32, y: f32, width: f32, height: f32) -> BOOL {
        self.IsInPlayArea(x, y, width, height)
    }

    #[must_use]
    pub const fn rank_lerp_int(&self, min_val: i32, max_val: i32) -> i32 {
        self.RankLerpInt(min_val, max_val)
    }

    #[must_use]
    pub fn rank_lerp_float(&self, min_val: f32, max_val: f32) -> f32 {
        self.RankLerpFloat(min_val, max_val)
    }
}

impl Default for GameManager {
    fn default() -> Self {
        Self::new()
    }
}

/// Pure form of `GameManager::IsInBounds`.
#[must_use]
pub fn is_in_bounds(region_w: f32, region_h: f32, x: f32, y: f32, width: f32, height: f32) -> BOOL {
    if width / 2.0 + x < 0.0 {
        return FALSE;
    }
    if x - width / 2.0 > region_w {
        return FALSE;
    }
    if height / 2.0 + y < 0.0 {
        return FALSE;
    }
    if y - height / 2.0 > region_h {
        return FALSE;
    }
    TRUE
}

/// Pure form of the GUI score interpolation step in `GameManager_OnUpdate`.
#[must_use]
pub fn gui_score_increment(delta: u32) -> u32 {
    let increment = (delta >> 5).clamp(10, GUI_SCORE_STEP);
    increment - increment % 10
}

thread_local! {
    static G_GAME_MANAGER: std::cell::RefCell<GameManager> =
        const { std::cell::RefCell::new(GameManager::new()) };
}

/// Applies `f` to the global `g_GameManager`.
pub fn with_game_manager<R>(f: impl FnOnce(&mut GameManager) -> R) -> R {
    G_GAME_MANAGER.with(|cell| f(&mut cell.borrow_mut()))
}

/// Cirno `GameManager` chain callbacks and static registration methods.
#[allow(non_snake_case)]
impl GameManager {
    pub extern "C" fn OnUpdate(arg: *mut c_void) -> ChainCallbackResult {
        game_manager_on_update(arg)
    }

    pub extern "C" fn OnDraw(arg: *mut c_void) -> ChainCallbackResult {
        game_manager_on_draw(arg)
    }

    pub extern "C" fn AddedCallback(arg: *mut c_void) -> ZunResult {
        game_manager_added_callback(arg)
    }

    pub extern "C" fn DeletedCallback(arg: *mut c_void) -> ZunResult {
        game_manager_deleted_callback(arg)
    }

    pub fn RegisterChain() -> ZunResult {
        register_chain()
    }

    pub fn RemoveChain() {
        cut_chain();
    }
}

// ---------------------------------------------------------------------------
// Chain callbacks.
// ---------------------------------------------------------------------------

/// `GameManager_OnUpdate`.
pub extern "C" fn game_manager_on_update(arg: *mut c_void) -> ChainCallbackResult {
    if arg.is_null() {
        return ChainCallbackResult::Continue;
    }
    let (fade_demo, set_main_menu, force_redraw, region_pos, region_size, is_paused) =
        with_game_manager(|mgr| {
            let mut fade_demo = false;
            let mut set_main_menu = false;
            let mut force_redraw = false;

            if mgr.demo_mode != 0 {
                if was_pressed(button::TH_BUTTON_ANY) {
                    set_main_menu = true;
                }
                mgr.demo_frames = mgr.demo_frames.wrapping_add(1);
                if mgr.demo_frames == DEMO_FADEOUT_FRAMES {
                    fade_demo = true;
                }
                if mgr.demo_frames >= DEMO_FRAMES {
                    set_main_menu = true;
                }
            }
            if mgr.is_in_retry_menu == 0
                && mgr.is_in_game_menu == 0
                && mgr.demo_mode == 0
                && was_pressed(button::TH_BUTTON_MENU)
            {
                mgr.is_in_game_menu = 1;
                mgr.game_region_position.x = GAME_REGION_POS_X;
                mgr.game_region_position.y = GAME_REGION_POS_Y;
                mgr.game_region_size.x = GAME_REGION_WIDTH;
                mgr.game_region_size.y = GAME_REGION_HEIGHT;
                if crate::core::built_since(crate::core::BUILD_ORDER_102G) {
                    force_redraw = true;
                }
            }

            mgr.is_in_gameplay = (mgr.is_in_retry_menu == 0 && mgr.is_in_game_menu == 0) as u8;
            let is_paused =
                mgr.is_in_game_menu == 1 || mgr.is_in_game_menu == 2 || mgr.is_in_retry_menu != 0;
            (
                fade_demo,
                set_main_menu,
                force_redraw,
                mgr.game_region_position,
                mgr.game_region_size,
                is_paused,
            )
        });

    if fade_demo {
        shims::screen_effect_fade_out(120, crate::core::COLOR_BLACK);
    }
    with_supervisor(|s| {
        if set_main_menu {
            s.cur_state = SupervisorState::MainMenu as i32;
        }
        if force_redraw {
            s.force_redraw_frames = 3;
        }
        s.viewport.x = region_pos.x as u32;
        s.viewport.y = region_pos.y as u32;
        s.viewport.width = region_size.x as u32;
        s.viewport.height = region_size.y as u32;
        s.viewport.minZ = 0.5;
        s.viewport.maxZ = 1.0;
    });

    SetupCamera(0.0);
    let fog_color = shims::stage(|stage| stage.sky_fog_color);
    with_supervisor(|s| {
        let vp = s.viewport;
        if let Some(dev) = s.d3d_device.as_deref_mut() {
            dev.set_viewport(&vp);
            dev.clear(
                0,
                std::ptr::null(),
                shims::D3DCLEAR_ZBUFFER,
                fog_color,
                1.0,
                0,
            );
        }
    });

    if is_paused {
        return ChainCallbackResult::Break;
    }

    let (play_extend, redraw_lives) = with_game_manager(|mgr| {
        let mut play_extend = false;
        let mut redraw_lives = false;
        if mgr.score >= (MAX_SCORE + 1) as u32 {
            mgr.score = (MAX_SCORE - 9) as u32;
        }
        if mgr.gui_score != mgr.score {
            if mgr.score < mgr.gui_score {
                mgr.score = mgr.gui_score;
            }
            let delta = mgr.score - mgr.gui_score;
            let increment = gui_score_increment(delta);
            if mgr.next_score_increment < increment {
                mgr.next_score_increment = increment;
            }
            if mgr.gui_score.wrapping_add(mgr.next_score_increment) > mgr.score {
                mgr.next_score_increment = mgr.score - mgr.gui_score;
            }
            mgr.gui_score = mgr.gui_score.wrapping_add(mgr.next_score_increment);
            if mgr.gui_score >= mgr.score {
                mgr.next_score_increment = 0;
                mgr.gui_score = mgr.score;
            }
            if mgr.lives_earned >= 0 {
                let idx = mgr.lives_earned as usize;
                if idx < EXTRA_LIVES_SCORES.len() && EXTRA_LIVES_SCORES[idx] <= mgr.gui_score {
                    if mgr.lives_remaining < MAX_LIVES {
                        mgr.lives_remaining += 1;
                        play_extend = true;
                    }
                    redraw_lives = true;
                    mgr.lives_earned += 1;
                    mgr.increase_subrank(200);
                }
            }
            if mgr.high_score < mgr.gui_score {
                mgr.high_score = mgr.gui_score;
            }
        }
        mgr.game_frames = mgr.game_frames.wrapping_add(1);
        (play_extend, redraw_lives)
    });
    if play_extend {
        shims::sound_player(|player| player.play_sound_id(crate::game::shims::SOUND_EXTEND));
    }
    if redraw_lives {
        crate::gui::with_gui(|g| g.redraw_frames.set_life_icons(2));
    }
    ChainCallbackResult::Continue
}

/// `GameManager_OnDraw`.
pub extern "C" fn game_manager_on_draw(arg: *mut c_void) -> ChainCallbackResult {
    if arg.is_null() {
        return ChainCallbackResult::Continue;
    }
    with_game_manager(|mgr| {
        if mgr.is_in_game_menu != 0 {
            mgr.is_in_game_menu = 2;
        }
    });
    ChainCallbackResult::Continue
}

/// `SetupCamera(f32)`.
pub fn SetupCamera(extra_render_distance: f32) {
    let facing = with_game_manager(|mgr| mgr.stage_camera_facing_dir);
    let camera_distance = with_supervisor(|s| {
        let half_width = s.viewport.width as f32 / 2.0;
        let half_height = s.viewport.height as f32 / 2.0;
        let aspect_ratio = s.viewport.width as f32 / s.viewport.height as f32;
        let fov = d3dx_to_radian(30.0);
        let camera_distance = half_height / (fov / 2.0).tan();
        s.view_matrix = d3dx_matrix_look_at_lh(
            &D3DXVECTOR3::new(half_width, -half_height, -camera_distance * facing.z),
            &D3DXVECTOR3::new(half_width + facing.x, -half_height + facing.y, 0.0),
            &D3DXVECTOR3::new(0.0, 1.0, 0.0),
        );
        s.projection_matrix = d3dx_matrix_perspective_fov_lh(
            fov,
            aspect_ratio,
            100.0,
            10000.0 + extra_render_distance,
        );
        let view = s.view_matrix;
        let proj = s.projection_matrix;
        if let Some(dev) = s.d3d_device.as_deref_mut() {
            dev.set_transform(shims::D3DTS_VIEW, &view);
            dev.set_transform(shims::D3DTS_PROJECTION, &proj);
        }
        camera_distance.abs()
    });
    with_game_manager(|mgr| mgr.camera_distance = camera_distance);
}

/// `SetupCameraStageBackground(f32)`.
pub fn SetupCameraStageBackground(extra_render_distance: f32) {
    let camera_distance = with_supervisor(|s| {
        let half_width = s.viewport.width as f32 / 2.0;
        let half_height = s.viewport.height as f32 / 2.0;
        let aspect_ratio = s.viewport.width as f32 / s.viewport.height as f32;
        let fov = d3dx_to_radian(30.0);
        let camera_distance = half_height / (fov / 2.0).tan();
        s.view_matrix = d3dx_matrix_look_at_lh(
            &D3DXVECTOR3::new(half_width, -half_height, -camera_distance),
            &D3DXVECTOR3::new(half_width, -half_height, 0.0),
            &D3DXVECTOR3::new(0.0, 1.0, 0.0),
        );
        s.projection_matrix = d3dx_matrix_perspective_fov_lh(
            fov,
            aspect_ratio,
            100.0,
            10000.0 + extra_render_distance,
        );
        let view = s.view_matrix;
        let proj = s.projection_matrix;
        if let Some(dev) = s.d3d_device.as_deref_mut() {
            dev.set_transform(shims::D3DTS_VIEW, &view);
            dev.set_transform(shims::D3DTS_PROJECTION, &proj);
        }
        camera_distance.abs()
    });
    with_game_manager(|mgr| mgr.camera_distance = camera_distance);
}

fn log(message: &str) {
    crate::core::GAME_ERROR_CONTEXT.with(|ctx| ctx.borrow_mut().log(message));
}

/// `GameManager_AddedCallback`.
pub extern "C" fn game_manager_added_callback(_arg: *mut c_void) -> ZunResult {
    let mut failed_to_load_replay = false;
    let cur_state = with_supervisor(|s| {
        if let Some(dev) = s.d3d_device.as_deref_mut() {
            dev.resource_manager_discard_bytes(0);
        }
        s.cur_state
    });

    let (default_bombs, default_lives, is_in_replay, replay_path, current_stage, demo_mode) =
        with_game_manager(|mgr| {
            let mut default_counts = None;
            if cur_state != SupervisorState::NextStage as i32 {
                default_counts = Some((mgr.bombs_remaining as u8, mgr.lives_remaining as u8));
                mgr.game_region_position.x = GAME_REGION_POS_X;
                mgr.game_region_position.y = GAME_REGION_POS_Y;
                mgr.game_region_size.x = GAME_REGION_WIDTH;
                mgr.game_region_size.y = GAME_REGION_HEIGHT;
                mgr.player_movement_area_top_left_pos.x = 8.0;
                mgr.player_movement_area_top_left_pos.y = 16.0;
                mgr.player_movement_area_size.x = GAME_REGION_WIDTH - 16.0;
                mgr.player_movement_area_size.y = GAME_REGION_HEIGHT - 32.0;
                mgr.gameplay_ticks = 0;
                mgr.gui_score = 0;
                mgr.score = 0;
                mgr.next_score_increment = 0;
                mgr.high_score = 100_000;
                mgr.current_power = 0;
                mgr.continues_used = 0;
                if mgr.current_stage >= stage_index(StageNumber::ExtraStage) as i32 {
                    mgr.difficulty = Difficulty::Extra as i32;
                }
                mgr.lives_earned = if mgr.difficulty < Difficulty::Extra as i32 {
                    0
                } else {
                    (EXTRA_LIVES_SCORES.len() - 1) as i8
                };
                mgr.full_power_score_idx = 0;
                mgr.rank = 8;
                mgr.graze_in_total = 0;
                mgr.point_items_collected = 0;

                for (i, entry) in mgr.catk.iter_mut().enumerate() {
                    with_rng(|rng| {
                        entry.randomize_words(|| rng.get_random_u16());
                    });
                    entry.base.magic = CATK_MAGIC;
                    entry.base.unk_len = std::mem::size_of::<Catk>() as u16;
                    entry.base.length = std::mem::size_of::<Catk>() as u16;
                    entry.base.version = TH6K_VERSION;
                    entry.idx = i as u16;
                    entry.attempts = 0;
                    entry.captures = 0;
                }

                let scoredat = crate::resultscreen::open_score("score.dat");
                let shottype = mgr.current_shottype();
                let difficulty = mgr.difficulty as usize;
                mgr.high_score = crate::resultscreen::get_high_score(
                    &scoredat,
                    None,
                    shottype as u32,
                    mgr.difficulty as u32,
                );
                crate::resultscreen::parse_catk(&scoredat, &mut mgr.catk);
                crate::resultscreen::parse_clrd(&scoredat, &mut mgr.clrd);
                crate::resultscreen::parse_pscr(&scoredat, &mut mgr.pscr);
                if mgr.is_in_practice_mode != 0 {
                    let stage = mgr.current_stage as usize;
                    if let Some(score) = mgr
                        .pscr
                        .get(shottype as usize)
                        .and_then(|stages| stages.get(stage))
                        .and_then(|diffs| diffs.get(difficulty))
                    {
                        mgr.high_score = score.score as u32;
                    }
                }
                crate::resultscreen::release_score_dat(Some(scoredat));
                mgr.reset_rank(difficulty.min(4) as i32);
                mgr.deaths = 0;
                mgr.bombs_used = 0;
                mgr.spellcards_captured = 0;
            } else {
                mgr.gui_score = mgr.score;
                mgr.next_score_increment = 0;
            }

            mgr.sub_rank = 0;
            mgr.point_items_collected_in_stage = 0;
            mgr.graze_in_stage = 0;
            mgr.is_in_game_menu = 0;
            mgr.current_stage = mgr.current_stage.wrapping_add(1);
            if mgr.is_in_replay == FALSE {
                let shottype =
                    crate::core::shottype_id(mgr.character as i32, mgr.shot_type as i32) as usize;
                let difficulty = mgr.difficulty as usize;
                if mgr.continues_used == 0
                    && mgr.clrd[shottype].stages_cleared_without_continues[difficulty]
                        < (mgr.current_stage - 1) as u8
                {
                    mgr.clrd[shottype].stages_cleared_without_continues[difficulty] =
                        (mgr.current_stage - 1) as u8;
                }
                if mgr.clrd[shottype].stages_cleared[difficulty] < (mgr.current_stage - 1) as u8 {
                    mgr.clrd[shottype].stages_cleared[difficulty] = (mgr.current_stage - 1) as u8;
                }
            }
            if mgr.is_in_practice_mode != 0 {
                match StageNumber::try_from(mgr.current_stage) {
                    Ok(StageNumber::Stage1) => {}
                    Ok(StageNumber::Stage2) => mgr.current_power = PowerLevels::MaxPower as u16 / 2,
                    _ => mgr.current_power = PowerLevels::MaxPower as u16,
                }
            }
            let (bombs, lives) = default_counts.unzip();
            (
                bombs,
                lives,
                mgr.is_in_replay,
                shims_c_string(mgr.replay_path),
                mgr.current_stage,
                mgr.demo_mode,
            )
        });

    with_supervisor(|s| {
        if let (Some(bombs), Some(lives)) = (default_bombs, default_lives) {
            s.default_config.bomb_count = bombs;
            s.default_config.life_count = lives;
        }
        let _ = s.load_pbg3(crate::system::supervisor::CM_PBG3_INDEX, shims::CM_DAT_FILE);
        let _ = s.load_pbg3(crate::system::supervisor::ST_PBG3_INDEX, shims::ST_DAT_FILE);
    });

    if is_in_replay == TRUE {
        if shims::replay_register_chain(1, &replay_path).is_error() {
            failed_to_load_replay = true;
        }
        with_game_manager(|mgr| {
            while {
                let idx = mgr.lives_earned as usize;
                idx < EXTRA_LIVES_SCORES.len() && EXTRA_LIVES_SCORES[idx] <= mgr.gui_score
            } {
                mgr.lives_earned += 1;
            }
            let info = DIFFICULTY_INFO_FOR_REPLAY
                .get(mgr.difficulty as usize)
                .copied()
                .unwrap_or(DIFFICULTY_INFO[0]);
            mgr.min_rank = info.min_rank as i32;
            mgr.max_rank = info.max_rank as i32;
        });
    }
    let seed = with_rng(|rng| {
        rng.reset_generation_count();
        rng.get_seed()
    });
    with_game_manager(|mgr| mgr.random_seed = seed);

    if shims::stage_register_chain(current_stage).is_error() {
        log(shims::ERR_GAMEMANAGER_FAILED_TO_INITIALIZE_STAGE);
        return ZunResult::ZunError;
    }
    if shims::player_register_chain(0).is_error() {
        log(shims::ERR_GAMEMANAGER_FAILED_TO_INITIALIZE_PLAYER);
        return ZunResult::ZunError;
    }
    if shims::bullet_manager_register_chain("data/etama.anm").is_error() {
        log(shims::ERR_GAMEMANAGER_FAILED_TO_INITIALIZE_BULLETMANAGER);
        return ZunResult::ZunError;
    }
    let stage = current_stage as usize;
    let [anm1, anm2] = ANM_STAGE_FILES.get(stage).copied().unwrap_or([None, None]);
    if shims::enemy_manager_register_chain(anm1, anm2).is_error() {
        log(shims::ERR_GAMEMANAGER_FAILED_TO_INITIALIZE_ENEMYMANAGER);
        return ZunResult::ZunError;
    }
    let ecl = ECL_FILES.get(stage).copied().unwrap_or("dummy");
    if shims::ecl_manager(|manager| manager.Load(ecl)).is_error() {
        log(shims::ERR_GAMEMANAGER_FAILED_TO_INITIALIZE_ECLMANAGER);
        return ZunResult::ZunError;
    }
    if shims::effect_manager_register_chain().is_error() {
        log(shims::ERR_GAMEMANAGER_FAILED_TO_INITIALIZE_EFFECTMANAGER);
        return ZunResult::ZunError;
    }
    if shims::gui_register_chain().is_error() {
        log(shims::ERR_GAMEMANAGER_FAILED_TO_INITIALIZE_GUI);
        return ZunResult::ZunError;
    }
    if is_in_replay == FALSE {
        let _ = shims::replay_register_chain(0, "replay/th6_00.rpy");
    }
    if demo_mode == 0 {
        let song1 = shims::stage_song_path(1);
        let song0 = shims::stage_song_path(0);
        let _ = crate::system::supervisor::read_midi_file(1, &song1);
        let _ = crate::system::supervisor::play_audio(&song0);
    }
    with_game_manager(|mgr| {
        mgr.is_in_retry_menu = 0;
        mgr.is_in_gameplay = 1;
        mgr.is_time_stopped = 0;
        mgr.score = 0;
        mgr.is_game_completed = 0;
    });
    with_supervisor(|s| {
        if s.cur_state != SupervisorState::NextStage as i32 {
            s.effective_total_frame_time = 0.0;
            s.target_total_frame_time = 0.0;
        }
    });
    crate::ascii::with_ascii_manager(|am| am.initialize_vms());
    if crate::core::built_since(crate::core::BUILD_ORDER_102G) {
        with_supervisor(|s| {
            if failed_to_load_replay {
                s.cur_state = SupervisorState::MainMenu as i32;
            }
            s.force_redraw_frames = 3;
        });
    }
    ZunResult::ZunSuccess
}

fn shims_c_string(buffer: [c_char; 256]) -> String {
    let len = buffer
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(buffer.len());
    let bytes: Vec<u8> = buffer[..len].iter().map(|&byte| byte as u8).collect();
    // `set_replay_path` stores UTF-8 path bytes; decode them back directly
    // instead of Latin-1 re-encoding every byte (which corrupted non-ASCII
    // user replay names).
    String::from_utf8_lossy(&bytes).into_owned()
}

/// `GameManager_DeletedCallback`.
pub extern "C" fn game_manager_deleted_callback(_arg: *mut c_void) -> ZunResult {
    with_supervisor(|s| {
        if let Some(dev) = s.d3d_device.as_deref_mut() {
            dev.resource_manager_discard_bytes(0);
        }
    });
    let demo_mode = with_game_manager(|mgr| mgr.demo_mode);
    if demo_mode == 0 {
        let _ = crate::system::supervisor::stop_audio();
    }
    shims::stage_cut_chain();
    shims::bullet_manager_cut_chain();
    shims::player_cut_chain();
    shims::enemy_manager_cut_chain();
    shims::ecl_manager(|manager| manager.Unload());
    shims::effect_manager_cut_chain();
    shims::gui_cut_chain();
    crate::replay::stop_recording_replay();
    with_game_manager(|mgr| mgr.is_in_gameplay = 0);
    crate::ascii::with_ascii_manager(|am| am.initialize_vms());
    ZunResult::ZunSuccess
}

thread_local! {
    static GM_CALC_HANDLE: std::cell::Cell<*mut ChainElem> =
        const { std::cell::Cell::new(std::ptr::null_mut()) };
    static GM_DRAW_HANDLE: std::cell::Cell<*mut ChainElem> =
        const { std::cell::Cell::new(std::ptr::null_mut()) };
}

/// `GameManager_RegisterChain`.
pub fn register_chain() -> ZunResult {
    with_game_manager(|mgr| mgr.game_frames = 0);
    let sentinel = std::ptr::dangling_mut::<c_void>();

    let chain_mgr = func_chain();
    let calc = chain_mgr.create_elem_with(
        GameManager::OnUpdate as ChainCallback,
        sentinel,
        Some(GameManager::AddedCallback as ChainAddedCallback),
        Some(GameManager::DeletedCallback as ChainDeletedCallback),
    );
    GM_CALC_HANDLE.with(|c| c.set(calc));
    if chain_mgr
        .add_to_calc_chain(calc, crate::core::TH_CHAIN_PRIO_CALC_GAMEMANAGER)
        .is_error()
    {
        return ZunResult::ZunError;
    }
    let draw = chain_mgr.create_elem_with(
        GameManager::OnDraw as ChainCallback,
        sentinel,
        None,
        None,
    );
    GM_DRAW_HANDLE.with(|c| c.set(draw));
    let _ = chain_mgr.add_to_draw_chain(draw, crate::core::TH_CHAIN_PRIO_DRAW_GAMEMANAGER);
    ZunResult::ZunSuccess
}

/// `GameManager_CutChain`.
pub fn cut_chain() {
    let chain_mgr = func_chain();
    chain_mgr.cut(GM_CALC_HANDLE.with(|c| c.replace(std::ptr::null_mut())));
    chain_mgr.cut(GM_DRAW_HANDLE.with(|c| c.replace(std::ptr::null_mut())));
}

/// Gensokyo-era helper names kept as compatibility aliases.
pub fn setup_camera(extra_render_distance: f32) {
    SetupCamera(extra_render_distance);
}

pub fn setup_camera_stage_background(extra_render_distance: f32) {
    SetupCameraStageBackground(extra_render_distance);
}

#[cfg(test)]
mod tests {
    use std::mem::offset_of;

    use super::*;

    #[test]
    fn enum_values() {
        assert_eq!(Difficulty::Easy as i32, 0);
        assert_eq!(Difficulty::Extra as i32, 4);
        assert_eq!(StageNumber::DummyStage as i32, 0);
        assert_eq!(StageNumber::ExtraStage as i32, 7);
        assert_eq!(stage_index(StageNumber::Stage1), 0);
        assert_eq!(stage_index(StageNumber::Stage6), 5);
        assert_eq!(PowerLevels::Level1 as i32, 8);
        assert_eq!(PowerLevels::Level7 as i32, 96);
        assert_eq!(PowerLevels::Level8 as i32, 127);
        assert_eq!(PowerLevels::MaxPower as i32, 128);
    }

    #[test]
    fn constants_match_the_headers() {
        assert_eq!(STAGE_COUNT, 7);
        assert_eq!(MAIN_GAME_STAGE_COUNT, 6);
        assert_eq!(POWER_PER_LEVEL, 16);
        assert_eq!(MAX_CONTINUE_CREDITS, 3);
        assert_eq!(ALL_CLEARED, 99);
        assert_eq!(TH6K_VERSION, 16);
        assert_eq!(CATK_MAGIC, 0x4b54_4143);
        assert_eq!(ANM_STAGE_FILES[0], [Some("dummy"), Some("dummy")]);
    }

    #[test]
    fn bounds_and_score_helpers() {
        assert_eq!(is_in_bounds(384.0, 448.0, 100.0, 100.0, 10.0, 10.0), TRUE);
        assert_eq!(is_in_bounds(384.0, 448.0, 0.0, 0.0, 10.0, 10.0), TRUE);
        assert_eq!(is_in_bounds(384.0, 448.0, 400.0, 100.0, 10.0, 10.0), FALSE);
        assert_eq!(is_in_bounds(384.0, 448.0, 100.0, 500.0, 10.0, 10.0), FALSE);
        assert_eq!(gui_score_increment(0), 10);
        assert_eq!(gui_score_increment(1000), 30);
        assert_eq!(gui_score_increment(100_000), 3120);
        assert_eq!(gui_score_increment(3_000_000), 78910);
    }

    #[test]
    fn rank_helpers() {
        let mut mgr = GameManager::new();
        mgr.rank = 16;
        mgr.max_rank = 20;
        mgr.min_rank = 10;
        assert_eq!(mgr.rank_lerp_int(0, 32), 16);
        assert!((mgr.rank_lerp_float(0.0, 32.0) - 16.0).abs() < 1e-6);
        mgr.increase_subrank(180);
        assert_eq!(mgr.sub_rank, 80);
        assert_eq!(mgr.rank, 17);
        mgr.increase_subrank(200);
        assert_eq!(mgr.rank, 19);
        assert_eq!(mgr.sub_rank, 80);
        mgr.decrease_subrank(250);
        assert_eq!(mgr.rank, 17);
        assert_eq!(mgr.sub_rank, 30);
        mgr.decrease_subrank(1000);
        assert_eq!(mgr.rank, 10);
    }

    #[test]
    fn game_manager_field_order() {
        let mgr = GameManager::new();
        assert_eq!(mgr.game_region_position.x, GAME_REGION_POS_X);
        assert_eq!(mgr.game_region_size.y, GAME_REGION_HEIGHT);
        assert!(offset_of!(GameManager, gui_score) < offset_of!(GameManager, score));
        assert!(offset_of!(GameManager, score) < offset_of!(GameManager, high_score));
        assert!(offset_of!(GameManager, catk) < offset_of!(GameManager, clrd));
        assert!(offset_of!(GameManager, clrd) < offset_of!(GameManager, pscr));
        assert!(
            offset_of!(GameManager, current_stage) < offset_of!(GameManager, game_region_position)
        );
        assert!(offset_of!(GameManager, rank) < offset_of!(GameManager, sub_rank));
    }

    #[test]
    fn record_sizes() {
        assert_eq!(std::mem::size_of::<Catk>(), 0x40);
        assert_eq!(std::mem::size_of::<Clrd>(), 0x18);
        assert_eq!(std::mem::size_of::<Pscr>(), 0x14);
        assert_eq!(std::mem::size_of::<DifficultyInfo>(), 0xc);
    }

    #[cfg(target_pointer_width = "32")]
    #[test]
    fn original_size() {
        assert_eq!(std::mem::size_of::<GameManager>(), 0x1a80);
    }
}
