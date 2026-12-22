//! `pbg3/MemoryPbg3Reader.{hpp,cpp}`

#![allow(non_snake_case)]

use crate::compat::{BOOL, DWORD, FALSE, FILETIME, TRUE};
use crate::archive::file_abstraction::now_as_file_time;
use crate::archive::{ipbg3_reader::IPbg3ReaderOps, IPbg3Reader, PBG_EOF};

pub struct MemoryPbg3Reader {
    /// C++ base class `IPbg3Reader`.
    pub reader: IPbg3Reader,
    pub lastWriteTime: FILETIME,
    /// C++ `u8 *data` (a borrowed buffer). The port keeps an owned copy so
    /// the reader cannot outlive the attached bytes; `None` is `NULL`.
    pub data: Option<Vec<u8>>,
}

impl Default for MemoryPbg3Reader {
    fn default() -> Self {
        Self::new()
    }
}

impl MemoryPbg3Reader {
    #[must_use]
    pub fn new() -> Self {
        Self {
            reader: IPbg3Reader::new(),
            lastWriteTime: FILETIME::default(),
            data: None,
        }
    }

    pub fn GetLastWriteTime(&self, time: &mut FILETIME) -> BOOL {
        *time = self.lastWriteTime;
        TRUE
    }

    /// `Attach(void *buffer, DWORD length, FILETIME *time)`; a `None` time
    /// means "now", like the C++ NULL argument.
    pub fn Attach(&mut self, buffer: &[u8], time: Option<FILETIME>) -> BOOL {
        self.Detach();
        if buffer.is_empty() {
            return FALSE;
        }
        self.reader.fileSize = buffer.len() as DWORD;
        self.data = Some(buffer.to_vec());
        self.lastWriteTime = time.unwrap_or_else(now_as_file_time);
        TRUE
    }

    pub fn Detach(&mut self) {
        self.SeekToNextByte();
        self.data = None;
        self.reader.fileSize = 0;
        self.Reset();
    }

    pub fn ReadBit(&mut self) -> BOOL {
        if self.data.is_none() {
            return FALSE;
        }
        if self.reader.bitMask == 0x80 {
            let byte = self.ReadByte();
            self.reader.curByte = byte as u32;
            // `curByte` is u32 in C++, so -1 (PBG_EOF) becomes 0xFFFFFFFF.
            if self.reader.curByte == PBG_EOF as u32 {
                return FALSE;
            }
            self.reader.checksum = self.reader.checksum.wrapping_add(self.reader.curByte);
        }
        let result = self.reader.curByte & self.reader.bitMask as u32;
        self.reader.bitMask >>= 1;
        if self.reader.bitMask == 0 {
            self.reader.bitMask = 0x80;
        }
        if result != 0 {
            TRUE
        } else {
            FALSE
        }
    }

    pub fn ReadBits(&mut self, numBits: u32) -> u32 {
        if numBits == 0 || numBits > 32 {
            return 0;
        }
        let mut mask = 1u32 << (numBits - 1);
        let mut result = 0u32;
        if self.data.is_none() {
            return 0;
        }
        while mask != 0 {
            if self.reader.bitMask == 0x80 {
                let byte = self.ReadByte();
                self.reader.curByte = byte as u32;
                if self.reader.curByte == PBG_EOF as u32 {
                    return 0;
                }
                self.reader.checksum = self.reader.checksum.wrapping_add(self.reader.curByte);
            }
            if self.reader.curByte & self.reader.bitMask as u32 != 0 {
                result |= mask;
            }
            mask >>= 1;
            self.reader.bitMask >>= 1;
            if self.reader.bitMask == 0 {
                self.reader.bitMask = 0x80;
            }
        }
        result
    }

    pub fn ReadByte(&mut self) -> i32 {
        if self.data.is_none() {
            return PBG_EOF;
        }
        if self.reader.offset >= self.reader.fileSize {
            return PBG_EOF;
        }
        let offset = self.reader.offset as usize;
        self.reader.offset += 1;
        self.data
            .as_ref()
            .and_then(|data| data.get(offset))
            .map_or(PBG_EOF, |&byte| i32::from(byte))
    }

    pub fn SeekToOffset(&mut self, fileOffset: DWORD) -> BOOL {
        if fileOffset >= self.reader.fileSize {
            return FALSE;
        }
        if self.SeekToNextByte() == FALSE {
            return FALSE;
        }
        self.reader.offset = fileOffset;
        self.ResetChecksum();
        TRUE
    }

    pub fn SeekToNextByte(&mut self) -> BOOL {
        if self.data.is_none() {
            return FALSE;
        }
        while self.reader.bitMask != 0x80 {
            self.ReadBit();
        }
        TRUE
    }

    pub fn Read(&mut self, out: &mut [u8]) -> BOOL {
        let length = out.len() as DWORD;
        if self.SeekToNextByte() == FALSE {
            return FALSE;
        }
        if self.reader.offset >= self.reader.fileSize {
            return FALSE;
        }
        let Some(data) = self.data.as_ref() else {
            return FALSE;
        };
        let mut copied = self.reader.fileSize - self.reader.offset;
        if copied >= length {
            copied = length;
        }
        let start = self.reader.offset as usize;
        let end = start + copied as usize;
        out[..copied as usize].copy_from_slice(&data[start..end]);
        self.reader.offset = self.reader.offset.wrapping_add(copied);
        if length == copied {
            TRUE
        } else {
            FALSE
        }
    }
}

impl IPbg3ReaderOps for MemoryPbg3Reader {
    fn reader_base(&self) -> &IPbg3Reader {
        &self.reader
    }
    fn reader_base_mut(&mut self) -> &mut IPbg3Reader {
        &mut self.reader
    }
    fn ReadBit(&mut self) -> BOOL {
        MemoryPbg3Reader::ReadBit(self)
    }
    fn ReadBits(&mut self, numBits: u32) -> u32 {
        MemoryPbg3Reader::ReadBits(self, numBits)
    }
    fn ReadByte(&mut self) -> i32 {
        MemoryPbg3Reader::ReadByte(self)
    }
    fn SeekToOffset(&mut self, fileOffset: DWORD) -> BOOL {
        MemoryPbg3Reader::SeekToOffset(self, fileOffset)
    }
    fn SeekToNextByte(&mut self) -> BOOL {
        MemoryPbg3Reader::SeekToNextByte(self)
    }
    fn Read(&mut self, out: &mut [u8]) -> BOOL {
        MemoryPbg3Reader::Read(self, out)
    }
    fn GetLastWriteTime(&mut self, time: &mut FILETIME) -> BOOL {
        MemoryPbg3Reader::GetLastWriteTime(self, time)
    }
}

impl Drop for MemoryPbg3Reader {
    fn drop(&mut self) {
        self.Detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attach_read_and_seek() {
        let mut reader = MemoryPbg3Reader::new();
        assert_eq!(reader.Attach(b"abcdef", None), TRUE);
        assert_eq!(reader.ReadByte(), b'a' as i32);
        assert_eq!(reader.ReadBits(8), b'b' as u32);
        assert_eq!(reader.SeekToOffset(0), TRUE);
        assert_eq!(reader.ReadByte(), b'a' as i32);
        let mut out = [0u8; 3];
        assert_eq!(reader.Read(&mut out), TRUE);
        assert_eq!(&out, b"bcd");
        let mut tail = [0u8; 4];
        assert_eq!(reader.Read(&mut tail), FALSE);
        assert_eq!(&tail[..2], b"ef");
        assert_eq!(reader.Attach(b"", None), FALSE);
    }
}
