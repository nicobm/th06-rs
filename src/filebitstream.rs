//! `pbg3/FileBitStream.{hpp,cpp}`

#![allow(non_snake_case)]

use crate::compat::{BOOL, DWORD, FALSE, FILETIME, FILE_BEGIN, TRUE};
use crate::file::FileAbstraction;
use crate::bitstream::{IPbg3Reader, IPbg3ReaderOps};
use crate::archive::PBG_EOF;

pub struct FileBitStream {
    /// C++ base class `IPbg3Reader`.
    pub reader: IPbg3Reader,
    /// C++ base class `FileAbstraction`.
    pub fileAbstraction: FileAbstraction,
}

/// Gensokyo-era alias kept while call sites migrate to `FileBitStream`.
pub type Pbg3Reader = FileBitStream;

impl Default for FileBitStream {
    fn default() -> Self {
        Self::new()
    }
}

impl FileBitStream {
    #[must_use]
    pub fn new() -> Self {
        Self {
            reader: IPbg3Reader::new(),
            fileAbstraction: FileAbstraction::new(),
        }
    }

    pub fn Open(&mut self, path: &str) -> BOOL {
        self.OpenArchive(path)
    }

    pub fn OpenArchive(&mut self, path: &str) -> BOOL {
        self.Close();
        self.Reset();
        if self.fileAbstraction.Open(path, "r") == FALSE {
            return FALSE;
        }
        self.reader.fileSize = self.fileAbstraction.GetSize();
        TRUE
    }

    pub fn Close(&mut self) {
        self.fileAbstraction.Close();
        self.Reset();
    }

    pub fn ReadBit(&mut self) -> BOOL {
        if !self.fileAbstraction.is_open() {
            return FALSE;
        }
        if self.reader.bitMask == 0x80 {
            let byte = self.fileAbstraction.ReadByte();
            self.reader.curByte = byte as u32;
            if self.reader.curByte == PBG_EOF as u32 {
                return FALSE;
            }
            self.reader.offset = self.reader.offset.wrapping_add(1);
            self.reader.checksum = self.reader.checksum.wrapping_add(self.reader.curByte);
        }
        let res = self.reader.curByte & self.reader.bitMask as u32;
        self.reader.bitMask >>= 1;
        if self.reader.bitMask == 0 {
            self.reader.bitMask = 0x80;
        }
        if res != 0 {
            TRUE
        } else {
            FALSE
        }
    }

    pub fn ReadBits(&mut self, numBits: u32) -> u32 {
        if numBits == 0 || numBits > 32 {
            return 0;
        }
        let mut remainingBits = 1u32 << (numBits - 1);
        let mut result = 0u32;
        if !self.fileAbstraction.is_open() {
            return 0;
        }
        while remainingBits != 0 {
            if self.reader.bitMask == 0x80 {
                let byte = self.fileAbstraction.ReadByte();
                self.reader.curByte = byte as u32;
                if self.reader.curByte == PBG_EOF as u32 {
                    return 0;
                }
                self.reader.offset = self.reader.offset.wrapping_add(1);
                self.reader.checksum = self.reader.checksum.wrapping_add(self.reader.curByte);
            }
            let bitIdx = self.reader.bitMask as u32;
            if bitIdx & self.reader.curByte != 0 {
                result |= remainingBits;
            }
            remainingBits >>= 1;
            self.reader.bitMask >>= 1;
            if self.reader.bitMask == 0 {
                self.reader.bitMask = 0x80;
            }
        }
        result
    }

    pub fn ReadByte(&mut self) -> i32 {
        if self.reader.offset < self.reader.fileSize {
            self.reader.offset = self.reader.offset.wrapping_add(1);
        }
        self.fileAbstraction.ReadByte()
    }

    pub fn SeekToOffset(&mut self, fileOffset: DWORD) -> BOOL {
        if fileOffset >= self.reader.fileSize {
            return FALSE;
        }
        if self.SeekToNextByte() == FALSE {
            return FALSE;
        }
        if self.fileAbstraction.Seek(fileOffset, FILE_BEGIN) == FALSE {
            return FALSE;
        }
        self.reader.offset = fileOffset;
        self.reader.checksum = 0;
        TRUE
    }

    pub fn SeekToNextByte(&mut self) -> BOOL {
        if !self.fileAbstraction.is_open() {
            return FALSE;
        }
        while self.reader.bitMask != 0x80 {
            self.ReadBit();
        }
        TRUE
    }

    pub fn Read(&mut self, data: &mut [u8]) -> BOOL {
        let mut numBytesRead: DWORD = 0;
        self.SeekToNextByte();
        self.fileAbstraction.Read(data, &mut numBytesRead)
    }

    pub fn GetLastWriteTime(&self, lastWriteTime: &mut FILETIME) -> BOOL {
        if !self.fileAbstraction.is_open() {
            return FALSE;
        }
        self.fileAbstraction.GetLastWriteTime(lastWriteTime)
    }
}

impl IPbg3ReaderOps for FileBitStream {
    fn reader_base(&self) -> &IPbg3Reader {
        &self.reader
    }
    fn reader_base_mut(&mut self) -> &mut IPbg3Reader {
        &mut self.reader
    }
    fn ReadBit(&mut self) -> BOOL {
        FileBitStream::ReadBit(self)
    }
    fn ReadBits(&mut self, numBits: u32) -> u32 {
        FileBitStream::ReadBits(self, numBits)
    }
    fn ReadByte(&mut self) -> i32 {
        FileBitStream::ReadByte(self)
    }
    fn SeekToOffset(&mut self, fileOffset: DWORD) -> BOOL {
        FileBitStream::SeekToOffset(self, fileOffset)
    }
    fn SeekToNextByte(&mut self) -> BOOL {
        FileBitStream::SeekToNextByte(self)
    }
    fn Read(&mut self, data: &mut [u8]) -> BOOL {
        FileBitStream::Read(self, data)
    }
    fn GetLastWriteTime(&mut self, lastWriteTime: &mut FILETIME) -> BOOL {
        // The C++ method is non-const but does not mutate anything.
        FileBitStream::GetLastWriteTime(self, lastWriteTime)
    }
}

impl Drop for FileBitStream {
    fn drop(&mut self) {
        self.Close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bitstream::IPbg3ReaderOps;
    use std::fs;

    fn temp_path(tag: &str) -> String {
        std::env::temp_dir()
            .join(format!("th06_pbg3_reader_{}_{tag}.bin", std::process::id()))
            .to_string_lossy()
            .into_owned()
    }

    #[test]
    fn open_read_bits_byte_seek_and_filetime() {
        let path = temp_path("bits");
        assert!(fs::write(&path, [0xa5u8, 0x3c, 0x7f, 0x5a]).is_ok());
        let mut reader = FileBitStream::new();
        assert_eq!(reader.OpenArchive(&path), TRUE);
        assert_eq!(reader.reader.fileSize, 4);
        assert_eq!(reader.GetSize(), 4);

        // 0xa5 = 1010_0101: first bit 1, remaining 7 bits 0x25.
        assert_eq!(reader.ReadBit(), TRUE);
        assert_eq!(reader.ReadBits(7), 0x25);
        assert_eq!(reader.reader.offset, 1);
        assert_eq!(reader.reader.checksum, 0xa5);

        assert_eq!(reader.ReadBits(8), 0x3c);
        assert_eq!(reader.reader.offset, 2);
        assert_eq!(reader.reader.checksum, 0xa5 + 0x3c);

        // Consume one bit of 0x7f, then align to the next byte and read it.
        assert_eq!(reader.ReadBit(), FALSE);
        assert_eq!(reader.SeekToNextByte(), TRUE);
        let mut one = [0u8; 1];
        assert_eq!(reader.Read(&mut one), TRUE);
        assert_eq!(one[0], 0x5a);

        let mut last_write = FILETIME::default();
        assert_eq!(reader.GetLastWriteTime(&mut last_write), TRUE);

        assert_eq!(reader.SeekToOffset(1), TRUE);
        assert_eq!(reader.reader.offset, 1);
        assert_eq!(reader.reader.checksum, 0);
        assert_eq!(reader.reader.bitMask, 0x80);
        assert_eq!(reader.ReadByte(), 0x3c);
        assert_eq!(reader.reader.offset, 2);
        assert_eq!(reader.SeekToOffset(4), FALSE);

        reader.Close();
        let mut closed_time = FILETIME::default();
        assert_eq!(reader.GetLastWriteTime(&mut closed_time), FALSE);
        assert_eq!(reader.ReadBit(), FALSE);
        assert_eq!(reader.ReadBits(8), 0);
        assert_eq!(reader.SeekToNextByte(), FALSE);
        assert_eq!(reader.SeekToOffset(0), FALSE);

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn missing_archive_and_trait_helpers() {
        let missing = temp_path("missing");
        let _ = fs::remove_file(&missing);
        let mut reader = FileBitStream::new();
        assert_eq!(reader.OpenArchive(&missing), FALSE);

        let path = temp_path("int");
        assert!(fs::write(&path, [0x78u8, 0x56, 0x34, 0x12]).is_ok());
        assert_eq!(reader.OpenArchive(&path), TRUE);
        assert_eq!(reader.ReadInt(), 0x1234_5678);
        assert_eq!(reader.ReadBits(0), 0);
        assert_eq!(reader.ReadBits(33), 0);
        assert_eq!(reader.SeekToOffset(0), TRUE);
        assert_eq!(reader.ReadBits(32), 0x7856_3412);
        reader.Close();
        let _ = fs::remove_file(&path);
    }
}
