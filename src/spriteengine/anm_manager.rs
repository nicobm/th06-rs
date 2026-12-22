//! `SpriteEngine.hpp` + `SpriteEngine.cpp` (1.02h).
//!
//! The animation manager owns the sprite table, the loaded ANM archives and
//! the raw script pointers that `AnmVm` executes. The C++ code reads archives
//! through raw offsets from the start of the file buffer; this port keeps that
//! layout (and the original byte-level arithmetic) but bounds every access to
//! the allocation the archive came from.
//!
//! Direct3D calls go through the inert shims in [`crate::spriteengine::shims`]:
//! the script interpreter, sprite loading and VM lifecycle are real, while GPU
//! state changes and texture decoding are `TODO(port)`.

#![allow(non_snake_case)]

use std::ffi::c_void;
use std::ptr;

use crate::compat::{BOOL, D3DCOLOR, D3DXMATRIX, D3DXVECTOR3, FALSE, TRUE};
use crate::core::{
    built_since, color_channel, color_combine_alpha, color_set_alpha, file_system,
    reduce_angle_add, rintf, set_read_file_size, with_rng, zun_lerp, FloatRect, ZunResult,
    BUILD_ORDER_102,
};
use crate::game::{
    is_valid_texture_id, AnmLoadedSprite, AnmOpcode, AnmRawInstr, AnmVm, AnmVmAnchor,
    AnmVmInterpMode, AnmVmMirror, AnmZWriteState, NO_TEXTURE,
};

use super::shims::*;

// ---------------------------------------------------------------------------
// Constants from SpriteEngine.hpp
// ---------------------------------------------------------------------------

pub const MAX_TEXTURE_FILES: usize = 256;
pub const MAX_SURFACES: usize = 32;
pub const MAX_ANM_SCRIPTS: usize = 2048;
pub const MAX_ANM_SPRITES: usize = 2048;
/// `BUILT_SINCE(100)` branch of the header.
pub const MAX_ANM_FILES: usize = 128;

pub const RENDER_VERTICES_DEFAULT: BOOL = FALSE;
pub const RENDER_VERTICES_ROUND_INPUTS: BOOL = TRUE;

/// `#define SCRIPT_RUNNING 0` / `#define SCRIPT_STOPPED 1`.
pub const SCRIPT_RUNNING: i32 = 0;
pub const SCRIPT_STOPPED: i32 = 1;

/// `TextureFormat` from `SpriteEngine.hpp`.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureFormat {
    TexFmtUnknown = 0,
    TexFmtA8R8G8B8 = 1,
    TexFmtA1R5G5B5 = 2,
    TexFmtR5G6B5 = 3,
    TexFmtR8G8B8 = 4,
    TexFmtA4R4G4B4 = 5,
}

impl TextureFormat {
    #[must_use]
    pub const fn try_from_raw(raw: i32) -> Option<Self> {
        match raw {
            0 => Some(Self::TexFmtUnknown),
            1 => Some(Self::TexFmtA8R8G8B8),
            2 => Some(Self::TexFmtA1R5G5B5),
            3 => Some(Self::TexFmtR5G6B5),
            4 => Some(Self::TexFmtR8G8B8),
            5 => Some(Self::TexFmtA4R4G4B4),
            _ => None,
        }
    }
}

/// `g_TextureFormatD3D8Mapping[]`; `TODO(port)`: from d3d8.h.
#[must_use]
pub const fn texture_format_d3d8_mapping(format: i32) -> u32 {
    match format {
        1 => D3DFMT_A8R8G8B8,
        2 => D3DFMT_A1R5G5B5,
        3 => D3DFMT_R5G6B5,
        4 => D3DFMT_R8G8B8,
        5 => D3DFMT_A4R4G4B4,
        _ => D3DFMT_UNKNOWN,
    }
}

// ---------------------------------------------------------------------------
// Vertex and on-disk ANM structures from SpriteEngine.hpp
// ---------------------------------------------------------------------------

/// FVF `DIFFUSE | XYZRHW`, 0x14 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VertexDiffuseXyzrwh {
    pub position: D3DXVECTOR3,
    pub position_w: f32,
    pub diffuse: D3DCOLOR,
}

/// FVF `TEX1 | XYZRHW`, 0x18 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VertexTex1Xyzrwh {
    pub position: D3DXVECTOR3,
    pub position_w: f32,
    pub texture_u: f32,
    pub texture_v: f32,
}

/// FVF `TEX1 | DIFFUSE | XYZRHW`, 0x1c bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VertexTex1DiffuseXyzrwh {
    pub position: D3DXVECTOR3,
    pub position_w: f32,
    pub diffuse: D3DCOLOR,
    pub texture_u: f32,
    pub texture_v: f32,
}

/// FVF `TEX1 | DIFFUSE | XYZ`, 0x18 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VertexTex1DiffuseXyz {
    pub position: D3DXVECTOR3,
    pub diffuse: D3DCOLOR,
    pub texture_u: f32,
    pub texture_v: f32,
}

/// Four-vertex strip kept in the CPU-side vertex buffer, 0x14 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RenderVertexInfo {
    pub position: D3DXVECTOR3,
    pub texture_u: f32,
    pub texture_v: f32,
}

/// `struct AnmRawSprite`, 0x14 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AnmRawSprite {
    pub id: u32,
    pub position: crate::core::Float2,
    pub size: crate::core::Float2,
}

/// `struct AnmRawScript`, 8 bytes. The C++ struct exists for the on-disk
/// layout; the manager reads the two u32 values directly out of the archive.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AnmRawScript {
    pub id: u32,
    pub first_instruction_offset: u32,
}

/// `struct AnmRawEntry` (0x40-byte header plus a flexible array of u32
/// offsets). `sprite_offsets` has zero size in Rust; the real bytes follow the
/// header inside the loaded archive allocation.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AnmRawEntry {
    pub num_sprites: i32,
    pub num_scripts: i32,
    pub texture_id: u32,
    pub width: i32,
    pub height: i32,
    pub format: u32,
    pub color_key: u32,
    pub texture_path_offset: u32,
    pub id_offset: u32,
    pub alpha_texture_path_offset: u32,
    pub version: u32,
    /// `unreferenced_fields(0x4)`
    pub unreferenced: u32,
    pub texture_offset: u32,
    pub has_data: u32,
    pub next_offset: u32,
    /// `unreferenced_fields(0x4)`
    pub trailing_unreferenced: u32,
    pub sprite_offsets: [u32; 0],
}

impl AnmRawEntry {
    /// Number of u32 fields before `sprite_offsets` (0x40 / 4).
    pub const HEADER_U32_COUNT: usize = 16;
}

// ---------------------------------------------------------------------------
// Manager
// ---------------------------------------------------------------------------

/// `struct SpriteEngine`; fields are declared in the exact C++ order.
///
/// The C++ header asserts `sizeof(SpriteEngine) == 0x2112c`; the fields it
/// declares sum to `0x2122c` on a 32-bit build (the 128-entry `MAX_ANM_FILES`
/// branch). The port mirrors the declared fields rather than silently
/// dropping 0x100 bytes, and documents the mismatch in the size test below.
#[repr(C)]
pub struct SpriteEngine {
    pub sprites: [AnmLoadedSprite; MAX_ANM_SPRITES],
    /// `unused_field(AnmVm)` in the header.
    pub unused_vm: [u8; 0x110],
    pub textures: [Option<Box<D3dTexture8Shim>>; MAX_TEXTURE_FILES + 8],
    pub texture_files: [Option<Vec<u8>>; MAX_TEXTURE_FILES],
    pub sprite_count: i32,
    pub scripts: [usize; MAX_ANM_SCRIPTS],
    /// Maps script IDs to the correct sprite offsets.
    pub id_offsets_by_script: [i32; MAX_ANM_SCRIPTS],
    pub anm_files: [Option<Vec<u8>>; MAX_ANM_FILES],
    /// Maps file IDs to the correct sprite/script offsets.
    pub id_offsets_by_file: [u32; MAX_ANM_FILES],
    pub current_surfaces: [Option<Box<D3dSurface8Shim>>; MAX_SURFACES],
    pub surfaces: [Option<Box<D3dSurface8Shim>>; MAX_SURFACES],
    pub surface_info: [D3dxImageInfo; MAX_SURFACES],
    /// Stored as `D3DCOLOR`, used like a mode parameter (the original comment).
    pub current_texture_factor: D3DCOLOR,
    pub current_texture: *mut D3dTexture8Shim,
    /// The enum values are stored in `u8` fields just like the C++ struct.
    pub current_blend_mode: u8,
    pub current_color_op: u8,
    pub current_vertex_shader: u8,
    pub current_z_write_disable: u8,
    pub current_sprite: usize,
    pub vertex_buffer: Option<Box<D3dVertexBuffer8Shim>>,
    pub vertex_buffer_contents: [RenderVertexInfo; 4],
    pub back_buffer_copy_texture_id: i32,
    pub back_buffer_copy_x: i32,
    pub back_buffer_copy_y: i32,
    pub back_buffer_copy_width: i32,
    pub back_buffer_copy_height: i32,
}

/// Gensokyo-era alias kept while call sites migrate to `SpriteEngine`.
pub type AnmManager = SpriteEngine;

/// The C++ `u8` state fields hold sign-extended enum values (e.g. `-1` for
/// "not set"). This reproduces the original truncation/sign-extension.
#[must_use]
const fn signed(byte: u8) -> i32 {
    byte as i8 as i32
}

#[must_use]
const fn as_state_byte(value: i32) -> u8 {
    value as u8
}

fn valid_texture_index(texture_id: i32) -> Option<usize> {
    if texture_id >= 0 && (texture_id as usize) < MAX_TEXTURE_FILES + 8 {
        Some(texture_id as usize)
    } else {
        None
    }
}

fn valid_file_index(anm_slot: i32) -> Option<usize> {
    if anm_slot >= 0 && (anm_slot as usize) < MAX_ANM_FILES {
        Some(anm_slot as usize)
    } else {
        None
    }
}

fn valid_script_index(script_id: i32) -> Option<usize> {
    if script_id >= 0 && (script_id as usize) < MAX_ANM_SCRIPTS {
        Some(script_id as usize)
    } else {
        None
    }
}

fn valid_sprite_index(sprite_id: i32) -> Option<usize> {
    if sprite_id >= 0 && (sprite_id as usize) < MAX_ANM_SPRITES {
        Some(sprite_id as usize)
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Globals from SpriteEngine.cpp (draw buffers, g_SpriteEngine) and archive memory
// ---------------------------------------------------------------------------

/// The three global vertex arrays from `SpriteEngine.cpp`.
pub struct AnmDrawState {
    pub primitives_to_draw_vertex_buf: [VertexTex1Xyzrwh; 4],
    pub quads_to_draw_no_vertex_buf: [VertexTex1DiffuseXyzrwh; 4],
    pub primitives_to_draw_unknown: [VertexTex1DiffuseXyz; 4],
}

impl AnmDrawState {
    fn new() -> Self {
        let mut this = Self {
            primitives_to_draw_vertex_buf: [VertexTex1Xyzrwh::default(); 4],
            quads_to_draw_no_vertex_buf: [VertexTex1DiffuseXyzrwh::default(); 4],
            primitives_to_draw_unknown: [VertexTex1DiffuseXyz::default(); 4],
        };
        for vertex in &mut this.primitives_to_draw_vertex_buf {
            vertex.position_w = 1.0;
        }
        for vertex in &mut this.quads_to_draw_no_vertex_buf {
            vertex.position_w = 1.0;
        }
        let uvs = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)];
        for (vertex, uv) in this.primitives_to_draw_vertex_buf.iter_mut().zip(uvs) {
            vertex.texture_u = uv.0;
            vertex.texture_v = uv.1;
        }
        for (vertex, uv) in this.quads_to_draw_no_vertex_buf.iter_mut().zip(uvs) {
            vertex.texture_u = uv.0;
            vertex.texture_v = uv.1;
        }
        this
    }
}

thread_local! {
    static ANM_DRAW_STATE: std::cell::RefCell<AnmDrawState> =
        std::cell::RefCell::new(AnmDrawState::new());
    /// `g_SpriteEngine` singleton (thread-local so tests stay isolated).
    pub static G_ANM_MANAGER: std::cell::RefCell<Box<SpriteEngine>> =
        std::cell::RefCell::new(SpriteEngine::new());
    /// Fast thread-local cache of texture/surface generations already uploaded
    /// to the GPU backend, avoiding per-quad `Mutex` locks during dense patterns.
    #[cfg(feature = "vulkan")]
    static UPLOADED_ANM_GENS: std::cell::RefCell<[u64; MAX_TEXTURE_FILES + 8]> =
        const { std::cell::RefCell::new([0; MAX_TEXTURE_FILES + 8]) };
    #[cfg(feature = "vulkan")]
    static UPLOADED_SURF_GENS: std::cell::RefCell<[u64; MAX_SURFACES]> =
        const { std::cell::RefCell::new([0; MAX_SURFACES]) };
}

fn draw_state<R>(f: impl FnOnce(&mut AnmDrawState) -> R) -> R {
    ANM_DRAW_STATE.with(|cell| f(&mut cell.borrow_mut()))
}

fn init_draw_state() {
    draw_state(|state| *state = AnmDrawState::new());
}

static NEXT_TEXTURE_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn next_texture_gen() -> u64 {
    NEXT_TEXTURE_GEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// Decodes PNG or JPEG textures shipped inside ANM/PBG3 archives into RGBA8 pixels.
fn decode_image_rgba(data: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        let mut decoder = png::Decoder::new(std::io::Cursor::new(data));
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
        let mut reader = decoder.read_info().ok()?;
        let (width, height, color, depth, output_size) = {
            let info = reader.info();
            let (out_color, out_depth) = reader.output_color_type();
            (
                info.width,
                info.height,
                out_color,
                out_depth,
                reader.output_buffer_size()?,
            )
        };
        let mut buf = vec![0u8; output_size];
        reader.next_frame(&mut buf).ok()?;

        let rgba = match (color, depth) {
            (png::ColorType::Rgba, png::BitDepth::Eight) => buf,
            (png::ColorType::Rgb, png::BitDepth::Eight) => {
                let mut out = Vec::with_capacity(width as usize * height as usize * 4);
                for pixel in buf.as_chunks::<3>().0 {
                    out.extend_from_slice(pixel);
                    out.push(0xff);
                }
                out
            }
            (png::ColorType::Grayscale, png::BitDepth::Eight) => {
                let mut out = Vec::with_capacity(width as usize * height as usize * 4);
                for &g in &buf {
                    out.extend_from_slice(&[g, g, g, 0xff]);
                }
                out
            }
            (png::ColorType::GrayscaleAlpha, png::BitDepth::Eight) => {
                let mut out = Vec::with_capacity(width as usize * height as usize * 4);
                for ga in buf.as_chunks::<2>().0 {
                    out.extend_from_slice(&[ga[0], ga[0], ga[0], ga[1]]);
                }
                out
            }
            _ => return None,
        };
        return Some((width, height, rgba));
    }

    if data.starts_with(&[0xff, 0xd8]) {
        let mut decoder = jpeg_decoder::Decoder::new(std::io::Cursor::new(data));
        let pixels = decoder.decode().ok()?;
        let info = decoder.info()?;
        let width = u32::from(info.width);
        let height = u32::from(info.height);
        let rgba = match info.pixel_format {
            jpeg_decoder::PixelFormat::RGB24 => {
                let mut out = Vec::with_capacity(width as usize * height as usize * 4);
                for px in pixels.as_chunks::<3>().0 {
                    out.extend_from_slice(px);
                    out.push(0xff);
                }
                out
            }
            jpeg_decoder::PixelFormat::L8 => {
                let mut out = Vec::with_capacity(width as usize * height as usize * 4);
                for &g in &pixels {
                    out.extend_from_slice(&[g, g, g, 0xff]);
                }
                out
            }
            jpeg_decoder::PixelFormat::CMYK32 => {
                let mut out = Vec::with_capacity(width as usize * height as usize * 4);
                for px in pixels.as_chunks::<4>().0 {
                    let c = f32::from(px[0]) / 255.0;
                    let m = f32::from(px[1]) / 255.0;
                    let y = f32::from(px[2]) / 255.0;
                    let k = f32::from(px[3]) / 255.0;
                    let r = ((1.0 - c) * (1.0 - k) * 255.0).round() as u8;
                    let g = ((1.0 - m) * (1.0 - k) * 255.0).round() as u8;
                    let b = ((1.0 - y) * (1.0 - k) * 255.0).round() as u8;
                    out.extend_from_slice(&[r, g, b, 0xff]);
                }
                out
            }
            _ => return None,
        };
        return Some((width, height, rgba));
    }

    None
}

/// Returns a copy of the loaded sprite referenced by an animation VM, if any.
#[must_use]
pub fn sprite_ref(vm: &crate::game::AnmVm) -> Option<AnmLoadedSprite> {
    let idx = vm.sprite.checked_sub(1)?;
    anm_manager(|mgr| mgr.sprites.get(idx).copied())
}

/// Texture slot referenced by an animation VM's current sprite.
#[must_use]
pub fn sprite_texture_id(vm: &crate::game::AnmVm) -> Option<i32> {
    sprite_ref(vm).map(|s| s.texture_id)
}

/// Raw `XYZRHW | TEX1` vertices produced by the last `draw_sprite` call.
/// 24 bytes per vertex, matching the Vulkan backend's vertex layout.
#[must_use]
pub fn current_draw_vertices() -> Vec<u8> {
    draw_state(|state| {
        let mut out = Vec::with_capacity(
            state.primitives_to_draw_vertex_buf.len() * std::mem::size_of::<VertexTex1Xyzrwh>(),
        );
        for v in &state.primitives_to_draw_vertex_buf {
            for f in [
                v.position.x,
                v.position.y,
                v.position.z,
                v.position_w,
                v.texture_u,
                v.texture_v,
            ] {
                out.extend_from_slice(&f.to_le_bytes());
            }
        }
        out
    })
}

/// Applies `f` to `g_SpriteEngine`.
pub fn anm_manager<R>(f: impl FnOnce(&mut SpriteEngine) -> R) -> R {
    G_ANM_MANAGER.with(|cell| f(cell.borrow_mut().as_mut()))
}

/// Cirno `SpriteEngine` accessor name.
pub fn sprite_engine<R>(f: impl FnOnce(&mut SpriteEngine) -> R) -> R {
    anm_manager(f)
}

/// Size header in front of every ANM archive buffer, mirroring the original
/// ZUN allocator (the size is stored so `UnloadAnm` can free it safely).
fn read_u32_at(data: &[u8], offset: usize) -> Option<u32> {
    let raw = data.get(offset..offset + 4)?;
    Some(u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]))
}

fn read_i32_at(data: &[u8], offset: usize) -> Option<i32> {
    read_u32_at(data, offset).map(|v| v as i32)
}

fn read_f32_at(data: &[u8], offset: usize) -> Option<f32> {
    read_u32_at(data, offset).map(f32::from_bits)
}

fn read_cstr_at(data: &[u8], offset: u32) -> Option<String> {
    let bytes = data.get(offset as usize..)?;
    let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
    Some(String::from_utf8_lossy(&bytes[..end]).into_owned())
}

fn sprite_offset(data: &[u8], index: usize) -> Option<u32> {
    let byte_offset = (AnmRawEntry::HEADER_U32_COUNT + index) * 4;
    read_u32_at(data, byte_offset)
}

fn parse_anm_header(data: &[u8]) -> Option<AnmRawEntry> {
    if data.len() < std::mem::size_of::<AnmRawEntry>() {
        return None;
    }
    Some(AnmRawEntry {
        num_sprites: read_i32_at(data, 0x00)?,
        num_scripts: read_i32_at(data, 0x04)?,
        texture_id: read_u32_at(data, 0x08)?,
        width: read_i32_at(data, 0x0c)?,
        height: read_i32_at(data, 0x10)?,
        format: read_u32_at(data, 0x14)?,
        color_key: read_u32_at(data, 0x18)?,
        texture_path_offset: read_u32_at(data, 0x1c)?,
        id_offset: read_u32_at(data, 0x20)?,
        alpha_texture_path_offset: read_u32_at(data, 0x24)?,
        version: read_u32_at(data, 0x28)?,
        unreferenced: read_u32_at(data, 0x2c)?,
        texture_offset: read_u32_at(data, 0x30)?,
        has_data: read_u32_at(data, 0x34)?,
        next_offset: read_u32_at(data, 0x38)?,
        trailing_unreferenced: read_u32_at(data, 0x3c)?,
        sprite_offsets: [],
    })
}

fn parse_anm_sprite(data: &[u8], offset: usize) -> Option<AnmRawSprite> {
    if offset.checked_add(std::mem::size_of::<AnmRawSprite>())? > data.len() {
        return None;
    }
    Some(AnmRawSprite {
        id: read_u32_at(data, offset)?,
        position: crate::core::Float2 {
            x: read_f32_at(data, offset + 4)?,
            y: read_f32_at(data, offset + 8)?,
        },
        size: crate::core::Float2 {
            x: read_f32_at(data, offset + 12)?,
            y: read_f32_at(data, offset + 16)?,
        },
    })
}

fn set_color_channel(color: &mut D3DCOLOR, channel: usize, value: u8) {
    let shift = channel * 8;
    *color = (*color & !(0xffu32 << shift)) | ((value as u32) << shift);
}

/// `vm->sprite->width` / `vm->sprite->height`.
fn sprite_size(manager: &SpriteEngine, vm: &AnmVm) -> (f32, f32) {
    manager.sprite_for(vm).map_or((0.0, 0.0), |s| (s.width, s.height))
}

/// `this->idOffsetsByScript[vm->scriptId]`, guarded so an out-of-range script
/// ID cannot panic the interpreter.
fn script_id_offset(manager: &SpriteEngine, vm: &AnmVm) -> i32 {
    match valid_script_index(vm.script_id as i32) {
        Some(index) => manager.id_offsets_by_script[index],
        None => 0,
    }
}

// ---------------------------------------------------------------------------
// Raw instruction helpers (`AnmRawInstr` lives in crate::spriteengine::anm_vm)
// ---------------------------------------------------------------------------

const ANM_OFFSET_BITS: u32 = 24;
const ANM_OFFSET_MASK: usize = (1 << ANM_OFFSET_BITS) - 1;

fn encode_instr_ref(slot: usize, offset: usize) -> usize {
    ((slot + 1) << ANM_OFFSET_BITS) | (offset & ANM_OFFSET_MASK)
}

fn decode_instr_ref(handle: usize) -> Option<(usize, usize)> {
    if handle == 0 {
        return None;
    }
    let slot = (handle >> ANM_OFFSET_BITS).checked_sub(1)?;
    let offset = handle & ANM_OFFSET_MASK;
    Some((slot, offset))
}

fn instruction_at(script: usize, byte_offset: i32) -> usize {
    let Some((slot, base_off)) = decode_instr_ref(script) else {
        return 0;
    };
    let target = (base_off as isize).wrapping_add(byte_offset as isize);
    if target < 0 {
        return 0;
    }
    encode_instr_ref(slot, target as usize)
}

impl SpriteEngine {
    fn instr_bytes(&self, handle: usize) -> Option<&[u8]> {
        let (slot, offset) = decode_instr_ref(handle)?;
        let data = self.anm_files.get(slot)?.as_deref()?;
        data.get(offset..)
    }

    /// `OFFSET_PTR(AnmRawInstr*, cur + 1, cur->argsSize)`
    fn next_instruction(&self, cur: usize) -> usize {
        let Some((slot, offset)) = decode_instr_ref(cur) else {
            return 0;
        };
        let Some(bytes) = self.instr_bytes(cur) else {
            return 0;
        };
        let Some(&args_size) = bytes.get(3) else {
            return 0;
        };
        encode_instr_ref(slot, offset + AnmRawInstr::HEADER_SIZE + args_size as usize)
    }

    fn raw_opcode(&self, cur: usize) -> Option<u8> {
        self.instr_bytes(cur)?.get(2).copied()
    }

    fn raw_time(&self, cur: usize) -> Option<i32> {
        let b = self.instr_bytes(cur)?;
        Some(i16::from_le_bytes([*b.first()?, *b.get(1)?]) as i32)
    }

    fn arg_i32(&self, cur: usize, index: usize) -> i32 {
        let Some(b) = self.instr_bytes(cur) else {
            return 0;
        };
        let off = AnmRawInstr::HEADER_SIZE + index * 4;
        b.get(off..off + 4)
            .and_then(|s| s.try_into().ok())
            .map(i32::from_le_bytes)
            .unwrap_or(0)
    }

    fn arg_u32(&self, cur: usize, index: usize) -> u32 {
        self.arg_i32(cur, index) as u32
    }

    fn arg_f32(&self, cur: usize, index: usize) -> f32 {
        f32::from_bits(self.arg_u32(cur, index))
    }

    fn arg_u16(&self, cur: usize, index: usize) -> u16 {
        let Some(b) = self.instr_bytes(cur) else {
            return 0;
        };
        let off = AnmRawInstr::HEADER_SIZE + index * 2;
        b.get(off..off + 2)
            .and_then(|s| s.try_into().ok())
            .map(u16::from_le_bytes)
            .unwrap_or(0)
    }
}

fn set_flip_bits(vm: &mut AnmVm, mask: AnmVmMirror) {
    let value = vm.flags.flip_bits() ^ (mask as u32);
    vm.flags.set_flip_bits(value);
}

/// `ANM_OPCODE_MOVE_POSITION_INTERP_*` shared tail (the C++ `goto` label).
fn move_position_interp_common(mgr: &SpriteEngine, vm: &mut AnmVm, cur: usize) {
    if vm.flags.position_mode() == crate::game::AnmPositionMode::AnmPositionModeUsePosition {
        vm.pos_interp_initial = vm.pos;
    } else {
        vm.pos_interp_initial = vm.offset;
    }
    vm.pos_interp_final =
        D3DXVECTOR3::new(mgr.arg_f32(cur, 0), mgr.arg_f32(cur, 1), mgr.arg_f32(cur, 2));
    vm.pos_interp_duration = mgr.arg_i32(cur, 3) as i16;
    vm.pos_interp_time.set_current(0);
}

/// Result of the interrupt scanner: `true` means "continue the parser loop",
/// `false` means the C++ `goto break_parser` path was taken.
fn scan_interrupt(mgr: &SpriteEngine, vm: &mut AnmVm) -> bool {
    let mut next_instr: usize = 0;
    let mut cur = vm.script;
    while let Some(opcode) = mgr.raw_opcode(cur) {
        let arg0 = mgr.arg_i32(cur, 0);
        let is_label = opcode == AnmOpcode::AnmOpcodeInterruptLabel as u8;
        let is_end = opcode == AnmOpcode::AnmOpcodeAnmDelete as u8
            || opcode == AnmOpcode::AnmOpcodeAnmStatic as u8;
        if (is_label && i32::from(vm.pending_interrupt) == arg0) || is_end {
            break;
        }
        if is_label && arg0 == -1 {
            next_instr = cur;
        }
        cur = mgr.next_instruction(cur);
    }

    vm.pending_interrupt = 0;
    vm.flags.set_is_stopped(false);
    if mgr.raw_opcode(cur) != Some(AnmOpcode::AnmOpcodeInterruptLabel as u8) {
        if next_instr == 0 {
            // Prevent time advancing when returning, as in the original.
            vm.script_time.decrement(1);
            return false;
        }
        cur = next_instr;
    }
    cur = mgr.next_instruction(cur);
    vm.current_instruction = cur;
    if let Some(time) = mgr.raw_time(cur) {
        vm.script_time.set_current(time);
    }
    vm.flags.set_is_visible(true);
    true
}

impl SpriteEngine {
    /// Returns the decoded RGBA pixels of a texture slot, when available.
    #[must_use]
    pub fn texture_rgba(&self, texture_id: i32) -> Option<(u32, u32, &[u8])> {
        let index = valid_texture_index(texture_id)?;
        let texture = self.textures[index].as_deref()?;
        if texture.data.is_empty() {
            None
        } else {
            Some((texture.width, texture.height, &texture.data))
        }
    }

    /// `SpriteEngine::SpriteEngine()`. Initializes storage in place and applies the
    /// constructor's explicit initializers.
    #[must_use]
    pub fn new() -> Box<Self> {
        let mut this = Box::new(Self {
            sprites: [AnmLoadedSprite::default(); MAX_ANM_SPRITES],
            unused_vm: [0; 0x110],
            textures: [const { None }; MAX_TEXTURE_FILES + 8],
            texture_files: [const { None }; MAX_TEXTURE_FILES],
            sprite_count: 0,
            scripts: [0; MAX_ANM_SCRIPTS],
            id_offsets_by_script: [0; MAX_ANM_SCRIPTS],
            anm_files: [const { None }; MAX_ANM_FILES],
            id_offsets_by_file: [0; MAX_ANM_FILES],
            current_surfaces: std::array::from_fn(|_| None),
            surfaces: std::array::from_fn(|_| None),
            surface_info: [D3dxImageInfo::default(); MAX_SURFACES],
            current_texture_factor: 1,
            current_texture: ptr::null_mut(),
            current_blend_mode: as_state_byte(crate::game::AnmBlendMode::AnmBlendModeNormal as i32),
            current_color_op: as_state_byte(crate::game::AnmColorOp::AnmColorOpModulate as i32),
            current_vertex_shader: as_state_byte(
                crate::game::AnmVertexShader::AnmVertexShader0 as i32,
            ),
            current_z_write_disable: as_state_byte(AnmZWriteState::AnmZWriteStateOn as i32),
            current_sprite: 0,
            vertex_buffer: None,
            vertex_buffer_contents: [RenderVertexInfo::default(); 4],
            back_buffer_copy_texture_id: NO_TEXTURE,
            back_buffer_copy_x: 0,
            back_buffer_copy_y: 0,
            back_buffer_copy_width: 0,
            back_buffer_copy_height: 0,
        });
        for sprite in this.sprites.iter_mut() {
            sprite.texture_id = NO_TEXTURE;
        }
        init_draw_state();
        this
    }

    /// `SpriteEngine::~SpriteEngine()`.
    pub fn release(&mut self) {
        self.release_current_surfaces();
        self.surfaces.fill(None);
        self.textures.fill(None);
        self.texture_files.fill(None);
        self.vertex_buffer = None;
        for slot in 0..MAX_ANM_FILES {
            self.unload_anm(slot as i32);
        }
    }

    // ---- Inline helpers from the header -----------------------------------

    /// `Clear out surfaces used on the current frame.`
    pub fn release_current_surfaces(&mut self) {
        self.current_surfaces.fill(None);
    }

    pub fn back_buffer_effects(&mut self) {
        if is_valid_texture_id(self.back_buffer_copy_texture_id) {
            let (id, x, y, w, h) = (
                self.back_buffer_copy_texture_id,
                self.back_buffer_copy_x,
                self.back_buffer_copy_y,
                self.back_buffer_copy_width,
                self.back_buffer_copy_height,
            );
            self.copy_back_buffer_to_texture(id, x, y, w, h);
            self.back_buffer_copy_texture_id = NO_TEXTURE;
        }
    }

    pub fn set_new_sprite(&mut self, vm: &mut AnmVm, sprite_id: i32) {
        vm.initialize();
        let _ = self.set_sprite(vm, sprite_id);
    }

    pub fn set_script(&mut self, vm: &mut AnmVm, script_id: i32) {
        vm.script_id = script_id as i16;
        let script = match valid_script_index(script_id) {
            Some(idx) => self.scripts[idx],
            None => 0,
        };
        self.set_and_execute_script(vm, script);
    }

    pub fn clear_script_range(&mut self, base: i32, range: i32) {
        for i in 0..range {
            if let Some(index) = valid_script_index(i + base) {
                self.scripts[index] = 0;
            }
        }
    }

    #[must_use]
    pub fn sprite_for(&self, vm: &AnmVm) -> Option<&AnmLoadedSprite> {
        let idx = vm.sprite.checked_sub(1)?;
        self.sprites.get(idx)
    }

    #[must_use]
    pub fn should_draw(&self, vm: &AnmVm) -> BOOL {
        let Some(sp) = self.sprite_for(vm) else {
            return FALSE;
        };
        let texture_id = sp.texture_id;
        if !is_valid_texture_id(texture_id) {
            return FALSE;
        }
        match valid_texture_index(texture_id) {
            Some(index) => self.textures[index].is_some() as BOOL,
            None => FALSE,
        }
    }

    pub fn clear_blend_mode(&mut self) {
        self.current_blend_mode =
            as_state_byte(crate::game::AnmBlendMode::AnmBlendModeNotSet as i32);
    }
    pub fn clear_color_op(&mut self) {
        self.current_color_op = as_state_byte(crate::game::AnmColorOp::AnmColorOpNotSet as i32);
    }
    pub fn clear_vertex_shader(&mut self) {
        self.current_vertex_shader =
            as_state_byte(crate::game::AnmVertexShader::AnmVertexShaderNotSet as i32);
    }
    pub fn clear_texture(&mut self) {
        self.current_texture = ptr::null_mut();
    }
    pub fn clear_z_write(&mut self) {
        self.current_z_write_disable = as_state_byte(AnmZWriteState::AnmZWriteStateNotSet as i32);
    }
    pub fn clear_sprite(&mut self) {
        self.current_sprite = 0;
    }

    pub fn set_new_script(&mut self, vm: &mut AnmVm, script_id: i32) {
        vm.script_id = script_id as i16;
        vm.pos = D3DXVECTOR3::new(0.0, 0.0, 0.0);
        vm.offset = D3DXVECTOR3::new(0.0, 0.0, 0.0);
        let size = crate::game::DEFAULT_ANM_FONT_SIZE as u8;
        vm.font_width = size;
        vm.font_height = size;
        let script = match valid_script_index(script_id) {
            Some(idx) => self.scripts[idx],
            None => 0,
        };
        self.set_and_execute_script(vm, script);
    }

    pub fn request_back_buffer_copy(
        &mut self,
        texture_id: i32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    ) {
        self.back_buffer_copy_texture_id = texture_id;
        self.back_buffer_copy_x = x;
        self.back_buffer_copy_y = y;
        self.back_buffer_copy_width = width;
        self.back_buffer_copy_height = height;
    }

    #[must_use]
    pub fn get_sprite(&mut self, index: i32) -> usize {
        match valid_sprite_index(index) {
            Some(idx) => idx + 1,
            None => 0,
        }
    }

    pub fn release_vertex_buffer(&mut self) {
        self.vertex_buffer = None;
    }

    // ---- Vertex buffer and textures ---------------------------------------

    pub fn setup_vertex_buffer(&mut self) {
        let c = &mut self.vertex_buffer_contents;
        c[0].position.x = -128.0;
        c[2].position.x = -128.0;
        c[1].position.x = 128.0;
        c[3].position.x = 128.0;
        c[0].position.y = -128.0;
        c[1].position.y = -128.0;
        c[2].position.y = 128.0;
        c[3].position.y = 128.0;
        c[2].position.z = 0.0;
        c[3].position.z = 0.0;
        c[0].position.z = 0.0;
        c[1].position.z = 0.0;
        c[0].texture_u = 0.0;
        c[2].texture_u = 0.0;
        c[1].texture_u = 1.0;
        c[3].texture_u = 1.0;
        c[0].texture_v = 0.0;
        c[1].texture_v = 0.0;
        c[2].texture_v = 1.0;
        c[3].texture_v = 1.0;

        let contents = self.vertex_buffer_contents;
        draw_state(|state| {
            for (unknown, vertex) in state.primitives_to_draw_unknown.iter_mut().zip(&contents) {
                unknown.position = vertex.position;
                unknown.texture_u = vertex.texture_u;
                unknown.texture_v = vertex.texture_v;
            }
        });

        if supervisor(|s| s.is_vertex_buffer_disabled()) == FALSE {
            let stride = std::mem::size_of::<RenderVertexInfo>() as u32;
            let buffer = supervisor(|s| {
                s.d3d_device.create_vertex_buffer(
                    std::mem::size_of::<[RenderVertexInfo; 4]>() as u32,
                    0,
                    D3DFVF_TEX1 | D3DFVF_XYZ,
                    D3DPOOL_MANAGED,
                )
            });
            self.vertex_buffer = buffer;
            if let Some(buf) = self.vertex_buffer.as_deref() {
                // TODO(port): real Lock / memcpy / Unlock. The CPU-side copy
                // above is already in `vertex_buffer_contents`.
                supervisor(|s| {
                    let _ = s.d3d_device.lock_vertex_buffer(Some(buf));
                    s.d3d_device.unlock_vertex_buffer(Some(buf));
                    s.d3d_device.set_stream_source(0, Some(buf), stride);
                });
            }
        }
    }

    pub fn create_empty_texture(
        &mut self,
        texture_id: i32,
        width: u32,
        height: u32,
        texture_format: i32,
    ) -> ZunResult {
        let index = match valid_texture_index(texture_id) {
            Some(idx) => idx,
            None => return ZunResult::ZunError,
        };
        self.unload_texture(texture_id);
        supervisor(|s| s.d3d_device.create_texture_calls += 1);
        let data = vec![
            0u8;
            (width as usize)
                .saturating_mul(height as usize)
                .saturating_mul(4)
        ];
        self.textures[index] = Some(Box::new(D3dTexture8Shim {
            format: texture_format_d3d8_mapping(texture_format),
            width,
            height,
            data,
            generation: next_texture_gen(),
        }));
        ZunResult::ZunSuccess
    }

    fn apply_color_key(pixels: &mut [u8], color_key: D3DCOLOR) {
        if color_key == 0 {
            return;
        }
        let kr = ((color_key >> 16) & 0xff) as u8;
        let kg = ((color_key >> 8) & 0xff) as u8;
        let kb = (color_key & 0xff) as u8;
        for px in pixels.as_chunks_mut::<4>().0 {
            if px[0] == kr && px[1] == kg && px[2] == kb {
                px[0] = 0;
                px[1] = 0;
                px[2] = 0;
                px[3] = 0;
            }
        }
    }

    pub fn load_texture(
        &mut self,
        texture_id: i32,
        texture_name: &str,
        texture_format: i32,
        color_key: D3DCOLOR,
    ) -> ZunResult {
        let index = match valid_texture_index(texture_id) {
            Some(idx) => idx,
            None => return ZunResult::ZunError,
        };
        self.unload_texture(texture_id);
        let data = match file_system::open_path(texture_name, FALSE) {
            Some(data) => data,
            None => return ZunResult::ZunError,
        };
        set_read_file_size(data.len() as i32);
        let decoded = decode_image_rgba(&data);
        if let Some(slot) = self.texture_files.get_mut(index) {
            *slot = Some(data);
        }

        let mut format = texture_format;
        if supervisor(|s| s.is_16bit_color_mode()) != FALSE {
            let mapped = texture_format_d3d8_mapping(format);
            if mapped == D3DFMT_A8R8G8B8 || mapped == D3DFMT_UNKNOWN {
                format = TextureFormat::TexFmtA4R4G4B4 as i32;
            } else if mapped == D3DFMT_R8G8B8 {
                format = TextureFormat::TexFmtR5G6B5 as i32;
            }
        }

        supervisor(|s| {
            s.d3d_device.create_texture_calls += 1;
        });
        let Some((pixel_width, pixel_height, mut pixels)) = decoded else {
            return ZunResult::ZunError;
        };
        Self::apply_color_key(&mut pixels, color_key);
        self.textures[index] = Some(Box::new(D3dTexture8Shim {
            format: texture_format_d3d8_mapping(format),
            width: pixel_width,
            height: pixel_height,
            data: pixels,
            generation: next_texture_gen(),
        }));
        ZunResult::ZunSuccess
    }

    pub fn load_texture_alpha_channel(
        &mut self,
        texture_id: i32,
        texture_name: &str,
        _texture_format: i32,
        color_key: D3DCOLOR,
    ) -> ZunResult {
        let data = match file_system::open_path(texture_name, FALSE) {
            Some(data) => data,
            None => return ZunResult::ZunError,
        };
        set_read_file_size(data.len() as i32);
        let index = match valid_texture_index(texture_id) {
            Some(idx) => idx,
            None => return ZunResult::ZunError,
        };
        let Some(dst) = self.textures[index].as_deref_mut() else {
            return ZunResult::ZunError;
        };
        let format = dst.format;
        if format != D3DFMT_A8R8G8B8 && format != D3DFMT_A4R4G4B4 && format != D3DFMT_A1R5G5B5 {
            fatal(TH_ERR_ANMMANAGER_UNK_TEX_FORMAT);
            return ZunResult::ZunError;
        }
        supervisor(|s| s.d3d_device.create_texture_calls += 1);
        let Some((alpha_w, alpha_h, mut alpha_pixels)) = decode_image_rgba(&data) else {
            return ZunResult::ZunError;
        };
        Self::apply_color_key(&mut alpha_pixels, color_key);
        let copy_w = (dst.width.min(alpha_w)) as usize;
        let copy_h = (dst.height.min(alpha_h)) as usize;
        for y in 0..copy_h {
            for x in 0..copy_w {
                let dst_idx = (y * dst.width as usize + x) * 4;
                let src_idx = (y * alpha_w as usize + x) * 4;
                if dst_idx + 3 < dst.data.len() && src_idx + 2 < alpha_pixels.len() {
                    // The C++ copies the source's blue channel into the
                    // destination alpha field, narrowed to that format's
                    // alpha width.
                    let blue = alpha_pixels[src_idx + 2];
                    dst.data[dst_idx + 3] = match format {
                        D3DFMT_A1R5G5B5 => u8::from(blue & 0x80 != 0) * 0xff,
                        D3DFMT_A4R4G4B4 => (blue & 0xf0) | (blue >> 4),
                        _ => blue,
                    };
                }
            }
        }
        dst.generation = next_texture_gen();
        ZunResult::ZunSuccess
    }

    pub fn unload_texture(&mut self, texture_id: i32) {
        let index = match valid_texture_index(texture_id) {
            Some(idx) => idx,
            None => return,
        };
        #[cfg(feature = "vulkan")]
        {
            UPLOADED_ANM_GENS.with(|cell| cell.borrow_mut()[index] = 0);
            crate::platform::unload_texture(crate::platform::TextureKey::Anm(texture_id));
        }
        self.textures[index] = None;
        if let Some(slot) = self.texture_files.get_mut(index) {
            *slot = None;
        }
    }

    // ---- Archive handling -------------------------------------------------

    pub fn load_anm(&mut self, anm_slot: i32, path: &str, id_offset: i32) -> ZunResult {
        let slot = match valid_file_index(anm_slot) {
            Some(idx) => idx,
            None => return ZunResult::ZunError,
        };
        self.unload_anm(anm_slot);
        let data = match file_system::open_path(path, FALSE) {
            Some(data) => data,
            None => {
                fatal_fmt(TH_ERR_ANMMANAGER_SPRITE_CORRUPTED, &[&path]);
                return ZunResult::ZunError;
            }
        };
        set_read_file_size(data.len() as i32);
        let mut header = match parse_anm_header(&data) {
            Some(h) => h,
            None => {
                fatal_fmt(TH_ERR_ANMMANAGER_SPRITE_CORRUPTED, &[&path]);
                return ZunResult::ZunError;
            }
        };
        header.texture_id = anm_slot as u32;
        header.id_offset = id_offset as u32;

        let texture_path = read_cstr_at(&data, header.texture_path_offset).unwrap_or_default();
        if texture_path.as_bytes().first() == Some(&b'@') {
            let _ = self.create_empty_texture(
                header.texture_id as i32,
                header.width as u32,
                header.height as u32,
                header.format as i32,
            );
        } else if self
            .load_texture(
                header.texture_id as i32,
                &texture_path,
                header.format as i32,
                header.color_key,
            )
            .is_error()
        {
            fatal_fmt(TH_ERR_ANMMANAGER_TEXTURE_CORRUPTED, &[&texture_path]);
            return ZunResult::ZunError;
        }

        if header.alpha_texture_path_offset != 0 {
            let alpha_path =
                read_cstr_at(&data, header.alpha_texture_path_offset).unwrap_or_default();
            if self
                .load_texture_alpha_channel(
                    header.texture_id as i32,
                    &alpha_path,
                    header.format as i32,
                    header.color_key,
                )
                .is_error()
            {
                fatal_fmt(TH_ERR_ANMMANAGER_TEXTURE_CORRUPTED, &[&alpha_path]);
                return ZunResult::ZunError;
            }
        }

        for i in 0..header.num_sprites as usize {
            let offset = match sprite_offset(&data, i) {
                Some(v) => v as usize,
                None => break,
            };
            let sprite = match parse_anm_sprite(&data, offset) {
                Some(s) => s,
                None => break,
            };
            let loaded = AnmLoadedSprite {
                texture_id: header.texture_id as i32,
                bounds: FloatRect {
                    left: sprite.position.x,
                    top: sprite.position.y,
                    right: sprite.position.x + sprite.size.x,
                    bottom: sprite.position.y + sprite.size.y,
                },
                texture_width: header.width as f32,
                texture_height: header.height as f32,
                ..Default::default()
            };
            self.load_sprite(sprite.id.wrapping_add(id_offset as u32), &loaded);
        }

        for i in 0..header.num_scripts as usize {
            let script_id_offset = match sprite_offset(&data, header.num_sprites as usize + i * 2) {
                Some(v) => v,
                None => break,
            };
            let instruction_offset =
                match sprite_offset(&data, header.num_sprites as usize + i * 2 + 1) {
                    Some(v) => v as usize,
                    None => break,
                };
            let id = script_id_offset as i32 + id_offset;
            if let Some(index) = valid_script_index(id) {
                self.scripts[index] = if instruction_offset + AnmRawInstr::HEADER_SIZE <= data.len() {
                    encode_instr_ref(slot, instruction_offset)
                } else {
                    0
                };
                self.id_offsets_by_script[index] = id_offset;
            }
        }

        self.anm_files[slot] = Some(data);
        self.id_offsets_by_file[slot] = id_offset as u32;
        ZunResult::ZunSuccess
    }

    pub fn unload_anm(&mut self, anm_slot: i32) {
        let slot = match valid_file_index(anm_slot) {
            Some(idx) => idx,
            None => return,
        };
        let Some(data) = self.anm_files[slot].take() else {
            return;
        };
        let id_offset = self.id_offsets_by_file[slot] as i32;
        let Some(header) = parse_anm_header(&data) else {
            return;
        };
        let num_sprites = header.num_sprites;
        let num_scripts = header.num_scripts;

        for i in 0..num_sprites as usize {
            let offset = match sprite_offset(&data, i) {
                Some(v) => v as usize,
                None => break,
            };
            let Some(sprite_id) = read_i32_at(&data, offset) else {
                break;
            };
            let id = sprite_id + id_offset;
            if let Some(index) = valid_sprite_index(id) {
                self.sprites[index] = AnmLoadedSprite::default();
                self.sprites[index].texture_id = NO_TEXTURE;
            }
        }

        for i in 0..num_scripts as usize {
            let script_id = match sprite_offset(&data, num_sprites as usize + i * 2) {
                Some(v) => v as i32,
                None => break,
            };
            let id = script_id + id_offset;
            if let Some(index) = valid_script_index(id) {
                self.scripts[index] = 0;
                self.id_offsets_by_script[index] = 0;
            }
        }
        self.id_offsets_by_file[slot] = 0;

        self.unload_texture(anm_slot);
        self.clear_blend_mode();
        self.clear_color_op();
        self.clear_vertex_shader();
        self.clear_texture();
    }

    pub fn load_sprite(&mut self, sprite_id: u32, sprite: &AnmLoadedSprite) {
        let index = match valid_sprite_index(sprite_id as i32) {
            Some(idx) => idx,
            None => return,
        };
        self.sprites[index] = *sprite;
        self.sprites[index].unique_id = self.sprite_count;
        self.sprite_count += 1;

        let s = &mut self.sprites[index];
        let texture_width = s.texture_width;
        let texture_height = s.texture_height;
        s.uv.left = s.bounds.left / texture_width;
        s.uv.right = s.bounds.right / texture_width;
        s.uv.top = s.bounds.top / texture_height;
        s.uv.bottom = s.bounds.bottom / texture_height;
        s.width = s.bounds.right - s.bounds.left;
        s.height = s.bounds.bottom - s.bounds.top;
    }

    pub fn set_sprite(&mut self, vm: &mut AnmVm, sprite_id: i32) -> ZunResult {
        let index = match valid_sprite_index(sprite_id) {
            Some(idx) => idx,
            None => return ZunResult::ZunError,
        };
        if !is_valid_texture_id(self.sprites[index].texture_id) {
            return ZunResult::ZunError;
        }
        vm.sprite_id = sprite_id as i16;
        vm.sprite = index + 1;
        vm.matrix = D3DXMATRIX::identity();
        vm.matrix.m[0][0] = self.sprites[index].width / self.sprites[index].texture_width;
        vm.matrix.m[1][1] = self.sprites[index].height / self.sprites[index].texture_height;
        ZunResult::ZunSuccess
    }

    pub fn set_and_execute_script(&mut self, vm: &mut AnmVm, script: usize) {
        vm.flags.set_flip(AnmVmMirror::AnmVmMirrorNone);
        vm.initialize();
        vm.script = script;
        vm.current_instruction = script;
        vm.script_time.set_current(0);
        vm.flags.set_is_visible(false);
        if script != 0 {
            let _ = self.run_anm(vm);
        }
    }

    // ---- Render state / drawing -------------------------------------------

    pub fn set_render_state_for_vm(&mut self, vm: &AnmVm) {
        let blend = vm.flags.blend_mode() as i32;
        if signed(self.current_blend_mode) != blend {
            self.current_blend_mode = as_state_byte(blend);
            let value = if blend == crate::game::AnmBlendMode::AnmBlendModeNormal as i32 {
                D3DBLEND_INVSRCALPHA
            } else {
                D3DBLEND_ONE
            };
            supervisor(|s| s.d3d_device.set_render_state(D3DRS_DESTBLEND, value));
        }

        let color_op = vm.flags.color_op() as i32;
        let compositing = supervisor(|s| {
            s.is_hardware_blending_disabled() == FALSE && s.is_color_compositing_disabled() == FALSE
        });
        if compositing && signed(self.current_color_op) != color_op {
            self.current_color_op = as_state_byte(color_op);
            let value = if color_op == crate::game::AnmColorOp::AnmColorOpModulate as i32 {
                D3DTOP_MODULATE
            } else {
                D3DTOP_ADD
            };
            supervisor(|s| {
                s.d3d_device
                    .set_texture_stage_state(0, D3DTSS_COLOROP, value)
            });
        }

        if supervisor(|s| s.is_vertex_buffer_disabled()) == FALSE {
            if self.current_texture_factor != vm.color {
                self.current_texture_factor = vm.color;
                supervisor(|s| {
                    s.d3d_device
                        .set_render_state(D3DRS_TEXTUREFACTOR, self.current_texture_factor);
                });
            }
        } else {
            // TODO(port): write into the no-vertex-buffer draw arrays.
            draw_state(|state| {
                for v in &mut state.quads_to_draw_no_vertex_buf {
                    v.diffuse = vm.color;
                }
                for v in &mut state.primitives_to_draw_unknown {
                    v.diffuse = vm.color;
                }
            });
        }

        let z_write = vm.flags.z_write_state() as i32;
        if supervisor(|s| s.is_depth_test_disabled()) == FALSE
            && signed(self.current_z_write_disable) != z_write
        {
            self.current_z_write_disable = as_state_byte(z_write);
            let value = if z_write == AnmZWriteState::AnmZWriteStateOn as i32 {
                TRUE as u32
            } else {
                FALSE as u32
            };
            supervisor(|s| s.d3d_device.set_render_state(D3DRS_ZWRITEENABLE, value));
        }
    }

    /// `DrawSprite`, with the two original vertex-rounding modes.
    pub fn draw_sprite(&mut self, vm: &AnmVm, round_vertices: BOOL) -> ZunResult {
        if round_vertices != FALSE {
            draw_state(|state| {
                let v = &mut state.primitives_to_draw_vertex_buf;
                let x0 = rintf(v[0].position.x) - 0.5;
                let x1 = rintf(v[1].position.x) - 0.5;
                let y0 = rintf(v[0].position.y) - 0.5;
                let y2 = rintf(v[2].position.y) - 0.5;
                v[0].position.x = x0;
                v[2].position.x = x0;
                v[1].position.x = x1;
                v[3].position.x = x1;
                v[0].position.y = y0;
                v[1].position.y = y0;
                v[2].position.y = y2;
                v[3].position.y = y2;
            });
        }
        let z = vm.pos.z;
        draw_state(|state| {
            for v in &mut state.primitives_to_draw_vertex_buf {
                v.position.z = z;
            }
        });

        if self.current_sprite != vm.sprite {
            self.current_sprite = vm.sprite;
            let (uv_left, uv_right, uv_top, uv_bottom, texture_id) =
                self.sprite_for(vm).map_or((0.0, 0.0, 0.0, 0.0, NO_TEXTURE), |s| {
                    (
                        s.uv.left + vm.uv_scroll.x,
                        s.uv.right + vm.uv_scroll.x,
                        s.uv.top + vm.uv_scroll.y,
                        s.uv.bottom + vm.uv_scroll.y,
                        s.texture_id,
                    )
                });
            draw_state(|state| {
                let v = &mut state.primitives_to_draw_vertex_buf;
                v[0].texture_u = uv_left;
                v[2].texture_u = uv_left;
                v[1].texture_u = uv_right;
                v[3].texture_u = uv_right;
                v[0].texture_v = uv_top;
                v[1].texture_v = uv_top;
                v[2].texture_v = uv_bottom;
                v[3].texture_v = uv_bottom;
            });
            let texture = valid_texture_index(texture_id)
                .and_then(|index| self.textures[index].as_deref())
                .map_or(ptr::null_mut(), |t| t as *const D3dTexture8Shim as *mut D3dTexture8Shim);
            if self.current_texture != texture {
                self.current_texture = texture;
                supervisor(|s| s.d3d_device.set_texture(0, texture));
            }
        }

        // BUILT_SINCE(101): the vertex shader is set every draw, not only when
        // the sprite changes (see the #if in the original).
        if signed(self.current_vertex_shader)
            != crate::game::AnmVertexShader::AnmVertexShaderSpriteVertex as i32
        {
            let fvf = if supervisor(|s| s.is_vertex_buffer_disabled()) == FALSE {
                D3DFVF_TEX1 | D3DFVF_XYZRHW
            } else {
                D3DFVF_TEX1 | D3DFVF_DIFFUSE | D3DFVF_XYZRHW
            };
            supervisor(|s| s.d3d_device.set_vertex_shader(fvf));
            self.current_vertex_shader =
                as_state_byte(crate::game::AnmVertexShader::AnmVertexShaderSpriteVertex as i32);
        }
        self.set_render_state_for_vm(vm);

        if supervisor(|s| s.is_vertex_buffer_disabled()) == FALSE {
            let vertices =
                draw_state(|state| state.primitives_to_draw_vertex_buf.as_ptr() as *const c_void);
            supervisor(|s| {
                s.d3d_device.draw_primitive_up(
                    D3DPT_TRIANGLESTRIP,
                    2,
                    vertices,
                    std::mem::size_of::<VertexTex1Xyzrwh>() as u32,
                );
            });
        } else {
            let (uv_left, uv_right, uv_top, uv_bottom) =
                self.sprite_for(vm).map_or((0.0, 0.0, 0.0, 0.0), |s| {
                    (
                        s.uv.left + vm.uv_scroll.x,
                        s.uv.right + vm.uv_scroll.x,
                        s.uv.top + vm.uv_scroll.y,
                        s.uv.bottom + vm.uv_scroll.y,
                    )
                });
            draw_state(|state| {
                let src = &state.primitives_to_draw_vertex_buf;
                let dst = &mut state.quads_to_draw_no_vertex_buf;
                for i in 0..4 {
                    dst[i].position.x = src[i].position.x;
                    dst[i].position.y = src[i].position.y;
                    dst[i].position.z = src[i].position.z;
                }
                dst[0].texture_u = uv_left;
                dst[2].texture_u = uv_left;
                dst[1].texture_u = uv_right;
                dst[3].texture_u = uv_right;
                dst[0].texture_v = uv_top;
                dst[1].texture_v = uv_top;
                dst[2].texture_v = uv_bottom;
                dst[3].texture_v = uv_bottom;
            });
            let vertices =
                draw_state(|state| state.quads_to_draw_no_vertex_buf.as_ptr() as *const c_void);
            supervisor(|s| {
                s.d3d_device.draw_primitive_up(
                    D3DPT_TRIANGLESTRIP,
                    2,
                    vertices,
                    std::mem::size_of::<VertexTex1DiffuseXyzrwh>() as u32,
                );
            });
        }
        #[cfg(feature = "vulkan")]
        self.emit_2d_quad(vm, round_vertices != FALSE);
        ZunResult::ZunSuccess
    }

    #[cfg(feature = "vulkan")]
    fn sync_anm_texture(&self, texture_id: i32) -> crate::platform::TextureKey {
        if let Some(index) = valid_texture_index(texture_id)
            && let Some(tex) = self.textures[index].as_deref()
                && tex.width > 0 && tex.height > 0 && !tex.data.is_empty() {
                    let key = crate::platform::TextureKey::Anm(texture_id);
                    let cached_gen = UPLOADED_ANM_GENS.with(|cell| cell.borrow()[index]);
                    if cached_gen != tex.generation {
                        if !crate::platform::has_texture_gen(key, tex.generation) {
                            crate::platform::sync_texture(
                                key,
                                tex.generation,
                                tex.width,
                                tex.height,
                                &tex.data,
                            );
                        }
                        UPLOADED_ANM_GENS.with(|cell| cell.borrow_mut()[index] = tex.generation);
                    }
                    return key;
                }
        crate::platform::TextureKey::SolidWhite
    }

    #[cfg(feature = "vulkan")]
    fn sync_surface_texture(
        &self,
        surface_idx: i32,
    ) -> Option<(u32, u32, crate::platform::TextureKey)> {
        let index = valid_surface_index(surface_idx)?;
        let surf = self.surfaces[index].as_deref()?;
        if surf.width == 0 || surf.height == 0 || surf.data.is_empty() {
            return None;
        }
        let key = crate::platform::TextureKey::Surface(surface_idx);
        let cached_gen = UPLOADED_SURF_GENS.with(|cell| cell.borrow()[index]);
        if cached_gen != surf.generation {
            if !crate::platform::has_texture_gen(key, surf.generation) {
                crate::platform::sync_texture(
                    key,
                    surf.generation,
                    surf.width,
                    surf.height,
                    &surf.data,
                );
            }
            UPLOADED_SURF_GENS.with(|cell| cell.borrow_mut()[index] = surf.generation);
        }
        Some((surf.width, surf.height, key))
    }

    #[cfg(feature = "vulkan")]
    fn emit_2d_quad(&self, vm: &AnmVm, add_half_pixel: bool) {
        let sp_opt = self.sprite_for(vm);
        let texture_id = sp_opt.map_or(NO_TEXTURE, |s| s.texture_id);
        let texture = self.sync_anm_texture(texture_id);
        let color = crate::platform::decode_argb(vm.color);
        let color_op_add =
            if signed(self.current_color_op) == crate::game::AnmColorOp::AnmColorOpAdd as i32 {
                1.0
            } else {
                0.0
            };
        let additive = signed(self.current_blend_mode)
            == crate::game::AnmBlendMode::AnmBlendModeAdditive as i32;
        let depth_disabled = supervisor(|s| s.is_depth_test_disabled()) != FALSE;
        let z_write = !depth_disabled
            && signed(self.current_z_write_disable) == AnmZWriteState::AnmZWriteStateOn as i32;
        let z_test = !depth_disabled && crate::platform::current_z_test();
        let viewport = crate::platform::current_viewport();
        let half_px = if add_half_pixel { 0.5 } else { 0.0 };

        let uv_clamp = if let Some(sp) = sp_opt.filter(|_| vm.uv_scroll.x == 0.0 && vm.uv_scroll.y == 0.0) {
            let (u_min, u_max) = if sp.texture_width > 0.0
                && sp.width < sp.texture_width
                && (sp.uv.right - sp.uv.left).abs() > 1.0 / sp.texture_width
            {
                let half = 0.5 / sp.texture_width;
                (
                    sp.uv.left.min(sp.uv.right) + half,
                    sp.uv.left.max(sp.uv.right) - half,
                )
            } else {
                (f32::NEG_INFINITY, f32::INFINITY)
            };
            let (v_min, v_max) = if sp.texture_height > 0.0
                && sp.height < sp.texture_height
                && (sp.uv.bottom - sp.uv.top).abs() > 1.0 / sp.texture_height
            {
                let half = 0.5 / sp.texture_height;
                (
                    sp.uv.top.min(sp.uv.bottom) + half,
                    sp.uv.top.max(sp.uv.bottom) - half,
                )
            } else {
                (f32::NEG_INFINITY, f32::INFINITY)
            };
            Some((u_min, u_max, v_min, v_max))
        } else {
            None
        };

        let vertices = draw_state(|state| {
            let mut out = [crate::platform::GpuVertex::default(); 4];
            for (dst, src) in out
                .iter_mut()
                .zip(state.primitives_to_draw_vertex_buf.iter())
            {
                let (u, v) = if let Some((u_min, u_max, v_min, v_max)) = uv_clamp {
                    (
                        src.texture_u.clamp(u_min, u_max),
                        src.texture_v.clamp(v_min, v_max),
                    )
                } else {
                    (src.texture_u, src.texture_v)
                };
                *dst = crate::platform::GpuVertex {
                    clip_pos: [
                        (src.position.x + half_px) / 320.0 - 1.0,
                        1.0 - (src.position.y + half_px) / 240.0,
                        src.position.z.clamp(0.0, 1.0),
                        1.0,
                    ],
                    uv: [u, v],
                    color,
                    fog_color_op: [0.0, 0.0, 0.0, color_op_add],
                    fog_factor: 1.0,
                    _pad: 0.0,
                };
            }
            out
        });

        crate::platform::queue_quad(crate::platform::DrawQuad {
            vertices,
            texture,
            pipeline: crate::platform::PipelineKey {
                additive,
                z_write,
                z_test,
            },
            is_3d: false,
            viewport,
        });
    }

    #[cfg(feature = "vulkan")]
    fn emit_3d_quad(&self, vm: &AnmVm, world: &D3DXMATRIX) {
        let sp_opt = self.sprite_for(vm);
        let texture_id = sp_opt.map_or(NO_TEXTURE, |s| s.texture_id);
        let texture = self.sync_anm_texture(texture_id);
        let tex_mat = if let Some(sp) = sp_opt {
            let mut m = vm.matrix;
            m.m[2][0] = sp.uv.left + vm.uv_scroll.x;
            m.m[2][1] = sp.uv.top + vm.uv_scroll.y;
            // Inset atlas sub-sprites by half a texel when not UV-scrolling
            // so linear filtering at scaled resolutions never bleeds
            // adjacent atlas cells (e.g. Power/Point items in etama3.png).
            if vm.uv_scroll.x == 0.0 && vm.uv_scroll.y == 0.0 {
                if sp.texture_width > 0.0 && sp.width < sp.texture_width {
                    let half_u = 0.5 / sp.texture_width;
                    if m.m[0][0].abs() > 2.0 * half_u {
                        let s = m.m[0][0].signum();
                        m.m[2][0] += half_u * s;
                        m.m[0][0] -= 2.0 * half_u * s;
                    }
                }
                if sp.texture_height > 0.0 && sp.height < sp.texture_height {
                    let half_v = 0.5 / sp.texture_height;
                    if m.m[1][1].abs() > 2.0 * half_v {
                        let s = m.m[1][1].signum();
                        m.m[2][1] += half_v * s;
                        m.m[1][1] -= 2.0 * half_v * s;
                    }
                }
            }
            m
        } else {
            vm.matrix
        };
        let (view, proj, fog_disabled) = view_projection_and_fog();
        let world_view = crate::compat::d3dx_matrix_multiply(world, &view);
        let (fog_enabled, fog_color, fog_start, fog_end) = crate::platform::current_fog();
        let apply_fog = fog_enabled && !fog_disabled && fog_end > fog_start;
        let color = crate::platform::decode_argb(vm.color);
        let color_op_add =
            if signed(self.current_color_op) == crate::game::AnmColorOp::AnmColorOpAdd as i32 {
                1.0
            } else {
                0.0
            };
        let additive = signed(self.current_blend_mode)
            == crate::game::AnmBlendMode::AnmBlendModeAdditive as i32;
        let depth_disabled = supervisor(|s| s.is_depth_test_disabled()) != FALSE;
        let z_write = !depth_disabled
            && signed(self.current_z_write_disable) == AnmZWriteState::AnmZWriteStateOn as i32;
        let z_test = !depth_disabled && crate::platform::current_z_test();
        let viewport = crate::platform::current_viewport();

        let mul_vec4 = |v: [f32; 4], m: &D3DXMATRIX| -> [f32; 4] {
            [
                v[0] * m.m[0][0] + v[1] * m.m[1][0] + v[2] * m.m[2][0] + v[3] * m.m[3][0],
                v[0] * m.m[0][1] + v[1] * m.m[1][1] + v[2] * m.m[2][1] + v[3] * m.m[3][1],
                v[0] * m.m[0][2] + v[1] * m.m[1][2] + v[2] * m.m[2][2] + v[3] * m.m[3][2],
                v[0] * m.m[0][3] + v[1] * m.m[1][3] + v[2] * m.m[2][3] + v[3] * m.m[3][3],
            ]
        };

        let mut vertices = [crate::platform::GpuVertex::default(); 4];
        for (dst, src) in vertices.iter_mut().zip(self.vertex_buffer_contents.iter()) {
            let view_pos = mul_vec4(
                [src.position.x, src.position.y, src.position.z, 1.0],
                &world_view,
            );
            let clip_pos = mul_vec4(view_pos, &proj);
            let u =
                src.texture_u * tex_mat.m[0][0] + src.texture_v * tex_mat.m[1][0] + tex_mat.m[2][0];
            let v =
                src.texture_u * tex_mat.m[0][1] + src.texture_v * tex_mat.m[1][1] + tex_mat.m[2][1];
            let fog_factor = if apply_fog {
                ((fog_end - view_pos[2]) / (fog_end - fog_start)).clamp(0.0, 1.0)
            } else {
                1.0
            };
            *dst = crate::platform::GpuVertex {
                clip_pos,
                uv: [u, v],
                color,
                fog_color_op: [fog_color[0], fog_color[1], fog_color[2], color_op_add],
                fog_factor,
                _pad: 0.0,
            };
        }

        crate::platform::queue_quad(crate::platform::DrawQuad {
            vertices,
            texture,
            pipeline: crate::platform::PipelineKey {
                additive,
                z_write,
                z_test,
            },
            is_3d: true,
            viewport,
        });
    }

    #[cfg(feature = "vulkan")]
    #[allow(clippy::too_many_arguments)]
    fn emit_surface_quad(
        &self,
        surface_idx: i32,
        src_x: i32,
        src_y: i32,
        width: i32,
        height: i32,
        dst_x: i32,
        dst_y: i32,
    ) {
        let Some((tex_w, tex_h, texture)) = self.sync_surface_texture(surface_idx) else {
            return;
        };
        let w = width.max(0) as f32;
        let h = height.max(0) as f32;
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let u0 = src_x as f32 / tex_w as f32;
        let v0 = src_y as f32 / tex_h as f32;
        let u1 = (src_x as f32 + w) / tex_w as f32;
        let v1 = (src_y as f32 + h) / tex_h as f32;
        let x0 = dst_x as f32 / 320.0 - 1.0;
        let x1 = (dst_x as f32 + w) / 320.0 - 1.0;
        let y0 = 1.0 - dst_y as f32 / 240.0;
        let y1 = 1.0 - (dst_y as f32 + h) / 240.0;
        let make_v = |x: f32, y: f32, u: f32, v: f32| crate::platform::GpuVertex {
            clip_pos: [x, y, 0.0, 1.0],
            uv: [u, v],
            color: [1.0, 1.0, 1.0, 1.0],
            fog_color_op: [0.0, 0.0, 0.0, 0.0],
            fog_factor: 1.0,
            _pad: 0.0,
        };
        crate::platform::queue_quad(crate::platform::DrawQuad {
            vertices: [
                make_v(x0, y0, u0, v0),
                make_v(x1, y0, u1, v0),
                make_v(x0, y1, u0, v1),
                make_v(x1, y1, u1, v1),
            ],
            texture,
            pipeline: crate::platform::PipelineKey {
                additive: false,
                z_write: false,
                z_test: false,
            },
            is_3d: false,
            viewport: crate::platform::current_viewport(),
        });
    }

    fn draw_visibility_checks(&self, vm: &AnmVm) -> ZunResult {
        if vm.is_visible() == FALSE || !vm.flags.is_visible_override() {
            return ZunResult::ZunError;
        }
        // BUILT_SINCE(102)
        if built_since(crate::core::BUILD_ORDER_102) && vm.color == crate::core::COLOR_NONE {
            return ZunResult::ZunError;
        }
        ZunResult::ZunSuccess
    }

    pub fn draw_2d(&mut self, vm: &AnmVm) -> ZunResult {
        if self.draw_visibility_checks(vm).is_error() {
            return ZunResult::ZunError;
        }
        let half_width = sprite_size(self, vm).0 * vm.scale_x / 2.0;
        let half_height = sprite_size(self, vm).1 * vm.scale_y / 2.0;
        let (left, right, top, bottom) = sprite_bounds(
            vm.pos.x,
            vm.pos.y,
            half_width,
            half_height,
            vm.flags.anchor(),
        );
        draw_state(|state| {
            let v = &mut state.primitives_to_draw_vertex_buf;
            v[0].position.x = left;
            v[2].position.x = left;
            v[1].position.x = right;
            v[3].position.x = right;
            v[0].position.y = top;
            v[1].position.y = top;
            v[2].position.y = bottom;
            v[3].position.y = bottom;
        });
        self.draw_sprite(vm, RENDER_VERTICES_ROUND_INPUTS)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn translate_rotation(
        &self,
        coord: &mut D3DXVECTOR3,
        x: f32,
        y: f32,
        sine: f32,
        cosine: f32,
        x_offset: f32,
        y_offset: f32,
    ) {
        coord.x = x * cosine + y * sine + x_offset;
        coord.y = -x * sine + y * cosine + y_offset;
    }

    pub fn draw_2d_rotated(&mut self, vm: &AnmVm) -> ZunResult {
        if vm.rotation.z == 0.0 {
            return self.draw_2d(vm);
        }
        if self.draw_visibility_checks(vm).is_error() {
            return ZunResult::ZunError;
        }
        let rotation = vm.rotation.z;
        let (mut sine, mut cosine) = (0.0, 0.0);
        crate::core::fsincos_wrapper(&mut sine, &mut cosine, rotation);
        let x = rintf(vm.pos.x);
        let y = rintf(vm.pos.y);
        let half_width = rintf(sprite_size(self, vm).0 * vm.scale_x / 2.0);
        let half_height = rintf(sprite_size(self, vm).1 * vm.scale_y / 2.0);
        for (i, (px, py)) in [
            (-half_width - 0.5, -half_height - 0.5),
            (half_width - 0.5, -half_height - 0.5),
            (-half_width - 0.5, half_height - 0.5),
            (half_width - 0.5, half_height - 0.5),
        ]
        .iter()
        .enumerate()
        {
            let mut coord = D3DXVECTOR3::default();
            self.translate_rotation(&mut coord, *px, *py, sine, cosine, x, y);
            let z = vm.pos.z;
            coord.z = z;
            draw_state(|state| state.primitives_to_draw_vertex_buf[i].position = coord);
        }
        if (vm.flags.anchor() as u32 & AnmVmAnchor::AnmVmAnchorLeft as u32) != 0 {
            draw_state(|state| {
                for v in &mut state.primitives_to_draw_vertex_buf {
                    v.position.x += half_width;
                }
            });
        }
        if (vm.flags.anchor() as u32 & AnmVmAnchor::AnmVmAnchorTop as u32) != 0 {
            draw_state(|state| {
                for v in &mut state.primitives_to_draw_vertex_buf {
                    v.position.y += half_height;
                }
            });
        }
        self.draw_sprite(vm, RENDER_VERTICES_DEFAULT)
    }

    pub fn draw_2d_smooth(&mut self, vm: &AnmVm) -> ZunResult {
        if self.draw_visibility_checks(vm).is_error() {
            return ZunResult::ZunError;
        }
        let half_width = sprite_size(self, vm).0 * vm.scale_x / 2.0;
        let half_height = sprite_size(self, vm).1 * vm.scale_y / 2.0;
        let (left, right, top, bottom) = sprite_bounds(
            vm.pos.x,
            vm.pos.y,
            half_width,
            half_height,
            vm.flags.anchor(),
        );
        draw_state(|state| {
            let v = &mut state.primitives_to_draw_vertex_buf;
            v[0].position.x = left;
            v[2].position.x = left;
            v[1].position.x = right;
            v[3].position.x = right;
            v[0].position.y = top;
            v[1].position.y = top;
            v[2].position.y = bottom;
            v[3].position.y = bottom;
        });
        self.draw_sprite(vm, RENDER_VERTICES_DEFAULT)
    }

    fn set_sprite_transform(&mut self, vm: &AnmVm) {
        let uv_scroll = vm.uv_scroll;
        let sp_opt = self.sprite_for(vm);
        let texture_id = sp_opt.map_or(NO_TEXTURE, |s| s.texture_id);
        let texture_matrix = if let Some(sp) = sp_opt {
            let mut m = vm.matrix;
            m.m[2][0] = sp.uv.left + uv_scroll.x;
            m.m[2][1] = sp.uv.top + uv_scroll.y;
            m
        } else {
            vm.matrix
        };
        supervisor(|s| s.d3d_device.set_transform(D3DTS_TEXTURE0, &texture_matrix));
        let texture = valid_texture_index(texture_id)
            .and_then(|index| self.textures[index].as_deref())
            .map_or(ptr::null_mut(), |t| t as *const D3dTexture8Shim as *mut D3dTexture8Shim);
        if self.current_texture != texture {
            self.current_texture = texture;
            supervisor(|s| s.d3d_device.set_texture(0, texture));
        }
    }

    fn set_render_vertex_info_shader(&mut self) {
        if signed(self.current_vertex_shader)
            != crate::game::AnmVertexShader::AnmVertexShaderRenderVertexInfo as i32
        {
            if supervisor(|s| s.is_vertex_buffer_disabled()) == FALSE {
                supervisor(|s| {
                    s.d3d_device.set_vertex_shader(D3DFVF_TEX1 | D3DFVF_XYZ);
                    let buffer = self.vertex_buffer.as_deref();
                    s.d3d_device.set_stream_source(
                        0,
                        buffer,
                        std::mem::size_of::<RenderVertexInfo>() as u32,
                    );
                });
            } else {
                supervisor(|s| {
                    s.d3d_device
                        .set_vertex_shader(D3DFVF_TEX1 | D3DFVF_DIFFUSE | D3DFVF_XYZ);
                });
            }
            self.current_vertex_shader =
                as_state_byte(crate::game::AnmVertexShader::AnmVertexShaderRenderVertexInfo as i32);
        }
    }

    fn draw_3d_primitive(&self) {
        if supervisor(|s| s.is_vertex_buffer_disabled()) == FALSE {
            supervisor(|s| s.d3d_device.draw_primitive(D3DPT_TRIANGLESTRIP, 0, 2));
        } else {
            let vertices =
                draw_state(|state| state.primitives_to_draw_unknown.as_ptr() as *const c_void);
            supervisor(|s| {
                s.d3d_device.draw_primitive_up(
                    D3DPT_TRIANGLESTRIP,
                    2,
                    vertices,
                    std::mem::size_of::<VertexTex1DiffuseXyz>() as u32,
                );
            });
        }
    }

    pub fn draw_3d_rotated(&mut self, vm: &AnmVm) -> ZunResult {
        if self.draw_visibility_checks(vm).is_error() {
            return ZunResult::ZunError;
        }
        let mut world = vm.matrix;
        world.m[0][0] *= vm.scale_x;
        world.m[1][1] *= -vm.scale_y;

        // NOTE: the comparisons being doubles is not a typo in the original.
        if vm.rotation.x != 0.0 {
            let r = crate::compat::d3dx_matrix_rotation_x(vm.rotation.x);
            world = crate::compat::d3dx_matrix_multiply(&world, &r);
        }
        if vm.rotation.y != 0.0 {
            let r = crate::compat::d3dx_matrix_rotation_y(vm.rotation.y);
            world = crate::compat::d3dx_matrix_multiply(&world, &r);
        }
        if vm.rotation.z != 0.0 {
            let r = crate::compat::d3dx_matrix_rotation_z(vm.rotation.z);
            world = crate::compat::d3dx_matrix_multiply(&world, &r);
        }

        let anchor = vm.flags.anchor();
        let sprite_width = sprite_size(self, vm).0;
        let sprite_height = sprite_size(self, vm).1;
        if (anchor as u32 & AnmVmAnchor::AnmVmAnchorLeft as u32) == 0 {
            world.m[3][0] = vm.pos.x;
        } else {
            world.m[3][0] = (sprite_width * vm.scale_x / 2.0).abs() + vm.pos.x;
        }
        if (anchor as u32 & AnmVmAnchor::AnmVmAnchorTop as u32) == 0 {
            world.m[3][1] = -vm.pos.y;
        } else {
            world.m[3][1] = -vm.pos.y - (sprite_height * vm.scale_y / 2.0).abs();
        }
        world.m[3][2] = vm.pos.z;
        supervisor(|s| s.d3d_device.set_transform(D3DTS_WORLD, &world));

        if self.current_sprite != vm.sprite {
            // TODO(port): the original has a known stale-UV bug here; the
            // shader change was moved out in 1.01 but the UV update was not.
            self.current_sprite = vm.sprite;
            self.set_sprite_transform(vm);
            // BUILT_SINCE(101): shader is set outside the sprite-change block.
        }
        self.set_render_vertex_info_shader();
        self.set_render_state_for_vm(vm);
        self.draw_3d_primitive();
        #[cfg(feature = "vulkan")]
        self.emit_3d_quad(vm, &world);
        ZunResult::ZunSuccess
    }

    pub fn draw_3d(&mut self, vm: &AnmVm) -> ZunResult {
        if self.draw_visibility_checks(vm).is_error() {
            return ZunResult::ZunError;
        }
        if vm.rotation.x != 0.0 || vm.rotation.y != 0.0 || vm.rotation.z != 0.0 {
            return self.draw_3d_rotated(vm);
        }
        if built_since(BUILD_ORDER_102) && vm.color == crate::core::COLOR_NONE {
            return ZunResult::ZunError;
        }
        let mut world = vm.matrix;
        world.m[3][0] = rintf(vm.pos.x) - 0.5;
        world.m[3][1] = -rintf(vm.pos.y) + 0.5;
        let anchor = vm.flags.anchor();
        let sprite_width = sprite_size(self, vm).0;
        let sprite_height = sprite_size(self, vm).1;
        if (anchor as u32 & AnmVmAnchor::AnmVmAnchorLeft as u32) != 0 {
            world.m[3][0] += sprite_width * vm.scale_x / 2.0;
        }
        if (anchor as u32 & AnmVmAnchor::AnmVmAnchorTop as u32) != 0 {
            world.m[3][1] -= sprite_height * vm.scale_y / 2.0;
        }
        world.m[3][2] = vm.pos.z;
        world.m[0][0] *= vm.scale_x;
        world.m[1][1] *= -vm.scale_y;
        supervisor(|s| s.d3d_device.set_transform(D3DTS_WORLD, &world));

        if self.current_sprite != vm.sprite {
            self.current_sprite = vm.sprite;
            self.set_sprite_transform(vm);
            self.set_render_vertex_info_shader();
        }
        self.set_render_state_for_vm(vm);
        self.draw_3d_primitive();
        #[cfg(feature = "vulkan")]
        self.emit_3d_quad(vm, &world);
        ZunResult::ZunSuccess
    }

    // ---- Script interpreter -----------------------------------------------

    /// `i32 RunAnm(AnmVm *vm)`; returns `SCRIPT_STOPPED` (1) or
    /// `SCRIPT_RUNNING` (0).
    pub fn run_anm(&mut self, vm: &mut AnmVm) -> i32 {
        if vm.current_instruction == 0 {
            return SCRIPT_STOPPED;
        }
        if vm.pending_interrupt != 0
            && !scan_interrupt(self, vm) {
                return self.finish_anm(vm);
            }

        loop {
            let cur = vm.current_instruction;
            let Some(instr_time) = self.raw_time(cur) else {
                return SCRIPT_STOPPED;
            };
            if instr_time > vm.script_time.current {
                break;
            }
            let opcode = match self.raw_opcode(cur).and_then(AnmOpcode::try_from_raw) {
                Some(op) => op,
                None => {
                    // Default case in the original switch: advance and continue.
                    vm.current_instruction = self.next_instruction(cur);
                    continue;
                }
            };

            match opcode {
                AnmOpcode::AnmOpcodeAnmDelete => {
                    vm.flags.set_is_visible(false);
                    vm.current_instruction = 0;
                    return SCRIPT_STOPPED;
                }
                AnmOpcode::AnmOpcodeAnmStatic => {
                    vm.current_instruction = 0;
                    return SCRIPT_STOPPED;
                }
                AnmOpcode::AnmOpcodeSetSprite => {
                    vm.flags.set_is_visible(true);
                    let id = self.arg_i32(cur, 0) + script_id_offset(self, vm);
                    let _ = self.set_sprite(vm, id);
                    vm.time_of_last_sprite_set = vm.script_time.current;
                }
                AnmOpcode::AnmOpcodeSpriteSetRand => {
                    vm.flags.set_is_visible(true);
                    let range = self.arg_u32(cur, 1) as u16;
                    let random = with_rng(|rng| rng.get_random_u16_in_range(range)) as i32;
                    let id = self.arg_i32(cur, 0) + random + script_id_offset(self, vm);
                    let _ = self.set_sprite(vm, id);
                    vm.time_of_last_sprite_set = vm.script_time.current;
                }
                AnmOpcode::AnmOpcodeScale => {
                    vm.scale_x = self.arg_f32(cur, 0);
                    vm.scale_y = self.arg_f32(cur, 1);
                }
                AnmOpcode::AnmOpcodeAlpha => {
                    vm.color = color_set_alpha(vm.color, (self.arg_i32(cur, 0) as u32) & 0xff);
                }
                AnmOpcode::AnmOpcodeColor => {
                    vm.color = color_combine_alpha(self.arg_i32(cur, 0) as u32, vm.color);
                }
                AnmOpcode::AnmOpcodeJump => {
                    vm.current_instruction = instruction_at(vm.script, self.arg_i32(cur, 0));
                    if let Some(time) = self.raw_time(vm.current_instruction) {
                        vm.script_time.current = time;
                    }
                    continue;
                }
                AnmOpcode::AnmOpcodeScaleFlipX => {
                    set_flip_bits(vm, AnmVmMirror::AnmVmMirrorX);
                    vm.scale_x *= -1.0;
                }
                AnmOpcode::AnmOpcodePositionMode => {
                    let mode = match crate::game::AnmPositionMode::try_from_raw(
                        self.arg_u32(cur, 0) & 1,
                    ) {
                        Some(mode) => mode,
                        None => crate::game::AnmPositionMode::AnmPositionModeUsePosition,
                    };
                    vm.flags.set_position_mode(mode);
                }
                AnmOpcode::AnmOpcodeScaleFlipY => {
                    set_flip_bits(vm, AnmVmMirror::AnmVmMirrorY);
                    vm.scale_y *= -1.0;
                }
                AnmOpcode::AnmOpcodeRotation => {
                    vm.rotation.x = self.arg_f32(cur, 0);
                    vm.rotation.y = self.arg_f32(cur, 1);
                    vm.rotation.z = self.arg_f32(cur, 2);
                }
                AnmOpcode::AnmOpcodeRotationSpeed => {
                    vm.angle_vel.x = self.arg_f32(cur, 0);
                    vm.angle_vel.y = self.arg_f32(cur, 1);
                    vm.angle_vel.z = self.arg_f32(cur, 2);
                }
                AnmOpcode::AnmOpcodeScaleSpeed => {
                    vm.scale_interp_final_x = self.arg_f32(cur, 0);
                    vm.scale_interp_final_y = self.arg_f32(cur, 1);
                    vm.scale_interp_duration = 0;
                }
                AnmOpcode::AnmOpcodeScaleInterpLinear => {
                    vm.scale_interp_final_x = self.arg_f32(cur, 0);
                    vm.scale_interp_final_y = self.arg_f32(cur, 1);
                    vm.scale_interp_duration = self.arg_u16(cur, 4) as i16;
                    vm.scale_interp_time.set_current(0);
                    vm.scale_interp_initial_x = vm.scale_x;
                    vm.scale_interp_initial_y = vm.scale_y;
                }
                AnmOpcode::AnmOpcodeAlphaInterpLinear => {
                    vm.color_interp_initial = vm.color;
                    vm.color_interp_final = color_set_alpha(vm.color, self.arg_u32(cur, 0) & 0xff);
                    vm.color_interp_duration = self.arg_u32(cur, 1) as i16;
                    vm.color_interp_time.set_current(0);
                }
                AnmOpcode::AnmOpcodeBlendModeAdditive => {
                    vm.flags.set_blend_mode_bit(true);
                }
                AnmOpcode::AnmOpcodeBlendModeNormal => {
                    vm.flags.set_blend_mode_bit(false);
                }
                AnmOpcode::AnmOpcodeMovePosition => {
                    if vm.flags.position_mode()
                        == crate::game::AnmPositionMode::AnmPositionModeUsePosition
                    {
                        vm.pos = D3DXVECTOR3::new(
                            self.arg_f32(cur, 0),
                            self.arg_f32(cur, 1),
                            self.arg_f32(cur, 2),
                        );
                    } else {
                        vm.offset = D3DXVECTOR3::new(
                            self.arg_f32(cur, 0),
                            self.arg_f32(cur, 1),
                            self.arg_f32(cur, 2),
                        );
                    }
                }
                AnmOpcode::AnmOpcodeMovePositionInterpDecelerateFast => {
                    vm.flags
                        .set_move_interp_mode(AnmVmInterpMode::AnmVmInterpDecelerateFast);
                    move_position_interp_common(self, vm, cur);
                }
                AnmOpcode::AnmOpcodeMovePositionInterpDecelerateSlow => {
                    vm.flags
                        .set_move_interp_mode(AnmVmInterpMode::AnmVmInterpDecelerateSlow);
                    move_position_interp_common(self, vm, cur);
                }
                AnmOpcode::AnmOpcodeMovePositionInterpLinear => {
                    vm.flags
                        .set_move_interp_mode(AnmVmInterpMode::AnmVmInterpLinear);
                    move_position_interp_common(self, vm, cur);
                }
                AnmOpcode::AnmOpcodeAnmHaltInvisible => {
                    vm.flags.set_is_visible(false);
                    if vm.pending_interrupt == 0 {
                        vm.flags.set_is_stopped(true);
                        vm.script_time.decrement(1);
                        break;
                    }
                    if !scan_interrupt(self, vm) {
                        break;
                    }
                    continue;
                }
                AnmOpcode::AnmOpcodeAnmHalt => {
                    if vm.pending_interrupt == 0 {
                        vm.flags.set_is_stopped(true);
                        vm.script_time.decrement(1);
                        break;
                    }
                    if !scan_interrupt(self, vm) {
                        break;
                    }
                    continue;
                }
                AnmOpcode::AnmOpcodeAnmFlagVisible => {
                    // C++ assigns the i32 to a 1-bit bitfield.
                    vm.flags.set_is_visible((self.arg_i32(cur, 0) & 1) != 0);
                }
                AnmOpcode::AnmOpcodeAnchorTopLeft => {
                    vm.flags.set_anchor(AnmVmAnchor::AnmVmAnchorTopLeft);
                }
                AnmOpcode::AnmOpcodeSetAutoRotate => {
                    vm.auto_rotate = self.arg_i32(cur, 0) as i16;
                }
                AnmOpcode::AnmOpcodeScrollSetX => {
                    vm.uv_scroll.x += self.arg_f32(cur, 0);
                    if vm.uv_scroll.x >= 1.0 {
                        vm.uv_scroll.x -= 1.0;
                    } else if vm.uv_scroll.x < 0.0 {
                        vm.uv_scroll.x += 1.0;
                    }
                }
                AnmOpcode::AnmOpcodeScrollSetY => {
                    vm.uv_scroll.y += self.arg_f32(cur, 0);
                    if vm.uv_scroll.y >= 1.0 {
                        vm.uv_scroll.y -= 1.0;
                    } else if vm.uv_scroll.y < 0.0 {
                        vm.uv_scroll.y += 1.0;
                    }
                }
                AnmOpcode::AnmOpcodeFlagDisableZWrite => {
                    // C++ assigns the i32 to a 1-bit bitfield.
                    vm.flags.set_z_write_disable((self.arg_i32(cur, 0) & 1) != 0);
                }
                AnmOpcode::AnmOpcodeNop | AnmOpcode::AnmOpcodeInterruptLabel => {}
            }
            vm.current_instruction = self.next_instruction(cur);
        }
        self.finish_anm(vm)
    }

    /// The `break_parser` tail of `RunAnm`.
    fn finish_anm(&self, vm: &mut AnmVm) -> i32 {
        let game_speed = supervisor(|s| s.game_speed);
        if vm.angle_vel.x != 0.0 {
            vm.rotation.x = reduce_angle_add(vm.rotation.x, game_speed * vm.angle_vel.x);
        }
        if vm.angle_vel.y != 0.0 {
            vm.rotation.y = reduce_angle_add(vm.rotation.y, game_speed * vm.angle_vel.y);
        }
        if vm.angle_vel.z != 0.0 {
            vm.rotation.z = reduce_angle_add(vm.rotation.z, game_speed * vm.angle_vel.z);
        }

        if vm.scale_interp_duration > 0 {
            vm.scale_interp_time.tick();
            if vm.scale_interp_time.current >= vm.scale_interp_duration as i32 {
                vm.scale_y = vm.scale_interp_final_y;
                vm.scale_x = vm.scale_interp_final_x;
                vm.scale_interp_duration = 0;
                vm.scale_interp_final_y = 0.0;
                vm.scale_interp_final_x = 0.0;
            } else {
                let ratio = vm.scale_interp_time.value_f32() / vm.scale_interp_duration as f32;
                vm.scale_x = zun_lerp(vm.scale_interp_initial_x, vm.scale_interp_final_x, ratio);
                vm.scale_y = zun_lerp(vm.scale_interp_initial_y, vm.scale_interp_final_y, ratio);
            }
            if (vm.flags.flip_bits() & AnmVmMirror::AnmVmMirrorX as u32) != 0 {
                vm.scale_x *= -1.0;
            }
            if (vm.flags.flip_bits() & AnmVmMirror::AnmVmMirrorY as u32) != 0 {
                vm.scale_y *= -1.0;
            }
        } else {
            vm.scale_y += game_speed * vm.scale_interp_final_y;
            vm.scale_x += game_speed * vm.scale_interp_final_x;
        }

        if vm.color_interp_duration > 0 {
            vm.color_interp_time.tick();
            let mut colors = [vm.color_interp_initial, vm.color_interp_final];
            let mut ratio = vm.color_interp_time.value_f32() / vm.color_interp_duration as f32;
            if ratio >= 1.0 {
                ratio = 1.0;
            }
            for channel in 0..4 {
                let mut value = zun_lerp(
                    color_channel(colors[0], channel) as f32,
                    color_channel(colors[1], channel) as f32,
                    ratio,
                ) as i32;
                if value < 0 {
                    value = 0;
                }
                let byte = if value >= 256 { 255 } else { value as u8 };
                set_color_channel(&mut colors[0], channel, byte);
            }
            vm.color = colors[0];
            if vm.color_interp_time.current >= vm.color_interp_duration as i32 {
                vm.color_interp_duration = 0;
            }
        }

        if vm.pos_interp_duration != 0 {
            let mut ratio = vm.pos_interp_time.value_f32() / vm.pos_interp_duration as f32;
            if ratio >= 1.0 {
                ratio = 1.0;
            }
            match vm.flags.move_interp_mode() {
                AnmVmInterpMode::AnmVmInterpDecelerateSlow => {
                    ratio = 1.0 - ratio;
                    ratio *= ratio;
                    ratio = 1.0 - ratio;
                }
                AnmVmInterpMode::AnmVmInterpDecelerateFast => {
                    ratio = 1.0 - ratio;
                    ratio = ratio * ratio * ratio * ratio;
                    ratio = 1.0 - ratio;
                }
                AnmVmInterpMode::AnmVmInterpLinear => {}
            }
            let initial = vm.pos_interp_initial;
            let final_pos = vm.pos_interp_final;
            let interp = |a: f32, b: f32| ratio * b + (1.0 - ratio) * a;
            if vm.flags.position_mode() == crate::game::AnmPositionMode::AnmPositionModeUsePosition
            {
                vm.pos.x = interp(initial.x, final_pos.x);
                vm.pos.y = interp(initial.y, final_pos.y);
                vm.pos.z = interp(initial.z, final_pos.z);
            } else {
                vm.offset.x = interp(initial.x, final_pos.x);
                vm.offset.y = interp(initial.y, final_pos.y);
                vm.offset.z = interp(initial.z, final_pos.z);
            }
            if vm.pos_interp_time.current >= vm.pos_interp_duration as i32 {
                vm.pos_interp_duration = 0;
            }
            vm.pos_interp_time.tick();
        }
        vm.script_time.tick();
        SCRIPT_RUNNING
    }

    // ---- Textures, surfaces and text --------------------------------------

    #[allow(clippy::too_many_arguments)]
    fn draw_text_to_texture(
        &mut self,
        texture_id: i32,
        x_pos: i32,
        y_pos: i32,
        sprite_width: i32,
        sprite_height: i32,
        mut font_width: i32,
        mut font_height: i32,
        text_color: D3DCOLOR,
        shadow_color: D3DCOLOR,
        text: &str,
    ) {
        if font_width <= 0 {
            font_width = crate::game::DEFAULT_ANM_FONT_SIZE;
        }
        if font_height <= 0 {
            font_height = crate::game::DEFAULT_ANM_FONT_SIZE;
        }
        let texture = valid_texture_index(texture_id).and_then(|index| self.textures[index].as_deref_mut());
        text_helper_render_text_to_texture(
            x_pos,
            y_pos,
            sprite_width,
            sprite_height,
            font_width,
            font_height,
            text_color,
            shadow_color,
            text,
            texture,
        );
    }

    /// `DrawTextToTextureLeft`. Rust callers format with `format!` before
    /// calling, since C-style variadics do not exist in Rust.
    pub fn draw_text_to_texture_left(
        &mut self,
        vm: &mut AnmVm,
        text_color: D3DCOLOR,
        shadow_color: D3DCOLOR,
        text: &str,
    ) {
        let font_width = vm.font_width as i32;
        let (texture_id, left, top, width, height) = sprite_text_metrics(self, vm);
        self.draw_text_to_texture(
            texture_id,
            left as i32,
            top as i32,
            width,
            height,
            font_width,
            vm.font_height as i32,
            text_color,
            shadow_color,
            text,
        );
        vm.flags.set_is_visible(true);
    }

    /// `DrawTextToTextureRight`.
    pub fn draw_text_to_texture_right(
        &mut self,
        vm: &mut AnmVm,
        text_color: D3DCOLOR,
        shadow_color: D3DCOLOR,
        text: &str,
    ) {
        let font_width = text_font_width(vm);
        let (texture_id, left, top, width, height) = sprite_text_metrics(self, vm);
        self.draw_text_to_texture(
            texture_id,
            left as i32,
            top as i32,
            width,
            height,
            font_width,
            vm.font_height as i32,
            text_color,
            shadow_color,
            " ",
        );
        let start = right_text_start_x(left, width, text, font_width);
        self.draw_text_to_texture(
            texture_id,
            start,
            top as i32,
            width,
            height,
            font_width,
            vm.font_height as i32,
            text_color,
            shadow_color,
            text,
        );
        vm.flags.set_is_visible(true);
    }

    /// `DrawTextToTextureCenter`.
    pub fn draw_text_to_texture_center(
        &mut self,
        vm: &mut AnmVm,
        text_color: D3DCOLOR,
        shadow_color: D3DCOLOR,
        text: &str,
    ) {
        let font_width = text_font_width(vm);
        let (texture_id, left, top, width, height) = sprite_text_metrics(self, vm);
        self.draw_text_to_texture(
            texture_id,
            left as i32,
            top as i32,
            width,
            height,
            font_width,
            vm.font_height as i32,
            text_color,
            shadow_color,
            " ",
        );
        let start = center_text_start_x(left, width, text, font_width);
        self.draw_text_to_texture(
            texture_id,
            start,
            top as i32,
            width,
            height,
            font_width,
            vm.font_height as i32,
            text_color,
            shadow_color,
            text,
        );
        vm.flags.set_is_visible(true);
    }

    pub fn load_surface(&mut self, surface_idx: i32, path: &str) -> ZunResult {
        let index = match valid_surface_index(surface_idx) {
            Some(idx) => idx,
            None => return ZunResult::ZunError,
        };
        if self.current_surfaces[index].is_some() {
            self.unload_surface(surface_idx);
        }
        let data = match file_system::open_path(path, FALSE) {
            Some(data) => data,
            None => {
                fatal_fmt(TH_ERR_CANNOT_BE_LOADED, &[&path]);
                return ZunResult::ZunError;
            }
        };
        set_read_file_size(data.len() as i32);
        let Some((width, height, pixels)) = decode_image_rgba(&data) else {
            return ZunResult::ZunError;
        };
        let generation = next_texture_gen();
        self.surface_info[index] = D3dxImageInfo {
            width,
            height,
            mip_levels: 1,
            ..D3dxImageInfo::default()
        };
        let current = supervisor(|s| s.d3d_device.create_render_target(width, height));
        let mut stored = match current
            .or_else(|| supervisor(|s| s.d3d_device.create_image_surface(width, height)))
        {
            Some(s) => s,
            None => return ZunResult::ZunError,
        };
        stored.data = pixels.clone();
        stored.generation = generation;
        self.current_surfaces[index] = Some(stored);
        let mut copy = match supervisor(|s| s.d3d_device.create_image_surface(width, height)) {
            Some(c) => c,
            None => {
                self.unload_surface(surface_idx);
                return ZunResult::ZunError;
            }
        };
        copy.data = pixels;
        copy.generation = generation;
        self.surfaces[index] = Some(copy);
        ZunResult::ZunSuccess
    }

    pub fn unload_surface(&mut self, surface_idx: i32) {
        let index = match valid_surface_index(surface_idx) {
            Some(idx) => idx,
            None => return,
        };
        #[cfg(feature = "vulkan")]
        {
            UPLOADED_SURF_GENS.with(|cell| cell.borrow_mut()[index] = 0);
            crate::platform::unload_texture(crate::platform::TextureKey::Surface(surface_idx));
        }
        self.current_surfaces[index] = None;
        self.surfaces[index] = None;
    }

    /// The four-argument overload from the header.
    pub fn copy_surface_to_back_buffer(
        &mut self,
        surface_idx: i32,
        src_x: i32,
        src_y: i32,
        dst_x: i32,
        dst_y: i32,
    ) {
        let index = match valid_surface_index(surface_idx) {
            Some(idx) => idx,
            None => return,
        };
        if self.surfaces[index].is_none() {
            return;
        }
        let back_buffer = match supervisor(|s| s.d3d_device.get_back_buffer()) {
            Some(bb) => bb,
            None => return,
        };
        if !self.ensure_current_surface(index) {
            return;
        }
        let width = self.surface_info[index].width as i32;
        let height = self.surface_info[index].height as i32;
        let src = crate::compat::RECT {
            left: src_x as crate::compat::LONG,
            top: src_y as crate::compat::LONG,
            right: width as crate::compat::LONG,
            bottom: height as crate::compat::LONG,
        };
        let dst = crate::compat::POINT {
            x: dst_x as crate::compat::LONG,
            y: dst_y as crate::compat::LONG,
        };
        supervisor(|s| {
            let _ = s.d3d_device.copy_rects(
                self.current_surfaces[index].as_deref(),
                &src,
                Some(back_buffer.as_ref()),
                &dst,
            );
        });
        #[cfg(feature = "vulkan")]
        self.emit_surface_quad(
            surface_idx,
            src_x,
            src_y,
            width - src_x,
            height - src_y,
            dst_x,
            dst_y,
        );
    }

    /// The seven-argument overload from the header.
    #[allow(clippy::too_many_arguments)]
    pub fn copy_surface_to_back_buffer_sized(
        &mut self,
        surface_idx: i32,
        dst_x: i32,
        dst_y: i32,
        src_x: i32,
        src_y: i32,
        width: i32,
        height: i32,
    ) {
        let index = match valid_surface_index(surface_idx) {
            Some(idx) => idx,
            None => return,
        };
        if self.surfaces[index].is_none() {
            return;
        }
        let back_buffer = match supervisor(|s| s.d3d_device.get_back_buffer()) {
            Some(bb) => bb,
            None => return,
        };
        if !self.ensure_current_surface(index) {
            return;
        }
        let src = crate::compat::RECT {
            left: src_x as crate::compat::LONG,
            top: src_y as crate::compat::LONG,
            right: (src_x + width) as crate::compat::LONG,
            bottom: (src_y + height) as crate::compat::LONG,
        };
        let dst = crate::compat::POINT {
            x: dst_x as crate::compat::LONG,
            y: dst_y as crate::compat::LONG,
        };
        supervisor(|s| {
            let _ = s.d3d_device.copy_rects(
                self.current_surfaces[index].as_deref(),
                &src,
                Some(back_buffer.as_ref()),
                &dst,
            );
        });
        #[cfg(feature = "vulkan")]
        self.emit_surface_quad(surface_idx, src_x, src_y, width, height, dst_x, dst_y);
    }

    /// Recreates `currentSurfaces[idx]` from `surfaces[idx]` when it is null.
    fn ensure_current_surface(&mut self, index: usize) -> bool {
        if self.current_surfaces[index].is_some() {
            return true;
        }
        let w = self.surface_info[index].width;
        let h = self.surface_info[index].height;
        let surface = supervisor(|s| s.d3d_device.create_render_target(w, h))
            .or_else(|| supervisor(|s| s.d3d_device.create_image_surface(w, h)));
        match surface {
            Some(mut surface) => {
                if let Some(src) = self.surfaces[index].as_deref() {
                    surface.data = src.data.clone();
                    surface.generation = src.generation;
                }
                self.current_surfaces[index] = Some(surface);
                true
            }
            None => false,
        }
    }

    pub fn copy_back_buffer_to_texture(
        &mut self,
        texture_id: i32,
        src_x: i32,
        src_y: i32,
        width: i32,
        height: i32,
    ) {
        let index = match valid_texture_index(texture_id) {
            Some(idx) => idx,
            None => return,
        };
        let Some((tex_width, tex_height)) = self.textures[index]
            .as_deref()
            .map(|tex| (tex.width, tex.height))
        else {
            return;
        };
        if tex_width == 0 || tex_height == 0 {
            return;
        }
        // C++ uses the live backbuffer; the Vulkan port keeps the geometry of
        // the last presented logical frame so it can be re-rendered and read
        // back synchronously here.
        #[cfg(feature = "vulkan")]
        {
            if let Some(pixels) = crate::platform::capture_backbuffer_rect(
                src_x,
                src_y,
                width,
                height,
                tex_width,
                tex_height,
            ) && let Some(tex) = self.textures[index].as_deref_mut()
                && pixels.len() == tex.data.len()
            {
                tex.data.copy_from_slice(&pixels);
                tex.generation = next_texture_gen();
            }
        }
        #[cfg(not(feature = "vulkan"))]
        let _ = (src_x, src_y, width, height);
    }
}

fn valid_surface_index(surface_idx: i32) -> Option<usize> {
    if surface_idx >= 0 && (surface_idx as usize) < MAX_SURFACES {
        Some(surface_idx as usize)
    } else {
        None
    }
}

/// Pure helper for the two `Draw2D`-style variants.
fn sprite_bounds(
    x: f32,
    y: f32,
    half_width: f32,
    half_height: f32,
    anchor: AnmVmAnchor,
) -> (f32, f32, f32, f32) {
    let left = if (anchor as u32 & AnmVmAnchor::AnmVmAnchorLeft as u32) == 0 {
        x - half_width
    } else {
        x
    };
    let right = if (anchor as u32 & AnmVmAnchor::AnmVmAnchorLeft as u32) == 0 {
        x + half_width
    } else {
        x + half_width + half_width
    };
    let top = if (anchor as u32 & AnmVmAnchor::AnmVmAnchorTop as u32) == 0 {
        y - half_height
    } else {
        y
    };
    let bottom = if (anchor as u32 & AnmVmAnchor::AnmVmAnchorTop as u32) == 0 {
        y + half_height
    } else {
        y + half_height + half_height
    };
    (left, right, top, bottom)
}

/// `(textureId, bounds.left, bounds.top, textureWidth, textureHeight)`.
/// The float coordinates stay float until passed to `DrawTextToTexture`,
/// which truncates them exactly like the C++ implicit conversion does.
fn sprite_text_metrics(manager: &SpriteEngine, vm: &AnmVm) -> (i32, f32, f32, i32, i32) {
    manager.sprite_for(vm).map_or((NO_TEXTURE, 0.0, 0.0, 0, 0), |s| {
        (
            s.texture_id,
            s.bounds.left,
            s.bounds.top,
            s.texture_width as i32,
            s.texture_height as i32,
        )
    })
}

fn text_font_width(vm: &AnmVm) -> i32 {
    if vm.font_width == 0 {
        crate::game::DEFAULT_ANM_FONT_SIZE
    } else {
        vm.font_width as i32
    }
}

/// `bounds.left + textureWidth - ANM_TEXT_SIZE(text, fontWidth + 1) / 2.0f`
fn right_text_start_x(left: f32, width: i32, text: &str, font_width: i32) -> i32 {
    (left + width as f32 - crate::game::anm_text_size(text, font_width as f32 + 1.0) / 2.0)
        as i32
}

/// `bounds.left + textureWidth / 2.0f - ANM_TEXT_SIZE(text, fontWidth + 1) / 4.0f`
fn center_text_start_x(left: f32, width: i32, text: &str, font_width: i32) -> i32 {
    (left + width as f32 / 2.0 - crate::game::anm_text_size(text, font_width as f32 + 1.0) / 4.0)
        as i32
}

impl SpriteEngine {
    // Cirno `spriteengine.cpp` method names kept as thin aliases while call
    // sites migrate from the Gensokyo snake_case names.
    pub fn SetScript(&mut self, vm: &mut AnmVm, script_id: i32) {
        self.set_script(vm, script_id);
    }
    pub fn SetNewScript(&mut self, vm: &mut AnmVm, script_id: i32) {
        self.set_new_script(vm, script_id);
    }
    pub fn LoadAnm(&mut self, slot: i32, path: &str, first_sprite: i32) -> ZunResult {
        self.load_anm(slot, path, first_sprite)
    }
    pub fn ReleaseAnm(&mut self, slot: i32) {
        self.unload_anm(slot);
    }
    pub fn SetSprite(&mut self, vm: &mut AnmVm, sprite_id: i32) -> ZunResult {
        self.set_sprite(vm, sprite_id)
    }
    pub fn RunAnm(&mut self, vm: &mut AnmVm) -> i32 {
        self.run_anm(vm)
    }
    pub fn Draw2D(&mut self, vm: &AnmVm) -> ZunResult {
        self.draw_2d(vm)
    }
    pub fn Draw3D(&mut self, vm: &AnmVm) -> ZunResult {
        self.draw_3d(vm)
    }
    pub fn Draw2DRotated(&mut self, vm: &AnmVm) -> ZunResult {
        self.draw_2d_rotated(vm)
    }
    pub fn Draw3DRotated(&mut self, vm: &AnmVm) -> ZunResult {
        self.draw_3d_rotated(vm)
    }
    pub fn LoadTexture(
        &mut self,
        texture_id: i32,
        path: &str,
        format: i32,
        color_key: u32,
    ) -> ZunResult {
        self.load_texture(texture_id, path, format, color_key)
    }
    pub fn LoadTextureAlpha(
        &mut self,
        texture_id: i32,
        path: &str,
        format: i32,
        color_key: u32,
    ) -> ZunResult {
        self.load_texture_alpha_channel(texture_id, path, format, color_key)
    }
    pub fn LoadSurface(&mut self, surface_idx: i32, path: &str) -> ZunResult {
        self.load_surface(surface_idx, path)
    }
    pub fn ReleaseSurface(&mut self, surface_idx: i32) {
        self.unload_surface(surface_idx);
    }
    pub fn ReleaseVertexBuffer(&mut self) {
        self.release_vertex_buffer();
    }
    pub fn ClearTexture(&mut self) {
        self.clear_texture();
    }
    pub fn ClearBlendMode(&mut self) {
        self.clear_blend_mode();
    }
    pub fn ClearColorOp(&mut self) {
        self.clear_color_op();
    }
    pub fn ClearVertexFormat(&mut self) {
        self.clear_vertex_shader();
    }
    pub fn ClearZWrite(&mut self) {
        self.clear_z_write();
    }
    pub fn ClearSpriteData(&mut self) {
        self.clear_sprite();
    }
    pub fn SetPendingCopy(&mut self, texture_id: i32, left: i32, top: i32, width: i32, height: i32) {
        self.request_back_buffer_copy(texture_id, left, top, width, height);
    }
    pub fn CopySurfaceToBackBuffer(&mut self, surface_idx: i32, left: i32, top: i32, x: i32, y: i32) {
        self.copy_surface_to_back_buffer(surface_idx, left, top, x, y);
    }
    pub fn CopyBackBufferToTexture(
        &mut self,
        texture_id: i32,
        left: i32,
        top: i32,
        width: i32,
        height: i32,
    ) {
        self.copy_back_buffer_to_texture(texture_id, left, top, width, height);
    }
}

impl Default for SpriteEngine {
    fn default() -> Self {
        *Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{offset_of, size_of};

    #[test]
    fn texture_format_and_mapping() {
        assert_eq!(TextureFormat::TexFmtUnknown as i32, 0);
        assert_eq!(TextureFormat::TexFmtA4R4G4B4 as i32, 5);
        assert_eq!(
            TextureFormat::try_from_raw(5),
            Some(TextureFormat::TexFmtA4R4G4B4)
        );
        assert_eq!(TextureFormat::try_from_raw(6), None);
        assert_eq!(texture_format_d3d8_mapping(0), D3DFMT_UNKNOWN);
        assert_eq!(texture_format_d3d8_mapping(1), D3DFMT_A8R8G8B8);
        assert_eq!(texture_format_d3d8_mapping(5), D3DFMT_A4R4G4B4);
        assert_eq!(D3DFMT_A8R8G8B8, 21);
        assert_eq!(D3DFMT_A1R5G5B5, 25);
        assert_eq!(D3DFMT_A4R4G4B4, 26);
        assert_eq!(D3DFMT_R5G6B5, 23);
        assert_eq!(D3DFMT_R8G8B8, 20);
    }

    #[test]
    fn vertex_and_raw_struct_layout() {
        assert_eq!(size_of::<VertexDiffuseXyzrwh>(), 0x14);
        assert_eq!(size_of::<VertexTex1Xyzrwh>(), 0x18);
        assert_eq!(size_of::<VertexTex1DiffuseXyzrwh>(), 0x1c);
        assert_eq!(size_of::<VertexTex1DiffuseXyz>(), 0x18);
        assert_eq!(size_of::<RenderVertexInfo>(), 0x14);
        assert_eq!(size_of::<AnmRawSprite>(), 0x14);
        assert_eq!(size_of::<AnmRawScript>(), 8);
        assert_eq!(size_of::<AnmRawEntry>(), 0x40);
        assert_eq!(AnmRawEntry::HEADER_U32_COUNT * 4, 0x40);
    }

    #[test]
    fn fields_follow_cpp_declaration_order() {
        let entry = offset_of!(AnmRawEntry, num_sprites);
        assert!(entry < offset_of!(AnmRawEntry, num_scripts));
        assert!(offset_of!(AnmRawEntry, num_scripts) < offset_of!(AnmRawEntry, texture_id));
        assert!(offset_of!(AnmRawEntry, texture_path_offset) < offset_of!(AnmRawEntry, id_offset));
        assert!(
            offset_of!(AnmRawEntry, alpha_texture_path_offset) < offset_of!(AnmRawEntry, version)
        );
        assert!(offset_of!(AnmRawEntry, next_offset) < offset_of!(AnmRawEntry, sprite_offsets));

        let mgr = offset_of!(SpriteEngine, sprites);
        assert!(mgr < offset_of!(SpriteEngine, unused_vm));
        assert!(offset_of!(SpriteEngine, unused_vm) < offset_of!(SpriteEngine, textures));
        assert!(offset_of!(SpriteEngine, textures) < offset_of!(SpriteEngine, texture_files));
        assert!(offset_of!(SpriteEngine, texture_files) < offset_of!(SpriteEngine, sprite_count));
        assert!(offset_of!(SpriteEngine, sprite_count) < offset_of!(SpriteEngine, scripts));
        assert!(offset_of!(SpriteEngine, scripts) < offset_of!(SpriteEngine, id_offsets_by_script));
        assert!(offset_of!(SpriteEngine, id_offsets_by_script) < offset_of!(SpriteEngine, anm_files));
        assert!(offset_of!(SpriteEngine, anm_files) < offset_of!(SpriteEngine, id_offsets_by_file));
        assert!(offset_of!(SpriteEngine, current_surfaces) < offset_of!(SpriteEngine, surfaces));
        assert!(offset_of!(SpriteEngine, surfaces) < offset_of!(SpriteEngine, surface_info));
        assert!(
            offset_of!(SpriteEngine, surface_info) < offset_of!(SpriteEngine, current_texture_factor)
        );
        assert!(
            offset_of!(SpriteEngine, current_blend_mode) < offset_of!(SpriteEngine, current_color_op)
        );
        assert!(
            offset_of!(SpriteEngine, current_color_op)
                < offset_of!(SpriteEngine, current_vertex_shader)
        );
        assert!(
            offset_of!(SpriteEngine, current_vertex_shader)
                < offset_of!(SpriteEngine, current_z_write_disable)
        );
        assert!(
            offset_of!(SpriteEngine, current_z_write_disable)
                < offset_of!(SpriteEngine, current_sprite)
        );
        assert!(offset_of!(SpriteEngine, current_sprite) < offset_of!(SpriteEngine, vertex_buffer));
        assert!(
            offset_of!(SpriteEngine, vertex_buffer) < offset_of!(SpriteEngine, vertex_buffer_contents)
        );
        assert!(
            offset_of!(SpriteEngine, vertex_buffer_contents)
                < offset_of!(SpriteEngine, back_buffer_copy_texture_id)
        );
    }

    #[cfg(target_pointer_width = "32")]
    #[test]
    fn original_sizes() {
        // The declared C++ fields total 0x2122c for the 128-file build. The
        // header's own ZUN_ASSERT_TYPE says 0x2112c, a 0x100-byte discrepancy
        // with its declarations; this port keeps every declared field.
        assert_eq!(size_of::<SpriteEngine>(), 0x2122c);
    }

    #[test]
    fn state_bytes_round_trip_negative_enums() {
        assert_eq!(signed(as_state_byte(-1)), -1);
        assert_eq!(signed(as_state_byte(0)), 0);
        assert_eq!(signed(as_state_byte(1)), 1);
    }

    #[test]
    fn instruction_argument_readers_and_advance() {
        // time(i16), opcode(u8), argsSize(u8), args: i32, f32, u16
        let mut bytes = [0u8; 14];
        bytes[0..2].copy_from_slice(&7i16.to_le_bytes());
        bytes[2] = AnmOpcode::AnmOpcodeScale as u8;
        bytes[3] = 10;
        bytes[4..8].copy_from_slice(&(-3i32).to_le_bytes());
        bytes[8..12].copy_from_slice(&2.5f32.to_le_bytes());
        bytes[12..14].copy_from_slice(&9u16.to_le_bytes());
        let mut mgr = SpriteEngine::new();
        mgr.anm_files[0] = Some(bytes.to_vec());
        let instr = encode_instr_ref(0, 0);
        assert_eq!(mgr.raw_time(instr), Some(7));
        assert_eq!(mgr.arg_i32(instr, 0), -3);
        assert_eq!(mgr.arg_f32(instr, 1), 2.5);
        // Two f32 args occupy u16 indices 2 and 3; the u16 follows them.
        assert_eq!(mgr.arg_u16(instr, 4), 9);
        let (_, next_off) = decode_instr_ref(mgr.next_instruction(instr)).expect("decode instr");
        assert_eq!(next_off, AnmRawInstr::HEADER_SIZE + 10);
    }

    #[test]
    fn sprite_bounds_match_draw2d() {
        assert_eq!(
            sprite_bounds(100.0, 200.0, 10.0, 20.0, AnmVmAnchor::AnmVmAnchorCenter),
            (90.0, 110.0, 180.0, 220.0)
        );
        assert_eq!(
            sprite_bounds(100.0, 200.0, 10.0, 20.0, AnmVmAnchor::AnmVmAnchorTopLeft),
            (100.0, 120.0, 200.0, 240.0)
        );
    }

    #[test]
    fn text_alignment_math() {
        assert_eq!(
            text_font_width(&AnmVm::new()),
            crate::game::DEFAULT_ANM_FONT_SIZE
        );
        assert_eq!(
            right_text_start_x(0.0, 100, "abc", 10),
            (100.0 - 33.0 / 2.0) as i32
        );
        assert_eq!(
            center_text_start_x(0.0, 100, "abc", 10),
            (50.0 - 33.0 / 4.0) as i32
        );
        // Long text is not clamped to the sprite's left edge.
        assert_eq!(
            right_text_start_x(0.0, 10, "abcdefghij", 10),
            10 - (110.0 / 2.0) as i32
        );
        assert_eq!(
            center_text_start_x(0.0, 10, "abcdefghij", 10),
            5 - (110.0 / 4.0) as i32
        );
    }

    #[test]
    fn scale_interp_linear_reads_u16_duration_and_interpolates() {
        // time(i16)=0, opcode=ScaleInterpLinear, args_size=10:
        // f32 final_x = 1.0, f32 final_y = 1.0, u16 duration = 10
        let mut script = [0u8; AnmRawInstr::HEADER_SIZE + 10 + AnmRawInstr::HEADER_SIZE];
        script[2] = AnmOpcode::AnmOpcodeScaleInterpLinear as u8;
        script[3] = 10;
        script[4..8].copy_from_slice(&1.0f32.to_le_bytes());
        script[8..12].copy_from_slice(&1.0f32.to_le_bytes());
        script[12..14].copy_from_slice(&10u16.to_le_bytes());
        let wait_off = AnmRawInstr::HEADER_SIZE + 10;
        script[wait_off..wait_off + 2].copy_from_slice(&100i16.to_le_bytes());
        script[wait_off + 2] = AnmOpcode::AnmOpcodeNop as u8;

        let mut mgr = SpriteEngine::default();
        mgr.anm_files[0] = Some(script.to_vec());
        let mut vm = AnmVm::new();
        vm.scale_x = 1.5;
        vm.scale_y = 1.5;
        vm.current_instruction = encode_instr_ref(0, 0);
        let _ = mgr.run_anm(&mut vm);
        assert_eq!(vm.scale_interp_duration, 10);
        for _ in 1..10 {
            let _ = mgr.run_anm(&mut vm);
        }
        assert_eq!(vm.scale_interp_duration, 0);
        assert!((vm.scale_x - 1.0).abs() < 1e-4, "scale_x={}", vm.scale_x);
        assert!((vm.scale_y - 1.0).abs() < 1e-4, "scale_y={}", vm.scale_y);
    }

    #[repr(align(4))]
    struct AlignedScript([u8; 64]);

    fn write_instr(buf: &mut [u8], offset: usize, time: i16, opcode: AnmOpcode, args: &[u8]) {
        buf[offset..offset + 2].copy_from_slice(&time.to_le_bytes());
        buf[offset + 2] = opcode as u8;
        buf[offset + 3] = args.len() as u8;
        buf[offset + AnmRawInstr::HEADER_SIZE..offset + AnmRawInstr::HEADER_SIZE + args.len()]
            .copy_from_slice(args);
    }

    #[test]
    fn run_anm_interprets_instructions_until_static() {
        let mut script = AlignedScript([0u8; 64]);
        let mut args = [0u8; 8];
        args[0..4].copy_from_slice(&2.0f32.to_le_bytes());
        args[4..8].copy_from_slice(&3.0f32.to_le_bytes());
        write_instr(&mut script.0, 0, 0, AnmOpcode::AnmOpcodeScale, &args);
        write_instr(
            &mut script.0,
            12,
            1,
            AnmOpcode::AnmOpcodeAlpha,
            &[0x80, 0, 0, 0],
        );
        write_instr(&mut script.0, 20, 2, AnmOpcode::AnmOpcodeAnmStatic, &[]);

        let mut mgr = SpriteEngine::new();
        mgr.anm_files[0] = Some(script.0.to_vec());
        let mut vm = AnmVm::new();
        vm.script = encode_instr_ref(0, 0);
        vm.current_instruction = vm.script;
        vm.script_time.current = 2;
        assert_eq!(mgr.run_anm(&mut vm), SCRIPT_STOPPED);
        assert_eq!(vm.scale_x, 2.0);
        assert_eq!(vm.scale_y, 3.0);
        assert_eq!(crate::core::alpha(vm.color), 0x80);
        assert_eq!(vm.current_instruction, 0);
    }

    #[test]
    fn run_anm_truncates_arguments_to_flag_bitfields() {
        let mut script = AlignedScript([0u8; 64]);
        let mut off = 0;
        write_instr(&mut script.0, off, 0, AnmOpcode::AnmOpcodePositionMode, &[3, 0, 0, 0]);
        off += 8;
        write_instr(&mut script.0, off, 0, AnmOpcode::AnmOpcodeAnmFlagVisible, &[2, 0, 0, 0]);
        off += 8;
        write_instr(
            &mut script.0,
            off,
            0,
            AnmOpcode::AnmOpcodeFlagDisableZWrite,
            &[3, 0, 0, 0],
        );
        off += 8;
        write_instr(&mut script.0, off, 0, AnmOpcode::AnmOpcodeAnmStatic, &[]);

        let mut mgr = SpriteEngine::new();
        mgr.anm_files[0] = Some(script.0.to_vec());
        let mut vm = AnmVm::new();
        vm.script = encode_instr_ref(0, 0);
        vm.current_instruction = vm.script;
        assert_eq!(mgr.run_anm(&mut vm), SCRIPT_STOPPED);
        assert_eq!(
            vm.flags.position_mode(),
            crate::game::AnmPositionMode::AnmPositionModeUseOffset
        );
        assert!(!vm.flags.is_visible());
        assert!(vm.flags.z_write_disable());
    }

    #[test]
    fn set_new_script_resets_vm_state() {
        let mut mgr = SpriteEngine::new();
        let mut vm = AnmVm::new();
        vm.pos = crate::compat::D3DXVECTOR3::new(10.0, 20.0, 30.0);
        vm.offset = crate::compat::D3DXVECTOR3::new(1.0, 2.0, 3.0);
        vm.font_width = 3;
        vm.font_height = 4;
        mgr.set_new_script(&mut vm, 5);
        assert_eq!(vm.script_id, 5);
        assert_eq!(vm.pos.x, 0.0);
        assert_eq!(vm.offset.y, 0.0);
        assert_eq!(vm.font_width as i32, crate::game::DEFAULT_ANM_FONT_SIZE);
        assert_eq!(vm.font_height as i32, crate::game::DEFAULT_ANM_FONT_SIZE);
        assert_eq!(vm.current_instruction, 0);
        assert!(!vm.flags.is_visible());
    }

    #[test]
    fn constructor_state() {
        let mgr = SpriteEngine::new();
        assert_eq!(mgr.sprite_count, 0);
        assert!(mgr.sprites.iter().all(|s| s.texture_id == NO_TEXTURE));
        assert!(mgr.vertex_buffer.is_none());
        assert!(mgr.current_texture.is_null());
        assert_eq!(signed(mgr.current_blend_mode), 0);
        assert_eq!(signed(mgr.current_color_op), 0);
        assert_eq!(mgr.current_texture_factor, 1);
        assert_eq!(signed(mgr.current_vertex_shader), 0);
        assert_eq!(signed(mgr.current_z_write_disable), 0);
        assert_eq!(mgr.back_buffer_copy_texture_id, NO_TEXTURE);
    }
}
