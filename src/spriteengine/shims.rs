//! DirectX/system bridge for [`super::anm_manager`].
//!
//! Keeps the D3D8 constants, handle wrappers and unit-test counters while
//! reading live configuration/camera state from `crate::system::supervisor`
//! and rasterizing text into ANM RGBA buffers.

use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::OnceLock;

use ab_glyph::{Font, FontRef, GlyphId, PxScale, ScaleFont};

use crate::compat::{BOOL, D3DCOLOR, D3DXMATRIX, FALSE, HRESULT, S_OK};
use crate::core::Float2;

// ---------------------------------------------------------------------------
// D3D8 constants used by SpriteEngine.cpp.
// ---------------------------------------------------------------------------

pub const D3DFMT_UNKNOWN: u32 = 0;
pub const D3DFMT_A8R8G8B8: u32 = 21;
pub const D3DFMT_A1R5G5B5: u32 = 25;
pub const D3DFMT_R5G6B5: u32 = 23;
pub const D3DFMT_R8G8B8: u32 = 20;
pub const D3DFMT_A4R4G4B4: u32 = 26;

pub const D3DPOOL_MANAGED: u32 = 1;
pub const D3DPOOL_SYSTEMMEM: u32 = 2;

pub const D3DFVF_XYZ: u32 = 0x002;
pub const D3DFVF_XYZRHW: u32 = 0x004;
pub const D3DFVF_DIFFUSE: u32 = 0x040;
pub const D3DFVF_TEX1: u32 = 0x100;

pub const D3DPT_TRIANGLESTRIP: u32 = 5;

pub const D3DRS_ZWRITEENABLE: u32 = 14;
pub const D3DRS_DESTBLEND: u32 = 20;
pub const D3DRS_TEXTUREFACTOR: u32 = 60;
pub const D3DBLEND_ONE: u32 = 2;
pub const D3DBLEND_INVSRCALPHA: u32 = 6;
pub const D3DTSS_COLOROP: u32 = 1;
pub const D3DTOP_ADD: u32 = 7;
pub const D3DTOP_MODULATE: u32 = 4;
pub const D3DTS_WORLD: u32 = 256;
pub const D3DTS_TEXTURE0: u32 = 16;

// ---------------------------------------------------------------------------
// Opaque D3D resource handles backed by CPU RGBA8 pixel buffers.
// ---------------------------------------------------------------------------

#[repr(C)]
#[derive(Clone, Debug, Default)]
pub struct D3dTexture8Shim {
    pub format: u32,
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
    pub generation: u64,
}

#[repr(C)]
#[derive(Clone, Debug, Default)]
pub struct D3dSurface8Shim {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
    pub generation: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct D3dVertexBuffer8Shim {
    pub stride: u32,
}

/// `D3DXIMAGE_INFO`; seven `UINT`s / enums, 0x1c bytes on 32-bit builds.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct D3dxImageInfo {
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    pub mip_levels: u32,
    pub format: u32,
    pub resource_type: u32,
    pub image_file_format: u32,
}

// ---------------------------------------------------------------------------
// Device & supervisor bridge.
// ---------------------------------------------------------------------------

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct D3dDeviceShim {
    pub last_render_state: [(u32, u32); 4],
    pub render_state_count: u32,
    pub last_vertex_shader: u32,
    pub last_texture_stage_state: [(u32, u32, u32); 4],
    pub texture_stage_count: u32,
    pub draw_calls: u32,
    pub draw_primitive_up_calls: u32,
    pub create_vertex_buffer_calls: u32,
    pub create_texture_calls: u32,
    pub create_surface_calls: u32,
}

impl D3dDeviceShim {
    pub fn create_vertex_buffer(
        &mut self,
        _size: u32,
        _stride: u32,
        _fvf: u32,
        _pool: u32,
    ) -> Option<Box<D3dVertexBuffer8Shim>> {
        self.create_vertex_buffer_calls += 1;
        Some(Box::new(D3dVertexBuffer8Shim::default()))
    }

    pub fn lock_vertex_buffer(&mut self, _buffer: Option<&D3dVertexBuffer8Shim>) -> *mut c_void {
        std::ptr::null_mut()
    }

    pub fn unlock_vertex_buffer(&mut self, _buffer: Option<&D3dVertexBuffer8Shim>) {}

    pub fn set_stream_source(
        &mut self,
        _stream: u32,
        _buffer: Option<&D3dVertexBuffer8Shim>,
        _stride: u32,
    ) {
    }

    pub fn set_render_state(&mut self, state: u32, value: u32) {
        let idx = (self.render_state_count as usize) % self.last_render_state.len();
        self.last_render_state[idx] = (state, value);
        self.render_state_count += 1;
    }

    pub fn set_texture_stage_state(&mut self, stage: u32, state: u32, value: u32) {
        let idx = (self.texture_stage_count as usize) % self.last_texture_stage_state.len();
        self.last_texture_stage_state[idx] = (stage, state, value);
        self.texture_stage_count += 1;
    }

    pub fn set_vertex_shader(&mut self, fvf: u32) {
        self.last_vertex_shader = fvf;
    }

    pub fn set_texture(&mut self, _stage: u32, _texture: *mut D3dTexture8Shim) {}

    pub fn set_transform(&mut self, _transform_type: u32, _matrix: &D3DXMATRIX) {}

    pub fn draw_primitive(&mut self, _primitive_type: u32, _start: u32, _count: u32) {
        self.draw_calls += 1;
    }

    pub fn draw_primitive_up(
        &mut self,
        _primitive_type: u32,
        _count: u32,
        _vertices: *const c_void,
        _stride: u32,
    ) {
        self.draw_primitive_up_calls += 1;
    }

    pub fn create_image_surface(
        &mut self,
        width: u32,
        height: u32,
    ) -> Option<Box<D3dSurface8Shim>> {
        self.create_surface_calls += 1;
        Some(Box::new(D3dSurface8Shim {
            width,
            height,
            ..D3dSurface8Shim::default()
        }))
    }

    pub fn create_render_target(
        &mut self,
        width: u32,
        height: u32,
    ) -> Option<Box<D3dSurface8Shim>> {
        self.create_surface_calls += 1;
        Some(Box::new(D3dSurface8Shim {
            width,
            height,
            ..D3dSurface8Shim::default()
        }))
    }

    pub fn get_back_buffer(&mut self) -> Option<Box<D3dSurface8Shim>> {
        Some(Box::new(D3dSurface8Shim::default()))
    }

    pub fn copy_rects(
        &mut self,
        _src: Option<&D3dSurface8Shim>,
        _src_rect: &crate::compat::RECT,
        _dst: Option<&D3dSurface8Shim>,
        _dst_point: &crate::compat::POINT,
    ) -> HRESULT {
        S_OK
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct D3dPresentParametersShim {
    pub back_buffer_format: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct SupervisorShim {
    pub d3d_device: D3dDeviceShim,
    pub present_parameters: D3dPresentParametersShim,
    pub game_speed: f32,
    pub vertex_buffer_disabled: BOOL,
    pub sixteen_bit_color_mode: BOOL,
    pub hardware_blending_disabled: BOOL,
    pub color_compositing_disabled: BOOL,
    pub depth_test_disabled: BOOL,
}

impl Default for SupervisorShim {
    fn default() -> Self {
        Self {
            d3d_device: D3dDeviceShim::default(),
            present_parameters: D3dPresentParametersShim::default(),
            game_speed: 1.0,
            vertex_buffer_disabled: FALSE,
            sixteen_bit_color_mode: FALSE,
            hardware_blending_disabled: FALSE,
            color_compositing_disabled: FALSE,
            depth_test_disabled: FALSE,
        }
    }
}

impl SupervisorShim {
    #[must_use]
    pub fn is_vertex_buffer_disabled(&self) -> BOOL {
        self.vertex_buffer_disabled
            | crate::system::supervisor::with_supervisor(|s| s.is_vertex_buffer_disabled())
    }
    #[must_use]
    pub fn is_16bit_color_mode(&self) -> BOOL {
        self.sixteen_bit_color_mode
            | crate::system::supervisor::with_supervisor(|s| s.is_16bit_color_mode())
    }
    #[must_use]
    pub fn is_hardware_blending_disabled(&self) -> BOOL {
        self.hardware_blending_disabled
            | crate::system::supervisor::with_supervisor(|s| s.is_hardware_blending_disabled())
    }
    #[must_use]
    pub fn is_color_compositing_disabled(&self) -> BOOL {
        self.color_compositing_disabled
            | crate::system::supervisor::with_supervisor(|s| s.is_color_compositing_disabled())
    }
    #[must_use]
    pub fn is_depth_test_disabled(&self) -> BOOL {
        self.depth_test_disabled
            | crate::system::supervisor::with_supervisor(|s| s.is_depth_test_disabled())
    }
}

thread_local! {
    pub static SUPERVISOR: RefCell<SupervisorShim> = RefCell::new(SupervisorShim::default());
}

pub fn supervisor<R>(f: impl FnOnce(&mut SupervisorShim) -> R) -> R {
    let real_gs = crate::system::supervisor::with_supervisor(|s| s.game_speed);
    SUPERVISOR.with(|cell| {
        let mut shim = cell.borrow_mut();
        shim.game_speed = real_gs;
        f(&mut shim)
    })
}

/// Returns the live `(view_matrix, projection_matrix, fog_disabled)` from `g_Supervisor`.
#[must_use]
pub fn view_projection_and_fog() -> (D3DXMATRIX, D3DXMATRIX, bool) {
    crate::system::supervisor::with_supervisor(|s| {
        (
            s.view_matrix,
            s.projection_matrix,
            s.is_fog_disabled() != FALSE,
        )
    })
}

pub type Sprite = crate::game::shims::Sprite;

// ---------------------------------------------------------------------------
// Error codes and text rendering.
// ---------------------------------------------------------------------------

pub const TH_ERR_ANMMANAGER_SPRITE_CORRUPTED: &str =
    "スプライトアニメ %s が読み込めません。データが失われてるか壊れています\n";
pub const TH_ERR_ANMMANAGER_TEXTURE_CORRUPTED: &str =
    "テクスチャ %s が読み込めません。データが失われてるか壊れています\n";
pub const TH_ERR_CANNOT_BE_LOADED: &str = "%sが読み込めないです。\n";
pub const TH_ERR_ANMMANAGER_UNK_TEX_FORMAT: &str =
    "error : イメージがαを持っていません\n";

/// `g_GameErrorContext.Fatal(...)`, routed through the ported error logger.
pub fn fatal(message: &str) {
    crate::core::GAME_ERROR_CONTEXT.with(|ctx| ctx.borrow_mut().fatal(message));
}

/// Formatted `g_GameErrorContext.Fatal(fmt, ...)`.
pub fn fatal_fmt(fmt: &str, args: &[&dyn std::fmt::Display]) {
    crate::core::GAME_ERROR_CONTEXT.with(|ctx| ctx.borrow_mut().fatal_fmt_str(fmt, args));
}

pub(crate) fn load_system_fonts() -> &'static [Vec<u8>] {
    static FONTS: OnceLock<Vec<Vec<u8>>> = OnceLock::new();
    FONTS
        .get_or_init(|| {
            const LATIN_CANDIDATES: &[&str] = &[
                "/usr/share/fonts/google-droid-sans-fonts/DroidSans.ttf",
                "/usr/share/fonts/adwaita-sans-fonts/AdwaitaSans-Regular.ttf",
                "/usr/share/fonts/abattis-cantarell-fonts/Cantarell-Regular.otf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
                "/usr/share/fonts/TTF/DejaVuSans.ttf",
                "/usr/share/fonts/adwaita-mono-fonts/AdwaitaMono-Regular.ttf",
            ];
            const CJK_CANDIDATES: &[&str] = &[
                "/usr/share/fonts/google-droid-sans-fonts/DroidSansFallbackFull.ttf",
                "/usr/share/fonts/google-droid-sans-fonts/DroidSansJapanese.ttf",
                "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
                "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
                "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
            ];
            const SYMBOL_CANDIDATES: &[&str] = &[
                "/usr/share/fonts/gdouros-symbola/Symbola.ttf",
                "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
                "/usr/share/fonts/TTF/DejaVuSans.ttf",
                "/usr/share/fonts/google-noto/NotoSansSymbols-Regular.ttf",
                "/usr/share/fonts/truetype/noto/NotoSansSymbols-Regular.ttf",
            ];
            let mut loaded = Vec::with_capacity(3);
            for candidates in [LATIN_CANDIDATES, CJK_CANDIDATES, SYMBOL_CANDIDATES] {
                for path in candidates {
                    if let Ok(bytes) = std::fs::read(path) {
                        loaded.push(bytes);
                        break;
                    }
                }
            }
            loaded
        })
        .as_slice()
}

/// Tiny 5x7 ASCII bitmap glyphs (columns LSB=top) as a fallback when no TTF is
/// available on the host.
pub(crate) fn fallback_glyph_5x7(ch: char) -> [u8; 5] {
    match ch {
        ' ' => [0x00, 0x00, 0x00, 0x00, 0x00],
        '!' => [0x00, 0x00, 0x5f, 0x00, 0x00],
        '"' => [0x00, 0x07, 0x00, 0x07, 0x00],
        '#' => [0x14, 0x7f, 0x14, 0x7f, 0x14],
        '$' => [0x24, 0x2a, 0x7f, 0x2a, 0x12],
        '%' => [0x23, 0x13, 0x08, 0x64, 0x62],
        '&' => [0x36, 0x49, 0x55, 0x22, 0x50],
        '\'' => [0x00, 0x05, 0x03, 0x00, 0x00],
        '(' => [0x00, 0x1c, 0x22, 0x41, 0x00],
        ')' => [0x00, 0x41, 0x22, 0x1c, 0x00],
        '*' => [0x14, 0x08, 0x3e, 0x08, 0x14],
        '+' => [0x08, 0x08, 0x3e, 0x08, 0x08],
        ',' => [0x00, 0x50, 0x30, 0x00, 0x00],
        '-' => [0x08, 0x08, 0x08, 0x08, 0x08],
        '.' => [0x00, 0x60, 0x60, 0x00, 0x00],
        '/' => [0x20, 0x10, 0x08, 0x04, 0x02],
        '0' => [0x3e, 0x51, 0x49, 0x45, 0x3e],
        '1' => [0x00, 0x42, 0x7f, 0x40, 0x00],
        '2' => [0x42, 0x61, 0x51, 0x49, 0x46],
        '3' => [0x21, 0x41, 0x45, 0x4b, 0x31],
        '4' => [0x18, 0x14, 0x12, 0x7f, 0x10],
        '5' => [0x27, 0x45, 0x45, 0x45, 0x39],
        '6' => [0x3c, 0x4a, 0x49, 0x49, 0x30],
        '7' => [0x01, 0x71, 0x09, 0x05, 0x03],
        '8' => [0x36, 0x49, 0x49, 0x49, 0x36],
        '9' => [0x06, 0x49, 0x49, 0x29, 0x1e],
        ':' => [0x00, 0x36, 0x36, 0x00, 0x00],
        ';' => [0x00, 0x56, 0x36, 0x00, 0x00],
        '<' => [0x08, 0x14, 0x22, 0x41, 0x00],
        '=' => [0x14, 0x14, 0x14, 0x14, 0x14],
        '>' => [0x00, 0x41, 0x22, 0x14, 0x08],
        '?' => [0x02, 0x01, 0x51, 0x09, 0x06],
        '@' => [0x32, 0x49, 0x79, 0x41, 0x3e],
        'A' => [0x7e, 0x11, 0x11, 0x11, 0x7e],
        'B' => [0x7f, 0x49, 0x49, 0x49, 0x36],
        'C' => [0x3e, 0x41, 0x41, 0x41, 0x22],
        'D' => [0x7f, 0x41, 0x41, 0x22, 0x1c],
        'E' => [0x7f, 0x49, 0x49, 0x49, 0x41],
        'F' => [0x7f, 0x09, 0x09, 0x09, 0x01],
        'G' => [0x3e, 0x41, 0x49, 0x49, 0x7a],
        'H' => [0x7f, 0x08, 0x08, 0x08, 0x7f],
        'I' => [0x00, 0x41, 0x7f, 0x41, 0x00],
        'J' => [0x20, 0x40, 0x41, 0x3f, 0x01],
        'K' => [0x7f, 0x08, 0x14, 0x22, 0x41],
        'L' => [0x7f, 0x40, 0x40, 0x40, 0x40],
        'M' => [0x7f, 0x02, 0x0c, 0x02, 0x7f],
        'N' => [0x7f, 0x04, 0x08, 0x10, 0x7f],
        'O' => [0x3e, 0x41, 0x41, 0x41, 0x3e],
        'P' => [0x7f, 0x09, 0x09, 0x09, 0x06],
        'Q' => [0x3e, 0x41, 0x51, 0x21, 0x5e],
        'R' => [0x7f, 0x09, 0x19, 0x29, 0x46],
        'S' => [0x46, 0x49, 0x49, 0x49, 0x31],
        'T' => [0x01, 0x01, 0x7f, 0x01, 0x01],
        'U' => [0x3f, 0x40, 0x40, 0x40, 0x3f],
        'V' => [0x1f, 0x20, 0x40, 0x20, 0x1f],
        'W' => [0x3f, 0x40, 0x38, 0x40, 0x3f],
        'X' => [0x63, 0x14, 0x08, 0x14, 0x63],
        'Y' => [0x07, 0x08, 0x70, 0x08, 0x07],
        'Z' => [0x61, 0x51, 0x49, 0x45, 0x43],
        '[' => [0x00, 0x7f, 0x41, 0x41, 0x00],
        ']' => [0x00, 0x41, 0x41, 0x7f, 0x00],
        '_' => [0x40, 0x40, 0x40, 0x40, 0x40],
        '♪' => [0x30, 0x70, 0x3f, 0x02, 0x04],
        'a'..='z' => fallback_glyph_5x7((ch as u8 - b'a' + b'A') as char),
        _ => [0x7f, 0x41, 0x41, 0x41, 0x7f],
    }
}

fn blend_pixel(buf: &mut [u8], tex_w: usize, tex_h: usize, x: i32, y: i32, rgb: [u8; 3], cov: u8) {
    if cov == 0 || x < 0 || y < 0 || x >= tex_w as i32 || y >= tex_h as i32 {
        return;
    }
    let idx = (y as usize * tex_w + x as usize) * 4;
    if idx + 3 >= buf.len() {
        return;
    }
    let src_a = f32::from(cov) / 255.0;
    let dst_a = f32::from(buf[idx + 3]) / 255.0;
    let out_a = src_a + dst_a * (1.0 - src_a);
    if out_a <= 0.0 {
        return;
    }
    for c in 0..3 {
        let s = f32::from(rgb[c]) * src_a;
        let d = f32::from(buf[idx + c]) * dst_a * (1.0 - src_a);
        buf[idx + c] = ((s + d) / out_a).round().clamp(0.0, 255.0) as u8;
    }
    buf[idx + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
}

fn colorref_rgb(color: D3DCOLOR) -> [u8; 3] {
    [
        (color & 0xff) as u8,
        ((color >> 8) & 0xff) as u8,
        ((color >> 16) & 0xff) as u8,
    ]
}

#[allow(clippy::too_many_arguments)]
fn draw_string_with_ab_glyph(
    fonts: &[FontRef<'_>],
    buf: &mut [u8],
    tex_w: usize,
    tex_h: usize,
    x_start: f32,
    y_start: f32,
    px_height: f32,
    rgb: [u8; 3],
    text: &str,
) {
    let scale = PxScale::from(px_height);
    let mut caret_x = x_start;
    let base_ascent = fonts[0].as_scaled(scale).ascent();
    let baseline = y_start + base_ascent;
    let mut prev_glyph: Option<(usize, GlyphId)> = None;
    for ch in text.chars() {
        let (font_idx, gid) = fonts
            .iter()
            .enumerate()
            .find_map(|(idx, f)| {
                let g = f.glyph_id(ch);
                (g != GlyphId(0)).then_some((idx, g))
            })
            .unwrap_or_else(|| (0, fonts[0].glyph_id(ch)));
        let font = &fonts[font_idx];
        let scaled = font.as_scaled(scale);
        if let Some((prev_idx, prev)) = prev_glyph
            && prev_idx == font_idx {
                caret_x += scaled.kern(prev, gid);
            }
        let glyph = gid.with_scale_and_position(scale, ab_glyph::point(caret_x, baseline));
        if let Some(outlined) = font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            outlined.draw(|gx, gy, cov| {
                let alpha = (cov * 255.0).round().clamp(0.0, 255.0) as u8;
                blend_pixel(
                    buf,
                    tex_w,
                    tex_h,
                    bounds.min.x as i32 + gx as i32,
                    bounds.min.y as i32 + gy as i32,
                    rgb,
                    alpha,
                );
            });
        }
        caret_x += scaled.h_advance(gid);
        prev_glyph = Some((font_idx, gid));
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_string_fallback(
    buf: &mut [u8],
    tex_w: usize,
    tex_h: usize,
    x_start: i32,
    y_start: i32,
    font_h: i32,
    rgb: [u8; 3],
    text: &str,
) {
    let scale = (font_h / 8).max(1);
    let mut pen_x = x_start;
    for ch in text.chars() {
        let cols = fallback_glyph_5x7(ch);
        for (cx, col) in cols.iter().enumerate() {
            for cy in 0..7 {
                if (col >> cy) & 1 != 0 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            blend_pixel(
                                buf,
                                tex_w,
                                tex_h,
                                pen_x + cx as i32 * scale + sx,
                                y_start + cy * scale + sy,
                                rgb,
                                255,
                            );
                        }
                    }
                }
            }
        }
        pen_x += 6 * scale;
    }
}

/// `TextHelper_RenderTextToTexture`: clears the target band and rasterizes
/// shadowed text into the RGBA8 buffer of `texture`.
#[allow(clippy::too_many_arguments)]
pub fn text_helper_render_text_to_texture(
    x_pos: i32,
    y_pos: i32,
    sprite_width: i32,
    _sprite_height: i32,
    // C++ `TextHelper_RenderTextToTexture` names its 5th parameter
    // `fontHeight` and its 6th `fontWidth` (unused); `SpriteEngine` passes
    // `fontWidth` as the 5th argument, so that is the rendered size.
    font_height: i32,
    _font_width: i32,
    text_color: D3DCOLOR,
    shadow_color: D3DCOLOR,
    text: &str,
    texture: Option<&mut D3dTexture8Shim>,
) {
    let Some(tex) = texture else {
        return;
    };
    let tex_w = tex.width as usize;
    let tex_h = tex.height as usize;
    if tex_w == 0 || tex_h == 0 {
        return;
    }
    let expected = tex_w * tex_h * 4;
    if tex.data.len() < expected {
        tex.data.resize(expected, 0);
    }

    // C++ blits into `destRect = {0, yPos, spriteWidth, yPos + 16}`, so only
    // that target band is overwritten; the rest of the atlas stays intact.
    let clear_w = (sprite_width.max(0) as usize).min(tex_w);
    let y0 = y_pos.max(0).min(tex_h as i32) as usize;
    let y1 = y_pos
        .saturating_add(16)
        .clamp(0, tex_h as i32) as usize;
    if y1 > y0 && clear_w != 0 {
        for row in y0..y1 {
            let start = row * tex_w * 4;
            tex.data[start..start + clear_w * 4].fill(0);
        }
    }

    let clean_text = text.trim_end_matches('\0');
    if !clean_text.trim().is_empty() {
        let px_h = (font_height.max(10) as f32).min(24.0);
        let draw_shadow = shadow_color != crate::core::COLOR_WHITE;
        let shadow_rgb = colorref_rgb(shadow_color);
        let text_rgb = colorref_rgb(text_color);

        let fonts: Vec<FontRef<'_>> = load_system_fonts()
            .iter()
            .filter_map(|b| FontRef::try_from_slice(b).ok())
            .collect();
        if !fonts.is_empty() {
            if draw_shadow {
                draw_string_with_ab_glyph(
                    &fonts,
                    &mut tex.data,
                    tex_w,
                    tex_h,
                    x_pos as f32 + 1.5,
                    y_pos as f32 + 1.0,
                    px_h,
                    shadow_rgb,
                    clean_text,
                );
            }
            draw_string_with_ab_glyph(
                &fonts,
                &mut tex.data,
                tex_w,
                tex_h,
                x_pos as f32,
                y_pos as f32,
                px_h,
                text_rgb,
                clean_text,
            );
        } else {
            if draw_shadow {
                draw_string_fallback(
                    &mut tex.data,
                    tex_w,
                    tex_h,
                    x_pos + 1,
                    y_pos + 1,
                    font_height,
                    shadow_rgb,
                    clean_text,
                );
            }
            draw_string_fallback(
                &mut tex.data,
                tex_w,
                tex_h,
                x_pos,
                y_pos,
                font_height,
                text_rgb,
                clean_text,
            );
        }
    }

    tex.generation = tex.generation.wrapping_add(1);
}

#[allow(dead_code)]
#[must_use]
pub const fn unused_float2() -> Float2 {
    Float2 { x: 0.0, y: 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn d3d_constants_match_d3d8() {
        assert_eq!(D3DFVF_XYZRHW | D3DFVF_DIFFUSE | D3DFVF_TEX1, 0x144);
        assert_eq!(D3DPT_TRIANGLESTRIP, 5);
        assert_eq!(D3DBLEND_ONE, 2);
        assert_eq!(D3DBLEND_INVSRCALPHA, 6);
        assert_eq!(D3DTOP_MODULATE, 4);
        assert_eq!(D3DTOP_ADD, 7);
        assert_eq!(D3DRS_TEXTUREFACTOR, 60);
        assert_eq!(D3DTS_WORLD, 256);
    }

    #[test]
    fn text_render_only_clears_the_destination_band() {
        let mut tex = D3dTexture8Shim {
            width: 8,
            height: 32,
            data: vec![0xaa; 8 * 32 * 4],
            ..D3dTexture8Shim::default()
        };
        text_helper_render_text_to_texture(
            2,
            5,
            4,
            32,
            8,
            8,
            crate::core::COLOR_WHITE,
            crate::core::COLOR_WHITE,
            "",
            Some(&mut tex),
        );
        for row in 0..32usize {
            for col in 0..8usize {
                let idx = (row * 8 + col) * 4;
                let cleared = (5..21).contains(&row) && col < 4;
                let want = if cleared { 0 } else { 0xaa };
                assert_eq!(tex.data[idx], want, "row {row} col {col}");
            }
        }
    }

    #[test]
    fn image_info_field_order() {
        assert!(
            std::mem::offset_of!(D3dxImageInfo, width)
                < std::mem::offset_of!(D3dxImageInfo, height)
        );
        assert!(
            std::mem::offset_of!(D3dxImageInfo, mip_levels)
                < std::mem::offset_of!(D3dxImageInfo, format)
        );
        assert!(
            std::mem::offset_of!(D3dxImageInfo, format)
                < std::mem::offset_of!(D3dxImageInfo, resource_type)
        );
        assert!(
            std::mem::offset_of!(D3dxImageInfo, resource_type)
                < std::mem::offset_of!(D3dxImageInfo, image_file_format)
        );
    }

    #[cfg(target_pointer_width = "32")]
    #[test]
    fn original_size() {
        assert_eq!(std::mem::size_of::<D3dxImageInfo>(), 0x1c);
    }
}
