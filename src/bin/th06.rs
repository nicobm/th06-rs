//! Entry point and CLI for the pure-Rust `th06` port.
//!
//! With the default `vulkan` feature this runs the original `WinMain` control
//! flow against a Wayland window and a Vulkan/GL device. Supports `install`,
//! `verify`, `--assets <DIR>`, and clear terminal guidance when assets are
//! missing.

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::panic)]

use std::path::{Path, PathBuf};

use th06::assets::{dir_has_required_dats, init_from_dir, resolve_assets_root};
use th06::installer::{
    install_from_source, print_cli_help, print_missing_assets_help, verify_source,
};

fn exit_with_err(msg: &str, code: i32) -> ! {
    eprintln!("Error: {msg}");
    std::process::exit(code);
}

fn absolutize_env_path(key: &str) {
    let Some(val) = std::env::var_os(key) else {
        return;
    };
    if val.is_empty() {
        return;
    }
    let path = PathBuf::from(&val);
    if path.is_relative() {
        if let Ok(cwd) = std::env::current_dir() {
            std::env::set_var(key, cwd.join(path));
        }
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

    if let Some(ref dir) = explicit_assets {
        if dir.is_file()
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

    // Resolve absolute path before switching CWD into the asset/save folder so
    // `cfg.cfg`, `score.dat`, `log.txt`, and `replay/` stay isolated there.
    absolutize_env_path("TH06_DUMP_FRAME");
    let abs_root = std::fs::canonicalize(&root).unwrap_or(root);
    std::env::set_var("TH06_ASSETS_DIR", &abs_root);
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
