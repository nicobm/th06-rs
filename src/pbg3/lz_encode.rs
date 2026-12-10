//! `pbg3/LzEncode.{hpp,cpp}`
//!
//! The LZSS encoder and its FIFO of pending archive entries.

#![allow(non_snake_case)]

use crate::compat::PBG3_MAGIC;
use crate::compat::{BOOL, FALSE, TRUE};
use crate::pbg3::ipbg3_reader::IPbg3ReaderOps;
use crate::pbg3::ipbg3_writer::IPbg3WriterOps;
use crate::pbg3::lzss_tree::{
    LzssTree, LZSS_BREAKEVEN, LZSS_DICTPOS_MOD, LZSS_LENGTH_BITS, LZSS_LOOKAHEAD_MAX,
    LZSS_OFFSET_BITS,
};
use crate::pbg3::pbg3_writer::Pbg3Writer;
use crate::pbg3::{strcpy_fixed, Pbg3Entry, PBG_EOF};
use std::ffi::c_char;

#[repr(C)]
struct Node {
    entry: Pbg3Entry,
    next: *mut Node,
}

/// `LzEncodeQueue`: a singly-linked FIFO of `Pbg3Entry`.
#[repr(C)]
pub struct LzEncodeQueue {
    first: *mut Node,
    last: *mut Node,
    count: u32,
}

impl Default for LzEncodeQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl LzEncodeQueue {
    #[must_use]
    pub fn new() -> Self {
        Self {
            first: std::ptr::null_mut(),
            last: std::ptr::null_mut(),
            count: 0,
        }
    }

    pub fn Push(&mut self, entry: &Pbg3Entry) {
        let node = Box::new(Node {
            entry: *entry,
            next: std::ptr::null_mut(),
        });
        let node_ptr = Box::into_raw(node);
        if !self.last.is_null() {
            // SAFETY: `last` points at a live node owned by this queue.
            unsafe { (*self.last).next = node_ptr };
        } else {
            self.first = node_ptr;
        }
        self.last = node_ptr;
        // SAFETY: `node_ptr` was just allocated above.
        unsafe { (*node_ptr).next = std::ptr::null_mut() };
        self.count += 1;
    }

    pub fn Pop(&mut self, entry: &mut Pbg3Entry) {
        if self.count == 0 {
            return;
        }
        // SAFETY: `count > 0`, so `first` is a live node owned by this queue.
        unsafe {
            *entry = (*self.first).entry;
            let old = self.first;
            self.first = (*self.first).next;
            if self.first.is_null() {
                self.last = std::ptr::null_mut();
            }
            drop(Box::from_raw(old));
        }
        self.count -= 1;
    }
}

impl Drop for LzEncodeQueue {
    fn drop(&mut self) {
        if self.count != 0 {
            while !self.first.is_null() {
                // SAFETY: each `first` is a live node allocated by `Push`.
                unsafe {
                    let old = self.first;
                    self.first = (*self.first).next;
                    drop(Box::from_raw(old));
                }
            }
        }
    }
}

/// `LzEncode`: protected inheritance from `LzssTree` is expressed with the
/// `tree` field in the same first position.
#[repr(C)]
pub struct LzEncode {
    pub tree: LzssTree,
    writer: *mut Pbg3Writer,
    entryCount: u32,
    entries: *mut LzEncodeQueue,
}

impl Default for LzEncode {
    fn default() -> Self {
        Self::new()
    }
}

impl LzEncode {
    #[must_use]
    pub fn new() -> Self {
        let mut encode = Self {
            tree: LzssTree::new(),
            writer: std::ptr::null_mut(),
            entryCount: 0,
            entries: std::ptr::null_mut(),
        };
        encode.tree.Reset();
        encode
    }

    pub fn Open(&mut self, path: *const c_char) -> BOOL {
        if self.Close() == FALSE {
            return FALSE;
        }
        self.writer = Box::into_raw(Box::new(Pbg3Writer::new()));
        if self.writer.is_null() {
            return FALSE;
        }
        // SAFETY: `writer` was allocated just above and is owned by `self`.
        let writer = unsafe { &mut *self.writer };
        if writer.OpenArchive(path) == FALSE {
            unsafe { drop(Box::from_raw(self.writer)) };
            self.writer = std::ptr::null_mut();
            return FALSE;
        }
        self.entryCount = 0;
        self.entries = Box::into_raw(Box::new(LzEncodeQueue::new()));
        if self.entries.is_null() {
            unsafe { drop(Box::from_raw(self.writer)) };
            self.writer = std::ptr::null_mut();
            return FALSE;
        }
        writer.WriteInt(PBG3_MAGIC);
        writer.WriteInt(0);
        writer.WriteInt(0);
        writer.WriteChar(0);
        TRUE
    }

    pub fn Close(&mut self) -> BOOL {
        if self.writer.is_null() {
            return TRUE;
        }
        if self.entries.is_null() {
            return FALSE;
        }
        // SAFETY: `writer` and `entries` are live boxes owned by `self`.
        let writer = unsafe { &mut *self.writer };
        writer.SeekToNextByte();
        let tableOffset = writer.fileAbstraction.Tell();
        let mut entry = Pbg3Entry::default();
        for _ in 0..self.entryCount {
            // SAFETY: `entries` is a live queue with `entryCount` items.
            unsafe { (*self.entries).Pop(&mut entry) };
            writer.WriteVarInt(entry.lastWriteTime.dwHighDateTime);
            writer.WriteVarInt(entry.lastWriteTime.dwLowDateTime);
            writer.WriteVarInt(entry.checksum);
            writer.WriteVarInt(entry.dataOffset);
            writer.WriteVarInt(entry.uncompressedSize);
            writer.WriteString(entry.filename.as_ptr());
        }
        writer.SeekToOffset(4);
        writer.WriteVarInt(self.entryCount);
        writer.WriteVarInt(tableOffset);
        writer.SeekToNextByte();
        writer.Close();
        // SAFETY: both pointers came from `Box::into_raw` in `Open`.
        unsafe {
            drop(Box::from_raw(self.writer));
            drop(Box::from_raw(self.entries));
        }
        self.writer = std::ptr::null_mut();
        self.entries = std::ptr::null_mut();
        self.entryCount = 0;
        TRUE
    }

    pub fn Encode(&mut self, input: *mut dyn IPbg3ReaderOps, name: *const c_char) -> BOOL {
        if self.writer.is_null() || input.is_null() || name.is_null() {
            return FALSE;
        }
        // SAFETY: the caller passes a live reader (or NULL, checked above).
        let input_reader = unsafe { &mut *input };
        // SAFETY: `writer` is a live box owned by `self`.
        let writer = unsafe { &mut *self.writer };

        let mut entry = Pbg3Entry::default();
        entry.dataOffset = writer.fileAbstraction.Tell();
        if input_reader.SeekToOffset(0) == FALSE {
            return FALSE;
        }
        if writer.SeekToNextByte() == FALSE {
            return FALSE;
        }
        writer.ResetChecksum();
        self.tree.Reset();

        let mut head: i32 = 1;
        let mut i: i32 = 0;
        while i < LZSS_LOOKAHEAD_MAX as i32 {
            let c = input_reader.ReadByte();
            if c == PBG_EOF {
                break;
            }
            self.tree.window[(head + i) as usize] = c as u8;
            i += 1;
        }
        let mut available = i;
        self.tree.SetRoot(head);
        let mut matchLength: i32 = 0;
        let mut matchPosition: i32 = 0;

        while available > 0 {
            if matchLength > available {
                matchLength = available;
            }
            let consumed: i32;
            if matchLength <= LZSS_BREAKEVEN - 1 {
                consumed = 1;
                writer.WriteBit(TRUE);
                writer.WriteBits(self.tree.window[head as usize] as u32, 8);
            } else {
                writer.WriteBit(FALSE);
                writer.WriteBits(matchPosition as u32, LZSS_OFFSET_BITS as u32);
                writer.WriteBits(
                    (matchLength - LZSS_BREAKEVEN) as u32,
                    LZSS_LENGTH_BITS as u32,
                );
                consumed = matchLength;
            }
            i = 0;
            while i < consumed {
                let old_pos = LZSS_DICTPOS_MOD(head, LZSS_LOOKAHEAD_MAX as i32);
                self.tree.Delete(old_pos);
                let c = input_reader.ReadByte();
                if c == PBG_EOF {
                    available -= 1;
                } else {
                    self.tree.window[old_pos as usize] = c as u8;
                }
                head = LZSS_DICTPOS_MOD(head, 1);
                if available != 0 {
                    matchLength = self.tree.Insert(head, &mut matchPosition);
                }
                i += 1;
            }
        }
        writer.WriteBit(FALSE);
        writer.WriteBits(0, LZSS_OFFSET_BITS as u32);
        if writer.SeekToNextByte() == FALSE {
            return FALSE;
        }
        entry.checksum = writer.GetChecksum();
        entry.uncompressedSize = input_reader.GetSize();
        input_reader.GetLastWriteTime(&mut entry.lastWriteTime);

        // SAFETY: `name` is a NUL-terminated C string; `filename` is 256 bytes.
        unsafe { strcpy_fixed(entry.filename.as_mut_ptr(), name, entry.filename.len()) };
        // SAFETY: `entries` is a live queue owned by `self`.
        unsafe { (*self.entries).Push(&entry) };
        input_reader.SeekToOffset(0);
        self.entryCount += 1;
        TRUE
    }
}

impl Drop for LzEncode {
    fn drop(&mut self) {
        self.Close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pbg3::{MemoryPbg3Reader, Pbg3Archive};
    use std::ffi::CString;
    use std::sync::atomic::{AtomicU32, Ordering};

    static NEXT_FILE: AtomicU32 = AtomicU32::new(0);

    #[test]
    fn encode_decode_round_trip() {
        let name = CString::new("test.bin").unwrap();
        let path = std::env::temp_dir().join(format!(
            "th06_pbg3_roundtrip_{}_{}.pbg3",
            std::process::id(),
            NEXT_FILE.fetch_add(1, Ordering::Relaxed)
        ));
        let path_c = CString::new(path.to_string_lossy().as_bytes()).unwrap();

        // Repeats make the LZSS match path (offset + length) execute.
        let data = b"the quick brown fox jumps over the lazy dog. the quick brown fox jumps over the lazy dog.\0";

        let mut input = MemoryPbg3Reader::new();
        assert_eq!(
            input.Attach(
                data.as_ptr() as *mut std::ffi::c_void,
                data.len() as u32,
                std::ptr::null()
            ),
            TRUE
        );

        let mut encoder = LzEncode::new();
        assert_eq!(encoder.Open(path_c.as_ptr()), TRUE);
        let input_ptr: *mut dyn IPbg3ReaderOps = &mut input;
        assert_eq!(encoder.Encode(input_ptr, name.as_ptr()), TRUE);
        assert_eq!(encoder.Close(), TRUE);

        let mut archive = Pbg3Archive::new();
        assert_eq!(archive.Load(path_c.as_ptr()), TRUE);
        assert_eq!(archive.GetNumFiles(), 1);
        let entry_idx = archive.FindEntry(name.as_ptr());
        assert!(entry_idx >= 0);
        let decoded = archive.ReadDecompressEntry(entry_idx as u32, name.as_ptr());
        assert!(!decoded.is_null());
        // SAFETY: `decoded` was allocated by `zun_malloc` with `data.len()` bytes.
        let decoded_slice = unsafe { std::slice::from_raw_parts(decoded, data.len()) };
        assert_eq!(decoded_slice, data);
        unsafe { crate::pbg3::zun_free(decoded) };
        assert_eq!(archive.Release(), TRUE);

        let _ = std::fs::remove_file(path);
    }
}
