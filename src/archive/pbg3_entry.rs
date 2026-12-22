//! `pbg3/DatArchiveEntry.hpp`

#![allow(non_snake_case)]

use crate::compat::FILETIME;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct DatArchiveEntry {
    pub lastWriteTime: FILETIME,
    pub uncompressedSize: u32,
    pub dataOffset: u32,
    pub checksum: u32,
    /// C++ `char filename[256]`, NUL-terminated.
    pub filename: [u8; 256],
}

/// Gensokyo-era alias kept while call sites migrate to `DatArchiveEntry`.
pub type Pbg3Entry = DatArchiveEntry;

impl DatArchiveEntry {
    /// The filename up to its terminating NUL.
    #[must_use]
    pub fn filename_bytes(&self) -> &[u8] {
        crate::file::until_nul(&self.filename)
    }

    /// `strcpy(filename, name)`, capped so the field always stays
    /// NUL-terminated (the original `strcpy` is unbounded).
    pub fn set_filename(&mut self, name: &[u8]) {
        let name = crate::file::until_nul(name);
        let len = name.len().min(self.filename.len() - 1);
        self.filename[..len].copy_from_slice(&name[..len]);
        self.filename[len..].fill(0);
    }
}

impl Default for DatArchiveEntry {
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
        assert_eq!(size_of::<DatArchiveEntry>(), 0x114);
    }
}
