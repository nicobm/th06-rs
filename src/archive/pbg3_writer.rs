//! `pbg3/Pbg3Writer.{hpp,cpp}`

#![allow(non_snake_case)]

use crate::compat::{BOOL, DWORD, FALSE, FILE_BEGIN, TRUE};
use crate::archive::file_abstraction::FileAbstraction;
use crate::archive::ipbg3_writer::IPbg3WriterOps;
use crate::archive::{IPbg3Writer, PBG_EOF};

pub struct Pbg3Writer {
    /// C++ base class `IPbg3Writer`.
    pub writer: IPbg3Writer,
    /// C++ base class `FileAbstraction`.
    pub fileAbstraction: FileAbstraction,
}

impl Default for Pbg3Writer {
    fn default() -> Self {
        Self::new()
    }
}

impl Pbg3Writer {
    #[must_use]
    pub fn new() -> Self {
        Self {
            writer: IPbg3Writer::new(),
            fileAbstraction: FileAbstraction::new(),
        }
    }

    pub fn OpenArchive(&mut self, path: &str) -> BOOL {
        self.Close();
        self.Reset();
        if self.fileAbstraction.Open(path, "w") != FALSE {
            TRUE
        } else {
            FALSE
        }
    }

    pub fn Close(&mut self) {
        if self.fileAbstraction.is_open() {
            self.SeekToNextByte();
            self.fileAbstraction.Close();
        }
        self.Reset();
    }

    pub fn WriteBit(&mut self, bit: BOOL) -> BOOL {
        if !self.fileAbstraction.is_open() {
            return FALSE;
        }
        if bit != FALSE {
            self.writer.curByte |= self.writer.bitMask as u32;
        }
        self.writer.bitMask >>= 1;
        if self.writer.bitMask == 0 {
            if self.fileAbstraction.WriteByte(self.writer.curByte as i32)
                != self.writer.curByte as i32
            {
                return FALSE;
            }
            self.writer.offset = self.writer.offset.wrapping_add(1);
            self.writer.fileSize = std::cmp::max(self.writer.fileSize, self.GetPosition());
            self.writer.checksum = self.writer.checksum.wrapping_add(self.writer.curByte);
            self.writer.curByte = 0;
            self.writer.bitMask = 0x80;
        }
        TRUE
    }

    pub fn WriteBits(&mut self, value: u32, numBits: u32) -> BOOL {
        if numBits == 0 || numBits > 32 {
            return FALSE;
        }
        let mut mask = 1u32 << (numBits - 1);
        if !self.fileAbstraction.is_open() {
            return FALSE;
        }
        while mask != 0 {
            if value & mask != 0 {
                self.writer.curByte |= self.writer.bitMask as u32;
            }
            self.writer.bitMask >>= 1;
            if self.writer.bitMask == 0 {
                if self.fileAbstraction.WriteByte(self.writer.curByte as i32)
                    != self.writer.curByte as i32
                {
                    return FALSE;
                }
                self.writer.offset = self.writer.offset.wrapping_add(1);
                self.writer.fileSize = std::cmp::max(self.writer.fileSize, self.GetPosition());
                self.writer.checksum = self.writer.checksum.wrapping_add(self.writer.curByte);
                self.writer.curByte = 0;
                self.writer.bitMask = 0x80;
            }
            mask >>= 1;
        }
        TRUE
    }

    pub fn WriteByte(&mut self, value: i32) -> i32 {
        if self.fileAbstraction.WriteByte(value) == PBG_EOF {
            return PBG_EOF;
        }
        self.writer.offset = self.writer.offset.wrapping_add(1);
        self.writer.fileSize = std::cmp::max(self.writer.fileSize, self.GetPosition());
        value
    }

    pub fn SeekToOffset(&mut self, fileOffset: DWORD) -> BOOL {
        if fileOffset >= self.writer.fileSize {
            return FALSE;
        }
        if self.SeekToNextByte() == FALSE {
            return FALSE;
        }
        if self.fileAbstraction.Seek(fileOffset, FILE_BEGIN) == FALSE {
            return FALSE;
        }
        self.writer.checksum = 0;
        self.writer.offset = fileOffset;
        self.writer.fileSize = std::cmp::max(self.writer.fileSize, self.GetPosition());
        TRUE
    }

    pub fn SeekToNextByte(&mut self) -> BOOL {
        if !self.fileAbstraction.is_open() {
            return FALSE;
        }
        while self.writer.bitMask != 0x80 {
            self.WriteBit(FALSE);
        }
        TRUE
    }

    pub fn Write(&mut self, data: &[u8]) -> BOOL {
        let mut written: DWORD = 0;
        if self.SeekToNextByte() == FALSE {
            return FALSE;
        }
        self.fileAbstraction.Write(data, &mut written)
    }
}

impl IPbg3WriterOps for Pbg3Writer {
    fn writer_base(&self) -> &IPbg3Writer {
        &self.writer
    }
    fn writer_base_mut(&mut self) -> &mut IPbg3Writer {
        &mut self.writer
    }
    fn WriteBit(&mut self, bit: BOOL) -> BOOL {
        Pbg3Writer::WriteBit(self, bit)
    }
    fn WriteBits(&mut self, value: u32, numBits: u32) -> BOOL {
        Pbg3Writer::WriteBits(self, value, numBits)
    }
    fn WriteByte(&mut self, value: i32) -> i32 {
        Pbg3Writer::WriteByte(self, value)
    }
    fn SeekToOffset(&mut self, fileOffset: DWORD) -> BOOL {
        Pbg3Writer::SeekToOffset(self, fileOffset)
    }
    fn SeekToNextByte(&mut self) -> BOOL {
        Pbg3Writer::SeekToNextByte(self)
    }
    fn Write(&mut self, data: &[u8]) -> BOOL {
        Pbg3Writer::Write(self, data)
    }
}

impl Drop for Pbg3Writer {
    fn drop(&mut self) {
        self.Close();
    }
}
