# th06-rs

A Rust translation of the Touhou 06 (東方紅魔郷 ～ the Embodiment of Scarlet Devil, version 1.02h) decompilation published by [GensokyoClub/th06](https://github.com/GensokyoClub/th06).

The goal is a **100% Rust** reimplementation of the game logic, data layouts and file formats that can run with the assets from a legally owned copy of the original CD-ROM, using modern Linux desktop technology: **Wayland** (via `winit`) and **Vulkan** (via `wgpu`). Vulkan is the primary rendering backend; the target design also includes an **OpenGL fallback through Mesa's Zink driver** (an OpenGL implementation layered on Vulkan), reachable via `wgpu`'s GL backend so the same Vulkan-backed graphics stack is available on systems where that is the supported path. There is **no SDL, no X11 backend and no native C/C++ toolchain** in this repository.

> This repository contains no game data. The original game and its assets are the property of Team Shanghai Alice. You must own a legitimate copy of the game and provide the assets yourself.

## What is ported

The whole C++ source tree of the decomp has been translated into Rust modules:

- `src/core/` — shared types: `ZunResult`, `ZunTimer`, `ZunMath`, `ZunColor`, `Chain`, RNG, input/config globals, MIDI structures.
- `src/compat/` — Win32/DirectX 8 compatible types and D3DX math in pure Rust.
- `src/pbg3/` — PBG3 archive reader/writer and LZSS compression.
- `src/assets.rs` — loads the game's `.DAT` archives and maps the code's internal paths to the names used on the CD.
- `src/anm/`, `src/game/`, `src/ui/`, `src/player/`, `src/combat/`, `src/screens/`, `src/system/`, `src/sound/`, `src/audio/`, `src/replay/` — the game managers, menus, player, bullets/enemies, ECL/ANM interpreters, sound/MIDI and replay logic.
- `src/platform/` — the Wayland window, Vulkan device, keyboard mapping and textured sprite renderer.
- `src/audio_output.rs` — real sound output through `cpal` (ALSA on Linux).
- `src/replay/file_format.rs` — fixed 32-bit on-disk replay layout.

Windows/DirectX/DirectSound/GDI calls that represent devices are represented by documented shims (`TODO(port)`). Those are the remaining integration points, not missing translated logic.

## Building and testing

```bash
export PATH="$HOME/.cargo/bin:$PATH"
cargo test --offline                       # default: Wayland + Vulkan backend compiled
cargo test --offline --no-default-features # headless / shim-only build
```

Current status: **200 unit tests + 6 byte-exact tests pass**, `cargo fmt --check` is clean and the build has no warnings. Dependencies are pure Rust (Wayland is loaded via `dlopen`, Vulkan is loaded at runtime, ALSA is linked dynamically); no C compiler or CMake is required.

## Running

The game reads loose files and `.DAT` archives from the current working directory. Provide a folder containing the assets from the CD, for example:

```
IN.DAT  MD.DAT  ST.DAT  CM.DAT  ED.DAT  TL.DAT
cfg.cfg  score.dat  bgm/th06_01.wav ...
```

Then run from that folder:

```bash
/home/vm/Proyectos/th06-rs/target/debug/th06
```

The default window size is **800x600**; the original 640x480 backbuffer is scaled to fill it. On startup the executable opens a Wayland window, loops `bgm/th06_01.wav` through `cpal`, and renders the title menu from the real `title01.anm` asset through Vulkan.

Useful examples (run from the asset folder; sources live in `agent_tools/`):

```bash
cargo run --offline --example verify_assets  # checks the 101 expected assets
cargo run --offline --example check_anm       # loads real ANM files with AnmManager
cargo run --offline --example list_assets -- IN.DAT
cargo run --offline --example play_sfx        # plays plst00.wav from IN.DAT
cargo run --offline --example preview_anm     # renders title01.anm with Vulkan
```

`TH06_DUMP_FRAME=/path/frame.rgba` dumps one rendered frame for verification; `TH06_DEBUG_KEYS=down` injects a held key (useful for testing input without a compositor focus).

## Byte-exact formats

The port does not attempt to reproduce the original MSVC binary byte for byte — that is what the C++ decomp and `reccmp` are for. What is byte-exact here are the **data formats and layouts**: fixed 32-bit replay header (0x50 bytes), checksum/obfuscation, PBG3 entries, score.dat records, WAV headers and `#[repr(C)]` struct field order. Golden-vector tests live in `agent_tools/byte_exact.rs`.

## Current limitations

- The executable renders the real title menu and plays background music, but most game managers still route draws through shims; the menu cursor does not respond to keyboard input correctly yet. WASD and arrow keys are mapped to the game's button bits.
- The renderer currently uses `Backends::VULKAN` only; the OpenGL/Zink fallback described above is a planned path, not yet enabled in the build.
- Sound effects are wired through `cpal`; MIDI music uses the ported parser but no synthesizer yet.
- Full gameplay (stages, bullets, scoring) is translated but has not been validated end to end with assets.

## License

The Rust translation is released under **CC0 1.0 Universal** (see `LICENSE.md`), matching the original decomp repository. The Touhou game and its assets are not covered by this license.
