//! Entry point for the Rust port.
//!
//! With the default `vulkan` feature this runs the original `WinMain` control
//! flow against a Wayland window and a Vulkan device. Build with
//! `--no-default-features` for the headless, shim-only test build.

fn main() {
    let result = th06::system::main_loop::win_main(
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        0,
    );
    std::process::exit(result);
}
