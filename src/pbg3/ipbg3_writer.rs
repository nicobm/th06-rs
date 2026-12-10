//! `pbg3/IPbg3Writer.{hpp,cpp}`
//!
//! Counterpart of `IPbg3Reader`. TH06 never writes archives, but the class
//! is kept complete because `LzEncode` uses it.

#![allow(non_snake_case)]

use crate::compat::{BOOL, DWORD, FALSE, TRUE};
use std::ffi::c_char;

/// Fields of the C++ `IPbg3Writer` base class.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct IPbg3Writer {
    pub offset: u32,
    pub fileSize: u32,
    pub curByte: u32,
    pub bitMask: u8,
    /// C++ `alignment_padding(0x3)`.
    pub padding: [u8; 3],
    pub checksum: u32,
}

impl Default for IPbg3Writer {
    fn default() -> Self {
        Self::new()
    }
}

impl IPbg3Writer {
    #[must_use]
    pub fn new() -> Self {
        let mut writer = Self {
            offset: 0,
            fileSize: 0,
            curByte: 0,
            bitMask: 0,
            padding: [0; 3],
            checksum: 0,
        };
        writer.Reset();
        writer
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

    #[must_use]
    pub const fn GetPosition(&self) -> u32 {
        self.offset
    }

    #[must_use]
    pub const fn GetChecksum(&self) -> u32 {
        self.checksum
    }

    pub fn ResetChecksum(&mut self) {
        self.checksum = 0;
    }
}

pub trait IPbg3WriterOps {
    fn writer_base(&self) -> &IPbg3Writer;
    fn writer_base_mut(&mut self) -> &mut IPbg3Writer;

    // Pure virtual methods in the C++ interface.
    fn WriteBit(&mut self, bit: BOOL) -> BOOL;
    fn WriteBits(&mut self, value: u32, numBits: u32) -> BOOL;
    fn WriteByte(&mut self, value: i32) -> i32;
    fn SeekToOffset(&mut self, fileOffset: DWORD) -> BOOL;
    fn SeekToNextByte(&mut self) -> BOOL;
    fn Write(&mut self, data: *mut std::ffi::c_void, length: DWORD) -> BOOL;

    // Concrete base methods.
    fn Reset(&mut self) {
        self.writer_base_mut().Reset();
    }

    fn GetSize(&self) -> u32 {
        self.writer_base().GetSize()
    }

    fn GetPosition(&self) -> u32 {
        self.writer_base().GetPosition()
    }

    fn GetChecksum(&self) -> u32 {
        self.writer_base().GetChecksum()
    }

    fn ResetChecksum(&mut self) {
        self.writer_base_mut().ResetChecksum();
    }

    fn WriteVarInt(&mut self, value: u32) -> BOOL {
        let mask: u32;
        if value < 0x100 {
            self.WriteBits(0, 2);
            mask = 0x80;
        } else if value < 0x1_0000 {
            self.WriteBits(1, 2);
            mask = 0x8000;
        } else if value < 0x100_0000 {
            self.WriteBits(2, 2);
            mask = 0x80_0000;
        } else {
            self.WriteBits(3, 2);
            mask = 0x8000_0000;
        }
        let mut mask = mask;
        loop {
            // The C++ passes `value & mask` (a u32) where BOOL is expected.
            self.WriteBit((value & mask) as BOOL);
            mask >>= 1;
            if mask == 0 {
                break;
            }
        }
        TRUE
    }

    fn WriteString(&mut self, value: *const c_char) -> BOOL {
        if value.is_null() {
            return FALSE;
        }
        let mut idx = 0usize;
        // SAFETY: the caller supplies a NUL-terminated C string.
        loop {
            let ch = unsafe { *value.add(idx) };
            if ch == 0 {
                break;
            }
            self.WriteChar(ch as u8);
            idx += 1;
        }
        self.WriteChar(0);
        TRUE
    }

    fn WriteChar(&mut self, value: u8) -> BOOL {
        self.WriteBits(value as u32, 8)
    }

    fn WriteInt(&mut self, value: u32) -> BOOL {
        // MAKE_INV_DWORD(bytes[0..3]) reverses the bytes; combined with the
        // MSB-first WriteBits this produces the little-endian layout that
        // IPbg3Reader::ReadInt expects.
        self.WriteBits(value.swap_bytes(), 32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestWriter {
        base: IPbg3Writer,
        bits: Vec<bool>,
    }

    impl IPbg3WriterOps for TestWriter {
        fn writer_base(&self) -> &IPbg3Writer {
            &self.base
        }
        fn writer_base_mut(&mut self) -> &mut IPbg3Writer {
            &mut self.base
        }
        fn WriteBit(&mut self, bit: BOOL) -> BOOL {
            self.bits.push(bit != FALSE);
            TRUE
        }
        fn WriteBits(&mut self, value: u32, numBits: u32) -> BOOL {
            let mut mask = 1u32 << (numBits - 1);
            while mask != 0 {
                self.WriteBit((value & mask) as BOOL);
                mask >>= 1;
            }
            TRUE
        }
        fn WriteByte(&mut self, _value: i32) -> i32 {
            0
        }
        fn SeekToOffset(&mut self, _fileOffset: DWORD) -> BOOL {
            TRUE
        }
        fn SeekToNextByte(&mut self) -> BOOL {
            TRUE
        }
        fn Write(&mut self, _data: *mut std::ffi::c_void, _length: DWORD) -> BOOL {
            TRUE
        }
    }

    #[test]
    fn write_varint_small_header_and_bits() {
        let mut writer = TestWriter {
            base: IPbg3Writer::new(),
            bits: Vec::new(),
        };
        writer.WriteVarInt(0x80);
        // 2-bit header "00" + 8 data bits (0x80 first).
        assert_eq!(
            &writer.bits[..10],
            &[false, false, true, false, false, false, false, false, false, false,]
        );
    }

    #[test]
    fn write_int_is_little_endian_bits() {
        let mut writer = TestWriter {
            base: IPbg3Writer::new(),
            bits: Vec::new(),
        };
        writer.WriteInt(0x1234_5678);
        let mut bytes = [0u8; 4];
        for (idx, chunk) in writer.bits.chunks(8).enumerate() {
            for (bit_idx, bit) in chunk.iter().enumerate() {
                if *bit {
                    bytes[idx] |= 1 << (7 - bit_idx);
                }
            }
        }
        assert_eq!(bytes, [0x78, 0x56, 0x34, 0x12]);
    }
}
