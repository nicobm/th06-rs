//! `pbg3/Pbg3Entry.hpp`

#![allow(non_snake_case)]

use crate::compat::FILETIME;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Pbg3Entry {
    pub lastWriteTime: FILETIME,
    pub uncompressedSize: u32,
    pub dataOffset: u32,
    pub checksum: u32,
    /// C++ `char filename[256]`, NUL-terminated.
    pub filename: [u8; 256],
}

impl Pbg3Entry {
    /// The filename up to its terminating NUL.
    #[must_use]
    pub fn filename_bytes(&self) -> &[u8] {
        crate::archive::file_abstraction::until_nul(&self.filename)
    }

    /// `strcpy(filename, name)`, capped so the field always stays
    /// NUL-terminated (the original `strcpy` is unbounded).
    pub fn set_filename(&mut self, name: &[u8]) {
        let name = crate::archive::file_abstraction::until_nul(name);
        let len = name.len().min(self.filename.len() - 1);
        self.filename[..len].copy_from_slice(&name[..len]);
        self.filename[len..].fill(0);
    }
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
