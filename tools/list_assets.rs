//! Lists the entries of PBG3 archives (the game's .DAT files).
//! Usage: cargo run --example list_assets -- <archive.dat>...

use std::ffi::{CStr, CString};

use th06::compat::FALSE;
use th06::pbg3::Pbg3Archive;

fn main() {
    for path in std::env::args().skip(1) {
        let Ok(c_path) = CString::new(path.as_bytes()) else {
            eprintln!("invalid path: {path}");
            continue;
        };
        let mut archive = Pbg3Archive::new();
        if archive.Load(c_path.as_ptr()) == FALSE {
            eprintln!("cannot open PBG3 archive: {path}");
            continue;
        }
        println!("=== {path}: {} entries ===", archive.GetNumFiles());
        for idx in 0..archive.GetNumFiles() {
            let name_ptr = archive.GetFileID(idx);
            if name_ptr.is_null() {
                continue;
            }
            // SAFETY: PBG3 entry names are NUL-terminated C strings.
            let name = unsafe { CStr::from_ptr(name_ptr) }.to_string_lossy();
            println!("{name}\t{} bytes", archive.GetEntrySize(idx));
        }
        archive.Release();
    }
}
