//! Screen modules translated from the th06 decompilation.
//!
//! The three screens (`MainMenu`, `ResultScreen`, `Ending`) keep the original
//! structs, enums, function names and control flow. DirectX, audio and asset
//! loading are routed through the no-op stand-ins in [`shims`]; every stub is
//! marked `TODO(port)`.

pub mod ending;
pub mod main_menu;
pub mod result_screen;
pub mod shims;

pub use ending::*;
pub use main_menu::*;
pub use result_screen::*;
