//! Archive reader/writer and LZSS compression in the Cirno-Labs/th06
//! `archive.cpp` / `bitstream.cpp` / `file.cpp` source order.
//!
//! This is a faithful translation of the archive subsystem. C++ uses implicit
//! vtable pointers and multiple inheritance, which Rust does not have: the
//! vtable slots are omitted, but every field keeps its order and every virtual
//! call is expressed with a trait method of the same name.
//!
//! Win32 file APIs are backed by `std::fs`/`std::io`, and every buffer the
//! C++ passes around as `(void *, DWORD)` is a Rust slice or `Vec<u8>`, so
//! the module is free of `unsafe`.

#![allow(non_snake_case)]

pub mod ipbg3_writer {
//! `pbg3/IPbg3Writer.{hpp,cpp}`
//!
//! Counterpart of `BitStream`. TH06 never writes archives, but the class
//! is kept complete because `LzEncode` uses it.

#![allow(non_snake_case)]

#[cfg(test)]
use crate::compat::FALSE;
use crate::compat::{BOOL, DWORD, TRUE};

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
    /// `Write(void *data, DWORD length)`; `length` is `data.len()`.
    fn Write(&mut self, data: &[u8]) -> BOOL;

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
        
        let mask: u32 = if value < 0x100 {
            self.WriteBits(0, 2);
            0x80
        } else if value < 0x1_0000 {
            self.WriteBits(1, 2);
            0x8000
        } else if value < 0x100_0000 {
            self.WriteBits(2, 2);
            0x80_0000
        } else {
            self.WriteBits(3, 2);
            0x8000_0000
        };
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

    /// Writes `value` up to its first NUL, then the terminating NUL.
    fn WriteString(&mut self, value: &[u8]) -> BOOL {
        for &ch in value.iter().take_while(|&&ch| ch != 0) {
            self.WriteChar(ch);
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
        // BitStream::ReadInt expects.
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
        fn Write(&mut self, _data: &[u8]) -> BOOL {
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

}
pub mod lz_encode {
//! `pbg3/LzEncode.{hpp,cpp}`
//!
//! The LZSS encoder and its FIFO of pending archive entries.

#![allow(non_snake_case)]

use crate::compat::PBG3_MAGIC;
use crate::compat::{BOOL, FALSE, TRUE};
use crate::bitstream::BitStreamOps;
use crate::archive::ipbg3_writer::IPbg3WriterOps;
use crate::archive::lzss_tree::{
    LzssTree, LZSS_BREAKEVEN, LZSS_DICTPOS_MOD, LZSS_LENGTH_BITS, LZSS_LOOKAHEAD_MAX,
    LZSS_OFFSET_BITS,
};
use crate::archive::pbg3_writer::Pbg3Writer;
use crate::archive::{DatArchiveEntry, PBG_EOF};
use std::collections::VecDeque;

/// `LzEncodeQueue`: a FIFO of `DatArchiveEntry`. The C++ hand-rolled singly-linked
/// list is a `VecDeque`; `Push`/`Pop` keep their original names and contract
/// (`Pop` on an empty queue leaves `entry` untouched).
#[derive(Default)]
pub struct LzEncodeQueue {
    nodes: VecDeque<DatArchiveEntry>,
}

impl LzEncodeQueue {
    #[must_use]
    pub fn new() -> Self {
        Self {
            nodes: VecDeque::new(),
        }
    }

    pub fn Push(&mut self, entry: &DatArchiveEntry) {
        self.nodes.push_back(*entry);
    }

    pub fn Pop(&mut self, entry: &mut DatArchiveEntry) {
        if let Some(front) = self.nodes.pop_front() {
            *entry = front;
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }
}

/// `LzEncode`: protected inheritance from `LzssTree` is expressed with the
/// `tree` field in the same first position. The `new`ed writer and queue are
/// owned boxes; `None` is the C++ NULL.
pub struct LzEncode {
    pub tree: LzssTree,
    writer: Option<Box<Pbg3Writer>>,
    entryCount: u32,
    entries: Option<Box<LzEncodeQueue>>,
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
            writer: None,
            entryCount: 0,
            entries: None,
        };
        encode.tree.Reset();
        encode
    }

    pub fn Open(&mut self, path: &str) -> BOOL {
        if self.Close() == FALSE {
            return FALSE;
        }
        let mut writer = Box::new(Pbg3Writer::new());
        if writer.OpenArchive(path) == FALSE {
            return FALSE;
        }
        self.entryCount = 0;
        self.entries = Some(Box::new(LzEncodeQueue::new()));
        writer.WriteInt(PBG3_MAGIC);
        writer.WriteInt(0);
        writer.WriteInt(0);
        writer.WriteChar(0);
        self.writer = Some(writer);
        TRUE
    }

    pub fn Close(&mut self) -> BOOL {
        let Some(writer) = self.writer.as_mut() else {
            return TRUE;
        };
        let Some(entries) = self.entries.as_mut() else {
            return FALSE;
        };
        writer.SeekToNextByte();
        let tableOffset = writer.fileAbstraction.Tell();
        let mut entry = DatArchiveEntry::default();
        for _ in 0..self.entryCount {
            entries.Pop(&mut entry);
            writer.WriteVarInt(entry.lastWriteTime.dwHighDateTime);
            writer.WriteVarInt(entry.lastWriteTime.dwLowDateTime);
            writer.WriteVarInt(entry.checksum);
            writer.WriteVarInt(entry.dataOffset);
            writer.WriteVarInt(entry.uncompressedSize);
            writer.WriteString(&entry.filename);
        }
        writer.SeekToOffset(4);
        writer.WriteVarInt(self.entryCount);
        writer.WriteVarInt(tableOffset);
        writer.SeekToNextByte();
        writer.Close();
        self.writer = None;
        self.entries = None;
        self.entryCount = 0;
        TRUE
    }

    pub fn Encode(&mut self, input_reader: &mut dyn BitStreamOps, name: &str) -> BOOL {
        let (Some(writer), Some(entries)) = (self.writer.as_mut(), self.entries.as_mut()) else {
            return FALSE;
        };

        let mut entry = DatArchiveEntry {
            dataOffset: writer.fileAbstraction.Tell(),
            ..Default::default()
        };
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
            if matchLength < LZSS_BREAKEVEN {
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

        entry.set_filename(name.as_bytes());
        entries.Push(&entry);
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
    use crate::archive::{MemoryPbg3Reader, DatArchive};
    use std::sync::atomic::{AtomicU32, Ordering};

    static NEXT_FILE: AtomicU32 = AtomicU32::new(0);

    #[test]
    fn queue_is_fifo() {
        let mut queue = LzEncodeQueue::new();
        let a = DatArchiveEntry {
            checksum: 1,
            ..Default::default()
        };
        let b = DatArchiveEntry {
            checksum: 2,
            ..Default::default()
        };
        queue.Push(&a);
        queue.Push(&b);
        let mut out = DatArchiveEntry::default();
        queue.Pop(&mut out);
        assert_eq!(out.checksum, 1);
        queue.Pop(&mut out);
        assert_eq!(out.checksum, 2);
        queue.Pop(&mut out);
        assert_eq!(out.checksum, 2);
        assert!(queue.is_empty());
    }

    #[test]
    fn encode_decode_round_trip() {
        let name = "test.bin";
        let path = std::env::temp_dir().join(format!(
            "th06_pbg3_roundtrip_{}_{}.pbg3",
            std::process::id(),
            NEXT_FILE.fetch_add(1, Ordering::Relaxed)
        ));
        let path_str = path.to_string_lossy().into_owned();

        // Repeats make the LZSS match path (offset + length) execute.
        let data = b"the quick brown fox jumps over the lazy dog. the quick brown fox jumps over the lazy dog.\0";

        let mut input = MemoryPbg3Reader::new();
        assert_eq!(input.Attach(data, None), TRUE);

        let mut encoder = LzEncode::new();
        assert_eq!(encoder.Open(&path_str), TRUE);
        assert_eq!(encoder.Encode(&mut input, name), TRUE);
        assert_eq!(encoder.Close(), TRUE);

        let mut archive = DatArchive::new();
        assert_eq!(archive.Load(&path_str), TRUE);
        assert_eq!(archive.GetNumFiles(), 1);
        assert_eq!(archive.GetFileID(0).map(|id| id.to_bytes()), Some(name.as_bytes()));
        let entry_idx = archive.FindEntry(name);
        assert!(entry_idx >= 0);
        let decoded = archive.ReadDecompressEntry(entry_idx as u32, name);
        assert_eq!(decoded.as_deref(), Some(&data[..]));
        assert_eq!(archive.Release(), TRUE);

        let _ = std::fs::remove_file(path);
    }
}

}
pub mod lzss_tree {
//! `pbg3/LzssTree.hpp` (implemented in `LzEncode.cpp`)
//!
//! The LZSS binary search tree. Field order and array sizes are identical
//! to the C++ (`0x2000` window bytes plus `0x2001` nodes).

#![allow(non_snake_case)]

pub const LZSS_OFFSET_BITS: usize = 13;
pub const LZSS_LENGTH_BITS: usize = 4;
pub const LZSS_DICTSIZE: usize = 1 << LZSS_OFFSET_BITS;
pub const LZSS_BREAKEVEN: i32 = 3;
pub const LZSS_LOOKAHEAD_MAX: usize = (1 << LZSS_LENGTH_BITS) + LZSS_BREAKEVEN as usize - 1;
pub const LZSS_DICTSIZE_MASK: i32 = (LZSS_DICTSIZE - 1) as i32;

#[must_use]
pub const fn LZSS_DICTPOS_MOD(pos: i32, amount: i32) -> i32 {
    (pos + amount) & LZSS_DICTSIZE_MASK
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Node {
    pub parent: i32,
    pub left: i32,
    pub right: i32,
}

#[repr(C)]
pub struct LzssTree {
    pub window: [u8; LZSS_DICTSIZE],
    pub nodes: [Node; LZSS_DICTSIZE + 1],
}

impl Default for LzssTree {
    fn default() -> Self {
        Self::new()
    }
}

impl LzssTree {
    #[must_use]
    pub fn new() -> Self {
        // SAFETY: `Node` is a plain-old-data struct and `i32` arrays need no
        // drop; allocating this large struct on the heap avoids a big stack
        // frame in debug builds while keeping the same layout.
        let mut tree = Box::new(Self {
            window: [0; LZSS_DICTSIZE],
            nodes: [Node {
                parent: 0,
                left: 0,
                right: 0,
            }; LZSS_DICTSIZE + 1],
        });
        tree.Reset();
        *tree
    }

    pub fn SetRoot(&mut self, position: i32) {
        self.nodes[LZSS_DICTSIZE].right = position;
        self.nodes[position as usize].parent = LZSS_DICTSIZE as i32;
        self.nodes[position as usize].right = 0;
        self.nodes[position as usize].left = 0;
    }

    pub fn Reset(&mut self) {
        self.window.fill(0);
        for node in self.nodes.iter_mut() {
            node.parent = 0;
            node.left = 0;
            node.right = 0;
        }
    }

    pub fn Insert(&mut self, position: i32, matchPosition: &mut i32) -> i32 {
        let mut length: i32;
        let mut candidate: i32;
        let mut difference: i32 = 0;
        let mut best: i32;

        if position == 0 {
            return 0;
        }
        candidate = self.nodes[LZSS_DICTSIZE].right;
        best = 0;
        loop {
            length = 0;
            while length < LZSS_LOOKAHEAD_MAX as i32 {
                difference = (self.window[LZSS_DICTPOS_MOD(position, length) as usize] as i32)
                    - (self.window[LZSS_DICTPOS_MOD(candidate, length) as usize] as i32);
                if difference != 0 {
                    break;
                }
                length += 1;
            }
            if length >= best {
                best = length;
                *matchPosition = candidate;
                if best >= LZSS_LOOKAHEAD_MAX as i32 {
                    self.Replace(candidate, position);
                    return best;
                }
            }
            // The original takes a pointer to either `right` or `left`; read
            // the value here so the mutable borrow ends before we touch the
            // other fields of `self`.
            let next_value = if difference >= 0 {
                self.nodes[candidate as usize].right
            } else {
                self.nodes[candidate as usize].left
            };
            if next_value == 0 {
                if difference >= 0 {
                    self.nodes[candidate as usize].right = position;
                } else {
                    self.nodes[candidate as usize].left = position;
                }
                self.nodes[position as usize].parent = candidate;
                self.nodes[position as usize].right = 0;
                self.nodes[position as usize].left = 0;
                return best;
            }
            candidate = next_value;
        }
    }

    pub fn Delete(&mut self, position: i32) {
        if self.nodes[position as usize].parent == 0 {
            return;
        }
        if self.nodes[position as usize].right == 0 {
            let left = self.nodes[position as usize].left;
            self.Contract(position, left);
        } else if self.nodes[position as usize].left == 0 {
            let right = self.nodes[position as usize].right;
            self.Contract(position, right);
        } else {
            let replacement = self.FindPredecessor(position);
            self.Delete(replacement);
            self.Replace(position, replacement);
        }
    }

    fn Contract(&mut self, oldPosition: i32, newPosition: i32) {
        let parent = self.nodes[oldPosition as usize].parent;
        self.nodes[newPosition as usize].parent = parent;
        if self.nodes[parent as usize].right == oldPosition {
            self.nodes[parent as usize].right = newPosition;
        } else {
            self.nodes[parent as usize].left = newPosition;
        }
        self.nodes[oldPosition as usize].parent = 0;
    }

    fn Replace(&mut self, oldPosition: i32, newPosition: i32) {
        let parent = self.nodes[oldPosition as usize].parent;
        if self.nodes[parent as usize].left == oldPosition {
            self.nodes[parent as usize].left = newPosition;
        } else {
            self.nodes[parent as usize].right = newPosition;
        }
        let old = self.nodes[oldPosition as usize];
        self.nodes[newPosition as usize] = old;
        let left = self.nodes[newPosition as usize].left;
        let right = self.nodes[newPosition as usize].right;
        self.nodes[left as usize].parent = newPosition;
        self.nodes[right as usize].parent = newPosition;
        self.nodes[oldPosition as usize].parent = 0;
    }

    fn FindPredecessor(&self, position: i32) -> i32 {
        let mut next = self.nodes[position as usize].left;
        while self.nodes[next as usize].right != 0 {
            next = self.nodes[next as usize].right;
        }
        next
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dictpos_wraps_at_mask() {
        assert_eq!(LZSS_DICTPOS_MOD(0, LZSS_DICTSIZE as i32), 0);
        assert_eq!(LZSS_DICTPOS_MOD(LZSS_DICTSIZE as i32 - 1, 1), 0);
        assert_eq!(LZSS_LOOKAHEAD_MAX, 18);
    }

    #[test]
    fn insert_root_and_find_match() {
        let mut tree = LzssTree::new();
        tree.SetRoot(1);
        let mut match_position = 0;
        let best = tree.Insert(1, &mut match_position);
        // The root candidate is the position itself, and the window is all
        // zeroes, so the full lookahead matches.
        assert_eq!(best, LZSS_LOOKAHEAD_MAX as i32);
        assert_eq!(match_position, 1);
    }
}

}
pub mod memory_pbg3_reader {
//! `pbg3/MemoryPbg3Reader.{hpp,cpp}`

#![allow(non_snake_case)]

use crate::compat::{BOOL, DWORD, FALSE, FILETIME, TRUE};
use crate::file::now_as_file_time;
use crate::bitstream::BitStreamOps;
use crate::archive::{BitStream, PBG_EOF};

pub struct MemoryPbg3Reader {
    /// C++ base class `BitStream`.
    pub reader: BitStream,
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
            reader: BitStream::new(),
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

impl BitStreamOps for MemoryPbg3Reader {
    fn reader_base(&self) -> &BitStream {
        &self.reader
    }
    fn reader_base_mut(&mut self) -> &mut BitStream {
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

}
pub mod pbg3_archive {
//! `pbg3/DatArchive.{hpp,cpp}`
//!
//! Archive header parsing, entry lookup and the LZSS decompressor. The
//! decompressor keeps the original `DEC_*` macro logic, expressed as small
//! helpers over a byte cursor so the bit-level control flow stays visible.
//! Buffers are `Vec<u8>` instead of `malloc`ed pointers, so a corrupt archive
//! can only produce `None`, never an out-of-bounds access.

#![allow(non_snake_case)]

use crate::compat::{BOOL, FALSE, PBG3_MAGIC, TRUE};
use crate::bitstream::BitStreamOps;
use crate::filebitstream::FileBitStream;
use crate::archive::DatArchiveEntry;
use std::ffi::CStr;

const LZSS_DICTSIZE: usize = 0x2000;
const LZSS_DICTSIZE_MASK: u32 = 0x1fff;
const LZSS_MIN_MATCH: i32 = 3;

pub struct DatArchive {
    /// `BitStream *reader`; a boxed trait object stands in for the vtable.
    reader: Option<Box<dyn BitStreamOps>>,
    numOfEntries: u32,
    fileTableOffset: u32,
    /// `DatArchiveEntry *entries`; empty is the C++ `NULL`.
    entries: Vec<DatArchiveEntry>,
}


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
        let mut reader = Box::new(FileBitStream::new());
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
            let mut entry = DatArchiveEntry::default();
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

    fn entry(&self, entryIdx: u32) -> Option<&DatArchiveEntry> {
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
        assert_eq!(std::mem::size_of::<DatArchiveEntry>(), 0x114);
    }
}

}
pub mod pbg3_entry {
//! `pbg3/DatArchiveEntry.hpp`

#![allow(non_snake_case)]

use crate::compat::FILETIME;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct DatArchiveEntry {
    pub lastWriteTime: FILETIME,
    pub uncompressedSize: u32,
    pub dataOffset: u32,
    pub checksum: u32,
    /// C++ `char filename[256]`, NUL-terminated.
    pub filename: [u8; 256],
}

impl DatArchiveEntry {
    /// The filename up to its terminating NUL.
    #[must_use]
    pub fn filename_bytes(&self) -> &[u8] {
        crate::file::until_nul(&self.filename)
    }

    /// `strcpy(filename, name)`, capped so the field always stays
    /// NUL-terminated (the original `strcpy` is unbounded).
    pub fn set_filename(&mut self, name: &[u8]) {
        let name = crate::file::until_nul(name);
        let len = name.len().min(self.filename.len() - 1);
        self.filename[..len].copy_from_slice(&name[..len]);
        self.filename[len..].fill(0);
    }
}

impl Default for DatArchiveEntry {
    fn default() -> Self {
        Self {
            lastWriteTime: FILETIME::default(),
            uncompressedSize: 0,
            dataOffset: 0,
            checksum: 0,
            filename: [0; 256],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::size_of;

    #[test]
    fn entry_layout_matches_cpp() {
        assert_eq!(size_of::<DatArchiveEntry>(), 0x114);
    }
}

}
pub mod pbg3_writer {
//! `pbg3/Pbg3Writer.{hpp,cpp}`

#![allow(non_snake_case)]

use crate::compat::{BOOL, DWORD, FALSE, FILE_BEGIN, TRUE};
use crate::file::File;
use crate::archive::ipbg3_writer::IPbg3WriterOps;
use crate::archive::{IPbg3Writer, PBG_EOF};

pub struct Pbg3Writer {
    /// C++ base class `IPbg3Writer`.
    pub writer: IPbg3Writer,
    /// C++ base class `File`.
    pub fileAbstraction: File,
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
            fileAbstraction: File::new(),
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

}

pub const PBG_EOF: i32 = -1;

pub use crate::bitstream as ipbg3_reader;
pub use crate::bitstream::*;
pub use crate::file as file_abstraction;
pub use crate::file::*;
pub use crate::filebitstream as pbg3_reader;
pub use crate::filebitstream::*;
pub use ipbg3_writer::*;
pub use lz_encode::*;
pub use lzss_tree::*;
pub use memory_pbg3_reader::*;
pub use pbg3_archive::*;
pub use pbg3_entry::*;
pub use pbg3_writer::*;
