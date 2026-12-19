//! The central game loop, global supervisors and window/D3D setup.
//!
//! Translated from `Supervisor.{hpp,cpp}`, `GameManager.{hpp,cpp}` and
//! `main.cpp`. [`shims`] holds the documented no-op stand-ins for Win32,
//! DirectX, DirectInput and the game objects that are not yet ported.
//!
//! TODO(port): add `pub mod system;` to `src/lib.rs` when the surrounding
//! modules are ready; this file deliberately does not touch `lib.rs`.

pub mod controller;
pub mod game_manager;
pub mod main_loop;
pub mod shims;
pub mod supervisor;

pub use game_manager::*;
pub use main_loop::*;
pub use shims::*;
pub use supervisor::*;
