//! Core types shared by every game module.
//!
//! Declaration order follows the base-file order in Cirno-Labs/th06:
//! `BuildVersion`, `common`/`compat`, `timer`, `rng`, `utils`, `chain`,
//! then the system helpers.

pub mod build_version;
pub mod timer;
pub mod rng;
pub mod zun_math;
pub mod zun_color;
pub mod result;
pub mod chain;
pub mod chain_priorities;
pub mod memory;
pub mod global;
pub mod midi;
pub mod debug_print;

pub use build_version::*;
pub use timer::*;
pub use rng::*;
pub use zun_math::*;
pub use zun_color::*;
pub use result::*;
pub use chain::*;
pub use chain_priorities::*;
pub use memory::*;
pub use global::*;
pub use midi::*;
pub use debug_print::*;
