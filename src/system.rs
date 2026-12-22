//! `system.cpp` and the rest of the supervisor, GameManager and window loop.
//!
//! The globals/input/file/log helpers from Cirno's `system.cpp` live in
//! [`global`]; the remaining submodules are the Gensokyo-derived Rust modules
//! still being migrated into the Cirno `/src` structure.

pub mod global;
pub mod controller;
pub mod game_manager;
pub mod main_loop;
pub mod shims;
pub mod supervisor;

pub use game_manager::*;
pub use main_loop::*;
pub use shims::*;
pub use supervisor::*;
