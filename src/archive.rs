//! Archive reader/writer and LZSS compression in the Cirno-Labs/th06
//! `archive.cpp` / `bitstream.cpp` / `file.cpp` source order.
//!
//! This is a faithful translation of the archive subsystem. C++ uses implicit
//! vtable pointers and multiple inheritance, which Rust does not have: the
//! vtable slots are omitted, but every field keeps its order and every virtual
//! call is expressed with a trait method of the same name.
//!
//! Win32 file APIs are backed by `std::fs`/`std::io`, and every buffer the
//! C++ passes around as `(void *, DWORD)` is a Rust slice or `Vec<u8>`, so
//! the module is free of `unsafe`.

#![allow(non_snake_case)]

pub mod ipbg3_writer;
pub mod lz_encode;
pub mod lzss_tree;
pub mod memory_pbg3_reader;
pub mod pbg3_archive;
pub mod pbg3_entry;
pub mod pbg3_writer;

pub const PBG_EOF: i32 = -1;

pub use crate::bitstream as ipbg3_reader;
pub use crate::bitstream::*;
pub use crate::file as file_abstraction;
pub use crate::file::*;
pub use crate::filebitstream as pbg3_reader;
pub use crate::filebitstream::*;
pub use ipbg3_writer::*;
pub use lz_encode::*;
pub use lzss_tree::*;
pub use memory_pbg3_reader::*;
pub use pbg3_archive::*;
pub use pbg3_entry::*;
pub use pbg3_writer::*;
