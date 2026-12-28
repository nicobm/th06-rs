//! Renders a real ANM script with the Vulkan backend.
//!
//! Run from a folder containing the game's DAT archives:
//!   TH06_DUMP_FRAME=/tmp/frame.rgba cargo run --offline --example preview_anm

use th06::spriteengine::{current_draw_vertices, SpriteEngine};
use th06::assets;
use th06::game::{AnmVm, ANM_OFFSET_TITLE01};

fn main() {
    assets::init_from_current_dir();

    let mut manager = SpriteEngine::new();
    let loaded = manager.LoadAnm(0, "data/title01.anm", ANM_OFFSET_TITLE01);
    println!("load title01.anm: {loaded:?}");
    if loaded.is_error() {
        return;
    }

    let candidates: Vec<i32> = manager
        .scripts
        .iter()
        .enumerate()
        .filter(|&(_, &script)| script != 0)
        .map(|(idx, _)| idx as i32)
        .collect();
    println!(
        "scripts loaded: {} (first: {:?})",
        candidates.len(),
        candidates.first()
    );

    let mut vm = AnmVm::new();
    for script_id in candidates.iter().take(24) {
        manager.SetNewScript(&mut vm, *script_id);
        let _ = manager.RunAnm(&mut vm);
        vm.flags.set_is_visible(true);
        vm.flags.set_is_visible_override(true);
        if vm.color == th06::core::COLOR_NONE {
            vm.color = th06::core::COLOR_WHITE;
        }
        let draw = manager.Draw2D(&vm);
        println!(
            "script {script_id:#x}: draw {draw:?}, sprite {}",
            vm.sprite == 0
        );
        if draw.is_success() {
            break;
        }
    }

    let mut vertices = current_draw_vertices();
    println!("vertices: {} bytes", vertices.len());
    // The script's sprite uses UV 0,0; override to sample the whole texture so
    // this preview exercises the sampler path with real ANM pixels.
    let uvs: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
    for (vertex, uv) in vertices.as_chunks_mut::<24>().0.iter_mut().zip(uvs) {
        vertex[16..20].copy_from_slice(&uv[0].to_le_bytes());
        vertex[20..24].copy_from_slice(&uv[1].to_le_bytes());
    }
    // ANM vertices are screen-space; map them to a full-screen clip quad so
    // the whole decoded texture is visible in this preview.
    let corners: [[f32; 2]; 4] = [[-1.0, -1.0], [1.0, -1.0], [-1.0, 1.0], [1.0, 1.0]];
    for (vertex, corner) in vertices.as_chunks_mut::<24>().0.iter_mut().zip(corners) {
        vertex[0..4].copy_from_slice(&corner[0].to_le_bytes());
        vertex[4..8].copy_from_slice(&corner[1].to_le_bytes());
    }

    #[cfg(feature = "platform")]
    {
        if let Err(error) = th06::platform::init(640, 480, "th06 ANM preview") {
            eprintln!("platform init: {error}");
            return;
        }
        let texture_id = th06::spriteengine::sprite_texture_id(&vm);
        println!("sprite texture: {texture_id:?}");
        if let Some(id) = texture_id {
            if let Some((width, height, pixels)) = manager.texture_rgba(id) {
                if let Ok(path) = std::env::var("TH06_DUMP_TEXTURE") {
                    let _ = std::fs::write(path, pixels);
                }
                let opaque = pixels.as_chunks::<4>().0.iter().filter(|p| p[3] != 0).count();
                let max_rgb = pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|p| p[0].max(p[1]).max(p[2]))
                    .max()
                    .unwrap_or(0);
                println!(
                    "texture: {width}x{height}, {} bytes, opaque={opaque}, max_rgb={max_rgb}",
                    pixels.len()
                );
                if std::env::var_os("TH06_SOLID_TEXTURE").is_some() {
                    let solid = vec![0xffu8; pixels.len()];
                    th06::platform::draw_textured_vertices_dump(
                        &vertices, 4, &solid, width, height,
                    );
                } else if std::env::var_os("TH06_BLOCK_TEXTURE").is_some() {
                    let mut block = vec![0u8; pixels.len()];
                    for y in 0..64usize {
                        for x in 0..64usize {
                            let i = (y * width as usize + x) * 4;
                            block[i..i + 4].copy_from_slice(&[0xff, 0xff, 0xff, 0xff]);
                        }
                    }
                    th06::platform::draw_textured_vertices_dump(
                        &vertices, 4, &block, width, height,
                    );
                } else {
                    th06::platform::draw_textured_vertices_dump(
                        &vertices, 4, pixels, width, height,
                    );
                }
            } else {
                println!("no decoded pixels for texture {id}");
                th06::platform::draw_vertices_dump(&vertices, 4);
            }
        } else {
            th06::platform::draw_vertices_dump(&vertices, 4);
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
}
