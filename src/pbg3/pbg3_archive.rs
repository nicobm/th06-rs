//! `pbg3/Pbg3Archive.{hpp,cpp}`
//!
//! Archive header parsing, entry lookup and the LZSS decompressor. The
//! decompressor keeps the original `DEC_*` macro logic, expressed as small
//! helpers so the bit-level control flow stays visible.

#![allow(non_snake_case)]

use crate::compat::{c_void, BOOL, DWORD, FALSE, HANDLE, PBG3_MAGIC, TRUE};
use crate::pbg3::ipbg3_reader::IPbg3ReaderOps;
use crate::pbg3::memory_pbg3_reader::MemoryPbg3Reader;
use crate::pbg3::pbg3_reader::Pbg3Reader;
use crate::pbg3::{strcmp, zun_free, zun_malloc, Pbg3Entry};
use std::ffi::c_char;
const LZSS_DICTSIZE: usize = 0x2000;
const LZSS_DICTSIZE_MASK: u32 = 0x1fff;
const LZSS_MIN_MATCH: i32 = 3;

#[repr(C)]
pub struct Pbg3Archive {
    /// `IPbg3Reader *reader`; a boxed trait object stands in for the vtable.
    reader: Option<Box<dyn IPbg3ReaderOps>>,
    resData: *mut c_void,
    numOfEntries: u32,
    fileTableOffset: u32,
    entries: *mut Pbg3Entry,
}

impl Default for Pbg3Archive {
    fn default() -> Self {
        Self::new()
    }
}

impl Pbg3Archive {
    #[must_use]
    pub fn new() -> Self {
        Self {
            reader: None,
            resData: std::ptr::null_mut(),
            numOfEntries: 0,
            fileTableOffset: 0,
            entries: std::ptr::null_mut(),
        }
    }

    pub fn Release(&mut self) -> BOOL {
        self.fileTableOffset = 0;
        self.numOfEntries = 0;
        self.reader = None;
        if !self.entries.is_null() {
            // SAFETY: `entries` was allocated by `zun_malloc` in `ParseHeader`.
            unsafe { zun_free(self.entries as *mut u8) };
            self.entries = std::ptr::null_mut();
        }
        // SAFETY: `resData` was allocated by `zun_malloc` in `LoadR`.
        unsafe { zun_free(self.resData as *mut u8) };
        self.resData = std::ptr::null_mut();
        TRUE
    }

    pub fn Load(&mut self, path: *const c_char) -> BOOL {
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

    // Win32 resource APIs have no `std` counterpart and the C++ path is dead
    // KOG code. These stubs keep the original control flow: `FindResource`
    // always fails, so `LoadR` returns FALSE.
    fn FindResource(_module: HANDLE, _name: *const c_char) -> *mut c_void {
        std::ptr::null_mut()
    }
    fn LoadResource(_module: HANDLE, _res: *mut c_void) -> *mut c_void {
        std::ptr::null_mut()
    }
    fn LockResource(_mem: *mut c_void) -> *mut c_void {
        std::ptr::null_mut()
    }
    fn FreeResource(_mem: *mut c_void) {}
    fn SizeofResource(_module: HANDLE, _res: *mut c_void) -> DWORD {
        0
    }

    pub fn LoadR(&mut self, module: HANDLE, name: *const c_char) -> BOOL {
        if self.Release() == FALSE {
            return FALSE;
        }
        let res = Self::FindResource(module, name);
        if res.is_null() {
            return FALSE;
        }
        let mem = Self::LoadResource(module, res);
        if mem.is_null() {
            return FALSE;
        }
        let data = Self::LockResource(mem);
        if data.is_null() {
            Self::FreeResource(data);
            return FALSE;
        }
        let size = Self::SizeofResource(module, res);
        self.resData = zun_malloc(size as usize) as *mut c_void;
        if self.resData.is_null() {
            Self::FreeResource(mem);
            return FALSE;
        }
        // SAFETY: `data` is a locked resource of `size` bytes and `resData`
        // was just allocated with at least that many bytes.
        unsafe { std::ptr::copy_nonoverlapping(data, self.resData, size as usize) };
        Self::FreeResource(mem);

        let mut memReader = Box::new(MemoryPbg3Reader::new());
        if memReader.Attach(self.resData, size, std::ptr::null()) == FALSE {
            return FALSE;
        }
        self.reader = Some(memReader);
        self.ParseHeader()
    }

    pub fn ParseHeader(&mut self) -> BOOL {
        let magic = match self.reader.as_mut() {
            Some(reader) => reader.ReadInt(),
            None => return FALSE,
        };
        if magic != PBG3_MAGIC {
            self.reader = None;
            return FALSE;
        }
        self.numOfEntries = match self.reader.as_mut() {
            Some(reader) => reader.ReadVarInt(),
            None => return FALSE,
        };
        self.fileTableOffset = match self.reader.as_mut() {
            Some(reader) => reader.ReadVarInt(),
            None => return FALSE,
        };
        let seek_ok = match self.reader.as_mut() {
            Some(reader) => reader.SeekToOffset(self.fileTableOffset),
            None => return FALSE,
        };
        if seek_ok == FALSE {
            self.reader = None;
            return FALSE;
        }

        // `new Pbg3Entry[0]` is non-NULL in C++; allocate at least one so the
        // NULL check keeps the same meaning.
        let count = std::cmp::max(self.numOfEntries as usize, 1);
        let bytes = match count.checked_mul(std::mem::size_of::<Pbg3Entry>()) {
            Some(bytes) => bytes,
            None => {
                self.reader = None;
                return FALSE;
            }
        };
        self.entries = zun_malloc(bytes) as *mut Pbg3Entry;
        if self.entries.is_null() {
            self.reader = None;
            return FALSE;
        }

        for idx in 0..self.numOfEntries as usize {
            // SAFETY: `entries` has room for `count` (>= numOfEntries) entries.
            let entry = unsafe { &mut *self.entries.add(idx) };
            *entry = Pbg3Entry::default();
            let reader = match self.reader.as_mut() {
                Some(reader) => reader,
                None => {
                    unsafe { zun_free(self.entries as *mut u8) };
                    self.entries = std::ptr::null_mut();
                    return FALSE;
                }
            };
            entry.lastWriteTime.dwHighDateTime = reader.ReadVarInt();
            entry.lastWriteTime.dwLowDateTime = reader.ReadVarInt();
            entry.checksum = reader.ReadVarInt();
            entry.dataOffset = reader.ReadVarInt();
            entry.uncompressedSize = reader.ReadVarInt();
            if reader.ReadString(entry.filename.as_mut_ptr(), entry.filename.len() as u32) == FALSE
            {
                self.reader = None;
                unsafe { zun_free(self.entries as *mut u8) };
                self.entries = std::ptr::null_mut();
                return FALSE;
            }
        }
        TRUE
    }

    pub fn FindEntry(&self, path: *const c_char) -> i32 {
        for entryIdx in 0..self.numOfEntries {
            // SAFETY: `entries` holds `numOfEntries` entries; both strings are
            // NUL-terminated C strings.
            let equal = unsafe {
                strcmp(
                    path,
                    (*self.entries.add(entryIdx as usize)).filename.as_ptr(),
                )
            };
            if equal == 0 {
                return entryIdx as i32;
            }
        }
        -1
    }

    #[must_use]
    pub const fn GetNumFiles(&self) -> u32 {
        self.numOfEntries
    }

    pub fn GetFileID(&self, entryIdx: u32) -> *const c_char {
        if entryIdx >= self.numOfEntries {
            return std::ptr::null();
        }
        // SAFETY: `entryIdx` is in range, so the entry is initialized.
        unsafe { (*self.entries.add(entryIdx as usize)).filename.as_ptr() }
    }

    pub fn GetEntrySize(&self, entryIdx: u32) -> u32 {
        if entryIdx >= self.numOfEntries {
            return 0;
        }
        // SAFETY: `entryIdx` is in range, so the entry is initialized.
        unsafe { (*self.entries.add(entryIdx as usize)).uncompressedSize }
    }

    /// Overload of `GetEntrySize(const char *)`; Rust cannot overload names.
    pub fn GetEntrySizeByName(&self, path: *const c_char) -> u32 {
        self.GetEntrySize(self.FindEntry(path) as u32)
    }

    pub fn ReadEntryRaw(
        &mut self,
        outSize: *mut u32,
        outChecksum: *mut u32,
        entryIdx: i32,
    ) -> *mut u8 {
        let reader = match self.reader.as_mut() {
            Some(reader) => reader,
            None => return std::ptr::null_mut(),
        };
        // The signed/unsigned comparison in C++ turns a negative index into a
        // huge unsigned value; both paths return NULL.
        if entryIdx < 0 || entryIdx as u32 >= self.numOfEntries {
            return std::ptr::null_mut();
        }
        if outSize.is_null() || outChecksum.is_null() {
            return std::ptr::null_mut();
        }
        let entry = unsafe { &*self.entries.add(entryIdx as usize) };
        if reader.SeekToOffset(entry.dataOffset) == FALSE {
            return std::ptr::null_mut();
        }
        let size: u32;
        if entryIdx as u32 == self.numOfEntries - 1 {
            size = self.fileTableOffset.wrapping_sub(entry.dataOffset);
        } else {
            let next = unsafe { &*self.entries.add(entryIdx as usize + 1) };
            size = next.dataOffset.wrapping_sub(entry.dataOffset);
        }
        let data = zun_malloc(size as usize);
        if data.is_null() {
            return std::ptr::null_mut();
        }
        // SAFETY: `data` holds `size` bytes and `reader.Read` fills them.
        if reader.Read(data as *mut c_void, size) == FALSE {
            unsafe { zun_free(data) };
            return std::ptr::null_mut();
        }
        // SAFETY: the caller supplied valid output pointers.
        unsafe {
            *outChecksum = entry.checksum;
            *outSize = size;
        }
        data
    }

    // DEC_HANDLE_FETCH_NEW_BYTE: returns Some(byte) when a new byte is
    // fetched, otherwise None (the caller keeps `currByte`).
    unsafe fn fetch_new_byte(
        inBitMask: u8,
        inCursor: &mut *mut u8,
        rawData: *mut u8,
        inSize: i32,
        checksum: &mut u32,
    ) -> Option<u32> {
        if inBitMask != 0x80 {
            return None;
        }
        // The C++ dereferences `inCursor` before the bounds check; reading
        // out of bounds is UB, so check first (the result is identical: 0).
        let byte = if (*inCursor).offset_from(rawData) >= inSize as isize {
            0
        } else {
            let byte = **inCursor as u32;
            *inCursor = (*inCursor).add(1);
            byte
        };
        *checksum = checksum.wrapping_add(byte);
        Some(byte)
    }

    fn next_bit(inBitMask: &mut u8) {
        *inBitMask >>= 1;
        if *inBitMask == 0 {
            *inBitMask = 0x80;
        }
    }

    // DEC_READ_BITS(bitsCount)
    unsafe fn read_bits(
        bitsCount: u32,
        inBitMask: &mut u8,
        inCursor: &mut *mut u8,
        rawData: *mut u8,
        inSize: i32,
        checksum: &mut u32,
        currByte: &mut u32,
    ) -> u32 {
        let mut outBitMask = 1u32 << (bitsCount - 1);
        let mut inBits = 0u32;
        while outBitMask != 0 {
            if let Some(byte) =
                Self::fetch_new_byte(*inBitMask, inCursor, rawData, inSize, checksum)
            {
                *currByte = byte;
            }
            if *currByte & *inBitMask as u32 != 0 {
                inBits |= outBitMask;
            }
            outBitMask >>= 1;
            Self::next_bit(inBitMask);
        }
        inBits
    }

    // DEC_WRITE_BYTE(data)
    unsafe fn write_decoded_byte(
        outCursor: &mut *mut u8,
        outEnd: *mut u8,
        dict: &mut [u8; LZSS_DICTSIZE],
        dictHead: &mut u32,
        data: u8,
    ) -> BOOL {
        if *outCursor >= outEnd {
            return FALSE;
        }
        **outCursor = data;
        *outCursor = (*outCursor).add(1);
        dict[*dictHead as usize] = data;
        *dictHead = (*dictHead).wrapping_add(1) & LZSS_DICTSIZE_MASK;
        TRUE
    }

    pub fn ReadDecompressEntry(&mut self, entryIdx: u32, filename: *const c_char) -> *mut u8 {
        let _ = filename; // the original does not use it either
        if entryIdx >= self.numOfEntries {
            return std::ptr::null_mut();
        }
        if self.reader.is_none() {
            return std::ptr::null_mut();
        }
        let size = self.GetEntrySize(entryIdx);
        let out_capacity = size as usize;
        let out = zun_malloc(out_capacity);
        if out.is_null() {
            return std::ptr::null_mut();
        }
        let mut outCursor = out;
        let outEnd = unsafe { out.add(out_capacity) };

        let mut expectedCsum: u32 = 0;
        let mut compressedSize = size;
        let rawData = self.ReadEntryRaw(&mut compressedSize, &mut expectedCsum, entryIdx as i32);
        if rawData.is_null() {
            unsafe { zun_free(out) };
            return std::ptr::null_mut();
        }
        let _ = expectedCsum;

        let mut inCursor = rawData;
        let mut inBitMask: u8 = 0x80;
        let mut checksum: u32 = 0;
        let inSize: i32 = compressedSize as i32;
        let mut dictHead: u32 = 1;
        let mut dict = [0u8; LZSS_DICTSIZE];

        let mut currByte: u32 = 0;
        let mut opcode: u32;
        let mut inBits: u32;

        loop {
            // DEC_READ_FLAG_BIT()
            // SAFETY: `inCursor` points into the raw compressed buffer.
            unsafe {
                if let Some(byte) =
                    Self::fetch_new_byte(inBitMask, &mut inCursor, rawData, inSize, &mut checksum)
                {
                    currByte = byte;
                }
            }
            opcode = currByte & inBitMask as u32;
            Self::next_bit(&mut inBitMask);

            if opcode != 0 {
                // Literal byte from the next 8 bits.
                // SAFETY: pointers refer to live buffers owned by this call.
                inBits = unsafe {
                    Self::read_bits(
                        8,
                        &mut inBitMask,
                        &mut inCursor,
                        rawData,
                        inSize,
                        &mut checksum,
                        &mut currByte,
                    )
                };
                // SAFETY: `out` has `out_capacity` bytes; `write_decoded_byte`
                // refuses to write past `outEnd`.
                if unsafe {
                    Self::write_decoded_byte(
                        &mut outCursor,
                        outEnd,
                        &mut dict,
                        &mut dictHead,
                        inBits as u8,
                    )
                } == FALSE
                {
                    unsafe {
                        zun_free(rawData);
                        zun_free(out)
                    };
                    return std::ptr::null_mut();
                }
            } else {
                // Copy from the dictionary: 13-bit offset, 4-bit length.
                // SAFETY: pointers refer to live buffers owned by this call.
                inBits = unsafe {
                    Self::read_bits(
                        13,
                        &mut inBitMask,
                        &mut inCursor,
                        rawData,
                        inSize,
                        &mut checksum,
                        &mut currByte,
                    )
                };
                let matchOffset = inBits;
                if matchOffset == 0 {
                    break;
                }
                inBits = unsafe {
                    Self::read_bits(
                        4,
                        &mut inBitMask,
                        &mut inCursor,
                        rawData,
                        inSize,
                        &mut checksum,
                        &mut currByte,
                    )
                };
                let matchLength = inBits as i32 + LZSS_MIN_MATCH - 1;
                let mut i = 0;
                while i <= matchLength {
                    let c = dict[((matchOffset + i as u32) & LZSS_DICTSIZE_MASK) as usize];
                    // SAFETY: `out` has `out_capacity` bytes; the helper
                    // refuses to write past `outEnd`.
                    if unsafe {
                        Self::write_decoded_byte(
                            &mut outCursor,
                            outEnd,
                            &mut dict,
                            &mut dictHead,
                            c,
                        )
                    } == FALSE
                    {
                        unsafe {
                            zun_free(rawData);
                            zun_free(out)
                        };
                        return std::ptr::null_mut();
                    }
                    i += 1;
                }
            }
        }

        // Skip past any remaining bits in the data.
        while inBitMask != 0x80 {
            // SAFETY: `inCursor` points into the raw compressed buffer.
            unsafe {
                if let Some(byte) =
                    Self::fetch_new_byte(inBitMask, &mut inCursor, rawData, inSize, &mut checksum)
                {
                    currByte = byte;
                }
            }
            opcode = currByte & inBitMask as u32;
            Self::next_bit(&mut inBitMask);
            let _ = opcode;
        }

        // SAFETY: `entries` holds at least `entryIdx + 1` initialized entries.
        let storedChecksum = unsafe { (*self.entries.add(entryIdx as usize)).checksum };
        unsafe { zun_free(rawData) };
        if storedChecksum != checksum {
            unsafe { zun_free(out) };
            return std::ptr::null_mut();
        }
        out
    }
}

impl Drop for Pbg3Archive {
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
        let archive = Pbg3Archive::new();
        assert_eq!(archive.GetNumFiles(), 0);
        assert_eq!(archive.FindEntry(std::ptr::null()), -1);
        assert_eq!(archive.GetEntrySize(0), 0);
        assert!(archive.GetFileID(0).is_null());
    }

    #[test]
    fn dict_mask_and_min_match_constants() {
        assert_eq!(LZSS_DICTSIZE_MASK, 0x1fff);
        assert_eq!(LZSS_MIN_MATCH, 3);
    }

    #[test]
    fn decompress_bit_helpers() {
        let mut mask = 0x80u8;
        Pbg3Archive::next_bit(&mut mask);
        assert_eq!(mask, 0x40);
        // 0x40 -> 0x20 -> 0x10 -> 0x08 -> 0x04 -> 0x02 -> 0x01, and the
        // seventh shift produces 0, which DEC_NEXT_BIT wraps back to 0x80.
        for _ in 0..7 {
            Pbg3Archive::next_bit(&mut mask);
        }
        assert_eq!(mask, 0x80);
    }

    #[test]
    fn filetime_has_expected_layout() {
        assert_eq!(std::mem::size_of::<FILETIME>(), 8);
        assert_eq!(std::mem::size_of::<Pbg3Entry>(), 0x114);
    }
}
