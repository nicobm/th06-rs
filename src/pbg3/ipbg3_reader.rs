//! `pbg3/IPbg3Reader.{hpp,cpp}`
//!
//! The C++ class has a mix of concrete methods and pure virtual methods.
//! In Rust the base fields live in [`IPbg3Reader`] and the virtual methods
//! are declared by [`IPbg3ReaderOps`]; the concrete methods are default
//! trait methods with the original names and bodies.

#![allow(non_snake_case)]

use crate::compat::{BOOL, DWORD, FALSE, LPFILETIME, TRUE};
use std::ffi::{c_char, c_void};

/// Fields of the C++ `IPbg3Reader` base class.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct IPbg3Reader {
    pub offset: u32,
    pub fileSize: u32,
    pub curByte: u32,
    pub bitMask: u8,
    /// C++ `alignment_padding(0x3)`.
    pub padding: [u8; 3],
    pub checksum: u32,
}

impl Default for IPbg3Reader {
    fn default() -> Self {
        Self::new()
    }
}

impl IPbg3Reader {
    #[must_use]
    pub fn new() -> Self {
        let mut reader = Self {
            offset: 0,
            fileSize: 0,
            curByte: 0,
            bitMask: 0,
            padding: [0; 3],
            checksum: 0,
        };
        reader.Reset();
        reader
    }

    pub fn Reset(&mut self) {
        self.bitMask = 0x80;
        self.offset = 0;
        self.fileSize = 0;
        self.curByte = 0;
        self.checksum = 0;
    }

    #[must_use]
    pub const fn GetSize(&self) -> u32 {
        self.fileSize
    }

    pub fn ResetChecksum(&mut self) {
        self.checksum = 0;
    }
}

/// The virtual interface, plus the concrete methods inherited from the base.
pub trait IPbg3ReaderOps {
    fn reader_base(&self) -> &IPbg3Reader;
    fn reader_base_mut(&mut self) -> &mut IPbg3Reader;

    // Pure virtual methods in the C++ interface.
    fn ReadBit(&mut self) -> BOOL;
    fn ReadBits(&mut self, numBits: u32) -> u32;
    fn ReadByte(&mut self) -> i32;
    fn SeekToOffset(&mut self, fileOffset: DWORD) -> BOOL;
    fn SeekToNextByte(&mut self) -> BOOL;
    fn Read(&mut self, data: *mut c_void, bytesToRead: DWORD) -> BOOL;
    fn GetLastWriteTime(&mut self, lastWriteTime: LPFILETIME) -> BOOL;

    // Concrete base methods.
    fn Reset(&mut self) {
        self.reader_base_mut().Reset();
    }

    fn GetSize(&self) -> u32 {
        self.reader_base().GetSize()
    }

    fn ResetChecksum(&mut self) {
        self.reader_base_mut().ResetChecksum();
    }

    fn ReadVarInt(&mut self) -> u32 {
        let mut res: u32 = 0;
        let mut varintHdr: i32 = 0;

        if self.ReadBit() != FALSE {
            varintHdr = 2;
        }
        if self.ReadBit() != FALSE {
            varintHdr |= 1;
        }

        let mut intLen: u32 = match varintHdr {
            0 => 0x80,
            1 => 0x8000,
            2 => 0x8000_00,
            3 => 0x8000_0000,
            _ => 0,
        };

        while intLen != 0 {
            if self.ReadBit() != FALSE {
                res |= intLen;
            }
            intLen >>= 1;
        }
        res
    }

    fn ReadInt(&mut self) -> u32 {
        let b0 = self.ReadBits(8);
        let b1 = b0.wrapping_add(self.ReadBits(8) << 8);
        let b2 = b1.wrapping_add(self.ReadBits(8) << 16);
        b2.wrapping_add(self.ReadBits(8) << 24)
    }

    fn ReadChar(&mut self) -> c_char {
        self.ReadBits(8) as c_char
    }

    fn ReadString(&mut self, out: *mut c_char, maxSize: u32) -> BOOL {
        if out.is_null() {
            return FALSE;
        }
        for idx in 0..maxSize {
            // SAFETY: `out` is a caller-owned buffer of at least `maxSize` bytes.
            let ch = self.ReadChar();
            unsafe { *out.add(idx as usize) = ch };
            if ch == 0 {
                return TRUE;
            }
        }
        FALSE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A bit reader over a fixed byte slice, used to check the concrete
    // base methods without any file I/O.
    struct TestReader {
        base: IPbg3Reader,
        bytes: Vec<u8>,
    }

    impl IPbg3ReaderOps for TestReader {
        fn reader_base(&self) -> &IPbg3Reader {
            &self.base
        }
        fn reader_base_mut(&mut self) -> &mut IPbg3Reader {
            &mut self.base
        }
        fn ReadBit(&mut self) -> BOOL {
            let base = &mut self.base;
            if base.bitMask == 0x80 {
                if base.offset as usize >= self.bytes.len() {
                    return FALSE;
                }
                base.curByte = self.bytes[base.offset as usize] as u32;
                base.offset += 1;
                base.checksum = base.checksum.wrapping_add(base.curByte);
            }
            let result = base.curByte & base.bitMask as u32;
            base.bitMask >>= 1;
            if base.bitMask == 0 {
                base.bitMask = 0x80;
            }
            if result != 0 {
                TRUE
            } else {
                FALSE
            }
        }
        fn ReadBits(&mut self, numBits: u32) -> u32 {
            let mut mask = 1u32 << (numBits - 1);
            let mut result = 0;
            while mask != 0 {
                if self.ReadBit() != FALSE {
                    result |= mask;
                }
                mask >>= 1;
            }
            result
        }
        fn ReadByte(&mut self) -> i32 {
            -1
        }
        fn SeekToOffset(&mut self, _fileOffset: DWORD) -> BOOL {
            FALSE
        }
        fn SeekToNextByte(&mut self) -> BOOL {
            TRUE
        }
        fn Read(&mut self, _data: *mut c_void, _bytesToRead: DWORD) -> BOOL {
            FALSE
        }
        fn GetLastWriteTime(&mut self, _lastWriteTime: LPFILETIME) -> BOOL {
            FALSE
        }
    }

    #[test]
    fn read_varint_round_trip_small() {
        // Header "00" then data bits 1,0,0,0,0,0,0,0, i.e. the first data
        // bit is set, giving 0x80.
        let bytes = [0x20u8, 0x00];
        let mut reader = TestReader {
            base: IPbg3Reader::new(),
            bytes: bytes.to_vec(),
        };
        assert_eq!(reader.ReadVarInt(), 0x80);
    }

    #[test]
    fn read_int_is_little_endian_bits() {
        // Four bytes, least significant first.
        let bytes = [0x78, 0x56, 0x34, 0x12];
        let mut reader = TestReader {
            base: IPbg3Reader::new(),
            bytes: bytes.to_vec(),
        };
        assert_eq!(reader.ReadInt(), 0x1234_5678);
    }

    #[test]
    fn read_string_stops_at_nul() {
        let bytes = [b'A', b'B', 0];
        let mut reader = TestReader {
            base: IPbg3Reader::new(),
            bytes: bytes.to_vec(),
        };
        let mut out = [0i8; 8];
        assert_eq!(reader.ReadString(out.as_mut_ptr(), out.len() as u32), TRUE);
        assert_eq!(&out[..3], &[b'A' as i8, b'B' as i8, 0]);
    }
}
