//! `Stage.hpp` / `Stage.cpp` — the STD stage-data interpreter.
//!
//! The `StdRaw*` structures keep their original field order and sizes,
//! including the zero-length flexible array in `StdRawObject` and the
//! explicit alignment padding. The interpreter keeps the original opcode
//! loop (including its `continue`-driven multi-instruction-per-frame
//! behaviour) and the eight-corner cube visibility test in `DrawLayer`.

#![allow(non_snake_case, non_camel_case_types)]

use std::cell::RefCell;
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

use crate::player::shims::*;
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
        Self {
            num_objects: 0,
            num_quads: 0,
            instances_offset: 0,
            script_offset: 0,
            unreferenced: [0; 4],
            stage_name: [0; 128],
            song_names: [[0; 128]; 4],
            song_paths: [[0; 128]; 4],
        }
    }
}

/// `struct StdRawQuadBasic` (0x1c bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct StdRawQuadBasic {
    pub r#type: i16,
    pub byte_size: i16,
    pub anm_script: i16,
    pub vm_idx: i16,
    pub position: D3DXVECTOR3,
    pub size: Float2,
}

/// `struct StdRawObject` (0x1c bytes, followed by flexible array members).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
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

/// `struct StdRawInstance` (0x10 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct StdRawInstance {
    pub id: i16,
    /// `alignment_padding(0x2)` in the C++ struct.
    pub alignment_padding: [u8; 2],
    pub position: D3DXVECTOR3,
}

/// `struct StdRawInstr` (0x14 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct StdRawInstr {
    pub time: i32,
    pub opcode: i16,
    pub size: i16,
    /// `i32 args[3]` — the original fixes arguments at three.
    pub args: [i32; 3],
}

/// `struct StageSky` (0xc bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StageSky {
    pub near_plane: f32,
    pub far_plane: f32,
    pub fog_color: D3DCOLOR,
}

/// `struct StageFiles`
#[derive(Clone, Copy, Debug)]
pub struct StageFiles {
    pub anm_file: &'static str,
    pub std_file: &'static str,
}

/// `static StageFiles g_StageFiles[]` from `Stage_AddedCallback`.
pub static G_STAGE_FILES: [StageFiles; 8] = [
    StageFiles {
        anm_file: "dummy",
        std_file: "dummy",
    },
    StageFiles {
        anm_file: "data/stg1bg.anm",
        std_file: "data/stage1.std",
    },
    StageFiles {
        anm_file: "data/stg2bg.anm",
        std_file: "data/stage2.std",
    },
    StageFiles {
        anm_file: "data/stg3bg.anm",
        std_file: "data/stage3.std",
    },
    StageFiles {
        anm_file: "data/stg4bg.anm",
        std_file: "data/stage4.std",
    },
    StageFiles {
        anm_file: "data/stg5bg.anm",
        std_file: "data/stage5.std",
    },
    StageFiles {
        anm_file: "data/stg6bg.anm",
        std_file: "data/stage6.std",
    },
    StageFiles {
        anm_file: "data/stg7bg.anm",
        std_file: "data/stage7.std",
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
        Self {
            quad_vms: std::ptr::null_mut(),
            std_file: std::ptr::null_mut(),
            quad_count: 0,
            object_count: 0,
            objects: std::ptr::null_mut(),
            instances: std::ptr::null_mut(),
            script: std::ptr::null_mut(),
            script_time: ZunTimer::ZERO,
            instruction_index: 0,
            tick_count: ZunTimer::ZERO,
            stage: 0,
            position: D3DXVECTOR3::default(),
            sky: StageSky::default(),
            sky_interp_initial: StageSky::default(),
            sky_interp_final: StageSky::default(),
            sky_interp_duration: 0,
            sky_interp_time: ZunTimer::ZERO,
            sky_needs_setup: 0,
            sky_alignment_padding: [0; 3],
            spellcard_state: 0,
            spellcard_ticks: 0,
            spellcard_background: AnmVm::ZERO,
            unused_vm: AnmVm::ZERO,
            unpause_flag: 0,
            unpause_alignment_padding: [0; 3],
            facing_interp_initial: D3DXVECTOR3::default(),
            facing_interp_final: D3DXVECTOR3::default(),
            facing_interp_duration: 0,
            facing_interp_time: ZunTimer::ZERO,
            position_interp_final: D3DXVECTOR3::default(),
            position_interp_end_time: 0,
            position_interp_initial: D3DXVECTOR3::default(),
            position_interp_start_time: 0,
        }
    }

    /// Returns the loaded `.std` file header, if a stage has been loaded.
    #[must_use]
    pub fn std_header(&self) -> Option<StdRawHeader> {
        LOADED_STAGE.with(|cell| cell.borrow().as_ref().map(|s| s.header))
    }
}

struct LoadedObject {
    header: StdRawObject,
    quads: Vec<StdRawQuadBasic>,
}

struct LoadedStage {
    header: StdRawHeader,
    objects: Vec<LoadedObject>,
    quad_vms: Vec<AnmVm>,
    instances: Vec<StdRawInstance>,
    script: Vec<StdRawInstr>,
}

thread_local! {
    static LOADED_STAGE: RefCell<Option<LoadedStage>> = const { RefCell::new(None) };
}

fn read_i16_le(bytes: &[u8], off: usize) -> Option<i16> {
    let b = bytes.get(off..off + 2)?;
    Some(i16::from_le_bytes([b[0], b[1]]))
}

fn read_i32_le(bytes: &[u8], off: usize) -> Option<i32> {
    let b = bytes.get(off..off + 4)?;
    Some(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn read_f32_le(bytes: &[u8], off: usize) -> Option<f32> {
    let b = bytes.get(off..off + 4)?;
    Some(f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn read_vec3_le(bytes: &[u8], off: usize) -> Option<D3DXVECTOR3> {
    Some(D3DXVECTOR3::new(
        read_f32_le(bytes, off)?,
        read_f32_le(bytes, off + 4)?,
        read_f32_le(bytes, off + 8)?,
    ))
}

fn parse_std_header(bytes: &[u8]) -> Option<StdRawHeader> {
    if bytes.len() < size_of::<StdRawHeader>() {
        return None;
    }
    let mut header = StdRawHeader {
        num_objects: read_i16_le(bytes, 0)?,
        num_quads: read_i16_le(bytes, 2)?,
        instances_offset: read_i32_le(bytes, 4)?,
        script_offset: read_i32_le(bytes, 8)?,
        unreferenced: [bytes[12], bytes[13], bytes[14], bytes[15]],
        stage_name: [0; 128],
        song_names: [[0; 128]; 4],
        song_paths: [[0; 128]; 4],
    };
    header.stage_name.copy_from_slice(&bytes[0x10..0x90]);
    for (i, song_name) in header.song_names.iter_mut().enumerate() {
        let off = 0x90 + i * 128;
        song_name.copy_from_slice(&bytes[off..off + 128]);
    }
    for (i, song_path) in header.song_paths.iter_mut().enumerate() {
        let off = 0x290 + i * 128;
        song_path.copy_from_slice(&bytes[off..off + 128]);
    }
    Some(header)
}

fn parse_std_quad(bytes: &[u8], off: usize) -> Option<StdRawQuadBasic> {
    Some(StdRawQuadBasic {
        r#type: read_i16_le(bytes, off)?,
        byte_size: read_i16_le(bytes, off + 2)?,
        anm_script: read_i16_le(bytes, off + 4)?,
        vm_idx: read_i16_le(bytes, off + 6)?,
        position: read_vec3_le(bytes, off + 8)?,
        size: Float2 {
            x: read_f32_le(bytes, off + 20)?,
            y: read_f32_le(bytes, off + 24)?,
        },
    })
}

fn parse_std_object(bytes: &[u8], off: usize) -> Option<LoadedObject> {
    let header = StdRawObject {
        id: read_i16_le(bytes, off)?,
        layer: *bytes.get(off + 2)? as i8,
        flags: *bytes.get(off + 3)? as i8,
        position: read_vec3_le(bytes, off + 4)?,
        size: read_vec3_le(bytes, off + 16)?,
        quads: [],
    };
    let mut quads = Vec::new();
    let mut q_off = off + size_of::<StdRawObject>();
    while let Some(quad) = parse_std_quad(bytes, q_off) {
        let ty = quad.r#type;
        let step = quad.byte_size as isize;
        quads.push(quad);
        if ty < 0 || step <= 0 {
            break;
        }
        q_off = q_off.saturating_add(step as usize);
    }
    Some(LoadedObject { header, quads })
}

fn parse_std_file(bytes: &[u8]) -> Option<LoadedStage> {
    let header = parse_std_header(bytes)?;
    let object_count = header.num_objects.max(0) as usize;
    let quad_count = header.num_quads.max(0) as usize;

    let mut objects = Vec::with_capacity(object_count);
    let header_size = size_of::<StdRawHeader>();
    for i in 0..object_count {
        let offset = read_i32_le(bytes, header_size + i * 4)?.max(0) as usize;
        objects.push(parse_std_object(bytes, offset)?);
    }

    let mut instances = Vec::new();
    let mut inst_off = header.instances_offset.max(0) as usize;
    while let Some(id) = read_i16_le(bytes, inst_off) {
        if id < 0 {
            break;
        }
        let Some(pos) = read_vec3_le(bytes, inst_off + 4) else {
            break;
        };
        instances.push(StdRawInstance {
            id,
            alignment_padding: [
                *bytes.get(inst_off + 2).unwrap_or(&0),
                *bytes.get(inst_off + 3).unwrap_or(&0),
            ],
            position: pos,
        });
        inst_off += size_of::<StdRawInstance>();
    }

    let mut script = Vec::new();
    let mut scr_off = header.script_offset.max(0) as usize;
    while scr_off + size_of::<StdRawInstr>() <= bytes.len() {
        script.push(StdRawInstr {
            time: read_i32_le(bytes, scr_off)?,
            opcode: read_i16_le(bytes, scr_off + 4)?,
            size: read_i16_le(bytes, scr_off + 6)?,
            args: [
                read_i32_le(bytes, scr_off + 8)?,
                read_i32_le(bytes, scr_off + 12)?,
                read_i32_le(bytes, scr_off + 16)?,
            ],
        });
        scr_off += size_of::<StdRawInstr>();
    }

    Some(LoadedStage {
        header,
        objects,
        quad_vms: std::iter::repeat_with(AnmVm::default)
            .take(quad_count)
            .collect(),
        instances,
        script,
    })
}

impl Stage {
    /// `ZunResult Load(const char *anmpath, const char *stdpath)`
    /// (Stage.cpp:357).
    pub fn Load(&mut self, anm_path: &str, std_path: &str) -> ZunResult {
        if anm_manager(|m| m.load_anm(ANM_FILE_STAGEBG, anm_path, ANM_OFFSET_STAGEBG)).is_error() {
            return ZunResult::ZunError;
        }
        let bytes = match crate::system::global::file_system::open_path(std_path, FALSE) {
            Some(bytes) => bytes,
            None => {
                crate::core::GAME_ERROR_CONTEXT
                    .with(|ctx| ctx.borrow_mut().log(TH_ERR_STAGE_DATA_CORRUPTED));
                return ZunResult::ZunError;
            }
        };
        let Some(mut loaded) = parse_std_file(&bytes) else {
            return ZunResult::ZunError;
        };

        self.object_count = loaded.header.num_objects as i32;
        self.quad_count = loaded.header.num_quads as i32;

        let mut vm_idx = 0i32;
        for obj in &mut loaded.objects {
            obj.header.flags = STD_OBJECT_RUN_ANMS as i8;
            for q in &mut obj.quads {
                if vm_idx >= self.quad_count {
                    break;
                }
                if q.r#type < 0 {
                    break;
                }
                let script = q.anm_script as i32 + ANM_OFFSET_STAGEBG;
                let step = q.byte_size as isize;
                q.vm_idx = vm_idx as i16;
                if let Some(vm) = loaded.quad_vms.get_mut(vm_idx as usize) {
                    anm_manager(|m| m.set_new_script(vm, script));
                }
                vm_idx += 1;
                if step <= 0 {
                    break;
                }
            }
        }
        LOADED_STAGE.with(|cell| {
            *cell.borrow_mut() = Some(loaded);
        });
        ZunResult::ZunSuccess
    }

    /// `ZunResult StepObjects()` (Stage.cpp:401).
    pub fn StepObjects(&mut self) -> ZunResult {
        LOADED_STAGE.with(|cell| {
            let mut guard = cell.borrow_mut();
            let Some(loaded) = guard.as_mut() else {
                return;
            };
            for obj in &mut loaded.objects {
                if obj.header.flags & STD_OBJECT_RUN_ANMS as i8 == 0 {
                    continue;
                }
                let mut vms_running = 0;
                for q in &obj.quads {
                    if q.r#type < 0 {
                        break;
                    }
                    let step = q.byte_size as isize;
                    if q.vm_idx >= 0
                        && let Some(vm) = loaded.quad_vms.get_mut(q.vm_idx as usize) {
                            match q.r#type {
                                0 | 1 => {
                                    // Type 1 is dead code in 1.02h but ran ANM too.
                                    anm_manager(|m| {
                                        let _ = m.run_anm(vm);
                                    });
                                }
                                _ => {}
                            }
                            if vm.current_instruction != 0 {
                                vms_running += 1;
                            }
                        }
                    if step <= 0 {
                        break;
                    }
                }
                if vms_running == 0 {
                    obj.header.flags &= !(STD_OBJECT_RUN_ANMS as i8);
                }
            }
        });
        ZunResult::ZunSuccess
    }

    /// `ZunResult DrawLayer(i32 layer)` (Stage.cpp:447).
    pub fn DrawLayer(&mut self, layer: i32) -> ZunResult {
        let mut did_draw: BOOL = FALSE;
        let mut instances_drawn = 0i32;
        let project_src = D3DXVECTOR3::new(0.0, 0.0, 0.0);
        let mut world_matrix = D3DXMATRIX::identity();
        let (viewport, projection, view_matrix) =
            supervisor(|s| (s.viewport, s.projection_matrix, s.view_matrix));

        LOADED_STAGE.with(|cell| {
            let mut guard = cell.borrow_mut();
            let Some(loaded) = guard.as_mut() else {
                return;
            };
            let stage_pos = self.position;
            let LoadedStage {
                objects,
                quad_vms,
                instances,
                ..
            } = loaded;
            for inst in instances.iter() {
                if inst.id < 0 {
                    break;
                }
                let Some(obj_entry) = objects.get(inst.id as usize) else {
                    continue;
                };
                let obj = &obj_entry.header;
                if obj.layer as i32 == layer {
                    // C, G, E, A, D, H, F, B — the eight cube corners.
                    world_matrix.m[3][0] = obj.position.x + inst.position.x - stage_pos.x;
                    world_matrix.m[3][1] = -(obj.position.y + inst.position.y - stage_pos.y);
                    world_matrix.m[3][2] =
                        obj.position.z + inst.position.z - stage_pos.z + obj.size.z;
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
                            obj.position.x + inst.position.x - stage_pos.x + obj.size.x;
                        world_matrix.m[3][1] =
                            -(obj.position.y + inst.position.y - stage_pos.y);
                        world_matrix.m[3][2] =
                            obj.position.z + inst.position.z - stage_pos.z + obj.size.z;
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
                        for quad in &obj_entry.quads {
                            if quad.r#type < 0 {
                                break;
                            }
                            let step = quad.byte_size as isize;
                            if quad.r#type == 0 {
                                let vm_idx = quad.vm_idx;
                                if let Some(vm) = usize::try_from(vm_idx)
                                    .ok()
                                    .and_then(|idx| quad_vms.get_mut(idx))
                                {
                                    vm.pos.x = quad.position.x + inst.position.x - stage_pos.x;
                                    vm.pos.y = quad.position.y + inst.position.y - stage_pos.y;
                                    vm.pos.z = quad.position.z + inst.position.z - stage_pos.z;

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
                                        world_matrix.m[3][0] += quad_width * vm.scale_x;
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
                        }
                        instances_drawn += 1;
                    }
                }
            }
        });
        // The original computes both values but never reads them.
        let _ = (did_draw, instances_drawn);
        ZunResult::ZunSuccess
    }
}

/// Gensokyo-era `Stage` method names kept as compatibility aliases.
impl Stage {
    pub fn LoadStageData(&mut self, anm_path: &str, std_path: &str) -> ZunResult {
        self.Load(anm_path, std_path)
    }

    pub fn UpdateObjects(&mut self) -> ZunResult {
        self.StepObjects()
    }

    pub fn RenderObjects(&mut self, layer: i32) -> ZunResult {
        self.DrawLayer(layer)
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
    if LOADED_STAGE.with(|cell| cell.borrow().is_none()) {
        return ChainCallbackResult::Continue;
    }
    if game_manager(|g| g.is_time_stopped) != 0 {
        // Sakuya's time stop darkens the spellcard background.
        let color = &mut stage.spellcard_background.color;
        set_color_byte(color, crate::core::COLOR_ALPHA_BYTE_IDX, 0x60);
        set_color_byte(color, crate::core::COLOR_RED_BYTE_IDX, 0x80);
        set_color_byte(color, crate::core::COLOR_GREEN_BYTE_IDX, 0x30);
        set_color_byte(color, crate::core::COLOR_BLUE_BYTE_IDX, 0x30);
        return ChainCallbackResult::Continue;
    }
    if LOADED_STAGE.with(|cell| cell.borrow().as_ref().is_none_or(|s| s.script.is_empty())) {
        // TODO(port): a loaded STD file always has a script section.
        return ChainCallbackResult::Continue;
    }

    fn script_instr_at(index: usize) -> Option<StdRawInstr> {
        LOADED_STAGE.with(|cell| {
            cell.borrow()
                .as_ref()
                .and_then(|s| s.script.get(index).copied())
        })
    }

    loop {
        let Some(mut cur_instr) = script_instr_at(stage.instruction_index as usize) else {
            return ChainCallbackResult::Continue;
        };
        let opcode = cur_instr.opcode as i32;
        match opcode {
            x if x == StdOpcode::STD_OPCODE_CAMERA_POSITION_KEY as i32 => {
                let time = cur_instr.time;
                if time == -1 {
                    stage.position_interp_initial = get_float3_arg(&cur_instr);
                    stage.position = stage.position_interp_initial;
                } else if stage.script_time >= time {
                    let pos = get_float3_arg(&cur_instr);
                    stage.position = pos;
                    stage.position_interp_initial = pos;
                    stage.position_interp_start_time = time;
                    stage.instruction_index += 1;
                    let mut scan = stage.instruction_index as usize;
                    while let Some(next_instr) = script_instr_at(scan) {
                        cur_instr = next_instr;
                        if next_instr.opcode as i32
                            == StdOpcode::STD_OPCODE_CAMERA_POSITION_KEY as i32
                        {
                            break;
                        }
                        scan += 1;
                    }
                    stage.position_interp_end_time = cur_instr.time;
                    stage.position_interp_final = get_float3_arg(&cur_instr);
                }
            }
            x if x == StdOpcode::STD_OPCODE_FOG as i32 => {
                let time = cur_instr.time;
                if stage.script_time >= time {
                    stage.sky.fog_color = get_int_arg(&cur_instr, 0) as D3DCOLOR;
                    stage.sky.near_plane = get_float_arg(&cur_instr, 1);
                    stage.sky.far_plane = get_float_arg(&cur_instr, 2);
                    if stage.sky_interp_duration == 0 {
                        let fog_color = stage.sky.fog_color;
                        let near_bits = stage.sky.near_plane.to_bits();
                        let far_bits = stage.sky.far_plane.to_bits();
                        d3d_set_render_state(D3DRS_FOGCOLOR, fog_color);
                        d3d_set_render_state(D3DRS_FOGSTART, near_bits);
                        d3d_set_render_state(D3DRS_FOGEND, far_bits);
                    }
                    stage.instruction_index += 1;
                    stage.sky_interp_final = stage.sky;
                    continue;
                }
            }
            x if x == StdOpcode::STD_OPCODE_FOG_INTERP as i32 => {
                let time = cur_instr.time;
                if stage.script_time >= time {
                    stage.sky_interp_initial = stage.sky;
                    stage.sky_interp_duration = get_int_arg(&cur_instr, 0);
                    stage.sky_interp_time.set_current(0);
                    stage.instruction_index += 1;
                    continue;
                }
            }
            x if x == StdOpcode::STD_OPCODE_CAMERA_FACING as i32 => {
                let time = cur_instr.time;
                if stage.script_time >= time {
                    stage.facing_interp_initial = stage.facing_interp_final;
                    stage.facing_interp_final = get_float3_arg(&cur_instr);
                    stage.instruction_index += 1;
                    continue;
                }
            }
            x if x == StdOpcode::STD_OPCODE_CAMERA_FACING_INTERP_LINEAR as i32 => {
                let time = cur_instr.time;
                if stage.script_time >= time {
                    stage.facing_interp_duration = get_int_arg(&cur_instr, 0);
                    stage.facing_interp_time.set_current(0);
                    stage.instruction_index += 1;
                    continue;
                }
            }
            x if x == StdOpcode::STD_OPCODE_STD_PAUSE as i32
                && stage.unpause_flag != 0 => {
                    stage.instruction_index += 1;
                    stage.unpause_flag = 0;
                    continue;
                }
            _ => {}
        }

        // Common interpolation / per-frame work. Reached by CAMERA_POSITION_KEY
        // and by any instruction whose time has not arrived yet.
        if cur_instr.time != -1 {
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
            d3d_set_render_state(D3DRS_FOGCOLOR, fog_color);
            d3d_set_render_state(D3DRS_FOGSTART, near_bits);
            d3d_set_render_state(D3DRS_FOGEND, far_bits);
            if stage.sky_interp_time >= stage.sky_interp_duration {
                stage.sky_interp_duration = 0;
            }
        }
        if cur_instr.opcode as i32 != StdOpcode::STD_OPCODE_STD_PAUSE as i32 {
            stage.script_time.tick();
        }
        let _ = stage.StepObjects();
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
    if stage.sky_needs_setup != 0 {
        stage.sky_needs_setup = 0;
        d3d_set_render_state(D3DRS_FOGCOLOR, fog_color);
    }
    d3d_set_render_state(D3DRS_FOGSTART, near_bits);
    d3d_set_render_state(D3DRS_FOGEND, far_bits);

    // Stop drawing the background after the spell background has faded in.
    if stage.spellcard_state <= SpellcardState::SPELL_STATE_FADING_IN as i32
        && gui(|g| g.is_stage_finished()) == FALSE
    {
        let _ = stage.DrawLayer(0);
        let _ = stage.DrawLayer(1);
    }
    ChainCallbackResult::Continue
}

/// `ChainCallbackResult Stage_OnDrawLowPrio(Stage *stage)` (Stage.cpp:223).
pub fn Stage_OnDrawLowPrio(stage: &mut Stage) -> ChainCallbackResult {
    if stage.spellcard_state <= SpellcardState::SPELL_STATE_FADING_IN as i32
        && gui(|g| g.is_stage_finished()) == FALSE
    {
        let _ = stage.DrawLayer(2);
        let _ = stage.DrawLayer(3);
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
    let viewport = supervisor(|sup| sup.viewport);
    d3d_set_viewport(&viewport);
    let mut plane = 1000.0f32;
    d3d_set_render_state(D3DRS_FOGSTART, plane.to_bits());
    plane = 2000.0;
    d3d_set_render_state(D3DRS_FOGEND, plane.to_bits());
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
    if stage.Load(files.anm_file, files.std_file).is_error() {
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
    d3d_set_render_state(D3DRS_FOGCOLOR, fog_color);
    d3d_set_render_state(D3DRS_FOGSTART, near_bits);
    d3d_set_render_state(D3DRS_FOGEND, far_bits);
    ZunResult::ZunSuccess
}

thread_local! {
    static G_STAGE: std::cell::RefCell<Stage> = std::cell::RefCell::new(Stage::new());
}

/// Applies `f` to the global `g_Stage`.
pub fn with_stage<R>(f: impl FnOnce(&mut Stage) -> R) -> R {
    G_STAGE.with(|cell| f(&mut cell.borrow_mut()))
}

extern "C" fn stage_on_update(_arg: *mut c_void) -> ChainCallbackResult {
    with_stage(Stage_OnUpdate)
}

extern "C" fn stage_on_draw_high_prio(_arg: *mut c_void) -> ChainCallbackResult {
    with_stage(Stage_OnDrawHighPrio)
}

extern "C" fn stage_on_draw_low_prio(_arg: *mut c_void) -> ChainCallbackResult {
    with_stage(Stage_OnDrawLowPrio)
}

extern "C" fn stage_added_callback(_arg: *mut c_void) -> ZunResult {
    with_stage(Stage_AddedCallback)
}

extern "C" fn stage_deleted_callback(_arg: *mut c_void) -> ZunResult {
    with_stage(Stage_DeletedCallback)
}

thread_local! {
    static STAGE_CALC_HANDLE: std::cell::Cell<*mut ChainElem> =
        const { std::cell::Cell::new(std::ptr::null_mut()) };
    static STAGE_HIGH_HANDLE: std::cell::Cell<*mut ChainElem> =
        const { std::cell::Cell::new(std::ptr::null_mut()) };
    static STAGE_LOW_HANDLE: std::cell::Cell<*mut ChainElem> =
        const { std::cell::Cell::new(std::ptr::null_mut()) };
}

/// `ZunResult Stage_RegisterChain(u32 stage)` (Stage.cpp:312).
pub fn Stage_RegisterChain(stage: u32) -> ZunResult {
    with_stage(|stg| {
        *stg = Stage::new(); // ZERO_MEMORY(stg)
        stg.std_file = std::ptr::null_mut();
        stg.tick_count.set_current(0);
        stg.stage = stage;
    });

    let calc_ptr = crate::core::func_chain().create_elem_with(
        stage_on_update as ChainCallback,
        std::ptr::null_mut(),
        Some(stage_added_callback as ChainAddedCallback),
        Some(stage_deleted_callback as ChainDeletedCallback),
    );
    STAGE_CALC_HANDLE.with(|c| c.set(calc_ptr));
    if crate::core::func_chain()
        .add_to_calc_chain(calc_ptr, TH_CHAIN_PRIO_CALC_STAGE)
        .is_error()
    {
        return ZunResult::ZunError;
    }

    let high_ptr = crate::core::func_chain().create_elem_with(
        stage_on_draw_high_prio as ChainCallback,
        std::ptr::null_mut(),
        None,
        None,
    );
    STAGE_HIGH_HANDLE.with(|c| c.set(high_ptr));
    crate::core::func_chain().add_to_draw_chain(high_ptr, TH_CHAIN_PRIO_DRAW_HIGH_PRIO_STAGE);

    let low_ptr = crate::core::func_chain().create_elem_with(
        stage_on_draw_low_prio as ChainCallback,
        std::ptr::null_mut(),
        None,
        None,
    );
    STAGE_LOW_HANDLE.with(|c| c.set(low_ptr));
    crate::core::func_chain().add_to_draw_chain(low_ptr, TH_CHAIN_PRIO_DRAW_LOW_PRIO_STAGE);
    ZunResult::ZunSuccess
}

/// `ZunResult Stage_DeletedCallback(Stage *s)` (Stage.cpp:341).
pub fn Stage_DeletedCallback(s: &mut Stage) -> ZunResult {
    anm_manager(|m| m.unload_anm(ANM_FILE_STAGEBG));
    LOADED_STAGE.with(|cell| {
        *cell.borrow_mut() = None;
    });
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
    chain.cut(STAGE_CALC_HANDLE.with(|c| c.replace(std::ptr::null_mut())));
    chain.cut(STAGE_HIGH_HANDLE.with(|c| c.replace(std::ptr::null_mut())));
    chain.cut(STAGE_LOW_HANDLE.with(|c| c.replace(std::ptr::null_mut())));
}

/// Cirno `Stage` static chain callbacks and registration entry points.
impl Stage {
    pub fn OnUpdate(stage: &mut Stage) -> ChainCallbackResult {
        Stage_OnUpdate(stage)
    }

    pub fn OnDraw(stage: &mut Stage) -> ChainCallbackResult {
        Stage_OnDrawHighPrio(stage)
    }

    pub fn OnDraw2(stage: &mut Stage) -> ChainCallbackResult {
        Stage_OnDrawLowPrio(stage)
    }

    pub fn AddedCallback(stage: &mut Stage) -> ZunResult {
        Stage_AddedCallback(stage)
    }

    pub fn DeletedCallback(stage: &mut Stage) -> ZunResult {
        Stage_DeletedCallback(stage)
    }

    pub fn RegisterChain(stage: u32) -> ZunResult {
        Stage_RegisterChain(stage)
    }

    pub fn RemoveChain() {
        Stage_CutChain();
    }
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
        assert_eq!(G_STAGE_FILES[0].anm_file, "dummy");
        assert_eq!(G_STAGE_FILES[1].std_file, "data/stage1.std");
        assert_eq!(G_STAGE_FILES[7].anm_file, "data/stg7bg.anm");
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
        assert_eq!(stage.script_time.previous, 0);
        assert_eq!(stage.tick_count.previous, 0);
        assert_eq!(Stage_OnUpdate(&mut stage), ChainCallbackResult::Continue);
        assert_eq!(stage.DrawLayer(0), ZunResult::ZunSuccess);
        assert_eq!(stage.StepObjects(), ZunResult::ZunSuccess);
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
