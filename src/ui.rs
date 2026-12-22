//! UI translation of `Gui.{hpp,cpp}` and `AsciiManager.{hpp,cpp}`.
//!
//! [`shims`] holds the not-yet-ported game objects and the no-op DirectX
//! device; [`gui`] and [`ascii_manager`] keep the original C++ layout and
//! control flow. TODO(port): wire the shims to the real modules and add this
//! module to `src/lib.rs` when integration is complete.

pub mod ascii_manager;
pub mod gui;
pub mod shims;

pub use ascii_manager::*;
pub use gui::*;
pub use shims::*;
