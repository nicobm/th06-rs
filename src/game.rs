//! Game data structures translated from the C++ decompilation.
//!
//! C++ inheritance (`AnmVm : AnmVmBase`) is represented by `#[repr(C)]`
//! composition: the base struct is embedded as the first field and exposed
//! through `Deref`, so field order and binary layout stay the same.
//!
//! [`shims`] holds inert placeholders for types that have not been ported yet
//! (renderer, managers and globals); the game logic in the other modules is
//! translated from the C++ source.

pub mod replay_data;
pub mod shims;

pub use replay_data::*;
pub use shims::*;
pub use crate::spriteengine::anm_idx::*;
pub use crate::spriteengine::anm_vm::*;
pub use crate::effect as effect_data;
pub use crate::effect::*;
pub use crate::effect_manager as effect;
pub use crate::effect_manager::*;
pub use crate::item as item_manager;
pub use crate::item::*;
pub use crate::musicscreen as music_room;
pub use crate::musicscreen::*;
pub use crate::screeneffect as screen_effect;
pub use crate::screeneffect::*;
