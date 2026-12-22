//! `pbg3/DatArchive.{hpp,cpp}`
//!
//! Archive header parsing, entry lookup and the LZSS decompressor. The
//! decompressor keeps the original `DEC_*` macro logic, expressed as small
//! helpers over a byte cursor so the bit-level control flow stays visible.
//! Buffers are `Vec<u8>` instead of `malloc`ed pointers, so a corrupt archive
//! can only produce `None`, never an out-of-bounds access.

#![allow(non_snake_case)]

use crate::compat::{BOOL, FALSE, PBG3_MAGIC, TRUE};
use crate::bitstream::IPbg3ReaderOps;
use crate::filebitstream::Pbg3Reader;
use crate::archive::Pbg3Entry;
use std::ffi::CStr;

const LZSS_DICTSIZE: usize = 0x2000;
const LZSS_DICTSIZE_MASK: u32 = 0x1fff;
const LZSS_MIN_MATCH: i32 = 3;

pub struct DatArchive {
    /// `IPbg3Reader *reader`; a boxed trait object stands in for the vtable.
    reader: Option<Box<dyn IPbg3ReaderOps>>,
    numOfEntries: u32,
    fileTableOffset: u32,
    /// `DatArchiveEntry *entries`; empty is the C++ `NULL`.
    entries: Vec<Pbg3Entry>,
}

/// Gensokyo-era alias kept while unmigrated call sites move to `DatArchive`.
pub type Pbg3Archive = DatArchive;

impl Default for DatArchive {
    fn default() -> Self {
        Self::new()
    }
}

/// The compressed input of `ReadDecompressEntry` plus the `DEC_*` state.
struct BitCursor<'a> {
    data: &'a [u8],
    pos: usize,
    inBitMask: u8,
    currByte: u32,
    checksum: u32,
}

impl BitCursor<'_> {
    /// DEC_HANDLE_FETCH_NEW_BYTE. The C++ dereferences the cursor before
    /// its bounds check; reading past the end yields 0 here, which is what
    /// the original stores after the check fails.
    fn fetch_new_byte(&mut self) {
        if self.inBitMask != 0x80 {
            return;
        }
        let byte = match self.data.get(self.pos) {
            Some(&byte) => {
                self.pos += 1;
                u32::from(byte)
            }
            None => 0,
        };
        self.checksum = self.checksum.wrapping_add(byte);
        self.currByte = byte;
    }

    /// DEC_NEXT_BIT
    fn next_bit(&mut self) {
        DatArchive::next_bit(&mut self.inBitMask);
    }

    /// DEC_READ_FLAG_BIT
    fn read_flag_bit(&mut self) -> u32 {
        self.fetch_new_byte();
        let opcode = self.currByte & u32::from(self.inBitMask);
        self.next_bit();
        opcode
    }

    /// DEC_READ_BITS(bitsCount)
    fn read_bits(&mut self, bitsCount: u32) -> u32 {
        let mut outBitMask = 1u32 << (bitsCount - 1);
        let mut inBits = 0u32;
        while outBitMask != 0 {
            self.fetch_new_byte();
            if self.currByte & u32::from(self.inBitMask) != 0 {
                inBits |= outBitMask;
            }
            outBitMask >>= 1;
            self.next_bit();
        }
        inBits
    }
}

/// The decompressed output of `ReadDecompressEntry` plus the dictionary.
struct DictWriter {
    out: Vec<u8>,
    pos: usize,
    dict: [u8; LZSS_DICTSIZE],
    dictHead: u32,
}

impl DictWriter {
    /// DEC_WRITE_BYTE(data). Fails when the output is already full.
    fn write_byte(&mut self, data: u8) -> bool {
        let Some(slot) = self.out.get_mut(self.pos) else {
            return false;
        };
        *slot = data;
        self.pos += 1;
        self.dict[self.dictHead as usize] = data;
        self.dictHead = self.dictHead.wrapping_add(1) & LZSS_DICTSIZE_MASK;
        true
    }
}

impl DatArchive {
    #[must_use]
    pub fn new() -> Self {
        Self {
            reader: None,
            numOfEntries: 0,
            fileTableOffset: 0,
            entries: Vec::new(),
        }
    }

    pub fn Open(&mut self, path: &str) -> BOOL {
        self.Load(path)
    }

    pub fn ReadTable(&mut self) -> BOOL {
        self.ParseHeader()
    }

    pub fn Decode(&mut self, entryIdx: u32, filename: &str) -> Option<Vec<u8>> {
        self.ReadDecompressEntry(entryIdx, filename)
    }

    pub fn Release(&mut self) -> BOOL {
        self.fileTableOffset = 0;
        self.numOfEntries = 0;
        self.reader = None;
        self.entries = Vec::new();
        TRUE
    }

    pub fn Load(&mut self, path: &str) -> BOOL {
        if self.Release() == FALSE {
            return FALSE;
        }
        let mut reader = Box::new(Pbg3Reader::new());
        if reader.OpenArchive(path) == FALSE {
            return FALSE;
        }
        self.reader = Some(reader);
        self.ParseHeader()
    }

    /// `LoadR(HMODULE, const char *)`: loads an archive embedded as a Win32
    /// resource. Linux executables have no resources, so `FindResource`
    /// always fails and this returns FALSE right after `Release`, exactly
    /// like the original on a missing resource. (Dead KOG code in TH06.)
    pub fn LoadR(&mut self, _name: &str) -> BOOL {
        if self.Release() == FALSE {
            return FALSE;
        }
        FALSE
    }

    pub fn ParseHeader(&mut self) -> BOOL {
        let Some(reader) = self.reader.as_mut() else {
            return FALSE;
        };
        if reader.ReadInt() != PBG3_MAGIC {
            self.reader = None;
            return FALSE;
        }
        self.numOfEntries = reader.ReadVarInt();
        self.fileTableOffset = reader.ReadVarInt();
        if reader.SeekToOffset(self.fileTableOffset) == FALSE {
            self.reader = None;
            return FALSE;
        }

        // A corrupt entry count must not turn into a huge allocation: every
        // entry needs at least one byte of the file.
        if self.numOfEntries > reader.GetSize() {
            self.reader = None;
            return FALSE;
        }

        let mut entries = Vec::with_capacity(self.numOfEntries as usize);
        for _ in 0..self.numOfEntries {
            let mut entry = Pbg3Entry::default();
            entry.lastWriteTime.dwHighDateTime = reader.ReadVarInt();
            entry.lastWriteTime.dwLowDateTime = reader.ReadVarInt();
            entry.checksum = reader.ReadVarInt();
            entry.dataOffset = reader.ReadVarInt();
            entry.uncompressedSize = reader.ReadVarInt();
            if reader.ReadString(&mut entry.filename) == FALSE {
                self.reader = None;
                return FALSE;
            }
            entries.push(entry);
        }
        self.entries = entries;
        TRUE
    }

    /// `FindEntry(const char *path)`: exact (`strcmp`) name match.
    pub fn FindEntry(&self, path: &str) -> i32 {
        let path = crate::file::until_nul(path.as_bytes());
        self.entries
            .iter()
            .take(self.numOfEntries as usize)
            .position(|entry| entry.filename_bytes() == path)
            .map_or(-1, |idx| idx as i32)
    }

    #[must_use]
    pub const fn GetNumFiles(&self) -> u32 {
        self.numOfEntries
    }

    fn entry(&self, entryIdx: u32) -> Option<&Pbg3Entry> {
        if entryIdx >= self.numOfEntries {
            return None;
        }
        self.entries.get(entryIdx as usize)
    }

    /// `GetFileID(u32)`: the entry's filename, or `None` (C++ NULL).
    #[must_use]
    pub fn GetFileID(&self, entryIdx: u32) -> Option<&CStr> {
        self.entry(entryIdx)
            .and_then(|entry| CStr::from_bytes_until_nul(&entry.filename).ok())
    }

    #[must_use]
    pub fn GetEntrySize(&self, entryIdx: u32) -> u32 {
        self.entry(entryIdx).map_or(0, |entry| entry.uncompressedSize)
    }

    /// Overload of `GetEntrySize(const char *)`; Rust cannot overload names.
    #[must_use]
    pub fn GetEntrySizeByName(&self, path: &str) -> u32 {
        self.GetEntrySize(self.FindEntry(path) as u32)
    }

    /// `ReadEntryRaw(u32 *outSize, u32 *outChecksum, i32 entryIdx)`.
    /// Returns the raw (still compressed) bytes and the stored checksum;
    /// `outSize` is the returned vector's length.
    pub fn ReadEntryRaw(&mut self, entryIdx: i32) -> Option<(Vec<u8>, u32)> {
        // The signed/unsigned comparison in C++ turns a negative index into a
        // huge unsigned value; both paths return NULL.
        if entryIdx < 0 || entryIdx as u32 >= self.numOfEntries {
            return None;
        }
        let entryIdx = entryIdx as usize;
        let entry = *self.entries.get(entryIdx)?;
        let size = if entryIdx as u32 == self.numOfEntries - 1 {
            self.fileTableOffset.wrapping_sub(entry.dataOffset)
        } else {
            self.entries
                .get(entryIdx + 1)?
                .dataOffset
                .wrapping_sub(entry.dataOffset)
        };

        let reader = self.reader.as_mut()?;
        if reader.SeekToOffset(entry.dataOffset) == FALSE {
            return None;
        }
        // A corrupt offset table cannot request more than the file holds.
        if size > reader.GetSize() {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        if reader.Read(&mut data) == FALSE {
            return None;
        }
        Some((data, entry.checksum))
    }

    /// DEC_NEXT_BIT
    fn next_bit(inBitMask: &mut u8) {
        *inBitMask >>= 1;
        if *inBitMask == 0 {
            *inBitMask = 0x80;
        }
    }

    /// `ReadDecompressEntry(u32 entryIdx, const char *filename)`. The output
    /// always has `GetEntrySize(entryIdx)` bytes, like the C++ allocation.
    pub fn ReadDecompressEntry(&mut self, entryIdx: u32, _filename: &str) -> Option<Vec<u8>> {
        // `filename` is unused by the original as well.
        if entryIdx >= self.numOfEntries {
            return None;
        }
        self.reader.as_ref()?;
        let size = self.GetEntrySize(entryIdx);
        let (rawData, _expectedCsum) = self.ReadEntryRaw(entryIdx as i32)?;

        let mut input = BitCursor {
            data: &rawData,
            pos: 0,
            inBitMask: 0x80,
            currByte: 0,
            checksum: 0,
        };
        let mut output = DictWriter {
            out: vec![0u8; size as usize],
            pos: 0,
            dict: [0u8; LZSS_DICTSIZE],
            dictHead: 1,
        };

        loop {
            if input.read_flag_bit() != 0 {
                // Literal byte from the next 8 bits.
                let inBits = input.read_bits(8);
                if !output.write_byte(inBits as u8) {
                    return None;
                }
            } else {
                // Copy from the dictionary: 13-bit offset, 4-bit length.
                let matchOffset = input.read_bits(13);
                if matchOffset == 0 {
                    break;
                }
                let matchLength = input.read_bits(4) as i32 + LZSS_MIN_MATCH - 1;
                for i in 0..=matchLength {
                    let c = output.dict[((matchOffset + i as u32) & LZSS_DICTSIZE_MASK) as usize];
                    if !output.write_byte(c) {
                        return None;
                    }
                }
            }
        }

        // Skip past any remaining bits in the data.
        while input.inBitMask != 0x80 {
            input.read_flag_bit();
        }

        let storedChecksum = self.entries.get(entryIdx as usize)?.checksum;
        if storedChecksum != input.checksum {
            return None;
        }
        Some(output.out)
    }
}

impl Drop for DatArchive {
    fn drop(&mut self) {
        self.Release();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compat::FILETIME;

    #[test]
    fn fresh_archive_is_empty() {
        let archive = DatArchive::new();
        assert_eq!(archive.GetNumFiles(), 0);
        assert_eq!(archive.FindEntry(""), -1);
        assert_eq!(archive.GetEntrySize(0), 0);
        assert!(archive.GetFileID(0).is_none());
    }

    #[test]
    fn dict_mask_and_min_match_constants() {
        assert_eq!(LZSS_DICTSIZE_MASK, 0x1fff);
        assert_eq!(LZSS_MIN_MATCH, 3);
    }

    #[test]
    fn decompress_bit_helpers() {
        let mut mask = 0x80u8;
        DatArchive::next_bit(&mut mask);
        assert_eq!(mask, 0x40);
        // 0x40 -> 0x20 -> 0x10 -> 0x08 -> 0x04 -> 0x02 -> 0x01, and the
        // seventh shift produces 0, which DEC_NEXT_BIT wraps back to 0x80.
        for _ in 0..7 {
            DatArchive::next_bit(&mut mask);
        }
        assert_eq!(mask, 0x80);
    }

    #[test]
    fn bit_cursor_reads_past_end_as_zero() {
        let data = [0xA5u8];
        let mut cursor = BitCursor {
            data: &data,
            pos: 0,
            inBitMask: 0x80,
            currByte: 0,
            checksum: 0,
        };
        assert_eq!(cursor.read_bits(8), 0xA5);
        assert_eq!(cursor.read_bits(8), 0);
        assert_eq!(cursor.checksum, 0xA5);
    }

    #[test]
    fn filetime_has_expected_layout() {
        assert_eq!(std::mem::size_of::<FILETIME>(), 8);
        assert_eq!(std::mem::size_of::<Pbg3Entry>(), 0x114);
    }
}
