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

use th06::core::ZunResult;
use th06::replay::{ReplayFileHeader, ValidateReplay};
use th06::resultscreen::{ResultScreen, Th6k, LoadScoreDat, SaveScoreDat};
use th06::system::game_manager::with_game_manager;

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
    run_case_with_env(
        binary,
        name,
        assets_dir,
        dump_path,
        dump_at,
        exit_after,
        script_keys,
        backend,
        &[],
    )
}

#[allow(clippy::too_many_arguments)]
fn run_case_with_env(
    binary: &Path,
    name: &str,
    assets_dir: &Path,
    dump_path: &Path,
    dump_at: u32,
    exit_after: u32,
    script_keys: Option<&str>,
    backend: Option<&str>,
    extra_env: &[(&str, Option<&str>)],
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
        .env("TH06_FAST_FRAMES", "1")
        .env("TH06_HEADLESS", "1")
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
    for &(key, value) in extra_env {
        match value {
            Some(value) => {
                cmd.env(key, value);
            }
            None => {
                cmd.env_remove(key);
            }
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

fn fresh_sandbox(assets_dir: &Path, tag: &str) -> PathBuf {
    let sandbox = env::temp_dir().join(format!("th06_verify_{tag}"));
    let _ = fs::remove_dir_all(&sandbox);
    fs::create_dir_all(&sandbox).expect("create verification sandbox");
    fs::create_dir_all(sandbox.join("replay")).expect("create sandbox replay dir");
    for entry in fs::read_dir(assets_dir).expect("read assets dir") {
        let entry = entry.expect("read asset entry");
        let file_name = entry.file_name();
        let name = file_name.to_string_lossy();
        if matches!(
            name.as_ref(),
            "score.dat" | "cfg.cfg" | "東方紅魔郷.cfg" | "log.txt" | "replay"
        ) {
            continue;
        }
        if !entry.file_type().expect("asset file type").is_file() {
            continue;
        }
        let src = entry.path();
        let dst = sandbox.join(&file_name);
        if fs::hard_link(&src, &dst).is_err() {
            fs::copy(&src, &dst).expect("copy asset into sandbox");
        }
    }
    sandbox
}

fn write_unlocked_score_dat(sandbox: &Path) {
    let old_dir = env::current_dir().expect("current dir");
    env::set_current_dir(sandbox).expect("enter sandbox dir");
    let mut screen = ResultScreen::new();
    screen.score_dat = Some(LoadScoreDat("__missing_score__.dat"));
    screen.file_header = Th6k::new();
    with_game_manager(|gm| {
        for clrd in &mut gm.clrd {
            for difficulty in 0..5 {
                clrd.stages_cleared[difficulty] = 6;
                clrd.stages_cleared_without_continues[difficulty] =
                    if difficulty == 0 { 6 } else { 99 };
            }
        }
    });
    SaveScoreDat(&screen);
    env::set_current_dir(old_dir).expect("restore working dir");
    let path = sandbox.join("score.dat");
    let bytes = fs::read(&path).expect("read generated score.dat");
    assert!(bytes.len() > 0x50, "generated score.dat is too small");
}

fn assert_score_dat_contains_name(path: &Path, expected_name: &[u8]) {
    let bytes = fs::read(path).expect("read score.dat for name check");
    let mut buf = bytes.clone();
    let file_size = buf.len();
    if file_size >= 0x16 {
        let mut xor_value = 0u8;
        for i in 0..file_size.saturating_sub(2) {
            xor_value = xor_value.wrapping_add(buf[i + 1]);
            xor_value = (xor_value & 0xe0) >> 5 | (xor_value & 0x1f) << 3;
            buf[i + 2] ^= xor_value;
        }
    }
    assert!(
        buf.windows(expected_name.len())
            .any(|window| window == expected_name),
        "saved score.dat does not contain high-score name {:?}",
        expected_name
    );
}

fn pcm_capture_stats(path: &Path) -> (f32, u64) {
    let bytes = fs::read(path).expect("read PCM capture");
    let mut peak = 0.0f32;
    let mut nonzero = 0u64;
    for frame in bytes.as_chunks::<8>().0 {
        let l = f32::from_le_bytes([frame[0], frame[1], frame[2], frame[3]]);
        let r = f32::from_le_bytes([frame[4], frame[5], frame[6], frame[7]]);
        if l != 0.0 || r != 0.0 {
            nonzero += 1;
        }
        peak = peak.max(l.abs()).max(r.abs());
    }
    (peak, nonzero)
}

fn read_audio_events(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

fn assert_valid_saved_replay(path: &Path) -> ReplayFileHeader {
    assert!(path.exists(), "replay file was not saved at {}", path.display());
    let mut bytes = fs::read(path).expect("read saved replay");
    assert!(
        bytes.len() >= th06::replay::REPLAY_HEADER_SIZE,
        "saved replay is shorter than the header"
    );
    assert_eq!(
        ValidateReplay(&mut bytes),
        ZunResult::ZunSuccess,
        "saved replay failed validation"
    );
    let header = ReplayFileHeader::from_bytes(&bytes).expect("parse saved replay header");
    assert_eq!(&header.magic, b"T6RP");
    assert_eq!(
        &header.name[..8],
        b"AAAAAAAA",
        "replay name was not persisted: {:?}",
        header.name
    );
    assert!(
        header.stage_replay_data[0] != 0,
        "saved replay has no stage 1 data"
    );
    header
}

fn stage1_boss_script() -> String {
    let mut keys = String::from(
        "45-48:shoot,85-88:shoot,150-153:up,175-178:shoot,210-213:right,230-233:shoot,275-278:shoot,350-4500:shoot",
    );
    for step in 0..65 {
        let start = 1900 + step * 40;
        let direction = if step % 2 == 0 { "left" } else { "right" };
        keys.push_str(&format!(",{}-{}:{direction}", start, start + 40));
    }
    keys.push_str(",2600-2603:bomb,2950-2953:bomb,3300-3303:bomb");
    keys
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
    // Never mutate the user's asset folder (cfg.cfg, score.dat, replay/).
    // Hard-link the static game assets into a fresh sandbox and run there.
    let assets_dir = fresh_sandbox(&assets_dir, "baseline");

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

    #[cfg(feature = "gl")]
    {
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
    }
    #[cfg(not(feature = "gl"))]
    let _ = &gl_png;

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

    let fast = &[("TH06_FAST_FRAMES", Some("1"))][..];

    // --- Retry / continue menu after game over ---
    let game_over_keys = "45-48:shoot,85-88:shoot,175-178:shoot,230-233:shoot,270-273:shoot,350-3400:shoot";
    let retry_png = Path::new("/tmp/th06_test_retry_menu.png");
    let (rc, _) = run_case_with_env(
        &binary,
        "retry_after_death",
        &assets_dir,
        retry_png,
        3500,
        3505,
        Some(game_over_keys),
        None,
        fast,
    )
    .expect("retry_after_death execution error");
    assert!(rc == 0 && retry_png.exists(), "retry_after_death failed");
    let (_, _, retry_rgb) = decode_png_rgb(retry_png).expect("decode retry_png");
    assert!(
        image_stats(&retry_rgb).non_black_pct > 10.0,
        "retry menu looks blank"
    );
    let retry_resume_png = Path::new("/tmp/th06_test_retry_resume.png");
    let retry_yes_keys = format!("{game_over_keys},3450-3453:down,3480-3483:shoot");
    let (rc, _) = run_case_with_env(
        &binary,
        "retry_after_death_resume",
        &assets_dir,
        retry_resume_png,
        3650,
        3655,
        Some(&retry_yes_keys),
        None,
        fast,
    )
    .expect("retry_after_death_resume execution error");
    assert!(
        rc == 0 && retry_resume_png.exists(),
        "retry_after_death_resume failed"
    );
    let (_, _, retry_resume_rgb) =
        decode_png_rgb(retry_resume_png).expect("decode retry_resume_png");
    let retry_diff = diff_pct(&retry_rgb, &retry_resume_rgb);
    println!("  retry menu diff vs resumed stage: {retry_diff:.2}%");
    assert!(retry_diff > 1.0, "retry Yes did not resume gameplay");
    assert!(
        image_stats(&retry_resume_rgb).non_black_pct > 15.0,
        "resumed stage looks blank"
    );

    // --- High-score result name entry and saving ---
    let name_png = Path::new("/tmp/th06_test_result_name_entry.png");
    let name_result_script = "45-48:shoot,85-88:shoot,175-178:shoot,230-233:shoot,270-273:shoot,350-3400:shoot,3450-3453:shoot,3800-3802:shoot,3830-3832:shoot,3860-3862:shoot,3890-3892:shoot,3920-3922:shoot,3950-3952:shoot,3980-3982:shoot,4010-4012:shoot,4050-4052:shoot,4200-4202:shoot,4350-4352:shoot,4420-4422:shoot,4500-4502:shoot,4530-4532:shoot,4560-4562:shoot,4590-4592:shoot,4620-4622:shoot,4650-4652:shoot,4680-4682:shoot,4710-4712:shoot,4760-4762:shoot";
    let name_sandbox = fresh_sandbox(&assets_dir, "result_name");
    let (rc, _) = run_case_with_env(
        &binary,
        "result_name_entry",
        &name_sandbox,
        name_png,
        3650,
        4900,
        Some(name_result_script),
        None,
        fast,
    )
    .expect("result_name_entry execution error");
    assert!(rc == 0 && name_png.exists(), "result_name_entry failed");
    let (_, _, name_rgb) = decode_png_rgb(name_png).expect("decode name_png");
    let name_diff = diff_pct(&menu_base_rgb, &name_rgb);
    println!("  result name-entry diff vs menu: {name_diff:.2}%");
    assert!(name_diff > 1.0, "result name-entry screen did not open");
    assert!(
        image_stats(&name_rgb).non_black_pct > 15.0,
        "result name-entry looks blank"
    );
    let saved_score_path = name_sandbox.join("score.dat");
    assert!(
        saved_score_path.exists(),
        "result name-entry did not persist score.dat"
    );
    let saved_score_path_str = saved_score_path.to_string_lossy().into_owned();
    let score_dat = LoadScoreDat(&saved_score_path_str);
    assert!(
        score_dat.file_len > th06::resultscreen::SCORE_DAT_HEADER_SIZE,
        "saved score.dat has no records"
    );
    assert_score_dat_contains_name(&saved_score_path, b"AAAAAAAA");
    let saved_high_score = th06::resultscreen::LoadHighScores(&score_dat, None, 0, 1);
    println!("  saved high score (ReimuA Normal): {saved_high_score}");

    // --- Replay record/save and playback from the replay browser ---
    let replay_save_png = Path::new("/tmp/th06_test_replay_save_done.png");
    let replay_sandbox = fresh_sandbox(&assets_dir, "replay_flow");
    let (rc, _) = run_case_with_env(
        &binary,
        "replay_record_and_playback",
        &replay_sandbox,
        replay_save_png,
        4900,
        4905,
        Some(name_result_script),
        None,
        fast,
    )
    .expect("replay_record_and_playback execution error");
    assert!(
        rc == 0 && replay_save_png.exists(),
        "replay_record_and_playback failed"
    );
    let saved_replay = replay_sandbox.join("replay").join("th6_01.rpy");
    let _header = assert_valid_saved_replay(&saved_replay);
    let replay_menu_png = Path::new("/tmp/th06_test_replay_saved_menu.png");
    let replay_menu_keys = "45-48:shoot,85-88:down,105-108:down,145-148:shoot";
    let (rc, _) = run_case_with_env(
        &binary,
        "replay_record_and_playback_menu",
        &replay_sandbox,
        replay_menu_png,
        260,
        265,
        Some(replay_menu_keys),
        None,
        fast,
    )
    .expect("replay playback menu execution error");
    assert!(
        rc == 0 && replay_menu_png.exists(),
        "replay playback menu failed"
    );
    let (_, _, replay_menu_rgb) =
        decode_png_rgb(replay_menu_png).expect("decode replay_menu_png");
    assert!(
        image_stats(&replay_menu_rgb).non_black_pct > 2.0,
        "saved replay menu looks blank"
    );
    let replay_play_png = Path::new("/tmp/th06_test_replay_saved_play.png");
    let replay_play_keys =
        "45-48:shoot,85-88:down,105-108:down,145-148:shoot,280-283:shoot,340-343:shoot";
    let (rc, _) = run_case_with_env(
        &binary,
        "replay_record_and_playback_play",
        &replay_sandbox,
        replay_play_png,
        600,
        605,
        Some(replay_play_keys),
        None,
        fast,
    )
    .expect("replay playback execution error");
    assert!(
        rc == 0 && replay_play_png.exists(),
        "replay playback failed"
    );
    let (_, _, replay_play_rgb) =
        decode_png_rgb(replay_play_png).expect("decode replay_play_png");
    let replay_play_diff = diff_pct(&replay_menu_rgb, &replay_play_rgb);
    println!("  replay playback diff vs replay menu: {replay_play_diff:.2}%");
    assert!(replay_play_diff > 5.0, "replay did not start gameplay");
    assert!(
        image_stats(&replay_play_rgb).non_black_pct > 15.0,
        "replay playback looks blank"
    );

    // --- Stages 2-6 via Practice mode and Extra via Extra Start ---
    let stages_sandbox = fresh_sandbox(&assets_dir, "stages");
    write_unlocked_score_dat(&stages_sandbox);
    let stage_case_base = "stages_2_to_6_and_extra";
    let mut stage_frames: Vec<(String, Vec<u8>)> = Vec::new();
    for stage_idx in 1..=5usize {
        let mut keys = String::from(
            "45-48:shoot,85-88:down,105-108:down,125-128:shoot,215-218:shoot,270-273:shoot,310-313:shoot",
        );
        for step in 0..stage_idx {
            let start = 350 + step * 20;
            keys.push_str(&format!(",{}-{}:down", start, start + 3));
        }
        let launch = 360 + stage_idx * 20;
        keys.push_str(&format!(",{}-{}:shoot,500-650:shoot", launch, launch + 3));
        let png_path = PathBuf::from(format!(
            "/tmp/th06_test_stage_practice_{}.png",
            stage_idx + 1
        ));
        let case_name = format!("{stage_case_base}_stage{}", stage_idx + 1);
        let (rc, _) = run_case_with_env(
            &binary,
            &case_name,
            &stages_sandbox,
            &png_path,
            650,
            655,
            Some(&keys),
            None,
            fast,
        )
        .expect("stage practice execution error");
        assert!(rc == 0 && png_path.exists(), "{case_name} failed");
        let (_, _, rgb) = decode_png_rgb(&png_path).expect("decode stage practice png");
        assert!(
            image_stats(&rgb).non_black_pct > 10.0,
            "{case_name} looks blank"
        );
        let diff_from_stage1 = diff_pct(&stage_rgb, &rgb);
        println!("  {case_name} diff vs stage1: {diff_from_stage1:.2}%");
        assert!(
            diff_from_stage1 > 1.0,
            "{case_name} does not look like a distinct stage"
        );
        stage_frames.push((case_name, rgb));
    }
    let extra_stage_png = Path::new("/tmp/th06_test_stage_extra.png");
    let extra_stage_keys =
        "45-48:shoot,85-88:down,105-108:shoot,195-198:shoot,250-253:shoot,290-293:shoot,450-650:shoot";
    let extra_case_name = format!("{stage_case_base}_extra");
    let (rc, _) = run_case_with_env(
        &binary,
        &extra_case_name,
        &stages_sandbox,
        extra_stage_png,
        650,
        655,
        Some(extra_stage_keys),
        None,
        fast,
    )
    .expect("extra stage execution error");
    assert!(rc == 0 && extra_stage_png.exists(), "{extra_case_name} failed");
    let (_, _, extra_stage_rgb) =
        decode_png_rgb(extra_stage_png).expect("decode extra stage png");
    assert!(
        image_stats(&extra_stage_rgb).non_black_pct > 10.0,
        "{extra_case_name} looks blank"
    );
    let extra_diff = diff_pct(&stage_rgb, &extra_stage_rgb);
    println!("  {extra_case_name} diff vs stage1: {extra_diff:.2}%");
    assert!(extra_diff > 1.0, "extra stage does not look distinct");
    stage_frames.push((extra_case_name, extra_stage_rgb));
    for (i, (name_a, rgb_a)) in stage_frames.iter().enumerate() {
        for (name_b, rgb_b) in stage_frames.iter().skip(i + 1) {
            let diff = diff_pct(rgb_a, rgb_b);
            assert!(
                diff > 0.5,
                "{name_a} and {name_b} look identical ({diff:.2}%)"
            );
        }
    }

    // --- All 5 difficulties and all 4 character/shot-type combinations ---
    let matrix_sandbox = fresh_sandbox(&assets_dir, "shot_matrix");
    write_unlocked_score_dat(&matrix_sandbox);
    let matrix_case_base = "all_shot_types_and_difficulties";
    let mut matrix_frames: Vec<((usize, usize, usize), Vec<u8>)> = Vec::new();
    for difficulty in 0..5usize {
        for character in 0..2usize {
            for shot_type in 0..2usize {
                let mut keys = String::from("45-48:shoot");
                if difficulty < 4 {
                    keys.push_str(",85-88:shoot");
                    match difficulty {
                        0 => keys.push_str(",150-153:up"),
                        1 => {}
                        2 => keys.push_str(",150-153:down"),
                        _ => keys.push_str(",150-153:down,165-168:down"),
                    }
                    keys.push_str(",175-178:shoot");
                    if character == 1 {
                        keys.push_str(",210-213:right");
                    }
                    keys.push_str(",230-233:shoot");
                    if shot_type == 1 {
                        keys.push_str(",265-268:down");
                    }
                    keys.push_str(",275-278:shoot,350-530:shoot");
                } else {
                    keys.push_str(",85-88:down,105-108:shoot,195-198:shoot");
                    if character == 1 {
                        keys.push_str(",228-231:right");
                    }
                    keys.push_str(",250-253:shoot");
                    if shot_type == 1 {
                        keys.push_str(",285-288:down");
                    }
                    keys.push_str(",295-298:shoot,350-530:shoot");
                }
                let png_path = PathBuf::from(format!(
                    "/tmp/th06_test_shot_d{difficulty}_c{character}_s{shot_type}.png"
                ));
                let case_name = format!(
                    "{matrix_case_base}_d{difficulty}_c{character}_s{shot_type}"
                );
                let (rc, _) = run_case_with_env(
                    &binary,
                    &case_name,
                    &matrix_sandbox,
                    &png_path,
                    530,
                    535,
                    Some(&keys),
                    None,
                    fast,
                )
                .expect("shot matrix execution error");
                assert!(rc == 0 && png_path.exists(), "{case_name} failed");
                let (_, _, rgb) = decode_png_rgb(&png_path).expect("decode shot matrix png");
                assert!(
                    image_stats(&rgb).non_black_pct > 10.0,
                    "{case_name} looks blank"
                );
                let diff_vs_title = diff_pct(&title_rgb, &rgb);
                assert!(diff_vs_title > 10.0, "{case_name} stayed on the title screen");
                matrix_frames.push(((difficulty, character, shot_type), rgb));
            }
        }
    }
    println!("  shot/difficulty matrix: {} stage combinations verified", matrix_frames.len());

    // Selection-screen evidence for every difficulty and every character/shot pair.
    let mut difficulty_frames: Vec<Vec<u8>> = Vec::new();
    for difficulty in 0..5usize {
        let mut keys = String::from("45-48:shoot");
        if difficulty < 4 {
            keys.push_str(",85-88:shoot");
            match difficulty {
                0 => keys.push_str(",150-153:up"),
                1 => {}
                2 => keys.push_str(",150-153:down"),
                _ => keys.push_str(",150-153:down,165-168:down"),
            }
        } else {
            keys.push_str(",85-88:down,105-108:shoot");
        }
        let png_path = PathBuf::from(format!("/tmp/th06_test_select_difficulty_{difficulty}.png"));
        let case_name = format!("{matrix_case_base}_difficulty{difficulty}");
        let (rc, _) = run_case_with_env(
            &binary,
            &case_name,
            &matrix_sandbox,
            &png_path,
            190,
            195,
            Some(&keys),
            None,
            fast,
        )
        .expect("difficulty selection execution error");
        assert!(rc == 0 && png_path.exists(), "{case_name} failed");
        let (_, _, rgb) = decode_png_rgb(&png_path).expect("decode difficulty screen png");
        assert!(
            image_stats(&rgb).non_black_pct > 10.0,
            "{case_name} looks blank"
        );
        difficulty_frames.push(rgb);
    }
    for i in 0..difficulty_frames.len() {
        for j in (i + 1)..difficulty_frames.len() {
            let diff = diff_pct(&difficulty_frames[i], &difficulty_frames[j]);
            assert!(
                diff > 0.1,
                "difficulty screens {i} and {j} look identical ({diff:.2}%)"
            );
        }
    }
    let mut shot_select_frames: Vec<Vec<u8>> = Vec::new();
    for character in 0..2usize {
        for shot_type in 0..2usize {
            let mut keys = String::from("45-48:shoot,85-88:shoot,175-178:shoot");
            if character == 1 {
                keys.push_str(",210-213:right");
            }
            keys.push_str(",230-233:shoot");
            if shot_type == 1 {
                keys.push_str(",265-268:down");
            }
            let png_path = PathBuf::from(format!(
                "/tmp/th06_test_select_c{character}_s{shot_type}.png"
            ));
            let case_name =
                format!("{matrix_case_base}_select_c{character}_s{shot_type}");
            let (rc, _) = run_case_with_env(
                &binary,
                &case_name,
                &matrix_sandbox,
                &png_path,
                270,
                275,
                Some(&keys),
                None,
                fast,
            )
            .expect("shot selection execution error");
            assert!(rc == 0 && png_path.exists(), "{case_name} failed");
            let (_, _, rgb) = decode_png_rgb(&png_path).expect("decode shot select png");
            assert!(
                image_stats(&rgb).non_black_pct > 10.0,
                "{case_name} looks blank"
            );
            shot_select_frames.push(rgb);
        }
    }
    for i in 0..shot_select_frames.len() {
        for j in (i + 1)..shot_select_frames.len() {
            let diff = diff_pct(&shot_select_frames[i], &shot_select_frames[j]);
            assert!(
                diff > 0.1,
                "shot-selection screens {i} and {j} look identical ({diff:.2}%)"
            );
        }
    }

    // --- Live WAV BGM and SFX output through the software mixer capture ---
    let bgm_pcm = "/tmp/th06_test_audio_bgm.pcm";
    let bgm_events = "/tmp/th06_test_audio_bgm.events";
    let _ = fs::remove_file(bgm_pcm);
    let _ = fs::remove_file(bgm_events);
    let bgm_sandbox = fresh_sandbox(&assets_dir, "audio_bgm");
    let bgm_png = Path::new("/tmp/th06_test_audio_bgm.png");
    let (rc, _) = run_case_with_env(
        &binary,
        "live_audio_wav_bgm_and_sfx",
        &bgm_sandbox,
        bgm_png,
        100,
        200,
        None,
        None,
        &[
            ("TH06_FAST_FRAMES", None),
            ("TH06_NO_AUDIO", None),
            ("TH06_AUDIO_CAPTURE", Some(bgm_pcm)),
            ("TH06_AUDIO_CAPTURE_FRAMES", Some("176400")),
            ("TH06_AUDIO_EVENTS", Some(bgm_events)),
        ],
    )
    .expect("live WAV BGM execution error");
    assert!(rc == 0 && bgm_png.exists(), "live WAV BGM run failed");
    let (bgm_peak, bgm_nonzero) = pcm_capture_stats(Path::new(bgm_pcm));
    let bgm_event_log = read_audio_events(Path::new(bgm_events));
    println!(
        "  WAV BGM capture peak={bgm_peak:.4} nonzero_frames={bgm_nonzero}"
    );
    assert!(
        bgm_peak > 0.005 && bgm_nonzero > 1000,
        "WAV BGM capture is silent or too short"
    );
    assert!(
        bgm_event_log.contains("bgm_load") && bgm_event_log.contains("th06_01.wav"),
        "title WAV BGM was not loaded: {bgm_event_log}"
    );
    assert!(
        bgm_event_log.contains("bgm_play"),
        "title WAV BGM was not started: {bgm_event_log}"
    );

    let sfx_pcm = "/tmp/th06_test_audio_sfx.pcm";
    let sfx_events = "/tmp/th06_test_audio_sfx.events";
    let _ = fs::remove_file(sfx_pcm);
    let _ = fs::remove_file(sfx_events);
    let sfx_sandbox = fresh_sandbox(&assets_dir, "audio_sfx");
    let sfx_png = Path::new("/tmp/th06_test_audio_sfx.png");
    let (rc, _) = run_case_with_env(
        &binary,
        "live_audio_wav_bgm_and_sfx_sfx",
        &sfx_sandbox,
        sfx_png,
        120,
        170,
        Some("45-48:shoot,70-73:down,90-93:shoot,115-118:shoot"),
        None,
        &[
            ("TH06_FAST_FRAMES", None),
            ("TH06_NO_AUDIO", None),
            ("TH06_AUDIO_MUTE_BGM", Some("1")),
            ("TH06_AUDIO_CAPTURE", Some(sfx_pcm)),
            ("TH06_AUDIO_CAPTURE_FRAMES", Some("176400")),
            ("TH06_AUDIO_EVENTS", Some(sfx_events)),
        ],
    )
    .expect("live SFX execution error");
    assert!(rc == 0 && sfx_png.exists(), "live SFX run failed");
    let (sfx_peak, sfx_nonzero) = pcm_capture_stats(Path::new(sfx_pcm));
    let sfx_event_log = read_audio_events(Path::new(sfx_events));
    println!("  SFX capture peak={sfx_peak:.4} nonzero_frames={sfx_nonzero}");
    assert!(
        sfx_peak > 0.0005 && sfx_nonzero > 10,
        "SFX capture is silent: peak={sfx_peak} nonzero={sfx_nonzero}"
    );
    assert!(
        sfx_event_log.contains("sfx "),
        "no SFX voice was triggered: {sfx_event_log}"
    );

    // --- Music room track selection and WAV playback ---
    let music_audio_pcm = "/tmp/th06_test_audio_music.pcm";
    let music_audio_events = "/tmp/th06_test_audio_music.events";
    let _ = fs::remove_file(music_audio_pcm);
    let _ = fs::remove_file(music_audio_events);
    let music_audio_sandbox = fresh_sandbox(&assets_dir, "audio_music");
    let music_track2_png = Path::new("/tmp/th06_test_music_track2.png");
    let music_play_keys = "45-48:shoot,85-88:down,105-108:down,125-128:down,145-148:down,165-168:shoot,290-293:down,340-343:shoot";
    let (rc, _) = run_case_with_env(
        &binary,
        "music_room_track_playback",
        &music_audio_sandbox,
        music_track2_png,
        420,
        520,
        Some(music_play_keys),
        None,
        &[
            ("TH06_FAST_FRAMES", None),
            ("TH06_NO_AUDIO", None),
            ("TH06_AUDIO_CAPTURE", Some(music_audio_pcm)),
            ("TH06_AUDIO_CAPTURE_FRAMES", Some("441000")),
            ("TH06_AUDIO_EVENTS", Some(music_audio_events)),
        ],
    )
    .expect("music_room_track_playback execution error");
    assert!(
        rc == 0 && music_track2_png.exists(),
        "music_room_track_playback failed"
    );
    let (_, _, music_track2_rgb) =
        decode_png_rgb(music_track2_png).expect("decode music track2 png");
    assert!(
        image_stats(&music_track2_rgb).non_black_pct > 10.0,
        "music room track2 screen looks blank"
    );
    let (music_peak, music_nonzero) = pcm_capture_stats(Path::new(music_audio_pcm));
    let music_event_log = read_audio_events(Path::new(music_audio_events));
    println!(
        "  music room capture peak={music_peak:.4} nonzero_frames={music_nonzero}"
    );
    assert!(
        music_peak > 0.005 && music_nonzero > 1000,
        "music room track capture is silent"
    );
    assert!(
        music_event_log.contains("th06_02.wav"),
        "track 2 WAV was not loaded: {music_event_log}"
    );
    assert!(
        music_event_log.matches("bgm_play").count() >= 2,
        "music room track 2 did not start playback: {music_event_log}"
    );

    // --- Stage 1 boss spellcard and clear into Stage 2 ---
    let boss_sandbox = fresh_sandbox(&assets_dir, "stage1_boss");
    let boss_script = stage1_boss_script();
    let boss_spell_png = Path::new("/tmp/th06_test_stage1_boss_spellcard.png");
    let (rc, _) = run_case_with_env(
        &binary,
        "stage1_boss_and_spellcard",
        &boss_sandbox,
        boss_spell_png,
        3000,
        3005,
        Some(&boss_script),
        None,
        fast,
    )
    .expect("stage1_boss_and_spellcard execution error");
    assert!(
        rc == 0 && boss_spell_png.exists(),
        "stage1_boss_and_spellcard failed"
    );
    let (_, _, boss_spell_rgb) =
        decode_png_rgb(boss_spell_png).expect("decode boss_spell_png");
    let boss_spell_diff = diff_pct(&stage_rgb, &boss_spell_rgb);
    println!("  stage1 boss spellcard diff vs stage1: {boss_spell_diff:.2}%");
    assert!(
        boss_spell_diff > 5.0,
        "stage1 boss spellcard frame did not change gameplay"
    );
    assert!(
        image_stats(&boss_spell_rgb).non_black_pct > 10.0,
        "stage1 boss spellcard frame looks blank"
    );
    let boss_clear_png = Path::new("/tmp/th06_test_stage1_boss_clear.png");
    let (rc, _) = run_case_with_env(
        &binary,
        "stage1_boss_and_spellcard_clear",
        &boss_sandbox,
        boss_clear_png,
        4050,
        4055,
        Some(&boss_script),
        None,
        fast,
    )
    .expect("stage1 boss clear execution error");
    assert!(
        rc == 0 && boss_clear_png.exists(),
        "stage1 boss clear execution failed"
    );
    let (_, _, boss_clear_rgb) =
        decode_png_rgb(boss_clear_png).expect("decode boss_clear_png");
    let boss_clear_diff_spell = diff_pct(&boss_spell_rgb, &boss_clear_rgb);
    let boss_clear_diff_stage1 = diff_pct(&stage_rgb, &boss_clear_rgb);
    println!(
        "  stage1 clear diff vs spellcard: {boss_clear_diff_spell:.2}%, vs stage1: {boss_clear_diff_stage1:.2}%"
    );
    assert!(
        boss_clear_diff_spell > 5.0,
        "stage1 boss clear frame did not advance past the spellcard"
    );
    assert!(
        boss_clear_diff_stage1 > 1.0,
        "stage1 clear frame does not look like the next stage"
    );
    assert!(
        image_stats(&boss_clear_rgb).non_black_pct > 10.0,
        "stage1 clear frame looks blank"
    );

    // --- Ending playback from real ED/TL assets ---
    let ending_sandbox = fresh_sandbox(&assets_dir, "ending");
    let ending_png = Path::new("/tmp/th06_test_ending.png");
    let (rc, _) = run_case_with_env(
        &binary,
        "ending_playback",
        &ending_sandbox,
        ending_png,
        600,
        605,
        None,
        None,
        &[
            ("TH06_VERIFY_START_ENDING", Some("1")),
        ],
    )
    .expect("ending_playback execution error");
    assert!(rc == 0 && ending_png.exists(), "ending_playback failed");
    let (_, _, ending_rgb) = decode_png_rgb(ending_png).expect("decode ending_png");
    let ending_diff = diff_pct(&title_rgb, &ending_rgb);
    println!("  ending diff vs title: {ending_diff:.2}%");
    assert!(ending_diff > 10.0, "ending screen did not render");
    assert!(
        image_stats(&ending_rgb).non_black_pct > 15.0,
        "ending screen looks blank"
    );

    println!("ALL GAMEPLAY CHECKS PASSED");
    ExitCode::SUCCESS
}
