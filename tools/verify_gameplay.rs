//! End-to-end live Wayland/Vulkan (+ OpenGL/Mesa Zink fallback) verification
//! for th06-rs using real 東方紅魔郷　～ the Embodiment of Scarlet Devil. assets.
//!
//! Usage:
//!     cargo run --example verify_gameplay -- /path/to/touhou6_folder

use std::collections::HashSet;
use std::env;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn resolve_default_assets_dir() -> Option<PathBuf> {
    if let Ok(env_dir) = env::var("TH06_ASSETS_DIR")
        && !env_dir.is_empty() {
            return Some(PathBuf::from(env_dir));
        }
    let candidate = if let Ok(xdg_data) = env::var("XDG_DATA_HOME") {
        PathBuf::from(xdg_data).join("th06-rs")
    } else if let Ok(home) = env::var("HOME") {
        PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("th06-rs")
    } else {
        return None;
    };
    candidate.exists().then_some(candidate)
}

fn decode_png_rgb(path: &Path) -> Result<(u32, u32, Vec<u8>), String> {
    let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder
        .read_info()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let mut buf = vec![0u8; reader.output_buffer_size().unwrap_or(0)];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let data = &buf[..info.buffer_size()];
    let rgb = match info.color_type {
        png::ColorType::Rgb => data.to_vec(),
        png::ColorType::Rgba => data
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|px| [px[0], px[1], px[2]])
            .collect(),
        other => {
            return Err(format!(
                "{}: unsupported PNG color type {other:?}",
                path.display()
            ))
        }
    };
    Ok((info.width, info.height, rgb))
}

struct ImageStats {
    non_black_pct: f64,
    mean_luma: f64,
    distinct_colors_sampled: usize,
}

fn image_stats(rgb: &[u8]) -> ImageStats {
    let n_pixels = rgb.len() / 3;
    let mut non_black = 0usize;
    let mut luma_sum = 0u64;
    let mut colors = HashSet::new();
    for px in rgb.as_chunks::<3>().0 {
        let (r, g, b) = (px[0], px[1], px[2]);
        if r > 8 || g > 8 || b > 8 {
            non_black += 1;
        }
        luma_sum += (r as u64 * 299 + g as u64 * 587 + b as u64 * 114) / 1000;
        if colors.len() < 4096 {
            colors.insert(((r as u32) << 16) | ((g as u32) << 8) | (b as u32));
        }
    }
    let denom = n_pixels.max(1) as f64;
    ImageStats {
        non_black_pct: 100.0 * non_black as f64 / denom,
        mean_luma: luma_sum as f64 / denom,
        distinct_colors_sampled: colors.len(),
    }
}

fn diff_pct(rgb_a: &[u8], rgb_b: &[u8]) -> f64 {
    assert_eq!(rgb_a.len(), rgb_b.len());
    let n_pixels = rgb_a.len() / 3;
    let mut changed = 0usize;
    for (a, b) in rgb_a.as_chunks::<3>().0.iter().zip(rgb_b.as_chunks::<3>().0) {
        let delta =
            a[0].abs_diff(b[0]) as u16 + a[1].abs_diff(b[1]) as u16 + a[2].abs_diff(b[2]) as u16;
        if delta > 15 {
            changed += 1;
        }
    }
    100.0 * changed as f64 / n_pixels.max(1) as f64
}

#[allow(clippy::too_many_arguments)]
fn run_case(
    binary: &Path,
    name: &str,
    assets_dir: &Path,
    dump_path: &Path,
    dump_at: u32,
    exit_after: u32,
    script_keys: Option<&str>,
    backend: Option<&str>,
) -> Result<(i32, String), String> {
    if dump_path.exists() {
        let _ = fs::remove_file(dump_path);
    }
    let mut cmd = Command::new(binary);
    cmd.current_dir(assets_dir);
    if env::var_os("WAYLAND_DISPLAY").is_none() {
        cmd.env("WAYLAND_DISPLAY", "wayland-0");
    }
    if env::var_os("XDG_RUNTIME_DIR").is_none() {
        cmd.env("XDG_RUNTIME_DIR", "/run/user/1000");
    }
    cmd.env("TH06_ASSETS_DIR", assets_dir)
        .env("TH06_FAST_BOOT", "1")
        .env("TH06_NO_AUDIO", "1")
        .env("TH06_DUMP_FRAME", dump_path)
        .env("TH06_DUMP_AT_FRAME", dump_at.to_string())
        .env("TH06_EXIT_AFTER_FRAMES", exit_after.to_string());

    match script_keys {
        Some(keys) if !keys.is_empty() => {
            cmd.env("TH06_SCRIPT_KEYS", keys);
        }
        _ => {
            cmd.env_remove("TH06_SCRIPT_KEYS");
        }
    }
    match backend {
        Some(b) => {
            cmd.env("TH06_BACKEND", b);
        }
        None => {
            cmd.env_remove("TH06_BACKEND");
        }
    }

    let output = cmd
        .output()
        .map_err(|e| format!("failed to run {}: {e}", binary.display()))?;
    let code = output.status.code().unwrap_or(-1);
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let info: Vec<&str> = combined
        .lines()
        .filter(|line| line.contains("GPU adapter:") || line.to_ascii_lowercase().contains("panic"))
        .collect();
    println!(
        "[{name}] exit={code} dump={} ({})",
        dump_path.display(),
        info.join(" | ")
    );
    if code != 0 {
        let tail_start = combined.len().saturating_sub(1200);
        println!("{}", &combined[tail_start..]);
    }
    Ok((code, combined))
}

fn main() -> ExitCode {
    let binary = repo_root().join("target").join("debug").join("th06");
    if !binary.exists() {
        eprintln!(
            "Missing binary {}; run `cargo build --bin th06` first.",
            binary.display()
        );
        return ExitCode::from(2);
    }

    let assets_dir = env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .or_else(resolve_default_assets_dir);
    let Some(assets_dir) = assets_dir.filter(|p| p.exists()) else {
        eprintln!(
            "Missing assets directory. Pass `/path/to/touhou6_folder`, set TH06_ASSETS_DIR, \
             or install assets to ~/.local/share/th06-rs first."
        );
        return ExitCode::from(2);
    };

    let title_png = Path::new("/tmp/th06_test_title.png");
    let menu_base_png = Path::new("/tmp/th06_test_menu_base.png");
    let menu_png = Path::new("/tmp/th06_test_menu_down.png");
    let stage_png = Path::new("/tmp/th06_test_stage1.png");
    let gl_png = Path::new("/tmp/th06_test_gl.png");

    let (rc, _) = run_case(
        &binary,
        "title_vulkan",
        &assets_dir,
        title_png,
        75,
        80,
        None,
        None,
    )
    .expect("title_vulkan execution error");
    assert!(rc == 0 && title_png.exists(), "title_vulkan failed");
    let (w, h, title_rgb) = decode_png_rgb(title_png).expect("decode title_png");
    // The live window defaults to borderless fullscreen, so the captured
    // surface follows the compositor/monitor size rather than a fixed 4:3
    // window. Only require at least the logical 640x480 canvas.
    assert!(
        w >= 640 && h >= 480,
        "expected at least 640x480, got {w}x{h}"
    );
    let t_stats = image_stats(&title_rgb);
    println!(
        "  title stats: {w}x{h} non_black_pct={:.2} mean_luma={:.2} distinct_colors_sampled={}",
        t_stats.non_black_pct, t_stats.mean_luma, t_stats.distinct_colors_sampled
    );
    assert!(t_stats.non_black_pct > 15.0, "title looks blank");
    assert!(
        t_stats.distinct_colors_sampled >= 200,
        "title has too few colors: {}",
        t_stats.distinct_colors_sampled
    );

    let (rc, _) = run_case(
        &binary,
        "menu_open_vulkan",
        &assets_dir,
        menu_base_png,
        105,
        110,
        Some("45-48:shoot"),
        None,
    )
    .expect("menu_open_vulkan execution error");
    assert!(rc == 0 && menu_base_png.exists(), "menu_open_vulkan failed");
    let (_, _, menu_base_rgb) = decode_png_rgb(menu_base_png).expect("decode menu_base_png");

    let (rc, _) = run_case(
        &binary,
        "menu_down_vulkan",
        &assets_dir,
        menu_png,
        105,
        110,
        Some("45-48:shoot,85-90:down"),
        None,
    )
    .expect("menu_down_vulkan execution error");
    assert!(rc == 0 && menu_png.exists(), "menu_down_vulkan failed");
    let (_, _, menu_rgb) = decode_png_rgb(menu_png).expect("decode menu_png");
    let menu_diff = diff_pct(&menu_base_rgb, &menu_rgb);
    println!("  menu diff vs open menu: {menu_diff:.2}%");
    assert!(
        menu_diff > 0.3,
        "down key had no visible effect on menu ({menu_diff:.2}%)"
    );

    let (rc, _) = run_case(
        &binary,
        "stage1_vulkan",
        &assets_dir,
        stage_png,
        460,
        465,
        Some("45-48:shoot,85-88:shoot,175-178:shoot,230-233:shoot,270-273:shoot,350-455:shoot,350-395:right,395-455:up"),
        None,
    )
    .expect("stage1_vulkan execution error");
    assert!(rc == 0 && stage_png.exists(), "stage1_vulkan failed");
    let (_, _, stage_rgb) = decode_png_rgb(stage_png).expect("decode stage_png");
    let s_stats = image_stats(&stage_rgb);
    let stage_diff = diff_pct(&title_rgb, &stage_rgb);
    println!(
        "  stage1 stats: non_black_pct={:.2} mean_luma={:.2} distinct_colors_sampled={} diff vs title={stage_diff:.2}%",
        s_stats.non_black_pct, s_stats.mean_luma, s_stats.distinct_colors_sampled
    );
    assert!(s_stats.non_black_pct > 20.0, "stage1 looks blank");
    assert!(
        stage_diff > 15.0,
        "stage1 did not leave title screen ({stage_diff:.2}%)"
    );

    let (rc_gl, stderr_gl) = run_case(
        &binary,
        "gl_zink_fallback",
        &assets_dir,
        gl_png,
        60,
        65,
        None,
        Some("gl"),
    )
    .expect("gl_zink_fallback execution error");
    assert!(
        rc_gl == 0 && !stderr_gl.to_ascii_lowercase().contains("panic"),
        "gl_fallback panicked"
    );
    assert!(gl_png.exists(), "gl_fallback did not produce PNG");
    let (gw, gh, gl_rgb) = decode_png_rgb(gl_png).expect("decode gl_png");
    assert_eq!(
        (gw, gh),
        (w, h),
        "gl_fallback resolution {gw}x{gh} differs from title {w}x{h}"
    );
    let gl_stats = image_stats(&gl_rgb);
    println!(
        "  gl_fallback stats: {gw}x{gh} non_black_pct={:.2} mean_luma={:.2} distinct_colors_sampled={}",
        gl_stats.non_black_pct, gl_stats.mean_luma, gl_stats.distinct_colors_sampled
    );
    assert!(gl_stats.non_black_pct > 15.0, "gl_fallback looks blank");

    // --- Additional live-asset screens/scenarios ---
    let pause_png = Path::new("/tmp/th06_test_pause.png");
    let pause_keys = "45-48:shoot,85-88:shoot,175-178:shoot,230-233:shoot,270-273:shoot,350-455:shoot,350-395:right,395-455:up,480-482:menu";
    let (rc, _) = run_case(
        &binary,
        "pause_menu",
        &assets_dir,
        pause_png,
        525,
        530,
        Some(pause_keys),
        None,
    )
    .expect("pause_menu execution error");
    assert!(rc == 0 && pause_png.exists(), "pause_menu failed");
    let (_, _, pause_rgb) = decode_png_rgb(pause_png).expect("decode pause_png");
    let pause_diff = diff_pct(&stage_rgb, &pause_rgb);
    println!("  pause diff vs stage1: {pause_diff:.2}%");
    assert!(pause_diff > 2.0, "pause menu did not change stage view");
    assert!(image_stats(&pause_rgb).non_black_pct > 15.0, "pause looks blank");

    let options_png = Path::new("/tmp/th06_test_options.png");
    let options_keys = "45-48:shoot,85-88:down,105-108:down,125-128:down,145-148:down,165-168:down,185-188:shoot";
    let (rc, _) = run_case(
        &binary,
        "options_menu",
        &assets_dir,
        options_png,
        260,
        265,
        Some(options_keys),
        None,
    )
    .expect("options_menu execution error");
    assert!(rc == 0 && options_png.exists(), "options_menu failed");
    let (_, _, options_rgb) = decode_png_rgb(options_png).expect("decode options_png");
    let options_diff = diff_pct(&menu_base_rgb, &options_rgb);
    println!("  options diff vs main menu: {options_diff:.2}%");
    assert!(options_diff > 1.0, "options menu did not open");
    assert!(image_stats(&options_rgb).non_black_pct > 15.0, "options looks blank");

    let keyconfig_png = Path::new("/tmp/th06_test_keyconfig.png");
    let keyconfig_keys = "45-48:shoot,85-88:down,105-108:down,125-128:down,145-148:down,165-168:down,185-188:shoot,240-243:down,255-258:down,270-273:down,285-288:down,300-303:down,315-318:down,330-333:down,345-348:shoot";
    let (rc, _) = run_case(
        &binary,
        "key_config_menu",
        &assets_dir,
        keyconfig_png,
        520,
        525,
        Some(keyconfig_keys),
        None,
    )
    .expect("key_config_menu execution error");
    assert!(rc == 0 && keyconfig_png.exists(), "key_config_menu failed");
    let (_, _, keyconfig_rgb) = decode_png_rgb(keyconfig_png).expect("decode keyconfig_png");
    let keyconfig_diff = diff_pct(&options_rgb, &keyconfig_rgb);
    println!("  keyconfig diff vs options: {keyconfig_diff:.2}%");
    assert!(keyconfig_diff > 1.0, "key config menu did not open");
    assert!(image_stats(&keyconfig_rgb).non_black_pct > 15.0, "keyconfig looks blank");

    let music_open_png = Path::new("/tmp/th06_test_music_open.png");
    let music_down_png = Path::new("/tmp/th06_test_music_down.png");
    let music_open_keys = "45-48:shoot,85-88:down,105-108:down,125-128:down,145-148:down,165-168:shoot";
    let music_down_keys = "45-48:shoot,85-88:down,105-108:down,125-128:down,145-148:down,165-168:shoot,290-293:down";
    let (rc, _) = run_case(
        &binary,
        "music_room_open",
        &assets_dir,
        music_open_png,
        300,
        305,
        Some(music_open_keys),
        None,
    )
    .expect("music_room_open execution error");
    assert!(rc == 0 && music_open_png.exists(), "music_room_open failed");
    let (_, _, music_open_rgb) = decode_png_rgb(music_open_png).expect("decode music_open_png");
    let (rc, _) = run_case(
        &binary,
        "music_room_navigation",
        &assets_dir,
        music_down_png,
        340,
        345,
        Some(music_down_keys),
        None,
    )
    .expect("music_room_navigation execution error");
    assert!(rc == 0 && music_down_png.exists(), "music_room_navigation failed");
    let (_, _, music_down_rgb) = decode_png_rgb(music_down_png).expect("decode music_down_png");
    let music_open_diff = diff_pct(&menu_base_rgb, &music_open_rgb);
    let music_nav_diff = diff_pct(&music_open_rgb, &music_down_rgb);
    println!("  music diff vs menu: {music_open_diff:.2}%, navigation: {music_nav_diff:.2}%");
    assert!(music_open_diff > 1.0, "music room did not open");
    assert!(music_nav_diff > 0.3, "music room cursor did not move");
    assert!(image_stats(&music_open_rgb).non_black_pct > 15.0, "music room looks blank");

    let result_open_png = Path::new("/tmp/th06_test_result_open.png");
    let result_down_png = Path::new("/tmp/th06_test_result_down.png");
    let result_open_keys = "45-48:shoot,85-88:down,105-108:down,125-128:down,145-148:shoot";
    let result_down_keys = "45-48:shoot,85-88:down,105-108:down,125-128:down,145-148:shoot,350-353:down";
    let (rc, _) = run_case(
        &binary,
        "result_screen_open",
        &assets_dir,
        result_open_png,
        320,
        325,
        Some(result_open_keys),
        None,
    )
    .expect("result_screen_open execution error");
    assert!(rc == 0 && result_open_png.exists(), "result_screen_open failed");
    let (_, _, result_open_rgb) = decode_png_rgb(result_open_png).expect("decode result_open_png");
    let (rc, _) = run_case(
        &binary,
        "result_screen_navigation",
        &assets_dir,
        result_down_png,
        420,
        425,
        Some(result_down_keys),
        None,
    )
    .expect("result_screen_navigation execution error");
    assert!(
        rc == 0 && result_down_png.exists(),
        "result_screen_navigation failed"
    );
    let (_, _, result_down_rgb) = decode_png_rgb(result_down_png).expect("decode result_down_png");
    let result_open_diff = diff_pct(&menu_base_rgb, &result_open_rgb);
    let result_nav_diff = diff_pct(&result_open_rgb, &result_down_rgb);
    println!(
        "  result diff vs menu: {result_open_diff:.2}%, navigation: {result_nav_diff:.2}%"
    );
    assert!(result_open_diff > 1.0, "result screen did not open");
    assert!(result_nav_diff > 0.3, "result screen cursor did not move");
    assert!(image_stats(&result_open_rgb).non_black_pct > 15.0, "result looks blank");

    let replay_png = Path::new("/tmp/th06_test_replay.png");
    let replay_keys = "45-48:shoot,85-88:down,105-108:down,145-148:shoot";
    let (rc, _) = run_case(
        &binary,
        "replay_menu_screen",
        &assets_dir,
        replay_png,
        260,
        265,
        Some(replay_keys),
        None,
    )
    .expect("replay_menu_screen execution error");
    assert!(rc == 0 && replay_png.exists(), "replay_menu_screen failed");
    let (_, _, replay_rgb) = decode_png_rgb(replay_png).expect("decode replay_png");
    let replay_diff = diff_pct(&menu_base_rgb, &replay_rgb);
    println!("  replay menu diff vs main menu: {replay_diff:.2}%");
    assert!(replay_diff > 1.0, "replay menu did not open");
    assert!(image_stats(&replay_rgb).non_black_pct > 15.0, "replay menu looks blank");

    println!("ALL GAMEPLAY CHECKS PASSED");
    ExitCode::SUCCESS
}
