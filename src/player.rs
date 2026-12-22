//! Player and stage gameplay translation.
//!
//! `player.rs` mirrors `Player.hpp` / `Player.cpp` (movement, shooting,
//! bombs and collision handling); `stage.rs` mirrors `Stage.hpp` /
//! `Stage.cpp` (the STD stage-data interpreter). Managers that are not
//! ported yet live in [`shims`], with every placeholder marked `TODO(port)`.

#[allow(clippy::module_inception)]
pub mod player;
pub mod shims;

pub use player::*;
pub use shims::*;
pub use crate::stage as stage;
pub use crate::stage::*;
