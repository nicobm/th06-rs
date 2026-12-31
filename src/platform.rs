//! Native platform backend: Wayland window/input via `winit`, with either pure
//! Vulkan rendering via `wgpu` (default `vulkan` feature) or pure OpenGL (Mesa
//! Zink) rendering (`--no-default-features --features gl`). No SDL, no X11, no
//! native build toolchain. Keyboard layouts use winit's dynamically loaded
//! `xkbcommon-dl` backend (`libxkbcommon` at runtime).
//!
//! Everything here is feature-gated (`platform`). With `--no-default-features`
//! the crate stays headless and its tests need no display or GPU.

pub mod render_demo {
//! Optional end-to-end rendering check for the real binary.
//!
//! Set `TH06_RENDER_ANM=1` to draw a real title-screen ANM sprite each frame
//! through the same `SpriteEngine` and Vulkan textured pipeline used by the port.
//! Off by default: the managers still route their draws through shims.

use std::cell::RefCell;

use crate::spriteengine::{anm_manager, current_draw_vertices, sprite_texture_id};
use crate::game::{AnmVm, ANM_OFFSET_TITLE01};
use crate::platform;

struct Demo {
    vertices: Vec<u8>,
    rgba: Vec<u8>,
    width: u32,
    height: u32,
}

thread_local! {
    static DEMO: RefCell<Option<Demo>> = const { RefCell::new(None) };
}

fn prepare() -> Option<Demo> {
    anm_manager(|manager| {
        if manager
            .LoadAnm(0, "data/title01.anm", ANM_OFFSET_TITLE01)
            .is_error()
        {
            return None;
        }

        let scripts: Vec<i32> = manager
            .scripts
            .iter()
            .enumerate()
            .filter(|&(_, &script)| script != 0)
            .map(|(idx, _)| idx as i32)
            .collect();
        let mut vm = AnmVm::new();
        for script_id in scripts {
            manager.SetNewScript(&mut vm, script_id);
            let _ = manager.RunAnm(&mut vm);
            vm.flags.set_is_visible(true);
            vm.flags.set_is_visible_override(true);
            if vm.color == crate::core::COLOR_NONE {
                vm.color = crate::core::COLOR_WHITE;
            }
            if manager.Draw2D(&vm).is_success() {
                break;
            }
        }

        let texture_id = sprite_texture_id(&vm)?;
        let (width, height, pixels) = manager.texture_rgba(texture_id)?;
        let mut vertices = current_draw_vertices();
        // ANM vertices are screen-space; map them to a full-screen clip quad
        // for this end-to-end check.
        let corners: [[f32; 2]; 4] = [[-1.0, -1.0], [1.0, -1.0], [-1.0, 1.0], [1.0, 1.0]];
        let uvs: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
        for (vertex, (corner, uv)) in vertices
            .as_chunks_mut::<24>().0.iter_mut()
            .zip(corners.into_iter().zip(uvs))
        {
            vertex[0..4].copy_from_slice(&corner[0].to_le_bytes());
            vertex[4..8].copy_from_slice(&corner[1].to_le_bytes());
            vertex[16..20].copy_from_slice(&uv[0].to_le_bytes());
            vertex[20..24].copy_from_slice(&uv[1].to_le_bytes());
        }
        Some(Demo {
            vertices,
            rgba: pixels.to_vec(),
            width,
            height,
        })
    })
}

pub fn draw() {
    DEMO.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.is_none() {
            *slot = prepare();
        }
        if let Some(demo) = slot.as_ref() {
            platform::draw_textured_vertices_dump(
                &demo.vertices,
                4,
                &demo.rgba,
                demo.width,
                demo.height,
            );
        }
    });
}

}

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread;

use wgpu::util::DeviceExt;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::platform::wayland::EventLoopBuilderExtWayland;
use winit::window::{Fullscreen, Window, WindowAttributes, WindowLevel};

use crate::core::button;

const LOGICAL_WIDTH: f32 = 640.0;
const LOGICAL_HEIGHT: f32 = 480.0;
const D3DCLEAR_TARGET: u32 = 0x0000_0001;

/// Fits the 4:3 logical canvas inside `target_width x target_height`,
/// returning `(scale, offset_x, offset_y, canvas_width, canvas_height)`.
#[must_use]
fn fit_canvas(target_width: u32, target_height: u32) -> (f32, f32, f32, f32, f32) {
    let scale = (target_width as f32 / LOGICAL_WIDTH).min(target_height as f32 / LOGICAL_HEIGHT);
    let canvas_w = (LOGICAL_WIDTH * scale).round().max(1.0);
    let canvas_h = (LOGICAL_HEIGHT * scale).round().max(1.0);
    let ox = ((target_width as f32 - canvas_w) * 0.5).floor().max(0.0);
    let oy = ((target_height as f32 - canvas_h) * 0.5).floor().max(0.0);
    (scale, ox, oy, canvas_w, canvas_h)
}

/// Blit rectangle as `(x, y, width, height)`, clamped to the target.
#[must_use]
fn canvas_blit_rect(target_width: u32, target_height: u32) -> (u32, u32, u32, u32) {
    let (_, ox, oy, canvas_w, canvas_h) = fit_canvas(target_width, target_height);
    let sc_x = (ox.round() as i64).clamp(0, target_width as i64) as u32;
    let sc_y = (oy.round() as i64).clamp(0, target_height as i64) as u32;
    let sc_w = (canvas_w as i64).clamp(1, (target_width as i64 - sc_x as i64).max(1)) as u32;
    let sc_h = (canvas_h as i64).clamp(1, (target_height as i64 - sc_y as i64).max(1)) as u32;
    (sc_x, sc_y, sc_w, sc_h)
}

const SHADER: &str = r#"
struct VertexInput {
    @location(0) clip_pos: vec4f,
    @location(1) uv: vec2f,
    @location(2) color: vec4f,
    @location(3) fog_color_op: vec4f,
    @location(4) fog_factor: f32,
};

struct VertexOutput {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
    @location(1) color: vec4f,
    @location(2) fog_color_op: vec4f,
    @location(3) fog_factor: f32,
};

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.position = input.clip_pos;
    out.uv = input.uv;
    out.color = input.color;
    out.fog_color_op = input.fog_color_op;
    out.fog_factor = input.fog_factor;
    return out;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4f {
    return input.color;
}

@group(0) @binding(0) var sprite_texture: texture_2d<f32>;
@group(0) @binding(1) var sprite_sampler: sampler;

@fragment
fn fs_textured(input: VertexOutput) -> @location(0) vec4f {
    let tex = textureSample(sprite_texture, sprite_sampler, input.uv);
    var out_color: vec4f;
    if (input.fog_color_op.w > 0.5) {
        out_color = vec4f(min(tex.rgb + input.color.rgb, vec3f(1.0)), tex.a * input.color.a);
    } else {
        out_color = tex * input.color;
    }
    if (out_color.a < (4.0 / 255.0)) {
        discard;
    }
    let rgb = mix(input.fog_color_op.xyz, out_color.rgb, input.fog_factor);
    return vec4f(rgb, out_color.a);
}

@fragment
fn fs_copy(input: VertexOutput) -> @location(0) vec4f {
    return textureSample(sprite_texture, sprite_sampler, input.uv);
}
"#;

/// GPU vertex matching `SHADER`'s `VertexInput` (64 bytes, tightly packed).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GpuVertex {
    pub clip_pos: [f32; 4],
    pub uv: [f32; 2],
    pub color: [f32; 4],
    /// `xyz` = linear fog RGB, `w` = `0.0` (modulate) or `1.0` (add).
    pub fog_color_op: [f32; 4],
    pub fog_factor: f32,
    pub _pad: f32,
}

const _: () = assert!(std::mem::size_of::<GpuVertex>() == 64);

fn write_vertices_as_bytes(verts: &[GpuVertex], out: &mut Vec<u8>) {
    out.clear();
    out.reserve(std::mem::size_of_val(verts));
    for v in verts {
        for f in v.clip_pos {
            out.extend_from_slice(&f.to_le_bytes());
        }
        for f in v.uv {
            out.extend_from_slice(&f.to_le_bytes());
        }
        for f in v.color {
            out.extend_from_slice(&f.to_le_bytes());
        }
        for f in v.fog_color_op {
            out.extend_from_slice(&f.to_le_bytes());
        }
        out.extend_from_slice(&v.fog_factor.to_le_bytes());
        out.extend_from_slice(&v._pad.to_le_bytes());
    }
}

fn vertices_as_bytes(verts: &[GpuVertex]) -> Vec<u8> {
    let mut out = Vec::new();
    write_vertices_as_bytes(verts, &mut out);
    out
}

/// Identifies a cached GPU texture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextureKey {
    SolidWhite,
    Anm(i32),
    Surface(i32),
}

/// Pipeline key selecting blend mode and depth state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PipelineKey {
    pub additive: bool,
    pub z_write: bool,
    pub z_test: bool,
}

/// One queued quad (4 vertices in triangle-strip order `[TL, TR, BL, BR]`).
#[derive(Clone, Copy, Debug)]
pub struct DrawQuad {
    pub vertices: [GpuVertex; 4],
    pub texture: TextureKey,
    pub pipeline: PipelineKey,
    pub is_3d: bool,
    pub viewport: [f32; 6],
}

/// Decodes a D3D `A8R8G8B8` color into `[r, g, b, a]` in `0.0..=1.0`.
#[must_use]
pub fn decode_argb(color: u32) -> [f32; 4] {
    [
        f32::from(((color >> 16) & 0xff) as u8) / 255.0,
        f32::from(((color >> 8) & 0xff) as u8) / 255.0,
        f32::from((color & 0xff) as u8) / 255.0,
        f32::from(((color >> 24) & 0xff) as u8) / 255.0,
    ]
}

struct InputState {
    bits: AtomicU16,
    closing: AtomicBool,
    pending_resize: AtomicU64,
}

impl InputState {
    fn new() -> Self {
        Self {
            bits: AtomicU16::new(0),
            closing: AtomicBool::new(false),
            pending_resize: AtomicU64::new(0),
        }
    }

    fn bits(&self) -> u16 {
        self.bits.load(Ordering::Relaxed)
    }

    fn is_closing(&self) -> bool {
        self.closing.load(Ordering::Relaxed)
    }
}

#[derive(Debug, Clone, Copy)]
enum PlatformEvent {
    SetFullscreen(bool),
}

static EVENT_PROXY: OnceLock<EventLoopProxy<PlatformEvent>> = OnceLock::new();
static IS_FULLSCREEN: AtomicBool = AtomicBool::new(true);
static REBIND_CAPTURE: AtomicBool = AtomicBool::new(false);

const DEFAULT_PRIMARY_KEYS: [KeyCode; 9] = [
    KeyCode::KeyJ,   // 0: Shoot
    KeyCode::KeyK,   // 1: Bomb
    KeyCode::KeyL,   // 2: Focus
    KeyCode::Escape, // 3: Menu / Back
    KeyCode::KeyW,   // 4: Up
    KeyCode::KeyS,   // 5: Down
    KeyCode::KeyA,   // 6: Left
    KeyCode::KeyD,   // 7: Right
    KeyCode::KeyI,   // 8: Skip
];

const ACTION_BITS: [u16; 9] = [
    button::TH_BUTTON_SHOOT,
    button::TH_BUTTON_BOMB,
    button::TH_BUTTON_FOCUS,
    button::TH_BUTTON_MENU,
    button::TH_BUTTON_UP,
    button::TH_BUTTON_DOWN,
    button::TH_BUTTON_LEFT,
    button::TH_BUTTON_RIGHT,
    button::TH_BUTTON_SKIP,
];

fn primary_keys() -> &'static Mutex<[KeyCode; 9]> {
    static KEYS: OnceLock<Mutex<[KeyCode; 9]>> = OnceLock::new();
    KEYS.get_or_init(|| Mutex::new(DEFAULT_PRIMARY_KEYS))
}

fn captured_key_slot() -> &'static Mutex<Option<KeyCode>> {
    static SLOT: OnceLock<Mutex<Option<KeyCode>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

/// Requests borderless fullscreen (`true`) or windowed (`false`) mode on the
/// live Wayland window.
pub fn set_fullscreen(enabled: bool) {
    IS_FULLSCREEN.store(enabled, Ordering::Relaxed);
    if let Some(proxy) = EVENT_PROXY.get() {
        let _ = proxy.send_event(PlatformEvent::SetFullscreen(enabled));
    }
}

/// Returns whether the Wayland window is currently in fullscreen mode.
#[must_use]
pub fn is_fullscreen() -> bool {
    IS_FULLSCREEN.load(Ordering::Relaxed)
}

/// Starts capturing the next non-repeat key press for live Key Config rebinding.
pub fn begin_key_capture() {
    if let Ok(mut slot) = captured_key_slot().lock() {
        *slot = None;
    }
    REBIND_CAPTURE.store(true, Ordering::Relaxed);
}

/// Cancels any pending Key Config key capture.
pub fn cancel_key_capture() {
    REBIND_CAPTURE.store(false, Ordering::Relaxed);
    if let Ok(mut slot) = captured_key_slot().lock() {
        *slot = None;
    }
}

/// Polls whether a key was captured since [`begin_key_capture`].
#[must_use]
pub fn poll_captured_key() -> Option<KeyCode> {
    captured_key_slot().lock().ok().and_then(|mut s| s.take())
}

fn rebind_primary_key(keys: &mut [KeyCode; 9], action: usize, code: KeyCode) {
    let old = keys[action];
    if let Some(other) = keys.iter().position(|&k| k == code) {
        keys[other] = old;
    }
    keys[action] = code;
}

/// Rebinds one of the 9 primary gameplay actions on the fly (swapping if
/// another action already used `code`).
pub fn set_primary_key(action: usize, code: KeyCode) {
    if action >= DEFAULT_PRIMARY_KEYS.len() {
        return;
    }
    if let Ok(mut keys) = primary_keys().lock() {
        rebind_primary_key(&mut keys, action, code);
    }
}

/// Restores all 9 primary keyboard bindings to their defaults (WASD + JKLI + Esc).
pub fn reset_default_keys() {
    if let Ok(mut keys) = primary_keys().lock() {
        *keys = DEFAULT_PRIMARY_KEYS;
    }
}

/// Human-readable ASCII label for a key code (shown in Options -> Key Config).
#[must_use]
pub fn key_code_label(code: KeyCode) -> String {
    match code {
        KeyCode::Escape => "ESC".to_owned(),
        KeyCode::Space => "SPACE".to_owned(),
        KeyCode::Enter => "ENTER".to_owned(),
        KeyCode::Tab => "TAB".to_owned(),
        KeyCode::Backspace => "BKSP".to_owned(),
        KeyCode::ShiftLeft => "LSHIFT".to_owned(),
        KeyCode::ShiftRight => "RSHIFT".to_owned(),
        KeyCode::ControlLeft => "LCTRL".to_owned(),
        KeyCode::ControlRight => "RCTRL".to_owned(),
        KeyCode::AltLeft => "LALT".to_owned(),
        KeyCode::AltRight => "RALT".to_owned(),
        KeyCode::ArrowUp => "UP".to_owned(),
        KeyCode::ArrowDown => "DOWN".to_owned(),
        KeyCode::ArrowLeft => "LEFT".to_owned(),
        KeyCode::ArrowRight => "RIGHT".to_owned(),
        other => {
            let dbg = format!("{other:?}");
            if let Some(ch) = dbg.strip_prefix("Key") {
                ch.to_owned()
            } else if let Some(d) = dbg.strip_prefix("Digit") {
                d.to_owned()
            } else {
                dbg.to_ascii_uppercase()
            }
        }
    }
}

/// Returns the formatted label of the primary key currently bound to `action`.
#[must_use]
pub fn primary_key_label(action: usize) -> String {
    let code = primary_keys()
        .lock()
        .ok()
        .and_then(|keys| keys.get(action).copied())
        .unwrap_or(KeyCode::Escape);
    key_code_label(code)
}

#[must_use]
fn key_bit(key: KeyCode) -> u16 {
    let mut primary = 0u16;
    if let Ok(keys) = primary_keys().lock() {
        for (i, &bound) in keys.iter().enumerate() {
            if bound == key {
                primary |= ACTION_BITS[i];
            }
        }
    }
    if primary != 0 {
        // The default Linux movement binding uses `S` for Down. The original
        // keyboard layout also exposes `S` as TH_BUTTON_S for the Extra-stage
        // unlock cheat, so keep both bits active instead of swallowing the
        // legacy bit behind the ergonomic binding.
        if key == KeyCode::KeyS {
            primary |= button::TH_BUTTON_S;
        }
        return primary;
    }
    match key {
        KeyCode::KeyZ | KeyCode::Space => button::TH_BUTTON_SHOOT,
        KeyCode::KeyX => button::TH_BUTTON_BOMB,
        KeyCode::ShiftLeft | KeyCode::ShiftRight => button::TH_BUTTON_FOCUS,
        KeyCode::ArrowUp | KeyCode::Numpad8 => button::TH_BUTTON_UP,
        KeyCode::ArrowDown | KeyCode::Numpad2 => button::TH_BUTTON_DOWN,
        KeyCode::ArrowLeft | KeyCode::Numpad4 => button::TH_BUTTON_LEFT,
        KeyCode::ArrowRight | KeyCode::Numpad6 => button::TH_BUTTON_RIGHT,
        KeyCode::Numpad7 => button::TH_BUTTON_UP_LEFT,
        KeyCode::Numpad9 => button::TH_BUTTON_UP_RIGHT,
        KeyCode::Numpad1 => button::TH_BUTTON_DOWN_LEFT,
        KeyCode::Numpad3 => button::TH_BUTTON_DOWN_RIGHT,
        KeyCode::ControlLeft | KeyCode::ControlRight => button::TH_BUTTON_SKIP,
        KeyCode::Enter => button::TH_BUTTON_ENTER,
        KeyCode::KeyQ => button::TH_BUTTON_Q,
        KeyCode::KeyS => button::TH_BUTTON_S,
        KeyCode::Home => button::TH_BUTTON_HOME,
        _ => 0,
    }
}

fn parse_key_name(name: &str) -> u16 {
    match name.trim().to_ascii_lowercase().as_str() {
        "up" | "w" => button::TH_BUTTON_UP,
        "down" | "s" => button::TH_BUTTON_DOWN,
        "left" | "a" => button::TH_BUTTON_LEFT,
        "right" | "d" => button::TH_BUTTON_RIGHT,
        "shoot" | "j" | "z" => button::TH_BUTTON_SHOOT,
        "bomb" | "k" | "x" => button::TH_BUTTON_BOMB,
        "focus" | "l" | "shift" => button::TH_BUTTON_FOCUS,
        "menu" | "esc" => button::TH_BUTTON_MENU,
        "skip" | "i" | "ctrl" => button::TH_BUTTON_SKIP,
        "enter" => button::TH_BUTTON_ENTER,
        "q" => button::TH_BUTTON_Q,
        "home" => button::TH_BUTTON_HOME,
        _ => 0,
    }
}

fn debug_key_bits() -> u16 {
    static DEBUG_BITS: OnceLock<u16> = OnceLock::new();
    *DEBUG_BITS.get_or_init(|| {
        let Ok(keys) = std::env::var("TH06_DEBUG_KEYS") else {
            return 0;
        };
        keys.split(',').fold(0u16, |acc, k| acc | parse_key_name(k))
    })
}

fn script_key_bits(frame: u32) -> u16 {
    static SCRIPT_KEYS: OnceLock<Vec<(u32, u32, u16)>> = OnceLock::new();
    let entries = SCRIPT_KEYS.get_or_init(|| {
        let Ok(spec) = std::env::var("TH06_SCRIPT_KEYS") else {
            return Vec::new();
        };
        let mut parsed = Vec::new();
        for item in spec.split(',') {
            let item = item.trim();
            if item.is_empty() {
                continue;
            }
            let Some((range, key)) = item.split_once(':') else {
                continue;
            };
            let (start, end) = if let Some((a, b)) = range.split_once('-') {
                let Ok(s) = a.trim().parse::<u32>() else {
                    continue;
                };
                let Ok(e) = b.trim().parse::<u32>() else {
                    continue;
                };
                (s, e)
            } else {
                let Ok(s) = range.trim().parse::<u32>() else {
                    continue;
                };
                (s, s)
            };
            let bit = parse_key_name(key);
            if bit != 0 {
                parsed.push((start, end, bit));
            }
        }
        parsed
    });
    entries
        .iter()
        .filter(|&&(s, e, _)| frame >= s && frame <= e)
        .fold(0u16, |acc, &(_, _, bit)| acc | bit)
}

#[expect(
    deprecated,
    reason = "the window must exist before the event loop starts so wgpu can bind its surface"
)]
fn create_window(
    event_loop: &EventLoop<PlatformEvent>,
    attrs: WindowAttributes,
) -> Result<Window, winit::error::OsError> {
    event_loop.create_window(attrs)
}

struct WaylandHandler {
    _window: Arc<Window>,
    input: Arc<InputState>,
    alt_pressed: bool,
}

impl ApplicationHandler<PlatformEvent> for WaylandHandler {
    fn resumed(&mut self, _event_loop: &ActiveEventLoop) {}

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: PlatformEvent) {
        match event {
            PlatformEvent::SetFullscreen(enabled) => {
                let next = if enabled {
                    Some(Fullscreen::Borderless(None))
                } else {
                    None
                };
                self._window.set_fullscreen(next);
                IS_FULLSCREEN.store(enabled, Ordering::Relaxed);
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: winit::window::WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => {
                self.input.closing.store(true, Ordering::Relaxed);
                event_loop.exit();
            }
            WindowEvent::Resized(size) => {
                if size.width > 0 && size.height > 0 {
                    let packed = (u64::from(size.width) << 32) | u64::from(size.height);
                    self.input.pending_resize.store(packed, Ordering::Relaxed);
                }
            }
            WindowEvent::ModifiersChanged(mods) => {
                self.alt_pressed = mods.state().alt_key();
            }
            WindowEvent::Focused(false) => {
                self.alt_pressed = false;
                self.input.bits.store(0, Ordering::Relaxed);
            }
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        physical_key: PhysicalKey::Code(code),
                        state,
                        repeat,
                        ..
                    },
                ..
            } => {
                if matches!(code, KeyCode::AltLeft | KeyCode::AltRight) {
                    self.alt_pressed = state == ElementState::Pressed;
                }
                if state == ElementState::Pressed
                    && !repeat
                    && (code == KeyCode::F11 || (code == KeyCode::Enter && self.alt_pressed))
                {
                    let enable = self._window.fullscreen().is_none();
                    let next = if enable {
                        Some(Fullscreen::Borderless(None))
                    } else {
                        None
                    };
                    self._window.set_fullscreen(next);
                    IS_FULLSCREEN.store(enable, Ordering::Relaxed);
                    // Swallow Alt+Enter so it never triggers pause or menu confirm.
                    let bits = &self.input.bits;
                    let current = bits.load(Ordering::Relaxed);
                    bits.store(current & !button::TH_BUTTON_ENTER, Ordering::Relaxed);
                    return;
                }
                if REBIND_CAPTURE.load(Ordering::Relaxed) {
                    if state == ElementState::Pressed && !repeat {
                        if let Ok(mut slot) = captured_key_slot().lock() {
                            *slot = Some(code);
                        }
                        REBIND_CAPTURE.store(false, Ordering::Relaxed);
                        self.input.bits.store(0, Ordering::Relaxed);
                    }
                    return;
                }
                // Key-repeat presses carry no new edge and would otherwise
                // re-arm a key swallowed while capturing a rebind (e.g. ESC).
                if repeat {
                    return;
                }
                let bit = key_bit(code);
                if bit != 0 {
                    let bits = &self.input.bits;
                    let current = bits.load(Ordering::Relaxed);
                    let next = match state {
                        ElementState::Pressed => current | bit,
                        ElementState::Released => current & !bit,
                    };
                    bits.store(next, Ordering::Relaxed);
                }
            }
            _ => {}
        }
    }
}

struct CachedTexture {
    generation: u64,
    bind_group_repeat: wgpu::BindGroup,
    bind_group_clamp: wgpu::BindGroup,
}

struct RenderFrameState {
    viewport: [f32; 6],
    fog_enabled: bool,
    fog_color: [f32; 3],
    fog_start: f32,
    fog_end: f32,
    z_test: bool,
    z_write: bool,
    clear_color: Option<u32>,
    quads: Vec<DrawQuad>,
    /// Geometry of the most recently presented logical frame, retained so a
    /// late `CopyBackBufferToTexture` request can capture it.
    last_frame_quads: Vec<DrawQuad>,
    last_clear_color: Option<u32>,
}

impl Default for RenderFrameState {
    fn default() -> Self {
        Self {
            viewport: [0.0, 0.0, LOGICAL_WIDTH, LOGICAL_HEIGHT, 0.0, 1.0],
            fog_enabled: false,
            fog_color: [0.0, 0.0, 0.0],
            fog_start: 1000.0,
            fog_end: 5000.0,
            z_test: true,
            z_write: true,
            clear_color: None,
            quads: Vec::with_capacity(256),
            last_frame_quads: Vec::new(),
            last_clear_color: None,
        }
    }
}

thread_local! {
    static FRAME_STATE: std::cell::RefCell<RenderFrameState> =
        std::cell::RefCell::new(RenderFrameState::default());
}

struct Batch {
    texture: TextureKey,
    pipeline: PipelineKey,
    is_3d: bool,
    clamp_uv: bool,
    viewport: [f32; 6],
    first_vertex: u32,
    vertex_count: u32,
}

struct VulkanBackend {
    _instance: wgpu::Instance,
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: wgpu::Surface<'static>,
    surface_config: wgpu::SurfaceConfiguration,
    scene_view: wgpu::TextureView,
    scene_depth_view: wgpu::TextureView,
    scene_bind_group: wgpu::BindGroup,
    blit_pipeline: wgpu::RenderPipeline,
    blit_quad: wgpu::Buffer,
    pipelines: HashMap<PipelineKey, wgpu::RenderPipeline>,
    legacy_pipeline: wgpu::RenderPipeline,
    legacy_textured_pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    sampler_repeat: wgpu::Sampler,
    sampler_clamp: wgpu::Sampler,
    textures: HashMap<TextureKey, CachedTexture>,
    vertex_buffer: Option<wgpu::Buffer>,
    vertex_buffer_capacity: usize,
    scratch_vertices: Vec<GpuVertex>,
    scratch_vertex_bytes: Vec<u8>,
    scratch_batches: Vec<Batch>,
    input: Arc<InputState>,
    width: u32,
    height: u32,
    frames: AtomicU32,
    bgra: bool,
    surface_supports_copy_src: bool,
    dump_path: Option<std::path::PathBuf>,
    dump_at_frame: u32,
    exit_after_frames: Option<u32>,
}

impl VulkanBackend {
    fn create_depth_view(device: &wgpu::Device, width: u32, height: u32) -> wgpu::TextureView {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("th06-depth"),
            size: wgpu::Extent3d {
                width: width.max(1),
                height: height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            texture_binding_view_dimension: None,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        tex.create_view(&wgpu::TextureViewDescriptor::default())
    }

    fn build_pipeline(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        format: wgpu::TextureFormat,
        layout: &wgpu::PipelineLayout,
        key: PipelineKey,
    ) -> wgpu::RenderPipeline {
        let vertex_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<GpuVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x4,
                    offset: 0,
                    shader_location: 0,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x2,
                    offset: 16,
                    shader_location: 1,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x4,
                    offset: 24,
                    shader_location: 2,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x4,
                    offset: 40,
                    shader_location: 3,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32,
                    offset: 56,
                    shader_location: 4,
                },
            ],
        };
        let blend = if key.additive {
            wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::SrcAlpha,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: wgpu::BlendOperation::Add,
                },
                alpha: wgpu::BlendComponent::OVER,
            }
        } else {
            wgpu::BlendState::ALPHA_BLENDING
        };
        let depth_compare = if key.z_test {
            wgpu::CompareFunction::LessEqual
        } else {
            wgpu::CompareFunction::Always
        };
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("th06-quad-pipeline"),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_main"),
                buffers: &[Some(vertex_layout)],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_textured"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(blend),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(key.z_write),
                depth_compare: Some(depth_compare),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        })
    }

    fn build_blit_pipeline(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        format: wgpu::TextureFormat,
        layout: &wgpu::PipelineLayout,
    ) -> wgpu::RenderPipeline {
        let vertex_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<GpuVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x4,
                    offset: 0,
                    shader_location: 0,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x2,
                    offset: 16,
                    shader_location: 1,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x4,
                    offset: 24,
                    shader_location: 2,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x4,
                    offset: 40,
                    shader_location: 3,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32,
                    offset: 56,
                    shader_location: 4,
                },
            ],
        };
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("th06-blit-pipeline"),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_main"),
                buffers: &[Some(vertex_layout)],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_copy"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        })
    }

    fn build_legacy_pipeline(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        layout: &wgpu::PipelineLayout,
        textured: bool,
    ) -> wgpu::RenderPipeline {
        const LEGACY_SHADER: &str = r#"
struct VertexInput {
    @location(0) position: vec4f,
    @location(1) uv: vec2f,
};
struct VertexOutput {
    @builtin(position) position: vec4f,
    @location(0) color: vec4f,
    @location(1) uv: vec2f,
};
@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.position = input.position;
    out.color = vec4f(input.uv.x, input.uv.y, 1.0, 1.0);
    out.uv = input.uv;
    return out;
}
@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4f {
    return input.color;
}
@group(0) @binding(0) var sprite_texture: texture_2d<f32>;
@group(0) @binding(1) var sprite_sampler: sampler;
@fragment
fn fs_textured(input: VertexOutput) -> @location(0) vec4f {
    return textureSample(sprite_texture, sprite_sampler, input.uv);
}
"#;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("th06-legacy-shader"),
            source: wgpu::ShaderSource::Wgsl(LEGACY_SHADER.into()),
        });
        let vertex_layout = wgpu::VertexBufferLayout {
            array_stride: 24,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x4,
                    offset: 0,
                    shader_location: 0,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x2,
                    offset: 16,
                    shader_location: 1,
                },
            ],
        };
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("th06-legacy-pipeline"),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[Some(vertex_layout)],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: if textured {
                    Some("fs_textured")
                } else {
                    Some("fs_main")
                },
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        })
    }

    fn request_backend(
        event_loop: &EventLoop<PlatformEvent>,
        window: &Arc<Window>,
        backends: wgpu::Backends,
    ) -> Result<(wgpu::Instance, wgpu::Surface<'static>, wgpu::Adapter), String> {
        let mut instance_desc = wgpu::InstanceDescriptor::new_with_display_handle(Box::new(
            event_loop.owned_display_handle(),
        ));
        instance_desc.backends = backends;
        let instance = wgpu::Instance::new(instance_desc);
        let surface = instance
            .create_surface(window.clone())
            .map_err(|e| format!("{backends:?} surface: {e}"))?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .map_err(|e| format!("{backends:?} adapter: {e}"))?;
        Ok((instance, surface, adapter))
    }

    fn new(width: u32, height: u32, title: &str, windowed: bool) -> Result<Self, String> {
        let owned_title = title.to_owned();
        let (tx, rx) = std::sync::mpsc::channel::<Result<Self, String>>();

        thread::Builder::new()
            .name("th06-wayland".to_owned())
            .spawn(move || {
                let setup =
                    (|| -> Result<(Self, EventLoop<PlatformEvent>, Arc<Window>), String> {
                        let mut builder = EventLoop::<PlatformEvent>::with_user_event();
                        builder.with_wayland().with_any_thread(true);
                        let event_loop = builder
                            .build()
                            .map_err(|e| format!("Wayland event loop: {e}"))?;
                        let _ = EVENT_PROXY.set(event_loop.create_proxy());

                        let headless = std::env::var_os("TH06_HEADLESS").is_some();
                        IS_FULLSCREEN.store(!headless && !windowed, Ordering::Relaxed);
                        let mut attrs = WindowAttributes::default()
                            .with_title(&owned_title)
                            .with_inner_size(winit::dpi::PhysicalSize::new(width, height))
                            .with_resizable(false)
                            .with_visible(!headless);
                        if !headless && !windowed {
                            attrs = attrs.with_fullscreen(Some(Fullscreen::Borderless(None)));
                        }
                        if std::env::var_os("TH06_ALWAYS_ON_TOP").is_some() {
                            attrs = attrs.with_window_level(WindowLevel::AlwaysOnTop);
                        }
                        let window = Arc::new(
                            create_window(&event_loop, attrs)
                                .map_err(|e| format!("Wayland window: {e}"))?,
                        );

                        #[cfg(all(feature = "vulkan", not(feature = "gl")))]
                        let order = [wgpu::Backends::VULKAN];
                        #[cfg(all(feature = "gl", not(feature = "vulkan")))]
                        let order = [wgpu::Backends::GL];

                        let mut chosen = None;
                        let mut errors = Vec::new();
                        for backend in order {
                            match Self::request_backend(&event_loop, &window, backend) {
                                Ok(res) => {
                                    chosen = Some(res);
                                    break;
                                }
                                Err(err) => errors.push(err),
                            }
                        }
                        let (instance, surface, adapter) =
                            chosen.ok_or_else(|| errors.join("; "))?;
                        let info = adapter.get_info();
                        let _ = VIDEO_ADAPTER_INFO.set(format!(
                            "{} ({:?}, driver: {})",
                            info.name, info.backend, info.driver
                        ));
                        crate::debug_print!(
                            "GPU adapter: {} ({:?}, driver={})\n",
                            info.name,
                            info.backend,
                            info.driver
                        );

                        let (device, queue) = pollster::block_on(
                            adapter.request_device(&wgpu::DeviceDescriptor {
                                label: Some("th06-gpu"),
                                required_features: wgpu::Features::empty(),
                                required_limits: wgpu::Limits::downlevel_webgl2_defaults()
                                    .using_resolution(adapter.limits()),
                                default_queue: wgpu::QueueDescriptor::default(),
                                experimental_features: wgpu::ExperimentalFeatures::default(),
                                memory_hints: wgpu::MemoryHints::default(),
                                trace: wgpu::Trace::Off,
                            }),
                        )
                        .map_err(|e| format!("GPU device: {e}"))?;

                        let caps = surface.get_capabilities(&adapter);
                        let preferred_format = caps
                            .formats
                            .iter()
                            .copied()
                            .find(|f| {
                                matches!(
                                    f,
                                    wgpu::TextureFormat::Bgra8Unorm
                                        | wgpu::TextureFormat::Rgba8Unorm
                                )
                            })
                            .or_else(|| caps.formats.first().copied())
                            .ok_or_else(|| "no surface texture format".to_owned())?;

                        let mut config = surface
                            .get_default_config(&adapter, width, height)
                            .ok_or_else(|| "no surface configuration".to_owned())?;
                        config.format = preferred_format;
                        config.present_mode = Self::choose_present_mode(&caps.present_modes);
                        let surface_supports_copy_src =
                            caps.usages.contains(wgpu::TextureUsages::COPY_SRC);
                        if surface_supports_copy_src {
                            config.usage |= wgpu::TextureUsages::COPY_SRC;
                        }
                        surface.configure(&device, &config);

                        let bind_group_layout =
                            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                                label: Some("th06-sprite-bind-group"),
                                entries: &[
                                    wgpu::BindGroupLayoutEntry {
                                        binding: 0,
                                        visibility: wgpu::ShaderStages::FRAGMENT,
                                        ty: wgpu::BindingType::Texture {
                                            sample_type: wgpu::TextureSampleType::Float {
                                                filterable: true,
                                            },
                                            view_dimension: wgpu::TextureViewDimension::D2,
                                            multisampled: false,
                                        },
                                        count: None,
                                    },
                                    wgpu::BindGroupLayoutEntry {
                                        binding: 1,
                                        visibility: wgpu::ShaderStages::FRAGMENT,
                                        ty: wgpu::BindingType::Sampler(
                                            wgpu::SamplerBindingType::Filtering,
                                        ),
                                        count: None,
                                    },
                                ],
                            });
                        let pipeline_layout =
                            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                                label: Some("th06-pipeline-layout"),
                                bind_group_layouts: &[Some(&bind_group_layout)],
                                immediate_size: 0,
                            });
                        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                            label: Some("th06-shader"),
                            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
                        });

                        let mut pipelines = HashMap::new();
                        for additive in [false, true] {
                            for z_write in [false, true] {
                                for z_test in [false, true] {
                                    let key = PipelineKey {
                                        additive,
                                        z_write,
                                        z_test,
                                    };
                                    pipelines.insert(
                                        key,
                                        Self::build_pipeline(
                                            &device,
                                            &shader,
                                            preferred_format,
                                            &pipeline_layout,
                                            key,
                                        ),
                                    );
                                }
                            }
                        }

                        let legacy_pipeline = Self::build_legacy_pipeline(
                            &device,
                            preferred_format,
                            &pipeline_layout,
                            false,
                        );
                        let legacy_textured_pipeline = Self::build_legacy_pipeline(
                            &device,
                            preferred_format,
                            &pipeline_layout,
                            true,
                        );

                        let sampler_repeat = device.create_sampler(&wgpu::SamplerDescriptor {
                            address_mode_u: wgpu::AddressMode::Repeat,
                            address_mode_v: wgpu::AddressMode::Repeat,
                            address_mode_w: wgpu::AddressMode::ClampToEdge,
                            mag_filter: wgpu::FilterMode::Linear,
                            min_filter: wgpu::FilterMode::Linear,
                            ..Default::default()
                        });
                        let sampler_clamp = device.create_sampler(&wgpu::SamplerDescriptor {
                            address_mode_u: wgpu::AddressMode::ClampToEdge,
                            address_mode_v: wgpu::AddressMode::ClampToEdge,
                            address_mode_w: wgpu::AddressMode::ClampToEdge,
                            mag_filter: wgpu::FilterMode::Linear,
                            min_filter: wgpu::FilterMode::Linear,
                            ..Default::default()
                        });

                        let scene_texture = device.create_texture(&wgpu::TextureDescriptor {
                            label: Some("th06-scene-640x480"),
                            size: wgpu::Extent3d {
                                width: LOGICAL_WIDTH as u32,
                                height: LOGICAL_HEIGHT as u32,
                                depth_or_array_layers: 1,
                            },
                            mip_level_count: 1,
                            sample_count: 1,
                            dimension: wgpu::TextureDimension::D2,
                            texture_binding_view_dimension: None,
                            format: preferred_format,
                            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                                | wgpu::TextureUsages::TEXTURE_BINDING
                                | wgpu::TextureUsages::COPY_SRC,
                            view_formats: &[],
                        });
                        let scene_view =
                            scene_texture.create_view(&wgpu::TextureViewDescriptor::default());
                        let scene_depth_view = Self::create_depth_view(
                            &device,
                            LOGICAL_WIDTH as u32,
                            LOGICAL_HEIGHT as u32,
                        );
                        let scene_bind_group =
                            device.create_bind_group(&wgpu::BindGroupDescriptor {
                                label: Some("th06-scene-bind-group"),
                                layout: &bind_group_layout,
                                entries: &[
                                    wgpu::BindGroupEntry {
                                        binding: 0,
                                        resource: wgpu::BindingResource::TextureView(&scene_view),
                                    },
                                    wgpu::BindGroupEntry {
                                        binding: 1,
                                        resource: wgpu::BindingResource::Sampler(&sampler_clamp),
                                    },
                                ],
                            });
                        let blit_pipeline = Self::build_blit_pipeline(
                            &device,
                            &shader,
                            preferred_format,
                            &pipeline_layout,
                        );
                        let blit_vertex = |x: f32, y: f32, u: f32, v: f32| GpuVertex {
                            clip_pos: [x, y, 0.0, 1.0],
                            uv: [u, v],
                            color: [1.0, 1.0, 1.0, 1.0],
                            fog_color_op: [0.0, 0.0, 0.0, 0.0],
                            fog_factor: 1.0,
                            _pad: 0.0,
                        };
                        let blit_quad = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                            label: Some("th06-blit-quad"),
                            contents: &vertices_as_bytes(&[
                                blit_vertex(-1.0, 1.0, 0.0, 0.0),
                                blit_vertex(1.0, 1.0, 1.0, 0.0),
                                blit_vertex(-1.0, -1.0, 0.0, 1.0),
                                blit_vertex(-1.0, -1.0, 0.0, 1.0),
                                blit_vertex(1.0, 1.0, 1.0, 0.0),
                                blit_vertex(1.0, -1.0, 1.0, 1.0),
                            ]),
                            usage: wgpu::BufferUsages::VERTEX,
                        });

                        let mut backend = Self {
                            _instance: instance,
                            device,
                            queue,
                            surface,
                            surface_config: config,
                            scene_view,
                            scene_depth_view,
                            scene_bind_group,
                            blit_pipeline,
                            blit_quad,
                            pipelines,
                            legacy_pipeline,
                            legacy_textured_pipeline,
                            bind_group_layout,
                            sampler_repeat,
                            sampler_clamp,
                            textures: HashMap::new(),
                            vertex_buffer: None,
                            vertex_buffer_capacity: 0,
                            scratch_vertices: Vec::with_capacity(4096),
                            scratch_vertex_bytes: Vec::with_capacity(
                                4096 * std::mem::size_of::<GpuVertex>(),
                            ),
                            scratch_batches: Vec::with_capacity(64),
                            input: Arc::new(InputState::new()),
                            width,
                            height,
                            frames: AtomicU32::new(0),
                            bgra: matches!(
                                preferred_format,
                                wgpu::TextureFormat::Bgra8Unorm
                                    | wgpu::TextureFormat::Bgra8UnormSrgb
                            ),
                            surface_supports_copy_src,
                            dump_path: frame_dump_path(),
                            dump_at_frame: std::env::var("TH06_DUMP_AT_FRAME")
                                .ok()
                                .and_then(|s| s.parse().ok())
                                .unwrap_or(120),
                            exit_after_frames: std::env::var("TH06_EXIT_AFTER_FRAMES")
                                .ok()
                                .and_then(|s| s.parse().ok()),
                        };
                        backend.upload_texture(
                            TextureKey::SolidWhite,
                            1,
                            1,
                            1,
                            &[255, 255, 255, 255],
                        );

                        Ok((backend, event_loop, window))
                    })();

                match setup {
                    Ok((backend, event_loop, window)) => {
                        let input = backend.input.clone();
                        let _ = tx.send(Ok(backend));
                        let mut handler = WaylandHandler {
                            _window: window,
                            input,
                            alt_pressed: false,
                        };
                        let _ = event_loop.run_app(&mut handler);
                    }
                    Err(error) => {
                        let _ = tx.send(Err(error));
                    }
                }
            })
            .map_err(|e| format!("Wayland event thread: {e}"))?;

        rx.recv()
            .map_err(|e| format!("Wayland setup channel: {e}"))?
    }

    /// Chooses a non-blocking swapchain present mode when the compositor
    /// supports one. The game already paces itself to 60 Hz; waiting on FIFO
    /// vblank in addition can miss a vblank and visibly hitch.
    #[must_use]
    fn choose_present_mode(available: &[wgpu::PresentMode]) -> wgpu::PresentMode {
        [
            wgpu::PresentMode::Mailbox,
            wgpu::PresentMode::Immediate,
            wgpu::PresentMode::FifoRelaxed,
            wgpu::PresentMode::Fifo,
        ]
        .into_iter()
        .find(|mode| available.contains(mode))
        .unwrap_or(wgpu::PresentMode::AutoVsync)
    }

    fn resize_if_needed(&mut self) {
        let packed = self.input.pending_resize.swap(0, Ordering::Relaxed);
        if packed == 0 {
            return;
        }
        let w = (packed >> 32) as u32;
        let h = (packed & 0xffff_ffff) as u32;
        if w > 0 && h > 0 && (w != self.width || h != self.height) {
            self.width = w;
            self.height = h;
            self.surface_config.width = w;
            self.surface_config.height = h;
            self.surface.configure(&self.device, &self.surface_config);
        }
    }

    fn upload_texture(
        &mut self,
        key: TextureKey,
        generation: u64,
        tex_width: u32,
        tex_height: u32,
        rgba: &[u8],
    ) {
        if tex_width == 0
            || tex_height == 0
            || rgba.len() < (tex_width as usize * tex_height as usize * 4)
        {
            return;
        }
        if let Some(existing) = self.textures.get(&key)
            && existing.generation == generation
        {
            return;
        }
        let row_bytes = tex_width as usize * 4;
        let bytes_per_row = (row_bytes as u32).div_ceil(256) * 256;
        let mut padded = vec![0u8; bytes_per_row as usize * tex_height as usize];
        for row in 0..tex_height as usize {
            let src = row * row_bytes;
            let dst = row * bytes_per_row as usize;
            padded[dst..dst + row_bytes].copy_from_slice(&rgba[src..src + row_bytes]);
        }
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("th06-texture"),
            size: wgpu::Extent3d {
                width: tex_width,
                height: tex_height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            texture_binding_view_dimension: None,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &padded,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row),
                rows_per_image: Some(tex_height),
            },
            wgpu::Extent3d {
                width: tex_width,
                height: tex_height,
                depth_or_array_layers: 1,
            },
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let make_bind_group = |sampler: &wgpu::Sampler| {
            self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.bind_group_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(sampler),
                    },
                ],
            })
        };
        let bind_group_repeat = make_bind_group(&self.sampler_repeat);
        let bind_group_clamp = make_bind_group(&self.sampler_clamp);
        self.textures.insert(
            key,
            CachedTexture {
                generation,
                bind_group_repeat,
                bind_group_clamp,
            },
        );
    }

    fn dump_frame(&self, texture: &wgpu::Texture) {
        let Some(path) = &self.dump_path else { return };
        let bytes_per_row = (self.width * 4).div_ceil(256) * 256;
        let size = bytes_per_row * self.height;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("th06-frame-dump"),
            size: size as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: Some(self.height),
                },
            },
            wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(std::iter::once(encoder.finish()));
        let (tx, rx) = std::sync::mpsc::channel();
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = tx.send(result);
            });
        let _ = self.device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        });
        if rx.recv().ok().and_then(Result::ok).is_none() {
            return;
        }
        {
            let mapped = match buffer.slice(..).get_mapped_range() {
                Ok(mapped) => mapped,
                Err(_) => return,
            };
            let row_bytes = self.width as usize * 4;
            let mut tight = Vec::with_capacity(row_bytes * self.height as usize);
            for row in 0..self.height as usize {
                let start = row * bytes_per_row as usize;
                tight.extend_from_slice(&mapped[start..start + row_bytes]);
            }
            if self.bgra {
                for pixel in tight.as_chunks_mut::<4>().0 {
                    pixel.swap(0, 2);
                }
            }
            if path.extension().and_then(|e| e.to_str()) == Some("png") {
                if let Ok(file) = std::fs::File::create(path) {
                    let mut encoder =
                        png::Encoder::new(std::io::BufWriter::new(file), self.width, self.height);
                    encoder.set_color(png::ColorType::Rgba);
                    encoder.set_depth(png::BitDepth::Eight);
                    if let Ok(mut writer) = encoder.write_header() {
                        let _ = writer.write_image_data(&tight);
                    }
                }
            } else {
                let _ = std::fs::write(path, &tight);
            }
        }
        buffer.unmap();
    }

    fn build_geometry(
        &self,
        quads: &[DrawQuad],
        pillarboxed: bool,
        clear_color: Option<u32>,
        all_vertices: &mut Vec<GpuVertex>,
        batches: &mut Vec<Batch>,
    ) {
        // When pillarboxed/letterboxed and a stage clears with a non-black fog
        // color, fill only the 4:3 canvas so the sidebars stay pure black.
        if pillarboxed
            && let Some(color) = clear_color
            && (color & 0x00ff_ffff) != 0
        {
            let rgba = decode_argb(color);
            let mk = |x: f32, y: f32| GpuVertex {
                clip_pos: [x, y, 1.0, 1.0],
                uv: [0.5, 0.5],
                color: rgba,
                fog_color_op: [0.0, 0.0, 0.0, 0.0],
                fog_factor: 1.0,
                _pad: 0.0,
            };
            all_vertices.extend_from_slice(&[
                mk(-1.0, 1.0),
                mk(1.0, 1.0),
                mk(-1.0, -1.0),
                mk(-1.0, -1.0),
                mk(1.0, 1.0),
                mk(1.0, -1.0),
            ]);
            batches.push(Batch {
                texture: TextureKey::SolidWhite,
                pipeline: PipelineKey {
                    additive: false,
                    z_write: false,
                    z_test: false,
                },
                is_3d: false,
                clamp_uv: true,
                viewport: [0.0, 0.0, LOGICAL_WIDTH, LOGICAL_HEIGHT, 0.0, 1.0],
                first_vertex: 0,
                vertex_count: 6,
            });
        }

        for quad in quads {
            let tex_key = if self.textures.contains_key(&quad.texture) {
                quad.texture
            } else {
                TextureKey::SolidWhite
            };
            let first = all_vertices.len() as u32;
            let v = &quad.vertices;
            all_vertices.extend_from_slice(&[v[0], v[1], v[2], v[2], v[1], v[3]]);
            let clamp_uv = !quad.is_3d
                && quad.vertices.iter().all(|vert| {
                    vert.uv[0] >= -0.001
                        && vert.uv[0] <= 1.001
                        && vert.uv[1] >= -0.001
                        && vert.uv[1] <= 1.001
                });

            let can_merge = batches.last().is_some_and(|b| {
                b.texture == tex_key
                    && b.pipeline == quad.pipeline
                    && b.is_3d == quad.is_3d
                    && b.clamp_uv == clamp_uv
                    && b.viewport == quad.viewport
            });
            if can_merge {
                if let Some(last) = batches.last_mut() {
                    last.vertex_count += 6;
                }
            } else {
                batches.push(Batch {
                    texture: tex_key,
                    pipeline: quad.pipeline,
                    is_3d: quad.is_3d,
                    clamp_uv,
                    viewport: quad.viewport,
                    first_vertex: first,
                    vertex_count: 6,
                });
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn encode_batches_to(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target_view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
        target_width: u32,
        target_height: u32,
        clear: wgpu::Color,
        vertex_buffer: Option<&wgpu::Buffer>,
        batches: &[Batch],
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("th06-main-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(clear),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });

        if let Some(vbuf) = vertex_buffer {
            pass.set_vertex_buffer(0, vbuf.slice(..));
            // Preserve the original 4:3 aspect ratio with black pillarbox/letterbox
            // bars whenever the window or fullscreen monitor is wider/taller.
            let (scale, ox, oy, canvas_w, canvas_h) = fit_canvas(target_width, target_height);
            let mut current_pipeline: Option<PipelineKey> = None;

            for batch in batches {
                if current_pipeline != Some(batch.pipeline)
                    && let Some(pipeline) = self.pipelines.get(&batch.pipeline)
                {
                    pass.set_pipeline(pipeline);
                    current_pipeline = Some(batch.pipeline);
                }
                if let Some(tex) = self.textures.get(&batch.texture) {
                    let bg = if batch.clamp_uv {
                        &tex.bind_group_clamp
                    } else {
                        &tex.bind_group_repeat
                    };
                    pass.set_bind_group(0, bg, &[]);
                }
                let [vx, vy, vw, vh, min_z, max_z] = batch.viewport;
                let sc_x =
                    ((ox + vx * scale).round() as i64).clamp(0, target_width as i64) as u32;
                let sc_y =
                    ((oy + vy * scale).round() as i64).clamp(0, target_height as i64) as u32;
                let sc_w = ((vw * scale).round() as i64)
                    .clamp(1, (target_width as i64 - sc_x as i64).max(1))
                    as u32;
                let sc_h = ((vh * scale).round() as i64)
                    .clamp(1, (target_height as i64 - sc_y as i64).max(1))
                    as u32;
                pass.set_scissor_rect(sc_x, sc_y, sc_w, sc_h);

                if batch.is_3d {
                    pass.set_viewport(
                        ox + vx * scale,
                        oy + vy * scale,
                        (vw * scale).max(1.0),
                        (vh * scale).max(1.0),
                        min_z.clamp(0.0, 1.0),
                        max_z.clamp(0.0, 1.0),
                    );
                } else {
                    pass.set_viewport(ox, oy, canvas_w, canvas_h, 0.0, 1.0);
                }
                pass.draw(
                    batch.first_vertex..batch.first_vertex + batch.vertex_count,
                    0..1,
                );
            }
        }
    }

    fn encode_scene_and_blit(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target_view: &wgpu::TextureView,
        clear: wgpu::Color,
        vertex_buffer: Option<&wgpu::Buffer>,
        batches: &[Batch],
    ) {
        // Rasterize the game at its native 640x480 logical resolution, then
        // stretch the scene into the 4:3 canvas of the output target. This
        // matches the original D3D backbuffer path and cuts fill-rate cost on
        // high-resolution and software-rendered displays.
        self.encode_batches_to(
            encoder,
            &self.scene_view,
            &self.scene_depth_view,
            LOGICAL_WIDTH as u32,
            LOGICAL_HEIGHT as u32,
            clear,
            vertex_buffer,
            batches,
        );
        let (sc_x, sc_y, sc_w, sc_h) = canvas_blit_rect(self.width, self.height);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("th06-blit-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.blit_pipeline);
        pass.set_bind_group(0, &self.scene_bind_group, &[]);
        pass.set_viewport(sc_x as f32, sc_y as f32, sc_w as f32, sc_h as f32, 0.0, 1.0);
        pass.set_scissor_rect(sc_x, sc_y, sc_w, sc_h);
        pass.set_vertex_buffer(0, self.blit_quad.slice(..));
        pass.draw(0..6, 0..1);
    }

    fn render_to_offscreen_and_dump(
        &self,
        clear: wgpu::Color,
        vertex_buffer: Option<&wgpu::Buffer>,
        batches: &[Batch],
    ) {
        let offscreen = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("th06-dump-offscreen"),
            size: wgpu::Extent3d {
                width: self.width.max(1),
                height: self.height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            texture_binding_view_dimension: None,
            format: self.surface_config.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let offscreen_view = offscreen.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        self.encode_scene_and_blit(
            &mut encoder,
            &offscreen_view,
            clear,
            vertex_buffer,
            batches,
        );
        self.queue.submit(std::iter::once(encoder.finish()));
        self.dump_frame(&offscreen);
    }

    fn render_batched(&mut self, clear_color: Option<u32>, quads: &[DrawQuad]) {
        self.resize_if_needed();
        let frame_no = self.frames.fetch_add(1, Ordering::Relaxed);
        let fast_frames = std::env::var_os("TH06_FAST_FRAMES").is_some();
        let should_dump = self.dump_path.is_some() && frame_no == self.dump_at_frame;
        if fast_frames && !should_dump {
            if let Some(limit) = self.exit_after_frames
                && frame_no + 1 >= limit
            {
                self.input.closing.store(true, Ordering::Relaxed);
            }
            return;
        }
        let frame = if fast_frames {
            None
        } else {
            Some(match self.surface.get_current_texture() {
                wgpu::CurrentSurfaceTexture::Success(frame) => frame,
                wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                    // Drop the acquired image before reconfiguring the surface;
                    // reconfiguring while `frame` is alive invalidates it and
                    // panics in `Surface::release_texture` on present/drop.
                    drop(frame);
                    self.surface.configure(&self.device, &self.surface_config);
                    return;
                }
                wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                    self.surface.configure(&self.device, &self.surface_config);
                    return;
                }
                _ => return,
            })
        };

        let clear = if let Some(color) = clear_color {
            let [r, g, b, a] = decode_argb(color);
            wgpu::Color {
                r: f64::from(r),
                g: f64::from(g),
                b: f64::from(b),
                a: f64::from(a),
            }
        } else {
            wgpu::Color::BLACK
        };

        // Reuse scratch buffers across frames so bullet-heavy spell cards
        // perform zero per-frame heap or GPU buffer allocations.
        let mut all_vertices = std::mem::take(&mut self.scratch_vertices);
        let mut vertex_bytes = std::mem::take(&mut self.scratch_vertex_bytes);
        let mut batches = std::mem::take(&mut self.scratch_batches);
        all_vertices.clear();
        batches.clear();
        self.build_geometry(
            quads,
            false,
            clear_color,
            &mut all_vertices,
            &mut batches,
        );

        if !all_vertices.is_empty() {
            write_vertices_as_bytes(&all_vertices, &mut vertex_bytes);
            if vertex_bytes.len() > self.vertex_buffer_capacity {
                let next_cap = vertex_bytes.len().max(256 * 1024).next_power_of_two();
                self.vertex_buffer = Some(self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("th06-frame-vertices"),
                    size: next_cap as u64,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }));
                self.vertex_buffer_capacity = next_cap;
            }
            if let Some(buf) = self.vertex_buffer.as_ref() {
                self.queue.write_buffer(buf, 0, &vertex_bytes);
            }
        }
        let vertex_buffer = if all_vertices.is_empty() {
            None
        } else {
            self.vertex_buffer.as_ref()
        };
        if let Some(frame) = frame.as_ref() {
            let view = frame
                .texture
                .create_view(&wgpu::TextureViewDescriptor::default());
            let mut encoder = self
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            self.encode_scene_and_blit(
                &mut encoder,
                &view,
                clear,
                vertex_buffer,
                &batches,
            );
            self.queue.submit(std::iter::once(encoder.finish()));
            if should_dump {
                if self.surface_supports_copy_src {
                    self.dump_frame(&frame.texture);
                } else {
                    self.render_to_offscreen_and_dump(clear, vertex_buffer, &batches);
                }
            }
        } else if should_dump {
            self.render_to_offscreen_and_dump(clear, vertex_buffer, &batches);
        }
        self.scratch_vertices = all_vertices;
        self.scratch_vertex_bytes = vertex_bytes;
        self.scratch_batches = batches;
        if let Some(frame) = frame {
            self.queue.present(frame);
        }
        if let Some(limit) = self.exit_after_frames
            && frame_no + 1 >= limit
        {
            self.input.closing.store(true, Ordering::Relaxed);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn capture_logical_frame(
        &self,
        quads: &[DrawQuad],
        clear_color: Option<u32>,
        src_x: i32,
        src_y: i32,
        width: i32,
        height: i32,
        dst_width: u32,
        dst_height: u32,
    ) -> Option<Vec<u8>> {
        if dst_width == 0 || dst_height == 0 || width <= 0 || height <= 0 {
            return None;
        }
        let frame_width = LOGICAL_WIDTH as u32;
        let frame_height = LOGICAL_HEIGHT as u32;
        let clear = clear_color.map_or(wgpu::Color::BLACK, |color| {
            let [r, g, b, a] = decode_argb(color);
            wgpu::Color {
                r: f64::from(r),
                g: f64::from(g),
                b: f64::from(b),
                a: f64::from(a),
            }
        });
        let mut vertices = Vec::new();
        let mut batches = Vec::new();
        self.build_geometry(quads, false, clear_color, &mut vertices, &mut batches);
        let vertex_buffer = if vertices.is_empty() {
            None
        } else {
            Some(
                self.device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("th06-capture-vertices"),
                        contents: &vertices_as_bytes(&vertices),
                        usage: wgpu::BufferUsages::VERTEX,
                    }),
            )
        };
        let offscreen = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("th06-backbuffer-capture"),
            size: wgpu::Extent3d {
                width: frame_width,
                height: frame_height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            texture_binding_view_dimension: None,
            format: self.surface_config.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = offscreen.create_view(&wgpu::TextureViewDescriptor::default());
        let depth = Self::create_depth_view(&self.device, frame_width, frame_height);
        let row_bytes = frame_width * 4;
        let bytes_per_row = row_bytes.div_ceil(256) * 256;
        let size = bytes_per_row * frame_height;
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("th06-capture-readback"),
            size: size as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        self.encode_batches_to(
            &mut encoder,
            &view,
            &depth,
            frame_width,
            frame_height,
            clear,
            vertex_buffer.as_ref(),
            &batches,
        );
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &offscreen,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: Some(frame_height),
                },
            },
            wgpu::Extent3d {
                width: frame_width,
                height: frame_height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(std::iter::once(encoder.finish()));
        let (tx, rx) = std::sync::mpsc::channel();
        readback
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = tx.send(result);
            });
        let _ = self.device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        });
        rx.recv().ok().and_then(Result::ok)?;
        let mapped = readback.slice(..).get_mapped_range().ok()?;
        let mut frame = Vec::with_capacity((frame_width * frame_height * 4) as usize);
        for row in 0..frame_height as usize {
            let start = row * bytes_per_row as usize;
            frame.extend_from_slice(&mapped[start..start + row_bytes as usize]);
        }
        drop(mapped);
        readback.unmap();
        if self.bgra {
            for pixel in frame.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
        }

        let src_left = src_x.clamp(0, frame_width as i32);
        let src_top = src_y.clamp(0, frame_height as i32);
        let src_right = src_x.saturating_add(width).clamp(0, frame_width as i32);
        let src_bottom = src_y.saturating_add(height).clamp(0, frame_height as i32);
        let src_w = (src_right - src_left).max(0);
        let src_h = (src_bottom - src_top).max(0);
        if src_w == 0 || src_h == 0 {
            return None;
        }
        let dst_w = dst_width as usize;
        let dst_h = dst_height as usize;
        let mut out = vec![0u8; dst_w * dst_h * 4];
        if src_w as u32 == dst_width && src_h as u32 == dst_height {
            let row_bytes_src = frame_width as usize * 4;
            let src_row_bytes = src_w as usize * 4;
            for dy in 0..dst_h {
                let src_row = (src_top as usize + dy) * row_bytes_src + src_left as usize * 4;
                let dst_row = dy * dst_w * 4;
                out[dst_row..dst_row + src_row_bytes]
                    .copy_from_slice(&frame[src_row..src_row + src_row_bytes]);
            }
        } else {
            for dy in 0..dst_h {
                let sy = src_top
                    + ((dy as f32 + 0.5) * src_h as f32 / dst_h as f32).floor() as i32;
                let sy = sy.clamp(src_top, src_bottom - 1) as usize;
                for dx in 0..dst_w {
                    let sx = src_left
                        + ((dx as f32 + 0.5) * src_w as f32 / dst_w as f32).floor() as i32;
                    let sx = sx.clamp(src_left, src_right - 1) as usize;
                    let src = (sy * frame_width as usize + sx) * 4;
                    let dst = (dy * dst_w + dx) * 4;
                    out[dst..dst + 4].copy_from_slice(&frame[src..src + 4]);
                }
            }
        }
        Some(out)
    }

    fn draw_legacy_textured(
        &self,
        vertices: &[u8],
        count: u32,
        rgba: &[u8],
        tex_width: u32,
        tex_height: u32,
        dump: bool,
    ) {
        if tex_width == 0 || tex_height == 0 || rgba.len() < (tex_width * tex_height * 4) as usize {
            return;
        }
        let bytes_per_row = (tex_width * 4).div_ceil(256) * 256;
        let mut padded = vec![0u8; bytes_per_row as usize * tex_height as usize];
        for row in 0..tex_height as usize {
            let src = row * tex_width as usize * 4;
            let dst = row * bytes_per_row as usize;
            padded[dst..dst + tex_width as usize * 4]
                .copy_from_slice(&rgba[src..src + tex_width as usize * 4]);
        }
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("th06-legacy-texture"),
            size: wgpu::Extent3d {
                width: tex_width,
                height: tex_height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            texture_binding_view_dimension: None,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &padded,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row),
                rows_per_image: Some(tex_height),
            },
            wgpu::Extent3d {
                width: tex_width,
                height: tex_height,
                depth_or_array_layers: 1,
            },
        );
        let texture_view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&texture_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler_clamp),
                },
            ],
        });
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            _ => return,
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let vertex_buffer = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("th06-legacy-vertices"),
                contents: vertices,
                usage: wgpu::BufferUsages::VERTEX,
            });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.legacy_textured_pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.set_vertex_buffer(0, vertex_buffer.slice(..));
            pass.draw(0..count, 0..1);
        }
        self.queue.submit(std::iter::once(encoder.finish()));
        if dump {
            self.dump_frame(&frame.texture);
        }
        self.queue.present(frame);
    }

    fn draw_legacy(&self, color: u32, vertices: Option<(&[u8], u32)>, dump: bool) {
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            _ => return,
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let [r, g, b, a] = decode_argb(color);
        let clear = wgpu::Color {
            r: f64::from(r),
            g: f64::from(g),
            b: f64::from(b),
            a: f64::from(a),
        };
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(clear),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if let Some((bytes, count)) = vertices {
                let buffer = self
                    .device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("th06-legacy-vertices"),
                        contents: bytes,
                        usage: wgpu::BufferUsages::VERTEX,
                    });
                pass.set_pipeline(&self.legacy_pipeline);
                pass.set_vertex_buffer(0, buffer.slice(..));
                pass.draw(0..count, 0..1);
            }
        }
        self.queue.submit(std::iter::once(encoder.finish()));
        if dump {
            self.dump_frame(&frame.texture);
        }
        self.queue.present(frame);
    }
}

static BACKEND: OnceLock<Mutex<Option<VulkanBackend>>> = OnceLock::new();
static VIDEO_ADAPTER_INFO: OnceLock<String> = OnceLock::new();
static VIDEO_INIT_ERROR: OnceLock<String> = OnceLock::new();

/// Human-readable graphics backend selected at compile time.
#[cfg(all(feature = "vulkan", not(feature = "gl")))]
pub const VIDEO_BACKEND_NAME: &str = "Vulkan (wgpu)";

/// Human-readable graphics backend selected at compile time.
#[cfg(all(feature = "gl", not(feature = "vulkan")))]
pub const VIDEO_BACKEND_NAME: &str = "OpenGL/EGL (wgpu)";

/// Human-readable graphics backend selected at compile time.
#[cfg(not(any(feature = "vulkan", feature = "gl")))]
pub const VIDEO_BACKEND_NAME: &str = "none";

/// Adapter details reported by wgpu after [`init`] succeeds.
#[must_use]
pub fn video_adapter_info() -> Option<&'static str> {
    VIDEO_ADAPTER_INFO.get().map(String::as_str)
}

/// Error reported by the last failed [`init_windowed`] attempt.
#[must_use]
pub fn video_init_error() -> Option<&'static str> {
    VIDEO_INIT_ERROR.get().map(String::as_str)
}

thread_local! {
    static FRAME_DUMP_PATH_OVERRIDE: std::cell::RefCell<Option<std::path::PathBuf>> =
        const { std::cell::RefCell::new(None) };
}

/// Records an already-resolved frame dump path (so changing CWD afterwards
/// does not break `TH06_DUMP_FRAME`).
pub fn set_frame_dump_path(path: Option<std::path::PathBuf>) {
    FRAME_DUMP_PATH_OVERRIDE.with(|slot| *slot.borrow_mut() = path);
}

fn frame_dump_path() -> Option<std::path::PathBuf> {
    FRAME_DUMP_PATH_OVERRIDE
        .with(|slot| slot.borrow().clone())
        .or_else(|| std::env::var_os("TH06_DUMP_FRAME").map(std::path::PathBuf::from))
}

fn backend() -> Option<MutexGuard<'static, Option<VulkanBackend>>> {
    BACKEND.get_or_init(|| Mutex::new(None)).lock().ok()
}

/// Creates the Wayland window and GPU device. Idempotent.
pub fn init(width: u32, height: u32, title: &str) -> Result<(), String> {
    init_windowed(width, height, title, false)
}

/// Creates the Wayland window and GPU device, honoring the configured
/// windowed/fullscreen start mode. Idempotent.
pub fn init_windowed(
    width: u32,
    height: u32,
    title: &str,
    windowed: bool,
) -> Result<(), String> {
    let mut guard = backend().ok_or_else(|| "platform mutex poisoned".to_owned())?;
    if guard.is_some() {
        return Ok(());
    }
    let created = match VulkanBackend::new(width, height, title, windowed) {
        Ok(created) => created,
        Err(err) => {
            let _ = VIDEO_INIT_ERROR.set(err.clone());
            return Err(err);
        }
    };
    *guard = Some(created);
    Ok(())
}

#[must_use]
pub fn is_initialized() -> bool {
    backend().map(|guard| guard.is_some()).unwrap_or(false)
}

#[must_use]
pub fn raw_input_bits() -> u16 {
    let Some(guard) = backend() else { return 0 };
    let Some(backend) = guard.as_ref() else {
        return 0;
    };
    let frame = backend.frames.load(Ordering::Relaxed);
    backend.input.bits() | debug_key_bits() | script_key_bits(frame)
}

#[must_use]
pub fn is_closing() -> bool {
    backend()
        .and_then(|guard| guard.as_ref().map(|b| b.input.is_closing()))
        .unwrap_or(false)
}

#[must_use]
pub fn has_texture_gen(key: TextureKey, generation: u64) -> bool {
    let Some(guard) = backend() else {
        return false;
    };
    let Some(backend) = guard.as_ref() else {
        return false;
    };
    backend
        .textures
        .get(&key)
        .is_some_and(|tex| tex.generation == generation)
}

pub fn sync_texture(key: TextureKey, generation: u64, width: u32, height: u32, rgba: &[u8]) {
    let Some(mut guard) = backend() else { return };
    if let Some(backend) = guard.as_mut() {
        backend.upload_texture(key, generation, width, height, rgba);
    }
}

pub fn unload_texture(key: TextureKey) {
    let Some(mut guard) = backend() else { return };
    if let Some(backend) = guard.as_mut() {
        backend.textures.remove(&key);
    }
}

pub fn begin_frame() {
    FRAME_STATE.with(|cell| {
        cell.borrow_mut().quads.clear();
    });
}

pub fn end_frame() {
    let clear_color = FRAME_STATE.with(|cell| cell.borrow_mut().clear_color.take());
    let Some(mut guard) = backend() else { return };
    let Some(backend) = guard.as_mut() else { return };
    FRAME_STATE.with(|cell| {
        let state = cell.borrow();
        backend.render_batched(clear_color, &state.quads);
    });
    // Keep two quad buffers alive and swap them each frame instead of
    // allocating a fresh `Vec` through `mem::take` in the render hot path.
    FRAME_STATE.with(|cell| {
        let mut state = cell.borrow_mut();
        state.last_clear_color = clear_color;
        let RenderFrameState {
            last_frame_quads,
            quads,
            ..
        } = &mut *state;
        std::mem::swap(last_frame_quads, quads);
        quads.clear();
    });
}

/// Captures `src_x,src_y,width,height` from the most recently presented
/// 640x480 logical frame, resampled to `dst_width x dst_height` RGBA8.
/// Used by `SpriteEngine::CopyBackBufferToTexture` for the pause/retry
/// background snapshot.
#[must_use]
pub fn capture_backbuffer_rect(
    src_x: i32,
    src_y: i32,
    width: i32,
    height: i32,
    dst_width: u32,
    dst_height: u32,
) -> Option<Vec<u8>> {
    let (quads, clear_color) = FRAME_STATE.with(|cell| {
        let state = cell.borrow();
        (state.last_frame_quads.clone(), state.last_clear_color)
    });
    let guard = backend()?;
    let backend = guard.as_ref()?;
    backend.capture_logical_frame(
        &quads,
        clear_color,
        src_x,
        src_y,
        width,
        height,
        dst_width,
        dst_height,
    )
}

pub fn clear(flags: u32, color: u32) {
    if flags & D3DCLEAR_TARGET != 0 {
        let color = std::env::var("TH06_DEBUG_CLEAR")
            .ok()
            .and_then(|value| u32::from_str_radix(value.trim_start_matches("0x"), 16).ok())
            .unwrap_or(color);
        FRAME_STATE.with(|cell| cell.borrow_mut().clear_color = Some(color));
    }
}

pub fn set_viewport(x: u32, y: u32, width: u32, height: u32, min_z: f32, max_z: f32) {
    FRAME_STATE.with(|cell| {
        cell.borrow_mut().viewport = [
            x as f32,
            y as f32,
            width.max(1) as f32,
            height.max(1) as f32,
            min_z,
            max_z,
        ];
    });
}

pub fn set_fog(enabled: Option<bool>, color: Option<u32>, start: Option<f32>, end: Option<f32>) {
    FRAME_STATE.with(|cell| {
        let mut state = cell.borrow_mut();
        if let Some(on) = enabled {
            state.fog_enabled = on;
        }
        if let Some(c) = color {
            let [r, g, b, _] = decode_argb(c);
            state.fog_color = [r, g, b];
        }
        if let Some(s) = start {
            state.fog_start = s;
        }
        if let Some(e) = end {
            state.fog_end = e;
        }
    });
}

pub fn set_z_test(enabled: bool) {
    FRAME_STATE.with(|cell| cell.borrow_mut().z_test = enabled);
}

pub fn set_z_write(enabled: bool) {
    FRAME_STATE.with(|cell| cell.borrow_mut().z_write = enabled);
}

#[must_use]
pub fn current_viewport() -> [f32; 6] {
    FRAME_STATE.with(|cell| cell.borrow().viewport)
}

#[must_use]
pub fn current_z_test() -> bool {
    FRAME_STATE.with(|cell| cell.borrow().z_test)
}

#[must_use]
pub fn current_fog() -> (bool, [f32; 3], f32, f32) {
    FRAME_STATE.with(|cell| {
        let s = cell.borrow();
        (s.fog_enabled, s.fog_color, s.fog_start, s.fog_end)
    })
}

pub fn queue_quad(quad: DrawQuad) {
    FRAME_STATE.with(|cell| cell.borrow_mut().quads.push(quad));
}

pub fn queue_colored_rect_xyzrwh(verts: &[(f32, f32, f32, u32); 4], additive: bool) {
    let viewport = current_viewport();
    let z_test = current_z_test();
    let mut gpu_verts = [GpuVertex::default(); 4];
    for (dst, &(x, y, z, color)) in gpu_verts.iter_mut().zip(verts.iter()) {
        *dst = GpuVertex {
            clip_pos: [x / 320.0 - 1.0, 1.0 - y / 240.0, z.clamp(0.0, 1.0), 1.0],
            uv: [0.5, 0.5],
            color: decode_argb(color),
            fog_color_op: [0.0, 0.0, 0.0, 0.0],
            fog_factor: 1.0,
            _pad: 0.0,
        };
    }
    queue_quad(DrawQuad {
        vertices: gpu_verts,
        texture: TextureKey::SolidWhite,
        pipeline: PipelineKey {
            additive,
            z_write: false,
            z_test,
        },
        is_3d: false,
        viewport,
    });
}

/// `IDirect3DDevice8::Present` bridge; presentation happens in [`end_frame`].
pub fn present() {}

/// Legacy textured draw helper kept for `render_demo` and `preview_anm`.
pub fn draw_textured_vertices(vertices: &[u8], count: u32, rgba: &[u8], width: u32, height: u32) {
    let Some(guard) = backend() else { return };
    if let Some(backend) = guard.as_ref() {
        backend.draw_legacy_textured(vertices, count, rgba, width, height, false);
    }
}

/// Debug variant of [`draw_textured_vertices`] that dumps the frame.
pub fn draw_textured_vertices_dump(
    vertices: &[u8],
    count: u32,
    rgba: &[u8],
    width: u32,
    height: u32,
) {
    let Some(guard) = backend() else { return };
    if let Some(backend) = guard.as_ref() {
        backend.draw_legacy_textured(vertices, count, rgba, width, height, true);
    }
}

/// Debug variant that dumps the rendered frame when `TH06_DUMP_FRAME` is set.
pub fn draw_vertices_dump(vertices: &[u8], count: u32) {
    let Some(guard) = backend() else { return };
    if let Some(backend) = guard.as_ref() {
        backend.draw_legacy(0, Some((vertices, count)), true);
    }
}

/// Pure-Rust Wayland CSD font selector for Japanese window titles.
///
/// Compositors without server-side decorations (such as GNOME / Mutter on
/// Fedora Silverblue) draw window title bars via `winit`'s pure-Rust
/// `sctk-adwaita` (`ab_glyph`), which queries `fc-match` for a single font
/// without glyph fallback. When the default UI font (e.g. Adwaita Sans or
/// Cantarell) lacks kanji glyphs, we verify a system CJK+Latin font using
/// pure-Rust `ab_glyph` (including variable-font bold `wght = 700.0` and every
/// non-control character in the title) and point `FONTCONFIG_FILE` at a tiny
/// temporary font directory containing only that font so `sctk-adwaita`
/// renders both kanji and Latin characters cleanly.
fn font_supports_title(path: &std::path::Path, title: &str) -> bool {
    use ab_glyph::{Font, FontRef, PxScale, ScaleFont, VariableFont};

    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };

    let check_weight = |bold: bool| -> bool {
        let Ok(mut font) = FontRef::try_from_slice(&bytes) else {
            return false;
        };
        if bold {
            font.set_variation(b"wght", 700.0);
        }
        if font.pt_to_px_scale(11.0).is_none() {
            return false;
        }
        let scaled = font.as_scaled(PxScale::from(16.0));
        for c in title.chars() {
            if c.is_control() {
                continue;
            }
            if font.glyph_id(c).0 == 0 {
                return false;
            }
            if !c.is_whitespace() && scaled.outline_glyph(scaled.scaled_glyph(c)).is_none() {
                return false;
            }
        }
        true
    };

    check_weight(false) && check_weight(true)
}

fn cjk_font_sort_key(path: &std::path::Path) -> (u8, String) {
    let lower = path.to_string_lossy().to_ascii_lowercase();
    let tier = if lower.contains("sans") && !lower.contains("mono") {
        0
    } else if lower.contains("gothic") || lower.contains("wqy") || lower.contains("droidsansfallback")
    {
        1
    } else if !lower.contains("serif") && !lower.contains("mono") {
        2
    } else if lower.contains("serif") {
        3
    } else {
        4
    };
    (tier, lower)
}

fn collect_cjk_font_candidates_in_dir(
    dir: &std::path::Path,
    out: &mut Vec<std::path::PathBuf>,
    depth: usize,
) {
    const INDICATORS: &[&str] = &[
        "cjk",
        "droidsansfallback",
        "wqy",
        "japan",
        "ipa",
        "gothic",
        "han",
        "mplus",
        "vlgothic",
    ];
    if depth > 4 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_cjk_font_candidates_in_dir(&path, out, depth + 1);
            continue;
        }
        if !path.is_file() {
            continue;
        }
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        if !matches!(ext.to_ascii_lowercase().as_str(), "ttf" | "ttc" | "otf") {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        if INDICATORS.iter().any(|ind| lower.contains(ind)) {
            out.push(path);
        }
    }
}

fn find_cjk_latin_font(title: &str) -> Option<std::path::PathBuf> {
    const FAST_CANDIDATES: &[&str] = &[
        "/usr/share/fonts/google-noto-sans-cjk-vf-fonts/NotoSansCJK-VF.ttc",
        "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/google-noto-sans-cjk-fonts/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/google-droid-sans-fonts/DroidSansFallbackFull.ttf",
        "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
        "/usr/share/fonts/droid/DroidSansFallbackFull.ttf",
        "/usr/share/fonts/wqy-microhei-fonts/wqy-microhei.ttc",
        "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
        "/usr/share/fonts/wenquanyi/wqy-microhei/wqy-microhei.ttc",
        "/usr/share/fonts/google-noto-serif-cjk-vf-fonts/NotoSerifCJK-VF.ttc",
    ];

    // Tier 1: Fast-path well-known system CJK+Latin font paths.
    for &candidate in FAST_CANDIDATES {
        let p = std::path::Path::new(candidate);
        if p.is_file() && font_supports_title(p, title) {
            return Some(p.to_path_buf());
        }
    }

    // Tier 2: Dynamic fontconfig query for Japanese fonts.
    if let Ok(output) = std::process::Command::new("fc-list")
        .args([":lang=ja", "-f", "%{file}\n"])
        .output()
        && output.status.success()
    {
        let mut paths: Vec<std::path::PathBuf> = String::from_utf8_lossy(&output.stdout)
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(std::path::PathBuf::from)
                .filter(|p| p.is_file())
                .collect();
            paths.sort_by_key(|p| cjk_font_sort_key(p));
            paths.dedup();
            for p in paths {
                if font_supports_title(&p, title) {
                    return Some(p);
                }
            }
        }

    // Tier 3: Pure-Rust directory walk fallback.
    let mut roots = vec![
        std::path::PathBuf::from("/usr/share/fonts"),
        std::path::PathBuf::from("/usr/local/share/fonts"),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        roots.push(std::path::PathBuf::from(home).join(".local/share/fonts"));
    }
    let mut walked = Vec::new();
    for root in &roots {
        collect_cjk_font_candidates_in_dir(root, &mut walked, 0);
    }
    walked.sort_by_key(|p| cjk_font_sort_key(p));
    walked.dedup();
    walked.into_iter().find(|p| font_supports_title(p, title))
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
    out
}

fn write_csd_fontconfig(
    base: &std::path::Path,
    font_path: &std::path::Path,
) -> Option<std::path::PathBuf> {
    let font_dir = base.join("fonts");
    let cache_dir = base.join("cache");
    std::fs::create_dir_all(&font_dir).ok()?;
    std::fs::create_dir_all(&cache_dir).ok()?;

    let ext = font_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("ttf");
    let link_path = font_dir.join(format!("title.{ext}"));
    let _ = std::fs::remove_file(&link_path);
    #[cfg(unix)]
    if std::os::unix::fs::symlink(font_path, &link_path).is_err() {
        std::fs::copy(font_path, &link_path).ok()?;
    }
    #[cfg(not(unix))]
    {
        std::fs::copy(font_path, &link_path).ok()?;
    }

    let conf_path = base.join("fonts.conf");
    let conf = format!(
        "<?xml version=\"1.0\"?>\n<fontconfig><dir>{}</dir><cachedir>{}</cachedir></fontconfig>\n",
        xml_escape(&font_dir.to_string_lossy()),
        xml_escape(&cache_dir.to_string_lossy()),
    );
    std::fs::write(&conf_path, conf).ok()?;
    Some(conf_path)
}

/// Builds a temporary fontconfig file that resolves `sctk-adwaita`'s title
/// font to a CJK+Latin system font. The caller (normally the `th06` binary)
/// passes the returned path to a re-executed child via `Command::env`, which
/// keeps this crate free of `unsafe` environment mutation.
#[must_use]
pub fn prepare_wayland_csd_font_config(title: &str) -> Option<std::path::PathBuf> {
    if std::env::var_os("FONTCONFIG_FILE").is_some() {
        return None;
    }
    if title.is_ascii() {
        return None;
    }
    let font_path = find_cjk_latin_font(title)?;
    let base = std::env::temp_dir().join(format!("th06-csd-font-{}", std::process::id()));
    write_csd_fontconfig(&base, &font_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpu_vertex_serialization_reuses_buffer() {
        let mut out = vec![0xff; 8];
        let verts = [GpuVertex {
            clip_pos: [1.0, 2.0, 3.0, 4.0],
            uv: [0.5, 0.25],
            color: [0.1, 0.2, 0.3, 0.4],
            fog_color_op: [0.0, 0.0, 0.0, 1.0],
            fog_factor: 0.75,
            _pad: 0.0,
        }];
        write_vertices_as_bytes(&verts, &mut out);
        assert_eq!(out.len(), std::mem::size_of::<GpuVertex>());
        assert_eq!(out.len(), 64);
        assert_eq!(&out[0..4], &1.0f32.to_le_bytes());
        assert_eq!(&out[16..20], &0.5f32.to_le_bytes());
        assert_eq!(&out[56..60], &0.75f32.to_le_bytes());
    }

    #[test]
    fn prefers_non_blocking_present_modes() {
        use wgpu::PresentMode;
        assert_eq!(
            VulkanBackend::choose_present_mode(&[PresentMode::Fifo, PresentMode::Mailbox]),
            PresentMode::Mailbox
        );
        assert_eq!(
            VulkanBackend::choose_present_mode(&[PresentMode::Fifo, PresentMode::Immediate]),
            PresentMode::Immediate
        );
        assert_eq!(
            VulkanBackend::choose_present_mode(&[PresentMode::Fifo, PresentMode::FifoRelaxed]),
            PresentMode::FifoRelaxed
        );
        assert_eq!(
            VulkanBackend::choose_present_mode(&[PresentMode::Fifo]),
            PresentMode::Fifo
        );
        assert_eq!(
            VulkanBackend::choose_present_mode(&[]),
            PresentMode::AutoVsync
        );
    }

    #[test]
    fn jkli_skip_key_and_menu_bits() {
        assert_eq!(key_bit(KeyCode::KeyI), button::TH_BUTTON_SKIP);
        assert_eq!(key_bit(KeyCode::KeyU), 0);
        assert_eq!(primary_key_label(8), "I");
        assert_eq!(key_bit(KeyCode::Enter), button::TH_BUTTON_ENTER);
        assert_eq!(key_bit(KeyCode::Escape), button::TH_BUTTON_MENU);
        assert_eq!(parse_key_name("i"), button::TH_BUTTON_SKIP);
        assert_eq!(parse_key_name("u"), 0);
        assert_eq!(parse_key_name("enter"), button::TH_BUTTON_ENTER);
        assert_eq!(parse_key_name("esc"), button::TH_BUTTON_MENU);
    }

    #[test]
    fn escape_can_be_bound_and_swaps_existing_action() {
        let mut keys = DEFAULT_PRIMARY_KEYS;
        // Binding ESC (currently Menu) to Skip swaps Menu onto Skip's old key.
        rebind_primary_key(&mut keys, 8, KeyCode::Escape);
        assert_eq!(keys[8], KeyCode::Escape);
        assert_eq!(keys[3], KeyCode::KeyI);
        // Rebinding Menu back to ESC restores the original assignment.
        rebind_primary_key(&mut keys, 3, KeyCode::Escape);
        assert_eq!(keys[3], KeyCode::Escape);
        assert_eq!(keys[8], KeyCode::KeyI);
    }

    #[test]
    fn logical_canvas_fits_4_3_with_black_bars() {
        assert_eq!(fit_canvas(640, 480), (1.0, 0.0, 0.0, 640.0, 480.0));
        assert_eq!(fit_canvas(1024, 768), (1.6, 0.0, 0.0, 1024.0, 768.0));
        assert_eq!(fit_canvas(1920, 1080), (2.25, 240.0, 0.0, 1440.0, 1080.0));
        assert_eq!(fit_canvas(800, 800), (1.25, 0.0, 100.0, 800.0, 600.0));
        assert_eq!(canvas_blit_rect(1920, 1080), (240, 0, 1440, 1080));
        assert_eq!(canvas_blit_rect(800, 800), (0, 100, 800, 600));
        let (x, y, w, h) = canvas_blit_rect(641, 480);
        assert!(x + w <= 641 && y + h <= 480);
    }

    #[test]
    fn legacy_cheat_and_numpad_keys_are_mapped() {
        // Default WASD movement keeps Down while also producing TH_BUTTON_S.
        let s = key_bit(KeyCode::KeyS);
        assert!(s & button::TH_BUTTON_DOWN != 0);
        assert!(s & button::TH_BUTTON_S != 0);
        assert_eq!(key_bit(KeyCode::Home), button::TH_BUTTON_HOME);
        assert_eq!(key_bit(KeyCode::Numpad8), button::TH_BUTTON_UP);
        assert_eq!(key_bit(KeyCode::Numpad2), button::TH_BUTTON_DOWN);
        assert_eq!(key_bit(KeyCode::Numpad4), button::TH_BUTTON_LEFT);
        assert_eq!(key_bit(KeyCode::Numpad6), button::TH_BUTTON_RIGHT);
        assert_eq!(key_bit(KeyCode::Numpad7), button::TH_BUTTON_UP_LEFT);
        assert_eq!(key_bit(KeyCode::Numpad9), button::TH_BUTTON_UP_RIGHT);
        assert_eq!(key_bit(KeyCode::Numpad1), button::TH_BUTTON_DOWN_LEFT);
        assert_eq!(key_bit(KeyCode::Numpad3), button::TH_BUTTON_DOWN_RIGHT);
        assert_eq!(parse_key_name("home"), button::TH_BUTTON_HOME);
    }

    #[test]
    fn csd_font_supports_th06_window_title() {
        let title = crate::GAME_TITLE;
        let font_path = find_cjk_latin_font(title)
            .expect("expected a system CJK+Latin font supporting th06 GAME_TITLE");
        assert!(
            font_supports_title(&font_path, title),
            "selected font {} does not support full title",
            font_path.display()
        );
    }

    #[test]
    fn csd_font_noto_cjk_vf_renders_kanji_and_latin() {
        let title = crate::GAME_TITLE;
        let noto_vf =
            std::path::Path::new("/usr/share/fonts/google-noto-sans-cjk-vf-fonts/NotoSansCJK-VF.ttc");
        if noto_vf.is_file() {
            assert!(
                font_supports_title(noto_vf, title),
                "NotoSansCJK-VF.ttc should support all characters in GAME_TITLE"
            );
        }
        let adwaita = std::path::Path::new("/usr/share/fonts/adwaita-sans-fonts/AdwaitaSans-Regular.ttf");
        if adwaita.is_file() {
            assert!(
                !font_supports_title(adwaita, title),
                "AdwaitaSans-Regular.ttf should not report CJK support"
            );
        }
    }

    #[test]
    fn csd_fontconfig_override_resolves_cjk_font() {
        let title = crate::GAME_TITLE;
        let font_path = find_cjk_latin_font(title).expect("expected system CJK font");
        let base = std::env::temp_dir().join(format!("th06-csd-font-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let conf_path = write_csd_fontconfig(&base, &font_path).expect("write_csd_fontconfig");

        let output = std::process::Command::new("fc-match")
            .args(["-f", "%{file}", "Adwaita Sans:Bold"])
            .env("FONTCONFIG_FILE", &conf_path)
            .output()
            .expect("fc-match should run");
        assert!(output.status.success(), "fc-match failed");
        let resolved = String::from_utf8_lossy(&output.stdout);
        let expected_prefix = base.join("fonts");
        assert!(
            std::path::Path::new(resolved.trim()).starts_with(&expected_prefix),
            "expected resolved font '{}' to live under '{}'",
            resolved.trim(),
            expected_prefix.display()
        );

        let _ = std::fs::remove_dir_all(&base);
    }
}
