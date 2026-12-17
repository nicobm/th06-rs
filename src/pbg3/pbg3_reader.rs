//! `pbg3/Pbg3Reader.{hpp,cpp}`

#![allow(non_snake_case)]

use crate::compat::{BOOL, DWORD, FALSE, FILETIME, FILE_BEGIN, TRUE};
use crate::pbg3::file_abstraction::FileAbstraction;
use crate::pbg3::ipbg3_reader::IPbg3ReaderOps;
use crate::pbg3::{IPbg3Reader, PBG_EOF};

pub struct Pbg3Reader {
    /// C++ base class `IPbg3Reader`.
    pub reader: IPbg3Reader,
    /// C++ base class `FileAbstraction`.
    pub fileAbstraction: FileAbstraction,
}

impl Default for Pbg3Reader {
    fn default() -> Self {
        Self::new()
    }
}

impl Pbg3Reader {
    #[must_use]
    pub fn new() -> Self {
        Self {
            reader: IPbg3Reader::new(),
            fileAbstraction: FileAbstraction::new(),
        }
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

impl IPbg3ReaderOps for Pbg3Reader {
    fn reader_base(&self) -> &IPbg3Reader {
        &self.reader
    }
    fn reader_base_mut(&mut self) -> &mut IPbg3Reader {
        &mut self.reader
    }
    fn ReadBit(&mut self) -> BOOL {
        Pbg3Reader::ReadBit(self)
    }
    fn ReadBits(&mut self, numBits: u32) -> u32 {
        Pbg3Reader::ReadBits(self, numBits)
    }
    fn ReadByte(&mut self) -> i32 {
        Pbg3Reader::ReadByte(self)
    }
    fn SeekToOffset(&mut self, fileOffset: DWORD) -> BOOL {
        Pbg3Reader::SeekToOffset(self, fileOffset)
    }
    fn SeekToNextByte(&mut self) -> BOOL {
        Pbg3Reader::SeekToNextByte(self)
    }
    fn Read(&mut self, data: &mut [u8]) -> BOOL {
        Pbg3Reader::Read(self, data)
    }
    fn GetLastWriteTime(&mut self, lastWriteTime: &mut FILETIME) -> BOOL {
        // The C++ method is non-const but does not mutate anything.
        Pbg3Reader::GetLastWriteTime(self, lastWriteTime)
    }
}

impl Drop for Pbg3Reader {
    fn drop(&mut self) {
        self.Close();
    }
}
