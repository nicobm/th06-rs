//! `Gui.hpp` / `Gui.cpp` — the in-game HUD, spellcard banners and MSG VM.
//!
//! Layouts are `#[repr(C)]` and keep the C++ field order. The C++ flexible
//! array members are represented by zero-length arrays, and the bitfield
//! struct is a single `u32` with accessors (Rust bitfields are not stable).
//! DirectX calls go through the no-op device in [`crate::ui::shims`].
//!
//! TODO(port): real `AnmManager`, `Stage`, `GameManager`, `Supervisor` and
//! `SoundPlayer` implementations; MSG script execution; ANM rendering.

#![allow(non_snake_case)]

use std::cell::RefCell;
use std::ffi::c_void;
#[cfg(all(test, target_pointer_width = "32"))]
use std::mem::size_of;

use crate::compat::{BOOL, D3DCOLOR, D3DXVECTOR3, FALSE, TRUE};
use crate::core::{
    button, color_combine_alpha, color_rgb, color_set_alpha, color_set_unmasked, func_chain,
    is_pressed, ramp_up, was_pressed, ChainAddedCallback, ChainCallbackResult,
    ChainDeletedCallback, ChainElem, ZunResult, ZunTimer, COLOR_BLACK, COLOR_GUI_1, COLOR_GUI_2,
    COLOR_LAVENDER, COLOR_LIGHTBLUE, COLOR_LIGHT_RED, COLOR_LIGHT_YELLOW, COLOR_PALEBLUE,
    COLOR_RED, COLOR_SUNSHINEYELLOW, COLOR_WHITE, TH_CHAIN_PRIO_CALC_GUI, TH_CHAIN_PRIO_DRAW_GUI,
};
use crate::game::{
    anm_text_size, is_valid_script_id, is_valid_sprite_id, AnmFileIdx, AnmScriptFace,
    AnmScriptFront, AnmScriptText, AnmVm, AnmVmAnchor, ANM_OFFSET_EFFECTS, ANM_OFFSET_FACE_CHARA_A,
    ANM_OFFSET_FACE_CHARA_B, ANM_OFFSET_FACE_CHARA_C, ANM_OFFSET_FACE_STAGE_A,
    ANM_OFFSET_FACE_STAGE_B, ANM_OFFSET_FACE_STAGE_C, ANM_OFFSET_FRONT, ANM_OFFSET_LOADING,
    ANM_SCRIPT_FRONT_START, ANM_SCRIPT_LOADING_SHOW_LOADING_SCREEN, ANM_SPRITE_FACE_STAGE_START,
    DEFAULT_ANM_FONT_SIZE, NO_SCRIPT, NO_SPRITE,
};
use crate::ascii::with_ascii_manager;
use crate::ui::shims::{
    self, sound_player, with_d3d_device, with_game_manager, with_supervisor, Character, Difficulty,
    FormatArg, SoundIdx, StageNumber, VertexDiffuseXyzrwh, D3DCMP_ALWAYS, D3DCMP_LESSEQUAL,
    D3DFVF_DIFFUSE,
    D3DFVF_XYZRHW, D3DPT_TRIANGLESTRIP, D3DRS_ZFUNC, D3DRS_ZWRITEENABLE, D3DTA_DIFFUSE,
    D3DTA_TEXTURE, D3DTOP_MODULATE, D3DTOP_SELECTARG1, D3DTSS_ALPHAARG1, D3DTSS_ALPHAOP,
    D3DTSS_COLORARG1, D3DTSS_COLOROP,
};

pub const MSG_SCRIPTS_PER_CHARACTER: i32 = 10;

/// `MSG_SCRIPT_ID(character, num)`
#[must_use]
pub const fn msg_script_id(character: i32, num: i32) -> i32 {
    num + character * MSG_SCRIPTS_PER_CHARACTER
}

/// `struct GuiRedrawCounters` — five 2-bit fields plus 22 bits of padding.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GuiRedrawCounters {
    /// Packed bitfields in declaration order: lifeIcons, bombIcons,
    /// powerGauge, grazeCounter, pointItemCounter (2 bits each).
    pub bits: u32,
}

impl GuiRedrawCounters {
    const fn field(self, shift: u32) -> u32 {
        (self.bits >> shift) & 3
    }

    fn set_field(&mut self, shift: u32, value: u32) {
        self.bits = (self.bits & !(3 << shift)) | ((value & 3) << shift);
    }

    #[must_use]
    pub const fn life_icons(self) -> u32 {
        self.field(0)
    }
    pub fn set_life_icons(&mut self, value: u32) {
        self.set_field(0, value);
    }
    #[must_use]
    pub const fn bomb_icons(self) -> u32 {
        self.field(2)
    }
    pub fn set_bomb_icons(&mut self, value: u32) {
        self.set_field(2, value);
    }
    #[must_use]
    pub const fn power_gauge(self) -> u32 {
        self.field(4)
    }
    pub fn set_power_gauge(&mut self, value: u32) {
        self.set_field(4, value);
    }
    #[must_use]
    pub const fn graze_counter(self) -> u32 {
        self.field(6)
    }
    pub fn set_graze_counter(&mut self, value: u32) {
        self.set_field(6, value);
    }
    #[must_use]
    pub const fn point_item_counter(self) -> u32 {
        self.field(8)
    }
    pub fn set_point_item_counter(&mut self, value: u32) {
        self.set_field(8, value);
    }

    /// Sets all five counters to 2, as `ActualAddedCallback` does.
    pub fn initialize(&mut self) {
        self.set_life_icons(2);
        self.set_bomb_icons(2);
        self.set_power_gauge(2);
        self.set_graze_counter(2);
        self.set_point_item_counter(2);
    }
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(size_of::<GuiRedrawCounters>() == 0x4);

/// `enum MsgOpcode` from `Gui.cpp`.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MsgOpcode {
    MsgDelete = 0,
    PortraitAnmScript = 1,
    PortraitAnmSprite = 2,
    TextDialogue = 3,
    Wait = 4,
    AnmInterrupt = 5,
    EclResume = 6,
    Music = 7,
    TextIntro = 8,
    StageResults = 9,
    MsgHalt = 10,
    StageEnd = 11,
    MusicFadeOut = 12,
    MsgFlagWaitSkippable = 13,
}

impl MsgOpcode {
    #[must_use]
    pub const fn try_from_raw(raw: u8) -> Option<Self> {
        match raw {
            0 => Some(Self::MsgDelete),
            1 => Some(Self::PortraitAnmScript),
            2 => Some(Self::PortraitAnmSprite),
            3 => Some(Self::TextDialogue),
            4 => Some(Self::Wait),
            5 => Some(Self::AnmInterrupt),
            6 => Some(Self::EclResume),
            7 => Some(Self::Music),
            8 => Some(Self::TextIntro),
            9 => Some(Self::StageResults),
            10 => Some(Self::MsgHalt),
            11 => Some(Self::StageEnd),
            12 => Some(Self::MusicFadeOut),
            13 => Some(Self::MsgFlagWaitSkippable),
            _ => None,
        }
    }
}

/// `struct MsgRawInstr` — a 4-byte header followed by `i32 args[]`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct MsgRawInstr {
    pub time: u16,
    pub opcode: u8,
    pub arg_size: u8,
    pub args: [i32; 0],
}

impl MsgRawInstr {
    pub const HEADER_SIZE: usize = 4;

    #[must_use]
    pub fn args_ptr(&self) -> *const u8 {
        self.args.as_ptr() as *const u8
    }
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(size_of::<MsgRawInstr>() == 0x4);

/// `struct MsgRawHeader` — `numInstrs` followed by `MsgRawInstr *instrs[]`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct MsgRawHeader {
    pub num_instrs: i32,
    pub instrs: [*mut MsgRawInstr; 0],
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(size_of::<MsgRawHeader>() == 0x4);

/// `struct MsgVm` (0x6a8 bytes on the original 32-bit build).
#[repr(C)]
#[derive(Clone, Debug, Default)]
pub struct MsgVm {
    /// Non-zero when a MSG file is loaded in `MSG_FILE_DATA`.
    pub msg_file: usize,
    /// Byte offset of the current instruction in `MSG_FILE_DATA` (0 = none).
    pub current_instr: usize,
    pub current_msg_id: i32,
    pub script_timer: ZunTimer,
    pub frames_elapsed_during_pause: i32,
    pub portraits: [AnmVm; 2],
    pub dialogue_lines: [AnmVm; 2],
    pub intro_lines: [AnmVm; 2],
    pub text_colors: [D3DCOLOR; 4],
    pub text_shadow_colors: [D3DCOLOR; 4],
    pub font_size: u32,
    pub ignore_wait_counter: u32,
    pub dialogue_skippable: u8,
    /// `alignment_padding(0x3)` in the C++ struct.
    pub alignment_padding: [u8; 3],
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(size_of::<MsgVm>() == 0x6a8);

/// `struct GuiFormattedText` (0x20 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GuiFormattedText {
    pub pos: D3DXVECTOR3,
    pub fmt_arg: i32,
    pub is_shown: BOOL,
    pub timer: ZunTimer,
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(size_of::<GuiFormattedText>() == 0x20);

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BossHealthBarState {
    Hidden = 0,
    FadingIn = 1,
    Shown = 2,
    FadingOut = 3,
}

/// `struct GuiImpl` (0x2c44 bytes on the original 32-bit build).
#[repr(C)]
#[derive(Clone, Debug, Default)]
pub struct GuiImpl {
    pub vms: [AnmVm; 26],
    pub boss_health_bar_state: u8,
    /// `alignment_padding(0x3)` in the C++ struct.
    pub alignment_padding: [u8; 3],
    pub stage_name_sprite: AnmVm,
    pub song_name_sprite: AnmVm,
    pub player_spellcard_portrait: AnmVm,
    pub enemy_spellcard_portrait: AnmVm,
    pub bomb_spellcard_name: AnmVm,
    pub enemy_spellcard_name: AnmVm,
    pub bomb_spellcard_background: AnmVm,
    pub enemy_spellcard_background: AnmVm,
    pub stage_result_screen: AnmVm,
    pub msg: MsgVm,
    pub finished_stage: BOOL,
    pub stage_score: u32,
    pub bonus_score: GuiFormattedText,
    pub full_power_mode: GuiFormattedText,
    pub spell_card_bonus: GuiFormattedText,
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(size_of::<GuiImpl>() == 0x2c44);

/// `struct Gui` (0x2c bytes on the original 32-bit build).
#[repr(C)]
pub struct Gui {
    pub redraw_frames: GuiRedrawCounters,
    /// C++ field `impl`; owned by the chain's added/deleted callbacks.
    pub r#impl: Option<Box<GuiImpl>>,
    pub bomb_name_bar_length: f32,
    pub spellcard_name_bar_length: f32,
    pub boss_ui_alpha: u32,
    pub boss_life_count: i32,
    pub spellcard_seconds_remaining: i32,
    pub last_spellcard_seconds_remaining: i32,
    pub boss_present: bool,
    /// `alignment_padding(0x3)` in the C++ struct.
    pub alignment_padding: [u8; 3],
    pub boss_health_bar_value: f32,
    /// Lags behind `boss_health_bar_value` for the fancy animation.
    pub boss_health_bar_display: f32,
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(size_of::<Gui>() == 0x2c);

/// `strlen(name) * DEFAULT_ANM_FONT_SIZE / 2.0f + 16.0f` for Shift-JIS
/// byte strings (`Gui::ShowBombNamePortrait` / `Gui::ShowSpellcard`).
#[must_use]
fn spell_name_bar_length(name: &str) -> f32 {
    crate::compat::shift_jis_byte_len(name) as f32 * DEFAULT_ANM_FONT_SIZE as f32 / 2.0 + 16.0
}

impl Default for Gui {
    fn default() -> Self {
        Self::new()
    }
}

impl Gui {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            redraw_frames: GuiRedrawCounters { bits: 0 },
            r#impl: None,
            bomb_name_bar_length: 0.0,
            spellcard_name_bar_length: 0.0,
            boss_ui_alpha: 0,
            boss_life_count: 0,
            spellcard_seconds_remaining: 0,
            last_spellcard_seconds_remaining: 0,
            boss_present: false,
            alignment_padding: [0; 3],
            boss_health_bar_value: 0.0,
            boss_health_bar_display: 0.0,
        }
    }

    /// Allocates the `GuiImpl` if `RegisterChain` has not done so yet.
    fn ensure_impl(&mut self) {
        if self.r#impl.is_none() {
            self.r#impl = Some(Box::new(GuiImpl::default()));
        }
    }

    fn imp(&mut self) -> &mut GuiImpl {
        self.r#impl.as_deref_mut().expect("GuiImpl not initialized")
    }

    #[must_use]
    pub fn IsLoadingShown(&self) -> BOOL {
        let Some(imp) = self.r#impl.as_deref() else {
            return FALSE;
        };
        (is_valid_sprite_id(imp.stage_result_screen.sprite_id as i32)
            && imp.stage_result_screen.is_stopped() != 0) as BOOL
    }

    pub fn EndBombName(&mut self) {
        if self.r#impl.is_none() {
            return;
        }
        self.imp().bomb_spellcard_name.pending_interrupt = 1;
    }

    pub fn EndSpellCardName(&mut self) {
        if self.r#impl.is_none() {
            return;
        }
        self.imp().enemy_spellcard_name.pending_interrupt = 1;
    }

    #[must_use]
    pub fn IsMsgSkippable(&self) -> BOOL {
        let Some(imp) = self.r#impl.as_deref() else {
            return FALSE;
        };
        i32::from(imp.msg.dialogue_skippable)
    }

    pub fn ShowBonusPopup(&mut self, bonus_score: i32) {
        if self.r#impl.is_none() {
            return;
        }
        let text = &mut self.imp().bonus_score;
        text.pos = D3DXVECTOR3::new(416.0, 32.0, 0.0);
        text.is_shown = TRUE;
        // C++ `timer = 0` invokes `ZunTimer::SetCurrent(0)`.
        text.timer.set_current(0);
        text.fmt_arg = bonus_score;
    }

    pub fn ShowFullPowerPopup(&mut self, fmt_arg: i32) {
        if self.r#impl.is_none() {
            return;
        }
        let text = &mut self.imp().full_power_mode;
        text.pos = D3DXVECTOR3::new(416.0, 232.0, 0.0);
        text.is_shown = TRUE;
        text.timer.set_current(0);
        text.fmt_arg = fmt_arg;
    }

    pub fn ShowSpellCardBonus(&mut self, spellcard_score: i32) {
        if self.r#impl.is_none() {
            return;
        }
        let text = &mut self.imp().spell_card_bonus;
        text.pos = D3DXVECTOR3::new(224.0, 16.0, 0.0);
        text.is_shown = TRUE;
        text.timer.set_current(0);
        text.fmt_arg = spellcard_score;
    }

    pub fn ShowBombName(&mut self, sprite: i32, bomb_name: &str) {
        if self.r#impl.is_none() {
            return;
        }
        let anm = shims::anm_manager();
        let imp = self.imp();
        anm.set_script(
            &mut imp.player_spellcard_portrait,
            AnmScriptFace::AnmScriptFaceBombPortrait as i32,
        );
        anm.set_sprite(&mut imp.player_spellcard_portrait, sprite);
        anm.set_script(
            &mut imp.bomb_spellcard_name,
            AnmScriptText::AnmScriptTextBombName as i32,
        );
        anm.draw_text_to_texture_left(
            &mut imp.bomb_spellcard_name,
            color_rgb(crate::core::COLOR_BARELY_BLUE),
            color_rgb(COLOR_BLACK),
            bomb_name,
            &[],
        );
        self.bomb_name_bar_length = spell_name_bar_length(bomb_name);
        if crate::core::built_since(crate::core::BUILD_ORDER_102G) {
            with_supervisor(|s| s.force_redraw_frames = 3);
        }
        sound_player().play_sound_id(SoundIdx::SoundSpellcard as i32);
    }

    pub fn ShowSpellCardName(&mut self, spellcard_sprite: i32, spellcard_name: &str) {
        if self.r#impl.is_none() {
            return;
        }
        let anm = shims::anm_manager();
        let imp = self.imp();
        anm.set_script(
            &mut imp.enemy_spellcard_portrait,
            AnmScriptFace::AnmScriptFaceEnemySpellcardPortrait as i32,
        );
        anm.set_sprite(
            &mut imp.enemy_spellcard_portrait,
            ANM_SPRITE_FACE_STAGE_START + spellcard_sprite,
        );
        anm.set_script(
            &mut imp.enemy_spellcard_name,
            AnmScriptText::AnmScriptTextEnemySpellcardName as i32,
        );
        anm.draw_text_to_texture_right(
            &mut imp.enemy_spellcard_name,
            color_rgb(crate::core::COLOR_BARELY_RED),
            color_rgb(COLOR_BLACK),
            spellcard_name,
            &[],
        );
        self.spellcard_name_bar_length = spell_name_bar_length(spellcard_name);
        sound_player().play_sound_id(SoundIdx::SoundSpellcard as i32);
    }

    /// `Gui::ActualAddedCallback()` — load all ANM/MSG data for this stage.
    pub fn LoadResources(&mut self) -> ZunResult {
        let not_loading_next = with_supervisor(|s| s.is_not_loading_next_stage() != FALSE);
        let anm = shims::anm_manager();
        let (character, stage_num) = with_game_manager(|gm| (gm.character as i32, gm.current_stage));
        if not_loading_next {
            self.ensure_impl();
            *self.imp() = GuiImpl::default();
            if anm.load_anm(
                AnmFileIdx::AnmFileFront as i32,
                "data/front.anm",
                ANM_OFFSET_FRONT,
            ) != ZunResult::ZunSuccess
            {
                return ZunResult::ZunError;
            }
            if anm.load_anm(
                AnmFileIdx::AnmFileLoading as i32,
                "data/loading.anm",
                ANM_OFFSET_LOADING,
            ) != ZunResult::ZunSuccess
            {
                return ZunResult::ZunError;
            }
            self.imp().stage_result_screen.sprite_id = NO_SPRITE as i16;
            match character {
                value if value == Character::Reimu as i32 => {
                    if anm.load_anm(
                        AnmFileIdx::AnmFileFaceCharaA as i32,
                        "data/face00a.anm",
                        ANM_OFFSET_FACE_CHARA_A,
                    ) != ZunResult::ZunSuccess
                    {
                        return ZunResult::ZunError;
                    }
                    if anm.load_anm(
                        AnmFileIdx::AnmFileFaceCharaB as i32,
                        "data/face00b.anm",
                        ANM_OFFSET_FACE_CHARA_B,
                    ) != ZunResult::ZunSuccess
                    {
                        return ZunResult::ZunError;
                    }
                    if anm.load_anm(
                        AnmFileIdx::AnmFileFaceCharaC as i32,
                        "data/face00c.anm",
                        ANM_OFFSET_FACE_CHARA_C,
                    ) != ZunResult::ZunSuccess
                    {
                        return ZunResult::ZunError;
                    }
                }
                value if value == Character::Marisa as i32 => {
                    if anm.load_anm(
                        AnmFileIdx::AnmFileFaceCharaA as i32,
                        "data/face01a.anm",
                        ANM_OFFSET_FACE_CHARA_A,
                    ) != ZunResult::ZunSuccess
                    {
                        return ZunResult::ZunError;
                    }
                    if anm.load_anm(
                        AnmFileIdx::AnmFileFaceCharaB as i32,
                        "data/face01b.anm",
                        ANM_OFFSET_FACE_CHARA_B,
                    ) != ZunResult::ZunSuccess
                    {
                        return ZunResult::ZunError;
                    }
                    if anm.load_anm(
                        AnmFileIdx::AnmFileFaceCharaC as i32,
                        "data/face01c.anm",
                        ANM_OFFSET_FACE_CHARA_C,
                    ) != ZunResult::ZunSuccess
                    {
                        return ZunResult::ZunError;
                    }
                }
                _ => {}
            }
        } else {
            anm.set_script(
                &mut self.imp().stage_result_screen,
                ANM_SCRIPT_LOADING_SHOW_LOADING_SCREEN,
            );
            self.imp().stage_result_screen.pending_interrupt = 1;
        }

        match stage_num {
            value if value == StageNumber::Stage1 as i32 => {
                if anm.load_anm(
                    AnmFileIdx::AnmFileFaceStageA as i32,
                    "data/face03a.anm",
                    ANM_OFFSET_FACE_STAGE_A,
                ) != ZunResult::ZunSuccess
                {
                    return ZunResult::ZunError;
                }
                if anm.load_anm(
                    AnmFileIdx::AnmFileFaceStageB as i32,
                    "data/face03b.anm",
                    ANM_OFFSET_FACE_STAGE_B,
                ) != ZunResult::ZunSuccess
                {
                    return ZunResult::ZunError;
                }
                if self.LoadMsg("data/msg1.dat") != ZunResult::ZunSuccess {
                    return ZunResult::ZunError;
                }
            }
            value if value == StageNumber::Stage2 as i32 => {
                if anm.load_anm(
                    AnmFileIdx::AnmFileFaceStageA as i32,
                    "data/face05a.anm",
                    ANM_OFFSET_FACE_STAGE_A,
                ) != ZunResult::ZunSuccess
                {
                    return ZunResult::ZunError;
                }
                if self.LoadMsg("data/msg2.dat") != ZunResult::ZunSuccess {
                    return ZunResult::ZunError;
                }
            }
            value if value == StageNumber::Stage3 as i32 => {
                if anm.load_anm(
                    AnmFileIdx::AnmFileFaceStageA as i32,
                    "data/face06a.anm",
                    ANM_OFFSET_FACE_STAGE_A,
                ) != ZunResult::ZunSuccess
                {
                    return ZunResult::ZunError;
                }
                if anm.load_anm(
                    AnmFileIdx::AnmFileFaceStageB as i32,
                    "data/face06b.anm",
                    ANM_OFFSET_FACE_STAGE_B,
                ) != ZunResult::ZunSuccess
                {
                    return ZunResult::ZunError;
                }
                if self.LoadMsg("data/msg3.dat") != ZunResult::ZunSuccess {
                    return ZunResult::ZunError;
                }
            }
            value if value == StageNumber::Stage4 as i32 => {
                if anm.load_anm(
                    AnmFileIdx::AnmFileFaceStageA as i32,
                    "data/face08a.anm",
                    ANM_OFFSET_FACE_STAGE_A,
                ) != ZunResult::ZunSuccess
                {
                    return ZunResult::ZunError;
                }
                if anm.load_anm(
                    AnmFileIdx::AnmFileFaceStageB as i32,
                    "data/face08b.anm",
                    ANM_OFFSET_FACE_STAGE_B,
                ) != ZunResult::ZunSuccess
                {
                    return ZunResult::ZunError;
                }
                if self.LoadMsg("data/msg4.dat") != ZunResult::ZunSuccess {
                    return ZunResult::ZunError;
                }
            }
            value if value == StageNumber::Stage5 as i32 => {
                if anm.load_anm(
                    AnmFileIdx::AnmFileFaceStageA as i32,
                    "data/face09a.anm",
                    ANM_OFFSET_FACE_STAGE_A,
                ) != ZunResult::ZunSuccess
                {
                    return ZunResult::ZunError;
                }
                if anm.load_anm(
                    AnmFileIdx::AnmFileFaceStageB as i32,
                    "data/face09b.anm",
                    ANM_OFFSET_FACE_STAGE_B,
                ) != ZunResult::ZunSuccess
                {
                    return ZunResult::ZunError;
                }
                if self.LoadMsg("data/msg5.dat") != ZunResult::ZunSuccess {
                    return ZunResult::ZunError;
                }
            }
            value if value == StageNumber::Stage6 as i32 => {
                if anm.load_anm(
                    AnmFileIdx::AnmFileFaceStageA as i32,
                    "data/face09b.anm",
                    ANM_OFFSET_FACE_STAGE_A,
                ) != ZunResult::ZunSuccess
                {
                    return ZunResult::ZunError;
                }
                if anm.load_anm(
                    AnmFileIdx::AnmFileFaceStageB as i32,
                    "data/face10a.anm",
                    ANM_OFFSET_FACE_STAGE_B,
                ) != ZunResult::ZunSuccess
                {
                    return ZunResult::ZunError;
                }
                if anm.load_anm(
                    AnmFileIdx::AnmFileFaceStageC as i32,
                    "data/face10b.anm",
                    ANM_OFFSET_FACE_STAGE_C,
                ) != ZunResult::ZunSuccess
                {
                    return ZunResult::ZunError;
                }
                if self.LoadMsg("data/msg6.dat") != ZunResult::ZunSuccess {
                    return ZunResult::ZunError;
                }
            }
            _ => {
                // Default: ExtraStage.
                if anm.load_anm(
                    AnmFileIdx::AnmFileFaceStageA as i32,
                    "data/face08a.anm",
                    ANM_OFFSET_FACE_STAGE_A,
                ) != ZunResult::ZunSuccess
                {
                    return ZunResult::ZunError;
                }
                if anm.load_anm(
                    AnmFileIdx::AnmFileFaceStageB as i32,
                    "data/face12a.anm",
                    ANM_OFFSET_FACE_STAGE_B,
                ) != ZunResult::ZunSuccess
                {
                    return ZunResult::ZunError;
                }
                if anm.load_anm(
                    AnmFileIdx::AnmFileFaceStageC as i32,
                    "data/face12b.anm",
                    ANM_OFFSET_FACE_STAGE_C,
                ) != ZunResult::ZunSuccess
                {
                    return ZunResult::ZunError;
                }
                if self.LoadMsg("data/msg7.dat") != ZunResult::ZunSuccess {
                    return ZunResult::ZunError;
                }
            }
        }

        if with_supervisor(|sup| sup.is_not_loading_next_stage() != FALSE) {
            for (i, vm) in self.imp().vms.iter_mut().enumerate() {
                anm.set_script(vm, ANM_SCRIPT_FRONT_START + i as i32);
            }
        }
        self.boss_present = false;
        self.imp().boss_health_bar_state = BossHealthBarState::Hidden as u8;
        self.boss_health_bar_value = 0.0;
        self.boss_health_bar_display = 0.0;
        {
            let imp = self.imp();
            anm.set_script(
                &mut imp.player_spellcard_portrait,
                AnmScriptFace::AnmScriptFaceBombPortrait as i32,
            );
            anm.set_script(
                &mut imp.enemy_spellcard_portrait,
                AnmScriptFace::AnmScriptFaceEnemySpellcardPortrait as i32,
            );
            anm.set_script(
                &mut imp.bomb_spellcard_name,
                AnmScriptText::AnmScriptTextBombName as i32,
            );
            anm.set_script(
                &mut imp.enemy_spellcard_name,
                AnmScriptText::AnmScriptTextEnemySpellcardName as i32,
            );
            anm.set_script(
                &mut imp.bomb_spellcard_background,
                AnmScriptFront::AnmScriptFrontBombNameBackground as i32,
            );
            anm.set_script(
                &mut imp.enemy_spellcard_background,
                AnmScriptFront::AnmScriptFrontEnemySpellcardBackground as i32,
            );
            for vm in [
                &mut imp.player_spellcard_portrait,
                &mut imp.bomb_spellcard_name,
                &mut imp.enemy_spellcard_portrait,
                &mut imp.enemy_spellcard_name,
            ] {
                vm.current_instruction = 0;
                vm.set_invisible();
            }
            imp.bomb_spellcard_name.font_width = DEFAULT_ANM_FONT_SIZE as u8;
            imp.bomb_spellcard_name.font_height = DEFAULT_ANM_FONT_SIZE as u8;
            imp.enemy_spellcard_name.font_width = DEFAULT_ANM_FONT_SIZE as u8;
            imp.enemy_spellcard_name.font_height = DEFAULT_ANM_FONT_SIZE as u8;
            anm.set_script(
                &mut imp.stage_name_sprite,
                AnmScriptText::AnmScriptTextStageName as i32,
            );
            anm.set_script(
                &mut imp.song_name_sprite,
                AnmScriptText::AnmScriptTextSongName as i32,
            );
            anm.draw_text_to_texture_center(
                &mut imp.stage_name_sprite,
                color_rgb(crate::core::COLOR_LIGHTCYAN),
                color_rgb(COLOR_BLACK),
                &shims::stage_name(),
                &[],
            );
            imp.song_name_sprite.font_width = DEFAULT_ANM_FONT_SIZE as u8 + 1;
            imp.song_name_sprite.font_height = DEFAULT_ANM_FONT_SIZE as u8 + 1;
            let song0 = shims::stage_song_name(0).unwrap_or_default();
            anm.draw_text_to_texture_right(
                &mut imp.song_name_sprite,
                color_rgb(crate::core::COLOR_LIGHTCYAN),
                color_rgb(COLOR_BLACK),
                shims::TH_SONG_NAME,
                &[FormatArg::Str(&song0)],
            );
            imp.msg.current_msg_id = NO_SCRIPT;
            imp.finished_stage = FALSE;
            imp.bonus_score.is_shown = FALSE;
            imp.full_power_mode.is_shown = FALSE;
            imp.spell_card_bonus.is_shown = FALSE;
        }
        self.redraw_frames.initialize();
        ZunResult::ZunSuccess
    }

    /// `Gui::LoadMsg` — reads the MSG file and relocates its instruction list.
    pub fn LoadMsg(&mut self, path: &str) -> ZunResult {
        self.FreeMsgFile();
        let bytes = match crate::core::file_system::open_path(path, FALSE) {
            Some(bytes) => bytes,
            None => {
                crate::core::GAME_ERROR_CONTEXT.with(|ctx| {
                    ctx.borrow_mut()
                        .log_fmt_str(shims::TH_ERR_GUI_MSG_FILE_CORRUPTED, &[&path]);
                });
                return ZunResult::ZunError;
            }
        };
        if bytes.len() < MsgRawInstr::HEADER_SIZE {
            return ZunResult::ZunError;
        }
        // On disk, a MSG file stores `i32 num_instrs` followed by `num_instrs`
        // 4-byte file offsets. Keep the relocated 64-bit pointer table in
        // `MSG_FILE_BUFFERS` so we don't overwrite file bytes on 64-bit hosts.
        let num_instrs = i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        if num_instrs < 0
            || MsgRawInstr::HEADER_SIZE.saturating_add(num_instrs as usize * 4) > bytes.len()
        {
            return ZunResult::ZunError;
        }
        let mut instr_offsets = Vec::with_capacity(num_instrs as usize);
        for i in 0..num_instrs as usize {
            let pos = MsgRawInstr::HEADER_SIZE + i * 4;
            let offset =
                i32::from_le_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]]);
            if offset >= 0 && (offset as usize) < bytes.len() {
                instr_offsets.push(offset as usize);
            } else {
                instr_offsets.push(0);
            }
        }
        MSG_FILE_DATA.with(|cell| {
            *cell.borrow_mut() = Some(MsgFileData {
                bytes,
                instr_offsets,
            });
        });
        {
            let imp = self.ensure_impl_then_imp();
            imp.msg.msg_file = 1;
            imp.msg.current_msg_id = NO_SCRIPT;
            imp.msg.current_instr = 0;
        }
        ZunResult::ZunSuccess
    }

    fn ensure_impl_then_imp(&mut self) -> &mut GuiImpl {
        self.ensure_impl();
        self.imp()
    }

    pub fn FreeMsgFile(&mut self) {
        if self.r#impl.is_none() {
            return;
        }
        let imp = self.imp();
        if imp.msg.msg_file == 0 {
            return;
        }
        imp.msg.msg_file = 0;
        imp.msg.current_instr = 0;
        MSG_FILE_DATA.with(|cell| {
            *cell.borrow_mut() = None;
        });
    }

    pub fn StartMsg(&mut self, msg_id: i32) {
        if self.r#impl.is_none() {
            return;
        }
        self.imp().StartMsgScript(msg_id);
        if crate::core::built_since(crate::core::BUILD_ORDER_102G) {
            with_supervisor(|s| s.force_redraw_frames = 3);
        }
    }

    #[must_use]
    pub fn MsgHoldsTimeline(&self) -> BOOL {
        let Some(imp) = self.r#impl.as_deref() else {
            return FALSE;
        };
        if imp.msg.ignore_wait_counter > 0 {
            return FALSE;
        }
        (is_valid_script_id(imp.msg.current_msg_id)) as BOOL
    }

    #[must_use]
    pub fn IsMsgRunning(&self) -> BOOL {
        let Some(imp) = self.r#impl.as_deref() else {
            return FALSE;
        };
        (is_valid_script_id(imp.msg.current_msg_id)) as BOOL
    }

    /// `Gui::UpdateStageElements()` — run all VMs and update the HUD state.
    pub fn UpdateInterface(&mut self) {
        let imp = self.r#impl.as_deref_mut().expect("GuiImpl not initialized");
        let anm = shims::anm_manager();
        let msg_id = imp.msg.current_msg_id;
        for (i, vm) in imp.vms.iter_mut().enumerate() {
            if i == 19 && !is_valid_script_id(msg_id) {
                if self.boss_present {
                    if imp.boss_health_bar_state == BossHealthBarState::Hidden as u8 {
                        anm.set_script(vm, AnmScriptFront::AnmScriptFrontEnemyTextFadeIn as i32);
                        imp.boss_health_bar_state = BossHealthBarState::FadingIn as u8;
                        self.boss_ui_alpha = 0;
                    } else {
                        if anm.run_anm(vm) != shims::SCRIPT_RUNNING {
                            imp.boss_health_bar_state = BossHealthBarState::Shown as u8;
                        }
                        if self.boss_ui_alpha < 256 - 4 {
                            self.boss_ui_alpha += 4;
                        } else {
                            self.boss_ui_alpha = 255;
                        }
                    }
                } else if imp.boss_health_bar_state != BossHealthBarState::Hidden as u8 {
                    if imp.boss_health_bar_state <= BossHealthBarState::Shown as u8 {
                        anm.set_script(vm, AnmScriptFront::AnmScriptFrontEnemyTextFadeOut as i32);
                        imp.boss_health_bar_state = BossHealthBarState::FadingOut as u8;
                    }
                    if self.boss_ui_alpha > 0 {
                        self.boss_ui_alpha -= 4;
                    } else {
                        self.boss_ui_alpha = 0;
                    }
                    if anm.run_anm(vm) != shims::SCRIPT_RUNNING {
                        imp.boss_health_bar_state = BossHealthBarState::Hidden as u8;
                        self.boss_health_bar_display = 0.0;
                        self.boss_ui_alpha = 0;
                    }
                }
                if imp.boss_health_bar_state >= BossHealthBarState::Shown as u8 {
                    if self.boss_health_bar_value > self.boss_health_bar_display {
                        self.boss_health_bar_display += 0.01;
                        if self.boss_health_bar_value < self.boss_health_bar_display {
                            self.boss_health_bar_display = self.boss_health_bar_value;
                        }
                    } else if self.boss_health_bar_value < self.boss_health_bar_display {
                        self.boss_health_bar_display -= 0.02;
                        if self.boss_health_bar_value > self.boss_health_bar_display {
                            self.boss_health_bar_display = self.boss_health_bar_value;
                        }
                    }
                }
            } else {
                anm.run_anm(vm);
            }
        }
        anm.run_anm(&mut imp.stage_name_sprite);
        anm.run_anm(&mut imp.song_name_sprite);
        anm.run_anm(&mut imp.player_spellcard_portrait);
        anm.run_anm(&mut imp.bomb_spellcard_name);
        anm.run_anm(&mut imp.enemy_spellcard_portrait);
        anm.run_anm(&mut imp.enemy_spellcard_name);
        if is_valid_sprite_id(imp.stage_result_screen.sprite_id as i32)
            && anm.run_anm(&mut imp.stage_result_screen) != shims::SCRIPT_RUNNING
        {
            imp.stage_result_screen.sprite_id = NO_SPRITE as i16;
        }
        if imp.bonus_score.is_shown != FALSE {
            if imp.bonus_score.timer.current < 30 {
                imp.bonus_score.pos.x = shims::GAME_REGION_POS_RIGHT
                    + ramp_up(-312.0, imp.bonus_score.timer.value_f32(), 30.0);
            } else {
                imp.bonus_score.pos.x = 104.0;
            }
            if imp.bonus_score.timer.current >= 250 {
                imp.bonus_score.is_shown = FALSE;
            }
            imp.bonus_score.timer.tick();
        }
        if imp.full_power_mode.is_shown != FALSE {
            if imp.full_power_mode.timer.current < 30 {
                imp.full_power_mode.pos.x = shims::GAME_REGION_POS_RIGHT
                    + -312.0 * imp.full_power_mode.timer.value_f32() / 30.0;
            } else {
                imp.full_power_mode.pos.x = 104.0;
            }
            if imp.full_power_mode.timer.current >= 180 {
                imp.full_power_mode.is_shown = FALSE;
            }
            imp.full_power_mode.timer.tick();
        }
        if imp.spell_card_bonus.is_shown != FALSE {
            if imp.spell_card_bonus.timer.current >= 280 {
                imp.spell_card_bonus.is_shown = FALSE;
            }
            imp.spell_card_bonus.timer.tick();
        }
        if imp.finished_stage == TRUE {
            let life_count = with_supervisor(|s| s.default_config.life_count);
            let stage_score = with_game_manager(|gm| {
                let score = calculate_stage_score(
                    gm.current_stage,
                    gm.graze_in_stage,
                    gm.current_power as i32,
                    gm.point_items_collected_in_stage as i32,
                    gm.get_lives(),
                    gm.get_bombs(),
                    gm.difficulty,
                    life_count,
                );
                gm.add_score(score);
                score
            });
            imp.stage_score = stage_score as u32;
            imp.finished_stage += 1;
        }
    }

    /// `Gui::DrawStageElements()`.
    pub fn DrawBanners(&mut self) {
        let imp = self.r#impl.as_deref_mut().expect("GuiImpl not initialized");
        let anm = shims::anm_manager();
        let (demo_mode, current_stage, region_pos, region_size) = with_game_manager(|gm| {
            (
                gm.demo_mode,
                gm.current_stage,
                gm.game_region_position,
                gm.game_region_size,
            )
        });
        if imp.stage_name_sprite.is_visible() != FALSE {
            let mut stage_text_pos = D3DXVECTOR3::new(168.0, 198.0, 0.0);
            if demo_mode == 0 {
                anm.draw_3d(&imp.stage_name_sprite);
                with_ascii_manager(|am| {
                    am.set_color(color_combine_alpha(
                        COLOR_SUNSHINEYELLOW,
                        imp.stage_name_sprite.color,
                    ));
                    if current_stage < StageNumber::Stage6 as i32 {
                        stage_text_pos.x = 168.0;
                        am.add_format_text(
                            &stage_text_pos,
                            "STAGE %d",
                            &[FormatArg::from(current_stage)],
                        );
                    } else if current_stage == StageNumber::Stage6 as i32 {
                        stage_text_pos.x = 136.0;
                        am.add_format_text(&stage_text_pos, "FINAL STAGE", &[]);
                    } else {
                        stage_text_pos.x = 136.0;
                        am.add_format_text(&stage_text_pos, "EXTRA STAGE", &[]);
                    }
                    am.set_color(COLOR_WHITE);
                });
            } else {
                with_ascii_manager(|am| {
                    am.set_color(color_combine_alpha(
                        COLOR_SUNSHINEYELLOW,
                        imp.stage_name_sprite.color,
                    ));
                    stage_text_pos.x = 136.0;
                    am.add_format_text(&stage_text_pos, " DEMO PLAY", &[]);
                    am.set_color(COLOR_WHITE);
                });
            }
        }
        if imp.song_name_sprite.is_visible() != FALSE && demo_mode == 0 {
            anm.draw_3d(&imp.song_name_sprite);
        }
        if imp.player_spellcard_portrait.is_visible() != FALSE {
            anm.draw_2d(&imp.player_spellcard_portrait);
        }
        if imp.enemy_spellcard_portrait.is_visible() != FALSE {
            anm.draw_2d(&imp.enemy_spellcard_portrait);
        }
        if imp.bomb_spellcard_name.is_visible() != FALSE {
            imp.bomb_spellcard_background.pos = imp.bomb_spellcard_name.pos;
            imp.bomb_spellcard_background.pos.x +=
                self.bomb_name_bar_length * 16.0 / 15.0 / 2.0 - 128.0 - 16.0;
            imp.bomb_spellcard_background.scale_x = self.bomb_name_bar_length / 14.0;
            anm.draw_2d(&imp.bomb_spellcard_background);
            anm.draw_2d(&imp.bomb_spellcard_name);
        }
        if imp.enemy_spellcard_name.is_visible() != FALSE {
            imp.enemy_spellcard_background.pos = imp.enemy_spellcard_name.pos;
            imp.enemy_spellcard_background.pos.x +=
                128.0 - self.spellcard_name_bar_length * 16.0 / 15.0 / 2.0;
            imp.enemy_spellcard_background.scale_x = self.spellcard_name_bar_length / 14.0;
            anm.draw_2d(&imp.enemy_spellcard_background);
            anm.draw_2d(&imp.enemy_spellcard_name);
        }
        if is_valid_sprite_id(imp.stage_result_screen.sprite_id as i32) {
            let vp = with_supervisor(|sup| {
                sup.viewport.x = region_pos.x as u32;
                sup.viewport.y = region_pos.y as u32;
                sup.viewport.width = region_size.x as u32;
                sup.viewport.height = region_size.y as u32;
                sup.viewport
            });
            with_d3d_device(|d| d.set_viewport(&vp));
            anm.draw_2d(&imp.stage_result_screen);
        }
    }

    /// `Gui::DrawGameScene()` — HUD icons, health bar and score text.
    pub fn DrawHud(&mut self) {
        let imp = self.r#impl.as_deref_mut().expect("GuiImpl not initialized");
        let anm = shims::anm_manager();
        let (lives, bombs, current_power, gui_score, high_score, graze_in_stage, point_items) =
            with_game_manager(|gm| {
                (
                    gm.get_lives(),
                    gm.get_bombs(),
                    gm.current_power,
                    gm.gui_score,
                    gm.high_score,
                    gm.graze_in_stage,
                    gm.point_items_collected_in_stage,
                )
            });
        if !is_valid_script_id(imp.msg.current_msg_id)
            && (self.boss_present as i32 + imp.boss_health_bar_state as i32) > 0
        {
            anm.draw_2d(&imp.vms[19]);
            {
                let vm = &mut imp.vms[21];
                vm.base.flags.set_anchor(AnmVmAnchor::AnmVmAnchorTopLeft);
                vm.scale_x = (self.boss_health_bar_display * 288.0) / 14.0;
                vm.pos.x = 96.0;
                vm.pos.y = 24.0;
                vm.pos.z = 0.0;
                anm.draw_2d(vm);
            }
            let mut text_pos = D3DXVECTOR3::new(80.0, 16.0, 0.0);
            with_ascii_manager(|am| {
                am.set_color(color_set_alpha(COLOR_LIGHT_YELLOW, self.boss_ui_alpha));
                am.add_format_text(
                    &text_pos,
                    "%d",
                    &[FormatArg::from(self.boss_life_count)],
                );
            });
            text_pos = D3DXVECTOR3::new(384.0, 16.0, 0.0);
            let boss_lives_color = if self.spellcard_seconds_remaining >= 20 {
                COLOR1
            } else if self.spellcard_seconds_remaining >= 10 {
                COLOR2
            } else if self.spellcard_seconds_remaining >= 5 {
                COLOR3
            } else {
                COLOR4
            };
            let capped = if self.spellcard_seconds_remaining < 99 {
                self.spellcard_seconds_remaining
            } else {
                99
            };
            if capped < 10
                && self.last_spellcard_seconds_remaining != self.spellcard_seconds_remaining
            {
                sound_player().play_sound_id(SoundIdx::SoundTimerWarning as i32);
            }
            with_ascii_manager(|am| {
                am.set_color(color_set_unmasked(boss_lives_color, self.boss_ui_alpha));
                am.add_format_text(&text_pos, "%.2d", &[FormatArg::from(capped)]);
                am.set_color(COLOR_WHITE);
            });
            self.last_spellcard_seconds_remaining = self.spellcard_seconds_remaining;
        }
        let (vp, min_gfx, color_comp_disabled, depth_test_disabled) = with_supervisor(|sup| {
            sup.viewport.x = 0;
            sup.viewport.y = 0;
            sup.viewport.width = shims::GAME_WINDOW_WIDTH as u32;
            sup.viewport.height = shims::GAME_WINDOW_HEIGHT as u32;
            (
                sup.viewport,
                sup.is_minimum_graphics_mode(),
                sup.is_color_compositing_disabled(),
                sup.is_depth_test_disabled(),
            )
        });
        with_d3d_device(|d| d.set_viewport(&vp));
        let vm6 = &mut imp.vms[6];
        // Vulkan/wgpu clears the full framebuffer each frame (unlike D3D8
        // SwapEffect::Copy), so redraw the entire HUD frame, labels, icons,
        // and counters every frame rather than only during intro/updates.
        if min_gfx == FALSE {
            let mut y_pos = 0.0f32;
            while y_pos < 464.0 {
                vm6.pos = D3DXVECTOR3::new(0.0, y_pos, 0.49);
                anm.draw_2d(vm6);
                y_pos += 32.0;
            }
            let mut x_pos = 416.0f32;
            while x_pos < 624.0 {
                let mut y_pos = 0.0f32;
                while y_pos < 464.0 {
                    vm6.pos = D3DXVECTOR3::new(x_pos, y_pos, 0.49);
                    anm.draw_2d(vm6);
                    y_pos += 32.0;
                }
                x_pos += 32.0;
            }
            let vm7 = &mut imp.vms[7];
            let mut x_pos = 32.0f32;
            while x_pos < 416.0 {
                vm7.pos = D3DXVECTOR3::new(x_pos, 0.0, 0.49);
                anm.draw_2d(vm7);
                x_pos += 32.0;
            }
            let vm8 = &mut imp.vms[8];
            let mut x_pos = 32.0f32;
            while x_pos < 416.0 {
                vm8.pos = D3DXVECTOR3::new(x_pos, 464.0, 0.49);
                anm.draw_2d(vm8);
                x_pos += 32.0;
            }
            anm.draw_2d_rotated(&imp.vms[5]);
            anm.draw_2d_rotated(&imp.vms[0]);
            anm.draw_2d_rotated(&imp.vms[1]);
            anm.draw_2d_rotated(&imp.vms[3]);
            anm.draw_2d_rotated(&imp.vms[4]);
            anm.draw_2d_rotated(&imp.vms[2]);
            for vm in &imp.vms[9..=15] {
                anm.draw_2d(vm);
            }
            self.redraw_frames.initialize();
        }
        if min_gfx == FALSE {
            let vm = &mut imp.vms[22];
            let x_pos = 496.0f32;
            vm.pos = D3DXVECTOR3::new(x_pos, 58.0, 0.49);
            anm.draw_2d(vm);
            vm.pos = D3DXVECTOR3::new(x_pos, 82.0, 0.49);
            anm.draw_2d(vm);
            if self.redraw_frames.life_icons() != 0 {
                vm.pos = D3DXVECTOR3::new(x_pos, 122.0, 0.49);
                anm.draw_2d(vm);
            }
            if self.redraw_frames.bomb_icons() != 0 {
                vm.pos = D3DXVECTOR3::new(x_pos, 146.0, 0.49);
                anm.draw_2d(vm);
            }
            if self.redraw_frames.power_gauge() != 0 {
                vm.pos = D3DXVECTOR3::new(x_pos, 186.0, 0.49);
                anm.draw_2d(vm);
            }
            if self.redraw_frames.graze_counter() != 0 {
                vm.pos = D3DXVECTOR3::new(x_pos, 206.0, 0.49);
                anm.draw_2d(vm);
            }
            if self.redraw_frames.point_item_counter() != 0 {
                vm.pos = D3DXVECTOR3::new(x_pos, 226.0, 0.49);
                anm.draw_2d(vm);
            }
            vm.pos = D3DXVECTOR3::new(488.0, 464.0, 0.49);
            anm.draw_2d(vm);
            vm.pos = D3DXVECTOR3::new(0.0, 464.0, 0.49);
            anm.draw_2d(vm);
        }
        if self.redraw_frames.life_icons() != 0 || min_gfx != FALSE {
            let vm = &mut imp.vms[16];
            let mut x_pos = 496.0f32;
            for _ in 0..lives {
                vm.pos = D3DXVECTOR3::new(x_pos, 122.0, 0.49);
                anm.draw_2d(vm);
                x_pos += 16.0;
            }
        }
        if self.redraw_frames.bomb_icons() != 0 || min_gfx != FALSE {
            let vm = &mut imp.vms[17];
            let mut x_pos = 496.0f32;
            for _ in 0..bombs {
                vm.pos = D3DXVECTOR3::new(x_pos, 146.0, 0.49);
                anm.draw_2d(vm);
                x_pos += 16.0;
            }
        }
        if self.redraw_frames.power_gauge() != 0 || min_gfx != FALSE {
            let mut vertices = [VertexDiffuseXyzrwh::default(); 4];
            if current_power > 0 {
                vertices[0].position = D3DXVECTOR3::new(496.0, 186.0, 0.1);
                vertices[1].position =
                    D3DXVECTOR3::new(current_power as f32 + 496.0, 186.0, 0.1);
                vertices[2].position = D3DXVECTOR3::new(496.0, 202.0, 0.1);
                vertices[3].position =
                    D3DXVECTOR3::new(current_power as f32 + 496.0, 202.0, 0.1);
                vertices[0].diffuse = 0xe0e0e0ff;
                vertices[2].diffuse = 0xe0e0e0ff;
                vertices[1].diffuse = 0x80e0e0ff;
                vertices[3].diffuse = 0x80e0e0ff;
                for vertex in &mut vertices {
                    vertex.position_w = 1.0;
                }
                let quad = vertices.map(|v| (v.position.x, v.position.y, v.position.z, v.diffuse));
                with_d3d_device(|d3d| {
                    if color_comp_disabled == FALSE {
                        d3d.set_texture_stage_state(0, D3DTSS_ALPHAOP, D3DTOP_SELECTARG1);
                        d3d.set_texture_stage_state(0, D3DTSS_COLOROP, D3DTOP_SELECTARG1);
                    }
                    d3d.set_texture_stage_state(0, D3DTSS_ALPHAARG1, D3DTA_DIFFUSE);
                    d3d.set_texture_stage_state(0, D3DTSS_COLORARG1, D3DTA_DIFFUSE);
                    if depth_test_disabled == FALSE {
                        d3d.set_render_state(D3DRS_ZFUNC, D3DCMP_ALWAYS);
                        d3d.set_render_state(D3DRS_ZWRITEENABLE, FALSE as u32);
                    }
                    d3d.set_vertex_shader(D3DFVF_DIFFUSE | D3DFVF_XYZRHW);
                    d3d.draw_primitive_up(D3DPT_TRIANGLESTRIP, 2, &quad);
                });
                anm.clear_vertex_shader();
                anm.clear_color_op();
                anm.clear_blend_mode();
                anm.clear_z_write();
                with_d3d_device(|d3d| {
                    if color_comp_disabled == FALSE {
                        d3d.set_texture_stage_state(0, D3DTSS_ALPHAOP, D3DTOP_MODULATE);
                        d3d.set_texture_stage_state(0, D3DTSS_COLOROP, D3DTOP_MODULATE);
                    }
                    d3d.set_texture_stage_state(0, D3DTSS_ALPHAARG1, D3DTA_TEXTURE);
                    d3d.set_texture_stage_state(0, D3DTSS_COLORARG1, D3DTA_TEXTURE);
                });
                if current_power >= shims::MAX_POWER as u16 {
                    let vm = &mut imp.vms[18];
                    vm.pos = D3DXVECTOR3::new(496.0, 186.0, 0.0);
                    anm.draw_2d(vm);
                }
            }
            if (current_power as i32) < shims::MAX_POWER {
                with_ascii_manager(|am| {
                    am.add_format_text(
                        &D3DXVECTOR3::new(496.0, 186.0, 0.0),
                        "%d",
                        &[FormatArg::from(current_power as i32)],
                    );
                });
            }
        }
        with_ascii_manager(|am| {
            let mut elem_pos = D3DXVECTOR3::new(496.0, 82.0, 0.0);
            am.add_format_text(&elem_pos, "%.9d", &[FormatArg::from(gui_score as i32)]);
            elem_pos = D3DXVECTOR3::new(496.0, 58.0, 0.0);
            am.add_format_text(&elem_pos, "%.9d", &[FormatArg::from(high_score as i32)]);
            if self.redraw_frames.graze_counter() != 0 || min_gfx != FALSE {
                elem_pos = D3DXVECTOR3::new(496.0, 206.0, 0.0);
                am.add_format_text(&elem_pos, "%d", &[FormatArg::from(graze_in_stage)]);
            }
            if self.redraw_frames.point_item_counter() != 0 || min_gfx != FALSE {
                elem_pos = D3DXVECTOR3::new(496.0, 226.0, 0.0);
                am.add_format_text(&elem_pos, "%d", &[FormatArg::from(point_items as i32)]);
            }
        });
        if self.redraw_frames.life_icons() != 0 {
            let value = self.redraw_frames.life_icons() - 1;
            self.redraw_frames.set_life_icons(value);
        }
        if self.redraw_frames.power_gauge() != 0 {
            let value = self.redraw_frames.power_gauge() - 1;
            self.redraw_frames.set_power_gauge(value);
        }
        if self.redraw_frames.bomb_icons() != 0 {
            let value = self.redraw_frames.bomb_icons() - 1;
            self.redraw_frames.set_bomb_icons(value);
        }
        if self.redraw_frames.graze_counter() != 0 {
            let value = self.redraw_frames.graze_counter() - 1;
            self.redraw_frames.set_graze_counter(value);
        }
        if self.redraw_frames.point_item_counter() != 0 {
            let value = self.redraw_frames.point_item_counter() - 1;
            self.redraw_frames.set_point_item_counter(value);
        }
    }
}

const COLOR1: D3DCOLOR = 0xa0d0ff;
const COLOR2: D3DCOLOR = 0xa080ff;
const COLOR3: D3DCOLOR = 0xe080c0;
const COLOR4: D3DCOLOR = 0xff4040;

/// The stage-score formula from `Gui::UpdateStageElements`, extracted so it
/// can be exercised without a live game. Integer wrapping matches the C++
/// arithmetic on overflow.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn calculate_stage_score(
    stage: i32,
    graze: i32,
    power: i32,
    point_items: i32,
    lives: i32,
    bombs: i32,
    difficulty: i32,
    life_count: u8,
) -> i32 {
    let mut score = stage.wrapping_mul(1000);
    score = score.wrapping_add(graze.wrapping_mul(10));
    score = score.wrapping_add(power.wrapping_mul(100));
    score = score.wrapping_mul(point_items);
    if stage >= StageNumber::Stage6 as i32 {
        score = score.wrapping_add(lives.wrapping_mul(3_000_000));
        score = score.wrapping_add(bombs.wrapping_mul(1_000_000));
    }
    match difficulty {
        value if value == Difficulty::Easy as i32 => {
            score = score.wrapping_div(2);
            score = score.wrapping_sub(score % 10);
        }
        value if value == Difficulty::Hard as i32 => {
            score = score.wrapping_mul(12).wrapping_div(10);
            score = score.wrapping_sub(score % 10);
        }
        value if value == Difficulty::Lunatic as i32 => {
            score = score.wrapping_mul(15).wrapping_div(10);
            score = score.wrapping_sub(score % 10);
        }
        value if value == Difficulty::Extra as i32 => {
            score = score.wrapping_mul(2);
            score = score.wrapping_sub(score % 10);
        }
        _ => {}
    }
    match life_count {
        3 => {
            score = score.wrapping_mul(5).wrapping_div(10);
            score = score.wrapping_sub(score % 10);
        }
        4 => {
            score = score.wrapping_mul(2).wrapping_div(10);
            score = score.wrapping_sub(score % 10);
        }
        _ => {}
    }
    score
}

struct MsgFileData {
    bytes: Vec<u8>,
    instr_offsets: Vec<usize>,
}

thread_local! {
    /// Owns the byte buffer and instruction offset table behind `MsgVm::msg_file`.
    static MSG_FILE_DATA: RefCell<Option<MsgFileData>> = const { RefCell::new(None) };
}

// ---------------------------------------------------------------------------
// MSG argument helpers. `GET_ARG(type, num)` indexes a byte offset into the
// instruction's argument block; all access is unaligned like the C++ cast.
// ---------------------------------------------------------------------------

#[must_use]
fn int_arg(args: &[u8], num: usize) -> i32 {
    let at = num * std::mem::size_of::<i32>();
    args.get(at..at + 4)
        .map_or(0, |b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

#[must_use]
fn byte_arg(args: &[u8], num: usize) -> u8 {
    args.get(num).copied().unwrap_or(0)
}

#[must_use]
fn short_arg(args: &[u8], num: usize) -> i16 {
    let at = num * std::mem::size_of::<i16>();
    args.get(at..at + 2)
        .map_or(0, |b| i16::from_le_bytes([b[0], b[1]]))
}

#[must_use]
fn c_string_slice(args: &[u8], start: usize) -> String {
    let Some(tail) = args.get(start..) else {
        return String::new();
    };
    let end = tail.iter().position(|&b| b == 0).unwrap_or(tail.len());
    crate::compat::decode_shift_jis(&tail[..end])
}

impl GuiImpl {
    pub fn StartMsgScript(&mut self, msg_id: i32) {
        if self.msg_file_num_instrs() <= msg_id {
            return;
        }
        let msg_file = self.msg.msg_file;
        self.msg = MsgVm::default();
        self.msg.current_msg_id = msg_id;
        self.msg.msg_file = msg_file;
        self.msg.current_instr = MSG_FILE_DATA.with(|cell| {
            cell.borrow()
                .as_ref()
                .and_then(|data| usize::try_from(msg_id).ok().and_then(|i| data.instr_offsets.get(i).copied()))
                .unwrap_or(0)
        });
        self.msg.dialogue_lines[0].script_id = NO_SCRIPT as i16;
        self.msg.dialogue_lines[1].script_id = NO_SCRIPT as i16;
        self.msg.font_size = DEFAULT_ANM_FONT_SIZE as u32;
        self.msg.text_colors[0] = color_rgb(COLOR_GUI_1);
        self.msg.text_colors[1] = color_rgb(COLOR_GUI_2);
        self.msg.text_shadow_colors[0] = color_rgb(COLOR_BLACK);
        self.msg.text_shadow_colors[1] = color_rgb(COLOR_BLACK);
        self.msg.dialogue_skippable = true as u8;
        let current_stage = with_game_manager(|gm| gm.current_stage);
        let anm = shims::anm_manager();
        if current_stage == StageNumber::Stage6 as i32
            && (msg_id == msg_script_id(Character::Reimu as i32, 0)
                || msg_id == msg_script_id(Character::Marisa as i32, 0))
        {
            anm.load_anm(
                AnmFileIdx::AnmFileEffects as i32,
                "data/eff06.anm",
                ANM_OFFSET_EFFECTS,
            );
        } else if current_stage == StageNumber::ExtraStage as i32
            && (msg_id == msg_script_id(Character::Reimu as i32, 0)
                || msg_id == msg_script_id(Character::Marisa as i32, 0))
        {
            anm.load_anm(
                AnmFileIdx::AnmFileEffects as i32,
                "data/eff07.anm",
                ANM_OFFSET_EFFECTS,
            );
            anm.load_anm(
                AnmFileIdx::AnmFileFaceStageA as i32,
                "data/face12c.anm",
                ANM_OFFSET_FACE_STAGE_A,
            );
        }
    }

    fn msg_file_num_instrs(&self) -> i32 {
        if self.msg.msg_file == 0 {
            return 0;
        }
        MSG_FILE_DATA.with(|cell| {
            cell.borrow()
                .as_ref()
                .map_or(0, |data| data.instr_offsets.len() as i32)
        })
    }

    pub fn RunMsg(&mut self) -> ZunResult {
        if !is_valid_script_id(self.msg.current_msg_id) || self.msg.current_instr == 0 {
            return ZunResult::ZunError;
        }
        if self.msg.ignore_wait_counter > 0 {
            self.msg.ignore_wait_counter -= 1;
        }
        if self.msg.dialogue_skippable != 0 && is_pressed(button::TH_BUTTON_SKIP) {
            let time = MSG_FILE_DATA.with(|cell| {
                cell.borrow().as_ref().and_then(|data| {
                    let off = self.msg.current_instr;
                    data.bytes
                        .get(off..off + 2)
                        .map(|b| u16::from_le_bytes([b[0], b[1]]) as i32)
                })
            });
            if let Some(time) = time {
                self.msg.script_timer.set_current(time);
            }
        }

        let anm = shims::anm_manager();
        let mut skip_time = false;
        'msg_loop: loop {
            if self.msg.current_instr == 0 {
                return ZunResult::ZunError;
            }
            let Some((time, opcode, arg_size, args)) = MSG_FILE_DATA.with(|cell| {
                let borrow = cell.borrow();
                let data = borrow.as_ref()?;
                let off = self.msg.current_instr;
                let hdr = data.bytes.get(off..off + MsgRawInstr::HEADER_SIZE)?;
                let time = u16::from_le_bytes([hdr[0], hdr[1]]) as i32;
                let opcode = hdr[2];
                let arg_size = hdr[3];
                let args_start = off + MsgRawInstr::HEADER_SIZE;
                let args_end = (args_start + arg_size as usize).min(data.bytes.len());
                // Copy full tail if arg_size is smaller than a C-string, or just the needed slice.
                let tail_end = args_end.max(data.bytes.len().min(args_start + 256));
                let args = data.bytes.get(args_start..tail_end).unwrap_or(&[]).to_vec();
                Some((time, opcode, arg_size, args))
            }) else {
                return ZunResult::ZunError;
            };
            if self.msg.script_timer.current < time {
                break 'msg_loop;
            }
            match MsgOpcode::try_from_raw(opcode) {
                Some(MsgOpcode::MsgDelete) => {
                    self.msg.current_msg_id = NO_SCRIPT;
                    return ZunResult::ZunError;
                }
                Some(MsgOpcode::PortraitAnmScript) => {
                    let (who, script) = (short_arg(&args, 0), short_arg(&args, 1));
                    let base = AnmScriptFace::AnmScriptFaceStart as i32;
                    let script_id = script as i32 + if who == 0 { base } else { base + 2 };
                    if (who as usize) < self.msg.portraits.len() {
                        anm.set_script(&mut self.msg.portraits[who as usize], script_id);
                    }
                }
                Some(MsgOpcode::PortraitAnmSprite) => {
                    let (who, sprite) = (short_arg(&args, 0), short_arg(&args, 1));
                    let base = AnmScriptFace::AnmScriptFaceStart as i32;
                    let sprite_id = sprite as i32 + if who == 0 { base } else { base + 8 };
                    if (who as usize) < self.msg.portraits.len() {
                        anm.set_sprite(&mut self.msg.portraits[who as usize], sprite_id);
                    }
                }
                Some(MsgOpcode::TextDialogue) => {
                    let (color_idx, line_idx) = (short_arg(&args, 0), short_arg(&args, 1));
                    let color = (color_idx as usize).min(self.msg.text_colors.len() - 1);
                    let line = line_idx as usize;
                    if line < self.msg.dialogue_lines.len() {
                        if line_idx == 0
                            && is_valid_script_id(self.msg.dialogue_lines[1].script_id as i32)
                        {
                            anm.draw_text_to_texture_left(
                                &mut self.msg.dialogue_lines[1],
                                self.msg.text_colors[color],
                                self.msg.text_shadow_colors[color],
                                " ",
                                &[],
                            );
                        }
                        anm.set_script(
                            &mut self.msg.dialogue_lines[line],
                            AnmScriptText::AnmScriptTextDialogueLines as i32 + line_idx as i32,
                        );
                        self.msg.dialogue_lines[line].font_width = self.msg.font_size as u8;
                        self.msg.dialogue_lines[line].font_height = self.msg.font_size as u8;
                        let text = c_string_slice(&args, 4);
                        anm.draw_text_to_texture_left(
                            &mut self.msg.dialogue_lines[line],
                            self.msg.text_colors[color],
                            self.msg.text_shadow_colors[color],
                            &text,
                            &[],
                        );
                        self.msg.frames_elapsed_during_pause = 0;
                    }
                }
                Some(MsgOpcode::Wait) => {
                    if self.msg.dialogue_skippable == 0 || !is_pressed(button::TH_BUTTON_SKIP) {
                        let wait = int_arg(&args, 0);
                        if !was_pressed(button::TH_BUTTON_SHOOT)
                            || self.msg.frames_elapsed_during_pause < 8
                        {
                            if self.msg.frames_elapsed_during_pause >= wait {
                                // C++ `break`: fall through to the next instr.
                            } else {
                                self.msg.frames_elapsed_during_pause += 1;
                                skip_time = true;
                                break 'msg_loop;
                            }
                        }
                    }
                }
                Some(MsgOpcode::AnmInterrupt) => {
                    let (who, interrupt) = (short_arg(&args, 0), byte_arg(&args, 2));
                    if who >= 0 {
                        if (who as usize) < self.msg.portraits.len() {
                            self.msg.portraits[who as usize].pending_interrupt = interrupt as i16;
                        } else if (who as usize - self.msg.portraits.len())
                            < self.msg.dialogue_lines.len()
                        {
                            let idx = who as usize - self.msg.portraits.len();
                            self.msg.dialogue_lines[idx].pending_interrupt = interrupt as i16;
                        }
                    }
                }
                Some(MsgOpcode::EclResume) => {
                    self.msg.ignore_wait_counter += 1;
                }
                Some(MsgOpcode::Music) => {
                    let music_idx = int_arg(&args, 0);
                    anm.set_script(
                        &mut self.song_name_sprite,
                        AnmScriptText::AnmScriptTextSongName as i32,
                    );
                    let song = &mut self.song_name_sprite;
                    song.font_width = DEFAULT_ANM_FONT_SIZE as u8 + 1;
                    song.font_height = DEFAULT_ANM_FONT_SIZE as u8 + 1;
                    let idx = music_idx as usize;
                    if let Some(song_name) = shims::stage_song_name(idx) {
                        anm.draw_text_to_texture_right(
                            song,
                            color_rgb(crate::core::COLOR_LIGHTCYAN),
                            color_rgb(COLOR_BLACK),
                            shims::TH_SONG_NAME,
                            &[FormatArg::Str(&song_name)],
                        );
                    }
                    if crate::system::supervisor::play_midi_file(music_idx) != FALSE
                        && let Some(song_path) = shims::stage_song_path(idx)
                    {
                        let _ = crate::system::supervisor::play_audio(&song_path);
                    }
                }
                Some(MsgOpcode::TextIntro) => {
                    let (color_idx, line_idx) = (short_arg(&args, 0), short_arg(&args, 1));
                    let color = (color_idx as usize).min(self.msg.text_colors.len() - 1);
                    let line = line_idx as usize;
                    if line < self.msg.intro_lines.len() {
                        anm.set_script(
                            &mut self.msg.intro_lines[line],
                            AnmScriptText::AnmScriptTextIntroLines as i32 + line_idx as i32,
                        );
                        let text = c_string_slice(&args, 4);
                        anm.draw_text_to_texture_right(
                            &mut self.msg.intro_lines[line],
                            self.msg.text_colors[color],
                            self.msg.text_shadow_colors[color],
                            &text,
                            &[],
                        );
                        self.msg.frames_elapsed_during_pause = 0;
                    }
                }
                Some(MsgOpcode::StageResults) => {
                    self.finished_stage = TRUE;
                    let stage = with_game_manager(|gm| gm.current_stage);
                    if stage < StageNumber::Stage6 as i32 {
                        anm.set_script(
                            &mut self.stage_result_screen,
                            ANM_SCRIPT_LOADING_SHOW_LOADING_SCREEN,
                        );
                    } else {
                        // TODO: prevent earning extra lives during the tally.
                        with_game_manager(|gm| gm.lives_earned = -1);
                    }
                }
                Some(MsgOpcode::MsgHalt) => {
                    skip_time = true;
                    break 'msg_loop;
                }
                Some(MsgOpcode::MusicFadeOut) => {
                    let _ = crate::system::supervisor::fade_out_music(4.0);
                }
                Some(MsgOpcode::StageEnd) => {
                    let next_state = with_game_manager(|gm| {
                        gm.gui_score = gm.score;
                        if gm.is_in_practice_mode != 0 {
                            gm.gui_score = gm.score;
                            return shims::SupervisorState::ResultScreenFromGame as i32;
                        }
                        if gm.current_stage < StageNumber::Stage5 as i32
                            || (gm.difficulty != Difficulty::Easy as i32
                                && gm.current_stage == StageNumber::Stage5 as i32)
                        {
                            shims::SupervisorState::NextStage as i32
                        } else if gm.is_in_replay == FALSE {
                            if gm.difficulty == Difficulty::Extra as i32 {
                                gm.is_game_completed = 1;
                                gm.gui_score = gm.score;
                                shims::SupervisorState::ResultScreenFromGame as i32
                            } else {
                                shims::SupervisorState::Ending as i32
                            }
                        } else {
                            shims::SupervisorState::MainMenuReplay as i32
                        }
                    });
                    with_supervisor(|s| s.cur_state = next_state);
                    skip_time = true;
                    break 'msg_loop;
                }
                Some(MsgOpcode::MsgFlagWaitSkippable) => {
                    self.msg.dialogue_skippable = byte_arg(&args, 0);
                }
                None => {}
            }
            // `currentInstr = OFFSET_PTR(currentInstr + 1, argSize)`.
            self.msg.current_instr += MsgRawInstr::HEADER_SIZE + arg_size as usize;
        }
        if !skip_time {
            self.msg.script_timer.tick();
        }
        anm.run_anm(&mut self.msg.portraits[0]);
        anm.run_anm(&mut self.msg.portraits[1]);
        anm.run_anm(&mut self.msg.dialogue_lines[0]);
        anm.run_anm(&mut self.msg.dialogue_lines[1]);
        anm.run_anm(&mut self.msg.intro_lines[0]);
        anm.run_anm(&mut self.msg.intro_lines[1]);
        if self.msg.script_timer.current < 60
            && self.msg.dialogue_skippable != 0
            && is_pressed(button::TH_BUTTON_SKIP)
        {
            self.msg.script_timer.set_current(60);
        }
        ZunResult::ZunSuccess
    }

    /// `GuiImpl::DrawDialogue()` — draws the translucent dialogue box.
    pub fn DrawMsg(&mut self) -> ZunResult {
        if !is_valid_script_id(self.msg.current_msg_id) {
            return ZunResult::ZunError;
        }
        let (current_stage, region_pos, region_size) = with_game_manager(|gm| {
            (
                gm.current_stage,
                gm.game_region_position,
                gm.game_region_size,
            )
        });
        if current_stage == StageNumber::Stage6 as i32
            && (self.msg.current_msg_id == msg_script_id(Character::Reimu as i32, 1)
                || self.msg.current_msg_id == msg_script_id(Character::Marisa as i32, 1))
        {
            return ZunResult::ZunSuccess;
        }
        let dialogue_box_height = if self.msg.script_timer.current < 60 {
            // C++ casts the whole ZunTimer (`current + subFrame`).
            self.msg.script_timer.value_f32() * 48.0 / 60.0
        } else {
            48.0
        };
        let center_x = region_pos.x + (region_size.x - 256.0) / 2.0;
        let left = center_x - 16.0;
        let right = center_x + 256.0 + 16.0;
        let mut vertices = [VertexDiffuseXyzrwh::default(); 4];
        vertices[0].position = D3DXVECTOR3::new(left, 384.0, 0.0);
        vertices[1].position = D3DXVECTOR3::new(right, 384.0, 0.0);
        vertices[2].position = D3DXVECTOR3::new(left, 384.0 + dialogue_box_height, 0.0);
        vertices[3].position = D3DXVECTOR3::new(right, 384.0 + dialogue_box_height, 0.0);
        vertices[0].diffuse = color_set_alpha(COLOR_BLACK, 0xd0);
        vertices[1].diffuse = vertices[0].diffuse;
        vertices[2].diffuse = color_set_alpha(COLOR_BLACK, 0x90);
        vertices[3].diffuse = vertices[2].diffuse;
        for vertex in &mut vertices {
            vertex.position_w = 1.0;
        }
        let anm = shims::anm_manager();
        anm.draw_2d(&self.msg.portraits[0]);
        anm.draw_2d(&self.msg.portraits[1]);
        let (color_comp_disabled, depth_test_disabled) = with_supervisor(|sup| {
            (
                sup.is_color_compositing_disabled(),
                sup.is_depth_test_disabled(),
            )
        });
        let quad = vertices.map(|v| (v.position.x, v.position.y, v.position.z, v.diffuse));
        with_d3d_device(|d3d| {
            if color_comp_disabled == FALSE {
                d3d.set_texture_stage_state(0, D3DTSS_ALPHAOP, D3DTOP_SELECTARG1);
                d3d.set_texture_stage_state(0, D3DTSS_COLOROP, D3DTOP_SELECTARG1);
            }
            d3d.set_texture_stage_state(0, D3DTSS_ALPHAARG1, D3DTA_DIFFUSE);
            d3d.set_texture_stage_state(0, D3DTSS_COLORARG1, D3DTA_DIFFUSE);
            if depth_test_disabled == FALSE {
                d3d.set_render_state(D3DRS_ZWRITEENABLE, FALSE as u32);
            }
            d3d.set_vertex_shader(D3DFVF_DIFFUSE | D3DFVF_XYZRHW);
            d3d.draw_primitive_up(D3DPT_TRIANGLESTRIP, 2, &quad);
        });
        anm.clear_vertex_shader();
        anm.clear_color_op();
        anm.clear_blend_mode();
        anm.clear_z_write();
        with_d3d_device(|d3d| {
            if color_comp_disabled == FALSE {
                d3d.set_texture_stage_state(0, D3DTSS_ALPHAOP, D3DTOP_MODULATE);
                d3d.set_texture_stage_state(0, D3DTSS_COLOROP, D3DTOP_MODULATE);
            }
            d3d.set_texture_stage_state(0, D3DTSS_ALPHAARG1, D3DTA_TEXTURE);
            d3d.set_texture_stage_state(0, D3DTSS_COLORARG1, D3DTA_TEXTURE);
        });
        anm.draw_2d(&self.msg.dialogue_lines[0]);
        anm.draw_2d(&self.msg.dialogue_lines[1]);
        anm.draw_2d(&self.msg.intro_lines[0]);
        anm.draw_2d(&self.msg.intro_lines[1]);
        ZunResult::ZunSuccess
    }
}

#[allow(non_snake_case)] // C++ function names are preserved verbatim.
#[must_use]
pub extern "C" fn Gui_OnUpdate(_arg: *mut c_void) -> ChainCallbackResult {
    with_gui(|gui| {
        if with_game_manager(|gm| gm.is_time_stopped) != 0 {
            return ChainCallbackResult::Continue;
        }
        gui.UpdateInterface();
        gui.imp().RunMsg();
        ChainCallbackResult::Continue
    })
}

#[allow(non_snake_case)] // C++ function names are preserved verbatim.
#[must_use]
pub extern "C" fn Gui_OnDraw(_arg: *mut c_void) -> ChainCallbackResult {
    with_gui(|gui| {
        with_d3d_device(|d| d.set_render_state(D3DRS_ZFUNC, D3DCMP_ALWAYS));
        let finished = { gui.imp().finished_stage };
        if finished != FALSE {
            let (
                current_stage,
                current_power,
                graze_in_stage,
                point_items,
                lives,
                bombs,
                difficulty,
                practice,
            ) = with_game_manager(|gm| {
                (
                    gm.current_stage,
                    gm.current_power as i32,
                    gm.graze_in_stage,
                    gm.point_items_collected_in_stage as i32,
                    gm.get_lives(),
                    gm.get_bombs(),
                    gm.difficulty,
                    gm.is_in_practice_mode,
                )
            });
            let stage_score = gui.imp().stage_score as i32;
            let life_count = with_supervisor(|s| s.default_config.life_count);
            let mut string_pos = D3DXVECTOR3::new(
                shims::GAME_REGION_POS_X + 42.0,
                shims::GAME_REGION_POS_Y + 112.0,
                0.0,
            );
            with_ascii_manager(|am| {
                am.set_color(COLOR_SUNSHINEYELLOW);
                if current_stage < StageNumber::Stage6 as i32 {
                    am.add_format_text(&string_pos, "Stage Clear\n\n", &[]);
                } else {
                    am.add_format_text(&string_pos, "All Clear!\n\n", &[]);
                }
                string_pos.y += 32.0;
                am.set_color(COLOR_WHITE);
                am.add_format_text(
                    &string_pos,
                    "Stage * 1000 = %5d\n",
                    &[FormatArg::from(current_stage * 1000)],
                );
                string_pos.y += 16.0;
                am.set_color(COLOR_LAVENDER);
                am.add_format_text(
                    &string_pos,
                    "Power *  100 = %5d\n",
                    &[FormatArg::from(current_power * 100)],
                );
                string_pos.y += 16.0;
                am.set_color(COLOR_LIGHTBLUE);
                am.add_format_text(
                    &string_pos,
                    "Graze *   10 = %5d\n",
                    &[FormatArg::from(graze_in_stage * 10)],
                );
                string_pos.y += 16.0;
                am.set_color(COLOR_LIGHT_RED);
                am.add_format_text(
                    &string_pos,
                    "    * Point Item %3d\n",
                    &[FormatArg::from(point_items)],
                );
                if current_stage >= StageNumber::Stage6 as i32 {
                    string_pos.y += 16.0;
                    am.set_color(COLOR_LIGHT_YELLOW);
                    am.add_format_text(
                        &string_pos,
                        "Player    = %8d\n",
                        &[FormatArg::from(lives * 3_000_000)],
                    );
                    string_pos.y += 16.0;
                    am.add_format_text(
                        &string_pos,
                        "Bomb      = %8d\n",
                        &[FormatArg::from(bombs * 1_000_000)],
                    );
                }
                string_pos.y += 32.0;
                let rank_text = match difficulty {
                    value if value == Difficulty::Easy as i32 => "Easy Rank      * 0.5\n",
                    value if value == Difficulty::Normal as i32 => "Normal Rank    * 1.0\n",
                    value if value == Difficulty::Hard as i32 => "Hard Rank      * 1.2\n",
                    value if value == Difficulty::Lunatic as i32 => "Lunatic Rank   * 1.5\n",
                    value if value == Difficulty::Extra as i32 => "Extra Rank     * 2.0\n",
                    _ => "",
                };
                am.set_color(COLOR_LIGHT_RED);
                am.add_format_text(&string_pos, rank_text, &[]);
                string_pos.y += 16.0;
                if difficulty < Difficulty::Extra as i32 && practice == 0 {
                    let penalty = match life_count {
                        3 => Some("Player Penalty * 0.5\n"),
                        4 => Some("Player Penalty * 0.2\n"),
                        _ => None,
                    };
                    if let Some(text) = penalty {
                        am.set_color(COLOR_LIGHT_RED);
                        am.add_format_text(&string_pos, text, &[]);
                        string_pos.y += 16.0;
                    }
                }
                am.set_color(COLOR_WHITE);
                am.add_format_text(
                    &string_pos,
                    "Total     = %8d",
                    &[FormatArg::from(stage_score)],
                );
                am.set_color(COLOR_WHITE);
            });
        }
        gui.imp().DrawMsg();
        gui.DrawBanners();
        gui.DrawHud();
        let bonus = gui.imp().bonus_score;
        let full_power = gui.imp().full_power_mode;
        let spell_card = gui.imp().spell_card_bonus;
        // C++ mutates `spellCardBonus.pos` in place during the draw: first
        // the title line, then +16 on y and the centered bonus string x.
        let (spell_title_pos, spell_bonus_text, spell_bonus_pos) =
            if spell_card.is_shown != FALSE {
                let title_pos = D3DXVECTOR3::new(
                    (shims::GAME_REGION_WIDTH - anm_text_size("Spell Card Bonus!", 16.0))
                        / 2.0
                        + shims::GAME_REGION_POS_X,
                    shims::GAME_REGION_POS_Y + 64.0,
                    0.0,
                );
                let bonus_str =
                    shims::format_text("+%d", &[FormatArg::from(spell_card.fmt_arg)]);
                let bonus_pos = D3DXVECTOR3::new(
                    (shims::GAME_REGION_WIDTH - anm_text_size(&bonus_str, 32.0)) / 2.0
                        + shims::GAME_REGION_POS_X,
                    title_pos.y + 16.0,
                    0.0,
                );
                let card = &mut gui.imp().spell_card_bonus;
                card.pos.x = title_pos.x;
                card.pos.y = title_pos.y;
                card.pos.y += 16.0;
                card.pos.x = bonus_pos.x;
                (Some(title_pos), Some(bonus_str), Some(bonus_pos))
            } else {
                (None, None, None)
            };
        with_ascii_manager(|am| {
            am.set_is_gui_mode(TRUE);
            if bonus.is_shown != FALSE {
                am.set_color(COLOR_LIGHT_YELLOW);
                am.add_format_text(&bonus.pos, "BONUS %8d", &[FormatArg::from(bonus.fmt_arg)]);
                am.set_color(COLOR_WHITE);
            }
            if full_power.is_shown != FALSE {
                am.set_color(COLOR_PALEBLUE);
                am.add_format_text(
                    &full_power.pos,
                    "Full Power Mode!!",
                    &[FormatArg::from(full_power.fmt_arg)],
                );
                am.set_color(COLOR_WHITE);
            }
            if let (Some(title_pos), Some(bonus_str), Some(bonus_pos)) =
                (&spell_title_pos, &spell_bonus_text, &spell_bonus_pos)
            {
                am.set_color(COLOR_RED);
                am.add_format_text(title_pos, "Spell Card Bonus!", &[]);
                am.set_scale(2.0, 2.0);
                am.set_color(COLOR_LIGHT_RED);
                am.add_string(bonus_pos, bonus_str);
                am.set_scale(1.0, 1.0);
                am.set_color(COLOR_WHITE);
            }
            am.set_is_gui_mode(FALSE);
        });
        with_d3d_device(|d| d.set_render_state(D3DRS_ZFUNC, D3DCMP_LESSEQUAL));
        ChainCallbackResult::Continue
    })
}

#[allow(non_snake_case)] // C++ function names are preserved verbatim.
#[must_use]
pub extern "C" fn Gui_AddedCallback(_arg: *mut c_void) -> ZunResult {
    with_gui(|gui| gui.LoadResources())
}

#[allow(non_snake_case)] // C++ function names are preserved verbatim.
#[must_use]
pub extern "C" fn Gui_DeletedCallback(_arg: *mut c_void) -> ZunResult {
    let anm = shims::anm_manager();
    anm.unload_anm(AnmFileIdx::AnmFileFaceStageA as i32);
    anm.unload_anm(AnmFileIdx::AnmFileFaceStageB as i32);
    anm.unload_anm(AnmFileIdx::AnmFileFaceStageC as i32);
    let not_loading_next = with_supervisor(|s| s.is_not_loading_next_stage() != FALSE);
    with_gui(|gui| {
        gui.FreeMsgFile();
        if not_loading_next {
            anm.unload_anm(AnmFileIdx::AnmFileFront as i32);
            anm.unload_anm(AnmFileIdx::AnmFileLoading as i32);
            anm.unload_anm(AnmFileIdx::AnmFileFaceCharaA as i32);
            anm.unload_anm(AnmFileIdx::AnmFileFaceCharaB as i32);
            anm.unload_anm(AnmFileIdx::AnmFileFaceCharaC as i32);
            gui.r#impl = None;
        }
    });
    ZunResult::ZunSuccess
}

thread_local! {
    static G_GUI: RefCell<Gui> = const { RefCell::new(Gui::new()) };
}

/// Applies `f` to the global `g_Gui`.
/// Gensokyo-era method names kept for the translated ECL/bomb/enemy modules.
#[allow(non_snake_case)]
impl Gui {
    pub fn actual_added_callback(&mut self) -> ZunResult {
        self.LoadResources()
    }

    #[must_use]
    pub fn is_stage_finished(&self) -> BOOL {
        self.IsLoadingShown()
    }

    pub fn end_player_spellcard(&mut self) {
        self.EndBombName();
    }

    pub fn end_enemy_spellcard(&mut self) {
        self.EndSpellCardName();
    }

    #[must_use]
    pub fn is_dialogue_skippable(&self) -> BOOL {
        self.IsMsgSkippable()
    }

    pub fn show_bonus_score(&mut self, bonus_score: u32) {
        self.ShowBonusPopup(bonus_score as i32);
    }

    pub fn show_full_power_mode(&mut self, fmt_arg: i32) {
        self.ShowFullPowerPopup(fmt_arg);
    }

    pub fn show_spellcard_bonus(&mut self, spellcard_score: u32) {
        self.ShowSpellCardBonus(spellcard_score as i32);
    }

    pub fn show_bomb_name_portrait(&mut self, sprite: u32, bomb_name: &str) {
        self.ShowBombName(sprite as i32, bomb_name);
    }

    pub fn show_spellcard(&mut self, spellcard_sprite: i32, spellcard_name: &str) {
        self.ShowSpellCardName(spellcard_sprite, spellcard_name);
    }

    pub fn load_msg(&mut self, path: &str) -> ZunResult {
        self.LoadMsg(path)
    }

    pub fn free_msg_file(&mut self) {
        self.FreeMsgFile();
    }

    pub fn msg_read(&mut self, msg_id: i32) {
        self.StartMsg(msg_id);
    }

    #[must_use]
    pub fn msg_wait(&self) -> BOOL {
        self.MsgHoldsTimeline()
    }

    #[must_use]
    pub fn is_msg_active(&self) -> BOOL {
        self.IsMsgRunning()
    }

    pub fn update_stage_elements(&mut self) {
        self.UpdateInterface();
    }

    pub fn draw_stage_elements(&mut self) {
        self.DrawBanners();
    }

    pub fn draw_game_scene(&mut self) {
        self.DrawHud();
    }

    pub fn EndPlayerSpellcard(&mut self) {
        self.EndBombName();
    }

    pub fn EndEnemySpellcard(&mut self) {
        self.EndSpellCardName();
    }

    pub fn ShowBombNamePortrait(&mut self, script: i32, name: &str) {
        self.ShowBombName(script, name);
    }

    pub fn ShowBonusScore(&mut self, score: i32) {
        self.ShowBonusPopup(score);
    }

    #[must_use]
    pub fn IsMsgActive(&self) -> BOOL {
        self.IsMsgRunning()
    }

    #[must_use]
    pub fn IsBossPresent(&self) -> BOOL {
        self.boss_present as BOOL
    }

    pub fn SetSpellcardSeconds(&mut self, seconds: i32) {
        self.spellcard_seconds_remaining = seconds;
    }

    pub fn MsgRead(&mut self, script: i32) {
        self.StartMsg(script);
    }

    #[must_use]
    pub fn MsgWait(&mut self) -> BOOL {
        self.MsgHoldsTimeline()
    }

    pub fn SetBossPresent(&mut self, present: BOOL) {
        self.boss_present = present != FALSE;
    }

    pub fn SetBossHealthBar(&mut self, percent: f32) {
        self.boss_health_bar_value = percent;
    }

    pub fn ShowSpellcard(&mut self, sprite: i32, name: &[u8]) {
        let len = name.iter().position(|&b| b == 0).unwrap_or(name.len());
        let decoded = crate::compat::decode_shift_jis(&name[..len]);
        self.ShowSpellCardName(sprite, &decoded);
    }

    #[must_use]
    pub fn SpellcardSecondsRemaining(&self) -> i32 {
        self.spellcard_seconds_remaining
    }

    pub fn ShowSpellcardBonus(&mut self, score: i32) {
        self.ShowSpellCardBonus(score);
    }

    pub fn SetLives(&mut self, lives: i32) {
        self.boss_life_count = lives;
    }
}

pub fn with_gui<R>(f: impl FnOnce(&mut Gui) -> R) -> R {
    G_GUI.with(|cell| f(&mut cell.borrow_mut()))
}

thread_local! {
    static GUI_EXEC_HANDLE: std::cell::Cell<*mut ChainElem> =
        const { std::cell::Cell::new(std::ptr::null_mut()) };
    static GUI_DRAW_HANDLE: std::cell::Cell<*mut ChainElem> =
        const { std::cell::Cell::new(std::ptr::null_mut()) };
}

#[must_use]
pub fn gui_register_chain() -> ZunResult {
    let not_loading_next = with_supervisor(|s| s.is_not_loading_next_stage() != FALSE);
    with_gui(|gui_ref| {
        if not_loading_next {
            *gui_ref = Gui::new();
            gui_ref.r#impl = Some(Box::new(GuiImpl::default()));
        }
    });
    let exec = func_chain().create_elem_with(
        Gui_OnUpdate,
        std::ptr::null_mut(),
        Some(Gui_AddedCallback as ChainAddedCallback),
        Some(Gui_DeletedCallback as ChainDeletedCallback),
    );
    GUI_EXEC_HANDLE.with(|c| c.set(exec));
    if func_chain().add_to_calc_chain(exec, TH_CHAIN_PRIO_CALC_GUI) != ZunResult::ZunSuccess {
        return ZunResult::ZunError;
    }
    let draw = func_chain().create_elem_with(Gui_OnDraw, std::ptr::null_mut(), None, None);
    GUI_DRAW_HANDLE.with(|c| c.set(draw));
    func_chain().add_to_draw_chain(draw, TH_CHAIN_PRIO_DRAW_GUI);
    ZunResult::ZunSuccess
}

pub fn gui_cut_chain() {
    func_chain().cut(GUI_EXEC_HANDLE.with(|c| c.replace(std::ptr::null_mut())));
    func_chain().cut(GUI_DRAW_HANDLE.with(|c| c.replace(std::ptr::null_mut())));
}

/// Cirno `Gui::RegisterChain` / `RemoveChain` aliases.
#[allow(non_snake_case)]
pub fn RegisterChain() -> ZunResult {
    gui_register_chain()
}

#[allow(non_snake_case)]
pub fn RemoveChain() {
    gui_cut_chain();
}

#[cfg(test)]
mod tests {
    use std::mem::offset_of;
    #[cfg(target_pointer_width = "32")]
    use std::mem::size_of;

    use super::*;

    #[test]
    fn message_script_id() {
        assert_eq!(MSG_SCRIPTS_PER_CHARACTER, 10);
        assert_eq!(msg_script_id(Character::Reimu as i32, 0), 0);
        assert_eq!(msg_script_id(Character::Marisa as i32, 1), 11);
    }

    #[test]
    fn opcode_values() {
        assert_eq!(MsgOpcode::MsgDelete as i32, 0);
        assert_eq!(MsgOpcode::MsgFlagWaitSkippable as i32, 13);
        assert_eq!(
            MsgOpcode::try_from_raw(13),
            Some(MsgOpcode::MsgFlagWaitSkippable)
        );
        assert_eq!(MsgOpcode::try_from_raw(14), None);
        assert_eq!(BossHealthBarState::Hidden as u8, 0);
        assert_eq!(BossHealthBarState::FadingOut as u8, 3);
    }

    #[test]
    fn redraw_counters_bitfields() {
        let mut counters = GuiRedrawCounters::default();
        counters.initialize();
        assert_eq!(counters.bits, 0x02aa);
        assert_eq!(counters.life_icons(), 2);
        assert_eq!(counters.bomb_icons(), 2);
        assert_eq!(counters.power_gauge(), 2);
        assert_eq!(counters.graze_counter(), 2);
        assert_eq!(counters.point_item_counter(), 2);
        counters.set_life_icons(1);
        assert_eq!(counters.life_icons(), 1);
        assert_eq!(counters.point_item_counter(), 2);
    }

    #[test]
    fn score_formula() {
        // (1*1000 + 10*10 + 16*100) * 100 = 270000; Easy halves it.
        assert_eq!(calculate_stage_score(1, 10, 16, 100, 2, 3, 0, 2), 135000);
        assert_eq!(calculate_stage_score(1, 10, 16, 100, 2, 3, 1, 2), 270000);
        assert_eq!(calculate_stage_score(1, 0, 0, 0, 2, 3, 1, 3), 0);
    }

    #[test]
    fn field_order_invariants() {
        assert_eq!(offset_of!(MsgRawInstr, opcode), 2);
        assert_eq!(offset_of!(MsgRawInstr, arg_size), 3);
        assert_eq!(offset_of!(MsgRawInstr, args), 4);
        // A zero-length pointer array is 4-byte aligned on the 32-bit target
        // and 8-byte aligned on a 64-bit host.
        assert!(offset_of!(MsgRawHeader, instrs) >= 4);
        assert_eq!(offset_of!(MsgVm, msg_file), 0);
        assert!(offset_of!(MsgVm, script_timer) < offset_of!(MsgVm, portraits));
        assert!(offset_of!(MsgVm, portraits) < offset_of!(MsgVm, dialogue_lines));
        assert!(offset_of!(MsgVm, dialogue_lines) < offset_of!(MsgVm, intro_lines));
        assert!(offset_of!(MsgVm, intro_lines) < offset_of!(MsgVm, text_colors));
        assert!(offset_of!(MsgVm, text_colors) < offset_of!(MsgVm, text_shadow_colors));
        assert!(offset_of!(MsgVm, font_size) < offset_of!(MsgVm, dialogue_skippable));
        assert_eq!(offset_of!(GuiFormattedText, pos), 0);
        assert!(offset_of!(GuiFormattedText, pos) < offset_of!(GuiFormattedText, fmt_arg));
        assert!(offset_of!(GuiFormattedText, is_shown) < offset_of!(GuiFormattedText, timer));
        assert_eq!(offset_of!(GuiImpl, vms), 0);
        assert!(offset_of!(GuiImpl, vms) < offset_of!(GuiImpl, boss_health_bar_state));
        assert!(
            offset_of!(GuiImpl, boss_health_bar_state) < offset_of!(GuiImpl, stage_name_sprite)
        );
        assert!(offset_of!(GuiImpl, stage_result_screen) < offset_of!(GuiImpl, msg));
        assert!(offset_of!(GuiImpl, msg) < offset_of!(GuiImpl, finished_stage));
        assert!(offset_of!(GuiImpl, stage_score) < offset_of!(GuiImpl, bonus_score));
        assert!(offset_of!(GuiImpl, bonus_score) < offset_of!(GuiImpl, full_power_mode));
        assert!(offset_of!(GuiImpl, full_power_mode) < offset_of!(GuiImpl, spell_card_bonus));
        assert_eq!(offset_of!(Gui, redraw_frames), 0);
        assert!(offset_of!(Gui, r#impl) < offset_of!(Gui, bomb_name_bar_length));
        assert!(offset_of!(Gui, boss_life_count) < offset_of!(Gui, spellcard_seconds_remaining));
        assert!(offset_of!(Gui, boss_present) < offset_of!(Gui, boss_health_bar_value));
        assert!(offset_of!(Gui, boss_health_bar_value) < offset_of!(Gui, boss_health_bar_display));
    }

    #[cfg(target_pointer_width = "32")]
    #[test]
    fn original_sizes() {
        assert_eq!(size_of::<GuiRedrawCounters>(), 0x4);
        assert_eq!(size_of::<MsgRawInstr>(), 0x4);
        assert_eq!(size_of::<MsgRawHeader>(), 0x4);
        assert_eq!(offset_of!(MsgRawHeader, instrs), 4);
        assert_eq!(size_of::<MsgVm>(), 0x6a8);
        assert_eq!(size_of::<GuiFormattedText>(), 0x20);
        assert_eq!(size_of::<GuiImpl>(), 0x2c44);
        assert_eq!(size_of::<Gui>(), 0x2c);
    }

    #[test]
    fn spell_name_bar_length_uses_shift_jis_bytes() {
        assert_eq!(spell_name_bar_length("霊符「夢想封印」"), 16.0 * 15.0 / 2.0 + 16.0);
        assert_eq!(spell_name_bar_length("ABCD"), 4.0 * 15.0 / 2.0 + 16.0);
        assert_eq!(spell_name_bar_length("ｱｲｳ"), 3.0 * 15.0 / 2.0 + 16.0);
    }

    #[test]
    fn gui_new_is_zeroed() {
        let gui = Gui::new();
        assert!(gui.r#impl.is_none());
        assert_eq!(gui.redraw_frames.bits, 0);
        assert!(!gui.boss_present);
    }
}
