//! `pbg3/MemoryPbg3Reader.{hpp,cpp}`

#![allow(non_snake_case)]

use crate::compat::{BOOL, DWORD, FALSE, FILETIME, LPFILETIME, TRUE};
use crate::pbg3::file_abstraction::now_as_file_time;
use crate::pbg3::{ipbg3_reader::IPbg3ReaderOps, IPbg3Reader, PBG_EOF};
use std::ffi::c_void;

#[repr(C)]
pub struct MemoryPbg3Reader {
    /// C++ base class `IPbg3Reader`.
    pub reader: IPbg3Reader,
    pub lastWriteTime: FILETIME,
    pub data: *mut u8,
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
            data: std::ptr::null_mut(),
        }
    }

    pub fn GetLastWriteTime(&self, time: LPFILETIME) -> BOOL {
        if time.is_null() {
            return FALSE;
        }
        // SAFETY: `time` is a valid output pointer from the caller.
        unsafe { *time = self.lastWriteTime };
        TRUE
    }

    pub fn Attach(&mut self, buffer: *mut c_void, length: DWORD, time: *const FILETIME) -> BOOL {
        self.Detach();
        if buffer.is_null() || length == 0 {
            return FALSE;
        }
        self.reader.fileSize = length;
        self.data = buffer as *mut u8;
        if time.is_null() {
            self.lastWriteTime = now_as_file_time();
        } else {
            // SAFETY: `time` points to a valid FILETIME (or is NULL, handled above).
            self.lastWriteTime = unsafe { *time };
        }
        TRUE
    }

    pub fn Detach(&mut self) {
        self.SeekToNextByte();
        self.data = std::ptr::null_mut();
        self.reader.fileSize = 0;
        self.Reset();
    }

    pub fn ReadBit(&mut self) -> BOOL {
        if self.data.is_null() {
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
        if self.data.is_null() {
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
        if self.data.is_null() {
            return PBG_EOF;
        }
        if self.reader.offset >= self.reader.fileSize {
            return PBG_EOF;
        }
        let offset = self.reader.offset as usize;
        self.reader.offset += 1;
        // SAFETY: `offset` is below `fileSize`, the length of the attached buffer.
        unsafe { self.data.add(offset).read() as i32 }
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
        if self.data.is_null() {
            return FALSE;
        }
        while self.reader.bitMask != 0x80 {
            self.ReadBit();
        }
        TRUE
    }

    pub fn Read(&mut self, out: *mut c_void, length: DWORD) -> BOOL {
        if self.SeekToNextByte() == FALSE || self.data.is_null() {
            return FALSE;
        }
        if self.reader.offset >= self.reader.fileSize {
            return FALSE;
        }
        let mut copied = self.reader.fileSize - self.reader.offset;
        if copied >= length {
            copied = length;
        }
        if out.is_null() && copied != 0 {
            return FALSE;
        }
        // SAFETY: `out` has at least `copied` writable bytes and the attached
        // buffer has at least `offset + copied` bytes.
        unsafe {
            std::ptr::copy_nonoverlapping(
                self.data.add(self.reader.offset as usize),
                out as *mut u8,
                copied as usize,
            );
        }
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
    fn Read(&mut self, out: *mut c_void, length: DWORD) -> BOOL {
        MemoryPbg3Reader::Read(self, out, length)
    }
    fn GetLastWriteTime(&mut self, time: LPFILETIME) -> BOOL {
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
        let mut bytes = b"abcdef".to_vec();
        let mut reader = MemoryPbg3Reader::new();
        assert_eq!(
            reader.Attach(
                bytes.as_mut_ptr() as *mut c_void,
                bytes.len() as DWORD,
                std::ptr::null()
            ),
            TRUE
        );
        assert_eq!(reader.ReadByte(), b'a' as i32);
        assert_eq!(reader.ReadBits(8), b'b' as u32);
        assert_eq!(reader.SeekToOffset(0), TRUE);
        assert_eq!(reader.ReadByte(), b'a' as i32);
    }
}
