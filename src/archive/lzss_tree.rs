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
