//! `system.cpp` and the rest of the supervisor, GameManager and window loop.
//!
//! The globals/input/file/log helpers from Cirno's `system.cpp` live in
//! [`global`]; the remaining submodules keep the supervisor, controller,
//! window loop and shim layers in the Cirno `/src` structure.

pub mod global;
pub mod controller;
pub mod main_loop;
pub mod shims;
pub mod supervisor;

pub use main_loop::*;
pub use shims::*;
pub use supervisor::*;
pub use crate::gamemanager as game_manager;
pub use crate::gamemanager::*;
