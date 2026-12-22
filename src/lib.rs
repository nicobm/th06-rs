//! Rust translation of the th06 decompilation: 東方紅魔郷　～ the Embodiment of Scarlet Devil.
//! (version 1.02h).
//!
//! The source language is C++ (MSVC 7, DirectX 8). This crate is written in
//! safe Rust 2024, keeping the original data layout, function names and
//! control flow; Windows/DirectX types that the game relies on live in
//! [`compat`].

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::panic)]

/// Canonical visible game title: kanji title, U+3000 full-width space,
/// U+FF5E fullwidth tilde, ASCII space, official English subtitle and period.
pub const GAME_TITLE: &str = "東方紅魔郷　～ the Embodiment of Scarlet Devil.";

pub mod anm;
pub mod assets;
pub mod audio;
pub mod combat;
pub mod compat;
pub mod core;
pub mod game;
pub mod installer;
pub mod pbg3;
#[cfg(feature = "vulkan")]
pub mod platform;
pub mod player;
pub mod replay;
pub mod screens;
pub mod sound;
pub mod system;
pub mod ui;
pub mod version;
