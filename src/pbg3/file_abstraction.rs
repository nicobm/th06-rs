//! `pbg3/FileAbstraction.{hpp,cpp}`
//!
//! The Win32 calls used by the original are reimplemented here with
//! `std::fs`/`std::io`. `HANDLE` is a boxed [`FileHandle`], which keeps the
//! public signatures (including `*mut c_void`) unchanged.

#![allow(non_snake_case)]

use crate::compat::{
    c_void, BOOL, CREATE_ALWAYS, DWORD, FALSE, FILETIME, FILE_BEGIN, FILE_CURRENT, FILE_END,
    GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE, LPFILETIME, LPSTR, OPEN_EXISTING,
    TRUE,
};
use crate::pbg3::{zun_malloc, PBG_EOF};
use std::ffi::CStr;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::PathBuf;

/// `OPEN_ALWAYS` is used by the C++ source but was not added to `compat`.
pub const OPEN_ALWAYS: DWORD = 4;

/// The object hidden behind a `HANDLE`.
struct FileHandle {
    file: File,
}

/// Stand-in for `CreateFileA`. All flags except the access mode and the
/// creation disposition are irrelevant for this single-threaded port.
pub(crate) fn CreateFile(
    filename: *const std::ffi::c_char,
    access: DWORD,
    _share_mode: DWORD,
    creation_disposition: DWORD,
) -> HANDLE {
    if filename.is_null() {
        return INVALID_HANDLE_VALUE;
    }
    // SAFETY: callers pass a NUL-terminated path string (from argv or a C++ literal).
    let cstr = unsafe { CStr::from_ptr(filename) };
    let path = PathBuf::from(cstr.to_string_lossy().into_owned());

    let mut options = OpenOptions::new();
    if access & GENERIC_READ != 0 {
        options.read(true);
    }
    if access & GENERIC_WRITE != 0 {
        options.write(true);
    }
    match creation_disposition {
        CREATE_ALWAYS => {
            options.create(true).truncate(true);
        }
        OPEN_ALWAYS => {
            options.create(true);
        }
        _ => {}
    }

    match options.open(path) {
        Ok(file) => Box::into_raw(Box::new(FileHandle { file })) as HANDLE,
        Err(_) => INVALID_HANDLE_VALUE,
    }
}

/// Stand-in for `DeleteFileA`; a failed delete is ignored, as in the C++.
pub(crate) fn DeleteFile(filename: *const std::ffi::c_char) -> BOOL {
    if filename.is_null() {
        return FALSE;
    }
    // SAFETY: callers pass a NUL-terminated path string.
    let path = PathBuf::from(
        unsafe { CStr::from_ptr(filename) }
            .to_string_lossy()
            .into_owned(),
    );
    if std::fs::remove_file(path).is_ok() {
        TRUE
    } else {
        FALSE
    }
}

pub(crate) fn CloseHandle(handle: HANDLE) -> BOOL {
    if handle == INVALID_HANDLE_VALUE || handle.is_null() {
        return FALSE;
    }
    // SAFETY: the handle comes from `CreateFile` in this module and is never
    // reused after being closed.
    drop(unsafe { Box::from_raw(handle as *mut FileHandle) });
    TRUE
}

pub(crate) fn ReadFile(
    handle: HANDLE,
    data: *mut c_void,
    data_len: DWORD,
    num_bytes_read: *mut DWORD,
) -> BOOL {
    if handle == INVALID_HANDLE_VALUE || handle.is_null() || num_bytes_read.is_null() {
        return FALSE;
    }
    // SAFETY: `handle` is a live boxed `FileHandle` created by `CreateFile`.
    let file_handle = unsafe { &mut *(handle as *mut FileHandle) };
    if data.is_null() && data_len != 0 {
        return FALSE;
    }
    // SAFETY: the caller owns `data_len` writable bytes at `data`.
    let buffer = unsafe { std::slice::from_raw_parts_mut(data as *mut u8, data_len as usize) };
    match file_handle.file.read(buffer) {
        Ok(count) => {
            // SAFETY: `num_bytes_read` is a valid output pointer from the caller.
            unsafe { *num_bytes_read = count as DWORD };
            TRUE
        }
        Err(_) => FALSE,
    }
}

pub(crate) fn WriteFile(
    handle: HANDLE,
    data: *const c_void,
    data_len: DWORD,
    out_written: *mut DWORD,
) -> BOOL {
    if handle == INVALID_HANDLE_VALUE || handle.is_null() || out_written.is_null() {
        return FALSE;
    }
    // SAFETY: `handle` is a live boxed `FileHandle` created by `CreateFile`.
    let file_handle = unsafe { &mut *(handle as *mut FileHandle) };
    if data.is_null() && data_len != 0 {
        return FALSE;
    }
    // SAFETY: the caller owns `data_len` readable bytes at `data`.
    let buffer = unsafe { std::slice::from_raw_parts(data as *const u8, data_len as usize) };
    match file_handle.file.write(buffer) {
        Ok(count) => {
            // SAFETY: `out_written` is a valid output pointer from the caller.
            unsafe { *out_written = count as DWORD };
            TRUE
        }
        Err(_) => FALSE,
    }
}

/// Simplified `SetFilePointer`: the C++ callers always pass a NULL
/// `distance_high`, so only the low 32-bit distance is represented.
pub(crate) fn SetFilePointer(handle: HANDLE, amount: DWORD, seek_from: DWORD) -> DWORD {
    if handle == INVALID_HANDLE_VALUE || handle.is_null() {
        return DWORD::MAX;
    }
    // SAFETY: `handle` is a live boxed `FileHandle` created by `CreateFile`.
    let file_handle = unsafe { &mut *(handle as *mut FileHandle) };
    let seek = match seek_from {
        FILE_BEGIN => SeekFrom::Start(amount as u64),
        FILE_CURRENT => SeekFrom::Current(amount as i32 as i64),
        FILE_END => SeekFrom::End(amount as i32 as i64),
        _ => return DWORD::MAX,
    };
    match file_handle.file.seek(seek) {
        Ok(position) => position as DWORD,
        Err(_) => DWORD::MAX,
    }
}

pub(crate) fn GetFileSize(handle: HANDLE) -> DWORD {
    if handle == INVALID_HANDLE_VALUE || handle.is_null() {
        return DWORD::MAX;
    }
    // SAFETY: `handle` is a live boxed `FileHandle` created by `CreateFile`.
    let file_handle = unsafe { &*(handle as *const FileHandle) };
    match file_handle.file.metadata() {
        Ok(metadata) => metadata.len() as DWORD,
        Err(_) => DWORD::MAX,
    }
}

/// Simplified `GetFileTime` (only the last-write time is ever requested).
pub(crate) fn GetFileTime(handle: HANDLE, last_write_time: LPFILETIME) -> BOOL {
    if handle == INVALID_HANDLE_VALUE || handle.is_null() || last_write_time.is_null() {
        return FALSE;
    }
    // SAFETY: `handle` is a live boxed `FileHandle` created by `CreateFile`.
    let file_handle = unsafe { &*(handle as *const FileHandle) };
    let metadata = match file_handle.file.metadata() {
        Ok(metadata) => metadata,
        Err(_) => return FALSE,
    };
    let modified = match metadata.modified() {
        Ok(time) => time,
        Err(_) => return FALSE,
    };
    let ticks_since_unix = match modified.duration_since(std::time::UNIX_EPOCH) {
        Ok(duration) => duration.as_secs() * 10_000_000 + duration.subsec_nanos() as u64 / 100,
        Err(_) => 0,
    };
    // 116444736000000000 * 100ns between 1601-01-01 and 1970-01-01.
    let file_time = ticks_since_unix.wrapping_add(116_444_736_000_000_000);
    // SAFETY: `last_write_time` is a valid output pointer from the caller.
    unsafe {
        (*last_write_time).dwLowDateTime = file_time as DWORD;
        (*last_write_time).dwHighDateTime = (file_time >> 32) as DWORD;
    }
    TRUE
}

/// `SYSTEMTIME` + `SystemTimeToFileTime` stand-in used by `Pbg3Reader`.
pub(crate) fn now_as_file_time() -> FILETIME {
    let ticks_since_unix = match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
    {
        Ok(duration) => duration.as_secs() * 10_000_000 + duration.subsec_nanos() as u64 / 100,
        Err(_) => 0,
    };
    let file_time = ticks_since_unix.wrapping_add(116_444_736_000_000_000);
    FILETIME {
        dwLowDateTime: file_time as DWORD,
        dwHighDateTime: (file_time >> 32) as DWORD,
    }
}

#[repr(C)]
pub struct FileAbstraction {
    pub handle: HANDLE,
    access: DWORD,
}

impl Default for FileAbstraction {
    fn default() -> Self {
        Self::new()
    }
}

impl FileAbstraction {
    pub fn new() -> Self {
        Self {
            handle: INVALID_HANDLE_VALUE,
            access: 0,
        }
    }

    pub fn Open(&mut self, filename: *const std::ffi::c_char, mode: LPSTR) -> BOOL {
        let mut is_append_mode = FALSE;
        let mut creation_disposition: DWORD = 0;
        let mut idx = 0usize;

        // SAFETY: `mode` must point at a NUL-terminated mode string.
        loop {
            let ch = unsafe { *mode.add(idx) };
            if ch == 0 {
                break;
            }
            if ch == b'r' as std::ffi::c_char {
                self.access = GENERIC_READ;
                creation_disposition = OPEN_EXISTING;
                break;
            }
            if ch == b'w' as std::ffi::c_char {
                DeleteFile(filename);
                self.access = GENERIC_WRITE;
                creation_disposition = CREATE_ALWAYS;
                break;
            }
            if ch == b'a' as std::ffi::c_char {
                is_append_mode = TRUE;
                self.access = GENERIC_WRITE;
                creation_disposition = OPEN_ALWAYS;
                break;
            }
            idx += 1;
        }

        // SAFETY: same NUL-terminated string as the loop above.
        if unsafe { *mode.add(idx) } == 0 {
            return FALSE;
        }

        self.handle = CreateFile(filename, self.access, 1, creation_disposition);
        if self.handle == INVALID_HANDLE_VALUE {
            return FALSE;
        }
        if is_append_mode != FALSE {
            SetFilePointer(self.handle, 0, FILE_END);
        }
        TRUE
    }

    pub fn Close(&mut self) {
        if self.handle != INVALID_HANDLE_VALUE {
            CloseHandle(self.handle);
            self.handle = INVALID_HANDLE_VALUE;
            self.access = 0;
        }
    }

    pub fn Read(&self, data: *mut c_void, data_len: DWORD, num_bytes_read: *mut DWORD) -> BOOL {
        if self.access != GENERIC_READ {
            return FALSE;
        }
        ReadFile(self.handle, data, data_len, num_bytes_read)
    }

    pub fn Write(&self, data: *const c_void, data_len: DWORD, out_written: *mut DWORD) -> BOOL {
        if self.access != GENERIC_WRITE {
            return FALSE;
        }
        WriteFile(self.handle, data, data_len, out_written)
    }

    pub fn ReadByte(&self) -> i32 {
        let mut data = 0u8;
        let mut out_bytes_read: DWORD = 0;
        // SAFETY: `&mut data` is one writable byte.
        if self.Read(&mut data as *mut u8 as *mut c_void, 1, &mut out_bytes_read) == FALSE {
            return PBG_EOF;
        }
        if out_bytes_read == 0 {
            PBG_EOF
        } else {
            data as i32
        }
    }

    pub fn WriteByte(&self, b: i32) -> i32 {
        let out_byte = b as u8;
        let mut out_bytes_written: DWORD = 0;
        // SAFETY: `&out_byte` is one readable byte.
        if self.Write(
            &out_byte as *const u8 as *const c_void,
            1,
            &mut out_bytes_written,
        ) == FALSE
        {
            return PBG_EOF;
        }
        if out_bytes_written == 0 {
            PBG_EOF
        } else {
            b
        }
    }

    pub fn Seek(&self, amount: DWORD, seek_from: DWORD) -> BOOL {
        if self.handle == INVALID_HANDLE_VALUE {
            return FALSE;
        }
        SetFilePointer(self.handle, amount, seek_from);
        TRUE
    }

    pub fn Tell(&self) -> DWORD {
        if self.handle == INVALID_HANDLE_VALUE {
            return 0;
        }
        SetFilePointer(self.handle, 0, FILE_CURRENT)
    }

    pub fn GetSize(&self) -> DWORD {
        if self.handle == INVALID_HANDLE_VALUE {
            return 0;
        }
        GetFileSize(self.handle)
    }

    pub fn WriteString(&self, buffer: *mut c_void) -> BOOL {
        if self.access != GENERIC_WRITE {
            return FALSE;
        }
        let length = if buffer.is_null() {
            return FALSE;
        } else {
            // SAFETY: the caller supplies a NUL-terminated string buffer.
            unsafe { CStr::from_ptr(buffer as *const std::ffi::c_char) }
                .to_bytes()
                .len() as DWORD
        };
        let mut temp: DWORD = 0;
        self.Write(buffer, length, &mut temp)
    }

    pub fn ReadWholeFile(&mut self, max_size: DWORD) -> *mut c_void {
        if self.access != GENERIC_READ {
            return std::ptr::null_mut();
        }
        let data_len = self.GetSize();
        if data_len > max_size {
            return std::ptr::null_mut();
        }
        let data = zun_malloc(data_len as usize);
        if data.is_null() {
            return std::ptr::null_mut();
        }
        // LocalAlloc(LPTR, ...) zeroes the allocation.
        // SAFETY: `data` holds at least `data_len` bytes from `zun_malloc`.
        unsafe { std::ptr::write_bytes(data, 0, data_len as usize) };

        let old_location = self.Tell();
        // The original seeks to `oldLocation` (not 0); the bug is preserved.
        if self.Seek(old_location, FILE_BEGIN) == FALSE {
            // The original returns NULL here and leaks the allocation.
            return std::ptr::null_mut();
        }
        let mut out_data_len: DWORD = 0;
        // SAFETY: `data` has `data_len` writable bytes; `data` is a valid LPVOID.
        if self.Read(data as *mut c_void, data_len, &mut out_data_len) == FALSE {
            unsafe { crate::pbg3::zun_free(data) };
            return std::ptr::null_mut();
        }
        self.Seek(old_location, FILE_BEGIN);
        data as *mut c_void
    }
}

impl Drop for FileAbstraction {
    fn drop(&mut self) {
        self.Close();
    }
}
