//! Placeholders for the Windows/DirectX and game singletons that
//! `AnmManager` talks to but which have not been ported yet.
//!
//! Nothing in here draws or decodes an image: the calls only preserve the
//! original call sequence and, where useful, record the last value so the
//! translated control flow can be tested. Every inert item is marked
//! `TODO(port)` so it is obvious what a real renderer must replace.

use std::cell::RefCell;
use std::ffi::c_void;

use crate::compat::{BOOL, D3DCOLOR, D3DXMATRIX, FALSE, HRESULT, S_OK};
use crate::core::Float2;

// ---------------------------------------------------------------------------
// D3D8 constants used by AnmManager.cpp (TODO(port): take from a real d3d8.h).
// ---------------------------------------------------------------------------

pub const D3DFMT_UNKNOWN: u32 = 0;
pub const D3DFMT_A8R8G8B8: u32 = 22;
pub const D3DFMT_A1R5G5B5: u32 = 2;
pub const D3DFMT_R5G6B5: u32 = 23;
pub const D3DFMT_R8G8B8: u32 = 20;
pub const D3DFMT_A4R4G4B4: u32 = 3;

pub const D3DPOOL_MANAGED: u32 = 1;
pub const D3DPOOL_SYSTEMMEM: u32 = 2;

pub const D3DFVF_XYZ: u32 = 0x002;
pub const D3DFVF_XYZRHW: u32 = 0x004;
pub const D3DFVF_DIFFUSE: u32 = 0x040;
pub const D3DFVF_TEX1: u32 = 0x100;

pub const D3DPT_TRIANGLESTRIP: u32 = 5;

pub const D3DRS_ZWRITEENABLE: u32 = 14;
pub const D3DRS_DESTBLEND: u32 = 19;
pub const D3DRS_TEXTUREFACTOR: u32 = 57;
pub const D3DBLEND_ONE: u32 = 1;
pub const D3DBLEND_INVSRCALPHA: u32 = 6;
pub const D3DTSS_COLOROP: u32 = 1;
pub const D3DTOP_ADD: u32 = 2;
pub const D3DTOP_MODULATE: u32 = 4;
pub const D3DTS_WORLD: u32 = 0;
pub const D3DTS_TEXTURE0: u32 = 16;

// ---------------------------------------------------------------------------
// Opaque D3D resource handles. These are real Rust objects so that null checks
// in the ported manager keep working, but they contain no GPU data.
// ---------------------------------------------------------------------------

/// TODO(port): replace with `IDirect3DTexture8`.
#[repr(C)]
#[derive(Clone, Debug, Default)]
pub struct D3dTexture8Shim {
    pub format: u32,
    pub width: u32,
    pub height: u32,
    /// TODO(port): decoded image pixels; only the size is mirrored for now.
    pub data: Vec<u8>,
}

/// TODO(port): replace with `IDirect3DSurface8`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct D3dSurface8Shim {
    pub width: u32,
    pub height: u32,
}

/// TODO(port): replace with `IDirect3DVertexBuffer8`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct D3dVertexBuffer8Shim {
    pub stride: u32,
}

/// Allocates one of the opaque handles above. Returns null on allocation
/// failure, like the D3D creation functions the C++ code checks.
fn alloc_shim<T: Default>() -> *mut T {
    Box::into_raw(Box::new(T::default()))
}

/// Releases a handle previously returned by [`alloc_shim`].
///
/// # Safety
/// `ptr` must be null or a pointer returned by `alloc_shim::<T>()` that has not
/// been released yet.
pub unsafe fn release_shim<T>(ptr: &mut *mut T) {
    if !ptr.is_null() {
        // SAFETY: caller guarantees the pointer came from `alloc_shim::<T>`.
        drop(Box::from_raw(*ptr));
        *ptr = std::ptr::null_mut();
    }
}

/// `D3DXIMAGE_INFO` (TODO(port): from d3dx8.h); seven `UINT`s / enums, 0x1c
/// bytes on the original 32-bit build.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct D3dxImageInfo {
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    pub mip_levels: u32,
    pub format: u32,
    /// `D3DRESOURCETYPE`
    pub resource_type: u32,
    /// `D3DXIMAGE_FILEFORMAT`
    pub image_file_format: u32,
}

// ---------------------------------------------------------------------------
// Device shim. Every method is a documented no-op; a few values are recorded
// so tests can assert that the manager changed D3D state in the right order.
// ---------------------------------------------------------------------------

/// A stand-in for `IDirect3DDevice8` (TODO(port): real D3D8 calls).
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
    /// TODO(port): `IDirect3DDevice8::CreateVertexBuffer`.
    pub fn create_vertex_buffer(
        &mut self,
        _size: u32,
        _stride: u32,
        _fvf: u32,
        _pool: u32,
    ) -> *mut D3dVertexBuffer8Shim {
        self.create_vertex_buffer_calls += 1;
        alloc_shim::<D3dVertexBuffer8Shim>()
    }

    /// TODO(port): `IDirect3DVertexBuffer8::Lock`.
    pub fn lock_vertex_buffer(&mut self, _buffer: *mut D3dVertexBuffer8Shim) -> *mut c_void {
        std::ptr::null_mut()
    }

    /// TODO(port): `IDirect3DVertexBuffer8::Unlock`.
    pub fn unlock_vertex_buffer(&mut self, _buffer: *mut D3dVertexBuffer8Shim) {}

    /// TODO(port): `IDirect3DDevice8::SetStreamSource`.
    pub fn set_stream_source(
        &mut self,
        _stream: u32,
        _buffer: *mut D3dVertexBuffer8Shim,
        _stride: u32,
    ) {
    }

    /// TODO(port): `IDirect3DDevice8::SetRenderState`.
    pub fn set_render_state(&mut self, state: u32, value: u32) {
        let idx = (self.render_state_count as usize) % self.last_render_state.len();
        self.last_render_state[idx] = (state, value);
        self.render_state_count += 1;
    }

    /// TODO(port): `IDirect3DDevice8::SetTextureStageState`.
    pub fn set_texture_stage_state(&mut self, stage: u32, state: u32, value: u32) {
        let idx = (self.texture_stage_count as usize) % self.last_texture_stage_state.len();
        self.last_texture_stage_state[idx] = (stage, state, value);
        self.texture_stage_count += 1;
    }

    /// TODO(port): `IDirect3DDevice8::SetVertexShader`.
    pub fn set_vertex_shader(&mut self, fvf: u32) {
        self.last_vertex_shader = fvf;
    }

    /// TODO(port): `IDirect3DDevice8::SetTexture`.
    pub fn set_texture(&mut self, _stage: u32, _texture: *mut D3dTexture8Shim) {}

    /// TODO(port): `IDirect3DDevice8::SetTransform`.
    pub fn set_transform(&mut self, _transform_type: u32, _matrix: &D3DXMATRIX) {}

    /// TODO(port): `IDirect3DDevice8::DrawPrimitive`.
    pub fn draw_primitive(&mut self, _primitive_type: u32, _start: u32, _count: u32) {
        self.draw_calls += 1;
    }

    /// TODO(port): `IDirect3DDevice8::DrawPrimitiveUP`.
    pub fn draw_primitive_up(
        &mut self,
        _primitive_type: u32,
        _count: u32,
        _vertices: *const c_void,
        _stride: u32,
    ) {
        self.draw_primitive_up_calls += 1;
    }

    /// TODO(port): `IDirect3DDevice8::CreateImageSurface`.
    pub fn create_image_surface(&mut self, width: u32, height: u32) -> *mut D3dSurface8Shim {
        self.create_surface_calls += 1;
        let surface = alloc_shim::<D3dSurface8Shim>();
        if !surface.is_null() {
            // SAFETY: `alloc_shim` returned a live, unaliased surface shim.
            unsafe {
                (*surface).width = width;
                (*surface).height = height;
            }
        }
        surface
    }

    /// TODO(port): `IDirect3DDevice8::CreateRenderTarget`.
    pub fn create_render_target(&mut self, width: u32, height: u32) -> *mut D3dSurface8Shim {
        self.create_surface_calls += 1;
        let surface = alloc_shim::<D3dSurface8Shim>();
        if !surface.is_null() {
            // SAFETY: `alloc_shim` returned a live, unaliased surface shim.
            unsafe {
                (*surface).width = width;
                (*surface).height = height;
            }
        }
        surface
    }

    /// TODO(port): `IDirect3DDevice8::GetBackBuffer`.
    pub fn get_back_buffer(&mut self) -> *mut D3dSurface8Shim {
        alloc_shim::<D3dSurface8Shim>()
    }

    /// TODO(port): `IDirect3DDevice8::CopyRects`.
    pub fn copy_rects(
        &mut self,
        _src: *mut D3dSurface8Shim,
        _src_rect: &crate::compat::RECT,
        _dst: *mut D3dSurface8Shim,
        _dst_point: &crate::compat::POINT,
    ) -> HRESULT {
        S_OK
    }

    // TODO(port): `IDirect3DDevice8::Clear` / `Present` / `Reset` are not
    // needed by the ANM manager, so they are intentionally omitted here.
}

/// TODO(port): replace with `D3DPRESENT_PARAMETERS`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct D3dPresentParametersShim {
    /// TODO(port): real fields; only the format is read by `AnmManager`.
    pub back_buffer_format: u32,
}

/// TODO(port): replace with the real `Supervisor` from `Supervisor.hpp`.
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
    /// TODO(port): real `Supervisor::IsVertexBufferDisabled`.
    #[must_use]
    pub fn is_vertex_buffer_disabled(&self) -> BOOL {
        self.vertex_buffer_disabled
    }
    /// TODO(port): real `Supervisor::Is16bitColorMode`.
    #[must_use]
    pub fn is_16bit_color_mode(&self) -> BOOL {
        self.sixteen_bit_color_mode
    }
    /// TODO(port): real `Supervisor::IsHardwareBlendingDisabled`.
    #[must_use]
    pub fn is_hardware_blending_disabled(&self) -> BOOL {
        self.hardware_blending_disabled
    }
    /// TODO(port): real `Supervisor::IsColorCompositingDisabled`.
    #[must_use]
    pub fn is_color_compositing_disabled(&self) -> BOOL {
        self.color_compositing_disabled
    }
    /// TODO(port): real `Supervisor::IsDepthTestDisabled`.
    #[must_use]
    pub fn is_depth_test_disabled(&self) -> BOOL {
        self.depth_test_disabled
    }
}

// TODO(port): `g_Supervisor`. A thread-local stand-in keeps tests isolated.
thread_local! {
    pub static SUPERVISOR: RefCell<SupervisorShim> = RefCell::new(SupervisorShim::default());
}

/// Applies `f` to the `g_Supervisor` stand-in. The `RefMut` is never returned
/// from `with`, matching the pattern used by the other ported modules.
pub fn supervisor<R>(f: impl FnOnce(&mut SupervisorShim) -> R) -> R {
    SUPERVISOR.with(|cell| f(&mut cell.borrow_mut()))
}

// ---------------------------------------------------------------------------
// Other globals mentioned by the header/source, not used by ANM logic itself.
// ---------------------------------------------------------------------------

/// TODO(port): replace with the real `SoundPlayer` from `SoundPlayer.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SoundPlayer {
    pub last_sound_id: i32,
}

/// TODO(port): replace with the real `Gui` from `Gui.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Gui {
    pub redraw_frames: i32,
}

/// TODO(port): `Sprite` from `Sprite.hpp`. `AnmManager` only stores
/// `AnmLoadedSprite` (see `crate::game::AnmLoadedSprite`); this alias exists so
/// callers can name the still-unported type.
pub type Sprite = crate::game::shims::Sprite;

thread_local! {
    /// TODO(port): real `g_SoundPlayer` global.
    pub static SOUND_PLAYER: RefCell<SoundPlayer> = RefCell::new(SoundPlayer::default());
    /// TODO(port): real `g_Gui` global.
    pub static GUI: RefCell<Gui> = RefCell::new(Gui::default());
}

// ---------------------------------------------------------------------------
// Error codes and text rendering.
// ---------------------------------------------------------------------------

pub const TH_ERR_ANMMANAGER_SPRITE_CORRUPTED: &str = "TH_ERR_ANMMANAGER_SPRITE_CORRUPTED";
pub const TH_ERR_ANMMANAGER_TEXTURE_CORRUPTED: &str = "TH_ERR_ANMMANAGER_TEXTURE_CORRUPTED";
pub const TH_ERR_CANNOT_BE_LOADED: &str = "TH_ERR_CANNOT_BE_LOADED";
pub const TH_ERR_ANMMANAGER_UNK_TEX_FORMAT: &str = "TH_ERR_ANMMANAGER_UNK_TEX_FORMAT";

/// `g_GameErrorContext.Fatal(...)`, routed through the ported error logger.
pub fn fatal(message: &str) {
    crate::core::GAME_ERROR_CONTEXT.with(|ctx| ctx.borrow_mut().fatal(message));
}

/// `TextHelper_RenderTextToTexture` (TODO(port): real text rendering). The
/// arguments are kept so the alignment math in `AnmManager` stays testable.
pub fn text_helper_render_text_to_texture(
    _x_pos: i32,
    _y_pos: i32,
    _sprite_width: i32,
    _sprite_height: i32,
    _font_width: i32,
    _font_height: i32,
    _text_color: D3DCOLOR,
    _shadow_color: D3DCOLOR,
    _text: &str,
    _texture: *mut D3dTexture8Shim,
) {
}

// Kept so the module reads like the C++ source where these types appear in
// signatures even though the calls are shimmed.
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
        assert_eq!(D3DBLEND_ONE, 1);
        assert_eq!(D3DBLEND_INVSRCALPHA, 6);
        assert_eq!(D3DTOP_MODULATE, 4);
        assert_eq!(D3DTOP_ADD, 2);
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
