//! `GameManager.hpp` + `GameManager.cpp` (1.02h).
//!
//! Holds the score/HUD state, the rank tables, the score.dat records and the
//! chain callbacks that set up and tear down a stage. Managers that have not
//! been ported yet are called through the documented no-ops in
//! [`super::shims`].

use std::ffi::c_char;

use crate::compat::{
    c_void, d3dx_matrix_look_at_lh, d3dx_matrix_perspective_fov_lh, d3dx_to_radian, BOOL,
    D3DXVECTOR3, FALSE, TRUE,
};
use crate::core::{
    button, func_chain, was_pressed, with_rng, ChainAddedCallback, ChainCallback,
    ChainCallbackResult, ChainDeletedCallback, ChainElem, Float2, ZunResult,
};

use super::shims::{self, Global};
use super::supervisor::{
    supervisor, SupervisorState, GAME_REGION_HEIGHT, GAME_REGION_POS_X, GAME_REGION_POS_Y,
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
const CATK_MAGIC: u32 = 0x4341_544b; // mmioFOURCC('K','T','A','C') == 'KTAC'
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
// score.dat records (owned by ResultScreen in the original).
// TODO(port): use the real `Catk`, `Clrd`, `Pscr` and `OpenScore` helpers when
// `src/screens` is reachable from `src/lib.rs`.
// ---------------------------------------------------------------------------

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Th6k {
    pub magic: u32,
    pub length: u16,
    pub unk_len: u16,
    pub version: u8,
    pub flag_9: u8,
    pub alignment_padding: [u8; 2],
}
const _: () = assert!(std::mem::size_of::<Th6k>() == 0xc);

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Catk {
    pub base: Th6k,
    pub capture_score: i32,
    pub idx: u16,
    pub name_csum: u8,
    pub recent_shot_types: [u8; 5],
    pub name: [c_char; 34],
    pub unreferenced: [u8; 2],
    pub attempts: u16,
    pub captures: u16,
}
const _: () = assert!(std::mem::size_of::<Catk>() == 0x40);

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Clrd {
    pub base: Th6k,
    pub stages_cleared_without_continues: [u8; 5],
    pub stages_cleared: [u8; 5],
    pub shottype_id: u8,
    pub alignment_padding: [u8; 1],
}
const _: () = assert!(std::mem::size_of::<Clrd>() == 0x18);

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Pscr {
    pub base: Th6k,
    pub score: i32,
    pub shottype_id: u8,
    pub difficulty: u8,
    pub stage: u8,
    pub alignment_padding: [u8; 1],
}
const _: () = assert!(std::mem::size_of::<Pscr>() == 0x14);

impl Th6k {
    const fn zeroed() -> Self {
        Self {
            magic: 0,
            length: 0,
            unk_len: 0,
            version: 0,
            flag_9: 0,
            alignment_padding: [0; 2],
        }
    }
}
impl Catk {
    const fn zeroed() -> Self {
        Self {
            base: Th6k::zeroed(),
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
impl Clrd {
    const fn zeroed() -> Self {
        Self {
            base: Th6k::zeroed(),
            stages_cleared_without_continues: [0; 5],
            stages_cleared: [0; 5],
            shottype_id: 0,
            alignment_padding: [0; 1],
        }
    }
}
impl Pscr {
    const fn zeroed() -> Self {
        Self {
            base: Th6k::zeroed(),
            score: 0,
            shottype_id: 0,
            difficulty: 0,
            stage: 0,
            alignment_padding: [0; 1],
        }
    }
}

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
static ANM_STAGE_FILES: [[&str; 2]; 8] = [
    ["dummy", "dummy"],
    ["data/stg1enm.anm", "data/stg1enm2.anm"],
    ["data/stg2enm.anm", "data/stg2enm2.anm"],
    ["data/stg3enm.anm", "dummy"],
    ["data/stg4enm.anm", "dummy"],
    ["data/stg5enm.anm", "data/stg5enm2.anm"],
    ["data/stg6enm.anm", "data/stg6enm2.anm"],
    ["data/stg7enm.anm", "data/stg7enm2.anm"],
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
            catk: [Catk::zeroed(); CATK_COUNT],
            clrd: [Clrd::zeroed(); SHOTTYPE_COUNT],
            pscr: [[[Pscr::zeroed(); PSCR_NUM_DIFFICULTIES]; PSCR_NUM_STAGES]; SHOTTYPE_COUNT],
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
    pub fn has_extra_unlocked(&self, character: i32, shottype: i32) -> BOOL {
        let idx = crate::core::shottype_id(character, shottype) as usize;
        let cleared = &self.clrd[idx].stages_cleared_without_continues;
        (cleared[Difficulty::Normal as usize] == ALL_CLEARED as u8
            || cleared[Difficulty::Hard as usize] == ALL_CLEARED as u8
            || cleared[Difficulty::Lunatic as usize] == ALL_CLEARED as u8) as BOOL
    }
    #[must_use]
    pub const fn get_lives(&self) -> i32 {
        self.lives_remaining as i32
    }
    #[must_use]
    pub const fn get_bombs(&self) -> i32 {
        self.bombs_remaining as i32
    }
    pub fn add_score(&mut self, points: i32) {
        self.score = self.score.wrapping_add(points as u32);
    }
    #[must_use]
    pub const fn rank_lerp_int(&self, min_val: i32, max_val: i32) -> i32 {
        self.rank * (max_val - min_val) / 32 + min_val
    }
    #[must_use]
    pub fn rank_lerp_float(&self, min_val: f32, max_val: f32) -> f32 {
        self.rank as f32 * (max_val - min_val) / 32.0 + min_val
    }
    #[must_use]
    pub fn is_in_bounds(&self, x: f32, y: f32, width: f32, height: f32) -> BOOL {
        is_in_bounds(
            self.game_region_size.x,
            self.game_region_size.y,
            x,
            y,
            width,
            height,
        )
    }

    pub fn increase_subrank(&mut self, amount: i32) {
        self.sub_rank += amount;
        while self.sub_rank >= 100 {
            self.rank += 1;
            self.sub_rank -= 100;
        }
        if self.rank > self.max_rank {
            self.rank = self.max_rank;
        }
    }

    pub fn decrease_subrank(&mut self, amount: i32) {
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
    let mut increment = delta >> 5;
    if increment >= GUI_SCORE_STEP {
        increment = GUI_SCORE_STEP;
    } else if increment < 10 {
        increment = 10;
    }
    increment - increment % 10
}

static G_GAME_MANAGER: Global<GameManager> = Global::new(GameManager::new());
static G_GAME_MGR_CALC_CHAIN_ELEM: Global<ChainElem> = Global::new(shims::empty_chain_elem());
static G_GAME_MANAGER_ON_DRAW_CHAIN: Global<ChainElem> = Global::new(shims::empty_chain_elem());

#[must_use]
pub fn game_manager() -> &'static mut GameManager {
    G_GAME_MANAGER.get()
}
#[must_use]
pub fn game_manager_ptr() -> *mut GameManager {
    game_manager() as *mut GameManager
}
#[must_use]
pub fn game_mgr_calc_chain_elem() -> &'static mut ChainElem {
    G_GAME_MGR_CALC_CHAIN_ELEM.get()
}
#[must_use]
pub fn game_manager_on_draw_chain() -> &'static mut ChainElem {
    G_GAME_MANAGER_ON_DRAW_CHAIN.get()
}

// ---------------------------------------------------------------------------
// Chain callbacks.
// ---------------------------------------------------------------------------

/// `GameManager_OnUpdate`.
pub extern "C" fn game_manager_on_update(arg: *mut c_void) -> ChainCallbackResult {
    if arg.is_null() {
        return ChainCallbackResult::Continue;
    }
    // SAFETY: the chain element's `arg` is `&g_GameManager`.
    let mgr = unsafe { &mut *(arg as *mut GameManager) };
    let s = supervisor();

    if mgr.demo_mode != 0 {
        if was_pressed(button::TH_BUTTON_ANY) {
            s.cur_state = SupervisorState::MainMenu as i32;
        }
        mgr.demo_frames = mgr.demo_frames.wrapping_add(1);
        if mgr.demo_frames == DEMO_FADEOUT_FRAMES {
            shims::screen_effect_fade_out(120, crate::core::COLOR_BLACK);
        }
        if mgr.demo_frames >= DEMO_FRAMES {
            s.cur_state = SupervisorState::MainMenu as i32;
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
            s.force_redraw_frames = 3;
        }
    }

    mgr.is_in_gameplay = (mgr.is_in_retry_menu == 0 && mgr.is_in_game_menu == 0) as u8;

    s.viewport.x = mgr.game_region_position.x as u32;
    s.viewport.y = mgr.game_region_position.y as u32;
    s.viewport.width = mgr.game_region_size.x as u32;
    s.viewport.height = mgr.game_region_size.y as u32;
    s.viewport.minZ = 0.5;
    s.viewport.maxZ = 1.0;

    setup_camera(0.0);
    if !s.d3d_device.is_null() {
        // SAFETY: the device is owned by the supervisor and outlives this call.
        unsafe {
            (*s.d3d_device).set_viewport(&s.viewport);
            (*s.d3d_device).clear(
                0,
                std::ptr::null(),
                shims::D3DCLEAR_ZBUFFER,
                shims::stage(|stage| stage.sky_fog_color),
                1.0,
                0,
            );
        }
    }

    if mgr.is_in_game_menu == 1 || mgr.is_in_game_menu == 2 || mgr.is_in_retry_menu != 0 {
        return ChainCallbackResult::Break;
    }

    if mgr.score as i32 >= MAX_SCORE + 1 {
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
                    shims::sound_player(|player| {
                        player.play_sound_id(crate::game::shims::SOUND_EXTEND)
                    });
                }
                crate::ui::gui::gui().redraw_frames.set_life_icons(2);
                mgr.lives_earned += 1;
                mgr.increase_subrank(200);
            }
        }
        if mgr.high_score < mgr.gui_score {
            mgr.high_score = mgr.gui_score;
        }
    }
    mgr.game_frames = mgr.game_frames.wrapping_add(1);
    ChainCallbackResult::Continue
}

/// `GameManager_OnDraw`.
pub extern "C" fn game_manager_on_draw(arg: *mut c_void) -> ChainCallbackResult {
    if arg.is_null() {
        return ChainCallbackResult::Continue;
    }
    // SAFETY: the chain element's `arg` is `&g_GameManager`.
    let mgr = unsafe { &mut *(arg as *mut GameManager) };
    if mgr.is_in_game_menu != 0 {
        mgr.is_in_game_menu = 2;
    }
    ChainCallbackResult::Continue
}

/// `SetupCamera(f32)`.
pub fn setup_camera(extra_render_distance: f32) {
    let s = supervisor();
    let mgr = game_manager();
    let half_width = s.viewport.width as f32 / 2.0;
    let half_height = s.viewport.height as f32 / 2.0;
    let aspect_ratio = s.viewport.width as f32 / s.viewport.height as f32;
    let fov = d3dx_to_radian(30.0);
    let camera_distance = half_height / (fov / 2.0).tan();
    s.view_matrix = d3dx_matrix_look_at_lh(
        &D3DXVECTOR3::new(
            half_width,
            -half_height,
            -camera_distance * mgr.stage_camera_facing_dir.z,
        ),
        &D3DXVECTOR3::new(
            half_width + mgr.stage_camera_facing_dir.x,
            -half_height + mgr.stage_camera_facing_dir.y,
            0.0,
        ),
        &D3DXVECTOR3::new(0.0, 1.0, 0.0),
    );
    mgr.camera_distance = camera_distance.abs();
    s.projection_matrix =
        d3dx_matrix_perspective_fov_lh(fov, aspect_ratio, 100.0, 10000.0 + extra_render_distance);
    if !s.d3d_device.is_null() {
        // SAFETY: the device is owned by the supervisor and outlives this call.
        unsafe {
            (*s.d3d_device).set_transform(shims::D3DTS_VIEW, &s.view_matrix);
            (*s.d3d_device).set_transform(shims::D3DTS_PROJECTION, &s.projection_matrix);
        }
    }
}

/// `SetupCameraStageBackground(f32)`.
pub fn setup_camera_stage_background(extra_render_distance: f32) {
    let s = supervisor();
    let mgr = game_manager();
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
    mgr.camera_distance = camera_distance.abs();
    s.projection_matrix =
        d3dx_matrix_perspective_fov_lh(fov, aspect_ratio, 100.0, 10000.0 + extra_render_distance);
    if !s.d3d_device.is_null() {
        // SAFETY: the device is owned by the supervisor and outlives this call.
        unsafe {
            (*s.d3d_device).set_transform(shims::D3DTS_VIEW, &s.view_matrix);
            (*s.d3d_device).set_transform(shims::D3DTS_PROJECTION, &s.projection_matrix);
        }
    }
}

fn log(message: &str) {
    crate::core::GAME_ERROR_CONTEXT.with(|ctx| ctx.borrow_mut().log(message));
}

/// `GameManager_AddedCallback`.
pub extern "C" fn game_manager_added_callback(_arg: *mut c_void) -> ZunResult {
    let s = supervisor();
    let mgr = game_manager();
    let mut failed_to_load_replay = false;
    if !s.d3d_device.is_null() {
        // SAFETY: the device is owned by the supervisor.
        unsafe { (*s.d3d_device).resource_manager_discard_bytes(0) };
    }

    if s.cur_state != SupervisorState::NextStage as i32 {
        s.default_config.bomb_count = mgr.bombs_remaining as u8;
        s.default_config.life_count = mgr.lives_remaining as u8;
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
                // `sizeof(Catk) / sizeof(u16)` u16 words are randomized.
                let words = std::mem::size_of::<Catk>() / 2;
                // SAFETY: `Catk` is plain-old-data with no padding requirements
                // beyond its `#[repr(C)]` layout, so its words can be written.
                let raw = unsafe {
                    std::slice::from_raw_parts_mut(entry as *mut Catk as *mut u16, words)
                };
                for word in raw.iter_mut() {
                    *word = rng.get_random_u16();
                }
            });
            entry.base.magic = CATK_MAGIC;
            entry.base.unk_len = std::mem::size_of::<Catk>() as u16;
            entry.base.length = std::mem::size_of::<Catk>() as u16;
            entry.base.version = TH6K_VERSION;
            entry.idx = i as u16;
            entry.attempts = 0;
            entry.captures = 0;
        }

        // TODO(port): open score.dat and call GetHighScore/ParseCatk/ParseClrd/
        // ParsePscr/ReleaseScoreDat when `src/screens` is available.
        let difficulty = mgr.difficulty as usize;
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

    let _ = s.load_pbg3(super::supervisor::CM_PBG3_INDEX, shims::CM_DAT_FILE);
    let _ = s.load_pbg3(super::supervisor::ST_PBG3_INDEX, shims::ST_DAT_FILE);
    if mgr.is_in_replay == TRUE {
        let path = shims::to_c_string(&shims_c_string(mgr.replay_path)).unwrap_or_default();
        if shims::replay_register_chain(1, path.as_ptr()).is_error() {
            failed_to_load_replay = true;
        }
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
    }
    with_rng(|rng| {
        rng.reset_generation_count();
        mgr.random_seed = rng.get_seed();
    });

    if shims::stage_register_chain(mgr.current_stage).is_error() {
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
    let stage = mgr.current_stage as usize;
    let [anm1, anm2] = ANM_STAGE_FILES
        .get(stage)
        .copied()
        .unwrap_or(["dummy", "dummy"]);
    if shims::enemy_manager_register_chain(anm1, anm2).is_error() {
        log(shims::ERR_GAMEMANAGER_FAILED_TO_INITIALIZE_ENEMYMANAGER);
        return ZunResult::ZunError;
    }
    let ecl = ECL_FILES.get(stage).copied().unwrap_or("dummy");
    if shims::ecl_manager(|manager| manager.load(ecl)).is_error() {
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
    if mgr.is_in_replay == FALSE {
        let replay_path = shims::to_c_string("replay/th6_00.rpy").unwrap_or_default();
        let _ = shims::replay_register_chain(0, replay_path.as_ptr());
    }
    if mgr.demo_mode == 0 {
        shims::stage(|stage| {
            let song1 = stage.song_paths.get(1).copied().unwrap_or("");
            let song0 = stage.song_paths.get(0).copied().unwrap_or("");
            if let (Some(a), Some(b)) = (shims::to_c_string(song1), shims::to_c_string(song0)) {
                let _ = supervisor().read_midi_file(1, a.as_ptr());
                let _ = supervisor().play_audio(b.as_ptr());
            }
        });
    }
    mgr.is_in_retry_menu = 0;
    mgr.is_in_gameplay = 1;
    if s.cur_state != SupervisorState::NextStage as i32 {
        s.effective_total_frame_time = 0.0;
        s.target_total_frame_time = 0.0;
    }
    mgr.is_time_stopped = 0;
    mgr.score = 0;
    mgr.is_game_completed = 0;
    crate::ui::ascii_manager::ascii_manager().initialize_vms();
    if crate::core::built_since(crate::core::BUILD_ORDER_102G) {
        if failed_to_load_replay {
            s.cur_state = SupervisorState::MainMenu as i32;
        }
        s.force_redraw_frames = 3;
    }
    ZunResult::ZunSuccess
}

fn shims_c_string(buffer: [c_char; 256]) -> String {
    let len = buffer
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(buffer.len());
    buffer[..len]
        .iter()
        .map(|&byte| byte as u8 as char)
        .collect()
}

/// `GameManager_DeletedCallback`.
pub extern "C" fn game_manager_deleted_callback(_arg: *mut c_void) -> ZunResult {
    let s = supervisor();
    let mgr = game_manager();
    if !s.d3d_device.is_null() {
        // SAFETY: the device is owned by the supervisor.
        unsafe { (*s.d3d_device).resource_manager_discard_bytes(0) };
    }
    if mgr.demo_mode == 0 {
        let _ = s.stop_audio();
    }
    shims::stage_cut_chain();
    shims::bullet_manager_cut_chain();
    shims::player_cut_chain();
    shims::enemy_manager_cut_chain();
    shims::ecl_manager(|manager| manager.unload());
    shims::effect_manager_cut_chain();
    shims::gui_cut_chain();
    shims::save_replay("", "");
    mgr.is_in_gameplay = 0;
    crate::ui::ascii_manager::ascii_manager().initialize_vms();
    ZunResult::ZunSuccess
}

/// `GameManager_RegisterChain`.
pub fn register_chain() -> ZunResult {
    let mgr = game_manager();
    let calc = game_mgr_calc_chain_elem();
    calc.set_callback(game_manager_on_update as ChainCallback);
    calc.added_callback = Some(game_manager_added_callback as ChainAddedCallback);
    calc.deleted_callback = Some(game_manager_deleted_callback as ChainDeletedCallback);
    calc.arg = mgr as *mut GameManager as *mut c_void;
    mgr.game_frames = 0;

    let chain_mgr = func_chain();
    if chain_mgr
        .add_to_calc_chain(
            calc as *mut ChainElem,
            crate::core::TH_CHAIN_PRIO_CALC_GAMEMANAGER,
        )
        .is_error()
    {
        return ZunResult::ZunError;
    }
    let draw = game_manager_on_draw_chain();
    draw.set_callback(game_manager_on_draw as ChainCallback);
    draw.arg = mgr as *mut GameManager as *mut c_void;
    let _ = chain_mgr.add_to_draw_chain(
        draw as *mut ChainElem,
        crate::core::TH_CHAIN_PRIO_DRAW_GAMEMANAGER,
    );
    ZunResult::ZunSuccess
}

/// `GameManager_CutChain`.
pub fn cut_chain() {
    let chain_mgr = func_chain();
    chain_mgr.cut(game_mgr_calc_chain_elem() as *mut ChainElem);
    chain_mgr.cut(game_manager_on_draw_chain() as *mut ChainElem);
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
        assert_eq!(CATK_MAGIC, 0x4341_544b);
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
