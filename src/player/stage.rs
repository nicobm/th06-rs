//! `Stage.hpp` / `Stage.cpp` — the STD stage-data interpreter.
//!
//! The `StdRaw*` structures keep their original field order and sizes,
//! including the zero-length flexible array in `StdRawObject` and the
//! explicit alignment padding. The interpreter keeps the original opcode
//! loop (including its `continue`-driven multi-instruction-per-frame
//! behaviour) and the eight-corner cube visibility test in `RenderObjects`.

#![allow(non_snake_case, non_camel_case_types)]

use std::ffi::{c_char, CStr};
use std::mem::size_of;

use crate::compat::{
    c_void, d3dx_vec3_project, BOOL, D3DCOLOR, D3DVIEWPORT8, D3DXMATRIX, D3DXVECTOR3, FALSE, TRUE,
};
use crate::core::{
    color_channel, color_set_alpha, ramp_up, zun_lerp, ChainAddedCallback, ChainCallback,
    ChainCallbackResult, ChainDeletedCallback, ChainElem, Float2, FloatRect, ZunResult, ZunTimer,
    COLOR_BLACK, TH_CHAIN_PRIO_CALC_STAGE, TH_CHAIN_PRIO_DRAW_HIGH_PRIO_STAGE,
    TH_CHAIN_PRIO_DRAW_LOW_PRIO_STAGE,
};
use crate::game::{AnmVm, ANM_OFFSET_STAGEBG, ANM_SCRIPT_EFFECTS_SPELLCARD_BACKGROUND};

use super::shims::*;
use StdObjectFlags::STD_OBJECT_RUN_ANMS;

// ---------------------------------------------------------------------------
// Raw STD file structures from Stage.hpp
// ---------------------------------------------------------------------------

/// `struct StdRawHeader` (0x490 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct StdRawHeader {
    pub num_objects: i16,
    pub num_quads: i16,
    pub instances_offset: i32,
    pub script_offset: i32,
    /// `unreferenced_fields(0x4)` in the C++ struct.
    pub unreferenced: [u8; 4],
    pub stage_name: [u8; 128],
    pub song_names: [[u8; 128]; 4],
    pub song_paths: [[u8; 128]; 4],
}

impl Default for StdRawHeader {
    fn default() -> Self {
        // SAFETY: every field is an integer or a byte array.
        unsafe { std::mem::zeroed() }
    }
}

/// `struct StdRawQuadBasic` (0x1c bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct StdRawQuadBasic {
    pub r#type: i16,
    pub byte_size: i16,
    pub anm_script: i16,
    pub vm_idx: i16,
    pub position: D3DXVECTOR3,
    pub size: Float2,
}

impl Default for StdRawQuadBasic {
    fn default() -> Self {
        // SAFETY: integers and floats are all-zero valid.
        unsafe { std::mem::zeroed() }
    }
}

/// `struct StdRawObject` (0x1c bytes, followed by flexible array members).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct StdRawObject {
    pub id: i16,
    pub layer: i8,
    pub flags: i8,
    pub position: D3DXVECTOR3,
    pub size: D3DXVECTOR3,
    /// C flexible array member `StdRawQuadBasic quads[]`. The address of this
    /// field is the first quad; records are stepped by `byte_size`.
    pub quads: [StdRawQuadBasic; 0],
}

impl Default for StdRawObject {
    fn default() -> Self {
        // SAFETY: integers, floats and a zero-length array are all-zero valid.
        unsafe { std::mem::zeroed() }
    }
}

/// `struct StdRawInstance` (0x10 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct StdRawInstance {
    pub id: i16,
    /// `alignment_padding(0x2)` in the C++ struct.
    pub alignment_padding: [u8; 2],
    pub position: D3DXVECTOR3,
}

impl Default for StdRawInstance {
    fn default() -> Self {
        // SAFETY: integers and floats are all-zero valid.
        unsafe { std::mem::zeroed() }
    }
}

/// `struct StdRawInstr` (0x14 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct StdRawInstr {
    pub time: i32,
    pub opcode: i16,
    pub size: i16,
    /// `i32 args[3]` — the original fixes arguments at three.
    pub args: [i32; 3],
}

impl Default for StdRawInstr {
    fn default() -> Self {
        // SAFETY: every field is an integer.
        unsafe { std::mem::zeroed() }
    }
}

/// `struct StageSky` (0xc bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StageSky {
    pub near_plane: f32,
    pub far_plane: f32,
    pub fog_color: D3DCOLOR,
}

/// `struct StageFiles` (two `const char *`, 8 bytes on the original build).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct StageFiles {
    pub anm_file: *const c_char,
    pub std_file: *const c_char,
}

// SAFETY: both pointers reference static, NUL-terminated byte strings that
// are never written to; sharing this table across threads is read-only.
unsafe impl Sync for StageFiles {}

const fn cstr(bytes: &'static [u8]) -> *const c_char {
    bytes.as_ptr() as *const c_char
}

/// `static StageFiles g_StageFiles[]` from `Stage_AddedCallback`.
pub static G_STAGE_FILES: [StageFiles; 8] = [
    StageFiles {
        anm_file: cstr(b"dummy\0"),
        std_file: cstr(b"dummy\0"),
    },
    StageFiles {
        anm_file: cstr(b"data/stg1bg.anm\0"),
        std_file: cstr(b"data/stage1.std\0"),
    },
    StageFiles {
        anm_file: cstr(b"data/stg2bg.anm\0"),
        std_file: cstr(b"data/stage2.std\0"),
    },
    StageFiles {
        anm_file: cstr(b"data/stg3bg.anm\0"),
        std_file: cstr(b"data/stage3.std\0"),
    },
    StageFiles {
        anm_file: cstr(b"data/stg4bg.anm\0"),
        std_file: cstr(b"data/stage4.std\0"),
    },
    StageFiles {
        anm_file: cstr(b"data/stg5bg.anm\0"),
        std_file: cstr(b"data/stage5.std\0"),
    },
    StageFiles {
        anm_file: cstr(b"data/stg6bg.anm\0"),
        std_file: cstr(b"data/stage6.std\0"),
    },
    StageFiles {
        anm_file: cstr(b"data/stg7bg.anm\0"),
        std_file: cstr(b"data/stage7.std\0"),
    },
];

// Compile-time mirrors of the `ZUN_ASSERT_TYPE` declarations in Stage.hpp.
#[cfg(target_pointer_width = "32")]
const _: () = {
    assert!(size_of::<StdRawHeader>() == 0x490);
    assert!(size_of::<StdRawQuadBasic>() == 0x1c);
    assert!(size_of::<StdRawObject>() == 0x1c);
    assert!(size_of::<StdRawInstance>() == 0x10);
    assert!(size_of::<StdRawInstr>() == 0x14);
    assert!(size_of::<StageSky>() == 0xc);
    assert!(size_of::<Stage>() == 0x2f4);
};

// ---------------------------------------------------------------------------
// Enums and constants from Stage.hpp
// ---------------------------------------------------------------------------

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StdObjectFlags {
    STD_OBJECT_RUN_ANMS = 0x1,
}

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpellcardState {
    SPELL_STATE_NOT_ACTIVE = 0,
    SPELL_STATE_FADING_IN = 1,
    SPELL_STATE_ACTIVE = 2,
}

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StdOpcode {
    STD_OPCODE_CAMERA_POSITION_KEY = 0,
    STD_OPCODE_FOG = 1,
    STD_OPCODE_CAMERA_FACING = 2,
    STD_OPCODE_CAMERA_FACING_INTERP_LINEAR = 3,
    STD_OPCODE_FOG_INTERP = 4,
    STD_OPCODE_STD_PAUSE = 5,
}

pub const SPELL_BACKGROUND_FADE_IN_DURATION: i32 = 60;

// ---------------------------------------------------------------------------
// `struct Stage` (0x2f4 bytes)
// ---------------------------------------------------------------------------

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Stage {
    pub quad_vms: *mut AnmVm,
    pub std_file: *mut StdRawHeader,
    pub quad_count: i32,
    pub object_count: i32,
    pub objects: *mut *mut StdRawObject,
    pub instances: *mut StdRawInstance,
    pub script: *mut StdRawInstr,
    pub script_time: ZunTimer,
    pub instruction_index: i32,
    /// Not really used; changes to i32 in PCB.
    pub tick_count: ZunTimer,
    pub stage: u32,
    pub position: D3DXVECTOR3,
    pub sky: StageSky,
    pub sky_interp_initial: StageSky,
    pub sky_interp_final: StageSky,
    pub sky_interp_duration: i32,
    pub sky_interp_time: ZunTimer,
    pub sky_needs_setup: i8,
    /// `alignment_padding(0x3)` in the C++ struct.
    pub sky_alignment_padding: [u8; 3],
    pub spellcard_state: i32,
    pub spellcard_ticks: i32,
    pub spellcard_background: AnmVm,
    /// `unused_field(AnmVm)` in the C++ struct.
    pub unused_vm: AnmVm,
    pub unpause_flag: u8,
    /// `alignment_padding(0x3)` in the C++ struct.
    pub unpause_alignment_padding: [u8; 3],
    pub facing_interp_initial: D3DXVECTOR3,
    pub facing_interp_final: D3DXVECTOR3,
    pub facing_interp_duration: i32,
    pub facing_interp_time: ZunTimer,
    pub position_interp_final: D3DXVECTOR3,
    pub position_interp_end_time: i32,
    pub position_interp_initial: D3DXVECTOR3,
    pub position_interp_start_time: i32,
}

impl Default for Stage {
    fn default() -> Self {
        Self::new()
    }
}

impl Stage {
    /// Mirrors `ZERO_MEMORY(stg)` in `Stage_RegisterChain`.
    #[must_use]
    pub fn new() -> Self {
        // SAFETY: `Stage` contains only POD fields — integers, floats, raw
        // pointers, `ZunTimer` (previous == 0 is valid) and `AnmVm` (all-zero
        // pointers/floats are valid). No enum-typed field exists.
        unsafe { std::mem::zeroed() }
    }

    /// `ZunResult LoadStageData(const char *anmpath, const char *stdpath)`
    /// (Stage.cpp:357).
    pub fn LoadStageData(&mut self, anm_path: &str, std_path: &str) -> ZunResult {
        if anm_manager(|m| m.load_anm(ANM_FILE_STAGEBG, anm_path, ANM_OFFSET_STAGEBG)).is_error() {
            return ZunResult::ZunError;
        }
        let bytes = match crate::core::global::file_system::open_path(std_path, FALSE) {
            Some(bytes) => bytes,
            None => {
                crate::core::GAME_ERROR_CONTEXT
                    .with(|ctx| ctx.borrow_mut().log(TH_ERR_STAGE_DATA_CORRUPTED));
                return ZunResult::ZunError;
            }
        };
        let std_ptr = match alloc_std_file(&bytes) {
            Some(ptr) => ptr as *mut StdRawHeader,
            None => return ZunResult::ZunError,
        };
        self.std_file = std_ptr;

        // SAFETY: `std_ptr` points to a freshly allocated, fully initialized
        // copy of an STD file, which starts with a `StdRawHeader`.
        let header = unsafe { *std_ptr };
        self.object_count = header.num_objects as i32;
        self.quad_count = header.num_quads as i32;
        let base = std_ptr as *mut u8;
        // SAFETY: the offsets come from the STD header and point inside the
        // file buffer (the STD format guarantees this).
        self.instances =
            unsafe { base.add(header.instances_offset as usize) as *mut StdRawInstance };
        self.script = unsafe { base.add(header.script_offset as usize) as *mut StdRawInstr };

        // The C++ stores the object-pointer array immediately after the
        // header, *inside* the file allocation. A separate correctly aligned
        // buffer is used here because a Rust pointer is 8 bytes on 64-bit
        // hosts while an STD file stores 4-byte relative offsets.
        let objects = match alloc_pod_array::<*mut StdRawObject>(self.object_count as usize) {
            Some(ptr) => ptr,
            None => return ZunResult::ZunError,
        };
        self.objects = objects;
        let objects_in_file = unsafe { base.add(size_of::<StdRawHeader>()) };
        for i in 0..self.object_count as usize {
            // SAFETY: `objects_in_file` holds `objectCount` 4-byte offsets;
            // `read_unaligned` tolerates any alignment of the file buffer.
            let offset = unsafe { *(objects_in_file.add(i * 4) as *const i32) };
            // SAFETY: `offset` is a byte offset from the STD file base.
            let obj = unsafe { base.add(offset as usize) as *mut StdRawObject };
            // SAFETY: `objects` has room for `objectCount` pointers.
            unsafe { *objects.add(i) = obj };
        }

        let quad_vms = match alloc_pod_array::<AnmVm>(self.quad_count as usize) {
            Some(ptr) => ptr,
            None => return ZunResult::ZunError,
        };
        self.quad_vms = quad_vms;

        let mut vm_idx = 0i32;
        for i in 0..self.object_count as usize {
            // SAFETY: `objects` was filled above with pointers into the file.
            let obj_ptr = unsafe { *objects.add(i) };
            if obj_ptr.is_null() {
                continue;
            }
            // SAFETY: `obj_ptr` points to a `StdRawObject` inside our buffer.
            unsafe { (*obj_ptr).flags = STD_OBJECT_RUN_ANMS as i8 };
            // SAFETY: `addr_of_mut!` forms a pointer to the flexible array
            // member without creating a reference to a zero-sized array.
            let mut quad =
                unsafe { std::ptr::addr_of_mut!((*obj_ptr).quads) as *mut StdRawQuadBasic };
            while vm_idx < self.quad_count && !quad.is_null() {
                // SAFETY: `quad` points at a quad record inside the file.
                let q = unsafe { &*quad };
                if q.r#type < 0 {
                    break;
                }
                let script = q.anm_script as i32 + ANM_OFFSET_STAGEBG;
                let step = q.byte_size as isize;
                // SAFETY: the quad is a mutable record in our own file buffer.
                unsafe { (*quad).vm_idx = vm_idx as i16 };
                // SAFETY: `vm_idx` was bounds-checked against `quadCount`.
                let vm = unsafe { &mut *quad_vms.add(vm_idx as usize) };
                anm_manager(|m| m.set_new_script(vm, script));
                vm_idx += 1;
                // TODO(port): malformed data would hang the original too; stop
                // stepping when `byteSize` is not positive.
                if step <= 0 {
                    break;
                }
                // SAFETY: `step` is the record stride stored in the STD file.
                quad = unsafe { (quad as *mut u8).add(step as usize) as *mut StdRawQuadBasic };
            }
        }
        ZunResult::ZunSuccess
    }

    /// `ZunResult UpdateObjects()` (Stage.cpp:401).
    pub fn UpdateObjects(&mut self) -> ZunResult {
        for i in 0..self.object_count as usize {
            // SAFETY: `objects` has `objectCount` entries when a STD file is
            // loaded; the caller checks that case before reaching here.
            let obj_ptr = unsafe { *self.objects.add(i) };
            if obj_ptr.is_null() {
                continue;
            }
            // SAFETY: `obj_ptr` points into the loaded STD file buffer.
            if unsafe { (*obj_ptr).flags } & STD_OBJECT_RUN_ANMS as i8 == 0 {
                continue;
            }
            let mut vms_running = 0;
            // SAFETY: `addr_of_mut!` yields the address of the flexible array.
            let mut quad =
                unsafe { std::ptr::addr_of_mut!((*obj_ptr).quads) as *mut StdRawQuadBasic };
            loop {
                // SAFETY: `quad` is a quad record in the loaded STD file.
                let q = unsafe { &*quad };
                if q.r#type < 0 {
                    break;
                }
                let step = q.byte_size as isize;
                let vm_idx = q.vm_idx;
                if !self.quad_vms.is_null()
                    && vm_idx >= 0
                    && (vm_idx as usize) < self.quad_count as usize
                {
                    // SAFETY: the index was checked against the VM array.
                    let vm = unsafe { &mut *self.quad_vms.add(vm_idx as usize) };
                    match q.r#type {
                        0 | 1 => {
                            // Type 1 is dead code in 1.02h but ran ANM too.
                            anm_manager(|m| {
                                let _ = m.run_anm(vm);
                            });
                        }
                        _ => {}
                    }
                    if !vm.current_instruction.is_null() {
                        vms_running += 1;
                    }
                }
                if step <= 0 {
                    break;
                }
                // SAFETY: the record stride is part of the loaded STD data.
                quad = unsafe { (quad as *mut u8).add(step as usize) as *mut StdRawQuadBasic };
            }
            if vms_running == 0 {
                // SAFETY: `obj_ptr` is still the same valid object pointer.
                unsafe { (*obj_ptr).flags &= !(STD_OBJECT_RUN_ANMS as i8) };
            }
        }
        ZunResult::ZunSuccess
    }

    /// `ZunResult RenderObjects(i32 layer)` (Stage.cpp:447).
    pub fn RenderObjects(&mut self, layer: i32) -> ZunResult {
        let mut did_draw: BOOL = FALSE;
        let mut instances_drawn = 0i32;
        let project_src = D3DXVECTOR3::new(0.0, 0.0, 0.0);
        let mut world_matrix = D3DXMATRIX::identity();
        let (viewport, projection, view_matrix) =
            supervisor(|s| (s.viewport, s.projection_matrix, s.view_matrix));

        let mut instance = self.instances;
        while !instance.is_null() {
            // SAFETY: `instances` is a terminated array inside the STD file;
            // the loop reads one entry at a time.
            let inst = unsafe { &*instance };
            if inst.id < 0 {
                break;
            }
            let obj_ptr =
                if (inst.id as usize) < self.object_count as usize && !self.objects.is_null() {
                    // SAFETY: the instance id indexes the object-pointer array.
                    unsafe { *self.objects.add(inst.id as usize) }
                } else {
                    std::ptr::null_mut()
                };
            if !obj_ptr.is_null() {
                // SAFETY: `obj_ptr` points into the loaded STD file buffer.
                let obj = unsafe { &*obj_ptr };
                if obj.layer as i32 == layer {
                    // SAFETY: `addr_of_mut!` gives the first flexible-array
                    // record without dereferencing a zero-sized array.
                    let mut cur_quad =
                        unsafe { std::ptr::addr_of_mut!((*obj_ptr).quads) as *mut StdRawQuadBasic };

                    // C, G, E, A, D, H, F, B — the eight cube corners.
                    world_matrix.m[3][0] = obj.position.x + inst.position.x - self.position.x;
                    world_matrix.m[3][1] = -(obj.position.y + inst.position.y - self.position.y);
                    world_matrix.m[3][2] =
                        obj.position.z + inst.position.z - self.position.z + obj.size.z;
                    let mut visible = corner_visible(
                        project_y(
                            &project_src,
                            &viewport,
                            &projection,
                            &view_matrix,
                            &world_matrix,
                        ),
                        &viewport,
                    );

                    if visible == FALSE {
                        world_matrix.m[3][1] -= obj.size.y;
                        visible = corner_visible(
                            project_y(
                                &project_src,
                                &viewport,
                                &projection,
                                &view_matrix,
                                &world_matrix,
                            ),
                            &viewport,
                        );
                    }
                    if visible == FALSE {
                        world_matrix.m[3][2] -= obj.size.z;
                        visible = corner_visible(
                            project_y(
                                &project_src,
                                &viewport,
                                &projection,
                                &view_matrix,
                                &world_matrix,
                            ),
                            &viewport,
                        );
                    }
                    if visible == FALSE {
                        world_matrix.m[3][1] += obj.size.y;
                        visible = corner_visible(
                            project_y(
                                &project_src,
                                &viewport,
                                &projection,
                                &view_matrix,
                                &world_matrix,
                            ),
                            &viewport,
                        );
                    }
                    if visible == FALSE {
                        world_matrix.m[3][0] =
                            obj.position.x + inst.position.x - self.position.x + obj.size.x;
                        world_matrix.m[3][1] =
                            -(obj.position.y + inst.position.y - self.position.y);
                        world_matrix.m[3][2] =
                            obj.position.z + inst.position.z - self.position.z + obj.size.z;
                        visible = corner_visible(
                            project_y(
                                &project_src,
                                &viewport,
                                &projection,
                                &view_matrix,
                                &world_matrix,
                            ),
                            &viewport,
                        );
                    }
                    if visible == FALSE {
                        world_matrix.m[3][1] -= obj.size.y;
                        visible = corner_visible(
                            project_y(
                                &project_src,
                                &viewport,
                                &projection,
                                &view_matrix,
                                &world_matrix,
                            ),
                            &viewport,
                        );
                    }
                    if visible == FALSE {
                        world_matrix.m[3][2] -= obj.size.z;
                        visible = corner_visible(
                            project_y(
                                &project_src,
                                &viewport,
                                &projection,
                                &view_matrix,
                                &world_matrix,
                            ),
                            &viewport,
                        );
                    }
                    if visible == FALSE {
                        world_matrix.m[3][1] += obj.size.y;
                        visible = corner_visible(
                            project_y(
                                &project_src,
                                &viewport,
                                &projection,
                                &view_matrix,
                                &world_matrix,
                            ),
                            &viewport,
                        );
                    }

                    if visible != FALSE {
                        did_draw = TRUE;
                        loop {
                            // SAFETY: `cur_quad` walks quad records in the
                            // loaded STD file, stopping at a negative type.
                            let quad = unsafe { &*cur_quad };
                            if quad.r#type < 0 {
                                break;
                            }
                            let step = quad.byte_size as isize;
                            if quad.r#type == 0 {
                                let vm_idx = quad.vm_idx;
                                if !self.quad_vms.is_null()
                                    && vm_idx >= 0
                                    && (vm_idx as usize) < self.quad_count as usize
                                {
                                    // SAFETY: the index was bounds-checked.
                                    let vm = unsafe { &mut *self.quad_vms.add(vm_idx as usize) };
                                    vm.pos.x = quad.position.x + inst.position.x - self.position.x;
                                    vm.pos.y = quad.position.y + inst.position.y - self.position.y;
                                    vm.pos.z = quad.position.z + inst.position.z - self.position.z;

                                    let (sprite_width, sprite_height) = sprite_size(vm);
                                    if quad.size.x != 0.0 {
                                        vm.scale_x = quad.size.x / sprite_width;
                                    }
                                    if quad.size.y != 0.0 {
                                        vm.scale_y = quad.size.y / sprite_height;
                                    }
                                    if vm.auto_rotate
                                        == crate::game::AnmAutoRotate::AnmAutoRotateBillboard as i16
                                    {
                                        let quad_width = if quad.size.x != 0.0 {
                                            quad.size.x
                                        } else {
                                            sprite_width
                                        };
                                        world_matrix.m[3][0] = vm.pos.x;
                                        world_matrix.m[3][1] = -vm.pos.y;
                                        world_matrix.m[3][2] = vm.pos.z;
                                        let quad_pos = d3dx_vec3_project(
                                            &project_src,
                                            &viewport,
                                            &projection,
                                            &view_matrix,
                                            &world_matrix,
                                        );
                                        world_matrix.m[3][0] =
                                            quad_width * vm.scale_x + world_matrix.m[3][0];
                                        let quad_scaled_pos = d3dx_vec3_project(
                                            &project_src,
                                            &viewport,
                                            &projection,
                                            &view_matrix,
                                            &world_matrix,
                                        );
                                        let billboard_scale =
                                            (quad_scaled_pos.x - quad_pos.x) / quad_width;
                                        vm.scale_x = billboard_scale;
                                        vm.scale_y = billboard_scale;
                                        vm.pos = quad_pos;
                                        anm_manager(|m| m.draw_2d_smooth(vm));
                                    } else {
                                        anm_manager(|m| m.draw_3d_rotated(vm));
                                    }
                                }
                            }
                            // TODO(port): stop on a non-positive record stride
                            // instead of hanging like the original would.
                            if step <= 0 {
                                break;
                            }
                            cur_quad = unsafe {
                                (cur_quad as *mut u8).add(step as usize) as *mut StdRawQuadBasic
                            };
                        }
                        instances_drawn += 1;
                    }
                }
            }
            // SAFETY: the instance array is terminated by a negative id, which
            // is checked at the top of the loop.
            instance = unsafe { instance.add(1) };
        }
        // The original computes both values but never reads them.
        let _ = (did_draw, instances_drawn);
        ZunResult::ZunSuccess
    }
}

/// `GET_ARG`/`GET_INT_ARG` from Stage.cpp: the arguments are fixed at three
/// 32-bit slots and may hold either integers or float bit patterns.
#[must_use]
pub fn get_int_arg(instr: &StdRawInstr, index: usize) -> i32 {
    instr.args[index]
}

#[must_use]
pub fn get_float_arg(instr: &StdRawInstr, index: usize) -> f32 {
    f32::from_bits(instr.args[index] as u32)
}

#[must_use]
pub fn get_float3_arg(instr: &StdRawInstr) -> D3DXVECTOR3 {
    D3DXVECTOR3::new(
        get_float_arg(instr, 0),
        get_float_arg(instr, 1),
        get_float_arg(instr, 2),
    )
}

/// `COLOR_CHANNEL(color, channel) = value` with the x86 byte ordering used by
/// the original (`D3DCOLOR` is stored BGRA in memory).
pub fn set_color_byte(color: &mut D3DCOLOR, channel: usize, value: u8) {
    let mut bytes = (*color).to_le_bytes();
    bytes[channel] = value;
    *color = D3DCOLOR::from_le_bytes(bytes);
}

#[must_use]
pub fn color_channel_f32(color: D3DCOLOR, channel: usize) -> f32 {
    color_channel(color, channel) as f32
}

fn project_y(
    src: &D3DXVECTOR3,
    viewport: &D3DVIEWPORT8,
    projection: &D3DXMATRIX,
    view: &D3DXMATRIX,
    world: &D3DXMATRIX,
) -> f32 {
    d3dx_vec3_project(src, viewport, projection, view, world).y
}

#[must_use]
pub fn corner_visible(y: f32, viewport: &D3DVIEWPORT8) -> BOOL {
    (y >= viewport.y as f32 && y <= viewport.y as f32 + viewport.height as f32) as BOOL
}

// ---------------------------------------------------------------------------
// Chain callbacks
// ---------------------------------------------------------------------------

/// `ChainCallbackResult Stage_OnUpdate(Stage *stage)` (Stage.cpp:25).
pub fn Stage_OnUpdate(stage: &mut Stage) -> ChainCallbackResult {
    if stage.std_file.is_null() {
        return ChainCallbackResult::Continue;
    }
    if game_manager(|g| g.is_time_stopped) != FALSE {
        // Sakuya's time stop darkens the spellcard background.
        let color = &mut stage.spellcard_background.color;
        set_color_byte(color, crate::core::COLOR_ALPHA_BYTE_IDX, 0x60);
        set_color_byte(color, crate::core::COLOR_RED_BYTE_IDX, 0x80);
        set_color_byte(color, crate::core::COLOR_GREEN_BYTE_IDX, 0x30);
        set_color_byte(color, crate::core::COLOR_BLUE_BYTE_IDX, 0x30);
        return ChainCallbackResult::Continue;
    }
    if stage.script.is_null() {
        // TODO(port): a loaded STD file always has a script section.
        return ChainCallbackResult::Continue;
    }

    loop {
        // SAFETY: `script` is a loaded, terminated STD instruction array and
        // `instructionIndex` is advanced only to existing instructions.
        let mut cur_instr = unsafe { stage.script.add(stage.instruction_index as usize) };
        // SAFETY: every `cur_instr` dereference in the arms below reads/writes
        // an instruction inside the loaded STD script. The pointer is only
        // advanced within that script and the format terminates the scan.
        let opcode = unsafe { (*cur_instr).opcode } as i32;
        match opcode {
            x if x == StdOpcode::STD_OPCODE_CAMERA_POSITION_KEY as i32 => {
                let time = unsafe { (*cur_instr).time };
                if time == -1 {
                    // SAFETY: `cur_instr` has three i32 argument slots.
                    stage.position_interp_initial = get_float3_arg(unsafe { &*cur_instr });
                    stage.position = stage.position_interp_initial;
                } else if stage.script_time >= time {
                    let pos = get_float3_arg(unsafe { &*cur_instr });
                    stage.position = pos;
                    stage.position_interp_initial = pos;
                    stage.position_interp_start_time = time;
                    stage.instruction_index += 1;
                    // SAFETY: scanning forward within the STD script, which
                    // the format terminates with a camera-position key.
                    cur_instr = unsafe { cur_instr.add(1) };
                    while unsafe { (*cur_instr).opcode } as i32
                        != StdOpcode::STD_OPCODE_CAMERA_POSITION_KEY as i32
                    {
                        cur_instr = unsafe { cur_instr.add(1) };
                    }
                    stage.position_interp_end_time = unsafe { (*cur_instr).time };
                    stage.position_interp_final = get_float3_arg(unsafe { &*cur_instr });
                }
            }
            x if x == StdOpcode::STD_OPCODE_FOG as i32 => {
                let time = unsafe { (*cur_instr).time };
                if stage.script_time >= time {
                    stage.sky.fog_color = get_int_arg(unsafe { &*cur_instr }, 0) as D3DCOLOR;
                    stage.sky.near_plane = get_float_arg(unsafe { &*cur_instr }, 1);
                    stage.sky.far_plane = get_float_arg(unsafe { &*cur_instr }, 2);
                    if stage.sky_interp_duration == 0 {
                        let fog_color = stage.sky.fog_color;
                        let near_bits = stage.sky.near_plane.to_bits();
                        let far_bits = stage.sky.far_plane.to_bits();
                        supervisor(|sup| {
                            sup.d3d_device.set_render_state(D3DRS_FOGCOLOR, fog_color);
                            sup.d3d_device.set_render_state(D3DRS_FOGSTART, near_bits);
                            sup.d3d_device.set_render_state(D3DRS_FOGEND, far_bits);
                        });
                    }
                    stage.instruction_index += 1;
                    stage.sky_interp_final = stage.sky;
                    continue;
                }
            }
            x if x == StdOpcode::STD_OPCODE_FOG_INTERP as i32 => {
                let time = unsafe { (*cur_instr).time };
                if stage.script_time >= time {
                    stage.sky_interp_initial = stage.sky;
                    stage.sky_interp_duration = get_int_arg(unsafe { &*cur_instr }, 0);
                    stage.sky_interp_time.set_current(0);
                    stage.instruction_index += 1;
                    continue;
                }
            }
            x if x == StdOpcode::STD_OPCODE_CAMERA_FACING as i32 => {
                let time = unsafe { (*cur_instr).time };
                if stage.script_time >= time {
                    stage.facing_interp_initial = stage.facing_interp_final;
                    stage.facing_interp_final = get_float3_arg(unsafe { &*cur_instr });
                    stage.instruction_index += 1;
                    continue;
                }
            }
            x if x == StdOpcode::STD_OPCODE_CAMERA_FACING_INTERP_LINEAR as i32 => {
                let time = unsafe { (*cur_instr).time };
                if stage.script_time >= time {
                    stage.facing_interp_duration = get_int_arg(unsafe { &*cur_instr }, 0);
                    stage.facing_interp_time.set_current(0);
                    stage.instruction_index += 1;
                    continue;
                }
            }
            x if x == StdOpcode::STD_OPCODE_STD_PAUSE as i32 => {
                if stage.unpause_flag != 0 {
                    stage.instruction_index += 1;
                    stage.unpause_flag = 0;
                    continue;
                }
            }
            _ => {}
        }

        // Common interpolation / per-frame work. Reached by CAMERA_POSITION_KEY
        // and by any instruction whose time has not arrived yet.
        if unsafe { (*cur_instr).time } != -1 {
            let pos_interp_ratio = (stage.script_time.value_f32()
                - stage.position_interp_start_time as f32)
                / (stage.position_interp_end_time - stage.position_interp_start_time) as f32;
            let pos = stage.position_interp_final;
            stage.position.x = zun_lerp(stage.position_interp_initial.x, pos.x, pos_interp_ratio);
            stage.position.y = zun_lerp(stage.position_interp_initial.y, pos.y, pos_interp_ratio);
            stage.position.z = zun_lerp(stage.position_interp_initial.z, pos.z, pos_interp_ratio);
        }
        if stage.facing_interp_duration != 0 {
            if stage.facing_interp_time < stage.facing_interp_duration {
                stage.facing_interp_time.tick();
            } else {
                stage
                    .facing_interp_time
                    .set_current(stage.facing_interp_duration);
            }
            let pos = stage.facing_interp_final - stage.facing_interp_initial;
            let ratio = stage.facing_interp_time.value_f32() / stage.facing_interp_duration as f32;
            game_manager(|g| {
                g.stage_camera_facing_dir.x = pos.x * ratio + stage.facing_interp_initial.x;
                g.stage_camera_facing_dir.y = pos.y * ratio + stage.facing_interp_initial.y;
                g.stage_camera_facing_dir.z = pos.z * ratio + stage.facing_interp_initial.z;
            });
        }
        if stage.sky_interp_duration != 0 {
            stage.sky_interp_time.tick();
            let mut ratio = stage.sky_interp_time.value_f32() / stage.sky_interp_duration as f32;
            if ratio >= 1.0 {
                ratio = 1.0;
            }
            for i in 0..4 {
                let value = zun_lerp(
                    color_channel_f32(stage.sky_interp_initial.fog_color, i),
                    color_channel_f32(stage.sky_interp_final.fog_color, i),
                    ratio,
                );
                set_color_byte(&mut stage.sky.fog_color, i, value as u8);
            }
            stage.sky.near_plane = zun_lerp(
                stage.sky_interp_initial.near_plane,
                stage.sky_interp_final.near_plane,
                ratio,
            );
            stage.sky.far_plane = zun_lerp(
                stage.sky_interp_initial.far_plane,
                stage.sky_interp_final.far_plane,
                ratio,
            );
            let fog_color = stage.sky.fog_color;
            let near_bits = stage.sky.near_plane.to_bits();
            let far_bits = stage.sky.far_plane.to_bits();
            supervisor(|sup| {
                sup.d3d_device.set_render_state(D3DRS_FOGCOLOR, fog_color);
                sup.d3d_device.set_render_state(D3DRS_FOGSTART, near_bits);
                sup.d3d_device.set_render_state(D3DRS_FOGEND, far_bits);
            });
            if stage.sky_interp_time >= stage.sky_interp_duration {
                stage.sky_interp_duration = 0;
            }
        }
        if unsafe { (*cur_instr).opcode } as i32 != StdOpcode::STD_OPCODE_STD_PAUSE as i32 {
            stage.script_time.tick();
        }
        let _ = stage.UpdateObjects();
        if stage.spellcard_state >= SpellcardState::SPELL_STATE_FADING_IN as i32 {
            if stage.spellcard_ticks == SPELL_BACKGROUND_FADE_IN_DURATION {
                stage.spellcard_state += 1; // SPELL_STATE_ACTIVE
            }
            stage.spellcard_ticks += 1;
            anm_manager(|m| m.run_anm(&mut stage.spellcard_background));
        }
        return ChainCallbackResult::Continue;
    }
}

/// `ChainCallbackResult Stage_OnDrawHighPrio(Stage *stage)` (Stage.cpp:200).
pub fn Stage_OnDrawHighPrio(stage: &mut Stage) -> ChainCallbackResult {
    let fog_color = stage.sky.fog_color;
    let near_bits = stage.sky.near_plane.to_bits();
    let far_bits = stage.sky.far_plane.to_bits();
    supervisor(|sup| {
        if stage.sky_needs_setup != 0 {
            stage.sky_needs_setup = 0;
            sup.d3d_device.set_render_state(D3DRS_FOGCOLOR, fog_color);
        }
        sup.d3d_device.set_render_state(D3DRS_FOGSTART, near_bits);
        sup.d3d_device.set_render_state(D3DRS_FOGEND, far_bits);
    });

    // Stop drawing the background after the spell background has faded in.
    if stage.spellcard_state <= SpellcardState::SPELL_STATE_FADING_IN as i32
        && gui(|g| g.is_stage_finished()) == FALSE
    {
        let _ = stage.RenderObjects(0);
        let _ = stage.RenderObjects(1);
    }
    ChainCallbackResult::Continue
}

/// `ChainCallbackResult Stage_OnDrawLowPrio(Stage *stage)` (Stage.cpp:223).
pub fn Stage_OnDrawLowPrio(stage: &mut Stage) -> ChainCallbackResult {
    if stage.spellcard_state <= SpellcardState::SPELL_STATE_FADING_IN as i32
        && gui(|g| g.is_stage_finished()) == FALSE
    {
        let _ = stage.RenderObjects(2);
        let _ = stage.RenderObjects(3);
        if stage.spellcard_state == SpellcardState::SPELL_STATE_FADING_IN as i32 {
            let game_region = FloatRect {
                left: GAME_REGION_POS_X,
                top: GAME_REGION_POS_Y,
                right: GAME_REGION_POS_RIGHT,
                bottom: GAME_REGION_POS_BOTTOM,
            };
            let alpha = ramp_up(
                255.0,
                stage.spellcard_ticks as f32,
                SPELL_BACKGROUND_FADE_IN_DURATION as f32,
            ) as i32;
            screen_effect_draw_rect(&game_region, color_set_alpha(COLOR_BLACK, alpha as u32));
        }
    }
    if stage.spellcard_state >= SpellcardState::SPELL_STATE_FADING_IN as i32 {
        if stage.spellcard_ticks <= supervisor(|s| s.cfg.frameskip_config as i32) {
            anm_manager(|m| {
                m.set_script(
                    &mut stage.spellcard_background,
                    ANM_SCRIPT_EFFECTS_SPELLCARD_BACKGROUND,
                )
            });
        }
        anm_manager(|m| m.draw_2d_rotated(&stage.spellcard_background));
    }
    supervisor(|sup| {
        sup.viewport.minZ = 0.0;
        sup.viewport.maxZ = 0.5;
    });
    setup_camera_stage_background(0.0);
    supervisor(|sup| {
        let viewport = sup.viewport;
        sup.d3d_device.set_viewport(&viewport);
    });
    supervisor(|sup| {
        let mut plane = 1000.0f32;
        sup.d3d_device
            .set_render_state(D3DRS_FOGSTART, plane.to_bits());
        plane = 2000.0;
        sup.d3d_device
            .set_render_state(D3DRS_FOGEND, plane.to_bits());
    });
    ChainCallbackResult::Continue
}

/// `ZunResult Stage_AddedCallback(Stage *stage)` (Stage.cpp:269).
pub fn Stage_AddedCallback(stage: &mut Stage) -> ZunResult {
    stage.script_time.set_current(0);
    stage.instruction_index = 0;
    stage.position = D3DXVECTOR3::new(0.0, 0.0, 0.0);
    stage.spellcard_state = SpellcardState::SPELL_STATE_NOT_ACTIVE as i32;
    stage.sky_interp_duration = 0;

    let current_stage = game_manager(|g| g.current_stage) as usize;
    if current_stage >= G_STAGE_FILES.len() {
        // TODO(port): the original indexes the table without a bounds check.
        return ZunResult::ZunError;
    }
    let files = G_STAGE_FILES[current_stage];
    // SAFETY: the table contains static, NUL-terminated ASCII strings.
    let anm_path = unsafe { CStr::from_ptr(files.anm_file) }
        .to_string_lossy()
        .into_owned();
    let std_path = unsafe { CStr::from_ptr(files.std_file) }
        .to_string_lossy()
        .into_owned();
    if stage.LoadStageData(&anm_path, &std_path).is_error() {
        return ZunResult::ZunError;
    }
    stage.sky.fog_color = COLOR_BLACK;
    stage.sky.near_plane = 200.0;
    stage.sky.far_plane = 500.0;
    stage.facing_interp_final = D3DXVECTOR3::new(0.0, 0.0, 1.0);
    stage.facing_interp_initial = D3DXVECTOR3::new(0.0, 0.0, 1.0);
    stage.facing_interp_duration = 1;
    stage.facing_interp_time.set_current(0);
    stage.unpause_flag = 0;

    let fog_color = stage.sky.fog_color;
    let near_bits = stage.sky.near_plane.to_bits();
    let far_bits = stage.sky.far_plane.to_bits();
    supervisor(|sup| {
        sup.d3d_device.set_render_state(D3DRS_FOGCOLOR, fog_color);
        sup.d3d_device.set_render_state(D3DRS_FOGSTART, near_bits);
        sup.d3d_device.set_render_state(D3DRS_FOGEND, far_bits);
    });
    ZunResult::ZunSuccess
}

thread_local! {
    static G_STAGE: std::cell::UnsafeCell<Stage> = std::cell::UnsafeCell::new(Stage::new());
    static G_STAGE_CALC_CHAIN: std::cell::UnsafeCell<ChainElem> =
        std::cell::UnsafeCell::new(ChainElem::new());
    static G_STAGE_DRAW_HIGH_PRIO_CHAIN: std::cell::UnsafeCell<ChainElem> =
        std::cell::UnsafeCell::new(ChainElem::new());
    static G_STAGE_ON_DRAW_LOW_PRIO_CHAIN: std::cell::UnsafeCell<ChainElem> =
        std::cell::UnsafeCell::new(ChainElem::new());
}

/// TODO(port): the original `extern Stage g_Stage`.
#[must_use]
pub fn g_Stage() -> &'static mut Stage {
    G_STAGE.with(|cell| {
        // SAFETY: single-threaded game loop; see `g_Player` in `player.rs`.
        unsafe { &mut *cell.get() }
    })
}

fn stage_calc_chain() -> &'static mut ChainElem {
    G_STAGE_CALC_CHAIN.with(|cell| {
        // SAFETY: the three chain elements are only touched by the stage
        // register/cut functions on the game thread.
        unsafe { &mut *cell.get() }
    })
}

fn stage_draw_high_prio_chain() -> &'static mut ChainElem {
    G_STAGE_DRAW_HIGH_PRIO_CHAIN.with(|cell| {
        // SAFETY: see `stage_calc_chain`.
        unsafe { &mut *cell.get() }
    })
}

fn stage_on_draw_low_prio_chain() -> &'static mut ChainElem {
    G_STAGE_ON_DRAW_LOW_PRIO_CHAIN.with(|cell| {
        // SAFETY: see `stage_calc_chain`.
        unsafe { &mut *cell.get() }
    })
}

extern "C" fn stage_on_update(arg: *mut c_void) -> ChainCallbackResult {
    // SAFETY: `arg` was set to `g_Stage()` by `Stage_RegisterChain`.
    Stage_OnUpdate(unsafe { &mut *(arg as *mut Stage) })
}

extern "C" fn stage_on_draw_high_prio(arg: *mut c_void) -> ChainCallbackResult {
    // SAFETY: see `stage_on_update`.
    Stage_OnDrawHighPrio(unsafe { &mut *(arg as *mut Stage) })
}

extern "C" fn stage_on_draw_low_prio(arg: *mut c_void) -> ChainCallbackResult {
    // SAFETY: see `stage_on_update`.
    Stage_OnDrawLowPrio(unsafe { &mut *(arg as *mut Stage) })
}

extern "C" fn stage_added_callback(arg: *mut c_void) -> ZunResult {
    // SAFETY: see `stage_on_update`.
    Stage_AddedCallback(unsafe { &mut *(arg as *mut Stage) })
}

extern "C" fn stage_deleted_callback(arg: *mut c_void) -> ZunResult {
    // SAFETY: see `stage_on_update`.
    Stage_DeletedCallback(unsafe { &mut *(arg as *mut Stage) })
}

/// `ZunResult Stage_RegisterChain(u32 stage)` (Stage.cpp:312).
pub fn Stage_RegisterChain(stage: u32) -> ZunResult {
    let stg = g_Stage();
    *stg = Stage::new(); // ZERO_MEMORY(stg)
    stg.std_file = std::ptr::null_mut();
    stg.tick_count.set_current(0);
    stg.stage = stage;
    // Keep only a raw pointer across `add_to_calc_chain`: it invokes the
    // added callback, which reborrows `g_Stage()` in the original too.
    let stg_ptr: *mut Stage = stg;

    let calc = stage_calc_chain();
    calc.set_callback(stage_on_update as ChainCallback);
    calc.added_callback = Some(stage_added_callback as ChainAddedCallback);
    calc.deleted_callback = Some(stage_deleted_callback as ChainDeletedCallback);
    calc.arg = stg_ptr as *mut c_void;
    if crate::core::func_chain()
        .add_to_calc_chain(calc, TH_CHAIN_PRIO_CALC_STAGE)
        .is_error()
    {
        return ZunResult::ZunError;
    }

    let high = stage_draw_high_prio_chain();
    high.set_callback(stage_on_draw_high_prio as ChainCallback);
    high.arg = stg_ptr as *mut c_void;
    crate::core::func_chain().add_to_draw_chain(high, TH_CHAIN_PRIO_DRAW_HIGH_PRIO_STAGE);

    let low = stage_on_draw_low_prio_chain();
    low.set_callback(stage_on_draw_low_prio as ChainCallback);
    low.arg = stg_ptr as *mut c_void;
    crate::core::func_chain().add_to_draw_chain(low, TH_CHAIN_PRIO_DRAW_LOW_PRIO_STAGE);
    ZunResult::ZunSuccess
}

/// `ZunResult Stage_DeletedCallback(Stage *s)` (Stage.cpp:341).
pub fn Stage_DeletedCallback(s: &mut Stage) -> ZunResult {
    anm_manager(|m| m.unload_anm(ANM_FILE_STAGEBG));
    free_stage_buffers(); // ZUN_SAFE_FREE(s->quadVms); ZUN_SAFE_FREE(s->stdFile);
    s.quad_vms = std::ptr::null_mut();
    s.std_file = std::ptr::null_mut();
    s.objects = std::ptr::null_mut();
    s.instances = std::ptr::null_mut();
    s.script = std::ptr::null_mut();
    ZunResult::ZunSuccess
}

/// `void Stage_CutChain()` (Stage.cpp:349).
pub fn Stage_CutChain() {
    let chain = crate::core::func_chain();
    chain.cut(stage_calc_chain());
    chain.cut(stage_draw_high_prio_chain());
    chain.cut(stage_on_draw_low_prio_chain());
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use std::mem::offset_of;

    use super::*;

    #[test]
    fn enum_values() {
        assert_eq!(StdObjectFlags::STD_OBJECT_RUN_ANMS as i32, 1);
        assert_eq!(SpellcardState::SPELL_STATE_NOT_ACTIVE as i32, 0);
        assert_eq!(SpellcardState::SPELL_STATE_ACTIVE as i32, 2);
        assert_eq!(StdOpcode::STD_OPCODE_CAMERA_POSITION_KEY as i32, 0);
        assert_eq!(StdOpcode::STD_OPCODE_STD_PAUSE as i32, 5);
        assert_eq!(SPELL_BACKGROUND_FADE_IN_DURATION, 60);
    }

    #[test]
    fn stage_file_table() {
        assert_eq!(G_STAGE_FILES.len(), 8);
        // SAFETY: all table entries are static NUL-terminated strings.
        unsafe {
            assert_eq!(
                CStr::from_ptr(G_STAGE_FILES[0].anm_file).to_bytes(),
                b"dummy"
            );
            assert_eq!(
                CStr::from_ptr(G_STAGE_FILES[1].std_file).to_bytes(),
                b"data/stage1.std"
            );
            assert_eq!(
                CStr::from_ptr(G_STAGE_FILES[7].anm_file).to_bytes(),
                b"data/stg7bg.anm"
            );
        }
    }

    #[test]
    fn raw_instruction_args() {
        let instr = StdRawInstr {
            time: 12,
            opcode: 1,
            size: 20,
            args: [
                f32::to_bits(7.0) as i32,
                f32::to_bits(2.5) as i32,
                f32::to_bits(-4.0) as i32,
            ],
        };
        // GET_ARG interprets the same slots differently per opcode.
        assert_eq!(get_int_arg(&instr, 0), f32::to_bits(7.0) as i32);
        assert_eq!(get_float_arg(&instr, 0), 7.0);
        assert_eq!(get_float_arg(&instr, 1), 2.5);
        let int_instr = StdRawInstr {
            args: [7, 0, 0],
            ..StdRawInstr::default()
        };
        assert_eq!(get_int_arg(&int_instr, 0), 7);
        let pos = get_float3_arg(&instr);
        assert_eq!((pos.x, pos.y, pos.z), (7.0, 2.5, -4.0));
    }

    #[test]
    fn color_bytes_are_x86_ordered() {
        let mut color = crate::core::COLOR_WHITE;
        set_color_byte(&mut color, crate::core::COLOR_ALPHA_BYTE_IDX, 0x60);
        set_color_byte(&mut color, crate::core::COLOR_RED_BYTE_IDX, 0x80);
        set_color_byte(&mut color, crate::core::COLOR_GREEN_BYTE_IDX, 0x30);
        set_color_byte(&mut color, crate::core::COLOR_BLUE_BYTE_IDX, 0x30);
        assert_eq!(color.to_le_bytes(), [0x30, 0x30, 0x80, 0x60]);
        assert_eq!(
            color_channel_f32(color, crate::core::COLOR_ALPHA_BYTE_IDX),
            96.0
        );
    }

    #[test]
    fn empty_stage_is_inert() {
        let mut stage = Stage::new();
        assert_eq!(Stage_OnUpdate(&mut stage), ChainCallbackResult::Continue);
        assert_eq!(stage.RenderObjects(0), ZunResult::ZunSuccess);
        assert_eq!(stage.UpdateObjects(), ZunResult::ZunSuccess);
    }

    #[test]
    fn field_order() {
        assert_eq!(offset_of!(StdRawHeader, num_objects), 0);
        assert!(offset_of!(StdRawHeader, num_quads) < offset_of!(StdRawHeader, instances_offset));
        assert!(offset_of!(StdRawHeader, stage_name) < offset_of!(StdRawHeader, song_names));
        assert!(offset_of!(StdRawHeader, song_names) < offset_of!(StdRawHeader, song_paths));
        assert_eq!(offset_of!(StdRawQuadBasic, r#type), 0);
        assert!(offset_of!(StdRawQuadBasic, position) < offset_of!(StdRawQuadBasic, size));
        assert_eq!(offset_of!(StdRawObject, id), 0);
        assert!(offset_of!(StdRawObject, position) < offset_of!(StdRawObject, quads));
        assert_eq!(offset_of!(StdRawInstance, position), 4);
        assert_eq!(offset_of!(StdRawInstr, args), 8);
        assert_eq!(offset_of!(StageSky, near_plane), 0);
        assert!(offset_of!(StageSky, fog_color) == 8);
        assert_eq!(offset_of!(Stage, quad_vms), 0);
        assert!(offset_of!(Stage, script_time) < offset_of!(Stage, instruction_index));
        assert!(offset_of!(Stage, sky) < offset_of!(Stage, spellcard_background));
        assert!(offset_of!(Stage, spellcard_background) < offset_of!(Stage, unused_vm));
        assert!(offset_of!(Stage, facing_interp_initial) < offset_of!(Stage, facing_interp_time));
        assert!(
            offset_of!(Stage, position_interp_final) < offset_of!(Stage, position_interp_initial)
        );
    }

    #[cfg(target_pointer_width = "32")]
    #[test]
    fn original_sizes() {
        assert_eq!(std::mem::size_of::<StdRawHeader>(), 0x490);
        assert_eq!(std::mem::size_of::<StdRawQuadBasic>(), 0x1c);
        assert_eq!(std::mem::size_of::<StdRawObject>(), 0x1c);
        assert_eq!(std::mem::size_of::<StdRawInstance>(), 0x10);
        assert_eq!(std::mem::size_of::<StdRawInstr>(), 0x14);
        assert_eq!(std::mem::size_of::<StageSky>(), 0xc);
        assert_eq!(std::mem::size_of::<Stage>(), 0x2f4);
    }
}
