//! Compatibility facade for the old `ui` module grouping.
//!
//! Cirno's `/src` layout puts `Gui` in `gui.cpp` and `AsciiManager` in
//! `ascii.cpp`; those implementations now live in [`crate::gui`] and
//! [`crate::ascii`]. The winsys/DirectInput helper shims stay here.

pub mod shims;

pub use crate::ascii as ascii_manager;
pub use crate::gui;
pub use ascii_manager::*;
pub use gui::*;
pub use shims::*;
