//! Checks that the assets expected by the Rust port are reachable from the
//! current working directory (loose files or inside the game's PBG3 archives).
//!
//! Run from the folder containing `IN.DAT`, `MD.DAT`, ...:
//!   cargo run --offline --example verify_assets

use std::path::Path;

use th06::assets::AssetIndex;

const EXPECTED: &[&str] = &[
    // Archives and configuration.
    "IN.DAT",
    "MD.DAT",
    "ST.DAT",
    "CM.DAT",
    "ED.DAT",
    "TL.DAT",
    "cfg.cfg",
    "ver0102.dat",
    "score.dat",
    // Messages and fonts.
    "msg1.dat",
    "msg2.dat",
    "msg3.dat",
    "msg4.dat",
    "msg5.dat",
    "msg6.dat",
    "msg7.dat",
    "text.anm",
    "ascii.anm",
    "asciis.anm",
    "capture.anm",
    // Menus and HUD.
    "front.anm",
    "loading.anm",
    "title01.anm",
    "title02.anm",
    "title03.anm",
    "title04.anm",
    "select01.anm",
    "select02.anm",
    "select03.anm",
    "select04.anm",
    "select05.anm",
    "replay00.anm",
    "result00.anm",
    "result01.anm",
    "result02.anm",
    "result03.anm",
    "staff01.anm",
    "staff02.anm",
    "staff03.anm",
    // Gameplay.
    "player00.anm",
    "player01.anm",
    "etama3.anm",
    "etama4.anm",
    "stg1bg.anm",
    "stg2bg.anm",
    "stg3bg.anm",
    "stg4bg.anm",
    "stg5bg.anm",
    "stg6bg.anm",
    "stg7bg.anm",
    "stg1enm.anm",
    "stg2enm.anm",
    "stg3enm.anm",
    "stg4enm.anm",
    "stg5enm.anm",
    "stg6enm.anm",
    "stg7enm.anm",
    "eff00.anm",
    "eff01.anm",
    "eff02.anm",
    "eff03.anm",
    "eff04.anm",
    "eff05.anm",
    "eff06.anm",
    "eff07.anm",
    "music00.anm",
    "music01.anm",
    "music02.anm",
    // Sound effects.
    "plst00.wav",
    "enep00.wav",
    "power0.wav",
    "power1.wav",
    "tan00.wav",
    "ok00.wav",
    "cancel00.wav",
    "gun00.wav",
    "cat00.wav",
    "lazer00.wav",
    "damage00.wav",
    "item00.wav",
    "kira00.wav",
    "extend.wav",
    "graze.wav",
    "powerup.wav",
    // Music.
    "th06_01.mid",
    "th06_02.mid",
    "th06_03.mid",
    "th06_04.mid",
    "th06_05.mid",
    "th06_06.mid",
    "th06_07.mid",
    "th06_08.mid",
    "th06_09.mid",
    "th06_10.mid",
    "th06_11.mid",
    "th06_12.mid",
    "th06_13.mid",
    "th06_14.mid",
    "th06_15.mid",
    "th06_16.mid",
    "th06_17.mid",
];

fn main() {
    let mut index = AssetIndex::new();
    index.load(Path::new("."));
    println!("PBG3 archives loaded: {}/6", index.archive_count());

    let available = index.entry_names();
    let mut missing = Vec::new();
    for name in EXPECTED {
        let in_archive = available.iter().any(|entry| entry == name);
        let loose = Path::new(name).is_file();
        if !in_archive && !loose {
            missing.push(*name);
        }
    }

    if missing.is_empty() {
        println!("OK: all {} expected assets are reachable", EXPECTED.len());
    } else {
        println!("MISSING ({}):", missing.len());
        for name in missing {
            println!("  {name}");
        }
    }
}
