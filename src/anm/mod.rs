//! `AnmManager.hpp` / `AnmManager.cpp` — the animation manager.
//!
//! This module is intentionally self-contained: the ported manager uses the
//! shared [`crate::compat`], [`crate::core`], [`crate::game`],
//! [`crate::archive`] and [`crate::replay`] crates, while DirectX and other
//! game singletons live in [`shims`] until they are ported.

pub mod anm_manager;
pub mod shims;

pub use anm_manager::*;
pub use shims::*;
