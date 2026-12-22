//! Plays a real sound effect extracted from the game's PBG3 archives.
//!
//! Run from a folder containing `IN.DAT`:
//!   cargo run --offline --example play_sfx

use th06::assets;
use th06::dsutil::output::play_asset_sfx;

fn main() {
    assets::init_from_current_dir();
    match play_asset_sfx("data/wav/plst00.wav") {
        Ok(()) => println!("played plst00.wav"),
        Err(error) => eprintln!("audio: {error}"),
    }
}
