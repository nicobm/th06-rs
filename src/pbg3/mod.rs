//! PBG3 archive reader/writer and LZSS compression.
//!
//! This is a faithful translation of `src/pbg3/*.{hpp,cpp}`. C++ uses
//! implicit vtable pointers and multiple inheritance, which Rust does not
//! have: the vtable slots are omitted, but every field keeps its order and
//! every virtual call is expressed with a trait method of the same name.
//!
//! Win32 file APIs are backed by `std::fs`/`std::io`, and every buffer the
//! C++ passes around as `(void *, DWORD)` is a Rust slice or `Vec<u8>`, so
//! the module is free of `unsafe`.

#![allow(non_snake_case)]

pub mod file_abstraction;
pub mod ipbg3_reader;
pub mod ipbg3_writer;
pub mod lz_encode;
pub mod lzss_tree;
pub mod memory_pbg3_reader;
pub mod pbg3_archive;
pub mod pbg3_entry;
pub mod pbg3_reader;
pub mod pbg3_writer;

pub const PBG_EOF: i32 = -1;

pub use file_abstraction::*;
pub use ipbg3_reader::*;
pub use ipbg3_writer::*;
pub use lz_encode::*;
pub use lzss_tree::*;
pub use memory_pbg3_reader::*;
pub use pbg3_archive::*;
pub use pbg3_entry::*;
pub use pbg3_reader::*;
pub use pbg3_writer::*;

/// Header size used by the `malloc`/`free` stand-ins below. It keeps the
/// layout so `free` does not need an extra size field in the C++ structs.
const ZUN_ALLOC_HEADER: usize = 16;
const ZUN_ALLOC_ALIGN: usize = 8;

/// `malloc(size)`: returns a pointer just past a small bookkeeping header.
pub(crate) fn zun_malloc(size: usize) -> *mut u8 {
    if size == 0 {
        return std::ptr::null_mut();
    }
    let total = match size.checked_add(ZUN_ALLOC_HEADER) {
        Some(v) => v,
        None => return std::ptr::null_mut(),
    };
    // SAFETY: `total` is non-zero and the alignment is a power of two.
    let base = unsafe {
        std::alloc::alloc(std::alloc::Layout::from_size_align_unchecked(
            total,
            ZUN_ALLOC_ALIGN,
        ))
    };
    if base.is_null() {
        return std::ptr::null_mut();
    }
    // SAFETY: `base` points to at least `ZUN_ALLOC_HEADER` writable bytes.
    unsafe {
        (base as *mut usize).write(size);
        (base as *mut usize).add(1).write(ZUN_ALLOC_ALIGN);
        base.add(ZUN_ALLOC_HEADER)
    }
}

/// `free(ptr)`, for pointers returned by [`zun_malloc`].
pub(crate) unsafe fn zun_free(ptr: *mut u8) {
    if ptr.is_null() {
        return;
    }
    // SAFETY: the caller passes a pointer produced by `zun_malloc`; the
    // header immediately before it stores the original size and alignment.
    let base = ptr.sub(ZUN_ALLOC_HEADER);
    let size = (base as *const usize).read();
    let align = (base as *const usize).add(1).read();
    std::alloc::dealloc(
        base,
        std::alloc::Layout::from_size_align_unchecked(size, align),
    );
}
