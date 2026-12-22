//! `MainMenu.hpp` / `MainMenu.cpp` — title screen, options, key configuration,
//! difficulty/character/shot selection and replay browsing.
//!
//! The 0x10f34-byte struct is mirrored with `#[repr(C)]`. Every cursor move,
//! state transition, score-table load and config change is kept; ANM/ASCII/D3D
//! calls go through the documented no-op shims in [`crate::screens::shims`].
//! TODO(port): real `AnmManager`, `AsciiManager`, `SoundPlayer`, `GameManager`,
//! `Supervisor`, `Controller` and `ScreenEffect` implementations.

#![allow(non_snake_case)]

use std::ffi::{c_char, c_void};
use std::mem::size_of;
use std::ptr;

use crate::compat::{BOOL, D3DCOLOR, D3DXVECTOR3, FALSE, TRUE};
#[cfg(not(feature = "vulkan"))]
use crate::core::is_invalid_button;
use crate::core::{
    button, color_alpha, color_set_alpha, func_chain, is_pressed, was_pressed,
    was_pressed_repeating, ChainCallbackResult, ChainElem, ControllerButton, ControllerMapping,
    TouhouButtonIndex, ZunResult, COLOR_BLACK, COLOR_MENU_ACTIVE_BACKGROUND, COLOR_PINK, COLOR_RED,
    COLOR_START_MENU_ITEM_INACTIVE, COLOR_TRANSPARENT_WHITE, COLOR_WHITE, GAME_ERROR_CONTEXT,
    TH_CHAIN_PRIO_CALC_MAINMENU, TH_CHAIN_PRIO_DRAW_MAINMENU,
};
#[cfg(not(feature = "vulkan"))]
use crate::game::ANM_SPRITE_TITLE01_START;
use crate::game::{
    AnmFileIdx, AnmVm, ReplayData, ANM_OFFSET_REPLAY, ANM_OFFSET_SELECT01, ANM_OFFSET_SELECT02,
    ANM_OFFSET_SELECT03, ANM_OFFSET_SELECT04, ANM_OFFSET_SELECT05, ANM_OFFSET_SLPL00A,
    ANM_OFFSET_SLPL00B, ANM_OFFSET_SLPL01A, ANM_OFFSET_SLPL01B, ANM_OFFSET_TITLE01,
    ANM_OFFSET_TITLE01S, ANM_OFFSET_TITLE02, ANM_OFFSET_TITLE03, ANM_OFFSET_TITLE04,
    ANM_OFFSET_TITLE04S, ANM_SCRIPT_REPLAY_END, ANM_SCRIPT_REPLAY_START, ANM_SCRIPT_SELECT01_END,
    ANM_SCRIPT_SELECT01_START, ANM_SCRIPT_TITLE01_START,
};
use crate::replay::STAGE_COUNT;

use crate::resultscreen::{open_score, parse_clrd, parse_pscr, release_score_dat};
use crate::screens::shims::{
    self, anm_manager, ascii_manager, controller_get_state, sound_player, time_begin_period,
    time_end_period, time_get_time, with_game_manager, with_supervisor, FormatArg,
    GAME_WINDOW_HEIGHT, GAME_WINDOW_WIDTH, MUSIC_MODE_MIDI, MUSIC_MODE_OFF, REPLAYS_PER_PAGE,
    SOUND_MENU_CANCEL, SOUND_MENU_SELECT, SOUND_MOVE_CURSOR, SUPERVISOR_STATE_EXITERROR,
    SUPERVISOR_STATE_EXITSUCCESS, SUPERVISOR_STATE_GAMEMANAGER, SUPERVISOR_STATE_MUSICROOM,
    SUPERVISOR_STATE_NEXT_STAGE, SUPERVISOR_STATE_RESULTSCREEN, TH_TL_DAT_FILE, TL_PBG3_INDEX,
    TOTAL_REPLAY_COUNT, USER_REPLAY_COUNT,
};

// ---------------------------------------------------------------------------
// Constants and enums from MainMenu.hpp / MainMenu.cpp (the 1.02h branch).
// ---------------------------------------------------------------------------

pub const KEY_CONFIG_BUTTON_COUNT: usize = 9;
pub const MENU_VMS_SCREEN_MODE: usize = 72;
pub const MENU_VMS_TITLE_COUNT: usize = 80;
pub const MENU_VMS_DIFFICULTY_SELECT: usize = 81;
pub const MENU_VMS_CHARACTER_SELECT: usize = 86;
pub const MENU_VMS_SHOTTYPE_SELECT: usize = 92;
pub const MENU_VMS_REPLAY: usize = 96;
pub const MENU_KEY_CONFIG_HIGHLIGHT_OFFSET: i32 = 115;
pub const MENU_VM_COUNT: usize = 122;
pub const TITLE_SCREEN_DEMO_DELAY: i32 = 720;

/// `enum MenuState`
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuState {
    Startup = 0,
    PreInput = 1,
    MainMenu = 2,
    Options = 3,
    Quit = 4,
    Keyconfig = 5,
    DifficultyLoad = 6,
    DifficultySelect = 7,
    CharacterLoad = 8,
    CharacterSelect = 9,
    Score = 10,
    ShotSelect = 11,
    ReplayLoad = 12,
    ReplayAnim = 13,
    ReplayUnload = 14,
    ReplaySelect = 15,
    MusicRoom = 16,
    PracticeLvlSelect = 17,
}

/// `enum CursorMovement` — the original discriminants are -1, 0 and 1.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CursorMovement {
    MoveUp = -1,
    DontMove = 0,
    MoveDown = 1,
}

/// `enum TitleScreenCursor`
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TitleScreenCursor {
    Start = 0,
    ExtraStart = 1,
    PracticeStart = 2,
    Replay = 3,
    Score = 4,
    MusicRoom = 5,
    Option = 6,
    Quit = 7,
}

/// `enum OptionsCursor`
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptionsCursor {
    Lifecount = 0,
    Bombcount = 1,
    Colormode = 2,
    Musicmode = 3,
    Playsounds = 4,
    Screenmode = 5,
    Setdefault = 6,
    Keyconfig = 7,
    Exit = 8,
}

impl MenuState {
    fn try_from_i32(value: i32) -> Option<Self> {
        let all: [MenuState; 18] = [
            Self::Startup,
            Self::PreInput,
            Self::MainMenu,
            Self::Options,
            Self::Quit,
            Self::Keyconfig,
            Self::DifficultyLoad,
            Self::DifficultySelect,
            Self::CharacterLoad,
            Self::CharacterSelect,
            Self::Score,
            Self::ShotSelect,
            Self::ReplayLoad,
            Self::ReplayAnim,
            Self::ReplayUnload,
            Self::ReplaySelect,
            Self::MusicRoom,
            Self::PracticeLvlSelect,
        ];
        all.into_iter().find(|state| *state as i32 == value)
    }
}

impl CursorMovement {
    fn as_i32(self) -> i32 {
        self as i32
    }
}

const TH_BUTTON_SHOOT_IDX: i32 = TouhouButtonIndex::Shoot as i32;
const TH_BUTTON_BOMB_IDX: i32 = TouhouButtonIndex::Bomb as i32;
const TH_BUTTON_FOCUS_IDX: i32 = TouhouButtonIndex::Focus as i32;
const TH_BUTTON_MENU_IDX: i32 = TouhouButtonIndex::Menu as i32;
const TH_BUTTON_UP_IDX: i32 = TouhouButtonIndex::Up as i32;
const TH_BUTTON_DOWN_IDX: i32 = TouhouButtonIndex::Down as i32;
const TH_BUTTON_LEFT_IDX: i32 = TouhouButtonIndex::Left as i32;
const TH_BUTTON_RIGHT_IDX: i32 = TouhouButtonIndex::Right as i32;
const TH_BUTTON_SKIP_IDX: i32 = TouhouButtonIndex::Skip as i32;

// ---------------------------------------------------------------------------
// MainMenu struct (0x10f34 bytes on the original 32-bit build).
// ---------------------------------------------------------------------------

/// `struct MainMenu`
#[repr(C)]
#[derive(Debug)]
pub struct MainMenu {
    pub vms: [AnmVm; MENU_VM_COUNT],
    pub cursor: i32,
    /// `unreferenced_fields(0x40)` in the C++ struct.
    pub unreferenced_1: [u8; 0x40],
    pub unk_81e4: u32,
    pub chosen_replay: i32,
    pub replay_files_num: i32,
    pub game_state: i32,
    pub state_timer: i32,
    pub idle_frames: i32,
    pub minimum_opacity: D3DCOLOR,
    pub menu_text_color: D3DCOLOR,
    pub selected_color: D3DCOLOR,
    pub unselected_color: D3DCOLOR,
    pub num_frames_since_active: i32,
    pub frames_active: u32,
    pub frames_inactive: u32,
    /// `unreferenced_fields(0x4)` in the C++ struct.
    pub unreferenced_2: [u8; 4],
    pub control_mapping: ControllerMapping,
    /// `unreferenced_fields(sizeof(ControllerButton))` in the C++ struct.
    pub unreferenced_3: [u8; size_of::<ControllerButton>()],
    pub color_mode_16bit: u8,
    pub windowed: u8,
    pub frameskip_config: u8,
    /// `alignment_padding(0x1)` in the C++ struct.
    pub alignment_padding: [u8; 1],
    pub calc_chain: *mut ChainElem,
    pub draw_chain: *mut ChainElem,
    pub replay_file_paths: [[c_char; 512]; TOTAL_REPLAY_COUNT],
    pub replay_names: [[c_char; 8]; TOTAL_REPLAY_COUNT],
    pub replay_file_data: [ReplayData; TOTAL_REPLAY_COUNT],
    pub current_replay: Option<Box<ReplayData>>,
    pub time_related_arr_size: i32,
    pub time_related_arr: [f32; 16],
    /// `unreferenced_fields(0x4)` in the C++ struct.
    pub unreferenced_4: [u8; 4],
    pub unk_10f28: u32,
    pub frame_count_for_refresh_rate_calc: i32,
    pub last_frame_time: u32,
}

// C++ `ZUN_ASSERT_TYPE(MainMenu, 0x10f34, 4)` (the 1.02h branch).
#[cfg(target_pointer_width = "32")]
const _: () = assert!(size_of::<MainMenu>() == 0x10f34);

impl Default for MainMenu {
    fn default() -> Self {
        Self {
            vms: std::array::from_fn(|_| AnmVm::new()),
            cursor: 0,
            unreferenced_1: [0; 0x40],
            unk_81e4: 0,
            chosen_replay: 0,
            replay_files_num: 0,
            game_state: 0,
            state_timer: 0,
            idle_frames: 0,
            minimum_opacity: 0,
            menu_text_color: 0,
            selected_color: 0,
            unselected_color: 0,
            num_frames_since_active: 0,
            frames_active: 0,
            frames_inactive: 0,
            unreferenced_2: [0; 4],
            control_mapping: ControllerMapping::default(),
            unreferenced_3: [0; size_of::<ControllerButton>()],
            color_mode_16bit: 0,
            windowed: 0,
            frameskip_config: 0,
            alignment_padding: [0; 1],
            calc_chain: ptr::null_mut(),
            draw_chain: ptr::null_mut(),
            replay_file_paths: [[0; 512]; TOTAL_REPLAY_COUNT],
            replay_names: [[0; 8]; TOTAL_REPLAY_COUNT],
            replay_file_data: std::array::from_fn(|_| ReplayData::default()),
            current_replay: None,
            time_related_arr_size: 0,
            time_related_arr: [0.0; 16],
            unreferenced_4: [0; 4],
            unk_10f28: 0,
            frame_count_for_refresh_rate_calc: 0,
            last_frame_time: 0,
        }
    }
}

thread_local! {
    static MAIN_MENU: std::cell::RefCell<MainMenu> =
        std::cell::RefCell::new(MainMenu::default());
    /// Keeps the decrypted replay buffers alive while pointers into them exist.
    static REPLAY_BUFFERS: std::cell::RefCell<Vec<shims::ReplayFileBuffer>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Applies `f` to `g_MainMenu`.
pub fn with_main_menu<R>(f: impl FnOnce(&mut MainMenu) -> R) -> R {
    MAIN_MENU.with(|cell| f(&mut cell.borrow_mut()))
}

// ---------------------------------------------------------------------------
// Helpers that mirror the C++ static functions.
// ---------------------------------------------------------------------------

/// `MoveCursor`
fn MoveMenuCursor(menu: &mut MainMenu, menu_length: i32) -> CursorMovement {
    if was_pressed_repeating(button::TH_BUTTON_UP) {
        menu.cursor -= 1;
        sound_player().play_sound_id(SOUND_MOVE_CURSOR);
        if menu.cursor < 0 {
            menu.cursor = menu_length - 1;
        }
        if menu.cursor >= menu_length {
            menu.cursor = 0;
        }
        return CursorMovement::MoveUp;
    }
    if was_pressed_repeating(button::TH_BUTTON_DOWN) {
        menu.cursor += 1;
        sound_player().play_sound_id(SOUND_MOVE_CURSOR);
        if menu.cursor < 0 {
            menu.cursor = menu_length - 1;
        }
        if menu.cursor >= menu_length {
            menu.cursor = 0;
        }
        return CursorMovement::MoveDown;
    }
    CursorMovement::DontMove
}

/// `SwapMapping`
fn ReassignButton(menu: &mut MainMenu, pressed: ControllerButton, old: ControllerButton, unk: BOOL) {
    let m = &mut menu.control_mapping;
    if unk == FALSE && m.shoot_button == pressed {
        m.shoot_button = old;
    }
    if m.bomb_button == pressed {
        m.bomb_button = old;
    }
    if unk == FALSE && m.focus_button == pressed {
        m.focus_button = old;
    }
    if m.up_button == pressed {
        m.up_button = old;
    }
    if m.down_button == pressed {
        m.down_button = old;
    }
    if m.left_button == pressed {
        m.left_button = old;
    }
    if m.right_button == pressed {
        m.right_button = old;
    }
    if m.menu_button == pressed {
        m.menu_button = old;
    }
    if m.skip_button == pressed {
        m.skip_button = old;
    }
}

/// `DrawMenuItem`
fn HighlightMenuEntry(
    vm: &mut AnmVm,
    item_number: i32,
    cursor: i32,
    active_color: D3DCOLOR,
    inactive_color: D3DCOLOR,
    sprite: i32,
) {
    let sw_tex = with_supervisor(|s| s.is_software_texturing() != FALSE);
    if item_number == cursor {
        if !sw_tex {
            vm.color = active_color;
        } else {
            anm_manager().set_sprite(vm, vm.base_sprite_id as i32 + sprite);
            vm.color = crate::core::color_combine_alpha(COLOR_WHITE, active_color);
        }
        vm.offset = D3DXVECTOR3::new(-4.0, -4.0, 0.0);
    } else {
        if !sw_tex {
            vm.color = inactive_color;
        } else {
            anm_manager().set_sprite(vm, vm.base_sprite_id as i32);
            vm.color = crate::core::color_combine_alpha(COLOR_WHITE, inactive_color);
        }
        vm.offset = D3DXVECTOR3::new(0.0, 0.0, 0.0);
    }
}

fn set_all_interrupts(menu: &mut MainMenu, interrupt: i16) {
    for vm in menu.vms.iter_mut() {
        vm.pending_interrupt = interrupt;
    }
}

fn copy_path(dest: &mut [c_char; 512], path: &str) {
    for (slot, byte) in dest.iter_mut().zip(path.as_bytes()) {
        *slot = *byte as c_char;
    }
    if path.len() < dest.len() {
        dest[path.len()] = 0;
    }
}

fn copy_short_name(dest: &mut [c_char; 8], name: &str) {
    for (slot, byte) in dest.iter_mut().take(7).zip(name.as_bytes()) {
        *slot = *byte as c_char;
    }
}

fn c_str(buf: &[c_char]) -> String {
    buf.iter()
        .take_while(|&&c| c != 0)
        .map(|&c| c as u8 as char)
        .collect()
}

fn log_error(message: &str) {
    GAME_ERROR_CONTEXT.with(|ctx| ctx.borrow_mut().log(message));
}

const TH_ERR_MAINMENU_LOAD_SELECT_SCREEN_FAILED: &str = "セレクト画面の読み込みに失敗\n";

/// The refresh-rate table used before starting gameplay (`something:` in C++).
fn refresh_rate_from_average(average: f32) -> f32 {
    if average >= 155.0 {
        60.0 / 160.0
    } else if average >= 135.0 {
        60.0 / 150.0
    } else if average >= 110.0 {
        60.0 / 120.0
    } else if average >= 95.0 {
        60.0 / 100.0
    } else if average >= 87.5 {
        60.0 / 90.0
    } else if average >= 82.5 {
        60.0 / 85.0
    } else if average >= 77.5 {
        60.0 / 80.0
    } else if average >= 73.5 {
        60.0 / 75.0
    } else if average >= 68.0 {
        60.0 / 70.0
    } else {
        1.0
    }
}

fn start_gameplay(menu: &mut MainMenu) -> ChainCallbackResult {
    let (life_count, bomb_count) =
        with_supervisor(|s| (s.cfg.life_count as i8, s.cfg.bomb_count as i8));
    with_game_manager(|gm| {
        gm.lives_remaining = life_count;
        gm.bombs_remaining = bomb_count;
        if gm.difficulty == 4 || gm.is_in_practice_mode != 0 {
            gm.lives_remaining = shims::DEFAULT_LIFE_COUNT as i8;
            gm.bombs_remaining = shims::DEFAULT_BOMB_COUNT as i8;
        }
        gm.is_in_replay = FALSE;
    });
    with_supervisor(|s| s.cur_state = SUPERVISOR_STATE_GAMEMANAGER);
    sound_player().play_sound_id(SOUND_MENU_SELECT);

    let mut average = 0.0f32;
    if menu.time_related_arr_size >= 2 {
        for &sample in &menu.time_related_arr[..menu.time_related_arr_size as usize] {
            average += sample;
        }
        average /= menu.time_related_arr_size as f32;
    } else {
        average = 60.0;
    }
    let refresh_rate = refresh_rate_from_average(average);
    crate::debug_print!("Reflesh Rate = {}", 60.0 / refresh_rate);
    with_supervisor(|s| s.framerate_multiplier = refresh_rate);
    crate::system::supervisor::stop_audio();
    ChainCallbackResult::ContinueAndRemoveJob
}

// ---------------------------------------------------------------------------
// MainMenu methods.
// ---------------------------------------------------------------------------

impl MainMenu {
    /// `LoadTitleAnm`
    pub fn StartTitle(&mut self) -> ZunResult {
        if !LoadTitleResources(self) {
            with_supervisor(|s| s.cur_state = SUPERVISOR_STATE_EXITSUCCESS);
            return ZunResult::ZunError;
        }
        let startup_time = with_supervisor(|s| s.startup_time_before_menu_music);
        if startup_time > 0 {
            // The C++ build busy-waits until 3 seconds after
            // Supervisor_AddedCallback before starting menu music. Asset
            // loading on Linux is already complete here and the extra
            // blocking wait only delays startup, so clear the marker and
            // start the track immediately.
            with_supervisor(|s| s.startup_time_before_menu_music = 0);
            crate::system::supervisor::play_audio("bgm/th06_01.mid");
        }
        let hw_blend_disabled = with_supervisor(|s| s.is_hardware_blending_disabled() != FALSE);
        for vm in self.vms.iter_mut() {
            vm.pending_interrupt = 1;
            vm.base.flags.set_color_op_bit(true);
            vm.color = if !hw_blend_disabled {
                COLOR_BLACK
            } else {
                COLOR_WHITE
            };
            vm.offset = D3DXVECTOR3::new(0.0, 0.0, 0.0);
        }
        self.game_state = MenuState::PreInput as i32;
        ZunResult::ZunSuccess
    }

    /// `WeirdSecondInputCheck`
    pub fn WaitForKey(&mut self) -> BOOL {
        if self.state_timer < 30 {
            return TRUE;
        }
        let mask = button::TH_BUTTON_SELECTMENU
            | button::TH_BUTTON_BOMB
            | button::TH_BUTTON_MENU
            | button::TH_BUTTON_Q
            | button::TH_BUTTON_S;
        if !was_pressed_repeating(mask) {
            return TRUE;
        }
        self.state_timer = 0;
        self.game_state = MenuState::MainMenu as i32;
        for vm in self.vms.iter_mut() {
            vm.pending_interrupt = 2;
        }
        let cursor = self.cursor as usize;
        self.vms[cursor].color =
            if with_supervisor(|s| s.is_hardware_blending_disabled() == FALSE) {
                COLOR_RED
            } else {
                COLOR_PINK
            };
        self.vms[cursor].offset = D3DXVECTOR3::new(-6.0, -6.0, 0.0);
        self.minimum_opacity = 0;
        self.menu_text_color = COLOR_MENU_ACTIVE_BACKGROUND;
        self.num_frames_since_active = 0;
        self.frames_active = 60;
        FALSE
    }

    /// `DrawStartMenu`
    pub fn UpdateTitleMenu(&mut self) -> ZunResult {
        let movement = MoveMenuCursor(self, 8).as_i32();
        if self.cursor == TitleScreenCursor::ExtraStart as i32 {
            let locked = with_game_manager(|gm| {
                !gm.has_extra_unlocked(0, 0)
                    && !gm.has_extra_unlocked(0, 1)
                    && !gm.has_extra_unlocked(1, 0)
                    && !gm.has_extra_unlocked(1, 1)
            });
            if locked {
                self.cursor += movement;
            }
        }
        for i in 0..8 {
            HighlightMenuEntry(
                &mut self.vms[i],
                i as i32,
                self.cursor,
                COLOR_RED,
                COLOR_START_MENU_ITEM_INACTIVE,
                MENU_VM_COUNT as i32,
            );
        }
        if self.state_timer < 20 {
            return ZunResult::ZunSuccess;
        }
        if was_pressed(button::TH_BUTTON_SELECTMENU) {
            match TitleScreenCursor::try_from_i32(self.cursor) {
                Some(TitleScreenCursor::Start) => {
                    set_all_interrupts(self, 4);
                    self.game_state = MenuState::DifficultyLoad as i32;
                    with_game_manager(|gm| {
                        gm.is_in_practice_mode = 0;
                        if gm.difficulty >= 4 {
                            gm.difficulty = 1;
                        }
                    });
                    with_supervisor(|s| {
                        if s.cfg.default_difficulty >= 4 {
                            s.cfg.default_difficulty = 1;
                        }
                    });
                    self.state_timer = 0;
                    self.minimum_opacity = 0x4000_0000;
                    self.menu_text_color = COLOR_BLACK;
                    self.num_frames_since_active = 0;
                    self.frames_active = 60;
                    sound_player().play_sound_id(SOUND_MENU_SELECT);
                }
                Some(TitleScreenCursor::ExtraStart) => {
                    let unlocked = with_game_manager(|gm| {
                        gm.has_extra_unlocked(0, 0)
                            || gm.has_extra_unlocked(0, 1)
                            || gm.has_extra_unlocked(1, 0)
                            || gm.has_extra_unlocked(1, 1)
                    });
                    if unlocked {
                        set_all_interrupts(self, 4);
                        self.game_state = MenuState::DifficultyLoad as i32;
                        with_game_manager(|gm| {
                            gm.is_in_practice_mode = 0;
                            gm.difficulty = 4;
                        });
                        self.state_timer = 0;
                        self.minimum_opacity = 0x4000_0000;
                        self.menu_text_color = COLOR_BLACK;
                        self.num_frames_since_active = 0;
                        self.frames_active = 60;
                        sound_player().play_sound_id(SOUND_MENU_SELECT);
                    } else {
                        sound_player().play_sound_id(SOUND_MENU_CANCEL);
                    }
                }
                Some(TitleScreenCursor::PracticeStart) => {
                    set_all_interrupts(self, 4);
                    self.game_state = MenuState::DifficultyLoad as i32;
                    with_game_manager(|gm| {
                        gm.is_in_practice_mode = 1;
                        if gm.difficulty >= 4 {
                            gm.difficulty = 1;
                        }
                    });
                    with_supervisor(|s| {
                        if s.cfg.default_difficulty >= 4 {
                            s.cfg.default_difficulty = 1;
                        }
                    });
                    self.state_timer = 0;
                    self.minimum_opacity = 0x4000_0000;
                    self.menu_text_color = COLOR_BLACK;
                    self.num_frames_since_active = 0;
                    self.frames_active = 60;
                    sound_player().play_sound_id(SOUND_MENU_SELECT);
                }
                Some(TitleScreenCursor::Replay) => {
                    set_all_interrupts(self, 4);
                    self.game_state = MenuState::ReplayLoad as i32;
                    with_game_manager(|gm| gm.is_in_practice_mode = 0);
                    self.state_timer = 0;
                    self.minimum_opacity = 0x4000_0000;
                    self.menu_text_color = COLOR_BLACK;
                    self.num_frames_since_active = 0;
                    self.frames_active = 60;
                    sound_player().play_sound_id(SOUND_MENU_SELECT);
                }
                Some(TitleScreenCursor::Score) => {
                    set_all_interrupts(self, 4);
                    self.game_state = MenuState::Score as i32;
                    self.state_timer = 0;
                    self.minimum_opacity = 0x4000_0000;
                    self.menu_text_color = COLOR_BLACK;
                    self.num_frames_since_active = 0;
                    self.frames_active = 60;
                    sound_player().play_sound_id(SOUND_MENU_SELECT);
                }
                Some(TitleScreenCursor::MusicRoom) => {
                    self.game_state = MenuState::MusicRoom as i32;
                    self.state_timer = 0;
                    set_all_interrupts(self, 4);
                    sound_player().play_sound_id(SOUND_MENU_SELECT);
                }
                Some(TitleScreenCursor::Option) => {
                    self.game_state = MenuState::Options as i32;
                    self.state_timer = 0;
                    set_all_interrupts(self, 3);
                    self.cursor = OptionsCursor::Lifecount as i32;
                    with_supervisor(|sup| {
                        self.color_mode_16bit = sup.cfg.color_mode_16bit;
                        self.windowed = sup.cfg.windowed;
                        self.frameskip_config = sup.cfg.frameskip_config;
                    });
                    sound_player().play_sound_id(SOUND_MENU_SELECT);
                }
                Some(TitleScreenCursor::Quit) => {
                    self.game_state = MenuState::Quit as i32;
                    self.state_timer = 0;
                    set_all_interrupts(self, 4);
                    sound_player().play_sound_id(SOUND_MENU_CANCEL);
                }
                None => {}
            }
        }
        if was_pressed(button::TH_BUTTON_Q) {
            self.game_state = MenuState::Quit as i32;
            self.state_timer = 0;
            set_all_interrupts(self, 4);
            sound_player().play_sound_id(SOUND_MENU_CANCEL);
        }
        if was_pressed(button::TH_BUTTON_RETURNMENU) {
            self.cursor = TitleScreenCursor::Quit as i32;
            sound_player().play_sound_id(SOUND_MENU_CANCEL);
        }
        ZunResult::ZunSuccess
    }

    /// `ReplayHandling`
    pub fn UpdateReplayMenu(&mut self) -> BOOL {
        match MenuState::try_from_i32(self.game_state) {
            Some(MenuState::ReplayLoad) => {
                if self.state_timer != 60 {
                    return FALSE;
                }
                if !LoadReplayMenuResources(self) {
                    log_error(TH_ERR_MAINMENU_LOAD_SELECT_SCREEN_FAILED);
                    with_supervisor(|s| s.cur_state = SUPERVISOR_STATE_EXITSUCCESS);
                    return FALSE;
                }
                let mut replay_index = 0usize;
                let mut loaded_buffers = Vec::new();
                for i in 0..REPLAYS_PER_PAGE {
                    let path = format!("./replay/th6_{:02}.rpy", i + 1);
                    if let Some(mut buffer) = shims::ReplayFileBuffer::open(&path)
                        && buffer.validate() == ZunResult::ZunSuccess
                            && let Some(data) = buffer.to_replay_data() {
                                self.replay_file_data[replay_index] = data;
                                copy_path(&mut self.replay_file_paths[replay_index], &path);
                                let name = format!("No.{:02}", i + 1);
                                copy_short_name(&mut self.replay_names[replay_index], &name);
                                replay_index += 1;
                                loaded_buffers.push(buffer);
                            }
                }
                let _ = std::fs::create_dir("./replay");
                for path in shims::find_user_replay_paths()
                    .into_iter()
                    .take(USER_REPLAY_COUNT)
                {
                    if let Some(mut buffer) = shims::ReplayFileBuffer::open(&path)
                        && buffer.validate() == ZunResult::ZunSuccess
                            && let Some(data) = buffer.to_replay_data() {
                                self.replay_file_data[replay_index] = data;
                                copy_path(&mut self.replay_file_paths[replay_index], &path);
                                copy_short_name(&mut self.replay_names[replay_index], "User ");
                                replay_index += 1;
                                loaded_buffers.push(buffer);
                            }
                }
                REPLAY_BUFFERS.with(|c| c.borrow_mut().extend(loaded_buffers));
                self.replay_files_num = replay_index as i32;
                self.minimum_opacity = 0;
                self.frames_inactive = self.frames_active;
                self.frames_active = 0;
                self.game_state = MenuState::ReplayAnim as i32;
                set_all_interrupts(self, 15);
                self.cursor = 0;
            }
            Some(MenuState::ReplayUnload) => {
                if self.state_timer == 36 {
                    self.game_state = MenuState::Startup as i32;
                    self.state_timer = 0;
                }
            }
            Some(MenuState::ReplayAnim) => {
                if self.state_timer < 40 {
                    return FALSE;
                }
                if self.replay_files_num != 0 {
                    MoveMenuCursor(self, self.replay_files_num);
                    self.chosen_replay = self.cursor;
                    if was_pressed(button::TH_BUTTON_SELECTMENU) {
                        self.game_state = MenuState::ReplaySelect as i32;
                        for i in 0..25 {
                            self.vms[MENU_VMS_REPLAY + 1 + i].pending_interrupt = 17;
                        }
                        // C++ indexes `vm[99 + chosenReplay]` without the
                        // page offset; replicate in-bounds writes and skip
                        // the out-of-bounds UB for indices past `vms`.
                        if let Some(vm) = self
                            .vms
                            .get_mut(MENU_VMS_REPLAY + 3 + self.chosen_replay as usize)
                        {
                            vm.pending_interrupt = 16;
                        }
                        self.state_timer = 0;
                        self.cursor = 0;
                        sound_player().play_sound_id(SOUND_MENU_SELECT);

                        let path = c_str(&self.replay_file_paths[self.chosen_replay as usize]);
                        if let Some(mut buffer) = shims::ReplayFileBuffer::open(&path)
                            && buffer.validate() == ZunResult::ZunSuccess
                                && let Some(data) = buffer.to_replay_data() {
                                    REPLAY_BUFFERS.with(|c| c.borrow_mut().push(buffer));
                                    self.current_replay = Some(Box::new(data));
                                }
                        if self.current_replay.is_none() {
                            return FALSE;
                        }
                        let chosen = self.chosen_replay as usize;
                        while self.replay_file_data[chosen].stage_replay_data
                            [self.cursor as usize]
                            .is_null()
                        {
                            self.cursor += 1;
                            if self.cursor as usize >= STAGE_COUNT {
                                return FALSE;
                            }
                        }
                    }
                }
                if was_pressed(button::TH_BUTTON_RETURNMENU) {
                    self.game_state = MenuState::ReplayUnload as i32;
                    self.state_timer = 0;
                    set_all_interrupts(self, 4);
                    sound_player().play_sound_id(SOUND_MENU_CANCEL);
                    self.cursor = TitleScreenCursor::Start as i32;
                }
            }
            Some(MenuState::ReplaySelect) => {
                if self.state_timer < 40 {
                    return FALSE;
                }
                if self.chosen_replay < 0
                    || self.chosen_replay as usize >= self.replay_file_data.len()
                {
                    return FALSE;
                }
                let chosen = self.chosen_replay as usize;
                if self.cursor < 0 || self.cursor as usize >= STAGE_COUNT {
                    self.cursor = 0;
                }
                let movement = MoveMenuCursor(self, STAGE_COUNT as i32);
                if movement.as_i32() < 0 {
                    for _ in 0..STAGE_COUNT {
                        if !self.replay_file_data[chosen].stage_replay_data
                            [self.cursor as usize]
                            .is_null()
                        {
                            break;
                        }
                        self.cursor -= 1;
                        if self.cursor < 0 {
                            self.cursor = STAGE_COUNT as i32 - 1;
                        }
                    }
                } else if movement.as_i32() > 0 {
                    for _ in 0..STAGE_COUNT {
                        if !self.replay_file_data[chosen].stage_replay_data
                            [self.cursor as usize]
                            .is_null()
                        {
                            break;
                        }
                        self.cursor += 1;
                        if self.cursor as usize >= STAGE_COUNT {
                            self.cursor = 0;
                        }
                    }
                }
                let has_stage = self
                    .cursor >= 0
                    && (self.cursor as usize) < STAGE_COUNT
                    && self
                        .current_replay
                        .as_deref()
                        .is_some_and(|r| !r.stage_replay_data[self.cursor as usize].is_null());
                if was_pressed(button::TH_BUTTON_SELECTMENU) && has_stage {
                    let path = c_str(&self.replay_file_paths[self.chosen_replay as usize]);
                    let replay_opt = self.current_replay.take();
                    let current_stage = self.cursor;
                    with_game_manager(|gm| {
                        gm.is_in_replay = TRUE;
                        gm.set_replay_path(&path);
                        if let Some(replay) = replay_opt {
                            gm.difficulty = replay.difficulty as i32;
                            gm.character = replay.shottype_id / 2;
                            gm.shot_type = replay.shottype_id % 2;
                            let mut i = 0usize;
                            while replay.stage_replay_data[i].is_null() {
                                i += 1;
                                if i >= STAGE_COUNT {
                                    break;
                                }
                            }
                            if i < STAGE_COUNT
                                && let Some(stage) =
                                    shims::get_replay_stage(replay.stage_replay_data[i])
                                {
                                    gm.lives_remaining = stage.lives_remaining;
                                    gm.bombs_remaining = stage.bombs_remaining;
                                }
                        }
                        gm.current_stage = current_stage;
                    });
                    with_supervisor(|s| {
                        s.framerate_multiplier = 1.0;
                        s.cur_state = SUPERVISOR_STATE_GAMEMANAGER;
                    });
                    return TRUE;
                }
                if was_pressed(button::TH_BUTTON_RETURNMENU) {
                    self.current_replay = None;
                    self.game_state = MenuState::ReplayAnim as i32;
                    self.state_timer = 0;
                    set_all_interrupts(self, 4);
                    sound_player().play_sound_id(SOUND_MENU_CANCEL);
                    set_all_interrupts(self, 15);
                    self.cursor = self.chosen_replay;
                }
            }
            _ => {}
        }
        FALSE
    }

    /// `DrawReplayMenu`
    pub fn DrawReplayMenu(&mut self) -> ZunResult {
        const STAGE_LIST: [&str; 7] = [
            "Stage1", "Stage2", "Stage3", "Stage4", "Stage5", "Stage6", "Extra ",
        ];
        const SHORT_CHARACTER_LIST: [&str; 4] = ["ReimuA ", "ReimuB ", "MarisaA", "MarisaB"];
        const DIFFICULTY_LIST: [&str; 5] = ["Easy   ", "Normal ", "Hard   ", "Lunatic", "Extra  "];
        let mut vm_index = MENU_VMS_REPLAY + 2;
        ascii_manager().add_format_text(
            &self.vms[vm_index].pos,
            "No.   Name      Date     Player   Rank",
            &[],
        );
        let sw_tex = with_supervisor(|s| s.is_software_texturing() != FALSE);
        let first = self.chosen_replay as usize - self.chosen_replay as usize % REPLAYS_PER_PAGE;
        for i in first..first + REPLAYS_PER_PAGE {
            if i >= self.replay_files_num as usize {
                break;
            }
            vm_index += 1;
            let selected = i == self.chosen_replay as usize;
            if !sw_tex {
                ascii_manager().set_color(if selected {
                    crate::core::COLOR_LIGHT_RED
                } else {
                    crate::core::COLOR_GREY
                });
            } else {
                ascii_manager().set_is_selected(selected as BOOL);
                ascii_manager().set_color(if selected {
                    COLOR_WHITE
                } else {
                    crate::core::COLOR_GREY
                });
            }
            let replay = &self.replay_file_data[i];
            let shot = replay.shottype_id as usize;
            let diff = replay.difficulty as usize;
            ascii_manager().add_format_text(
                &self.vms[vm_index].pos,
                "%s %8s  %8s %7s  %7s",
                &[
                    FormatArg::Str(c_str(&self.replay_names[i]).into_bytes()),
                    FormatArg::Str(shims::c_char_bytes(&replay.name)),
                    FormatArg::Str(shims::c_char_bytes(&replay.date)),
                    FormatArg::Str(SHORT_CHARACTER_LIST[shot.min(3)].as_bytes().to_vec()),
                    FormatArg::Str(DIFFICULTY_LIST[diff.min(4)].as_bytes().to_vec()),
                ],
            );
        }
        if self.game_state == MenuState::ReplaySelect as i32
            && let Some(replay) = self.current_replay.as_deref() {
                ascii_manager().set_color(COLOR_WHITE);
                ascii_manager().set_is_selected(FALSE);
                ascii_manager().add_format_text(
                    &self.vms[MENU_VMS_REPLAY + 1].pos,
                    "       %2.3f%%",
                    &[FormatArg::Float(replay.slowdown_rate)],
                );
                vm_index = MENU_VMS_REPLAY + 18;
                ascii_manager().add_format_text(&self.vms[vm_index].pos, "Stage  LastScore", &[]);
                for i in 0..7 {
                    vm_index += 1;
                    let selected = i == self.cursor as usize;
                    if !sw_tex {
                        ascii_manager().set_color(if selected {
                            crate::core::COLOR_LIGHT_RED
                        } else {
                            crate::core::COLOR_GREY
                        });
                    } else {
                        ascii_manager().set_is_selected(selected as BOOL);
                        ascii_manager().set_color(if selected {
                            COLOR_WHITE
                        } else {
                            crate::core::COLOR_GREY
                        });
                    }
                    if let Some(stage) = shims::get_replay_stage(replay.stage_replay_data[i]) {
                        ascii_manager().add_format_text(
                            &self.vms[vm_index].pos,
                            "%s %9d",
                            &[
                                FormatArg::Str(STAGE_LIST[i].as_bytes().to_vec()),
                                FormatArg::Int(stage.score),
                            ],
                        );
                    } else {
                        ascii_manager().add_format_text(
                            &self.vms[vm_index].pos,
                            "%s ---------",
                            &[FormatArg::Str(STAGE_LIST[i].as_bytes().to_vec())],
                        );
                    }
                }
            }
        ascii_manager().set_color(COLOR_WHITE);
        ascii_manager().set_is_selected(FALSE);
        ZunResult::ZunSuccess
    }

    /// `ColorMenuItem`
    pub fn HighlightOption(
        &mut self,
        vm_index: usize,
        item: i32,
        sub_item: i32,
        sub_selected: i32,
    ) {
        let sw_tex = with_supervisor(|s| s.is_software_texturing() != FALSE);
        let vm = &mut self.vms[vm_index];
        if sub_item != sub_selected {
            if !sw_tex {
                vm.color = crate::core::COLOR_MENU_ITEM_DEFAULT;
            } else {
                anm_manager().set_sprite(vm, vm.base_sprite_id as i32);
            }
            vm.base.scale_x = 1.0;
            vm.base.scale_y = 1.0;
            vm.offset = D3DXVECTOR3::new(0.0, 0.0, 0.0);
        } else {
            if !sw_tex {
                vm.color = crate::core::COLOR_MENU_ITEM_HIGHLIGHT;
            } else if vm.base_sprite_id < crate::game::ANM_OFFSET_TITLE04 as i16 {
                anm_manager().set_sprite(
                    vm,
                    vm.base_sprite_id as i32
                        + (crate::game::ANM_OFFSET_TITLE01S - crate::game::ANM_OFFSET_TITLE01),
                );
            } else {
                anm_manager().set_sprite(
                    vm,
                    vm.base_sprite_id as i32
                        + (crate::game::ANM_OFFSET_TITLE04S - crate::game::ANM_OFFSET_TITLE04),
                );
            }
            vm.offset = D3DXVECTOR3::new(-2.0, -2.0, 0.0);
        }
        if item != self.cursor {
            vm.color = color_set_alpha(vm.color, 0x80);
        } else {
            vm.color = color_set_alpha(vm.color, 0xff);
            vm.offset += D3DXVECTOR3::new(-4.0, -4.0, 0.0);
        }
    }

    /// `OnUpdateOptionsMenu`
    pub fn UpdateOptions(&mut self) -> BOOL {
        MoveMenuCursor(self, 9);
        let mut options_vm = 8usize;
        for i in 0..9usize {
            if (5..=7).contains(&i) {
                self.HighlightOption(
                    i + MENU_VMS_SCREEN_MODE - 5,
                    i as i32,
                    i as i32,
                    self.cursor,
                );
            } else {
                self.HighlightOption(options_vm, i as i32, i as i32, self.cursor);
                options_vm += 1;
            }
        }
        let (life_count, bomb_count, color_mode_16bit, play_sounds, music_mode) =
            with_supervisor(|s| {
                (
                    s.cfg.life_count as i32,
                    s.cfg.bomb_count as i32,
                    s.cfg.color_mode_16bit as i32,
                    s.cfg.play_sounds as i32,
                    s.cfg.music_mode as i32,
                )
            });
        for i in 0..5 {
            self.HighlightOption(options_vm, OptionsCursor::Lifecount as i32, i, life_count);
            options_vm += 1;
        }
        for i in 0..4 {
            self.HighlightOption(options_vm, OptionsCursor::Bombcount as i32, i, bomb_count);
            options_vm += 1;
        }
        for i in 0..2 {
            self.HighlightOption(
                options_vm,
                OptionsCursor::Colormode as i32,
                i,
                color_mode_16bit,
            );
            options_vm += 1;
        }
        for i in 0..2 {
            self.HighlightOption(
                options_vm,
                OptionsCursor::Playsounds as i32,
                i,
                play_sounds,
            );
            options_vm += 1;
        }
        for i in 0..3 {
            self.HighlightOption(
                MENU_VMS_SCREEN_MODE + 5 + i,
                OptionsCursor::Musicmode as i32,
                i as i32,
                music_mode,
            );
        }
        #[cfg(feature = "vulkan")]
        {
            let live_windowed = if crate::platform::is_fullscreen() {
                0
            } else {
                1
            };
            self.windowed = live_windowed;
            with_supervisor(|s| s.cfg.windowed = live_windowed);
        }
        for i in 0..2 {
            self.HighlightOption(
                MENU_VMS_SCREEN_MODE + 3 + i,
                OptionsCursor::Screenmode as i32,
                i as i32,
                self.windowed as i32,
            );
        }
        if self.state_timer < 32 {
            return FALSE;
        }
        if was_pressed_repeating(button::TH_BUTTON_LEFT) {
            match OptionsCursor::try_from_i32(self.cursor) {
                Some(OptionsCursor::Lifecount) => {
                    sound_player().play_sound_id(SOUND_MOVE_CURSOR);
                    with_supervisor(|sup| {
                        if sup.cfg.life_count == 0 {
                            sup.cfg.life_count = 5;
                        }
                        sup.cfg.life_count -= 1;
                    });
                }
                Some(OptionsCursor::Bombcount) => {
                    sound_player().play_sound_id(SOUND_MOVE_CURSOR);
                    with_supervisor(|sup| {
                        if sup.cfg.bomb_count == 0 {
                            sup.cfg.bomb_count = 4;
                        }
                        sup.cfg.bomb_count -= 1;
                    });
                }
                Some(OptionsCursor::Colormode) => {
                    sound_player().play_sound_id(SOUND_MOVE_CURSOR);
                    with_supervisor(|sup| {
                        if sup.cfg.color_mode_16bit == 0 {
                            sup.cfg.color_mode_16bit = 2;
                        }
                        sup.cfg.color_mode_16bit -= 1;
                    });
                }
                Some(OptionsCursor::Musicmode) => {
                    sound_player().play_sound_id(SOUND_MOVE_CURSOR);
                    crate::system::supervisor::stop_audio();
                    with_supervisor(|sup| {
                        if sup.cfg.music_mode as i32 <= MUSIC_MODE_OFF {
                            sup.cfg.music_mode = (MUSIC_MODE_MIDI + 1) as u8;
                        }
                        sup.cfg.music_mode -= 1;
                    });
                    crate::system::supervisor::setup_midi_playback("bgm/th06_01.mid");
                    crate::system::supervisor::play_audio("bgm/th06_01.mid");
                }
                Some(OptionsCursor::Playsounds) => {
                    sound_player().play_sound_id(SOUND_MOVE_CURSOR);
                    with_supervisor(|sup| {
                        if sup.cfg.play_sounds == 0 {
                            sup.cfg.play_sounds = 2;
                        }
                        sup.cfg.play_sounds -= 1;
                    });
                }
                Some(OptionsCursor::Screenmode) => {
                    sound_player().play_sound_id(SOUND_MOVE_CURSOR);
                    if self.windowed == 0 {
                        self.windowed = 2;
                    }
                    self.windowed -= 1;
                    with_supervisor(|s| s.cfg.windowed = self.windowed);
                    #[cfg(feature = "vulkan")]
                    crate::platform::set_fullscreen(self.windowed == 0);
                }
                _ => {}
            }
        }
        if was_pressed(button::TH_BUTTON_MENU | button::TH_BUTTON_BOMB) {
            self.cursor = OptionsCursor::Exit as i32;
            sound_player().play_sound_id(SOUND_MENU_CANCEL);
        }
        if was_pressed_repeating(button::TH_BUTTON_RIGHT) {
            match OptionsCursor::try_from_i32(self.cursor) {
                Some(OptionsCursor::Lifecount) => {
                    sound_player().play_sound_id(SOUND_MOVE_CURSOR);
                    with_supervisor(|sup| {
                        sup.cfg.life_count += 1;
                        if sup.cfg.life_count >= 5 {
                            sup.cfg.life_count = 0;
                        }
                    });
                }
                Some(OptionsCursor::Bombcount) => {
                    sound_player().play_sound_id(SOUND_MOVE_CURSOR);
                    with_supervisor(|sup| {
                        sup.cfg.bomb_count += 1;
                        if sup.cfg.bomb_count >= 4 {
                            sup.cfg.bomb_count = 0;
                        }
                    });
                }
                Some(OptionsCursor::Colormode) => {
                    sound_player().play_sound_id(SOUND_MOVE_CURSOR);
                    with_supervisor(|sup| {
                        sup.cfg.color_mode_16bit += 1;
                        if sup.cfg.color_mode_16bit >= 2 {
                            sup.cfg.color_mode_16bit = 0;
                        }
                    });
                }
                Some(OptionsCursor::Musicmode) => {
                    sound_player().play_sound_id(SOUND_MOVE_CURSOR);
                    crate::system::supervisor::stop_audio();
                    with_supervisor(|sup| {
                        sup.cfg.music_mode += 1;
                        if sup.cfg.music_mode as i32 > MUSIC_MODE_MIDI {
                            sup.cfg.music_mode = MUSIC_MODE_OFF as u8;
                        }
                    });
                    crate::system::supervisor::setup_midi_playback("bgm/th06_01.mid");
                    crate::system::supervisor::play_audio("bgm/th06_01.mid");
                }
                Some(OptionsCursor::Playsounds) => {
                    sound_player().play_sound_id(SOUND_MOVE_CURSOR);
                    with_supervisor(|sup| {
                        sup.cfg.play_sounds += 1;
                        if sup.cfg.play_sounds >= 2 {
                            sup.cfg.play_sounds = 0;
                        }
                    });
                }
                Some(OptionsCursor::Screenmode) => {
                    sound_player().play_sound_id(SOUND_MOVE_CURSOR);
                    self.windowed += 1;
                    if self.windowed >= 2 {
                        self.windowed = 0;
                    }
                    with_supervisor(|s| s.cfg.windowed = self.windowed);
                    #[cfg(feature = "vulkan")]
                    crate::platform::set_fullscreen(self.windowed == 0);
                }
                _ => {}
            }
        }
        if was_pressed(button::TH_BUTTON_SELECTMENU) {
            match OptionsCursor::try_from_i32(self.cursor) {
                Some(OptionsCursor::Screenmode) => {
                    sound_player().play_sound_id(SOUND_MOVE_CURSOR);
                    self.windowed = if self.windowed == 0 { 1 } else { 0 };
                    with_supervisor(|s| s.cfg.windowed = self.windowed);
                    #[cfg(feature = "vulkan")]
                    crate::platform::set_fullscreen(self.windowed == 0);
                }
                Some(OptionsCursor::Keyconfig) => {
                    self.game_state = MenuState::Keyconfig as i32;
                    self.state_timer = 0;
                    set_all_interrupts(self, 5);
                    self.cursor = TH_BUTTON_SHOOT_IDX;
                    sound_player().play_sound_id(SOUND_MENU_SELECT);
                    self.control_mapping = game_manager_mapping();
                    clear_mapping_directions();
                }
                Some(OptionsCursor::Setdefault) => {
                    crate::system::supervisor::stop_audio();
                    with_supervisor(|sup| {
                        sup.cfg.life_count = shims::DEFAULT_LIFE_COUNT as u8;
                        sup.cfg.bomb_count = shims::DEFAULT_BOMB_COUNT as u8;
                        sup.cfg.music_mode = shims::MUSIC_MODE_WAV as u8;
                        sup.cfg.play_sounds = 1;
                        sup.cfg.default_difficulty = 1;
                        sup.cfg.windowed = 1;
                        sup.cfg.frameskip_config = 0;
                    });
                    self.windowed = 1;
                    #[cfg(feature = "vulkan")]
                    {
                        crate::platform::set_fullscreen(false);
                        crate::platform::reset_default_keys();
                    }
                    crate::system::supervisor::setup_midi_playback("bgm/th06_01.mid");
                    crate::system::supervisor::play_audio("bgm/th06_01.mid");
                }
                Some(OptionsCursor::Exit) => {
                    self.game_state = MenuState::MainMenu as i32;
                    self.state_timer = 0;
                    set_all_interrupts(self, 2);
                    self.cursor = TitleScreenCursor::Option as i32;
                    sound_player().play_sound_id(SOUND_MENU_CANCEL);
                    let should_exit = with_supervisor(|sup| {
                        if self.color_mode_16bit != sup.cfg.color_mode_16bit
                            || self.frameskip_config != sup.cfg.frameskip_config
                        {
                            sup.cfg.frameskip_config = self.frameskip_config;
                            sup.cfg.windowed = self.windowed;
                            sup.cur_state = SUPERVISOR_STATE_EXITERROR;
                            true
                        } else {
                            false
                        }
                    });
                    if should_exit {
                        return TRUE;
                    }
                }
                _ => {}
            }
        }
        FALSE
    }

    /// `ChoosePracticeLevel`
    pub fn DrawPracticeScores(&mut self) -> ZunResult {
        if self.game_state != MenuState::PracticeLvlSelect as i32 {
            return ZunResult::ZunSuccess;
        }
        let mut text_pos = D3DXVECTOR3::new(320.0, 200.0, 0.0);
        let alpha = if self.state_timer < 30 {
            crate::core::ramp_up(255.0, self.state_timer as f32, 30.0) as u32
        } else {
            255
        };
        let (reached, scores) = with_game_manager(|gm| {
            let shot = gm.current_shottype() as usize;
            let diff = gm.difficulty as usize;
            let mut reached = gm.clrd[shot].stages_cleared[diff].min(6) as i32;
            if gm.difficulty == 0 && reached == 6 {
                reached = 5;
            }
            let mut scores = [0i32; 6];
            for i in 0..reached as usize {
                scores[i] = gm.pscr[shot][i][diff].score;
            }
            (reached, scores)
        });
        for i in 0..reached {
            ascii_manager().set_color(if i == self.cursor {
                color_set_alpha(0x00c0_f0f0, alpha)
            } else {
                color_set_alpha(0x0080_c0c0, alpha >> 1)
            });
            ascii_manager().add_format_text(
                &text_pos,
                "STAGE %d  %.9d",
                &[FormatArg::Int(i + 1), FormatArg::Int(scores[i as usize])],
            );
            text_pos.y += 24.0;
        }
        ascii_manager().set_color(COLOR_WHITE);
        ZunResult::ZunSuccess
    }
}

/// Gensokyo-era method names kept as compatibility aliases.
impl MainMenu {
    pub fn begin_startup(&mut self) -> ZunResult {
        self.StartTitle()
    }

    pub fn weird_second_input_check(&mut self) -> BOOL {
        self.WaitForKey()
    }

    pub fn draw_start_menu(&mut self) -> ZunResult {
        self.UpdateTitleMenu()
    }

    pub fn replay_handling(&mut self) -> BOOL {
        self.UpdateReplayMenu()
    }

    pub fn draw_replay_menu(&mut self) -> ZunResult {
        self.DrawReplayMenu()
    }

    pub fn color_menu_item(
        &mut self,
        vm_index: usize,
        item: i32,
        sub_item: i32,
        sub_selected: i32,
    ) {
        self.HighlightOption(vm_index, item, sub_item, sub_selected);
    }

    pub fn on_update_options_menu(&mut self) -> BOOL {
        self.UpdateOptions()
    }

    pub fn choose_practice_level(&mut self) -> ZunResult {
        self.DrawPracticeScores()
    }
}

// Keyconfig needs a copy of `g_ControllerMapping` / `g_GameManager` globals
// that live outside the mirrored structs; they are kept in the shim globals.
fn game_manager_mapping() -> ControllerMapping {
    shims::controller_mapping()
}

fn clear_mapping_directions() {
    shims::with_controller_mapping(|mapping| {
        mapping.up_button = crate::core::INVALID_BUTTON;
        mapping.down_button = crate::core::INVALID_BUTTON;
    });
}

impl OptionsCursor {
    fn try_from_i32(value: i32) -> Option<Self> {
        let all: [OptionsCursor; 9] = [
            Self::Lifecount,
            Self::Bombcount,
            Self::Colormode,
            Self::Musicmode,
            Self::Playsounds,
            Self::Screenmode,
            Self::Setdefault,
            Self::Keyconfig,
            Self::Exit,
        ];
        all.into_iter().find(|state| *state as i32 == value)
    }
}

impl TitleScreenCursor {
    fn try_from_i32(value: i32) -> Option<Self> {
        let all: [TitleScreenCursor; 8] = [
            Self::Start,
            Self::ExtraStart,
            Self::PracticeStart,
            Self::Replay,
            Self::Score,
            Self::MusicRoom,
            Self::Option,
            Self::Quit,
        ];
        all.into_iter().find(|state| *state as i32 == value)
    }
}

// ---------------------------------------------------------------------------
// MainMenu_OnUpdate and its sub-states.
// ---------------------------------------------------------------------------

fn refresh_rate_calculation(menu: &mut MainMenu) {
    if menu.time_related_arr_size >= 16 {
        return;
    }
    time_begin_period(1);
    if menu.last_frame_time == 0 {
        menu.last_frame_time = time_get_time();
    }
    let time = time_get_time();
    time_end_period(1);
    menu.frame_count_for_refresh_rate_calc += 1;
    let delta_time = time.wrapping_sub(menu.last_frame_time) as i32;
    if delta_time >= 700 {
        menu.last_frame_time = time;
        menu.frame_count_for_refresh_rate_calc = 0;
    } else if delta_time >= 500 {
        let frames = refresh_rate_sample(menu.frame_count_for_refresh_rate_calc, delta_time);
        if frames >= 57.0 {
            menu.time_related_arr[menu.time_related_arr_size as usize] = frames;
            menu.time_related_arr_size += 1;
        }
        menu.last_frame_time = time;
        menu.frame_count_for_refresh_rate_calc = 0;
    }
}

/// `deltaTimeAsFrames` from `MainMenu_OnUpdate`: frames counted over
/// `delta_time` milliseconds, converted to frames per second.
fn refresh_rate_sample(frame_count: i32, delta_time: i32) -> f32 {
    frame_count as f32 * 1000.0 / delta_time as f32
}

thread_local! {
    static KEY_REBIND_ROW: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

fn keyconfig_case(menu: &mut MainMenu) {
    let rebinding = KEY_REBIND_ROW.with(|c| c.get());
    if rebinding.is_none() {
        MoveMenuCursor(menu, KEY_CONFIG_BUTTON_COUNT as i32 + 2);
    }
    let mut vm_index = 34usize;
    for i in 0..KEY_CONFIG_BUTTON_COUNT + 2 {
        HighlightMenuEntry(
            &mut menu.vms[vm_index],
            i as i32,
            menu.cursor,
            menu.selected_color,
            menu.unselected_color,
            MENU_KEY_CONFIG_HIGHLIGHT_OFFSET,
        );
        vm_index += 1;
    }
    // Hide the legacy DirectInput joystick numeric sprites (`00`) when running
    // with the native Wayland keyboard backend and render live key labels
    // beside each row instead.
    #[cfg(feature = "vulkan")]
    {
        for _ in 0..KEY_CONFIG_BUTTON_COUNT * 3 {
            menu.vms[vm_index].base.flags.set_is_visible_override(false);
            vm_index += 1;
        }
        let ascii = ascii_manager();
        for i in 0..KEY_CONFIG_BUTTON_COUNT {
            let row_y = menu.vms[34 + i].pos.y;
            let pos = D3DXVECTOR3::new(360.0, row_y + 2.0, 0.0);
            let label = if rebinding == Some(i) {
                "PRESS KEY...".to_owned()
            } else {
                crate::platform::primary_key_label(i)
            };
            let color = if rebinding == Some(i) {
                crate::core::COLOR_PASTEL_YELLOW
            } else if i as i32 == menu.cursor {
                COLOR_WHITE
            } else {
                0xffb0_b0b0
            };
            ascii.set_color(color);
            ascii.add_string(&pos, label.as_bytes());
        }
        ascii.set_color(COLOR_WHITE);

        if let Some(row) = rebinding {
            if let Some(code) = crate::platform::poll_captured_key() {
                if code != winit::keyboard::KeyCode::Escape {
                    crate::platform::set_primary_key(row, code);
                    sound_player().play_sound_id(SOUND_MENU_SELECT);
                } else {
                    sound_player().play_sound_id(SOUND_MENU_CANCEL);
                }
                KEY_REBIND_ROW.with(|c| c.set(None));
            }
            return;
        }
    }
    #[cfg(not(feature = "vulkan"))]
    {
        let m = &menu.control_mapping;
        let buttons: [ControllerButton; KEY_CONFIG_BUTTON_COUNT] = [
            m.shoot_button,
            m.bomb_button,
            m.focus_button,
            m.menu_button,
            m.up_button,
            m.down_button,
            m.left_button,
            m.right_button,
            m.skip_button,
        ];
        for (i, &button) in buttons.iter().enumerate() {
            if is_invalid_button(button) {
                menu.vms[vm_index].base.flags.set_is_visible_override(false);
                vm_index += 1;
                continue;
            }
            menu.vms[vm_index].base.flags.set_is_visible_override(true);
            HighlightMenuEntry(
                &mut menu.vms[vm_index],
                i as i32,
                menu.cursor,
                menu.selected_color,
                menu.unselected_color,
                MENU_KEY_CONFIG_HIGHLIGHT_OFFSET,
            );
            vm_index += 1;
        }
        for i in 0..KEY_CONFIG_BUTTON_COUNT * 2 {
            if is_invalid_button(buttons[i / 2]) {
                menu.vms[vm_index].base.flags.set_is_visible_override(false);
                vm_index += 1;
                continue;
            }
            menu.vms[vm_index].base.flags.set_is_visible_override(true);
            let mapping = buttons[i / 2];
            if i % 2 == 0 {
                anm_manager().set_sprite(
                    &mut menu.vms[vm_index],
                    mapping as i32 / 10 + ANM_SPRITE_TITLE01_START,
                );
            } else {
                anm_manager().set_sprite(
                    &mut menu.vms[vm_index],
                    mapping as i32 % 10 + ANM_SPRITE_TITLE01_START,
                );
            }
            menu.vms[vm_index].base_sprite_id = menu.vms[vm_index].sprite_id;
            HighlightMenuEntry(
                &mut menu.vms[vm_index],
                (i / 2) as i32,
                menu.cursor,
                menu.selected_color,
                menu.unselected_color,
                MENU_VM_COUNT as i32,
            );
            vm_index += 1;
        }
    }
    let mut last_joystick_input = shims::last_joystick_input();

    if menu.state_timer >= 32 {
        let controller_data = controller_get_state();
        let mut idx = 0usize;
        while idx < 32 {
            if controller_data[idx] & 0x80 != 0 {
                break;
            }
            idx += 1;
        }
        if idx < 32 && last_joystick_input != idx as ControllerButton {
            sound_player().play_sound_id(SOUND_MENU_SELECT);
            let button_pressed = idx as ControllerButton;
            match menu.cursor {
                c if c == TH_BUTTON_SHOOT_IDX => {
                    let old = menu.control_mapping.shoot_button;
                    ReassignButton(menu, button_pressed, old, TRUE);
                    menu.control_mapping.shoot_button = button_pressed;
                }
                c if c == TH_BUTTON_BOMB_IDX => {
                    let old = menu.control_mapping.bomb_button;
                    ReassignButton(menu, button_pressed, old, FALSE);
                    menu.control_mapping.bomb_button = button_pressed;
                }
                c if c == TH_BUTTON_FOCUS_IDX => {
                    let old = menu.control_mapping.focus_button;
                    ReassignButton(menu, button_pressed, old, TRUE);
                    menu.control_mapping.focus_button = button_pressed;
                }
                c if c == TH_BUTTON_MENU_IDX => {
                    let old = menu.control_mapping.menu_button;
                    ReassignButton(menu, button_pressed, old, FALSE);
                    menu.control_mapping.menu_button = button_pressed;
                }
                c if c == TH_BUTTON_UP_IDX => {
                    let old = menu.control_mapping.up_button;
                    ReassignButton(menu, button_pressed, old, FALSE);
                    menu.control_mapping.up_button = button_pressed;
                }
                c if c == TH_BUTTON_DOWN_IDX => {
                    let old = menu.control_mapping.down_button;
                    ReassignButton(menu, button_pressed, old, FALSE);
                    menu.control_mapping.down_button = button_pressed;
                }
                c if c == TH_BUTTON_LEFT_IDX => {
                    let old = menu.control_mapping.left_button;
                    ReassignButton(menu, button_pressed, old, FALSE);
                    menu.control_mapping.left_button = button_pressed;
                }
                c if c == TH_BUTTON_RIGHT_IDX => {
                    let old = menu.control_mapping.right_button;
                    ReassignButton(menu, button_pressed, old, FALSE);
                    menu.control_mapping.right_button = button_pressed;
                }
                c if c == TH_BUTTON_SKIP_IDX => {
                    let old = menu.control_mapping.skip_button;
                    ReassignButton(menu, button_pressed, old, FALSE);
                    menu.control_mapping.skip_button = button_pressed;
                }
                _ => {}
            }
        }
        last_joystick_input = idx as ControllerButton;
        shims::set_last_joystick_input(last_joystick_input);
        if was_pressed(button::TH_BUTTON_RETURNMENU) {
            #[cfg(feature = "vulkan")]
            crate::platform::cancel_key_capture();
            KEY_REBIND_ROW.with(|c| c.set(None));
            menu.game_state = MenuState::Options as i32;
            menu.state_timer = 0;
            set_all_interrupts(menu, 3);
            menu.cursor = OptionsCursor::Keyconfig as i32;
            sound_player().play_sound_id(SOUND_MENU_CANCEL);
            shims::set_controller_mapping(menu.control_mapping);
            with_supervisor(|s| s.cfg.controller_mapping = menu.control_mapping);
            return;
        }
        if was_pressed(button::TH_BUTTON_SELECTMENU) {
            match menu.cursor {
                #[cfg(feature = "vulkan")]
                c if (0..KEY_CONFIG_BUTTON_COUNT as i32).contains(&c) => {
                    KEY_REBIND_ROW.with(|cell| cell.set(Some(c as usize)));
                    crate::platform::begin_key_capture();
                    sound_player().play_sound_id(SOUND_MENU_SELECT);
                }
                c if c == KEY_CONFIG_BUTTON_COUNT as i32 => {
                    sound_player().play_sound_id(SOUND_MENU_SELECT);
                    #[cfg(feature = "vulkan")]
                    crate::platform::reset_default_keys();
                    menu.control_mapping = crate::system::controller::default_xbox_mapping();
                }
                c if c == KEY_CONFIG_BUTTON_COUNT as i32 + 1 => {
                    menu.game_state = MenuState::Options as i32;
                    menu.state_timer = 0;
                    set_all_interrupts(menu, 3);
                    menu.cursor = OptionsCursor::Keyconfig as i32;
                    sound_player().play_sound_id(SOUND_MENU_CANCEL);
                    shims::set_controller_mapping(menu.control_mapping);
                    with_supervisor(|s| s.cfg.controller_mapping = menu.control_mapping);
                }
                _ => {}
            }
        }
    }
}

fn difficulty_select_case(menu: &mut MainMenu) {
    let extra = with_game_manager(|gm| gm.difficulty >= 4);
    let hw_blend_disabled = with_supervisor(|s| s.is_hardware_blending_disabled() != FALSE);
    let mut vm_index = MENU_VMS_DIFFICULTY_SELECT;
    if !extra {
        MoveMenuCursor(menu, 4);
        for i in 0..4 {
            let vm = &mut menu.vms[vm_index];
            if i != menu.cursor {
                vm.color = if !hw_blend_disabled {
                    0x6000_0000
                } else {
                    0x60ff_ffff
                };
                vm.offset = D3DXVECTOR3::new(0.0, 0.0, 0.0);
                vm.base.color_interp_duration = 0;
            } else {
                vm.color = if !hw_blend_disabled {
                    COLOR_BLACK
                } else {
                    COLOR_WHITE
                };
                vm.offset = D3DXVECTOR3::new(-6.0, -6.0, 0.0);
            }
            vm_index += 1;
        }
        menu.vms[vm_index].base.flags.set_is_visible_override(false);
    } else {
        for _ in 0..4 {
            menu.vms[vm_index].base.flags.set_is_visible_override(false);
            vm_index += 1;
        }
        let vm = &mut menu.vms[vm_index];
        vm.color = if !hw_blend_disabled {
            COLOR_BLACK
        } else {
            COLOR_WHITE
        };
        vm.offset = D3DXVECTOR3::new(-6.0, -6.0, 0.0);
    }
    if was_pressed(button::TH_BUTTON_RETURNMENU) {
        menu.game_state = MenuState::CharacterLoad as i32;
        menu.state_timer = 0;
        set_all_interrupts(menu, 4);
        sound_player().play_sound_id(SOUND_MENU_CANCEL);
        if !extra {
            with_supervisor(|s| s.cfg.default_difficulty = menu.cursor as u8);
            menu.cursor = if with_game_manager(|gm| gm.is_in_practice_mode == 0) {
                TitleScreenCursor::Start as i32
            } else {
                TitleScreenCursor::PracticeStart as i32
            };
        } else {
            menu.cursor = TitleScreenCursor::ExtraStart as i32;
        }
        return;
    }
    if was_pressed(button::TH_BUTTON_SELECTMENU) {
        menu.game_state = MenuState::CharacterSelect as i32;
        menu.state_timer = 0;
        set_all_interrupts(menu, 7);
        sound_player().play_sound_id(SOUND_MENU_SELECT);
        let difficulty = if !extra {
            menu.vms[MENU_VMS_DIFFICULTY_SELECT + menu.cursor as usize].pending_interrupt = 8;
            let chosen = menu.cursor;
            with_game_manager(|gm| {
                gm.difficulty = chosen;
                menu.cursor = gm.character as i32;
                gm.difficulty
            })
        } else {
            menu.vms[MENU_VMS_DIFFICULTY_SELECT + 4].pending_interrupt = 8;
            with_game_manager(|gm| {
                gm.difficulty = 4;
                let character = gm.character as i32;
                menu.cursor = if gm.has_extra_unlocked(character, 0)
                    || gm.has_extra_unlocked(character, 1)
                {
                    character
                } else {
                    1 - character
                };
                gm.difficulty
            })
        };
        with_supervisor(|s| s.cfg.default_difficulty = difficulty as u8);
        let mut vm_index = MENU_VMS_CHARACTER_SELECT;
        for i in 0..2 {
            if i != menu.cursor {
                menu.vms[vm_index].pending_interrupt = 0;
                menu.vms[vm_index + 1].pending_interrupt = 0;
            }
            vm_index += 2;
        }
    }
}

fn character_select_case(menu: &mut MainMenu) {
    if menu.state_timer < 30 {
        return;
    }
    'here: {
        if was_pressed_repeating(button::TH_BUTTON_LEFT) {
            menu.cursor += 1;
            if menu.cursor >= 2 {
                menu.cursor -= 2;
            }
            let locked = with_game_manager(|gm| {
                gm.difficulty == 4
                    && !gm.has_extra_unlocked(menu.cursor, 0)
                    && !gm.has_extra_unlocked(menu.cursor, 1)
            });
            if locked {
                menu.cursor -= 1;
                if menu.cursor < 0 {
                    menu.cursor += 2;
                }
                break 'here;
            }
            sound_player().play_sound_id(SOUND_MOVE_CURSOR);
            let mut vm_index = MENU_VMS_CHARACTER_SELECT;
            for i in 0..2 {
                let interrupt = if i == menu.cursor { 9 } else { 12 };
                menu.vms[vm_index].pending_interrupt = interrupt;
                menu.vms[vm_index + 1].pending_interrupt = interrupt;
                vm_index += 2;
            }
        }
        if was_pressed_repeating(button::TH_BUTTON_RIGHT) {
            menu.cursor -= 1;
            if menu.cursor < 0 {
                menu.cursor += 2;
            }
            let locked = with_game_manager(|gm| {
                gm.difficulty == 4
                    && !gm.has_extra_unlocked(menu.cursor, 0)
                    && !gm.has_extra_unlocked(menu.cursor, 1)
            });
            if locked {
                menu.cursor += 1;
                if menu.cursor >= 2 {
                    menu.cursor -= 2;
                }
                break 'here;
            }
            sound_player().play_sound_id(SOUND_MOVE_CURSOR);
            let mut vm_index = MENU_VMS_CHARACTER_SELECT;
            for i in 0..2 {
                let interrupt = if i == menu.cursor { 10 } else { 11 };
                menu.vms[vm_index].pending_interrupt = interrupt;
                menu.vms[vm_index + 1].pending_interrupt = interrupt;
                vm_index += 2;
            }
        }
    }
    if was_pressed(button::TH_BUTTON_RETURNMENU) {
        menu.game_state = MenuState::DifficultySelect as i32;
        menu.state_timer = 0;
        let extra = with_game_manager(|gm| gm.difficulty >= 4);
        set_all_interrupts(menu, if extra { 18 } else { 6 });
        menu.cursor = if extra {
            0
        } else {
            with_supervisor(|s| s.cfg.default_difficulty as i32)
        };
        sound_player().play_sound_id(SOUND_MENU_CANCEL);
        return;
    }
    if was_pressed(button::TH_BUTTON_SELECTMENU) {
        menu.game_state = MenuState::ShotSelect as i32;
        menu.state_timer = 0;
        set_all_interrupts(menu, 13);
        let difficulty = with_game_manager(|gm| gm.difficulty);
        menu.vms[MENU_VMS_DIFFICULTY_SELECT + difficulty as usize].pending_interrupt = 0;
        let mut vm_index = MENU_VMS_CHARACTER_SELECT;
        for i in 0..2 {
            if i != menu.cursor {
                menu.vms[vm_index].pending_interrupt = 0;
                menu.vms[vm_index + 1].pending_interrupt = 0;
            }
            vm_index += 2;
        }
        let mut vm_index = MENU_VMS_SHOTTYPE_SELECT;
        for i in 0..2 {
            if i != menu.cursor {
                menu.vms[vm_index].pending_interrupt = 0;
                menu.vms[vm_index + 1].pending_interrupt = 0;
            }
            vm_index += 2;
        }
        with_game_manager(|gm| {
            gm.character = menu.cursor as u8;
            if gm.difficulty < 4 {
                menu.cursor = gm.shot_type as i32;
            } else {
                let character = gm.character as i32;
                let shot = gm.shot_type as i32;
                menu.cursor = if gm.has_extra_unlocked(character, shot) {
                    shot
                } else {
                    1 - shot
                };
            }
        });
        sound_player().play_sound_id(SOUND_MENU_SELECT);
    }
}

fn shot_select_case(menu: &mut MainMenu) -> ChainCallbackResult {
    MoveMenuCursor(menu, 2);
    let character = with_game_manager(|gm| {
        if gm.difficulty == 4 && !gm.has_extra_unlocked(gm.character as i32, menu.cursor) {
            menu.cursor = 1 - menu.cursor;
        }
        gm.character as usize
    });
    let hw_blend_disabled = with_supervisor(|s| s.is_hardware_blending_disabled() != FALSE);
    let mut vm_index = MENU_VMS_SHOTTYPE_SELECT;
    for _ in 0..2 {
        menu.vms[vm_index + 1].base.flags.set_color_op_bit(true);
        vm_index += 2;
    }
    vm_index = MENU_VMS_SHOTTYPE_SELECT + character * 2;
    for i in 0..2 {
        let vm = &mut menu.vms[vm_index];
        vm.base.flags.set_color_op_bit(true);
        vm.base.flags.set_is_visible(true);
        if i != menu.cursor {
            vm.color = if !hw_blend_disabled {
                0xa000_0000
            } else {
                0xa0d0_d0d0
            };
            vm.offset = D3DXVECTOR3::new(0.0, 0.0, 0.0);
        } else {
            vm.color = if !hw_blend_disabled {
                0xff20_2020
            } else {
                COLOR_WHITE
            };
            vm.offset = D3DXVECTOR3::new(-6.0, -6.0, 0.0);
        }
        vm_index += 1;
    }
    if menu.state_timer < 30 {
        return ChainCallbackResult::Continue;
    }
    if was_pressed(button::TH_BUTTON_RETURNMENU) {
        menu.game_state = MenuState::CharacterSelect as i32;
        menu.state_timer = 0;
        set_all_interrupts(menu, 7);
        let (character, difficulty) = with_game_manager(|gm| {
            gm.shot_type = menu.cursor as u8;
            (gm.character as i32, gm.difficulty as usize)
        });
        let mut vm_index = MENU_VMS_SHOTTYPE_SELECT;
        for i in 0..2 {
            if i != character {
                menu.vms[vm_index].pending_interrupt = 0;
                menu.vms[vm_index + 1].pending_interrupt = 0;
            }
            vm_index += 2;
        }
        menu.vms[MENU_VMS_DIFFICULTY_SELECT + difficulty].pending_interrupt = 0;
        sound_player().play_sound_id(SOUND_MENU_CANCEL);
        menu.cursor = character;
        let mut vm_index = MENU_VMS_CHARACTER_SELECT;
        for i in 0..2 {
            if i != menu.cursor {
                menu.vms[vm_index].pending_interrupt = 0;
                menu.vms[vm_index + 1].pending_interrupt = 0;
            }
            vm_index += 2;
        }
        return ChainCallbackResult::Continue;
    }
    if was_pressed(button::TH_BUTTON_SELECTMENU) {
        let start_now = with_game_manager(|gm| {
            gm.shot_type = menu.cursor as u8;
            if gm.is_in_practice_mode == 0 {
                // `currentStage` is a 0-based index: `GameManager::AddedCallback`
                // increments it before `STAGE_INDEX`-style indexing.
                gm.current_stage = if gm.difficulty < 4 { 0 } else { 6 };
                true
            } else {
                false
            }
        });
        if start_now {
            // `goto something:` in C++.
            return start_gameplay(menu);
        }
        menu.game_state = MenuState::PracticeLvlSelect as i32;
        menu.state_timer = 0;
        set_all_interrupts(menu, 19);
        let (difficulty, character, cursor_backup, stages) = with_game_manager(|gm| {
            let shot = gm.current_shottype() as usize;
            let mut stages = gm.clrd[shot].stages_cleared[gm.difficulty as usize].min(6) as i32;
            if gm.difficulty == 0 && stages == 6 {
                stages = 5;
            }
            (
                gm.difficulty as usize,
                gm.character as i32,
                gm.menu_cursor_backup as i32,
                stages,
            )
        });
        menu.vms[MENU_VMS_DIFFICULTY_SELECT + difficulty].pending_interrupt = 0;
        let mut vm_index = MENU_VMS_CHARACTER_SELECT;
        for i in 0..2 {
            if i != character {
                menu.vms[vm_index].pending_interrupt = 0;
                menu.vms[vm_index + 1].pending_interrupt = 0;
            }
            vm_index += 2;
        }
        let mut vm_index = MENU_VMS_SHOTTYPE_SELECT;
        for i in 0..2 {
            if i != character {
                menu.vms[vm_index].pending_interrupt = 0;
                menu.vms[vm_index + 1].pending_interrupt = 0;
            }
            vm_index += 2;
        }
        menu.cursor = cursor_backup;
        if menu.cursor >= stages {
            menu.cursor = 0;
        }
    }
    ChainCallbackResult::Continue
}

fn practice_level_case(menu: &mut MainMenu) -> ChainCallbackResult {
    let chosen = with_game_manager(|gm| {
        let shot = gm.current_shottype() as usize;
        let mut chosen = gm.clrd[shot].stages_cleared[gm.difficulty as usize].min(6) as i32;
        if gm.difficulty == 0 && chosen == 6 {
            chosen = 5;
        }
        chosen
    });
    MoveMenuCursor(menu, chosen);
    if menu.state_timer < 30 {
        return ChainCallbackResult::Continue;
    }
    if was_pressed(button::TH_BUTTON_RETURNMENU) {
        menu.game_state = MenuState::ShotSelect as i32;
        menu.state_timer = 0;
        set_all_interrupts(menu, 13);
        let (difficulty, character, shot_type) =
            with_game_manager(|gm| (gm.difficulty as usize, gm.character as i32, gm.shot_type as i32));
        menu.vms[MENU_VMS_DIFFICULTY_SELECT + difficulty].pending_interrupt = 0;
        let mut vm_index = MENU_VMS_CHARACTER_SELECT;
        for i in 0..2 {
            if i != character {
                menu.vms[vm_index].pending_interrupt = 0;
                menu.vms[vm_index + 1].pending_interrupt = 0;
            }
            vm_index += 2;
        }
        let mut vm_index = MENU_VMS_SHOTTYPE_SELECT;
        for i in 0..2 {
            if i != character {
                menu.vms[vm_index].pending_interrupt = 0;
                menu.vms[vm_index + 1].pending_interrupt = 0;
            }
            vm_index += 2;
        }
        menu.cursor = shot_type;
        sound_player().play_sound_id(SOUND_MENU_SELECT);
        return ChainCallbackResult::Continue;
    }
    if was_pressed(button::TH_BUTTON_SELECTMENU) {
        with_game_manager(|gm| {
            gm.current_stage = menu.cursor;
            gm.menu_cursor_backup = menu.cursor as u32;
        });
        return start_gameplay(menu);
    }
    ChainCallbackResult::Continue
}

fn OnUpdate(menu: &mut MainMenu) -> ChainCallbackResult {
    refresh_rate_calculation(menu);
    match MenuState::try_from_i32(menu.game_state) {
        Some(MenuState::Startup) => {
            if menu.StartTitle() == ZunResult::ZunError {
                return ChainCallbackResult::ContinueAndRemoveJob;
            }
            // C++ falls through into PRE_INPUT; the demo branch returns
            // ContinueAndRemoveJob directly.
            if pre_input_case(menu) {
                return ChainCallbackResult::ContinueAndRemoveJob;
            }
        }
        Some(MenuState::PreInput) => {
            if pre_input_case(menu) {
                return ChainCallbackResult::ContinueAndRemoveJob;
            }
        }
        Some(MenuState::MainMenu) => {
            let _ = menu.UpdateTitleMenu();
            if is_pressed(button::TH_BUTTON_ANY) {
                menu.idle_frames = 0;
            }
            menu.idle_frames += 1;
            if menu.idle_frames >= TITLE_SCREEN_DEMO_DELAY {
                start_demo_replay();
                return ChainCallbackResult::ContinueAndRemoveJob;
            }
        }
        Some(
            MenuState::ReplayLoad
            | MenuState::ReplayAnim
            | MenuState::ReplayUnload
            | MenuState::ReplaySelect,
        ) => {
            if menu.UpdateReplayMenu() != FALSE {
                return ChainCallbackResult::ContinueAndRemoveJob;
            }
        }
        Some(MenuState::Options) => {
            if menu.UpdateOptions() != FALSE {
                return ChainCallbackResult::ContinueAndRemoveJob;
            }
        }
        Some(MenuState::Keyconfig) => keyconfig_case(menu),
        Some(MenuState::DifficultyLoad) => {
            if menu.state_timer == 60 {
                if !LoadSelectResources(menu) {
                    log_error(TH_ERR_MAINMENU_LOAD_SELECT_SCREEN_FAILED);
                    with_supervisor(|s| s.cur_state = SUPERVISOR_STATE_EXITSUCCESS);
                    return ChainCallbackResult::ContinueAndRemoveJob;
                }
                menu.game_state = MenuState::DifficultySelect as i32;
                menu.minimum_opacity = 0;
                menu.frames_inactive = menu.frames_active;
                menu.frames_active = 0;
                if with_game_manager(|gm| gm.difficulty < 4) {
                    set_all_interrupts(menu, 6);
                    menu.cursor = with_supervisor(|s| s.cfg.default_difficulty as i32);
                } else {
                    set_all_interrupts(menu, 18);
                    menu.cursor = 0;
                }
            } else {
                return finish_update(menu);
            }
            // C++ falls through into CHARACTER_LOAD (a no-op here).
            if menu.state_timer == 36 {
                menu.game_state = MenuState::Startup as i32;
                menu.state_timer = 0;
            }
        }
        Some(MenuState::CharacterLoad) => {
            if menu.state_timer == 36 {
                menu.game_state = MenuState::Startup as i32;
                menu.state_timer = 0;
            }
        }
        Some(MenuState::DifficultySelect) => difficulty_select_case(menu),
        Some(MenuState::CharacterSelect) => character_select_case(menu),
        Some(MenuState::ShotSelect) => {
            if shot_select_case(menu) == ChainCallbackResult::ContinueAndRemoveJob {
                return ChainCallbackResult::ContinueAndRemoveJob;
            }
        }
        Some(MenuState::PracticeLvlSelect) => {
            if practice_level_case(menu) == ChainCallbackResult::ContinueAndRemoveJob {
                return ChainCallbackResult::ContinueAndRemoveJob;
            }
        }
        Some(MenuState::Quit) => {
            if menu.state_timer >= 60 {
                with_supervisor(|s| s.cur_state = SUPERVISOR_STATE_EXITSUCCESS);
                return ChainCallbackResult::ContinueAndRemoveJob;
            }
        }
        Some(MenuState::Score) => {
            if menu.state_timer >= 60 {
                with_supervisor(|s| s.cur_state = SUPERVISOR_STATE_RESULTSCREEN);
                return ChainCallbackResult::ContinueAndRemoveJob;
            }
        }
        Some(MenuState::MusicRoom) if menu.state_timer >= 60 => {
            with_supervisor(|s| s.cur_state = SUPERVISOR_STATE_MUSICROOM);
            return ChainCallbackResult::ContinueAndRemoveJob;
        }
        _ => {}
    }
    finish_update(menu)
}

fn finish_update(menu: &mut MainMenu) -> ChainCallbackResult {
    menu.state_timer += 1;
    for i in 0..menu.vms.len() {
        if anm_manager().should_draw(&menu.vms[i]) != FALSE {
            let _ = anm_manager().run_anm(&mut menu.vms[i]);
        }
    }
    ChainCallbackResult::Continue
}

/// The demo-replay branch shared by PRE_INPUT and MAIN_MENU (1.02g+).
fn start_demo_replay() {
    with_game_manager(|gm| {
        gm.is_in_replay = TRUE;
        gm.demo_mode = 1;
        gm.demo_frames = 0;
        gm.set_replay_path("data/demo/demo00.rpy");
        // `STAGE_INDEX(Stage4)`; `AddedCallback` increments this to stage 4.
        gm.current_stage = 3;
        gm.difficulty = 3;
    });
    with_supervisor(|s| {
        s.framerate_multiplier = 1.0;
        s.cur_state = SUPERVISOR_STATE_GAMEMANAGER;
    });
}

fn pre_input_case(menu: &mut MainMenu) -> bool {
    menu.idle_frames += 1;
    if is_pressed(button::TH_BUTTON_ANY) {
        menu.idle_frames = 0;
    }
    if menu.idle_frames >= TITLE_SCREEN_DEMO_DELAY {
        start_demo_replay();
        return true;
    }
    if menu.WaitForKey() != FALSE {
        return false;
    }
    menu.idle_frames = 0;
    let _ = menu.UpdateTitleMenu();
    if is_pressed(button::TH_BUTTON_ANY) {
        menu.idle_frames = 0;
    }
    menu.idle_frames += 1;
    if menu.idle_frames >= TITLE_SCREEN_DEMO_DELAY {
        start_demo_replay();
        return true;
    }
    false
}

// ---------------------------------------------------------------------------
// ANM loading helpers and draw chain.
// ---------------------------------------------------------------------------

fn set_new_script(vm: &mut AnmVm, script: i32) {
    anm_manager().set_new_script(vm, script);
}

fn initialize_menu_vm(vm: &mut AnmVm, script: i32) {
    set_new_script(vm, script);
    vm.base.flags.set_is_visible(false);
    vm.base.flags.set_color_op_bit(true);
    vm.color = if with_supervisor(|s| s.is_hardware_blending_disabled() == FALSE) {
        COLOR_BLACK
    } else {
        COLOR_WHITE
    };
    vm.offset = D3DXVECTOR3::new(0.0, 0.0, 0.0);
    vm.base_sprite_id = vm.sprite_id;
    vm.base.flags.set_z_write_disable(true);
}

/// `LoadTitleAnm`
pub fn LoadTitleResources(menu: &mut MainMenu) -> bool {
    with_supervisor(|s| s.load_pbg3(TL_PBG3_INDEX, TH_TL_DAT_FILE));
    let start = AnmFileIdx::AnmFileSelect01 as i32;
    let end = AnmFileIdx::AnmFileReplay as i32;
    for i in start..=end {
        anm_manager().unload_anm(i);
    }
    let anm = anm_manager();
    if anm.load_anm(
        AnmFileIdx::AnmFileTitle01 as i32,
        "data/title01.anm",
        ANM_OFFSET_TITLE01,
    ) != ZunResult::ZunSuccess
    {
        return false;
    }
    if anm.load_anm(
        AnmFileIdx::AnmFileTitle02 as i32,
        "data/title02.anm",
        ANM_OFFSET_TITLE02,
    ) != ZunResult::ZunSuccess
    {
        return false;
    }
    if anm.load_anm(
        AnmFileIdx::AnmFileTitle03 as i32,
        "data/title03.anm",
        ANM_OFFSET_TITLE03,
    ) != ZunResult::ZunSuccess
    {
        return false;
    }
    if anm.load_anm(
        AnmFileIdx::AnmFileTitle04 as i32,
        "data/title04.anm",
        ANM_OFFSET_TITLE04,
    ) != ZunResult::ZunSuccess
    {
        return false;
    }
    if anm.load_anm(
        AnmFileIdx::AnmFileTitle01S as i32,
        "data/title01s.anm",
        ANM_OFFSET_TITLE01S,
    ) != ZunResult::ZunSuccess
    {
        return false;
    }
    if anm.load_anm(
        AnmFileIdx::AnmFileTitle04S as i32,
        "data/title04s.anm",
        ANM_OFFSET_TITLE04S,
    ) != ZunResult::ZunSuccess
    {
        return false;
    }
    for (i, vm) in menu.vms[..MENU_VMS_TITLE_COUNT].iter_mut().enumerate() {
        set_new_script(vm, ANM_SCRIPT_TITLE01_START + i as i32);
        vm.base.flags.set_is_visible(false);
        vm.base_sprite_id = vm.sprite_id;
        vm.base.flags.set_z_write_disable(true);
    }
    anm.load_surface(0, "data/title/title00.jpg") == ZunResult::ZunSuccess
}

/// `LoadDiffCharSelect`
pub fn LoadSelectResources(menu: &mut MainMenu) -> bool {
    let anm = anm_manager();
    for i in AnmFileIdx::AnmFileTitle01 as i32..=AnmFileIdx::AnmFileTitle04 as i32 {
        anm.unload_anm(i);
    }
    if anm.load_surface(0, "data/title/select00.jpg") != ZunResult::ZunSuccess {
        return false;
    }
    let archives = [
        (
            AnmFileIdx::AnmFileSelect01,
            "data/select01.anm",
            ANM_OFFSET_SELECT01,
        ),
        (
            AnmFileIdx::AnmFileSelect02,
            "data/select02.anm",
            ANM_OFFSET_SELECT02,
        ),
        (
            AnmFileIdx::AnmFileSelect03,
            "data/select03.anm",
            ANM_OFFSET_SELECT03,
        ),
        (
            AnmFileIdx::AnmFileSelect04,
            "data/select04.anm",
            ANM_OFFSET_SELECT04,
        ),
        (
            AnmFileIdx::AnmFileSelect05,
            "data/select05.anm",
            ANM_OFFSET_SELECT05,
        ),
        (
            AnmFileIdx::AnmFileSlpl00A,
            "data/slpl00a.anm",
            ANM_OFFSET_SLPL00A,
        ),
        (
            AnmFileIdx::AnmFileSlpl00B,
            "data/slpl00b.anm",
            ANM_OFFSET_SLPL00B,
        ),
        (
            AnmFileIdx::AnmFileSlpl01A,
            "data/slpl01a.anm",
            ANM_OFFSET_SLPL01A,
        ),
        (
            AnmFileIdx::AnmFileSlpl01B,
            "data/slpl01b.anm",
            ANM_OFFSET_SLPL01B,
        ),
    ];
    for (file, path, offset) in archives {
        if anm.load_anm(file as i32, path, offset) != ZunResult::ZunSuccess {
            return false;
        }
    }
    for (vm_index, script) in
        (MENU_VMS_TITLE_COUNT..).zip(ANM_SCRIPT_SELECT01_START..=ANM_SCRIPT_SELECT01_END)
    {
        initialize_menu_vm(&mut menu.vms[vm_index], script);
    }
    true
}

/// `LoadReplayMenu`
pub fn LoadReplayMenuResources(menu: &mut MainMenu) -> bool {
    let anm = anm_manager();
    for i in AnmFileIdx::AnmFileTitle01 as i32..=AnmFileIdx::AnmFileTitle04 as i32 {
        anm.unload_anm(i);
    }
    if anm.load_surface(0, "data/title/select00.jpg") != ZunResult::ZunSuccess {
        return false;
    }
    if anm.load_anm(
        AnmFileIdx::AnmFileReplay as i32,
        "data/replay00.anm",
        ANM_OFFSET_REPLAY,
    ) != ZunResult::ZunSuccess
    {
        return false;
    }
    for (vm_index, script) in
        (MENU_VMS_REPLAY..).zip(ANM_SCRIPT_REPLAY_START..=ANM_SCRIPT_REPLAY_END)
    {
        initialize_menu_vm(&mut menu.vms[vm_index], script);
    }
    true
}

fn OnDraw(menu: &mut MainMenu) -> ChainCallbackResult {
    if menu.game_state == MenuState::Startup as i32 {
        return ChainCallbackResult::Continue;
    }
    let anm = anm_manager();
    anm.clear_texture();
    anm.copy_surface_to_back_buffer(0, 0, 0, 0, 0);
    if menu.frames_active != 0 {
        if menu.num_frames_since_active < menu.frames_active as i32 {
            menu.num_frames_since_active += 1;
        }
        let target =
            color_alpha(menu.menu_text_color).wrapping_sub(color_alpha(menu.minimum_opacity));
        let alpha = (target.wrapping_mul(menu.num_frames_since_active as u32)
            / menu.frames_active)
            .wrapping_add(color_alpha(menu.minimum_opacity));
        shims::screen_effect_draw_rect(
            &crate::core::FloatRect {
                left: 0.0,
                top: 0.0,
                right: GAME_WINDOW_WIDTH as f32,
                bottom: GAME_WINDOW_HEIGHT as f32,
            },
            color_set_alpha(menu.menu_text_color, alpha),
        );
    } else if menu.num_frames_since_active != 0 {
        menu.num_frames_since_active -= 1;
        let target =
            color_alpha(menu.menu_text_color).wrapping_sub(color_alpha(menu.minimum_opacity));
        let alpha = (target.wrapping_mul(menu.num_frames_since_active as u32)
            / menu.frames_inactive)
            .wrapping_add(color_alpha(menu.minimum_opacity));
        shims::screen_effect_draw_rect(
            &crate::core::FloatRect {
                left: 0.0,
                top: 0.0,
                right: GAME_WINDOW_WIDTH as f32,
                bottom: GAME_WINDOW_HEIGHT as f32,
            },
            color_set_alpha(menu.menu_text_color, alpha),
        );
    }
    for vm in &mut menu.vms[..MENU_VMS_REPLAY + 2] {
        if anm.should_draw(vm) != FALSE {
            let backup = vm.pos;
            vm.pos += vm.offset;
            anm.draw_2d_rotated(vm);
            vm.pos = backup;
        }
    }
    match MenuState::try_from_i32(menu.game_state) {
        Some(MenuState::ReplayAnim | MenuState::ReplayUnload | MenuState::ReplaySelect) => {
            let _ = menu.DrawReplayMenu();
            let _ = menu.DrawPracticeScores();
        }
        _ => {
            let _ = menu.DrawPracticeScores();
        }
    }
    ChainCallbackResult::Continue
}

fn AddedCallback(menu: &mut MainMenu) -> ZunResult {
    if with_game_manager(|gm| gm.demo_mode == 0) {
        crate::system::supervisor::setup_midi_playback("bgm/th06_01.mid");
    }
    anm_manager().clear_script_range(ANM_OFFSET_TITLE01, ANM_OFFSET_TITLE01S - ANM_OFFSET_TITLE01);
    menu.unk_81e4 = 0;
    let prev = with_supervisor(|s| s.prev_state);
    menu.cursor = if prev == SUPERVISOR_STATE_GAMEMANAGER
        || prev == SUPERVISOR_STATE_NEXT_STAGE
        || prev == shims::SUPERVISOR_STATE_RESULTSCREEN_FROMGAME
    {
        with_game_manager(|gm| (gm.difficulty == 4) as i32)
    } else if prev == SUPERVISOR_STATE_RESULTSCREEN {
        TitleScreenCursor::Score as i32
    } else if prev == SUPERVISOR_STATE_MUSICROOM {
        TitleScreenCursor::MusicRoom as i32
    } else {
        TitleScreenCursor::Start as i32
    };
    with_game_manager(|gm| {
        if gm.is_in_practice_mode != 0 {
            menu.cursor = TitleScreenCursor::PracticeStart as i32;
        }
        gm.is_in_practice_mode = 0;
    });
    if with_supervisor(|s| s.is_hardware_blending_disabled() == FALSE) {
        menu.unselected_color = 0x8000_4000;
        menu.selected_color = 0xff00_8000;
    } else {
        menu.unselected_color = COLOR_TRANSPARENT_WHITE;
        menu.selected_color = COLOR_WHITE;
    }
    menu.minimum_opacity = 0;
    menu.menu_text_color = 0x4000_0000;
    menu.num_frames_since_active = 0;
    menu.frames_active = 0;
    menu.unk_10f28 = 0x10;
    menu.current_replay = None;
    let scoredat = open_score("score.dat");
    with_game_manager(|gm| {
        parse_clrd(&scoredat, &mut gm.clrd);
        parse_pscr(&scoredat, &mut gm.pscr);
    });
    release_score_dat(Some(scoredat));
    if with_game_manager(|gm| gm.demo_mode == 0) {
        if with_supervisor(|s| s.startup_time_before_menu_music == 0) {
            crate::system::supervisor::play_audio("bgm/th06_01.mid");
            shims::screen_effect_fade_in(120, COLOR_WHITE);
        } else {
            shims::screen_effect_fade_in(200, COLOR_WHITE);
        }
    }
    with_game_manager(|gm| {
        gm.demo_mode = 0;
        gm.demo_frames = 0;
    });
    ZunResult::ZunSuccess
}

fn DeletedCallback(menu: &mut MainMenu) -> ZunResult {
    with_supervisor(|s| {
        if let Some(dev) = s.d3d_device.as_deref_mut() {
            dev.resource_manager_discard_bytes(0);
        }
    });
    let anm = anm_manager();
    for i in AnmFileIdx::AnmFileTitle01 as i32..=AnmFileIdx::AnmFileSelect01 as i32 {
        anm.unload_anm(i);
    }
    for i in AnmFileIdx::AnmFileSelect01 as i32..=AnmFileIdx::AnmFileReplay as i32 {
        anm.unload_anm(i);
    }
    anm.unload_surface(0);
    anm.clear_script_range(ANM_OFFSET_TITLE01, ANM_OFFSET_TITLE01S - ANM_OFFSET_TITLE01);
    func_chain().cut(menu.draw_chain);
    menu.draw_chain = ptr::null_mut();
    menu.current_replay = None;
    REPLAY_BUFFERS.with(|c| c.borrow_mut().clear());
    ZunResult::ZunSuccess
}

extern "C" fn on_update_cb(_arg: *mut c_void) -> ChainCallbackResult {
    with_main_menu(OnUpdate)
}
extern "C" fn on_draw_cb(_arg: *mut c_void) -> ChainCallbackResult {
    with_main_menu(OnDraw)
}
extern "C" fn added_cb(_arg: *mut c_void) -> ZunResult {
    with_main_menu(AddedCallback)
}
extern "C" fn deleted_cb(_arg: *mut c_void) -> ZunResult {
    with_main_menu(DeletedCallback)
}

/// `SetUpTitleScene`
pub fn SetUpTitleScene(is_demo: BOOL) -> ZunResult {
    shims::clear_replay_stage_cache();
    REPLAY_BUFFERS.with(|c| c.borrow_mut().clear());
    with_game_manager(|gm| gm.is_in_game_menu = 0);
    let vram = with_supervisor(|s| {
        s.d3d_device
            .as_deref_mut()
            .map_or(0, |dev| dev.get_available_texture_mem())
    });
    crate::debug_print!("VRAM = {}", vram);
    with_supervisor(|s| s.framerate_multiplier = 0.0);
    let calc_chain = func_chain().create_elem_with(
        on_update_cb,
        ptr::null_mut(),
        Some(added_cb),
        Some(deleted_cb),
    );
    with_main_menu(|menu| {
        *menu = MainMenu::default();
        menu.game_state = if is_demo != FALSE {
            MenuState::ReplayLoad as i32
        } else {
            MenuState::Startup as i32
        };
        menu.calc_chain = calc_chain;
        menu.state_timer = 0;
    });
    if func_chain().add_to_calc_chain(calc_chain, TH_CHAIN_PRIO_CALC_MAINMENU)
        != ZunResult::ZunSuccess
    {
        return ZunResult::ZunError;
    }
    let draw_chain = func_chain().create_elem_with(on_draw_cb, ptr::null_mut(), None, None);
    let _ = func_chain().add_to_draw_chain(draw_chain, TH_CHAIN_PRIO_DRAW_MAINMENU);
    with_main_menu(|menu| {
        menu.draw_chain = draw_chain;
        menu.last_frame_time = 0;
        menu.state_timer = 60;
        menu.frame_count_for_refresh_rate_calc = 0;
    });
    ZunResult::ZunSuccess
}

/// Gensokyo-era helper names kept as compatibility aliases.
pub fn load_title_anm(menu: &mut MainMenu) -> bool {
    LoadTitleResources(menu)
}

pub fn load_diff_char_select(menu: &mut MainMenu) -> bool {
    LoadSelectResources(menu)
}

pub fn load_replay_menu(menu: &mut MainMenu) -> bool {
    LoadReplayMenuResources(menu)
}

pub fn main_menu_register_chain(is_demo: BOOL) -> ZunResult {
    SetUpTitleScene(is_demo)
}

#[cfg(test)]
mod tests {
    use std::mem::offset_of;

    use super::*;

    #[test]
    fn enum_discriminants() {
        assert_eq!(MenuState::Startup as i32, 0);
        assert_eq!(MenuState::ReplayLoad as i32, 12);
        assert_eq!(MenuState::PracticeLvlSelect as i32, 17);
        assert_eq!(CursorMovement::MoveUp as i32, -1);
        assert_eq!(CursorMovement::DontMove as i32, 0);
        assert_eq!(CursorMovement::MoveDown as i32, 1);
        assert_eq!(TitleScreenCursor::Quit as i32, 7);
        assert_eq!(OptionsCursor::Keyconfig as i32, 7);
        assert_eq!(OptionsCursor::Exit as i32, 8);
        assert_eq!(
            MenuState::try_from_i32(17),
            Some(MenuState::PracticeLvlSelect)
        );
        assert_eq!(MenuState::try_from_i32(18), None);
    }

    #[test]
    fn menu_constants() {
        assert_eq!(MENU_VM_COUNT, 122);
        assert_eq!(MENU_VMS_REPLAY, 96);
        assert_eq!(TOTAL_REPLAY_COUNT, 60);
        assert_eq!(KEY_CONFIG_BUTTON_COUNT, 9);
        assert_eq!(MENU_KEY_CONFIG_HIGHLIGHT_OFFSET, 115);
        assert_eq!(TITLE_SCREEN_DEMO_DELAY, 720);
    }

    #[test]
    fn field_order() {
        assert_eq!(offset_of!(MainMenu, vms), 0);
        assert!(offset_of!(MainMenu, cursor) < offset_of!(MainMenu, unreferenced_1));
        assert!(offset_of!(MainMenu, control_mapping) < offset_of!(MainMenu, calc_chain));
        assert!(offset_of!(MainMenu, calc_chain) < offset_of!(MainMenu, replay_file_paths));
        assert!(offset_of!(MainMenu, replay_file_paths) < offset_of!(MainMenu, replay_names));
        assert!(offset_of!(MainMenu, replay_names) < offset_of!(MainMenu, replay_file_data));
        assert!(offset_of!(MainMenu, replay_file_data) < offset_of!(MainMenu, current_replay));
        assert!(offset_of!(MainMenu, current_replay) < offset_of!(MainMenu, time_related_arr));
        assert!(offset_of!(MainMenu, time_related_arr) < offset_of!(MainMenu, unk_10f28));
    }

    #[cfg(target_pointer_width = "32")]
    #[test]
    fn original_size() {
        assert_eq!(size_of::<MainMenu>(), 0x10f34);
    }

    #[test]
    fn refresh_rate_thresholds() {
        assert_eq!(refresh_rate_from_average(160.0), 60.0 / 160.0);
        assert_eq!(refresh_rate_from_average(155.0), 60.0 / 160.0);
        assert_eq!(refresh_rate_from_average(154.9), 60.0 / 150.0);
        assert_eq!(refresh_rate_from_average(135.0), 60.0 / 150.0);
        assert_eq!(refresh_rate_from_average(100.0), 60.0 / 100.0);
        assert_eq!(refresh_rate_from_average(87.5), 60.0 / 90.0);
        assert_eq!(refresh_rate_from_average(68.0), 60.0 / 70.0);
        assert_eq!(refresh_rate_from_average(67.9), 1.0);
        assert_eq!(refresh_rate_from_average(60.0), 1.0);
    }

    #[test]
    fn refresh_rate_sample_uses_milliseconds() {
        // 30 frames in 500 ms is 60 FPS, matching the C++ formula.
        assert_eq!(refresh_rate_sample(30, 500), 60.0);
        assert_eq!(refresh_rate_sample(31, 500), 62.0);
        assert_eq!(refresh_rate_sample(62, 500), 124.0);
    }

    #[test]
    fn default_cursor_is_zero() {
        let menu = MainMenu::default();
        assert_eq!(menu.cursor, 0);
        assert_eq!(menu.time_related_arr_size, 0);
        assert!(menu.current_replay.is_none());
        assert!(menu
            .replay_file_data
            .iter()
            .all(|r| r.stage_replay_data.iter().all(|p| p.is_null())));
    }
}
