//! `spriteengine.cpp` / `sprite.h` animation manager.
//!
//! This module is intentionally self-contained: the ported manager uses the
//! shared [`crate::compat`], [`crate::core`], [`crate::game`],
//! [`crate::archive`] and [`crate::replay`] crates, while DirectX and other
//! game singletons live in [`shims`] until they are ported.

pub mod anm_idx;
pub mod anm_manager;
pub mod anm_vm;
pub mod shims;

pub use anm_idx::*;
pub use anm_manager::*;
pub use anm_vm::*;
pub use shims::*;
