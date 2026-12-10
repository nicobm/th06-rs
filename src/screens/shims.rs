//! No-op stand-ins and constants used by the three screen modules.
//!
//! Nothing in this file renders, plays audio or performs real asset I/O: every
//! such item is marked `// TODO(port):`. The surrounding menu, score and ending
//! logic is real and keeps the C++ control flow. Only the types that the
//! screens need are mirrored here; do not edit shims in other directories.

use std::cell::UnsafeCell;
use std::ffi::c_char;
use std::ptr;
use std::thread::LocalKey;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::compat::{BOOL, D3DCOLOR, D3DVIEWPORT8, D3DXVECTOR3, FALSE, TRUE};
use crate::core::{
    button, file_system, read_file_size, set_read_file_size, ControllerButton, ControllerMapping,
    FloatRect, ZunResult,
};
use crate::game::{AnmVm, AnmVmAnchor, ReplayData, ReplayStageData, DEFAULT_ANM_FONT_SIZE};
use crate::replay::{validate_replay_data, ReplayFileHeader};

use super::result_screen::{Catk, Clrd, Pscr};

// ---------------------------------------------------------------------------
// A single-threaded stand-in for a C++ process-wide global.
// ---------------------------------------------------------------------------

/// TODO(port): replace with the real global objects once those modules exist.
pub(crate) struct Global<T>(UnsafeCell<T>);

// SAFETY: th06 is single-threaded. Accessors hand out `&mut` only while the
// caller logically owns the game's update/draw step, exactly as C++ globals do.
unsafe impl<T> Sync for Global<T> {}

impl<T> Global<T> {
    pub(crate) const fn new(value: T) -> Self {
        Self(UnsafeCell::new(value))
    }

    fn get(&self) -> &mut T {
        // SAFETY: see the `Sync` impl above; all users are on one thread.
        unsafe { &mut *self.0.get() }
    }
}

// ---------------------------------------------------------------------------
// Constants from headers that are not ported yet (all values are 1.02h).
// ---------------------------------------------------------------------------

/// TODO(port): from `Supervisor.hpp`.
pub const GAME_WINDOW_WIDTH: i32 = 640;
/// TODO(port): from `Supervisor.hpp`.
pub const GAME_WINDOW_HEIGHT: i32 = 480;
/// TODO(port): from `Supervisor.hpp`.
pub const DEFAULT_LIFE_COUNT: i32 = 2;
/// TODO(port): from `Supervisor.hpp`.
pub const DEFAULT_BOMB_COUNT: i32 = 3;
/// TODO(port): from `Supervisor.hpp`.
pub const DEFAULT_HIGH_SCORE_NAME: &str = "Nanashi ";
/// TODO(port): from `Supervisor.hpp`.
pub const MUSIC_MODE_OFF: i32 = 0;
/// TODO(port): from `Supervisor.hpp`.
pub const MUSIC_MODE_WAV: i32 = 1;
/// TODO(port): from `Supervisor.hpp`.
pub const MUSIC_MODE_MIDI: i32 = 2;
/// TODO(port): from `Supervisor.hpp`.
pub const SUPERVISOR_STATE_INIT: i32 = 0;
/// TODO(port): from `Supervisor.hpp`.
pub const SUPERVISOR_STATE_MAINMENU: i32 = 1;
/// TODO(port): from `Supervisor.hpp`.
pub const SUPERVISOR_STATE_GAMEMANAGER: i32 = 2;
/// TODO(port): from `Supervisor.hpp`.
pub const SUPERVISOR_STATE_NEXT_STAGE: i32 = 3;
/// TODO(port): from `Supervisor.hpp`.
pub const SUPERVISOR_STATE_EXITSUCCESS: i32 = 4;
/// TODO(port): from `Supervisor.hpp`.
pub const SUPERVISOR_STATE_EXITERROR: i32 = 5;
/// TODO(port): from `Supervisor.hpp`.
pub const SUPERVISOR_STATE_RESULTSCREEN: i32 = 6;
/// TODO(port): from `Supervisor.hpp`.
pub const SUPERVISOR_STATE_RESULTSCREEN_FROMGAME: i32 = 7;
/// TODO(port): from `Supervisor.hpp`.
pub const SUPERVISOR_STATE_MUSICROOM: i32 = 9;
/// TODO(port): from `Supervisor.hpp`.
pub const TL_PBG3_INDEX: i32 = 3;
/// TODO(port): from `Supervisor.hpp`.
pub const ED_PBG3_INDEX: i32 = 5;
/// TODO(port): from `Supervisor.hpp`.
pub const REPLAY_VERSION: u16 = 0x0102;
/// TODO(port): from `ResultScreen.hpp`.
pub const ALL_CLEARED: i32 = 99;
/// TODO(port): from `ResultScreen.hpp`.
pub const CATK_COUNT: usize = 64;
/// TODO(port): from `ResultScreen.hpp`.
pub const HSCR_NUM_DIFFICULTIES: usize = 5;
/// TODO(port): from `ResultScreen.hpp`.
pub const HSCR_NUM_SCORES_SLOTS: usize = 10;
/// TODO(port): from `ResultScreen.hpp`.
pub const PSCR_NUM_STAGES: usize = 6;
/// TODO(port): from `ResultScreen.hpp`.
pub const PSCR_NUM_DIFFICULTIES: usize = 4;
/// TODO(port): from `ResultScreen.hpp`.
pub const CLRD_NUM_DIFFICULTIES: usize = 5;
/// TODO(port): from `ResultScreen.hpp`.
pub const TH6K_VERSION: u8 = 16;
/// TODO(port): from `ResultScreen.hpp`.
pub const SCORE_DAT_FILE_BUFFER_SIZE: usize = 0xa0000;
/// TODO(port): from `MainMenu.hpp`.
pub const REPLAYS_PER_PAGE: usize = 15;
/// TODO(port): from `MainMenu.hpp`.
pub const USER_REPLAY_PAGES: usize = 3;
/// TODO(port): from `MainMenu.hpp`.
pub const NORMAL_REPLAY_COUNT: usize = REPLAYS_PER_PAGE;
/// TODO(port): from `MainMenu.hpp`.
pub const USER_REPLAY_COUNT: usize = USER_REPLAY_PAGES * REPLAYS_PER_PAGE;
/// TODO(port): from `MainMenu.hpp`.
pub const TOTAL_REPLAY_COUNT: usize = NORMAL_REPLAY_COUNT + USER_REPLAY_COUNT;
/// TODO(port): from `SoundPlayer.hpp`.
pub const SOUND_MENU_SELECT: i32 = 10;
/// TODO(port): from `SoundPlayer.hpp`.
pub const SOUND_MENU_CANCEL: i32 = 11;
/// TODO(port): from `SoundPlayer.hpp`.
pub const SOUND_MOVE_CURSOR: i32 = 12;
/// TODO(port): from `SoundPlayer.hpp`.
pub const SOUND_EXTEND: i32 = 28;
/// TODO(port): from `i18n.tpl` (English build).
pub const TH_TL_DAT_FILE: &str = "KOUMAKYO_TL.dat";
/// TODO(port): from `i18n.tpl` (English build).
pub const TH_ED_DAT_FILE: &str = "KOUMAKYO_ED.dat";

// ---------------------------------------------------------------------------
// Small renderer/audio/asset shims.
// ---------------------------------------------------------------------------

/// TODO(port): replace with the real `AnmManager`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AnmManagerShim {
    /// `TRUE` so animation loops behave like the game's normal render path.
    pub should_draw_result: BOOL,
}

impl Default for AnmManagerShim {
    fn default() -> Self {
        Self {
            should_draw_result: TRUE,
        }
    }
}

fn with_real_anm<R>(f: impl FnOnce(&mut crate::anm::AnmManager) -> R) -> R {
    crate::anm::G_ANM_MANAGER.with(|cell| f(&mut cell.borrow_mut()))
}

/// Draws one VM through the real `AnmManager` and the Vulkan textured pipeline.
fn draw_vm(vm: &mut AnmVm) {
    with_real_anm(|manager| {
        let _ = manager.draw_2d(vm);
        let Some(texture_id) = crate::anm::sprite_texture_id(vm) else {
            return;
        };
        let Some((width, height, pixels)) = manager.texture_rgba(texture_id) else {
            return;
        };
        #[cfg(feature = "vulkan")]
        {
            let mut vertices = crate::anm::current_draw_vertices();
            // ANM positions are 640x480 screen coordinates; map them to clip space.
            for vertex in vertices.chunks_exact_mut(24) {
                let x = f32::from_le_bytes(vertex[0..4].try_into().unwrap_or([0; 4]));
                let y = f32::from_le_bytes(vertex[4..8].try_into().unwrap_or([0; 4]));
                vertex[0..4].copy_from_slice(&(x / 320.0 - 1.0).to_le_bytes());
                vertex[4..8].copy_from_slice(&(1.0 - y / 240.0).to_le_bytes());
            }
            crate::platform::queue_sprite(crate::platform::SpriteQuad {
                vertices,
                count: 4,
                rgba: pixels.to_vec(),
                width,
                height,
            });
        }
        #[cfg(not(feature = "vulkan"))]
        let _ = (width, height, pixels);
    });
}

impl AnmManagerShim {
    pub fn set_new_script(&mut self, vm: &mut AnmVm, script: i32) {
        with_real_anm(|m| m.set_new_script(vm, script))
    }
    pub fn set_script(&mut self, vm: &mut AnmVm, script: i32) {
        with_real_anm(|m| m.set_script(vm, script))
    }
    pub fn set_new_sprite(&mut self, vm: &mut AnmVm, sprite: i32) {
        with_real_anm(|m| m.set_new_sprite(vm, sprite))
    }
    pub fn set_sprite(&mut self, vm: &mut AnmVm, sprite: i32) {
        let _ = with_real_anm(|m| m.set_sprite(vm, sprite));
    }
    #[must_use]
    pub fn run_anm(&mut self, vm: &mut AnmVm) -> i32 {
        with_real_anm(|m| m.run_anm(vm))
    }
    #[must_use]
    pub fn should_draw(&self, _vm: &AnmVm) -> BOOL {
        self.should_draw_result
    }
    pub fn draw_2d(&mut self, vm: &mut AnmVm) {
        draw_vm(vm)
    }
    pub fn draw_2d_rotated(&mut self, vm: &mut AnmVm) {
        draw_vm(vm)
    }
    pub fn draw_text_to_texture_center(
        &mut self,
        _vm: &mut AnmVm,
        _text_color: D3DCOLOR,
        _shadow_color: D3DCOLOR,
        _text: &[u8],
    ) {
    }
    pub fn draw_text_to_texture_left(
        &mut self,
        _vm: &mut AnmVm,
        _text_color: D3DCOLOR,
        _shadow_color: D3DCOLOR,
        _text: &[u8],
    ) {
    }
    pub fn load_surface(&mut self, surface: i32, path: &str) -> ZunResult {
        with_real_anm(|m| m.load_surface(surface, path))
    }
    pub fn unload_surface(&mut self, surface: i32) {
        with_real_anm(|m| m.unload_surface(surface))
    }
    pub fn load_anm(&mut self, file: i32, path: &str, offset: i32) -> ZunResult {
        with_real_anm(|m| m.load_anm(file, path, offset))
    }
    pub fn unload_anm(&mut self, file: i32) {
        with_real_anm(|m| m.unload_anm(file))
    }
    pub fn clear_script_range(&mut self, start: i32, count: i32) {
        with_real_anm(|m| m.clear_script_range(start, count))
    }
    pub fn clear_texture(&mut self) {
        with_real_anm(|m| m.clear_texture())
    }
    pub fn clear_sprite(&mut self) {
        with_real_anm(|m| m.clear_sprite())
    }
    pub fn clear_blend_mode(&mut self) {
        with_real_anm(|m| m.clear_blend_mode())
    }
    pub fn clear_vertex_shader(&mut self) {
        with_real_anm(|m| m.clear_vertex_shader())
    }
    pub fn copy_surface_to_back_buffer(
        &mut self,
        file: i32,
        src_x: i32,
        src_y: i32,
        dst_x: i32,
        dst_y: i32,
    ) {
        with_real_anm(|m| m.copy_surface_to_back_buffer(file, src_x, src_y, dst_x, dst_y))
    }
    pub fn copy_surface_to_back_buffer_rect(
        &mut self,
        file: i32,
        src_x: i32,
        src_y: i32,
        dst_x: f32,
        dst_y: f32,
        width: i32,
        height: i32,
    ) {
        with_real_anm(|m| {
            m.copy_surface_to_back_buffer_sized(
                file,
                dst_x as i32,
                dst_y as i32,
                src_x,
                src_y,
                width,
                height,
            )
        })
    }
}

/// TODO(port): replace with the real `SoundPlayer`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SoundPlayerShim {
    /// Last id requested, so the shim can be inspected in tests.
    pub last_sound_id: i32,
}

impl SoundPlayerShim {
    /// TODO(port): real `SoundPlayer::PlaySoundId`.
    pub fn play_sound_id(&mut self, id: i32) {
        self.last_sound_id = id;
    }
}

/// TODO(port): replace with `IDirect3DDevice8`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct D3dDeviceShim;

impl D3dDeviceShim {
    /// TODO(port): real `ResourceManagerDiscardBytes`.
    pub fn resource_manager_discard_bytes(&mut self, _bytes: u32) {}
    /// TODO(port): real `GetAvailableTextureMem`.
    #[must_use]
    pub fn get_available_texture_mem(&self) -> u32 {
        0
    }
    /// TODO(port): real `SetViewport`.
    pub fn set_viewport(&mut self, _viewport: &D3DVIEWPORT8) {}
}

/// TODO(port): replace with `Config` from `Supervisor.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct ConfigShim {
    pub life_count: i32,
    pub bomb_count: i32,
    pub color_mode_16bit: u8,
    pub music_mode: i32,
    pub play_sounds: u8,
    pub windowed: u8,
    pub frameskip_config: u8,
    pub default_difficulty: i32,
    /// TODO(port): real `Config::controllerMapping`.
    pub controller_mapping: ControllerMapping,
}

impl Default for ConfigShim {
    fn default() -> Self {
        Self {
            life_count: DEFAULT_LIFE_COUNT,
            bomb_count: DEFAULT_BOMB_COUNT,
            color_mode_16bit: 0,
            music_mode: MUSIC_MODE_WAV,
            play_sounds: 1,
            windowed: 0,
            frameskip_config: 0,
            default_difficulty: 1, // NORMAL
            controller_mapping: ControllerMapping::default(),
        }
    }
}

/// TODO(port): replace with the real `Supervisor`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct SupervisorShim {
    pub cfg: ConfigShim,
    pub d3d_device: D3dDeviceShim,
    pub viewport: D3DVIEWPORT8,
    pub cur_state: i32,
    pub prev_state: i32,
    pub startup_time_before_menu_music: u32,
    pub framerate_multiplier: f32,
    pub effective_total_frame_time: f32,
    pub target_total_frame_time: f32,
    pub is_in_ending: BOOL,
    pub software_texturing: BOOL,
    pub hardware_blending_disabled: BOOL,
}

impl Default for SupervisorShim {
    fn default() -> Self {
        Self {
            cfg: ConfigShim::default(),
            d3d_device: D3dDeviceShim,
            viewport: D3DVIEWPORT8::default(),
            cur_state: SUPERVISOR_STATE_INIT,
            prev_state: SUPERVISOR_STATE_INIT,
            startup_time_before_menu_music: 0,
            framerate_multiplier: 1.0,
            effective_total_frame_time: 16.666_666,
            target_total_frame_time: 16.666_666,
            is_in_ending: FALSE,
            software_texturing: FALSE,
            hardware_blending_disabled: FALSE,
        }
    }
}

impl SupervisorShim {
    /// TODO(port): real `Supervisor::IsSoftwareTexturing`.
    #[must_use]
    pub fn is_software_texturing(&self) -> BOOL {
        self.software_texturing
    }
    /// TODO(port): real `Supervisor::IsHardwareBlendingDisabled`.
    #[must_use]
    pub fn is_hardware_blending_disabled(&self) -> BOOL {
        self.hardware_blending_disabled
    }
    /// TODO(port): real `Supervisor::PlayAudio`.
    pub fn play_audio(&mut self, _path: &str) {}
    /// TODO(port): real `Supervisor::SetupMidiPlayback`.
    pub fn setup_midi_playback(&mut self, _path: &str) {}
    /// TODO(port): real `Supervisor::StopAudio`.
    pub fn stop_audio(&mut self) {}
    /// TODO(port): real `Supervisor::FadeOutMusic`.
    pub fn fade_out_music(&mut self, _frames: f32) {}
    /// TODO(port): real `Supervisor::LoadPbg3`.
    pub fn load_pbg3(&mut self, _index: i32, _path: &str) {}
    /// TODO(port): real `Supervisor::ReleasePbg3`.
    pub fn release_pbg3(&mut self, _index: i32) {}
}

/// TODO(port): real `ScreenEffect_DrawRect`.
pub fn screen_effect_draw_rect(_rect: &FloatRect, _color: D3DCOLOR) {}

/// TODO(port): real `SCREEN_EFFECT_FADE_IN`.
pub fn screen_effect_fade_in(_duration: i32, _color: D3DCOLOR) {}

/// TODO(port): replace with the real `GameManager`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct GameManagerShim {
    pub gui_score: u32,
    pub score: u32,
    pub difficulty: i32,
    pub graze_in_total: i32,
    pub is_in_replay: BOOL,
    pub deaths: i32,
    pub bombs_used: i32,
    pub spellcards_captured: i32,
    pub catk: [Catk; CATK_COUNT],
    pub clrd: [Clrd; 4],
    pub pscr: [[[Pscr; PSCR_NUM_DIFFICULTIES]; PSCR_NUM_STAGES]; 4],
    pub point_items_collected: u16,
    pub continues_used: u8,
    pub lives_remaining: i8,
    pub bombs_remaining: i8,
    pub character: u8,
    pub shot_type: u8,
    pub is_in_game_menu: u8,
    pub is_game_completed: u8,
    pub is_in_practice_mode: u8,
    pub demo_mode: u8,
    pub demo_frames: i32,
    pub replay_path: [c_char; 256],
    pub current_stage: i32,
    pub menu_cursor_backup: u32,
    pub gameplay_ticks: i32,
}

impl Default for GameManagerShim {
    fn default() -> Self {
        Self {
            gui_score: 0,
            score: 0,
            difficulty: 1,
            graze_in_total: 0,
            is_in_replay: FALSE,
            deaths: 0,
            bombs_used: 0,
            spellcards_captured: 0,
            catk: std::array::from_fn(|_| Catk::default()),
            clrd: std::array::from_fn(|_| Clrd::default()),
            pscr: std::array::from_fn(|_| {
                std::array::from_fn(|_| std::array::from_fn(|_| Pscr::default()))
            }),
            point_items_collected: 0,
            continues_used: 0,
            lives_remaining: 2,
            bombs_remaining: 3,
            character: 0,
            shot_type: 0,
            is_in_game_menu: 0,
            is_game_completed: 0,
            is_in_practice_mode: 0,
            demo_mode: 0,
            demo_frames: 0,
            replay_path: [0; 256],
            current_stage: 0,
            menu_cursor_backup: 0,
            gameplay_ticks: 0,
        }
    }
}

impl GameManagerShim {
    /// `SHOTTYPE_ID(character, shottype)`
    #[must_use]
    pub const fn shottype_id(character: i32, shottype: i32) -> i32 {
        character * 2 + shottype
    }
    /// `CURRENT_SHOTTYPE()`
    #[must_use]
    pub fn current_shottype(&self) -> i32 {
        Self::shottype_id(self.character as i32, self.shot_type as i32)
    }
    /// Real `GameManager::HasExtraUnlocked`, kept as gameplay logic.
    #[must_use]
    pub fn has_extra_unlocked(&self, character: i32, shottype: i32) -> bool {
        let clear = &self.clrd[Self::shottype_id(character, shottype) as usize];
        let woc = clear.stages_cleared_without_continues;
        woc[1] == ALL_CLEARED as u8 || woc[2] == ALL_CLEARED as u8 || woc[3] == ALL_CLEARED as u8
    }
    /// `strcpy(this->replayPath, path)`
    pub fn set_replay_path(&mut self, path: &str) {
        for (slot, byte) in self.replay_path.iter_mut().zip(path.as_bytes()) {
            *slot = *byte as c_char;
        }
        if path.len() < self.replay_path.len() {
            self.replay_path[path.len()] = 0;
        }
    }
}

/// TODO(port): replace with the real `AsciiManager`.
#[repr(C)]
#[derive(Clone, Debug, Default)]
pub struct AsciiManagerShim {
    pub color: D3DCOLOR,
    pub is_selected: BOOL,
    pub scale_x: f32,
    pub scale_y: f32,
    /// Formatted strings, kept for tests until the real text renderer exists.
    pub rendered: Vec<String>,
}

/// Converts a C `char` buffer to bytes for the ASCII shim.
#[must_use]
pub fn c_char_bytes(buf: &[c_char]) -> Vec<u8> {
    buf.iter().map(|&c| c as u8).collect()
}

/// TODO(port): real `AsciiManager::AddFormatText` argument formatting.
#[derive(Clone, Debug)]
pub enum FormatArg {
    Int(i32),
    Uint(u32),
    Float(f32),
    Str(Vec<u8>),
}

impl FormatArg {
    fn text(&self, spec: &str) -> String {
        match self {
            Self::Int(v) => v.to_string(),
            Self::Uint(v) => v.to_string(),
            Self::Float(v) => {
                let precision = spec
                    .split('.')
                    .nth(1)
                    .and_then(|s| {
                        s.chars()
                            .take_while(|c| c.is_ascii_digit())
                            .collect::<String>()
                            .parse()
                            .ok()
                    })
                    .unwrap_or(2);
                format!("{v:.*}", precision)
            }
            Self::Str(bytes) => String::from_utf8_lossy(bytes).into_owned(),
        }
    }
}

impl AsciiManagerShim {
    /// TODO(port): real `AsciiManager::SetColor`.
    pub fn set_color(&mut self, color: D3DCOLOR) {
        self.color = color;
    }
    /// TODO(port): real `AsciiManager::AddString`.
    pub fn add_string(&mut self, pos: &D3DXVECTOR3, text: &[u8]) {
        self.rendered.push(format!(
            "@({:.0},{:.0}) {}",
            pos.x,
            pos.y,
            String::from_utf8_lossy(text)
        ));
    }
    /// TODO(port): real variadic `AsciiManager::AddFormatText`.
    pub fn add_format_text(&mut self, pos: &D3DXVECTOR3, fmt: &str, args: &[FormatArg]) {
        let mut out = String::new();
        let mut chars = fmt.chars().peekable();
        let mut arg_idx = 0usize;
        while let Some(c) = chars.next() {
            if c != '%' {
                out.push(c);
                continue;
            }
            if chars.peek() == Some(&'%') {
                chars.next();
                out.push('%');
                continue;
            }
            let mut spec = String::new();
            while let Some(&ch) = chars.peek() {
                chars.next();
                if matches!(ch, 's' | 'd' | 'f' | 'u') {
                    break;
                }
                spec.push(ch);
            }
            if let Some(arg) = args.get(arg_idx) {
                out.push_str(&arg.text(&spec));
                arg_idx += 1;
            }
        }
        self.rendered
            .push(format!("@({:.0},{:.0}) {}", pos.x, pos.y, out));
    }
    /// TODO(port): real `AsciiManager::SetScale`.
    pub fn set_scale(&mut self, x: f32, y: f32) {
        self.scale_x = x;
        self.scale_y = y;
    }
    /// TODO(port): real `AsciiManager::SetIsSelected`.
    pub fn set_is_selected(&mut self, value: BOOL) {
        self.is_selected = value;
    }
}

// ---------------------------------------------------------------------------
// Controller / timer shims.
// ---------------------------------------------------------------------------

thread_local! {
    static CONTROLLER_STATE: Global<[u8; 32]> = Global::new([0; 32]);
    /// TODO(port): real `g_ControllerMapping`.
    static CONTROLLER_MAPPING: Global<ControllerMapping> =
        Global::new(ControllerMapping::default());
    /// TODO(port): the static key-config joystick latch (initialised to DOWN).
    static LAST_JOYSTICK_INPUT: Global<ControllerButton> =
        Global::new(button::TH_BUTTON_DOWN as ControllerButton);
}

/// Turns a thread-local cell into a stable mutable reference. The game is
/// single-threaded, so the storage lives for the whole session.
pub(crate) fn global_mut<T>(key: &'static LocalKey<Global<T>>) -> &'static mut T {
    let ptr = key.with(|cell| cell.get() as *mut T);
    // SAFETY: `ptr` points into thread-local storage that outlives the call,
    // and th06 accesses each global from one thread at a time.
    unsafe { &mut *ptr }
}

/// TODO(port): real `Controller::GetControllerState`.
pub fn controller_get_state() -> [u8; 32] {
    *global_mut(&CONTROLLER_STATE)
}

/// TODO(port): test hook for `Controller::GetControllerState`.
pub fn set_controller_state(state: [u8; 32]) {
    *global_mut(&CONTROLLER_STATE) = state;
}

/// TODO(port): real `g_ControllerMapping`.
#[must_use]
pub fn controller_mapping() -> ControllerMapping {
    *global_mut(&CONTROLLER_MAPPING)
}

/// TODO(port): real `g_ControllerMapping`, mutable view.
pub fn controller_mapping_mut() -> &'static mut ControllerMapping {
    global_mut(&CONTROLLER_MAPPING)
}

/// TODO(port): key-config joystick latch.
#[must_use]
pub fn last_joystick_input() -> ControllerButton {
    *global_mut(&LAST_JOYSTICK_INPUT)
}

/// TODO(port): key-config joystick latch setter.
pub fn set_last_joystick_input(button: ControllerButton) {
    *global_mut(&LAST_JOYSTICK_INPUT) = button;
}

/// TODO(port): real `timeGetTime`; milliseconds since process start.
pub fn time_get_time() -> u32 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_millis()
        .min(u32::MAX as u128) as u32
}

/// TODO(port): real `timeBeginPeriod`.
pub fn time_begin_period(_period: u32) {}
/// TODO(port): real `timeEndPeriod`.
pub fn time_end_period(_period: u32) {}

// ---------------------------------------------------------------------------
// Replay-file helpers.
// ---------------------------------------------------------------------------

/// TODO(port): replace with the real file object returned by `FileSystem::OpenPath`.
///
/// Validation de-obfuscates the bytes in place, so the buffer is kept alive for
/// as long as the menu holds pointers into it.
pub struct ReplayFileBuffer {
    words: Vec<u32>,
    pub len: usize,
    pub path: String,
}

impl ReplayFileBuffer {
    /// `FileSystem::OpenPath(path, EXTERNAL_FILE)` plus `g_ReadFileSize`.
    #[must_use]
    pub fn open(path: &str) -> Option<Self> {
        let bytes = file_system::open_path(path, TRUE)?;
        let len = bytes.len();
        set_read_file_size(len as i32);
        let mut words = vec![0u32; len.div_ceil(4)];
        // SAFETY: `words` has at least `len` bytes and both pointers are valid
        // for `len` bytes; the file bytes are copied, never aliased.
        unsafe {
            ptr::copy_nonoverlapping(bytes.as_ptr(), words.as_mut_ptr() as *mut u8, len);
        }
        Some(Self {
            words,
            len,
            path: path.to_string(),
        })
    }

    /// Pointer consumed by `ValidateReplayData`.
    #[must_use]
    pub fn as_mut_replay_ptr(&mut self) -> *mut ReplayData {
        self.words.as_mut_ptr() as *mut ReplayData
    }

    /// The (possibly de-obfuscated) file bytes.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        // SAFETY: the backing `Vec<u32>` stores initialized bytes for `len`
        // bytes and outlives the returned slice.
        unsafe { std::slice::from_raw_parts(self.words.as_ptr() as *const u8, self.len) }
    }

    /// Copies the validated header into a `ReplayData` and resolves its seven
    /// stage-data offsets against this buffer, like `OFFSET_PTR` in C++.
    #[must_use]
    pub fn to_replay_data(&self) -> Option<ReplayData> {
        let header = ReplayFileHeader::from_bytes(self.bytes())?;
        let mut data = ReplayData::default();
        data.magic = header.magic.map(|b| b as c_char);
        data.version = header.version;
        data.shottype_id = header.shottype_id;
        data.difficulty = header.difficulty;
        data.checksum = header.checksum;
        data.rng_value_1 = header.rng_value_1;
        data.rng_value_2 = header.rng_value_2;
        data.key = header.key as i8;
        data.rng_value_3 = header.rng_value_3 as i8;
        data.date = header.date.map(|b| b as c_char);
        data.name = header.name.map(|b| b as c_char);
        data.score = header.score;
        data.slowdown_rate_2 = header.slowdown_rate_2;
        data.slowdown_rate = header.slowdown_rate;
        data.slowdown_rate_3 = header.slowdown_rate_3;
        let base = self.words.as_ptr() as usize;
        for (slot, offset) in header.stage_replay_data.iter().enumerate() {
            // SAFETY: validated offsets are relative to the start of this
            // buffer; a zero offset means "no stage data" (null in C++).
            data.stage_replay_data[slot] = if *offset == 0 {
                ptr::null_mut()
            } else {
                (base + *offset as usize) as *mut ReplayStageData
            };
        }
        Some(data)
    }

    /// Validates the buffer with the ported replay checker.
    #[must_use]
    pub fn validate(&mut self) -> ZunResult {
        validate_replay_data(self.as_mut_replay_ptr(), read_file_size())
    }
}

/// TODO(port): real `_mkdir("./replay")` / `FindFirstFile("th6_ud????.rpy")`.
#[must_use]
pub fn find_user_replay_paths() -> Vec<String> {
    let _ = std::fs::create_dir_all("./replay");
    let mut paths = Vec::new();
    if let Ok(entries) = std::fs::read_dir("./replay") {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if is_user_replay_name(&name) {
                paths.push(format!("./replay/{name}"));
            }
        }
    }
    paths
}

/// `th6_ud????.rpy` pattern check (the four `?` are any characters).
#[must_use]
pub fn is_user_replay_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    bytes.len() == 14 && &bytes[..6] == b"th6_ud" && &bytes[10..] == b".rpy"
}

/// TODO(port): real `FileSystem::OpenPath`.
pub fn file_bytes(path: &str) -> Option<Vec<u8>> {
    file_system::open_path(path, TRUE)
}

/// TODO(port): real `FileSystem::WriteDataToFile`.
pub fn write_file(path: &str, data: &[u8]) {
    let _ = file_system::write_data_to_file(path, data);
}

/// TODO(port): real `_strdate`; formats `MM/DD/YY` from the current date.
#[must_use]
pub fn format_date() -> [c_char; 9] {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    // Howard Hinnant's civil_from_days algorithm.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    if month <= 2 {
        year += 1;
    }
    let text = format!("{month:02}/{day:02}/{:02}", year.rem_euclid(100));
    let mut out = [0 as c_char; 9];
    for (slot, byte) in out.iter_mut().zip(text.as_bytes()) {
        *slot = *byte as c_char;
    }
    out
}

// ---------------------------------------------------------------------------
// Singleton accessors. `global_mut` hands out a stable `&mut` instead of a
// `RefMut`, so callers never borrow two of these globals from one `with`.
// ---------------------------------------------------------------------------

thread_local! {
    /// TODO(port): real `g_AnmManager`.
    static ANM_MANAGER: Global<AnmManagerShim> = Global::new(AnmManagerShim::default());
    /// TODO(port): real `g_SoundPlayer`.
    static SOUND_PLAYER: Global<SoundPlayerShim> = Global::new(SoundPlayerShim::default());
    /// TODO(port): real `g_Supervisor`.
    static SUPERVISOR: Global<SupervisorShim> = Global::new(SupervisorShim::default());
    /// TODO(port): real `g_GameManager`.
    static GAME_MANAGER: Global<GameManagerShim> = Global::new(GameManagerShim::default());
    /// TODO(port): real `g_AsciiManager`.
    static ASCII_MANAGER: Global<AsciiManagerShim> = Global::new(AsciiManagerShim::default());
}

/// TODO(port): real `g_AnmManager`.
pub fn anm_manager() -> &'static mut AnmManagerShim {
    global_mut(&ANM_MANAGER)
}
/// TODO(port): real `g_SoundPlayer`.
pub fn sound_player() -> &'static mut SoundPlayerShim {
    global_mut(&SOUND_PLAYER)
}
/// TODO(port): real `g_Supervisor`.
pub fn supervisor() -> &'static mut SupervisorShim {
    global_mut(&SUPERVISOR)
}
/// TODO(port): real `g_GameManager`.
pub fn game_manager() -> &'static mut GameManagerShim {
    global_mut(&GAME_MANAGER)
}
/// TODO(port): real `g_AsciiManager`.
pub fn ascii_manager() -> &'static mut AsciiManagerShim {
    global_mut(&ASCII_MANAGER)
}

// ---------------------------------------------------------------------------
// i18n strings used by the score keyboard (English build values).
// ---------------------------------------------------------------------------

/// TODO(port): from `i18n.tpl`; byte 0xB1 is Shift-JIS `･`, preserved so the
/// keyboard's 96 slots keep their original indices.
pub const TH_KEYBOARD: &[u8; 96] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZ.,:;\xB1@abcdefghijklmnopqrstuvwxyz+-/*=%0123456789(){}[]<>#!?'\"$      --";
/// TODO(port): from `i18n.tpl`.
pub const TH_UNKNOWN_SPELLCARD: &[u8] = b"??????";
/// TODO(port): from `i18n.tpl`.
pub const CHARACTER_NAMES: [&str; 6] = [
    "Hakurei Reimu (Spirit)",
    "Hakurei Reimu (Dream)",
    "Kirisame Marisa (Devil)",
    "Kirisame Marisa (Love)",
    "Satsuki Rin (Flower)",
    "Satsuki Rin (Wind)",
];
/// TODO(port): from `AnmIdx.hpp`.
pub const ANM_SCRIPT_TEXT_RESULTSCREEN_CHARACTER_NAME: i32 = 0x708;

/// The default font size used by result-screen text VMs.
pub const RESULT_FONT_SIZE: u8 = DEFAULT_ANM_FONT_SIZE as u8;
/// Anchor used by result-screen text VMs.
pub const RESULT_TEXT_ANCHOR: AnmVmAnchor = AnmVmAnchor::AnmVmAnchorTopLeft;

#[cfg(test)]
mod tests {
    use std::mem::offset_of;

    use super::*;

    #[test]
    fn constants_match_the_original_build() {
        assert_eq!(REPLAY_VERSION, 0x0102);
        assert_eq!(TH6K_VERSION, 16);
        assert_eq!(CATK_COUNT, 64);
        assert_eq!(HSCR_NUM_DIFFICULTIES, 5);
        assert_eq!(HSCR_NUM_SCORES_SLOTS, 10);
        assert_eq!(TOTAL_REPLAY_COUNT, 60);
        assert_eq!(TH_KEYBOARD.len(), RESULT_KEYBOARD_CHARACTERS);
        // The last two keyboard slots show SP/END sprites, so the raw '--'
        // bytes are replaced by the draw code rather than read as characters.
        assert_eq!(TH_KEYBOARD[RESULT_KEYBOARD_SPACE], b'-');
        assert_eq!(TH_KEYBOARD[RESULT_KEYBOARD_END], b'-');
    }

    #[test]
    fn user_replay_name_pattern() {
        assert!(is_user_replay_name("th6_ud0000.rpy"));
        assert!(is_user_replay_name("th6_udabcd.rpy"));
        assert!(!is_user_replay_name("th6_000.rpy"));
        assert!(!is_user_replay_name("th6_ud00000.rpy"));
        assert!(!is_user_replay_name("TH6_UD0000.rpy"));
    }

    #[test]
    fn format_date_shape() {
        let date = format_date();
        assert_eq!(date[2], b'/' as c_char);
        assert_eq!(date[5], b'/' as c_char);
        assert_eq!(date[8], 0);
    }

    #[test]
    fn ascii_formatter_preserves_arguments() {
        let mut ascii = AsciiManagerShim::default();
        let pos = D3DXVECTOR3::new(1.0, 2.0, 3.0);
        ascii.add_format_text(
            &pos,
            "%2d %.2f%% %8s",
            &[
                FormatArg::Int(7),
                FormatArg::Float(1.234),
                FormatArg::Str(b"AB".to_vec()),
            ],
        );
        assert!(ascii.rendered[0].ends_with("7 1.23% AB"));
    }

    #[test]
    fn shim_field_order() {
        assert!(offset_of!(GameManagerShim, catk) < offset_of!(GameManagerShim, clrd));
        assert!(offset_of!(GameManagerShim, clrd) < offset_of!(GameManagerShim, pscr));
        assert!(offset_of!(SupervisorShim, cfg) < offset_of!(SupervisorShim, cur_state));
    }

    #[test]
    fn extra_unlock_logic() {
        let mut gm = GameManagerShim::default();
        assert!(!gm.has_extra_unlocked(0, 0));
        for slot in gm.clrd[0].stages_cleared_without_continues.iter_mut() {
            *slot = ALL_CLEARED as u8;
        }
        assert!(gm.has_extra_unlocked(0, 0));
        assert!(!gm.has_extra_unlocked(1, 0));
    }

    #[test]
    fn replay_path_copy() {
        let mut gm = GameManagerShim::default();
        gm.set_replay_path("./replay/th6_01.rpy");
        assert_eq!(gm.replay_path[0], b'.' as c_char);
        assert_eq!(gm.replay_path[19], 0);
    }
}

/// TODO(port): from `Ending.cpp` / `MainMenu.cpp`; defined here so the shims
/// module does not need to import the screen modules for these two constants.
pub const RESULT_KEYBOARD_COLUMNS: usize = 16;
/// TODO(port): from `ResultScreen.hpp`.
pub const RESULT_KEYBOARD_ROWS: usize = 6;
/// TODO(port): from `ResultScreen.hpp`.
pub const RESULT_KEYBOARD_CHARACTERS: usize = RESULT_KEYBOARD_COLUMNS * RESULT_KEYBOARD_ROWS;
/// TODO(port): from `ResultScreen.hpp`.
pub const RESULT_KEYBOARD_SPACE: usize = 94;
/// TODO(port): from `ResultScreen.hpp`.
pub const RESULT_KEYBOARD_END: usize = 95;
/// TODO(port): from `ResultScreen.hpp`.
pub const RESULT_KEYBOARD: &[u8; 96] = TH_KEYBOARD;
