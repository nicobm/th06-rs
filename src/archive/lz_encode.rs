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
