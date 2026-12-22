//! Support modules shared by the crate. The base files (`timer`, `rng`,
//! `utils`, `chain`) live at the crate root in Cirno source order and are
//! re-exported here for convenience.

pub mod build_version;
pub mod chain_priorities;
pub mod debug_print;
pub mod memory;
pub mod midi;
pub mod result;
pub mod zun_color;

pub use build_version::*;
pub use chain_priorities::*;
pub use debug_print::*;
pub use memory::*;
pub use midi::*;
pub use result::*;
pub use zun_color::*;

pub use crate::chain::*;
pub use crate::rng::*;
pub use crate::system::global::*;
pub use crate::timer::*;
pub use crate::utils::*;
