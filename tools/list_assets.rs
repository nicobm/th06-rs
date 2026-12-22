//! Lists the entries of PBG3 archives (the game's .DAT files).
//! Usage: cargo run --example list_assets -- <archive.dat>...

use th06::compat::FALSE;
use th06::archive::Pbg3Archive;

fn main() {
    for path in std::env::args().skip(1) {
        let mut archive = Pbg3Archive::new();
        if archive.Load(&path) == FALSE {
            eprintln!("cannot open PBG3 archive: {path}");
            continue;
        }
        println!("=== {path}: {} entries ===", archive.GetNumFiles());
        for idx in 0..archive.GetNumFiles() {
            let Some(name) = archive.GetFileID(idx) else {
                continue;
            };
            let name = name.to_string_lossy();
            println!("{name}\t{} bytes", archive.GetEntrySize(idx));
        }
        archive.Release();
    }
}
