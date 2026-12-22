//! Translation of `SoundPlayer.{hpp,cpp}`, `MidiOutput.{hpp,cpp}` and
//! `TextHelper.{hpp,cpp}` from the th06 1.02h decompilation.
//!
//! The DirectSound/WinMM/GDI/D3D device calls are implemented by the
//! pure-Rust backends in [`shims`] and `crate::audio::output`; the WAV parsing,
//! sound-effect queue, MIDI playback and text pixel-buffer logic are ported
//! faithfully.

pub mod midi_output;
pub mod shims;
pub mod sound_player;
pub mod text_helper;

pub use midi_output::*;
pub use shims::*;
pub use sound_player::*;
pub use text_helper::*;
