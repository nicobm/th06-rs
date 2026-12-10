//! Translation of `SoundPlayer.{hpp,cpp}`, `MidiOutput.{hpp,cpp}` and
//! `TextHelper.{hpp,cpp}` from the th06 1.02h decompilation.
//!
//! The DirectSound/WinMM/GDI/D3D device calls are inert stand-ins in
//! [`shims`]; the game logic (sound-effect queue, MIDI event parser and text
//! pixel-buffer manipulation) is ported faithfully.
//!
//! TODO(port): add `pub mod sound;` to `src/lib.rs` once all concurrent ports
//! have settled (the crate owner does this).

pub mod midi_output;
pub mod shims;
pub mod sound_player;
pub mod text_helper;

pub use midi_output::*;
pub use shims::*;
pub use sound_player::*;
pub use text_helper::*;
