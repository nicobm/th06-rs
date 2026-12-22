//! Compatibility facade for the old `ui` module grouping.
//!
//! Cirno's `/src` layout puts `Gui` in `gui.cpp` and `AsciiText` in
//! `ascii.cpp`; those implementations now live in [`crate::gui`] and
//! [`crate::ascii`]. The winsys/DirectInput helper shims stay here.

pub mod shims {
//! Placeholders for the game-wide objects the UI modules talk to.
//!
//! Only `src/ui.rs` may be edited by this port, so `SpriteEngine`, `Sprite`,
//! `DatArchive`, `GameManager`, `Supervisor`, `SoundPlayer` and `Stage` are
//! represented here by small, documented stand-ins. Every DirectX call is a
//! no-op on [`D3dDeviceShim`]; the surrounding game logic is kept faithful.
//!
//! TODO(port): replace each shim with the real module when that module is
//! ported, then delete the duplicate definitions in this file.

#![allow(non_snake_case)]

use crate::compat::{BOOL, D3DCOLOR, D3DVIEWPORT8, FALSE, TRUE};
use crate::core::{built_since, color_rgb, Float2, ZunResult, BUILD_ORDER_102G};
use crate::game::AnmVm;

// ---------------------------------------------------------------------------
// Layout/constants from Supervisor.hpp, GameManager.hpp and SpriteEngine.hpp
// ---------------------------------------------------------------------------

pub const GAME_WINDOW_WIDTH: i32 = 640;
pub const GAME_WINDOW_HEIGHT: i32 = 480;
pub const GAME_REGION_POS_X: f32 = 32.0;
pub const GAME_REGION_POS_Y: f32 = 16.0;
pub const GAME_REGION_WIDTH: f32 = 384.0;
pub const GAME_REGION_HEIGHT: f32 = 448.0;
pub const GAME_REGION_POS_RIGHT: f32 = GAME_REGION_POS_X + GAME_REGION_WIDTH;

pub const POWER_PER_LEVEL: i32 = 16;
pub const MAX_POWER: i32 = POWER_PER_LEVEL * 8;
pub const MAX_CONTINUE_CREDITS: i32 = 3;
pub const SCRIPT_RUNNING: i32 = 0;
pub const SCRIPT_STOPPED: i32 = 1;
pub const POWER_UP_DIGIT_HACK: u8 = 10;

/// `TH_SONG_NAME` from the original Japanese build of `i18n.tpl`.
pub const TH_SONG_NAME: &str = "♪%s";

/// `TH_JP_ERR_GUI_MSG_FILE_CORRUPTED` from `i18n.tpl`.
pub const TH_ERR_GUI_MSG_FILE_CORRUPTED: &str =
    "error : メッセージファイル %s が読み込めませんでした\n";

/// `alignof(Gui)/alignof(AsciiText)` on the original build.
pub const UI_ALIGNMENT: usize = 4;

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

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Character {
    Reimu = 0,
    Marisa = 1,
}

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

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SupervisorState {
    Init = 0,
    MainMenu = 1,
    GameManager = 2,
    NextStage = 3,
    ExitSuccess = 4,
    ExitError = 5,
    ResultScreen = 6,
    ResultScreenFromGame = 7,
    MainMenuReplay = 8,
    MusicRoom = 9,
    Ending = 10,
}

// ---------------------------------------------------------------------------
// DirectX shim. The constants are the real D3D8 values; all methods are no-ops
// because this translation does not render anything.
// ---------------------------------------------------------------------------

pub const D3DRS_ZWRITEENABLE: u32 = 14;
pub const D3DRS_ZFUNC: u32 = 23;
pub const D3DCMP_LESSEQUAL: u32 = 4;
pub const D3DCMP_ALWAYS: u32 = 8;
pub const D3DTSS_COLOROP: u32 = 1;
pub const D3DTSS_COLORARG1: u32 = 2;
pub const D3DTSS_ALPHAOP: u32 = 4;
pub const D3DTSS_ALPHAARG1: u32 = 5;
pub const D3DTOP_SELECTARG1: u32 = 2;
pub const D3DTOP_MODULATE: u32 = 4;
pub const D3DTA_TEXTURE: u32 = 0x02;
pub const D3DTA_DIFFUSE: u32 = 0;
pub const D3DFVF_XYZRHW: u32 = 0x0004;
pub const D3DFVF_DIFFUSE: u32 = 0x0040;
pub const D3DPT_TRIANGLESTRIP: u32 = 5;

/// Stand-in for `IDirect3DDevice8` forwarding to `crate::platform`.
#[derive(Clone, Copy, Debug, Default)]
pub struct D3dDeviceShim;

impl D3dDeviceShim {
    #[allow(clippy::too_many_arguments)]
    pub fn set_render_state(&mut self, state: u32, value: u32) {
        #[cfg(feature = "vulkan")]
        match state {
            D3DRS_ZFUNC => crate::platform::set_z_test(value != D3DCMP_ALWAYS),
            D3DRS_ZWRITEENABLE => crate::platform::set_z_write(value != 0),
            _ => {}
        }
        #[cfg(not(feature = "vulkan"))]
        let _ = (state, value);
    }
    pub fn set_viewport(&mut self, viewport: &D3DVIEWPORT8) {
        #[cfg(feature = "vulkan")]
        crate::platform::set_viewport(
            viewport.x,
            viewport.y,
            viewport.width,
            viewport.height,
            viewport.minZ,
            viewport.maxZ,
        );
        #[cfg(not(feature = "vulkan"))]
        let _ = viewport;
    }
    pub fn set_texture_stage_state(&mut self, _stage: u32, _state: u32, _value: u32) {}
    pub fn set_vertex_shader(&mut self, _fvf: u32) {}
    pub fn draw_primitive_up(
        &mut self,
        primitive_type: u32,
        count: u32,
        vertices: &[VertexDiffuseXyzrwh],
    ) {
        let quad: Vec<_> = vertices
            .iter()
            .map(|v| (v.position.x, v.position.y, v.position.z, v.diffuse))
            .collect();
        crate::system::shims::queue_d3d_primitive_up(primitive_type, count, &quad);
    }
}

// ---------------------------------------------------------------------------
// C varargs stand-in. GUI code uses `%d`, `%5d`, `%8d`, `%.2d`, `%.9d` and
// `%s`; this tiny formatter covers exactly those forms.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub enum FormatArg<'a> {
    Int(i64),
    Str(&'a str),
}

impl<'a> From<i32> for FormatArg<'a> {
    fn from(value: i32) -> Self {
        Self::Int(i64::from(value))
    }
}
impl<'a> From<u32> for FormatArg<'a> {
    fn from(value: u32) -> Self {
        // C varargs has no type information: `%d` reads the 32-bit slot as
        // a signed int, so keep the same two's-complement interpretation.
        Self::Int(i64::from(value as i32))
    }
}
impl<'a> From<&'a str> for FormatArg<'a> {
    fn from(value: &'a str) -> Self {
        Self::Str(value)
    }
}

/// Emulates the subset of `vsprintf` used by th06's UI code.
#[must_use]
pub fn format_text(fmt: &str, args: &[FormatArg<'_>]) -> String {
    let bytes = fmt.as_bytes();
    let mut out = String::new();
    let mut i = 0usize;
    let mut arg_index = 0usize;
    while i < bytes.len() {
        if bytes[i] != b'%' {
            let ch = fmt[i..].chars().next();
            if let Some(ch) = ch {
                out.push(ch);
                i += ch.len_utf8();
            } else {
                break;
            }
            continue;
        }
        let spec_start = i;
        i += 1;
        if i >= bytes.len() {
            out.push('%');
            break;
        }
        if bytes[i] == b'%' {
            out.push('%');
            i += 1;
            continue;
        }
        let mut left_align = false;
        let mut zero_pad = false;
        while i < bytes.len() && matches!(bytes[i], b'-' | b'0') {
            if bytes[i] == b'-' {
                left_align = true;
            } else {
                zero_pad = true;
            }
            i += 1;
        }
        let width_start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        let width: usize = if i > width_start {
            fmt[width_start..i].parse().unwrap_or(0)
        } else {
            0
        };
        let mut precision: Option<usize> = None;
        if i < bytes.len() && bytes[i] == b'.' {
            i += 1;
            let precision_start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            precision = Some(if i > precision_start {
                fmt[precision_start..i].parse().unwrap_or(0)
            } else {
                0
            });
        }
        if i >= bytes.len() {
            out.push_str(&fmt[spec_start..]);
            break;
        }
        let spec = bytes[i] as char;
        i += 1;
        let Some(arg) = args.get(arg_index) else {
            out.push_str(&fmt[spec_start..i]);
            continue;
        };
        match (spec, *arg) {
            ('d' | 'i', FormatArg::Int(value)) => {
                let raw = value.to_string();
                let (sign, digits) = if let Some(rest) = raw.strip_prefix('-') {
                    ("-", rest)
                } else {
                    ("", raw.as_str())
                };
                let min_digits = precision.unwrap_or(0);
                let zeros = min_digits.saturating_sub(digits.len());
                let content_len = sign.len() + zeros + digits.len();
                if width > content_len {
                    let pad = width - content_len;
                    if left_align {
                        out.push_str(sign);
                        for _ in 0..zeros {
                            out.push('0');
                        }
                        out.push_str(digits);
                        for _ in 0..pad {
                            out.push(' ');
                        }
                    } else if zero_pad && precision.is_none() {
                        out.push_str(sign);
                        for _ in 0..pad {
                            out.push('0');
                        }
                        out.push_str(digits);
                    } else {
                        for _ in 0..pad {
                            out.push(' ');
                        }
                        out.push_str(sign);
                        for _ in 0..zeros {
                            out.push('0');
                        }
                        out.push_str(digits);
                    }
                } else {
                    out.push_str(sign);
                    for _ in 0..zeros {
                        out.push('0');
                    }
                    out.push_str(digits);
                }
            }
            ('s', FormatArg::Str(text)) => {
                let mut byte_len = 0usize;
                let text = if let Some(limit) = precision {
                    let mut end = text.len();
                    for (idx, ch) in text.char_indices() {
                        let mut buf = [0u8; 4];
                        let n = crate::compat::shift_jis_byte_len(ch.encode_utf8(&mut buf));
                        if byte_len + n > limit {
                            end = idx;
                            break;
                        }
                        byte_len += n;
                    }
                    &text[..end]
                } else {
                    byte_len = crate::compat::shift_jis_byte_len(text);
                    text
                };
                if width > byte_len {
                    let pad = width - byte_len;
                    if left_align {
                        out.push_str(text);
                        for _ in 0..pad {
                            out.push(' ');
                        }
                    } else {
                        for _ in 0..pad {
                            out.push(' ');
                        }
                        out.push_str(text);
                    }
                } else {
                    out.push_str(text);
                }
            }
            _ => {
                out.push_str(&fmt[spec_start..i]);
            }
        }
        arg_index += 1;
    }
    out
}

// ---------------------------------------------------------------------------
// Placeholder game objects.
// ---------------------------------------------------------------------------

/// TODO(port): replace with the real `Sprite` from `Sprite.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Sprite {
    /// TODO(port): real fields.
    pub unused: u8,
}

/// TODO(port): use `crate::archive::DatArchive`; this is only a name placeholder.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct DatArchive {
    /// TODO(port): real fields.
    pub unused: u8,
}

/// `VertexDiffuseXyzrwh` from `SpriteEngine.hpp` (0x14 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VertexDiffuseXyzrwh {
    pub position: crate::compat::D3DXVECTOR3,
    pub position_w: f32,
    pub diffuse: D3DCOLOR,
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<VertexDiffuseXyzrwh>() == 0x14);

/// Stand-in for `g_AnmManager` (TODO(port): real implementation).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AnmManagerShim {
    /// Result returned by `RunAnm`; `SCRIPT_STOPPED` lets the UI's animations
    /// advance in tests. TODO(port): run the real ANM VM.
    pub run_anm_result: i32,
    pub last_script: i32,
    pub last_sprite: i32,
}

impl AnmManagerShim {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            run_anm_result: SCRIPT_STOPPED,
            last_script: crate::game::NO_SCRIPT,
            last_sprite: crate::game::NO_SPRITE,
        }
    }

    pub fn LoadAnm(&self, idx: i32, path: &str, offset: i32) -> ZunResult {
        crate::spriteengine::anm_manager(|m| m.LoadAnm(idx, path, offset))
    }

    pub fn ReleaseAnm(&self, idx: i32) {
        crate::spriteengine::anm_manager(|m| m.ReleaseAnm(idx));
    }

    pub fn SetScript(&self, vm: &mut AnmVm, script: i32) {
        crate::spriteengine::anm_manager(|m| m.SetScript(vm, script));
    }

    pub fn SetSprite(&self, vm: &mut AnmVm, sprite: i32) {
        let _ = crate::spriteengine::anm_manager(|m| m.SetSprite(vm, sprite));
    }

    pub fn set_new_sprite(&self, vm: &mut AnmVm, sprite: i32) {
        crate::spriteengine::anm_manager(|m| m.set_new_sprite(vm, sprite));
    }

    #[must_use]
    pub fn get_sprite(&self, sprite: i32) -> usize {
        crate::spriteengine::anm_manager(|m| m.get_sprite(sprite))
    }

    pub fn RunAnm(&self, vm: &mut AnmVm) -> i32 {
        crate::spriteengine::anm_manager(|m| m.RunAnm(vm))
    }

    pub fn Draw2D(&self, vm: &AnmVm) -> ZunResult {
        crate::spriteengine::anm_manager(|m| m.Draw2D(vm))
    }
    pub fn Draw2DRotated(&self, vm: &AnmVm) -> ZunResult {
        crate::spriteengine::anm_manager(|m| m.Draw2DRotated(vm))
    }
    pub fn Draw3D(&self, vm: &AnmVm) -> ZunResult {
        crate::spriteengine::anm_manager(|m| m.Draw3D(vm))
    }

    pub fn draw_text_to_texture_left(
        &self,
        vm: &mut AnmVm,
        text_color: D3DCOLOR,
        shadow_color: D3DCOLOR,
        fmt: &str,
        args: &[FormatArg<'_>],
    ) {
        let text = format_text(fmt, args);
        crate::spriteengine::anm_manager(|m| m.draw_text_to_texture_left(vm, text_color, shadow_color, &text));
    }
    pub fn draw_text_to_texture_center(
        &self,
        vm: &mut AnmVm,
        text_color: D3DCOLOR,
        shadow_color: D3DCOLOR,
        fmt: &str,
        args: &[FormatArg<'_>],
    ) {
        let text = format_text(fmt, args);
        crate::spriteengine::anm_manager(|m| {
            m.draw_text_to_texture_center(vm, text_color, shadow_color, &text)
        });
    }
    pub fn draw_text_to_texture_right(
        &self,
        vm: &mut AnmVm,
        text_color: D3DCOLOR,
        shadow_color: D3DCOLOR,
        fmt: &str,
        args: &[FormatArg<'_>],
    ) {
        let text = format_text(fmt, args);
        crate::spriteengine::anm_manager(|m| {
            m.draw_text_to_texture_right(vm, text_color, shadow_color, &text)
        });
    }

    pub fn SetPendingCopy(&self, file: i32, x: f32, y: f32, width: f32, height: f32) {
        crate::spriteengine::anm_manager(|m| {
            m.SetPendingCopy(file, x as i32, y as i32, width as i32, height as i32)
        });
    }

    pub fn ClearVertexFormat(&self) {
        crate::spriteengine::anm_manager(|m| m.ClearVertexFormat());
    }
    pub fn ClearColorOp(&self) {
        crate::spriteengine::anm_manager(|m| m.ClearColorOp());
    }
    pub fn ClearBlendMode(&self) {
        crate::spriteengine::anm_manager(|m| m.ClearBlendMode());
    }
    pub fn ClearZWrite(&self) {
        crate::spriteengine::anm_manager(|m| m.ClearZWrite());
    }
}

impl Default for AnmManagerShim {
    fn default() -> Self {
        Self::new()
    }
}

/// Subset of `GameManager` used by the UI (TODO(port): real struct).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct GameManagerShim {
    pub is_time_stopped: BOOL,
    pub current_stage: i32,
    pub current_power: u16,
    pub graze_in_stage: i32,
    pub point_items_collected_in_stage: u16,
    pub difficulty: i32,
    pub is_in_replay: BOOL,
    pub is_in_game_menu: BOOL,
    pub is_in_retry_menu: BOOL,
    pub is_in_practice_mode: BOOL,
    pub is_game_completed: BOOL,
    pub demo_mode: BOOL,
    pub score: u32,
    pub gui_score: u32,
    pub high_score: u32,
    pub next_score_increment: u32,
    pub lives_remaining: i8,
    pub bombs_remaining: i8,
    pub lives_earned: i8,
    pub continues_used: u8,
    pub character: u8,
    pub game_region_position: Float2,
    pub game_region_size: Float2,
}

impl GameManagerShim {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            is_time_stopped: FALSE,
            current_stage: StageNumber::DummyStage as i32,
            current_power: 0,
            graze_in_stage: 0,
            point_items_collected_in_stage: 0,
            difficulty: Difficulty::Easy as i32,
            is_in_replay: FALSE,
            is_in_game_menu: FALSE,
            is_in_retry_menu: FALSE,
            is_in_practice_mode: FALSE,
            is_game_completed: FALSE,
            demo_mode: FALSE,
            score: 0,
            gui_score: 0,
            high_score: 0,
            next_score_increment: 0,
            lives_remaining: 0,
            bombs_remaining: 0,
            lives_earned: 0,
            continues_used: 0,
            character: Character::Reimu as u8,
            game_region_position: Float2 {
                x: GAME_REGION_POS_X,
                y: GAME_REGION_POS_Y,
            },
            game_region_size: Float2 {
                x: GAME_REGION_WIDTH,
                y: GAME_REGION_HEIGHT,
            },
        }
    }

    #[must_use]
    pub fn get_lives(&self) -> i32 {
        i32::from(self.lives_remaining)
    }

    #[must_use]
    pub fn get_bombs(&self) -> i32 {
        i32::from(self.bombs_remaining)
    }

    pub fn AddScore(&mut self, points: i32) {
        self.score = self.score.wrapping_add(points as u32);
    }
}

impl Default for GameManagerShim {
    fn default() -> Self {
        Self::new()
    }
}

/// Subset of `Supervisor` used by the UI (TODO(port): real struct).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct SupervisorShim {
    pub d3d_device: D3dDeviceShim,
    pub viewport: D3DVIEWPORT8,
    pub cur_state: SupervisorState,
    pub is_not_loading_next_stage: BOOL,
    pub force_redraw_frames: i32,
    pub game_speed: f32,
    pub has_d3d_hardware_vertex_processing: BOOL,
    pub lockable_backbuffer: BOOL,
    pub is_minimum_graphics_mode: BOOL,
    pub disable_color_compositing: BOOL,
    pub disable_depth_test: BOOL,
    pub is_software_texturing: BOOL,
    pub life_count: u8,
    pub bomb_count: u8,
}

impl SupervisorShim {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            d3d_device: D3dDeviceShim,
            viewport: D3DVIEWPORT8 {
                x: 0,
                y: 0,
                width: GAME_WINDOW_WIDTH as u32,
                height: GAME_WINDOW_HEIGHT as u32,
                minZ: 0.0,
                maxZ: 1.0,
            },
            cur_state: SupervisorState::GameManager,
            is_not_loading_next_stage: TRUE,
            force_redraw_frames: 0,
            game_speed: 1.0,
            has_d3d_hardware_vertex_processing: TRUE,
            lockable_backbuffer: FALSE,
            is_minimum_graphics_mode: FALSE,
            disable_color_compositing: FALSE,
            disable_depth_test: FALSE,
            is_software_texturing: FALSE,
            life_count: 2,
            bomb_count: 3,
        }
    }

    #[must_use]
    pub const fn is_not_loading_next_stage(&self) -> bool {
        self.is_not_loading_next_stage != FALSE
    }

    #[must_use]
    pub fn play_midi_file(&mut self, music_idx: i32) -> bool {
        crate::system::supervisor::play_midi_file(music_idx) != FALSE
    }

    pub fn play_audio(&mut self, path: &str) {
        let _ = crate::system::supervisor::play_audio(path);
    }

    pub fn fade_out_music(&mut self, seconds: f32) {
        let _ = crate::system::supervisor::fade_out_music(seconds);
    }

    #[must_use]
    pub const fn is_color_compositing_disabled(&self) -> bool {
        self.disable_color_compositing != FALSE
    }
    #[must_use]
    pub const fn is_depth_test_disabled(&self) -> bool {
        self.disable_depth_test != FALSE
    }
    #[must_use]
    pub const fn is_minimum_graphics_mode(&self) -> bool {
        self.is_minimum_graphics_mode != FALSE
    }
    #[must_use]
    pub const fn is_software_texturing(&self) -> bool {
        self.is_software_texturing != FALSE
    }

    /// Both 1.02h and earlier builds force three redraw frames here.
    #[must_use]
    pub const fn should_force_redraw_frames(&self) -> bool {
        built_since(BUILD_ORDER_102G) && self.force_redraw_frames != 0
    }

    /// TODO(port): mirror the real backbuffer-clear heuristic.
    #[must_use]
    pub const fn should_force_backbuffer_clear(&self) -> bool {
        false
    }
}

impl Default for SupervisorShim {
    fn default() -> Self {
        Self::new()
    }
}

/// TODO(port): real `SoundPlayer` and `Stage`/`StdFile` structs.
#[derive(Clone, Copy, Debug, Default)]
pub struct SoundPlayerShim;

#[allow(non_snake_case)]
impl SoundPlayerShim {
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    pub fn QueueSound(&self, sound: i32, _unused: i32) {
        crate::sound::sound_player::with_sound_player(|sp| sp.QueueSound(sound, 0));
    }
}

#[derive(Clone, Copy, Debug)]
pub struct StdFileShim {
    pub stage_name: &'static str,
    pub song_names: [&'static str; 8],
    pub song_paths: [&'static str; 8],
}

impl StdFileShim {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            stage_name: "",
            song_names: ["", "", "", "", "", "", "", ""],
            song_paths: ["", "", "", "", "", "", "", ""],
        }
    }
}

impl Default for StdFileShim {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct StageShim {
    pub std_file: StdFileShim,
}

impl StageShim {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            std_file: StdFileShim::new(),
        }
    }
}

// ---------------------------------------------------------------------------
// Global accessors.
// ---------------------------------------------------------------------------

fn read_stage_cstr(bytes: &[u8]) -> String {
    let len = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    crate::compat::decode_shift_jis(&bytes[..len])
}

fn read_stage_ascii_cstr(bytes: &[u8]) -> String {
    let len = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..len]).into_owned()
}

#[must_use]
pub fn anm_manager() -> AnmManagerShim {
    AnmManagerShim::new()
}
pub fn with_game_manager<R>(
    f: impl FnOnce(&mut crate::gamemanager::GameManager) -> R,
) -> R {
    crate::gamemanager::with_game_manager(f)
}
pub fn with_supervisor<R>(f: impl FnOnce(&mut crate::system::supervisor::Supervisor) -> R) -> R {
    crate::system::supervisor::with_supervisor(f)
}
pub fn with_d3d_device<R>(f: impl FnOnce(&mut crate::system::shims::D3dDeviceShim) -> R) -> R {
    crate::system::shims::with_d3d_device(f)
}
#[must_use]
pub fn stage_name() -> String {
    crate::stage::with_stage(|stg| {
        let Some(header) = stg.std_header() else {
            return String::new();
        };
        read_stage_cstr(&header.stage_name)
    })
}
#[must_use]
pub fn stage_song_name(idx: usize) -> Option<String> {
    crate::stage::with_stage(|stg| {
        let header = stg.std_header()?;
        header.song_names.get(idx).map(|b| read_stage_cstr(b))
    })
}
#[must_use]
pub fn stage_song_path(idx: usize) -> Option<String> {
    crate::stage::with_stage(|stg| {
        let header = stg.std_header()?;
        header.song_paths.get(idx).map(|b| read_stage_ascii_cstr(b))
    })
}
#[must_use]
pub fn sound_player() -> SoundPlayerShim {
    SoundPlayerShim::new()
}

/// An empty `ChainElem` usable in a `static` (the struct has no `const fn new`).
#[must_use]
pub const fn empty_chain_elem() -> crate::core::ChainElem {
    crate::core::ChainElem {
        priority: 0,
        allocated: 0,
        callback: None,
        added_callback: None,
        deleted_callback: None,
        prev: std::ptr::null_mut(),
        next: std::ptr::null_mut(),
        self_ptr: std::ptr::null_mut(),
        arg: std::ptr::null_mut(),
    }
}

/// COLOR_RGB(COLOR_GUI_1) style helper, kept here so both UI modules agree.
#[must_use]
pub const fn text_color(color: D3DCOLOR) -> D3DCOLOR {
    color_rgb(color)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_constants_match_the_cpp_headers() {
        assert_eq!(GAME_WINDOW_WIDTH, 640);
        assert_eq!(GAME_WINDOW_HEIGHT, 480);
        assert_eq!(GAME_REGION_WIDTH, 384.0);
        assert_eq!(GAME_REGION_POS_RIGHT, 416.0);
        assert_eq!(MAX_POWER, 128);
        assert_eq!(MAX_CONTINUE_CREDITS, 3);
        assert_eq!(SCRIPT_RUNNING, 0);
        assert_eq!(SCRIPT_STOPPED, 1);
        assert_eq!(POWER_UP_DIGIT_HACK, 10);
    }

    #[test]
    fn enum_discriminants() {
        assert_eq!(Difficulty::Easy as i32, 0);
        assert_eq!(Difficulty::Extra as i32, 4);
        assert_eq!(StageNumber::Stage6 as i32, 6);
        assert_eq!(StageNumber::ExtraStage as i32, 7);
        assert_eq!(Character::Marisa as i32, 1);
        assert_eq!(SoundIdx::NoSound as i32, -1);
        assert_eq!(SoundIdx::SoundSpellcard as i32, 14);
        assert_eq!(SoundIdx::SoundTimerWarning as i32, 29);
        assert_eq!(SupervisorState::Ending as i32, 10);
    }

    #[test]
    fn vsprintf_subset() {
        assert_eq!(format_text("Stage %d", &[5.into()]), "Stage 5");
        assert_eq!(
            format_text("Stage * 1000 = %5d", &[6000.into()]),
            "Stage * 1000 =  6000"
        );
        assert_eq!(format_text("%.2d", &[7.into()]), "07");
        assert_eq!(format_text("%.9d", &[42.into()]), "000000042");
        assert_eq!(format_text("%03d", &[(-1).into()]), "-01");
        assert_eq!(format_text("%-5d", &[7.into()]), "7    ");
        assert_eq!(format_text("%5s", &["ab".into()]), "   ab");
        assert_eq!(format_text("%.1s", &["abc".into()]), "a");
        assert_eq!(format_text("♪%s", &["Title".into()]), "♪Title");
        assert_eq!(format_text("100%%", &[]), "100%");
        assert_eq!(format_text("%d", &[]), "%d");
    }

    #[test]
    fn shim_defaults_are_deterministic() {
        let gm = GameManagerShim::new();
        assert_eq!(gm.game_region_position.x, GAME_REGION_POS_X);
        assert_eq!(gm.game_region_size.y, GAME_REGION_HEIGHT);
        let sup = SupervisorShim::new();
        assert_eq!(sup.viewport.width, 640);
        assert!(sup.is_not_loading_next_stage());
        assert_eq!(sup.life_count, 2);
        assert!(!sup.should_force_redraw_frames());
        let anm = AnmManagerShim::new();
        let mut vm = AnmVm::default();
        assert_eq!(anm.RunAnm(&mut vm), SCRIPT_STOPPED);
    }

    #[test]
    fn vertex_layout() {
        use std::mem::offset_of;
        assert_eq!(offset_of!(VertexDiffuseXyzrwh, position), 0);
        assert_eq!(offset_of!(VertexDiffuseXyzrwh, position_w), 12);
        assert_eq!(offset_of!(VertexDiffuseXyzrwh, diffuse), 16);
    }
}

}

pub use crate::ascii as ascii_manager;
pub use crate::gui;
pub use ascii_manager::*;
pub use gui::*;
pub use shims::*;
