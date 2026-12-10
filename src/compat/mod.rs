//! Thin stand-ins for the Win32 and DirectX 8 types used by the original.
//! Keeping them in one place lets the game modules read like the C++ source.

pub mod d3dx;
pub mod win32;

pub use d3dx::*;
pub use win32::*;
