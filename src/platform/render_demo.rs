//! Optional end-to-end rendering check for the real binary.
//!
//! Set `TH06_RENDER_ANM=1` to draw a real title-screen ANM sprite each frame
//! through the same `AnmManager` and Vulkan textured pipeline used by the port.
//! Off by default: the managers still route their draws through shims.

use std::cell::RefCell;

use crate::anm::{current_draw_vertices, sprite_texture_id, G_ANM_MANAGER};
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
    G_ANM_MANAGER.with(|cell| {
        // SAFETY: single-threaded demo setup.
        let manager = unsafe { &mut *cell.get() };
        if manager
            .load_anm(0, "data/title01.anm", ANM_OFFSET_TITLE01)
            .is_error()
        {
            return None;
        }

        let scripts: Vec<i32> = manager
            .scripts
            .iter()
            .enumerate()
            .filter(|(_, script)| !script.is_null())
            .map(|(idx, _)| idx as i32)
            .collect();
        let mut vm = AnmVm::new();
        for script_id in scripts {
            manager.set_new_script(&mut vm, script_id);
            let _ = manager.run_anm(&mut vm);
            vm.flags.set_is_visible(true);
            vm.flags.set_is_visible_override(true);
            if vm.color == crate::core::COLOR_NONE {
                vm.color = crate::core::COLOR_WHITE;
            }
            if manager.draw_2d(&mut vm).is_success() {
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
            .chunks_exact_mut(24)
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
