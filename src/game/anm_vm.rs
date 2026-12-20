//! `AnmVm.hpp` — loaded sprite descriptors, animation opcodes and the
//! animation VM state.
//!
//! C++ inheritance (`AnmVm : AnmVmBase`) is represented by `#[repr(C)]`
//! composition: `AnmVm.base` is the first field, and `Deref` exposes the base
//! fields as if they were inherited. C++ flexible array members and unions
//! are mapped as documented on the individual types.

use std::ops::{Deref, DerefMut};

use crate::compat::{BOOL, D3DCOLOR, D3DXMATRIX, D3DXVECTOR3};
use crate::core::{Float2, Float3, FloatRect, ZunTimer, COLOR_WHITE};

pub const NO_TEXTURE: i32 = -1;

/// `IS_VALID_TEXTURE_ID(textureId)`
#[must_use]
pub const fn is_valid_texture_id(texture_id: i32) -> bool {
    texture_id >= 0
}

/// `struct AnmLoadedSprite` (0x38 bytes on the original 32-bit build).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AnmLoadedSprite {
    pub texture_id: i32,
    /// Positions of the sprite's corners, inclusive.
    pub bounds: FloatRect,
    /// Size of the entire texture.
    pub texture_height: f32,
    pub texture_width: f32,
    /// UV values as fractions of texture size.
    pub uv: FloatRect,
    /// Size of the sprite itself.
    pub height: f32,
    pub width: f32,
    pub unique_id: i32,
}

/// `enum AnmOpcode`, stored in [`AnmRawInstr::opcode`] as a byte, hence
/// `#[repr(u8)]` (the C++ enum itself has `int` as its underlying type).
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnmOpcode {
    AnmOpcodeAnmDelete = 0,
    AnmOpcodeSetSprite = 1,
    AnmOpcodeScale = 2,
    AnmOpcodeAlpha = 3,
    AnmOpcodeColor = 4,
    AnmOpcodeJump = 5,
    AnmOpcodeNop = 6,
    AnmOpcodeScaleFlipX = 7,
    AnmOpcodeScaleFlipY = 8,
    AnmOpcodeRotation = 9,
    AnmOpcodeRotationSpeed = 10,
    AnmOpcodeScaleSpeed = 11,
    AnmOpcodeAlphaInterpLinear = 12,
    AnmOpcodeBlendModeAdditive = 13,
    AnmOpcodeBlendModeNormal = 14,
    AnmOpcodeAnmStatic = 15,
    AnmOpcodeSpriteSetRand = 16,
    AnmOpcodeMovePosition = 17,
    AnmOpcodeMovePositionInterpLinear = 18,
    AnmOpcodeMovePositionInterpDecelerateSlow = 19,
    AnmOpcodeMovePositionInterpDecelerateFast = 20,
    AnmOpcodeAnmHalt = 21,
    AnmOpcodeInterruptLabel = 22,
    AnmOpcodeAnchorTopLeft = 23,
    AnmOpcodeAnmHaltInvisible = 24,
    AnmOpcodePositionMode = 25,
    AnmOpcodeSetAutoRotate = 26,
    AnmOpcodeScrollSetX = 27,
    AnmOpcodeScrollSetY = 28,
    AnmOpcodeAnmFlagVisible = 29,
    AnmOpcodeScaleInterpLinear = 30,
    AnmOpcodeFlagDisableZWrite = 31,
}

impl AnmOpcode {
    /// Converts the raw opcode byte, returning `None` for undefined opcodes.
    #[must_use]
    pub const fn try_from_raw(raw: u8) -> Option<Self> {
        match raw {
            0 => Some(Self::AnmOpcodeAnmDelete),
            1 => Some(Self::AnmOpcodeSetSprite),
            2 => Some(Self::AnmOpcodeScale),
            3 => Some(Self::AnmOpcodeAlpha),
            4 => Some(Self::AnmOpcodeColor),
            5 => Some(Self::AnmOpcodeJump),
            6 => Some(Self::AnmOpcodeNop),
            7 => Some(Self::AnmOpcodeScaleFlipX),
            8 => Some(Self::AnmOpcodeScaleFlipY),
            9 => Some(Self::AnmOpcodeRotation),
            10 => Some(Self::AnmOpcodeRotationSpeed),
            11 => Some(Self::AnmOpcodeScaleSpeed),
            12 => Some(Self::AnmOpcodeAlphaInterpLinear),
            13 => Some(Self::AnmOpcodeBlendModeAdditive),
            14 => Some(Self::AnmOpcodeBlendModeNormal),
            15 => Some(Self::AnmOpcodeAnmStatic),
            16 => Some(Self::AnmOpcodeSpriteSetRand),
            17 => Some(Self::AnmOpcodeMovePosition),
            18 => Some(Self::AnmOpcodeMovePositionInterpLinear),
            19 => Some(Self::AnmOpcodeMovePositionInterpDecelerateSlow),
            20 => Some(Self::AnmOpcodeMovePositionInterpDecelerateFast),
            21 => Some(Self::AnmOpcodeAnmHalt),
            22 => Some(Self::AnmOpcodeInterruptLabel),
            23 => Some(Self::AnmOpcodeAnchorTopLeft),
            24 => Some(Self::AnmOpcodeAnmHaltInvisible),
            25 => Some(Self::AnmOpcodePositionMode),
            26 => Some(Self::AnmOpcodeSetAutoRotate),
            27 => Some(Self::AnmOpcodeScrollSetX),
            28 => Some(Self::AnmOpcodeScrollSetY),
            29 => Some(Self::AnmOpcodeAnmFlagVisible),
            30 => Some(Self::AnmOpcodeScaleInterpLinear),
            31 => Some(Self::AnmOpcodeFlagDisableZWrite),
            _ => None,
        }
    }
}

/// `struct AnmRawInstr` — a 4-byte header followed by a C flexible array
/// member `args[]`.
///
/// Rust has no flexible array members, so `args` is a `[u8; 0]` field: it has
/// no size of its own, but its address is exactly where the argument bytes
/// begin in an ANM script blob. Access is via [`Self::args`] / [`Self::args_ptr`].
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AnmRawInstr {
    pub time: i16,
    pub opcode: u8,
    pub args_size: u8,
    pub args: [u8; 0],
}

impl AnmRawInstr {
    /// Size of the fixed header, i.e. the offset of the first argument byte.
    pub const HEADER_SIZE: usize = 4;

    /// Address of the first argument byte (valid even for a standalone header).
    #[must_use]
    pub fn args_ptr(&self) -> *const u8 {
        self.args.as_ptr()
    }
}

/// `enum AnmVmFlagsEnum` — single-bit masks used by scripts.
/// Note that bits 10 and 11 (`moveInterpMode`) are not flags.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnmVmFlagsEnum {
    AnmVmFlagsVisible = 1 << 0,
    AnmVmFlagsVisibleOverride = 1 << 1,
    AnmVmFlagsBlendMode = 1 << 2,
    AnmVmFlagsColorOp = 1 << 3,
    AnmVmFlags4 = 1 << 4,
    AnmVmFlagsUsePosOffset = 1 << 5,
    AnmVmFlagsFlipX = 1 << 6,
    AnmVmFlagsFlipY = 1 << 7,
    AnmVmFlagsAnchorLeft = 1 << 8,
    AnmVmFlagsAnchorTop = 1 << 9,
    AnmVmFlagsZWriteDisable = 1 << 12,
    AnmVmFlagsIsStopped = 1 << 13,
}

/// `enum AnmBlendMode` — `-1` means "not set by a script".
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnmBlendMode {
    AnmBlendModeNotSet = -1,
    AnmBlendModeNormal = 0,
    AnmBlendModeAdditive = 1,
}

/// `enum AnmColorOp`
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnmColorOp {
    AnmColorOpNotSet = -1,
    AnmColorOpModulate = 0,
    AnmColorOpAdd = 1,
}

/// `enum AnmPositionMode`
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnmPositionMode {
    AnmPositionModeUsePosition = 0,
    AnmPositionModeUseOffset = 1,
}

impl AnmPositionMode {
    #[must_use]
    pub const fn try_from_raw(raw: u32) -> Option<Self> {
        match raw {
            0 => Some(Self::AnmPositionModeUsePosition),
            1 => Some(Self::AnmPositionModeUseOffset),
            _ => None,
        }
    }
}

/// `enum AnmZWriteState` — C++ uses `false`/`true` as the last two values.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnmZWriteState {
    AnmZWriteStateNotSet = -1,
    AnmZWriteStateOn = false as i32,
    AnmZWriteStateOff = true as i32,
}

impl AnmZWriteState {
    #[must_use]
    pub const fn try_from_raw(raw: u32) -> Option<Self> {
        match raw {
            0 => Some(Self::AnmZWriteStateOn),
            1 => Some(Self::AnmZWriteStateOff),
            _ => None,
        }
    }
}

/// `enum AnmVmMirror`
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnmVmMirror {
    AnmVmMirrorNone = 0,
    AnmVmMirrorX = 1,
    AnmVmMirrorY = 2,
}

impl AnmVmMirror {
    #[must_use]
    pub const fn try_from_raw(raw: u32) -> Option<Self> {
        match raw {
            0 => Some(Self::AnmVmMirrorNone),
            1 => Some(Self::AnmVmMirrorX),
            2 => Some(Self::AnmVmMirrorY),
            _ => None,
        }
    }
}

/// `enum AnmVmAnchor`
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnmVmAnchor {
    AnmVmAnchorCenter = 0,
    AnmVmAnchorLeft = 1,
    AnmVmAnchorTop = 2,
    AnmVmAnchorTopLeft = 3,
}

impl AnmVmAnchor {
    #[must_use]
    pub const fn try_from_raw(raw: u32) -> Option<Self> {
        match raw {
            0 => Some(Self::AnmVmAnchorCenter),
            1 => Some(Self::AnmVmAnchorLeft),
            2 => Some(Self::AnmVmAnchorTop),
            3 => Some(Self::AnmVmAnchorTopLeft),
            _ => None,
        }
    }
}

/// `enum AnmVmInterpMode`
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnmVmInterpMode {
    AnmVmInterpLinear = 0,
    AnmVmInterpDecelerateSlow = 1,
    AnmVmInterpDecelerateFast = 2,
}

impl AnmVmInterpMode {
    #[must_use]
    pub const fn try_from_raw(raw: u32) -> Option<Self> {
        match raw {
            0 => Some(Self::AnmVmInterpLinear),
            1 => Some(Self::AnmVmInterpDecelerateSlow),
            2 => Some(Self::AnmVmInterpDecelerateFast),
            _ => None,
        }
    }
}

/// `enum AnmVertexShader`
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnmVertexShader {
    AnmVertexShaderNotSet = -1,
    AnmVertexShader0 = 0,
    AnmVertexShader1 = 1,
    AnmVertexShaderSpriteVertex = 2,
    AnmVertexShaderRenderVertexInfo = 3,
}

/// `enum AnmAutoRotate`
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnmAutoRotate {
    AnmAutoRotateOff = 0,
    AnmAutoRotateOn = 1,
    AnmAutoRotateBillboard = 2,
}

/// C++ `union AnmVmFlags { u16 flags; struct { u32 isVisible:1; ... }; }`.
///
/// Mapping: the union is 4 bytes / 4-byte aligned because of the anonymous
/// bitfield struct's `u32` storage. That storage is kept as the single `bits`
/// field; the `flags` member aliases its low 16 bits. Rust bitfields are not
/// stable, so each named bitfield has explicit get/set accessors below.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AnmVmFlags {
    pub bits: u32,
}

impl AnmVmFlags {
    /// The union's `u16 flags` member (low half of `bits`).
    #[must_use]
    pub const fn flags(self) -> u16 {
        self.bits as u16
    }

    /// Assigning the `u16` member leaves the upper 16 bits untouched, as the
    /// C++ union does.
    pub fn set_flags(&mut self, value: u16) {
        self.bits = (self.bits & 0xffff_0000) | u32::from(value);
    }

    const fn bits_at(self, shift: u32, mask: u32) -> u32 {
        (self.bits >> shift) & mask
    }

    fn set_bits(&mut self, shift: u32, mask: u32, value: u32) {
        self.bits = (self.bits & !(mask << shift)) | ((value & mask) << shift);
    }

    /// `isVisible : 1`
    #[must_use]
    pub const fn is_visible(self) -> bool {
        self.bits_at(0, 1) != 0
    }
    pub fn set_is_visible(&mut self, value: bool) {
        self.set_bits(0, 1, u32::from(value));
    }

    /// `isVisibleOverride : 1`
    #[must_use]
    pub const fn is_visible_override(self) -> bool {
        self.bits_at(1, 1) != 0
    }
    pub fn set_is_visible_override(&mut self, value: bool) {
        self.set_bits(1, 1, u32::from(value));
    }

    /// `blendMode : 1` — one bit, so only Normal/Additive are representable.
    #[must_use]
    pub const fn blend_mode_bit(self) -> bool {
        self.bits_at(2, 1) != 0
    }
    pub fn set_blend_mode_bit(&mut self, value: bool) {
        self.set_bits(2, 1, u32::from(value));
    }
    #[must_use]
    pub const fn blend_mode(self) -> AnmBlendMode {
        if self.blend_mode_bit() {
            AnmBlendMode::AnmBlendModeAdditive
        } else {
            AnmBlendMode::AnmBlendModeNormal
        }
    }

    /// `colorOp : 1` — one bit, so only Modulate/Add are representable.
    #[must_use]
    pub const fn color_op_bit(self) -> bool {
        self.bits_at(3, 1) != 0
    }
    pub fn set_color_op_bit(&mut self, value: bool) {
        self.set_bits(3, 1, u32::from(value));
    }
    #[must_use]
    pub const fn color_op(self) -> AnmColorOp {
        if self.color_op_bit() {
            AnmColorOp::AnmColorOpAdd
        } else {
            AnmColorOp::AnmColorOpModulate
        }
    }

    /// `unreferenced_bitfields(u32, 1)` — `AnmVmFlags_4`.
    #[must_use]
    pub const fn unused_bit(self) -> bool {
        self.bits_at(4, 1) != 0
    }

    /// `positionMode : 1`
    #[must_use]
    pub const fn position_mode(self) -> AnmPositionMode {
        match AnmPositionMode::try_from_raw(self.bits_at(5, 1)) {
            Some(mode) => mode,
            None => AnmPositionMode::AnmPositionModeUsePosition,
        }
    }
    pub fn set_position_mode(&mut self, mode: AnmPositionMode) {
        self.set_bits(5, 1, mode as u32);
    }

    /// `flip : 2` raw bitfield value. The C++ enum only names 0/1/2, but
    /// toggling X and Y together legitimately yields 3.
    #[must_use]
    pub const fn flip_bits(self) -> u32 {
        self.bits_at(6, 3)
    }
    pub fn set_flip_bits(&mut self, value: u32) {
        self.set_bits(6, 3, value & 3);
    }
    /// `flip : 2`
    #[must_use]
    pub const fn flip(self) -> AnmVmMirror {
        match AnmVmMirror::try_from_raw(self.bits_at(6, 3)) {
            Some(value) => value,
            None => AnmVmMirror::AnmVmMirrorNone,
        }
    }
    pub fn set_flip(&mut self, value: AnmVmMirror) {
        self.set_flip_bits(value as u32);
    }

    /// `anchor : 2`
    #[must_use]
    pub const fn anchor(self) -> AnmVmAnchor {
        match AnmVmAnchor::try_from_raw(self.bits_at(8, 3)) {
            Some(value) => value,
            None => AnmVmAnchor::AnmVmAnchorCenter,
        }
    }
    pub fn set_anchor(&mut self, value: AnmVmAnchor) {
        self.set_bits(8, 3, value as u32);
    }

    /// `moveInterpMode : 2` (not a flag despite being in the flags union).
    #[must_use]
    pub const fn move_interp_mode(self) -> AnmVmInterpMode {
        match AnmVmInterpMode::try_from_raw(self.bits_at(10, 3)) {
            Some(value) => value,
            None => AnmVmInterpMode::AnmVmInterpLinear,
        }
    }
    pub fn set_move_interp_mode(&mut self, value: AnmVmInterpMode) {
        self.set_bits(10, 3, value as u32);
    }

    /// `zWriteDisable : 1`
    #[must_use]
    pub const fn z_write_disable(self) -> bool {
        self.bits_at(12, 1) != 0
    }
    pub fn set_z_write_disable(&mut self, value: bool) {
        self.set_bits(12, 1, u32::from(value));
    }
    #[must_use]
    pub const fn z_write_state(self) -> AnmZWriteState {
        if self.z_write_disable() {
            AnmZWriteState::AnmZWriteStateOff
        } else {
            AnmZWriteState::AnmZWriteStateOn
        }
    }

    /// `isStopped : 1`
    #[must_use]
    pub const fn is_stopped(self) -> bool {
        self.bits_at(13, 1) != 0
    }
    pub fn set_is_stopped(&mut self, value: bool) {
        self.set_bits(13, 1, u32::from(value));
    }
}

/// `struct AnmVmBase` (0x90 bytes on the original 32-bit build).
// Note: no `PartialEq` derive — `ZunTimer` implements `PartialEq<i32>` only,
// so a struct containing one cannot derive `PartialEq` against itself.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct AnmVmBase {
    pub rotation: Float3,
    pub angle_vel: Float3,
    pub scale_y: f32,
    pub scale_x: f32,
    pub scale_interp_final_y: f32,
    pub scale_interp_final_x: f32,
    pub uv_scroll: Float2,
    pub script_time: ZunTimer,
    pub matrix: D3DXMATRIX,
    pub color: D3DCOLOR,
    pub flags: AnmVmFlags,
    pub color_interp_duration: i16,
    pub scale_interp_duration: i16,
    /// Not a bool/flag: multipurposed for Star Dust Reverie.
    pub auto_rotate: i16,
    pub pending_interrupt: i16,
    pub pos_interp_duration: i16,
    /// `alignment_padding(0x2)` in the C++ struct.
    pub alignment_padding: [u8; 2],
}

impl AnmVmBase {
    pub const ZERO: Self = Self {
        rotation: Float3 { x: 0.0, y: 0.0, z: 0.0 },
        angle_vel: Float3 { x: 0.0, y: 0.0, z: 0.0 },
        scale_y: 0.0,
        scale_x: 0.0,
        scale_interp_final_y: 0.0,
        scale_interp_final_x: 0.0,
        uv_scroll: Float2 { x: 0.0, y: 0.0 },
        script_time: ZunTimer { previous: 0, sub_frame: 0.0, current: 0 },
        matrix: D3DXMATRIX { m: [[0.0; 4]; 4] },
        color: 0,
        flags: AnmVmFlags { bits: 0 },
        color_interp_duration: 0,
        scale_interp_duration: 0,
        auto_rotate: 0,
        pending_interrupt: 0,
        pos_interp_duration: 0,
        alignment_padding: [0; 2],
    };

    /// Mirrors `AnmVmBase::Initialize()`.
    pub fn initialize(&mut self) {
        self.uv_scroll.x = 0.0;
        self.uv_scroll.y = 0.0;
        self.scale_interp_final_y = 0.0;
        self.scale_interp_final_x = 0.0;
        self.angle_vel.x = 0.0;
        self.angle_vel.y = 0.0;
        self.angle_vel.z = 0.0;
        self.rotation.x = 0.0;
        self.rotation.y = 0.0;
        self.rotation.z = 0.0;
        self.scale_y = 1.0;
        self.scale_x = 1.0;
        self.scale_interp_duration = 0;
        self.color_interp_duration = 0;
        self.color = COLOR_WHITE;
        self.matrix = D3DXMATRIX::identity();
        self.flags.set_flags(
            AnmVmFlagsEnum::AnmVmFlagsVisible as u16
                | AnmVmFlagsEnum::AnmVmFlagsVisibleOverride as u16,
        );
        self.auto_rotate = AnmAutoRotate::AnmAutoRotateOff as i16;
        self.pending_interrupt = 0;
        self.pos_interp_duration = 0;
        self.script_time.initialize();
    }
}

pub const DEFAULT_ANM_FONT_SIZE: i32 = 15;

/// `ANM_TEXT_SIZE(text, fontSize)` — Shift-JIS byte columns * `(f32)(fontSize)`.
#[must_use]
pub fn anm_text_size(text: &str, font_size: f32) -> f32 {
    let sjis_len: usize = text
        .chars()
        .map(|c| {
            if c.is_ascii() || ('\u{FF61}'..='\u{FF9F}').contains(&c) {
                1
            } else {
                2
            }
        })
        .sum();
    sjis_len as f32 * font_size
}

pub const NO_SPRITE: i32 = -1;

/// `IS_VALID_SPRITE_ID(spriteId)`
#[must_use]
pub const fn is_valid_sprite_id(sprite_id: i32) -> bool {
    sprite_id >= 0
}

/// `NO_SCRIPT` — used with both ANM and MSG.
pub const NO_SCRIPT: i32 = -1;

/// `IS_VALID_SCRIPT_ID(scriptId)`
#[must_use]
pub const fn is_valid_script_id(script_id: i32) -> bool {
    script_id >= 0
}

/// `struct AnmVm : AnmVmBase` (0x110 bytes on the original 32-bit build).
///
/// Raw pointers mirror the C++ `AnmRawInstr *` / `AnmLoadedSprite *` fields;
/// the VM borrows those objects from the animation manager, so it does not
/// own them.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AnmVm {
    pub base: AnmVmBase,
    pub pos: D3DXVECTOR3,
    pub scale_interp_initial_y: f32,
    pub scale_interp_initial_x: f32,
    pub scale_interp_time: ZunTimer,
    pub sprite_id: i16,
    pub base_sprite_id: i16,
    pub script_id: i16,
    /// `alignment_padding(0x2)` in the C++ struct.
    pub alignment_padding: [u8; 2],
    pub script: usize,
    pub current_instruction: usize,
    pub sprite: usize,
    /// Only alpha is actually interpolated in practice.
    pub color_interp_initial: D3DCOLOR,
    pub color_interp_final: D3DCOLOR,
    pub pos_interp_initial: D3DXVECTOR3,
    pub pos_interp_final: D3DXVECTOR3,
    pub offset: D3DXVECTOR3,
    pub pos_interp_time: ZunTimer,
    pub time_of_last_sprite_set: i32,
    pub color_interp_time: ZunTimer,
    pub font_width: u8,
    pub font_height: u8,
    /// `alignment_padding(0x2)` in the C++ struct.
    pub font_alignment_padding: [u8; 2],
}

impl AnmVm {
    pub const ZERO: Self = Self {
        base: AnmVmBase::ZERO,
        pos: D3DXVECTOR3::new(0.0, 0.0, 0.0),
        scale_interp_initial_y: 0.0,
        scale_interp_initial_x: 0.0,
        scale_interp_time: ZunTimer { previous: 0, sub_frame: 0.0, current: 0 },
        sprite_id: 0,
        base_sprite_id: 0,
        script_id: 0,
        alignment_padding: [0; 2],
        script: 0,
        current_instruction: 0,
        sprite: 0,
        color_interp_initial: 0,
        color_interp_final: 0,
        pos_interp_initial: D3DXVECTOR3::new(0.0, 0.0, 0.0),
        pos_interp_final: D3DXVECTOR3::new(0.0, 0.0, 0.0),
        offset: D3DXVECTOR3::new(0.0, 0.0, 0.0),
        pos_interp_time: ZunTimer { previous: 0, sub_frame: 0.0, current: 0 },
        time_of_last_sprite_set: 0,
        color_interp_time: ZunTimer { previous: 0, sub_frame: 0.0, current: 0 },
        font_width: 0,
        font_height: 0,
        font_alignment_padding: [0; 2],
    };
}

impl Default for AnmVm {
    /// The C++ constructor sets `spriteId = NO_SPRITE`; the other fields are
    /// zeroed/identity here so standalone use is deterministic.
    fn default() -> Self {
        Self {
            base: AnmVmBase::default(),
            pos: D3DXVECTOR3::default(),
            scale_interp_initial_y: 0.0,
            scale_interp_initial_x: 0.0,
            scale_interp_time: ZunTimer::default(),
            sprite_id: NO_SPRITE as i16,
            base_sprite_id: 0,
            script_id: 0,
            alignment_padding: [0; 2],
            script: 0,
            current_instruction: 0,
            sprite: 0,
            color_interp_initial: 0,
            color_interp_final: 0,
            pos_interp_initial: D3DXVECTOR3::default(),
            pos_interp_final: D3DXVECTOR3::default(),
            offset: D3DXVECTOR3::default(),
            pos_interp_time: ZunTimer::default(),
            time_of_last_sprite_set: 0,
            color_interp_time: ZunTimer::default(),
            font_width: 0,
            font_height: 0,
            font_alignment_padding: [0; 2],
        }
    }
}

impl AnmVm {
    /// `AnmVm::AnmVm()` — only sets `spriteId` to `NO_SPRITE`; call
    /// [`Self::initialize`] separately to mirror the C++ `AnmVmBase::Initialize()`.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn initialize(&mut self) {
        self.base.initialize();
    }

    /// `BOOL IsVisible()`
    #[must_use]
    pub fn is_visible(&self) -> BOOL {
        self.base.flags.is_visible() as BOOL
    }

    /// `void SetInvisible()`
    pub fn set_invisible(&mut self) {
        self.base.flags.set_is_visible(false);
    }

    /// `BOOL IsStopped()`
    #[must_use]
    pub fn is_stopped(&self) -> BOOL {
        self.base.flags.is_stopped() as BOOL
    }
}

impl Deref for AnmVm {
    type Target = AnmVmBase;
    fn deref(&self) -> &Self::Target {
        &self.base
    }
}

impl DerefMut for AnmVm {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.base
    }
}

#[cfg(test)]
mod tests {
    use std::mem::{offset_of, size_of};

    use super::*;

    #[test]
    fn enum_values() {
        assert_eq!(AnmOpcode::AnmOpcodeAnmDelete as u8, 0);
        assert_eq!(AnmOpcode::AnmOpcodeFlagDisableZWrite as u8, 31);
        assert_eq!(
            AnmOpcode::try_from_raw(31),
            Some(AnmOpcode::AnmOpcodeFlagDisableZWrite)
        );
        assert_eq!(AnmOpcode::try_from_raw(32), None);
        assert_eq!(AnmVmFlagsEnum::AnmVmFlagsIsStopped as i32, 1 << 13);
        assert_eq!(AnmVmFlagsEnum::AnmVmFlagsZWriteDisable as i32, 1 << 12);
        assert_eq!(AnmBlendMode::AnmBlendModeNotSet as i32, -1);
        assert_eq!(AnmColorOp::AnmColorOpAdd as i32, 1);
        assert_eq!(AnmZWriteState::AnmZWriteStateNotSet as i32, -1);
        assert_eq!(AnmZWriteState::AnmZWriteStateOn as i32, 0);
        assert_eq!(AnmZWriteState::AnmZWriteStateOff as i32, 1);
        assert_eq!(AnmVmAnchor::AnmVmAnchorTopLeft as i32, 3);
        assert_eq!(AnmVmInterpMode::AnmVmInterpDecelerateFast as i32, 2);
        assert_eq!(AnmVertexShader::AnmVertexShaderNotSet as i32, -1);
        assert_eq!(AnmAutoRotate::AnmAutoRotateBillboard as i32, 2);
    }

    #[test]
    fn loaded_sprite_field_order() {
        assert!(offset_of!(AnmLoadedSprite, texture_id) < offset_of!(AnmLoadedSprite, bounds));
        assert!(offset_of!(AnmLoadedSprite, bounds) < offset_of!(AnmLoadedSprite, texture_height));
        assert!(offset_of!(AnmLoadedSprite, texture_height) < offset_of!(AnmLoadedSprite, uv));
        assert!(offset_of!(AnmLoadedSprite, uv) < offset_of!(AnmLoadedSprite, height));
        assert!(offset_of!(AnmLoadedSprite, height) < offset_of!(AnmLoadedSprite, unique_id));
        assert_eq!(NO_TEXTURE, -1);
        assert!(is_valid_texture_id(0));
        assert!(!is_valid_texture_id(NO_TEXTURE));
    }

    #[test]
    fn raw_instr_header_layout() {
        assert_eq!(AnmRawInstr::HEADER_SIZE, 4);
        assert_eq!(size_of::<[u8; 0]>(), 0);
        // The flexible-array bytes start right after `args_size`.
        assert_eq!(
            offset_of!(AnmRawInstr, args),
            offset_of!(AnmRawInstr, args_size) + 1
        );
    }

    #[test]
    fn flags_bitfields_round_trip() {
        let mut flags = AnmVmFlags::default();
        flags.set_flags(AnmVmFlagsEnum::AnmVmFlagsVisible as u16);
        assert_eq!(flags.flags(), 1);
        assert!(flags.is_visible());
        assert!(!flags.is_stopped());
        flags.set_is_stopped(true);
        flags.set_flip(AnmVmMirror::AnmVmMirrorY);
        flags.set_anchor(AnmVmAnchor::AnmVmAnchorTopLeft);
        flags.set_move_interp_mode(AnmVmInterpMode::AnmVmInterpDecelerateSlow);
        flags.set_z_write_disable(true);
        flags.set_position_mode(AnmPositionMode::AnmPositionModeUseOffset);
        assert!(flags.is_stopped());
        assert_eq!(flags.flip(), AnmVmMirror::AnmVmMirrorY);
        assert_eq!(flags.anchor(), AnmVmAnchor::AnmVmAnchorTopLeft);
        assert_eq!(
            flags.move_interp_mode(),
            AnmVmInterpMode::AnmVmInterpDecelerateSlow
        );
        assert_eq!(flags.z_write_state(), AnmZWriteState::AnmZWriteStateOff);
        assert_eq!(
            flags.position_mode(),
            AnmPositionMode::AnmPositionModeUseOffset
        );
        // bits 0,5,7,8,9,10,12,13 are set by the accessors above.
        assert_eq!(flags.flags(), 0x37a1);
        // Toggling both mirror bits yields the unnamed value 3.
        flags.set_flip(AnmVmMirror::AnmVmMirrorNone);
        flags.set_flip_bits(flags.flip_bits() ^ (AnmVmMirror::AnmVmMirrorX as u32));
        flags.set_flip_bits(flags.flip_bits() ^ (AnmVmMirror::AnmVmMirrorY as u32));
        assert_eq!(flags.flip_bits(), 3);
        assert_eq!(flags.flip(), AnmVmMirror::AnmVmMirrorNone);
        // The upper half of the union is not clobbered by writing `flags`.
        flags.bits = 0xffff_0000;
        flags.set_flags(0);
        assert_eq!(flags.bits, 0xffff_0000);
    }

    #[test]
    fn vm_field_order() {
        assert_eq!(offset_of!(AnmVm, base), 0);
        assert!(offset_of!(AnmVmBase, rotation) < offset_of!(AnmVmBase, angle_vel));
        assert!(offset_of!(AnmVmBase, angle_vel) < offset_of!(AnmVmBase, scale_y));
        assert!(offset_of!(AnmVmBase, uv_scroll) < offset_of!(AnmVmBase, script_time));
        assert!(offset_of!(AnmVmBase, script_time) < offset_of!(AnmVmBase, matrix));
        assert!(offset_of!(AnmVmBase, matrix) < offset_of!(AnmVmBase, flags));
        assert!(offset_of!(AnmVmBase, flags) < offset_of!(AnmVmBase, color_interp_duration));
        // Trailing fields follow the base in declaration order on every target.
        assert!(offset_of!(AnmVm, pos) >= size_of::<AnmVmBase>());
        assert!(offset_of!(AnmVm, pos) < offset_of!(AnmVm, scale_interp_initial_y));
        assert!(offset_of!(AnmVm, sprite_id) < offset_of!(AnmVm, script));
        assert!(offset_of!(AnmVm, script) < offset_of!(AnmVm, current_instruction));
        assert!(offset_of!(AnmVm, current_instruction) < offset_of!(AnmVm, sprite));
        assert!(offset_of!(AnmVm, color_interp_initial) < offset_of!(AnmVm, pos_interp_initial));
        assert!(offset_of!(AnmVm, pos_interp_time) < offset_of!(AnmVm, time_of_last_sprite_set));
        assert!(offset_of!(AnmVm, time_of_last_sprite_set) < offset_of!(AnmVm, color_interp_time));
        assert!(offset_of!(AnmVm, color_interp_time) < offset_of!(AnmVm, font_width));
    }

    #[test]
    fn initialize_matches_cpp() {
        let mut vm = AnmVm::new();
        assert_eq!(vm.sprite_id, NO_SPRITE as i16);
        vm.initialize();
        assert_eq!(vm.uv_scroll.x, 0.0);
        assert_eq!(vm.scale_x, 1.0);
        assert_eq!(vm.scale_y, 1.0);
        assert_eq!(vm.color, COLOR_WHITE);
        assert_eq!(vm.matrix, D3DXMATRIX::identity());
        assert_eq!(vm.flags.flags(), 3);
        assert_eq!(vm.auto_rotate, AnmAutoRotate::AnmAutoRotateOff as i16);
        assert_eq!(vm.script_time.current, 0);
        assert_eq!(vm.script_time.previous, -1);
        assert_eq!(vm.is_visible(), 1);
        vm.set_invisible();
        assert_eq!(vm.is_visible(), 0);
    }

    // Structs without pointers keep their original size on 64-bit hosts too,
    // but every size assertion is gated to the original 32-bit target.
    #[cfg(target_pointer_width = "32")]
    #[test]
    fn original_sizes() {
        assert_eq!(size_of::<AnmLoadedSprite>(), 0x38);
        assert_eq!(size_of::<AnmRawInstr>(), 0x4);
        assert_eq!(size_of::<AnmVmFlags>(), 0x4);
        assert_eq!(size_of::<AnmVmBase>(), 0x90);
        assert_eq!(size_of::<AnmVm>(), 0x110);
    }
}
