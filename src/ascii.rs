//! `AsciiText.hpp` / `AsciiText.cpp` — text, popups and the in-game
//! pause/retry menus.
//!
//! Layouts stay `#[repr(C)]` with the original field order and asserted sizes
//! on 32-bit targets. C varargs are emulated by [`crate::ui::shims::format_text`];
//! all rendering goes through the no-op shims.
//!
//! TODO(port): real hardware texturing, ANM sprites and menu animation.

#![allow(non_snake_case)]

use std::ffi::{c_char, c_void};
#[cfg(target_pointer_width = "32")]
use std::mem::size_of;

use crate::compat::{BOOL, D3DCOLOR, D3DXVECTOR3, FALSE, TRUE};
use crate::core::{
    button, color_set_alpha, func_chain, was_pressed, ChainAddedCallback, ChainCallbackResult,
    ChainDeletedCallback, ChainElem, Float2, ZunResult, ZunTimer, COLOR_GREY, COLOR_LIGHT_RED,
    COLOR_WHITE, TH_CHAIN_PRIO_CALC_ASCIIMANAGER, TH_CHAIN_PRIO_DRAW_ASCIIMANAGER_MENUS,
    TH_CHAIN_PRIO_DRAW_ASCIIMANAGER_POPUPS,
};
use crate::game::{
    anm_sprite_ascii_font_sprite, anm_sprite_asciis_font_sprite, AnmFileIdx, AnmVm, AnmVmAnchor,
    ANM_OFFSET_ASCII, ANM_OFFSET_ASCIIS, ANM_OFFSET_CAPTURE, ANM_SCRIPT_CAPTURE_PAUSE_BG,
    ANM_SPRITE_SCORE_TEXT,
};
use crate::gui::with_gui;
use crate::ui::shims::{
    self, anm_manager, with_d3d_device, with_game_manager, with_supervisor, Difficulty, FormatArg,
    SupervisorState,
};

fn set_game_region_viewport() {
    let (pos, size) = with_game_manager(|gm| (gm.game_region_position, gm.game_region_size));
    let vp = with_supervisor(|sup| {
        sup.viewport.x = pos.x as u32;
        sup.viewport.y = pos.y as u32;
        sup.viewport.width = size.x as u32;
        sup.viewport.height = size.y as u32;
        sup.viewport
    });
    with_d3d_device(|d| d.set_viewport(&vp));
}

fn set_full_window_viewport() {
    let vp = with_supervisor(|sup| {
        sup.viewport.x = 0;
        sup.viewport.y = 0;
        sup.viewport.width = shims::GAME_WINDOW_WIDTH as u32;
        sup.viewport.height = shims::GAME_WINDOW_HEIGHT as u32;
        sup.viewport
    });
    with_d3d_device(|d| d.set_viewport(&vp));
}

pub const TEXT_RIGHT_ARROW: u8 = 0x7f;
pub const ASCII_SCORE_POPUPS_COUNT: usize = 512;
pub const ASCII_STAR_POPUPS_COUNT: usize = 3;
pub const ASCII_TOTAL_POPUPS_COUNT: usize = ASCII_SCORE_POPUPS_COUNT + ASCII_STAR_POPUPS_COUNT;
pub const ASCII_SCORE_POPUPS_START: usize = 0;
pub const ASCII_STAR_POPUPS_START: usize = ASCII_SCORE_POPUPS_COUNT;
pub const ASCII_STRING_COUNT: usize = 256;
const POWER_UP_DIGIT_HACK: u8 = shims::POWER_UP_DIGIT_HACK;

/// `struct AsciiManagerString` (0x60 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AsciiManagerString {
    pub text: [c_char; 64],
    pub position: D3DXVECTOR3,
    pub color: D3DCOLOR,
    pub scale: Float2,
    /// Drawing the currently selected MainMenu element.
    pub is_selected: BOOL,
    /// Drawing an element of the Gui class.
    pub is_gui: BOOL,
}

impl Default for AsciiManagerString {
    fn default() -> Self {
        Self {
            text: [0; 64],
            position: D3DXVECTOR3::default(),
            color: 0,
            scale: Float2::default(),
            is_selected: FALSE,
            is_gui: FALSE,
        }
    }
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(size_of::<AsciiManagerString>() == 0x60);

/// `struct AsciiManagerPopup` (0x28 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AsciiManagerPopup {
    pub digits: [u8; 8],
    pub position: D3DXVECTOR3,
    pub color: D3DCOLOR,
    pub timer: ZunTimer,
    pub in_use: u8,
    pub character_count: u8,
    /// `alignment_padding(0x2)` in the C++ struct.
    pub alignment_padding: [u8; 2],
}

impl Default for AsciiManagerPopup {
    fn default() -> Self {
        Self {
            digits: [0; 8],
            position: D3DXVECTOR3::default(),
            color: 0,
            timer: ZunTimer::ZERO,
            in_use: 0,
            character_count: 0,
            alignment_padding: [0; 2],
        }
    }
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(size_of::<AsciiManagerPopup>() == 0x28);

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateGameMenuState {
    PauseOpening = 0,
    PauseCursorUnpause = 1,
    PauseCursorQuit = 2,
    PauseSelectedUnpause = 3,
    QuitCursorYes = 4,
    QuitCursorNo = 5,
    QuitSelectedYes = 6,
}

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetryGameMenuState {
    Opening = 0,
    CursorYes = 1,
    CursorNo = 2,
    SelectedYes = 3,
    SelectedNo = 4,
}

pub const GAME_MENU_SPRITE_TITLE_PAUSE: usize = 0;
pub const GAME_MENU_SPRITE_CURSOR_UNPAUSE: usize = 1;
pub const GAME_MENU_SPRITE_CURSOR_QUIT: usize = 2;
pub const GAME_MENU_SPRITE_TITLE_QUIT: usize = 3;
pub const GAME_MENU_SPRITE_CURSOR_YES: usize = 4;
pub const GAME_MENU_SPRITE_CURSOR_NO: usize = 5;
pub const GAME_MENU_SPRITES_START_PAUSE: usize = GAME_MENU_SPRITE_TITLE_PAUSE;
pub const GAME_MENU_SPRITES_COUNT_PAUSE: usize = 3;
pub const GAME_MENU_SPRITES_END_PAUSE: usize =
    GAME_MENU_SPRITES_START_PAUSE + GAME_MENU_SPRITES_COUNT_PAUSE;
pub const GAME_MENU_SPRITES_START_QUIT: usize = GAME_MENU_SPRITE_TITLE_QUIT;
pub const GAME_MENU_SPRITES_COUNT_QUIT: usize = 3;
pub const GAME_MENU_SPRITES_END_QUIT: usize =
    GAME_MENU_SPRITES_START_QUIT + GAME_MENU_SPRITES_COUNT_QUIT;

pub const RETRY_MENU_SPRITE_TITLE: usize = 0;
pub const RETRY_MENU_SPRITE_RETRIES_LABEL: usize = 1;
pub const RETRY_MENU_SPRITE_YES: usize = 2;
pub const RETRY_MENU_SPRITE_NO: usize = 3;
pub const RETRY_MENU_SPRITE_RETRIES_NUMBER: usize = 4;
pub const RETRY_MENU_SPRITES_START: usize = RETRY_MENU_SPRITE_TITLE;
pub const RETRY_MENU_SPRITES_COUNT: usize = 4;
pub const RETRY_MENU_SPRITES_END: usize = RETRY_MENU_SPRITES_START + RETRY_MENU_SPRITES_COUNT;

/// `class PauseMenu` (0x778 bytes on the original 32-bit build).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct PauseMenu {
    pub cur_state: u32,
    pub state_timer: i32,
    pub vms: [AnmVm; 6],
    pub background: AnmVm,
}

impl Default for PauseMenu {
    fn default() -> Self {
        Self {
            cur_state: 0,
            state_timer: 0,
            vms: [AnmVm::ZERO; 6],
            background: AnmVm::ZERO,
        }
    }
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(size_of::<PauseMenu>() == 0x778);

impl PauseMenu {
    /// `PauseMenu::OnUpdateGameMenu()`.
    pub fn UpdatePauseMenu(&mut self) -> i32 {
        if self.cur_state != UpdateGameMenuState::PauseOpening as u32
            && self.state_timer >= 4
            && (was_pressed(button::TH_BUTTON_ENTER) || was_pressed(button::TH_BUTTON_MENU))
        {
            self.cur_state = UpdateGameMenuState::PauseSelectedUnpause as u32;
            for vm in &mut self.vms {
                if vm.is_visible() != FALSE {
                    vm.pending_interrupt = 2;
                }
            }
            self.state_timer = 0;
            self.background.pending_interrupt = 1;
        }
        if was_pressed(button::TH_BUTTON_Q) {
            self.cur_state = UpdateGameMenuState::QuitSelectedYes as u32;
            for vm in &mut self.vms {
                if vm.is_visible() != FALSE {
                    vm.pending_interrupt = 2;
                }
            }
            self.state_timer = 0;
        }
        match self.cur_state as i32 {
            state if state == UpdateGameMenuState::PauseOpening as i32 => {
                let anm = anm_manager();
                for (i, vm) in self.vms.iter_mut().enumerate() {
                    anm.set_script(vm, i as i32 + 2);
                }
                for vm in &mut self.vms[GAME_MENU_SPRITES_START_PAUSE..GAME_MENU_SPRITES_END_PAUSE]
                {
                    vm.pending_interrupt = 1;
                }
                self.cur_state += 1;
                self.state_timer = 0;
                if with_supervisor(|s| i32::from(s.lockable_backbuffer) != FALSE) {
                    anm.request_back_buffer_copy(
                        AnmFileIdx::AnmFileCapture as i32,
                        shims::GAME_REGION_POS_X,
                        shims::GAME_REGION_POS_Y,
                        shims::GAME_REGION_WIDTH,
                        shims::GAME_REGION_HEIGHT,
                    );
                    anm.set_script(&mut self.background, ANM_SCRIPT_CAPTURE_PAUSE_BG);
                    self.background.pos.x = shims::GAME_REGION_POS_X;
                    self.background.pos.y = shims::GAME_REGION_POS_Y;
                    self.background.pos.z = 0.0;
                }
                self.update_pause_cursor_unpause(); // C++ fallthrough
            }
            state if state == UpdateGameMenuState::PauseCursorUnpause as i32 => {
                self.update_pause_cursor_unpause();
            }
            state if state == UpdateGameMenuState::PauseCursorQuit as i32 => {
                self.update_pause_cursor_quit();
            }
            state if state == UpdateGameMenuState::PauseSelectedUnpause as i32 => {
                if self.state_timer >= 20 {
                    self.cur_state = UpdateGameMenuState::PauseOpening as u32;
                    with_game_manager(|gm| gm.is_in_game_menu = 0);
                    for vm in &mut self.vms {
                        vm.set_invisible();
                    }
                }
            }
            state if state == UpdateGameMenuState::QuitCursorYes as i32 => {
                self.update_quit_cursor_yes();
            }
            state if state == UpdateGameMenuState::QuitCursorNo as i32 => {
                self.update_quit_cursor_no();
            }
            state if state == UpdateGameMenuState::QuitSelectedYes as i32
                && self.state_timer >= 20 => {
                    self.cur_state = UpdateGameMenuState::PauseOpening as u32;
                    with_game_manager(|gm| gm.is_in_game_menu = 0);
                    with_supervisor(|s| s.cur_state = SupervisorState::MainMenu as i32);
                    for vm in &mut self.vms {
                        vm.set_invisible();
                    }
                }
            _ => {}
        }
        let anm = anm_manager();
        for vm in &mut self.vms {
            anm.run_anm(vm);
        }
        if with_supervisor(|s| i32::from(s.lockable_backbuffer) != FALSE) {
            anm.run_anm(&mut self.background);
        }
        self.state_timer += 1;
        0
    }

    fn update_pause_cursor_unpause(&mut self) {
        self.vms[GAME_MENU_SPRITE_CURSOR_UNPAUSE].color = COLOR_LIGHT_RED;
        self.vms[GAME_MENU_SPRITE_CURSOR_QUIT].color = color_set_alpha(COLOR_GREY, 0x80);
        self.vms[GAME_MENU_SPRITE_CURSOR_UNPAUSE].scale_x = 1.7;
        self.vms[GAME_MENU_SPRITE_CURSOR_UNPAUSE].scale_y = 1.7;
        self.vms[GAME_MENU_SPRITE_CURSOR_QUIT].scale_x = 1.5;
        self.vms[GAME_MENU_SPRITE_CURSOR_QUIT].scale_y = 1.5;
        self.vms[GAME_MENU_SPRITE_CURSOR_UNPAUSE].offset = D3DXVECTOR3::new(-4.0, -4.0, 0.0);
        self.vms[GAME_MENU_SPRITE_CURSOR_QUIT].offset = D3DXVECTOR3::default();
        if self.state_timer >= 4 {
            if was_pressed(button::TH_BUTTON_UP) || was_pressed(button::TH_BUTTON_DOWN) {
                self.cur_state = UpdateGameMenuState::PauseCursorQuit as u32;
            }
            if was_pressed(button::TH_BUTTON_SHOOT) {
                for vm in &mut self.vms[GAME_MENU_SPRITES_START_PAUSE..GAME_MENU_SPRITES_END_PAUSE]
                {
                    vm.pending_interrupt = 2;
                }
                self.cur_state = UpdateGameMenuState::PauseSelectedUnpause as u32;
                self.state_timer = 0;
                self.background.pending_interrupt = 1;
            }
        }
    }

    fn update_pause_cursor_quit(&mut self) {
        self.vms[GAME_MENU_SPRITE_CURSOR_UNPAUSE].color = color_set_alpha(COLOR_GREY, 0x80);
        self.vms[GAME_MENU_SPRITE_CURSOR_QUIT].color = COLOR_LIGHT_RED;
        self.vms[GAME_MENU_SPRITE_CURSOR_UNPAUSE].scale_x = 1.5;
        self.vms[GAME_MENU_SPRITE_CURSOR_UNPAUSE].scale_y = 1.5;
        self.vms[GAME_MENU_SPRITE_CURSOR_QUIT].scale_x = 1.7;
        self.vms[GAME_MENU_SPRITE_CURSOR_QUIT].scale_y = 1.7;
        self.vms[GAME_MENU_SPRITE_CURSOR_UNPAUSE].offset = D3DXVECTOR3::default();
        self.vms[GAME_MENU_SPRITE_CURSOR_QUIT].offset = D3DXVECTOR3::new(-4.0, -4.0, 0.0);
        if self.state_timer >= 4 {
            if was_pressed(button::TH_BUTTON_UP) || was_pressed(button::TH_BUTTON_DOWN) {
                self.cur_state = UpdateGameMenuState::PauseCursorUnpause as u32;
            }
            if was_pressed(button::TH_BUTTON_SHOOT) {
                for vm in &mut self.vms[GAME_MENU_SPRITES_START_PAUSE..GAME_MENU_SPRITES_END_PAUSE]
                {
                    vm.pending_interrupt = 2;
                }
                for vm in &mut self.vms[GAME_MENU_SPRITES_START_QUIT..GAME_MENU_SPRITES_END_QUIT] {
                    vm.pending_interrupt = 1;
                }
                self.cur_state = UpdateGameMenuState::QuitCursorNo as u32;
                self.state_timer = 0;
            }
        }
    }

    fn update_quit_cursor_yes(&mut self) {
        self.vms[GAME_MENU_SPRITE_CURSOR_YES].color = COLOR_LIGHT_RED;
        self.vms[GAME_MENU_SPRITE_CURSOR_NO].color = color_set_alpha(COLOR_GREY, 0x80);
        self.vms[GAME_MENU_SPRITE_CURSOR_YES].scale_x = 1.7;
        self.vms[GAME_MENU_SPRITE_CURSOR_YES].scale_y = 1.7;
        self.vms[GAME_MENU_SPRITE_CURSOR_NO].scale_x = 1.5;
        self.vms[GAME_MENU_SPRITE_CURSOR_NO].scale_y = 1.5;
        self.vms[GAME_MENU_SPRITE_CURSOR_YES].offset = D3DXVECTOR3::new(-4.0, -4.0, 0.0);
        self.vms[GAME_MENU_SPRITE_CURSOR_NO].offset = D3DXVECTOR3::default();
        if self.state_timer >= 4 {
            if was_pressed(button::TH_BUTTON_UP) || was_pressed(button::TH_BUTTON_DOWN) {
                self.cur_state = UpdateGameMenuState::QuitCursorNo as u32;
            }
            if was_pressed(button::TH_BUTTON_SHOOT) {
                for vm in &mut self.vms[GAME_MENU_SPRITES_START_QUIT..GAME_MENU_SPRITES_END_QUIT] {
                    vm.pending_interrupt = 2;
                }
                self.cur_state = UpdateGameMenuState::QuitSelectedYes as u32;
                self.state_timer = 0;
            }
        }
    }

    fn update_quit_cursor_no(&mut self) {
        self.vms[GAME_MENU_SPRITE_CURSOR_YES].color = color_set_alpha(COLOR_GREY, 0x80);
        self.vms[GAME_MENU_SPRITE_CURSOR_NO].color = COLOR_LIGHT_RED;
        self.vms[GAME_MENU_SPRITE_CURSOR_YES].scale_x = 1.5;
        self.vms[GAME_MENU_SPRITE_CURSOR_YES].scale_y = 1.5;
        self.vms[GAME_MENU_SPRITE_CURSOR_NO].scale_x = 1.7;
        self.vms[GAME_MENU_SPRITE_CURSOR_NO].scale_y = 1.7;
        self.vms[GAME_MENU_SPRITE_CURSOR_YES].offset = D3DXVECTOR3::default();
        self.vms[GAME_MENU_SPRITE_CURSOR_NO].offset = D3DXVECTOR3::new(-4.0, -4.0, 0.0);
        if self.state_timer >= 4 {
            if was_pressed(button::TH_BUTTON_UP) || was_pressed(button::TH_BUTTON_DOWN) {
                self.cur_state = UpdateGameMenuState::QuitCursorYes as u32;
            }
            if was_pressed(button::TH_BUTTON_SHOOT) {
                for vm in &mut self.vms[GAME_MENU_SPRITES_START_PAUSE..GAME_MENU_SPRITES_END_PAUSE]
                {
                    vm.pending_interrupt = 1;
                }
                for vm in &mut self.vms[GAME_MENU_SPRITES_START_QUIT..GAME_MENU_SPRITES_END_QUIT] {
                    vm.pending_interrupt = 2;
                }
                self.cur_state = UpdateGameMenuState::PauseCursorQuit as u32;
                self.state_timer = 0;
            }
        }
    }

    pub fn DrawPauseMenu(&mut self) {
        if with_game_manager(|gm| gm.is_in_game_menu) == 0 {
            return;
        }
        set_game_region_viewport();
        let lockable = with_supervisor(|s| i32::from(s.lockable_backbuffer) != FALSE);
        let anm = anm_manager();
        if lockable && self.cur_state != UpdateGameMenuState::PauseOpening as u32 {
            let mut background = self.background;
            background.base.flags.set_z_write_disable(true);
            anm.draw_2d(&background);
        } else if self.cur_state != UpdateGameMenuState::PauseOpening as u32 {
            let rect = crate::core::FloatRect {
                left: shims::GAME_REGION_POS_X,
                top: shims::GAME_REGION_POS_Y,
                right: shims::GAME_REGION_POS_X + shims::GAME_REGION_WIDTH,
                bottom: shims::GAME_REGION_POS_Y + shims::GAME_REGION_HEIGHT,
            };
            crate::screeneffect::screen_effect_draw_rect(&rect, 0x8000_0000);
        }
        for vm in &mut self.vms {
            if vm.is_visible() != FALSE {
                anm.draw_2d(vm);
            }
        }
    }

    /// `PauseMenu::OnUpdateRetryMenu()`.
    pub fn UpdateContinueMenu(&mut self) -> i32 {
        let early_state = with_game_manager(|gm| {
            if gm.is_in_practice_mode != 0 {
                gm.is_in_retry_menu = 0;
                gm.gui_score = gm.score;
                return Some(SupervisorState::ResultScreenFromGame as i32);
            }
            if gm.is_in_replay != FALSE {
                gm.is_in_retry_menu = 0;
                gm.gui_score = gm.score;
                return Some(SupervisorState::MainMenuReplay as i32);
            }
            if gm.continues_used as i32 >= shims::MAX_CONTINUE_CREDITS
                || gm.difficulty >= Difficulty::Extra as i32
            {
                gm.is_in_retry_menu = 0;
                gm.gui_score = gm.score;
                return Some(SupervisorState::ResultScreenFromGame as i32);
            }
            None
        });
        if let Some(next_state) = early_state {
            with_supervisor(|s| s.cur_state = next_state);
            return 1;
        }
        match self.cur_state as i32 {
            state if state == RetryGameMenuState::Opening as i32 => {
                let anm = anm_manager();
                if self.state_timer == 0 {
                    for (offset, vm) in self.vms[RETRY_MENU_SPRITES_START..RETRY_MENU_SPRITES_END]
                        .iter_mut()
                        .enumerate()
                    {
                        let i = RETRY_MENU_SPRITES_START + offset;
                        if i < 2 {
                            anm.set_script(vm, i as i32 + 8);
                        } else {
                            anm.set_script(vm, i as i32 + 4);
                        }
                        vm.pending_interrupt = 1;
                    }
                    if with_supervisor(|s| i32::from(s.lockable_backbuffer) != FALSE) {
                        anm.request_back_buffer_copy(
                            AnmFileIdx::AnmFileCapture as i32,
                            shims::GAME_REGION_POS_X,
                            shims::GAME_REGION_POS_Y,
                            shims::GAME_REGION_WIDTH,
                            shims::GAME_REGION_HEIGHT,
                        );
                        anm.set_script(&mut self.background, ANM_SCRIPT_CAPTURE_PAUSE_BG);
                        self.background.pos.x = shims::GAME_REGION_POS_X;
                        self.background.pos.y = shims::GAME_REGION_POS_Y;
                        self.background.pos.z = 0.0;
                    }
                }
                if self.state_timer > 8 {
                    // C++ `break` here skips the state change.
                } else {
                    self.cur_state += RetryGameMenuState::CursorNo as u32;
                    self.state_timer = 0;
                    self.update_retry_cursor_yes(); // C++ fallthrough
                }
            }
            state if state == RetryGameMenuState::CursorYes as i32 => {
                self.update_retry_cursor_yes();
            }
            state if state == RetryGameMenuState::CursorNo as i32 => {
                self.update_retry_cursor_no();
            }
            state if state == RetryGameMenuState::SelectedNo as i32 => {
                if self.state_timer >= 20 {
                    self.cur_state = RetryGameMenuState::Opening as u32;
                    self.state_timer = 0;
                    with_game_manager(|gm| {
                        gm.is_in_retry_menu = 0;
                        gm.gui_score = gm.score;
                    });
                    with_supervisor(|s| s.cur_state = SupervisorState::ResultScreenFromGame as i32);
                    for vm in &mut self.vms[RETRY_MENU_SPRITES_START..RETRY_MENU_SPRITES_END] {
                        vm.set_invisible();
                    }
                    return 0;
                }
            }
            state if state == RetryGameMenuState::SelectedYes as i32
                && self.state_timer >= 30 => {
                    self.cur_state = RetryGameMenuState::Opening as u32;
                    self.state_timer = 0;
                    for vm in &mut self.vms[RETRY_MENU_SPRITES_START..RETRY_MENU_SPRITES_END] {
                        vm.set_invisible();
                    }
                    // 1.02g+ restores the lives/bombs recorded when the
                    // stage started (`defaultConfig`), not the static cfg.
                    let (lives, bombs) = with_supervisor(|s| {
                        (
                            s.default_config.life_count as i8,
                            s.default_config.bomb_count as i8,
                        )
                    });
                    with_game_manager(|gm| {
                        gm.is_in_retry_menu = 0;
                        gm.continues_used += 1;
                        gm.gui_score = gm.continues_used as u32;
                        gm.next_score_increment = 0;
                        gm.score = gm.gui_score;
                        gm.lives_remaining = lives;
                        gm.bombs_remaining = bombs;
                        gm.graze_in_stage = 0;
                        gm.point_items_collected_in_stage = 0;
                        gm.current_power = 0;
                        gm.lives_earned = 0;
                    });
                    with_gui(|g| g.redraw_frames.initialize());
                    return 0;
                }
            _ => {}
        }
        let anm = anm_manager();
        for vm in &mut self.vms[RETRY_MENU_SPRITES_START..RETRY_MENU_SPRITES_END] {
            anm.run_anm(vm);
        }
        if with_supervisor(|s| i32::from(s.lockable_backbuffer) != FALSE) {
            anm.run_anm(&mut self.background);
        }
        self.state_timer += 1;
        0
    }

    fn update_retry_cursor_yes(&mut self) {
        self.vms[RETRY_MENU_SPRITE_YES].color = COLOR_LIGHT_RED;
        self.vms[RETRY_MENU_SPRITE_NO].color = color_set_alpha(COLOR_GREY, 0x80);
        self.vms[RETRY_MENU_SPRITE_YES].scale_x = 1.7;
        self.vms[RETRY_MENU_SPRITE_YES].scale_y = 1.7;
        self.vms[RETRY_MENU_SPRITE_NO].scale_x = 1.5;
        self.vms[RETRY_MENU_SPRITE_NO].scale_y = 1.5;
        self.vms[RETRY_MENU_SPRITE_YES].offset = D3DXVECTOR3::new(-4.0, -4.0, 0.0);
        self.vms[RETRY_MENU_SPRITE_NO].offset = D3DXVECTOR3::default();
        if self.state_timer >= 4 {
            if was_pressed(button::TH_BUTTON_UP) || was_pressed(button::TH_BUTTON_DOWN) {
                self.cur_state = RetryGameMenuState::CursorNo as u32;
            }
            if was_pressed(button::TH_BUTTON_SHOOT) {
                for vm in &mut self.vms[RETRY_MENU_SPRITES_START..RETRY_MENU_SPRITES_END] {
                    vm.pending_interrupt = 2;
                }
                self.cur_state = RetryGameMenuState::SelectedYes as u32;
                self.background.pending_interrupt = 1;
                self.state_timer = 0;
            }
        }
    }

    fn update_retry_cursor_no(&mut self) {
        self.vms[RETRY_MENU_SPRITE_NO].color = COLOR_LIGHT_RED;
        self.vms[RETRY_MENU_SPRITE_YES].color = color_set_alpha(COLOR_GREY, 0x80);
        self.vms[RETRY_MENU_SPRITE_YES].scale_x = 1.5;
        self.vms[RETRY_MENU_SPRITE_YES].scale_y = 1.5;
        self.vms[RETRY_MENU_SPRITE_NO].scale_x = 1.7;
        self.vms[RETRY_MENU_SPRITE_NO].scale_y = 1.7;
        self.vms[RETRY_MENU_SPRITE_NO].offset = D3DXVECTOR3::new(-4.0, -4.0, 0.0);
        self.vms[RETRY_MENU_SPRITE_YES].offset = D3DXVECTOR3::default();
        if self.state_timer >= 30 {
            if was_pressed(button::TH_BUTTON_UP) || was_pressed(button::TH_BUTTON_DOWN) {
                self.cur_state = RetryGameMenuState::CursorYes as u32;
            }
            if was_pressed(button::TH_BUTTON_SHOOT) {
                for vm in &mut self.vms[RETRY_MENU_SPRITES_START..RETRY_MENU_SPRITES_END] {
                    vm.pending_interrupt = 2;
                }
                self.cur_state = RetryGameMenuState::SelectedNo as u32;
                self.state_timer = 0;
            }
        }
    }

    pub fn DrawContinueMenu(&mut self) {
        if with_game_manager(|gm| gm.is_in_retry_menu) == 0 {
            return;
        }
        set_game_region_viewport();
        let lockable = with_supervisor(|s| i32::from(s.lockable_backbuffer) != FALSE);
        let anm = anm_manager();
        if lockable && (self.cur_state != RetryGameMenuState::Opening as u32 || self.state_timer > 2)
        {
            anm.draw_2d(&self.background);
        } else if self.cur_state != RetryGameMenuState::Opening as u32 || self.state_timer > 2 {
            let rect = crate::core::FloatRect {
                left: shims::GAME_REGION_POS_X,
                top: shims::GAME_REGION_POS_Y,
                right: shims::GAME_REGION_POS_X + shims::GAME_REGION_WIDTH,
                bottom: shims::GAME_REGION_POS_Y + shims::GAME_REGION_HEIGHT,
            };
            crate::screeneffect::screen_effect_draw_rect(&rect, 0x8000_0000);
        }
        if self.cur_state == RetryGameMenuState::CursorYes as u32
            || self.cur_state == RetryGameMenuState::CursorNo as u32
        {
            self.vms[RETRY_MENU_SPRITE_RETRIES_NUMBER] = self.vms[RETRY_MENU_SPRITE_RETRIES_LABEL];
            self.vms[RETRY_MENU_SPRITE_RETRIES_NUMBER].pos.x +=
                8.0 * self.vms[RETRY_MENU_SPRITE_RETRIES_NUMBER].scale_x;
            let continues = with_game_manager(|gm| gm.continues_used as i32);
            let sprite =
                anm_sprite_ascii_font_sprite(' ' as i32) + '0' as i32 + shims::MAX_CONTINUE_CREDITS
                    - continues;
            self.vms[RETRY_MENU_SPRITE_RETRIES_NUMBER].sprite = anm.get_sprite(sprite);
            anm.draw_2d(&self.vms[RETRY_MENU_SPRITE_RETRIES_NUMBER]);
        }
        for vm in &self.vms[RETRY_MENU_SPRITES_START..RETRY_MENU_SPRITES_END] {
            if vm.is_visible() != FALSE {
                anm.draw_2d(vm);
            }
        }
    }
}

/// `struct AsciiText` (0xc1ac bytes on the original 32-bit build).
#[repr(C)]
pub struct AsciiText {
    pub font_vm: AnmVm,
    pub popup_vm: AnmVm,
    pub strings: [AsciiManagerString; ASCII_STRING_COUNT],
    pub num_strings: i32,
    pub color: D3DCOLOR,
    pub scale: Float2,
    /// Drawing an element of the Gui class.
    pub is_gui: BOOL,
    /// Drawing the currently selected MainMenu element.
    pub is_selected: BOOL,
    pub next_score_popup: i32,
    pub next_star_popup: i32,
    /// `unreferenced_fields(0x4)` in the C++ struct.
    pub unreferenced: [u8; 4],
    pub game_menu: PauseMenu,
    pub retry_menu: PauseMenu,
    pub popups: [AsciiManagerPopup; ASCII_TOTAL_POPUPS_COUNT],
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(size_of::<AsciiText>() == 0xc1ac);

/// Gensokyo-era names for the Cirno `AsciiText` and `PauseMenu` types.
pub type AsciiManager = AsciiText;
pub type StageMenu = PauseMenu;

impl AsciiText {
    fn zeroed() -> Self {
        Self {
            font_vm: AnmVm::ZERO,
            popup_vm: AnmVm::ZERO,
            strings: [AsciiManagerString::default(); ASCII_STRING_COUNT],
            num_strings: 0,
            color: 0,
            scale: Float2::default(),
            is_gui: FALSE,
            is_selected: FALSE,
            next_score_popup: 0,
            next_star_popup: 0,
            unreferenced: [0; 4],
            game_menu: PauseMenu::default(),
            retry_menu: PauseMenu::default(),
            popups: [AsciiManagerPopup::default(); ASCII_TOTAL_POPUPS_COUNT],
        }
    }

    #[must_use]
    pub fn new() -> Self {
        let mut this = Self::zeroed();
        this.Initialize();
        this
    }

    /// `AsciiText::InitializeVms()`.
    pub fn Initialize(&mut self) {
        *self = Self::zeroed();
        self.color = COLOR_WHITE;
        self.scale.x = 1.0;
        self.scale.y = 1.0;
        self.popup_vm
            .base
            .flags
            .set_anchor(AnmVmAnchor::AnmVmAnchorTopLeft);
        let anm = anm_manager();
        anm.set_new_sprite(&mut self.popup_vm, 0);
        // BUG (faithful): that is not how sprite numbers work. ZUN.
        anm.set_new_sprite(&mut self.font_vm, ' ' as i32);
        self.popup_vm.pos.z = 0.1;
        self.is_selected = FALSE;
    }

    pub fn AddString(&mut self, position: &D3DXVECTOR3, text: &str) {
        self.add_bytes(position, text.as_bytes());
    }

    /// Raw-byte version of [`Self::AddString`] for callers that emit single-byte
    /// `ascii.anm` icon codes (such as `0x80` right-arrow / BS and `0x81` END).
    pub fn add_bytes(&mut self, position: &D3DXVECTOR3, bytes: &[u8]) {
        if self.num_strings as usize >= ASCII_STRING_COUNT {
            return;
        }
        let index = self.num_strings as usize;
        self.num_strings += 1;
        let cur_string = &mut self.strings[index];
        // TODO(port): the C++ uses an unguarded `strcpy`; here the text is
        // truncated to 63 bytes and NUL-terminated at `len` so reusing a slot
        // never leaks trailing bytes from an earlier frame.
        let len = bytes
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(bytes.len())
            .min(63);
        for (dst, &byte) in cur_string.text.iter_mut().zip(&bytes[..len]) {
            *dst = byte as c_char;
        }
        cur_string.text[len] = 0;
        cur_string.position = *position;
        cur_string.color = self.color;
        cur_string.scale.x = self.scale.x;
        cur_string.scale.y = self.scale.y;
        cur_string.is_gui = self.is_gui;
        if with_supervisor(|s| s.is_software_texturing() != FALSE) {
            cur_string.is_selected = self.is_selected;
        } else {
            cur_string.is_selected = FALSE;
        }
    }

    /// `AsciiText::AddFormatText()` — C varargs replaced by [`FormatArg`].
    pub fn AddFormat(&mut self, position: &D3DXVECTOR3, fmt: &str, args: &[FormatArg<'_>]) {
        let text = shims::format_text(fmt, args);
        self.AddString(position, &text);
    }

    /// `AsciiText::DrawStrings()`.
    pub fn DrawStrings(&mut self) {
        let mut gui_string: BOOL = TRUE;
        self.font_vm.base.flags.set_is_visible(true);
        self.font_vm
            .base
            .flags
            .set_anchor(AnmVmAnchor::AnmVmAnchorTopLeft);
        let anm = anm_manager();
        for i in 0..self.num_strings as usize {
            let string = &self.strings[i];
            self.font_vm.pos = string.position;
            self.font_vm.scale_x = string.scale.x;
            self.font_vm.scale_y = string.scale.y;
            let char_width = 14.0 * string.scale.x;
            if gui_string != string.is_gui {
                gui_string = string.is_gui;
                if gui_string != FALSE {
                    set_game_region_viewport();
                } else {
                    set_full_window_viewport();
                }
            }
            for raw in string.text {
                let byte = raw as u8;
                if byte == 0 {
                    break;
                }
                if byte == b'\n' {
                    self.font_vm.pos.y += 16.0 * string.scale.y;
                    self.font_vm.pos.x = string.position.x;
                } else if byte == b' ' {
                    self.font_vm.pos.x += char_width;
                } else {
                    if string.is_selected == FALSE {
                        let sprite = i32::from(byte) + anm_sprite_ascii_font_sprite(' ' as i32);
                        self.font_vm.sprite = anm.get_sprite(sprite);
                        self.font_vm.color = string.color;
                    } else {
                        let sprite = i32::from(byte) + anm_sprite_asciis_font_sprite(' ' as i32);
                        self.font_vm.sprite = anm.get_sprite(sprite);
                        self.font_vm.color = COLOR_WHITE;
                    }
                    anm.draw_2d(&self.font_vm);
                    self.font_vm.pos.x += char_width;
                }
            }
        }
    }

    /// Fills `digits`/`character_count` exactly like both C++ popup creators.
    #[must_use]
    pub fn digits_for_score(score: i32) -> ([u8; 8], u8) {
        let mut digits = [0u8; 8];
        let mut count = 0i32;
        if score >= 0 {
            let mut value = score;
            while value != 0 {
                if (count as usize) < digits.len() {
                    digits[count as usize] = (value % 10) as u8;
                }
                count += 1;
                value /= 10;
            }
        } else {
            // Negative scores display "PowerUp" via digit 10.
            digits[0] = POWER_UP_DIGIT_HACK;
            count = 1;
        }
        if count == 0 {
            digits[0] = 0;
            count = 1;
        }
        (digits, count as u8)
    }

    fn set_popup_fields(
        popup: &mut AsciiManagerPopup,
        position: &D3DXVECTOR3,
        score: i32,
        color: D3DCOLOR,
    ) {
        let (digits, count) = Self::digits_for_score(score);
        popup.digits = digits;
        popup.character_count = count;
        popup.in_use = 1;
        popup.color = color;
        // C++ `popup->timer = 0` uses `ZunTimer::SetCurrent(0)`.
        popup.timer.set_current(0);
        popup.position = *position;
        // BUILT_BEFORE(102) software-vertex offset is omitted: 1.02h always
        // uses the hardware path here.
    }

    pub fn AddPopup(&mut self, position: &D3DXVECTOR3, score: i32, color: D3DCOLOR) {
        if self.next_score_popup as usize >= ASCII_SCORE_POPUPS_COUNT {
            self.next_score_popup = 0;
        }
        let index = ASCII_SCORE_POPUPS_START + self.next_score_popup as usize;
        let popup = &mut self.popups[index];
        Self::set_popup_fields(popup, position, score, color);
        self.next_score_popup += 1;
    }

    pub fn AddPopup2(&mut self, position: &D3DXVECTOR3, score: i32, color: D3DCOLOR) {
        if self.next_star_popup as usize >= ASCII_STAR_POPUPS_COUNT {
            self.next_star_popup = 0;
        }
        let index = ASCII_STAR_POPUPS_START + self.next_star_popup as usize;
        let popup = &mut self.popups[index];
        Self::set_popup_fields(popup, position, score, color);
        self.next_star_popup += 1;
    }

    pub fn create_power_up_popup(&mut self, position: &D3DXVECTOR3, color: D3DCOLOR) {
        self.AddPopup(position, -1, color);
    }

    pub fn reset_strings(&mut self) {
        self.num_strings = 0;
    }
    pub fn SetColor(&mut self, color: D3DCOLOR) {
        self.color = color;
    }
    pub fn set_scale(&mut self, x: f32, y: f32) {
        self.scale.x = x;
        self.scale.y = y;
    }
    pub fn set_is_gui_mode(&mut self, is_gui: BOOL) {
        self.is_gui = is_gui;
    }
    pub fn SetHighlight(&mut self, is_selected: BOOL) {
        self.is_selected = is_selected;
    }

    fn draw_popups(&mut self, hardware_vertex_processing: bool) {
        set_game_region_viewport();
        let anm = anm_manager();
        for index in 0..ASCII_TOTAL_POPUPS_COUNT {
            let popup = &self.popups[index];
            if popup.in_use == 0 {
                continue;
            }
            let count = popup.character_count as usize;
            if count == 0 || count > popup.digits.len() {
                continue;
            }
            self.popup_vm.pos.x = popup.position.x - count as f32 * 4.0;
            self.popup_vm.pos.y = popup.position.y;
            self.popup_vm.color = popup.color;
            for j in 0..count {
                let digit = popup.digits[count - 1 - j];
                self.popup_vm.sprite = anm.get_sprite(digit as i32 + ANM_SPRITE_SCORE_TEXT);
                if digit >= POWER_UP_DIGIT_HACK {
                    // Dimensions of the "Power Up" text.
                    self.popup_vm.matrix.m[0][0] = 48.0 / 256.0;
                    self.popup_vm.matrix.m[1][1] = 8.0 / 256.0;
                    if hardware_vertex_processing {
                        anm.draw_3d(&self.popup_vm);
                    } else {
                        anm.draw_2d(&self.popup_vm);
                    }
                    // Dimensions of normal popup text.
                    self.popup_vm.matrix.m[0][0] = 8.0 / 256.0;
                    self.popup_vm.matrix.m[1][1] = 8.0 / 256.0;
                } else {
                    anm.draw_3d(&self.popup_vm);
                }
                self.popup_vm.pos.x += 8.0;
            }
        }
    }

    pub fn DrawPopups(&mut self) {
        self.draw_popups(true);
    }
    pub fn DrawPopups2(&mut self) {
        self.draw_popups(false);
    }
}

/// Gensokyo-era method names kept as compatibility aliases.
#[allow(non_snake_case)]
impl PauseMenu {
    pub fn on_update_game_menu(&mut self) -> i32 {
        self.UpdatePauseMenu()
    }

    pub fn on_draw_game_menu(&mut self) {
        self.DrawPauseMenu();
    }

    pub fn on_update_retry_menu(&mut self) -> i32 {
        self.UpdateContinueMenu()
    }

    pub fn on_draw_retry_menu(&mut self) {
        self.DrawContinueMenu();
    }
}

/// Gensokyo-era method names kept as compatibility aliases.
#[allow(non_snake_case)]
impl AsciiText {
    pub fn initialize_vms(&mut self) {
        self.Initialize();
    }

    pub fn add_string(&mut self, position: &D3DXVECTOR3, text: &str) {
        self.AddString(position, text);
    }

    pub fn add_format_text(&mut self, position: &D3DXVECTOR3, fmt: &str, args: &[FormatArg<'_>]) {
        self.AddFormat(position, fmt, args);
    }

    pub fn draw_strings(&mut self) {
        self.DrawStrings();
    }

    pub fn create_score_popup(&mut self, position: &D3DXVECTOR3, score: i32, color: D3DCOLOR) {
        self.AddPopup(position, score, color);
    }

    pub fn create_star_popup(&mut self, position: &D3DXVECTOR3, score: i32, color: D3DCOLOR) {
        self.AddPopup2(position, score, color);
    }

    pub fn set_color(&mut self, color: D3DCOLOR) {
        self.SetColor(color);
    }

    pub fn set_is_selected(&mut self, is_selected: BOOL) {
        self.SetHighlight(is_selected);
    }

    pub fn draw_popups_with_hw_vertex_processing(&mut self) {
        self.DrawPopups();
    }

    pub fn draw_popups_without_hw_vertex_processing(&mut self) {
        self.DrawPopups2();
    }

    pub fn CreateScorePopup(&mut self, position: &D3DXVECTOR3, score: i32, color: D3DCOLOR) {
        self.AddPopup(position, score, color);
    }
}

impl Default for AsciiText {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Chain callbacks and globals.
// ---------------------------------------------------------------------------

#[allow(non_snake_case)] // C++ function names are preserved verbatim.
#[must_use]
pub extern "C" fn AsciiManager_OnUpdate(_arg: *mut c_void) -> ChainCallbackResult {
    with_ascii_manager(|mgr| {
        let (in_game_menu, in_retry_menu) =
            with_game_manager(|gm| (gm.is_in_game_menu, gm.is_in_retry_menu));
        if in_game_menu == 0 && in_retry_menu == 0 {
            let game_speed = with_supervisor(|s| s.game_speed);
            for popup in &mut mgr.popups {
                if popup.in_use == 0 {
                    continue;
                }
                popup.position.y -= 0.5 * game_speed;
                popup.timer.tick();
                if popup.timer.current > 60 {
                    popup.in_use = 0;
                }
            }
        } else if in_game_menu != 0 {
            mgr.game_menu.UpdatePauseMenu();
        }
        if in_retry_menu != 0 {
            mgr.retry_menu.UpdateContinueMenu();
        }
        ChainCallbackResult::Continue
    })
}

#[allow(non_snake_case)] // C++ function names are preserved verbatim.
#[must_use]
pub extern "C" fn AsciiManager_OnDrawMenus(_arg: *mut c_void) -> ChainCallbackResult {
    with_ascii_manager(|mgr| {
        mgr.DrawStrings();
        mgr.reset_strings();
        mgr.game_menu.DrawPauseMenu();
        mgr.retry_menu.DrawContinueMenu();
        ChainCallbackResult::Continue
    })
}

#[allow(non_snake_case)] // C++ function names are preserved verbatim.
#[must_use]
pub extern "C" fn AsciiManager_OnDrawPopups(_arg: *mut c_void) -> ChainCallbackResult {
    with_ascii_manager(|mgr| {
        if with_supervisor(|s| i32::from(s.has_d3d_hardware_vertex_processing) != FALSE) {
            mgr.DrawPopups();
        } else {
            mgr.DrawPopups2();
        }
        ChainCallbackResult::Continue
    })
}

#[allow(non_snake_case)] // C++ function names are preserved verbatim.
#[must_use]
pub extern "C" fn AsciiManager_AddedCallback(_arg: *mut c_void) -> ZunResult {
    let anm = anm_manager();
    if anm.load_anm(
        AnmFileIdx::AnmFileAscii as i32,
        "data/ascii.anm",
        ANM_OFFSET_ASCII,
    ) != ZunResult::ZunSuccess
    {
        return ZunResult::ZunError;
    }
    if anm.load_anm(
        AnmFileIdx::AnmFileAsciiS as i32,
        "data/asciis.anm",
        ANM_OFFSET_ASCIIS,
    ) != ZunResult::ZunSuccess
    {
        return ZunResult::ZunError;
    }
    if anm.load_anm(
        AnmFileIdx::AnmFileCapture as i32,
        "data/capture.anm",
        ANM_OFFSET_CAPTURE,
    ) != ZunResult::ZunSuccess
    {
        return ZunResult::ZunError;
    }
    with_ascii_manager(|mgr| mgr.Initialize());
    ZunResult::ZunSuccess
}

#[allow(non_snake_case)] // C++ function names are preserved verbatim.
#[must_use]
pub extern "C" fn AsciiManager_DeletedCallback(_arg: *mut c_void) -> ZunResult {
    let anm = anm_manager();
    anm.unload_anm(AnmFileIdx::AnmFileAscii as i32);
    anm.unload_anm(AnmFileIdx::AnmFileAsciiS as i32);
    anm.unload_anm(AnmFileIdx::AnmFileCapture as i32);
    ZunResult::ZunSuccess
}

thread_local! {
    static G_ASCII_MANAGER: std::cell::RefCell<Option<AsciiText>> =
        const { std::cell::RefCell::new(None) };
}

/// Applies `f` to the global `g_AsciiManager`, initializing it on first use.
pub fn with_ascii_manager<R>(f: impl FnOnce(&mut AsciiText) -> R) -> R {
    G_ASCII_MANAGER.with(|cell| {
        let mut slot = cell.borrow_mut();
        f(slot.get_or_insert_with(AsciiText::new))
    })
}

thread_local! {
    static ASCII_CALC_HANDLE: std::cell::Cell<*mut ChainElem> =
        const { std::cell::Cell::new(std::ptr::null_mut()) };
    static ASCII_MENUS_HANDLE: std::cell::Cell<*mut ChainElem> =
        const { std::cell::Cell::new(std::ptr::null_mut()) };
}

#[must_use]
pub fn ascii_manager_register_chain() -> ZunResult {
    with_ascii_manager(|_| {});
    let calc = func_chain().create_elem_with(
        AsciiManager_OnUpdate,
        std::ptr::null_mut(),
        Some(AsciiManager_AddedCallback as ChainAddedCallback),
        Some(AsciiManager_DeletedCallback as ChainDeletedCallback),
    );
    ASCII_CALC_HANDLE.with(|c| c.set(calc));
    if func_chain().add_to_calc_chain(calc, TH_CHAIN_PRIO_CALC_ASCIIMANAGER)
        != ZunResult::ZunSuccess
    {
        return ZunResult::ZunError;
    }
    let menus = func_chain().create_elem_with(
        AsciiManager_OnDrawMenus,
        std::ptr::null_mut(),
        None,
        None,
    );
    ASCII_MENUS_HANDLE.with(|c| c.set(menus));
    func_chain().add_to_draw_chain(menus, TH_CHAIN_PRIO_DRAW_ASCIIMANAGER_MENUS);
    let popups = func_chain().create_elem_with(
        AsciiManager_OnDrawPopups,
        std::ptr::null_mut(),
        None,
        None,
    );
    func_chain().add_to_draw_chain(popups, TH_CHAIN_PRIO_DRAW_ASCIIMANAGER_POPUPS);
    ZunResult::ZunSuccess
}

pub fn ascii_manager_cut_chain() {
    func_chain().cut(ASCII_CALC_HANDLE.with(|c| c.replace(std::ptr::null_mut())));
    func_chain().cut(ASCII_MENUS_HANDLE.with(|c| c.replace(std::ptr::null_mut())));
    // Faithful to the original: the popup chain element is never cut.
}

/// Cirno `AsciiText` static chain callbacks and registration entry points.
impl AsciiText {
    pub extern "C" fn OnUpdate(arg: *mut c_void) -> ChainCallbackResult {
        AsciiManager_OnUpdate(arg)
    }

    pub extern "C" fn OnDraw(arg: *mut c_void) -> ChainCallbackResult {
        AsciiManager_OnDrawMenus(arg)
    }

    pub extern "C" fn OnDraw2(arg: *mut c_void) -> ChainCallbackResult {
        AsciiManager_OnDrawPopups(arg)
    }

    pub extern "C" fn AddedCallback(arg: *mut c_void) -> ZunResult {
        AsciiManager_AddedCallback(arg)
    }

    pub extern "C" fn DeletedCallback(arg: *mut c_void) -> ZunResult {
        AsciiManager_DeletedCallback(arg)
    }

    pub fn RegisterChain() -> ZunResult {
        ascii_manager_register_chain()
    }

    pub fn RemoveChain() {
        ascii_manager_cut_chain();
    }
}

#[cfg(test)]
mod tests {
    use std::mem::offset_of;
    #[cfg(target_pointer_width = "32")]
    use std::mem::size_of;

    use super::*;

    #[test]
    fn buffer_sizes() {
        assert_eq!(ASCII_SCORE_POPUPS_COUNT, 512);
        assert_eq!(ASCII_STAR_POPUPS_COUNT, 3);
        assert_eq!(ASCII_TOTAL_POPUPS_COUNT, 515);
        assert_eq!(ASCII_STRING_COUNT, 256);
        assert_eq!(TEXT_RIGHT_ARROW, 0x7f);
        assert_eq!(POWER_UP_DIGIT_HACK, 10);
    }

    #[test]
    fn menu_state_values() {
        assert_eq!(UpdateGameMenuState::PauseOpening as i32, 0);
        assert_eq!(UpdateGameMenuState::QuitSelectedYes as i32, 6);
        assert_eq!(RetryGameMenuState::Opening as i32, 0);
        assert_eq!(RetryGameMenuState::SelectedNo as i32, 4);
        assert_eq!(GAME_MENU_SPRITES_END_PAUSE, 3);
        assert_eq!(RETRY_MENU_SPRITES_END, 4);
    }

    #[test]
    fn popup_digits_match_cpp() {
        assert_eq!(AsciiText::digits_for_score(0), ([0; 8], 1));
        assert_eq!(
            AsciiText::digits_for_score(123),
            ([3, 2, 1, 0, 0, 0, 0, 0], 3)
        );
        assert_eq!(
            AsciiText::digits_for_score(-1),
            ([10, 0, 0, 0, 0, 0, 0, 0], 1)
        );
    }

    #[test]
    fn field_order_invariants() {
        assert_eq!(offset_of!(AsciiManagerString, text), 0);
        assert!(offset_of!(AsciiManagerString, text) < offset_of!(AsciiManagerString, position));
        assert!(offset_of!(AsciiManagerString, position) < offset_of!(AsciiManagerString, color));
        assert!(offset_of!(AsciiManagerString, color) < offset_of!(AsciiManagerString, scale));
        assert!(
            offset_of!(AsciiManagerString, scale) < offset_of!(AsciiManagerString, is_selected)
        );
        assert!(
            offset_of!(AsciiManagerString, is_selected) < offset_of!(AsciiManagerString, is_gui)
        );
        assert_eq!(offset_of!(AsciiManagerPopup, digits), 0);
        assert!(offset_of!(AsciiManagerPopup, position) < offset_of!(AsciiManagerPopup, color));
        assert!(offset_of!(AsciiManagerPopup, color) < offset_of!(AsciiManagerPopup, timer));
        assert!(offset_of!(AsciiManagerPopup, timer) < offset_of!(AsciiManagerPopup, in_use));
        assert!(
            offset_of!(AsciiManagerPopup, in_use) < offset_of!(AsciiManagerPopup, character_count)
        );
        assert_eq!(offset_of!(PauseMenu, cur_state), 0);
        assert!(offset_of!(PauseMenu, state_timer) < offset_of!(PauseMenu, vms));
        assert!(offset_of!(PauseMenu, vms) < offset_of!(PauseMenu, background));
        assert_eq!(offset_of!(AsciiText, font_vm), 0);
        assert!(offset_of!(AsciiText, font_vm) < offset_of!(AsciiText, popup_vm));
        assert!(offset_of!(AsciiText, popup_vm) < offset_of!(AsciiText, strings));
        assert!(offset_of!(AsciiText, strings) < offset_of!(AsciiText, num_strings));
        assert!(offset_of!(AsciiText, num_strings) < offset_of!(AsciiText, color));
        assert!(offset_of!(AsciiText, color) < offset_of!(AsciiText, scale));
        assert!(offset_of!(AsciiText, is_gui) < offset_of!(AsciiText, is_selected));
        assert!(offset_of!(AsciiText, is_selected) < offset_of!(AsciiText, next_score_popup));
        assert!(offset_of!(AsciiText, next_star_popup) < offset_of!(AsciiText, unreferenced));
        assert!(offset_of!(AsciiText, unreferenced) < offset_of!(AsciiText, game_menu));
        assert!(offset_of!(AsciiText, game_menu) < offset_of!(AsciiText, retry_menu));
        assert!(offset_of!(AsciiText, retry_menu) < offset_of!(AsciiText, popups));
    }

    #[cfg(target_pointer_width = "32")]
    #[test]
    fn original_sizes() {
        assert_eq!(size_of::<AsciiManagerString>(), 0x60);
        assert_eq!(size_of::<AsciiManagerPopup>(), 0x28);
        assert_eq!(size_of::<PauseMenu>(), 0x778);
        assert_eq!(size_of::<AsciiText>(), 0xc1ac);
    }

    #[test]
    fn add_string_and_reset() {
        let mut mgr = AsciiText::new();
        mgr.SetColor(0xff010203);
        mgr.set_scale(2.0, 3.0);
        mgr.set_is_gui_mode(TRUE);
        mgr.AddString(&D3DXVECTOR3::new(1.0, 2.0, 3.0), "Hi");
        assert_eq!(mgr.num_strings, 1);
        assert_eq!(mgr.strings[0].text[0], b'H' as c_char);
        assert_eq!(mgr.strings[0].text[1], b'i' as c_char);
        assert_eq!(mgr.strings[0].text[2], 0);
        assert_eq!(mgr.strings[0].color, 0xff010203);
        assert_eq!(mgr.strings[0].scale.x, 2.0);
        assert_eq!(mgr.strings[0].is_gui, TRUE);
        mgr.reset_strings();
        assert_eq!(mgr.num_strings, 0);
        // Reusing slot 0 with a shorter string must NUL-terminate immediately.
        mgr.AddString(&D3DXVECTOR3::default(), "STAGE 3");
        mgr.reset_strings();
        mgr.AddString(&D3DXVECTOR3::default(), "112");
        assert_eq!(mgr.strings[0].text[0], b'1' as c_char);
        assert_eq!(mgr.strings[0].text[1], b'1' as c_char);
        assert_eq!(mgr.strings[0].text[2], b'2' as c_char);
        assert_eq!(mgr.strings[0].text[3], 0);
        // Raw icon bytes (0x80 BS / 0x81 END) pass through without UTF-8 encoding.
        mgr.reset_strings();
        mgr.add_bytes(&D3DXVECTOR3::default(), &[128, 129, 0]);
        assert_eq!(mgr.strings[0].text[0] as u8, 128);
        assert_eq!(mgr.strings[0].text[1] as u8, 129);
        assert_eq!(mgr.strings[0].text[2], 0);
    }

    #[test]
    fn create_score_and_star_popups() {
        let mut mgr = AsciiText::new();
        mgr.AddPopup(&D3DXVECTOR3::new(4.0, 5.0, 0.0), 45, 0xffffff);
        assert_eq!(mgr.popups[0].character_count, 2);
        assert_eq!(mgr.popups[0].digits[0], 5);
        assert_eq!(mgr.popups[0].in_use, 1);
        assert_eq!(mgr.next_score_popup, 1);
        mgr.AddPopup2(&D3DXVECTOR3::default(), -1, 0);
        assert_eq!(
            mgr.popups[ASCII_STAR_POPUPS_START].digits[0],
            POWER_UP_DIGIT_HACK
        );
        assert_eq!(mgr.next_star_popup, 1);
    }
}
