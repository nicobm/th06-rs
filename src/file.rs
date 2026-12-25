//! `pbg3/File.{hpp,cpp}`
//!
//! The Win32 calls used by the original (`CreateFileA`, `ReadFile`,
//! `WriteFile`, `SetFilePointer`, `GetFileSize`, `GetFileTime`) are expressed
//! directly with `std::fs::File`. The C++ `HANDLE` member becomes an
//! `Option<File>`: `None` plays the role of `INVALID_HANDLE_VALUE`, so no raw
//! handle has to be smuggled through a pointer.

#![allow(non_snake_case)]

use crate::common::{
    BOOL, CREATE_ALWAYS, DWORD, FALSE, FILETIME, FILE_BEGIN, FILE_CURRENT, FILE_END, GENERIC_READ,
    GENERIC_WRITE, OPEN_EXISTING, TRUE,
};
use crate::archive::PBG_EOF;
use std::fs::{File as StdFile, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::time::SystemTime;

/// `OPEN_ALWAYS` is used by the C++ source but was not added to `common`.
pub const OPEN_ALWAYS: DWORD = 4;

/// 100ns ticks between 1601-01-01 (FILETIME epoch) and 1970-01-01.
const FILETIME_UNIX_EPOCH_OFFSET: u64 = 116_444_736_000_000_000;

/// Converts a `SystemTime` into a Win32 `FILETIME`.
pub(crate) fn system_time_to_file_time(time: SystemTime) -> FILETIME {
    let ticks_since_unix = match time.duration_since(std::time::UNIX_EPOCH) {
        Ok(duration) => duration.as_secs() * 10_000_000 + u64::from(duration.subsec_nanos()) / 100,
        Err(_) => 0,
    };
    let file_time = ticks_since_unix.wrapping_add(FILETIME_UNIX_EPOCH_OFFSET);
    FILETIME {
        dwLowDateTime: file_time as DWORD,
        dwHighDateTime: (file_time >> 32) as DWORD,
    }
}

/// `GetSystemTime` + `SystemTimeToFileTime` stand-in used by `FileBitStream`.
pub(crate) fn now_as_file_time() -> FILETIME {
    system_time_to_file_time(SystemTime::now())
}

/// Returns the bytes of `bytes` up to (not including) the first NUL.
#[must_use]
pub(crate) fn until_nul(bytes: &[u8]) -> &[u8] {
    match bytes.iter().position(|&b| b == 0) {
        Some(len) => &bytes[..len],
        None => bytes,
    }
}

#[derive(Debug, Default)]
pub struct File {
    /// C++ `HANDLE handle`; `None` is `INVALID_HANDLE_VALUE`.
    file: Option<StdFile>,
    access: DWORD,
}

impl File {
    #[must_use]
    pub fn new() -> Self {
        Self {
            file: None,
            access: 0,
        }
    }

    /// `handle != INVALID_HANDLE_VALUE`.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.file.is_some()
    }

    /// `CreateFileA` with the access mode and creation disposition the C++
    /// code uses; every other flag is irrelevant on Linux.
    fn create_file(filename: &str, access: DWORD, creation_disposition: DWORD) -> Option<StdFile> {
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
        options.open(filename).ok()
    }

    /// `fopen`-style open: the first of `r`, `w` or `a` in `mode` selects the
    /// access mode, exactly like the C++ scan loop.
    pub fn Open(&mut self, filename: &str, mode: &str) -> BOOL {
        self.Close();
        let mut is_append_mode = false;
        let mut creation_disposition: DWORD = 0;
        let mut found = false;

        for ch in mode.bytes() {
            match ch {
                b'r' => {
                    self.access = GENERIC_READ;
                    creation_disposition = OPEN_EXISTING;
                }
                b'w' => {
                    // `DeleteFileA`; a failed delete is ignored, as in the C++.
                    let _ = std::fs::remove_file(filename);
                    self.access = GENERIC_WRITE;
                    creation_disposition = CREATE_ALWAYS;
                }
                b'a' => {
                    is_append_mode = true;
                    self.access = GENERIC_WRITE;
                    creation_disposition = OPEN_ALWAYS;
                }
                _ => continue,
            }
            found = true;
            break;
        }
        if !found {
            return FALSE;
        }

        self.file = Self::create_file(filename, self.access, creation_disposition);
        if self.file.is_none() {
            return FALSE;
        }
        if is_append_mode {
            self.Seek(0, FILE_END);
        }
        TRUE
    }

    pub fn Close(&mut self) {
        if self.file.take().is_some() {
            self.access = 0;
        }
    }

    /// `ReadFile`: fills as much of `data` as possible and reports the count.
    pub fn Read(&self, data: &mut [u8], num_bytes_read: &mut DWORD) -> BOOL {
        if self.access != GENERIC_READ {
            return FALSE;
        }
        let Some(mut file) = self.file.as_ref() else {
            return FALSE;
        };
        match file.read(data) {
            Ok(count) => {
                *num_bytes_read = count as DWORD;
                TRUE
            }
            Err(_) => FALSE,
        }
    }

    /// `WriteFile`.
    pub fn Write(&self, data: &[u8], out_written: &mut DWORD) -> BOOL {
        if self.access != GENERIC_WRITE {
            return FALSE;
        }
        let Some(mut file) = self.file.as_ref() else {
            return FALSE;
        };
        match file.write(data) {
            Ok(count) => {
                *out_written = count as DWORD;
                TRUE
            }
            Err(_) => FALSE,
        }
    }

    pub fn ReadByte(&self) -> i32 {
        let mut data = [0u8; 1];
        let mut out_bytes_read: DWORD = 0;
        if self.Read(&mut data, &mut out_bytes_read) == FALSE {
            return PBG_EOF;
        }
        if out_bytes_read == 0 {
            PBG_EOF
        } else {
            i32::from(data[0])
        }
    }

    pub fn WriteByte(&self, b: i32) -> i32 {
        let out_byte = [b as u8];
        let mut out_bytes_written: DWORD = 0;
        if self.Write(&out_byte, &mut out_bytes_written) == FALSE {
            return PBG_EOF;
        }
        if out_bytes_written == 0 {
            PBG_EOF
        } else {
            b
        }
    }

    /// Simplified `SetFilePointer`: the C++ callers always pass a NULL
    /// `distance_high`, so only the low 32-bit distance is represented.
    /// Returns the new position, or `DWORD::MAX` on failure.
    fn set_file_pointer(&self, amount: DWORD, seek_from: DWORD) -> DWORD {
        let Some(mut file) = self.file.as_ref() else {
            return DWORD::MAX;
        };
        let seek = match seek_from {
            FILE_BEGIN => SeekFrom::Start(u64::from(amount)),
            FILE_CURRENT => SeekFrom::Current(i64::from(amount as i32)),
            FILE_END => SeekFrom::End(i64::from(amount as i32)),
            _ => return DWORD::MAX,
        };
        match file.seek(seek) {
            Ok(position) => position as DWORD,
            Err(_) => DWORD::MAX,
        }
    }

    pub fn Seek(&self, amount: DWORD, seek_from: DWORD) -> BOOL {
        if self.file.is_none() {
            return FALSE;
        }
        self.set_file_pointer(amount, seek_from);
        TRUE
    }

    pub fn Tell(&self) -> DWORD {
        if self.file.is_none() {
            return 0;
        }
        self.set_file_pointer(0, FILE_CURRENT)
    }

    /// `GetFileSize` (the C++ wrapper returns 0 for a closed file).
    pub fn GetSize(&self) -> DWORD {
        match self.file.as_ref() {
            None => 0,
            Some(file) => match file.metadata() {
                Ok(metadata) => metadata.len() as DWORD,
                Err(_) => DWORD::MAX,
            },
        }
    }

    /// `GetFileTime(handle, NULL, NULL, lastWriteTime)`.
    pub fn GetLastWriteTime(&self, last_write_time: &mut FILETIME) -> BOOL {
        let Some(file) = self.file.as_ref() else {
            return FALSE;
        };
        match file.metadata().and_then(|metadata| metadata.modified()) {
            Ok(time) => {
                *last_write_time = system_time_to_file_time(time);
                TRUE
            }
            Err(_) => FALSE,
        }
    }

    /// Writes `buffer` up to its first NUL (the C++ uses `strlen`).
    pub fn WriteString(&self, buffer: &[u8]) -> BOOL {
        if self.access != GENERIC_WRITE {
            return FALSE;
        }
        let mut temp: DWORD = 0;
        self.Write(until_nul(buffer), &mut temp)
    }

    /// Reads the whole file into a zero-initialized buffer (`LocalAlloc(LPTR)`).
    pub fn ReadWholeFile(&mut self, max_size: DWORD) -> Option<Vec<u8>> {
        if self.access != GENERIC_READ {
            return None;
        }
        let data_len = self.GetSize();
        if data_len > max_size {
            return None;
        }
        let mut data = vec![0u8; data_len as usize];

        let old_location = self.Tell();
        // The original seeks to `oldLocation` (not 0); the bug is preserved.
        if self.Seek(old_location, FILE_BEGIN) == FALSE {
            return None;
        }
        let mut out_data_len: DWORD = 0;
        if self.Read(&mut data, &mut out_data_len) == FALSE {
            return None;
        }
        self.Seek(old_location, FILE_BEGIN);
        Some(data)
    }
}

impl Drop for File {
    fn drop(&mut self) {
        self.Close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(tag: &str) -> String {
        std::env::temp_dir()
            .join(format!("th06_fa_{tag}_{}", std::process::id()))
            .to_string_lossy()
            .into_owned()
    }

    #[test]
    fn write_then_read_back() {
        let path = temp_path("rw");
        let mut writer = File::new();
        assert_eq!(writer.Open(&path, "wb"), TRUE);
        assert_eq!(writer.WriteString(b"hello\0ignored"), TRUE);
        assert_eq!(writer.WriteByte(i32::from(b'!')), i32::from(b'!'));
        // Reading from a write-only file fails like the C++ access check.
        assert_eq!(writer.ReadByte(), PBG_EOF);
        writer.Close();
        assert!(!writer.is_open());

        let mut reader = File::new();
        assert_eq!(reader.Open(&path, "rb"), TRUE);
        assert_eq!(reader.GetSize(), 6);
        let mut time = FILETIME::default();
        assert_eq!(reader.GetLastWriteTime(&mut time), TRUE);
        assert_eq!(reader.ReadWholeFile(1024).as_deref(), Some(&b"hello!"[..]));
        assert_eq!(reader.ReadWholeFile(2), None);
        reader.Close();
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn invalid_mode_is_rejected() {
        let mut file = File::new();
        assert_eq!(file.Open(&temp_path("mode"), "xyz"), FALSE);
        assert!(!file.is_open());
    }

    #[test]
    fn open_closes_existing_handle_before_mode_check() {
        let path = temp_path("reopen");
        let mut file = File::new();
        assert_eq!(file.Open(&path, "wb"), TRUE);
        assert!(file.is_open());
        assert_eq!(file.Open(&path, "xyz"), FALSE);
        assert!(!file.is_open());
        assert_eq!(file.access, 0);
        let _ = std::fs::remove_file(path);
    }
}
