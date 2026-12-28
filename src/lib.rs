//! Rust translation of the th06 decompilation: 東方紅魔郷　～ the Embodiment of Scarlet Devil.
//! (version 1.02h).
//!
//! The source language is C++ (MSVC 7, DirectX 8). This crate is written in
//! safe Rust 2024, keeping the original data layout, function names and
//! control flow; Windows/DirectX types that the game relies on live in
//! [`common`].

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::panic)]

//! Safe Rust translation of the original C++ game, organized in the order of
//! the Cirno-Labs/th06 source files while reusing the Rust platform layer.

/// Canonical visible game title: kanji title, U+3000 full-width space,
/// U+FF5E fullwidth tilde, ASCII space, official English subtitle and period.
pub const GAME_TITLE: &str = "東方紅魔郷　～ the Embodiment of Scarlet Devil.";

// Base and shared types in the Cirno `/src` file order: `common.h`,
// `timer.h`, `rng.cpp`, `utils.cpp`, `chain.h`, `system.cpp`.
pub mod common;
pub mod timer;
pub mod rng;
pub mod utils;
pub mod chain;
pub use common::core;
pub mod system;

// Archives and file streams (Cirno `archive.cpp`, `bitstream.cpp`,
// `file.cpp`, `filebitstream.cpp`).
pub mod archive;
pub mod bitstream;
pub mod file;
pub mod filebitstream;

// ASCII text manager (Cirno `ascii.cpp`).
pub mod ascii;

// GameManager (Cirno `gamemanager.cpp`).
pub mod gamemanager;

// Sound and text (Cirno `dsutil.cpp`, `sound.cpp`, `midi.cpp`).
pub mod sound;
pub mod dsutil;

// Sprite engine and text rendering (Cirno `spriteengine.cpp`,
// `textsurface.cpp`).
pub mod spriteengine;
pub mod textsurface;

// Shared gameplay state, effects and managers (Cirno `effect.cpp`,
// `screeneffect.cpp`, `item.cpp`, `gamemanager.cpp`).

// HUD, spellcard and MSG dialogue VM (Cirno `gui.cpp`).
pub mod gui;

// Effects and particles (Cirno `effect.cpp`).
pub mod effect;
pub use effect::effect_manager;

// Items (Cirno `item.cpp`), music room menu (Cirno `musicscreen.cpp`) and
// screen effects (Cirno `screeneffect.cpp`).
pub mod item;
pub mod musicscreen;
pub mod screeneffect;

// Shots, enemies, ECL and stage scripts (Cirno `bomb.cpp`, `bullet.cpp`,
// `enemy.cpp`, `enemyscript.cpp`, `enemyscriptpattern.cpp`, `stage.cpp`,
// `player.cpp`).
pub mod bomb;
pub mod bullet;
pub use bullet::bullet_data;
pub mod enemy;
pub use enemy::enemy_manager;
pub mod enemyscript;
pub mod enemyscriptpattern;
pub mod player;

// Stage data interpreter (Cirno `stage.cpp`).
pub mod stage;

// Replay recording and playback (Cirno `replay.cpp`).
pub mod replay;

// Screens (Cirno `mainmenu.cpp`, `musicscreen.cpp`, `resultscreen.cpp`,
// `ending.cpp`).
pub mod mainmenu;
pub mod resultscreen;
pub mod ending;

// Rust-only glue and compatibility adapters.
pub mod unsorted;
pub use unsorted::{combat, game, screens, ui};

// Supervisor, window loop and live platform/audio backends.
pub mod assets;
#[cfg(feature = "platform")]
pub mod platform;

#[cfg(all(
    feature = "platform",
    not(any(feature = "vulkan", feature = "gl"))
))]
compile_error!("the `platform` feature requires either `vulkan` or `gl`");
#[cfg(all(feature = "vulkan", feature = "gl"))]
compile_error!(
    "the `vulkan` and `gl` features are mutually exclusive; use \
     `--no-default-features --features gl` for the pure OpenGL/EGL build"
);
pub mod installer;
pub mod version;
