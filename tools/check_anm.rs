//! Loads real ANM files from the game's PBG3 archives using the ported
//! `SpriteEngine`, then reports whether the archives and the ANM parser agree.
//!
//! Run from a folder containing `IN.DAT`, `ST.DAT`, `TL.DAT`, ...

use th06::spriteengine::SpriteEngine;
use th06::assets;
use th06::game::{ANM_OFFSET_TEXT, ANM_OFFSET_TITLE01};

fn main() {
    assets::init_from_current_dir();
    let mut manager = SpriteEngine::new();

    for (path, offset) in [
        ("data/text.anm", ANM_OFFSET_TEXT),
        ("data/title01.anm", ANM_OFFSET_TITLE01),
        ("data/ascii.anm", 0x100),
        ("data/player00.anm", 0x300),
        ("data/stg1bg.anm", 0x500),
    ] {
        let result = manager.LoadAnm(0, path, offset);
        println!("{path}: {result:?}");
    }
}
