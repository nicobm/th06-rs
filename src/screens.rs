//! Compatibility facade for the old `screens` module grouping.
//!
//! Cirno's `/src` layout has top-level `mainmenu.cpp`, `resultscreen.cpp`
//! and `ending.cpp`; their implementations now live in the corresponding
//! crate-root modules. Shared screen shims remain in [`shims`].

#![allow(ambiguous_glob_reexports)]

pub mod shims;

pub use crate::ending::*;
pub use crate::mainmenu::*;
pub use crate::resultscreen::*;
pub use shims::*;
