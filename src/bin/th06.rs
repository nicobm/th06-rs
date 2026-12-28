//! Entry point and CLI for the pure-Rust `th06` port.
//!
//! With the default `vulkan` feature this runs the original `WinMain` control
//! flow against a Wayland window and a pure Vulkan device (the optional `gl`
//! feature builds a pure OpenGL/Zink fallback instead). Supports `install`,
//! `verify`, `--assets <DIR>`, and clear terminal guidance when assets are
//! missing.

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::panic)]

use std::path::{Path, PathBuf};

use th06::assets::{dir_has_required_dats, init_from_dir, resolve_assets_root};
use th06::installer::{
    install_from_source, print_cli_help, print_cli_version, print_missing_assets_help,
    verify_source,
};

fn exit_with_err(msg: &str, code: i32) -> ! {
    eprintln!("Error: {msg}");
    std::process::exit(code);
}

fn resolved_dump_path() -> Option<PathBuf> {
    let val = std::env::var_os("TH06_DUMP_FRAME")?;
    if val.is_empty() {
        return None;
    }
    let path = PathBuf::from(&val);
    Some(if path.is_relative() {
        std::env::current_dir()
            .map(|cwd| cwd.join(&path))
            .unwrap_or(path)
    } else {
        path
    })
}

/// Re-executes the binary with `FONTCONFIG_FILE` set for `sctk-adwaita`
/// Japanese title rendering. Edition 2024 makes `std::env::set_var` unsafe, so
/// the environment is passed to a child process instead.
#[cfg(feature = "platform")]
fn reexec_with_csd_fontconfig() {
    if std::env::var_os("FONTCONFIG_FILE").is_some()
        || std::env::var_os("TH06_CSD_FONTCONFIG_REEXEC").is_some()
    {
        return;
    }
    let Some(conf_path) =
        th06::platform::prepare_wayland_csd_font_config(th06::GAME_TITLE)
    else {
        return;
    };
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if let Ok(status) = std::process::Command::new(exe)
        .args(args)
        .env("FONTCONFIG_FILE", conf_path)
        .env("TH06_CSD_FONTCONFIG_REEXEC", "1")
        .status()
    {
        std::process::exit(status.code().unwrap_or(1));
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut explicit_assets: Option<PathBuf> = None;

    match args.first().map(String::as_str) {
        Some("-h" | "--help" | "help") => {
            print_cli_help();
            std::process::exit(0);
        }
        Some("-V" | "--version" | "version") => {
            print_cli_version();
            std::process::exit(0);
        }
        Some("install") => {
            let Some(source) = args.get(1) else {
                print_missing_assets_help();
                std::process::exit(2);
            };
            if let Err(err) = install_from_source(Path::new(source)) {
                exit_with_err(&err, 1);
            }
            std::process::exit(0);
        }
        Some("verify") => {
            let Some(source) = args.get(1) else {
                eprintln!("Usage: th06 verify <DIR_OR_ZIP>");
                std::process::exit(2);
            };
            if let Err(err) = verify_source(Path::new(source)) {
                exit_with_err(&err, 1);
            }
            std::process::exit(0);
        }
        Some("--assets") => {
            let Some(dir) = args.get(1) else {
                eprintln!("Usage: th06 --assets <DIR>");
                std::process::exit(2);
            };
            explicit_assets = Some(PathBuf::from(dir));
        }
        Some(other) if other.starts_with("--assets=") => {
            explicit_assets = Some(PathBuf::from(&other["--assets=".len()..]));
        }
        Some(other) => {
            eprintln!("Unknown argument: {other}\n");
            print_cli_help();
            std::process::exit(2);
        }
        None => {}
    }

    if let Some(ref dir) = explicit_assets
        && dir.is_file()
        && dir
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
    {
        eprintln!(
            "{} is a .zip archive. Install it into ~/.local first:\n  th06 install {:?}",
            dir.display(),
            dir
        );
        std::process::exit(2);
    }

    let Some(root) = resolve_assets_root(explicit_assets.as_deref()) else {
        print_missing_assets_help();
        std::process::exit(2);
    };

    if !dir_has_required_dats(&root) {
        eprintln!(
            "Could not find all 6 required .DAT archives in {}.\n",
            root.display()
        );
        print_missing_assets_help();
        std::process::exit(2);
    }

    // Resolve absolute paths before switching CWD into the asset/save folder so
    // `cfg.cfg`, `score.dat`, `log.txt`, and `replay/` stay isolated there.
    #[cfg(feature = "platform")]
    reexec_with_csd_fontconfig();
    #[cfg(feature = "platform")]
    th06::platform::set_frame_dump_path(resolved_dump_path());
    #[cfg(not(feature = "platform"))]
    let _ = resolved_dump_path();
    let abs_root = std::fs::canonicalize(&root).unwrap_or(root);
    th06::assets::set_assets_root_override(abs_root.clone());
    let _ = std::fs::create_dir_all(abs_root.join("replay"));
    let _ = std::env::set_current_dir(&abs_root);
    init_from_dir(&abs_root);

    let result = th06::system::main_loop::win_main(
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        0,
    );
    std::process::exit(result);
}
