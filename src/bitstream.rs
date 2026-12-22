//! `pbg3/BitStream.{hpp,cpp}`
//!
//! The C++ class has a mix of concrete methods and pure virtual methods.
//! In Rust the base fields live in [`BitStream`] and the virtual methods
//! are declared by [`BitStreamOps`]; the concrete methods are default
//! trait methods with the original names and bodies.

#![allow(non_snake_case)]

use crate::compat::{BOOL, DWORD, FALSE, FILETIME, TRUE};

/// Gensokyo-era alias kept while call sites migrate to `BitStream`.
pub type IPbg3Reader = BitStream;

/// Fields of the C++ `BitStream` base class.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct BitStream {
    pub offset: u32,
    pub fileSize: u32,
    pub curByte: u32,
    pub bitMask: u8,
    /// C++ `alignment_padding(0x3)`.
    pub padding: [u8; 3],
    pub checksum: u32,
}

impl Default for BitStream {
    fn default() -> Self {
        Self::new()
    }
}

impl BitStream {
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
pub trait BitStreamOps {
    fn reader_base(&self) -> &BitStream;
    fn reader_base_mut(&mut self) -> &mut BitStream;

    // Pure virtual methods in the C++ interface.
    fn ReadBit(&mut self) -> BOOL;
    fn ReadBits(&mut self, numBits: u32) -> u32;
    fn ReadByte(&mut self) -> i32;
    fn SeekToOffset(&mut self, fileOffset: DWORD) -> BOOL;
    fn SeekToNextByte(&mut self) -> BOOL;
    /// `Read(void *data, DWORD bytesToRead)`; `bytesToRead` is `data.len()`.
    fn Read(&mut self, data: &mut [u8]) -> BOOL;
    fn GetLastWriteTime(&mut self, lastWriteTime: &mut FILETIME) -> BOOL;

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
            2 => 0x0080_0000,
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

    /// Cirno `BitStream::ReadU32`.
    fn ReadU32(&mut self) -> u32 {
        self.ReadInt()
    }

    /// Cirno `BitStream::Seek`.
    fn Seek(&mut self, offset: DWORD) -> BOOL {
        self.SeekToOffset(offset)
    }

    /// Cirno `BitStream::AlignToByte`.
    fn AlignToByte(&mut self) -> BOOL {
        self.SeekToNextByte()
    }

    fn ReadChar(&mut self) -> u8 {
        self.ReadBits(8) as u8
    }

    /// `ReadString(char *out, u32 maxSize)`; `maxSize` is `out.len()`.
    fn ReadString(&mut self, out: &mut [u8]) -> BOOL {
        for slot in out.iter_mut() {
            let ch = self.ReadChar();
            *slot = ch;
            if ch == 0 {
                return TRUE;
            }
        }
        FALSE
    }
}

/// Gensokyo-era trait alias kept while call sites migrate to `BitStreamOps`.
pub use BitStreamOps as IPbg3ReaderOps;

#[cfg(test)]
mod tests {
    use super::*;

    // A bit reader over a fixed byte slice, used to check the concrete
    // base methods without any file I/O.
    struct TestReader {
        base: BitStream,
        bytes: Vec<u8>,
    }

    impl BitStreamOps for TestReader {
        fn reader_base(&self) -> &BitStream {
            &self.base
        }
        fn reader_base_mut(&mut self) -> &mut BitStream {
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
        fn Read(&mut self, _data: &mut [u8]) -> BOOL {
            FALSE
        }
        fn GetLastWriteTime(&mut self, _lastWriteTime: &mut FILETIME) -> BOOL {
            FALSE
        }
    }

    #[test]
    fn read_varint_round_trip_small() {
        // Header "00" then data bits 1,0,0,0,0,0,0,0, i.e. the first data
        // bit is set, giving 0x80.
        let bytes = [0x20u8, 0x00];
        let mut reader = TestReader {
            base: BitStream::new(),
            bytes: bytes.to_vec(),
        };
        assert_eq!(reader.ReadVarInt(), 0x80);
    }

    #[test]
    fn read_int_is_little_endian_bits() {
        // Four bytes, least significant first.
        let bytes = [0x78, 0x56, 0x34, 0x12];
        let mut reader = TestReader {
            base: BitStream::new(),
            bytes: bytes.to_vec(),
        };
        assert_eq!(reader.ReadInt(), 0x1234_5678);
    }

    #[test]
    fn read_string_stops_at_nul() {
        let bytes = [b'A', b'B', 0];
        let mut reader = TestReader {
            base: BitStream::new(),
            bytes: bytes.to_vec(),
        };
        let mut out = [0u8; 8];
        assert_eq!(reader.ReadString(&mut out), TRUE);
        assert_eq!(&out[..3], b"AB\0");
    }
}
