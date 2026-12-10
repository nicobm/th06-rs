//! `pbg3/Pbg3Entry.hpp`

#![allow(non_snake_case)]

use crate::compat::FILETIME;
use std::ffi::c_char;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Pbg3Entry {
    pub lastWriteTime: FILETIME,
    pub uncompressedSize: u32,
    pub dataOffset: u32,
    pub checksum: u32,
    pub filename: [c_char; 256],
}

impl Default for Pbg3Entry {
    fn default() -> Self {
        Self {
            lastWriteTime: FILETIME::default(),
            uncompressedSize: 0,
            dataOffset: 0,
            checksum: 0,
            filename: [0; 256],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::size_of;

    #[test]
    fn entry_layout_matches_cpp() {
        assert_eq!(size_of::<Pbg3Entry>(), 0x114);
    }
}
