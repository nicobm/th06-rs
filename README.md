# th06-rs _(th06)_

Rust translation of the th06 (東方紅魔郷　～ the Embodiment of Scarlet Devil.) decompilation

**Game is 100% playable!**

A **100% pure-Rust translation** of [GensokyoClub/th06](https://github.com/GensokyoClub/th06)'s **100% byte-matching C++ decompilation** of **東方紅魔郷　～ the Embodiment of Scarlet Devil.** (version 1.02h) for 64-bit Linux. It runs natively on Wayland with Vulkan (and automatic OpenGL / Mesa Zink fallback), compiles keyboard layouts with pure-Rust `xkbcommon-rs` (no `libxkbcommon`), and mixes audio with a 100% pure-Rust `oxisound-pulse` backend (native PulseAudio/PipeWire socket protocol), with no SDL, no X11, no C/C++ game code, no network, and no `-devel` build packages required.

`th06-rs` is **100% safe Rust** across the entire crate — enforced at compile time via `#![forbid(unsafe_code)]` and `#![deny(clippy::unwrap_used, clippy::panic)]` (plus `[lints]` in `Cargo.toml`), verified warning-free under `cargo clippy --all-targets -- -D warnings` and audited with `cargo audit` (0 security vulnerabilities) — covering graphics, window decorations, audio, compression, image decoding, font rendering, plug-and-play gamepads, and all engine subsystems using pure-Rust libraries while preserving exact C++ gameplay behavior and byte-exact 2002 on-disk formats.

> **Important:** This repository contains **no game data or copyrighted assets**. You must legally own a copy of *東方紅魔郷　～ the Embodiment of Scarlet Devil.* (v1.02h, original Japanese edition) by Team Shanghai Alice and supply your own game files.

The repository is named `th06-rs` while the Cargo package and binary are named `th06`.

## Table of Contents

- [Background](#background)
- [Install](#install)
- [Usage](#usage)
- [Game Assets (v1.02h Japanese)](#game-assets-v102h-japanese)
- [Project Layout](#project-layout)
- [Testing & Verification](#testing--verification)
- [Troubleshooting](#troubleshooting)
- [Maintainers](#maintainers)
- [Thanks](#thanks)
- [Contributing](#contributing)
- [License](#license)

## Background

**[GensokyoClub/th06](https://github.com/GensokyoClub/th06)** is a **100% byte-matching C++ decompilation** targeting the 32-bit Windows MSVC 7.0 executable instruction for instruction. **`th06-rs`** is a faithful source-level translation of that complete decompilation into native **64-bit Linux (`x86_64`)** Rust — **not** a static recompilation of the `.exe`.

It preserves:

- **Byte-exact 2002 on-disk binary formats**: PBG3 + LZSS archives, `.ANM` / `.STD` / `.ECL` / `.MSG` parsers, the fixed `0x50`-byte 32-bit-field `.rpy` replay header + obfuscation + checksums (keeping original `.rpy` replays 100% compatible), `score.dat` records, `.cfg` settings, and RIFF/WAVE headers (verified by [`tools/byte_exact.rs`](tools/byte_exact.rs)).
- **Exact 1.02h gameplay logic**: deterministic PRNG, physics, frame timings, and ZUN quirks matching the byte-matching C++ decompilation.
- **Clean Linux-native architecture**: Wayland input/windowing, Vulkan + OpenGL/Mesa Zink rendering in an `800×600` window scaling the logical `640×480` canvas (with automatic 4:3 pillarboxed/letterboxed fullscreen), Shift-JIS (CP932) text decoding with system font fallback, pure-Rust `oxisound-pulse` (PipeWire/PulseAudio) stereo BGM/SFX mixing, and ergonomic **WASD + JKLI** keyboard bindings alongside classic controls.

---

### Technologies Used

- **Language:** 100% pure Rust (Edition 2024), including all developer and verification tools in [`tools/`](tools/).
- **Windowing & Input:** `winit` (Wayland-only via `wayland-dlopen` and `wayland-csd-adwaita`), with a pure-Rust `xkbcommon-rs` shim replacing the C `libxkbcommon` loader.
- **Graphics:** `wgpu` defaulting to Vulkan (`wgpu::Backends::VULKAN`) with automatic fallback to OpenGL / Mesa Zink (`wgpu::Backends::GL`).
- **Audio:** Non-blocking **100% pure-Rust** stereo mixer backed by [`oxisound`](https://crates.io/crates/oxisound) (`oxisound-pulse`), speaking the native PulseAudio/PipeWire IPC protocol directly over Unix sockets with zero C audio libraries (`no alsa-lib`, `no libpulse`, `no cpal`), supporting WAV BGM tracks (with `.pos` loop points and fade-outs) and polyphonic sound effects.
- **Text & Compression:** `ab_glyph` for optional Japanese TrueType fonts with a built-in 5×7 ASCII bitmap fallback, and `flate2` (`rust_backend`) / `png` / `jpeg-decoder` for assets and frame dumps.

---

## Install

### Dependencies

### Minimum System Requirements

- **OS:** Any 64-bit (`x86_64`) Linux distribution (Fedora, Debian, Ubuntu, Arch, Void, Alpine, openSUSE, NixOS, SteamOS, etc.).
- **Display & Graphics:** A Wayland desktop session with a Vulkan-capable GPU driver (or OpenGL / Mesa Zink fallback via `TH06_BACKEND=gl`).
- **Audio:** PipeWire or PulseAudio (standard on modern Linux desktops; optional via `TH06_NO_AUDIO=1`).
- **Game Data:** Your own legal copy of *東方紅魔郷　～ the Embodiment of Scarlet Devil.* (v1.02h; see [Game Assets](#game-assets-v102h-japanese)).

### What Each Package Does (in plain language)

Cargo manages all Rust libraries automatically, and **`th06-rs` requires zero C/C++ `-devel` packages (`alsa-lib-devel`, `libasound2-dev`, `pkg-config`, SDL, X11 headers)** to compile. Audio (PulseAudio/PipeWire protocol), XKB keyboard layouts, PNG/JPEG, font rasterisation, compression, and installation are all pure Rust; only the Wayland client library and GPU drivers are loaded dynamically at runtime.

| Package | Needed For | What It Does |
| :--- | :--- | :--- |
| **`cargo` / `rust`** | Build & install | The Rust compiler and package manager — downloads the pure-Rust crates and compiles `th06`. |
| **`gcc`** *(+ `musl-dev` on Alpine)* | Build & install | Provides the standard system linker (`cc`/`ld`) that Cargo uses to produce the final Linux binary. No C/C++ game code is compiled. |
| **`wayland-libs`** (`libwayland-client0` / `wayland`) | Running the game | Lets `th06` open and display a native Wayland window (loaded dynamically at runtime). |
| **`mesa-vulkan-drivers`** (`vulkan-icd-loader` / `vulkan-loader`) | Running the game | GPU driver library used to render graphics with Vulkan (falls back to OpenGL / Mesa Zink automatically). |
| **Japanese fonts** *(optional)* | Running the game | Renders Japanese dialogue, spellcard names, and Kanji window titles cleanly (`DroidSansFallback` / `Noto Sans CJK`). |

### Packages by Distribution

| Distribution | Build & Install Packages | Runtime & Optional Japanese Fonts |
| :--- | :--- | :--- |
| **Fedora / Workstation / Silverblue** | `cargo` `gcc` | `wayland-libs` `mesa-vulkan-drivers` `google-droid-sans-fonts` |
| **Debian / Ubuntu** | `cargo` `gcc` | `libwayland-client0` `mesa-vulkan-drivers` `fonts-droid-fallback` |
| **Arch Linux** | `rust` `gcc` | `wayland` `vulkan-icd-loader` `noto-fonts-cjk` |
| **Void Linux** | `rust` `gcc` | `wayland` |
| **Alpine Linux (`musl`)** | `rust` `cargo` `gcc` `musl-dev` | `wayland-libs-client` `vulkan-loader` `mesa-vulkan-dri3` |

### Building Cleanly with Distrobox or Fedora `toolbox` (Optional)

You do **not** need to install `cargo` or `gcc` directly onto your host system (especially useful on immutable/atomic distros like Fedora Silverblue, Bazzite, or SteamOS). You can install the build tools inside a container, build and install `th06` into your shared `~/.local` home directory, and then run `th06` natively on the host:

- **Using [Distrobox](https://distrobox.it/) (any Linux distro):**
  ```bash
  distrobox create -n th06-build --image fedora:latest
  distrobox enter th06-build
  sudo dnf install -y cargo gcc
  cargo run --release -- install "/path/to/touhou6_assets.zip"
  exit
  # Now run natively on your host:
  th06
  ```
- **Using Fedora `toolbox` (Fedora Workstation / Silverblue / Kinoite):**
  ```bash
  toolbox create
  toolbox enter
  sudo dnf install -y cargo gcc
  cargo run --release -- install "/path/to/touhou6_assets.zip"
  exit
  # Now run natively on your host:
  th06
  ```

> **Missing Japanese fonts?** Building **never fails** and the game **never crashes** if Japanese TrueType fonts (`DroidSansFallbackFull.ttf` / Noto CJK) are absent on a minimal system — `th06-rs` gracefully falls back to its built-in 5×7 ASCII bitmap font.

---

### Build

```bash
cargo build --release --bin th06
```

## Usage

### Installing or running directly

Verify your game assets and install the binary, desktop entry, and icon into `~/.local` (no `sudo` required):

```bash
cargo run --release -- verify "/path/to/touhou6_assets.zip"
cargo run --release -- install "/path/to/touhou6_assets.zip"
th06
```

`install` accepts either a **folder (any directory tree)** or a **`.zip` archive**, validates all 6 `.DAT` archives, and installs without root privileges:

- Binary: `~/.local/bin/th06`
- Game data, saves (`score.dat`, `cfg.cfg`), and `replay/`: `~/.local/share/th06-rs/`
- Application icon: `~/.local/share/icons/hicolor/scalable/apps/th06-rs.svg`
- Desktop launcher: `~/.local/share/applications/th06-rs.desktop`

To run without installing:

```bash
cargo run --release -- --assets "/path/to/touhou6_folder"
# or:
TH06_ASSETS_DIR="/path/to/touhou6_folder" cargo run --release
```

Asset lookup priority on startup:
1. `--assets <DIR>`
2. `TH06_ASSETS_DIR` environment variable
3. `~/.local/share/th06-rs` (or `$XDG_DATA_HOME/th06-rs`)
4. Current working directory (`.`)

Runtime environment flags:
- `TH06_BACKEND=gl` — force OpenGL / Mesa Zink fallback instead of Vulkan.
- `TH06_NO_AUDIO=1` — disable `oxisound-pulse` audio output.

### Controls

Both ergonomic **WASD + JKLI** (Vim-style cluster) and classic Touhou bindings are active simultaneously:

| Action | Primary (WASD + JKLI) | Classic Alternatives |
| :--- | :--- | :--- |
| Move | `W` / `A` / `S` / `D` | Arrow keys |
| Shoot / Confirm | `J` | `Z`, `Space` |
| Bomb / Cancel | `K` | `X` |
| Focus (slow movement) | `L` | `Left Shift` / `Right Shift` |
| Pause (in-game) | `Esc` | — |
| Back / Cancel (menus) | `Esc` | `K`, `X` |
| Fast-forward dialogue (Skip) | `I` | `Left Ctrl` / `Right Ctrl` |
| Toggle Fullscreen | `F11` / `Alt+Enter` | — |
| Instant Quit (when paused) | `Q` | — |

**Plug-and-play Linux Gamepad / Joystick support (Xbox layout):** Connect any USB or Bluetooth gamepad (Xbox, PlayStation DualShock/DualSense, Switch Pro, 8BitDo, or generic HID joystick) at any time — before launch or mid-game — and it works immediately with zero configuration: Left Stick / D-Pad moves, `A`/`Cross` shoots & confirms, `B`/`Circle` bombs & cancels, `RB`/`R1` focuses (slow movement), `X`/`Square` fast-forwards dialogue, and `Start`/`Menu (≡)` pauses (`Select`/`View` is unassigned and does not pause; `TH06_NO_GAMEPAD=1` disables polling if needed).

---

## Game Assets (v1.02h Japanese)

The authentic v1.02h Japanese release is **100% in Japanese** (encoded in Shift-JIS). No official English translation ever existed; English versions circulate only as community fan patches (`th06e_*` or `thpatch`/`thcrap`).

Compare your files against the official **SHA-256** checksums of the six original Japanese `.DAT` archives (matching [GensokyoClub/th06](https://github.com/GensokyoClub/th06)):

| Original File | Role | Official v1.02h SHA-256 |
| :--- | :--- | :--- |
| `紅魔郷IN.DAT` | Shared menus, sprites, shots, SFX, fonts | `65d7ee9c4303bcb39f5f08a0ceaf7004e47fccc8242fd73db54b31a911f41af0` |
| `紅魔郷MD.DAT` | MIDI music tracks | `8f8db1918842857a63eb7c76e7f971fb931203a6239c26828304fa3ce12da911` |
| `紅魔郷ST.DAT` | Stage backgrounds, enemies, ECL scripts, MSG dialogues | `0f834a35aef2d73b05cffecc830c017dacbcc6f11b9a0611a9da2f3970a112e7` |
| `紅魔郷CM.DAT` | Player & bomb/bullet resources | `a899853d04e214ae4df8090bad7fd42698527027aa9dfccb4650fbb1d7828a0a` |
| `紅魔郷ED.DAT` | Ending screens & staff roll | `3fbb51f00785c98d6b4141a7a5a303f5955df3d181d2f220c2c6e81d717e9fee` |
| `紅魔郷TL.DAT` | Title screen & menu backgrounds | `c05f4fa755602f9369d7cebd5689cf3655ec81bb746f5b269ee0faf3d5f0a020` |
| `bgm/th06_01.wav` … `bgm/th06_17.wav` | Required 17 stereo PCM soundtrack tracks for BGM (their `.pos` loop data is inside `紅魔郷MD.DAT`) | *(varies by CD/rip)* |

The original `東方紅魔郷.exe` is not required: the port never executes it.

Both Kanji (`紅魔郷IN.DAT`) and clean ASCII (`IN.DAT`) names are accepted automatically, and clean dumps are prioritized over `th06e_*` patched archives if both exist in the same folder.

---

## Project Layout

```text
th06-rs/
├── Cargo.toml             # Crate manifest
├── Cargo.lock             # Pinned pure-Rust dependency lockfile
├── LICENSE                # MIT License + GensokyoClub/th06 attribution
├── assets/
│   └── th06-rs.svg        # Scalable TH06 launcher icon (generated by tools/generate_icon.py)
├── tools/                 # Pure-Rust test utilities, integration checks & gameplay verifier
└── src/
    ├── lib.rs             # Crate root exporting engine submodules
    ├── anm/               # Sprite animation scripts, texture atlas & text rendering
    ├── assets/            # Asset resolution & Kanji/ASCII archive discovery
    ├── audio/             # DirectSound compat + pure-Rust `oxisound-pulse` stereo mixer
    ├── bin/               # `th06` CLI & game entrypoint
    ├── combat/            # Bullets, enemies, lasers, ECL VM
    ├── compat/            # Shift-JIS (CP932) decoder, D3D8/D3DX math & Win32 shims
    ├── core/              # Calc/draw chains, PRNG, input, filesystem, globals
    ├── game/              # GameManager, EffectManager, ItemManager, MusicRoom, ScreenEffect
    ├── installer/         # Pure-Rust SHA-256 verifier, ZIP reader & rootless ~/.local installer
    ├── pbg3/              # PBG3 archive reader & LZSS compression/decompression
    ├── platform/          # Wayland (`winit`), Vulkan/GL (`wgpu`), offscreen frame dump
    ├── player/            # Player shots, Stage 3D geometry & STD backgrounds
    ├── replay/            # Replay format, compression, playback & saving
    ├── screens/           # Title, main menu, ending & results screens
    ├── sound/             # SoundPlayer & MIDI playback support
    ├── system/            # Supervisor, main loop & controller/window glue
    └── ui/                # HUD GUI, ASCII/bitmap font & MSG dialogue VM
```

---

## Testing & Verification

Safety and code-quality guarantees enforced across the crate (`Cargo.toml`, `src/lib.rs`, and `src/bin/th06.rs`):

- `#![forbid(unsafe_code)]` — zero `unsafe` blocks anywhere in the crate or tools.
- `#![deny(clippy::unwrap_used, clippy::panic)]` — zero `.unwrap()` or `panic!()` calls.
- Warning-free Clippy builds (`-D warnings`) across all targets and feature sets.
- Dependency vulnerability auditing via `cargo audit` (0 security advisories).

Byte-matching tests are used where exactness is part of the observable contract: PBG3/LZSS archives, replay headers/records/obfuscation/checksums, `score.dat`/`TH6K` record layouts, and RIFF/WAVE headers. The golden vectors in [`tools/byte_exact.rs`](tools/byte_exact.rs) are independent of the Rust producers (for example, the full two-entry PBG3/LZSS archive fixture is generated from a standalone C transcription of `LzEncode.cpp` / `LzssTree.hpp`). Matching the original binary's x86 machine code itself is intentionally not a goal of the 64-bit safe-Rust port; gameplay logic is checked against the C++ source with unit and regression tests instead.

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo clippy --no-default-features --all-targets -- -D warnings
cargo audit
cargo test                 # 265 unit tests + 7 byte-exact tests
cargo build --examples     # helper utilities in tools/
```

End-to-end live Wayland verification (tests title screen, menu navigation, Stage 1 gameplay, and OpenGL/Zink fallback against real assets):

```bash
cargo build --bin th06
cargo run --example verify_gameplay -- "/path/to/touhou6_folder"
```

---

## Troubleshooting

- **Alpine Linux (`musl`) dynamic linking:** Because `winit` and `wgpu` load `libwayland-client.so` and `libvulkan.so` dynamically via `dlopen`, compile dynamically on `musl` targets:
  ```bash
  RUSTFLAGS="-C target-feature=-crt-static" cargo build --release --bin th06
  ```
- **Missing Wayland client library in minimal containers:** On Fedora Silverblue, exit `toolbox` and launch `~/.local/bin/th06` directly on the host, or install the `libwayland-client` package inside the container. (XKB keyboard layouts are handled by the built-in pure-Rust `xkbcommon-rs` shim, and audio uses pure-Rust `oxisound-pulse` directly over the host's PipeWire/PulseAudio socket.)
- **Vulkan driver issues:** Force the OpenGL / Mesa Zink backend with `TH06_BACKEND=gl th06`.
- **Running `th06` without assets:** The binary prints terminal instructions explaining which v1.02h assets are required and how to pass them via `install` or `--assets`.

---

## Maintainers

- [nicobm](https://github.com/nicobm)

## Thanks

- **[GensokyoClub/th06](https://github.com/GensokyoClub/th06)** for the 100% byte-matching C++ decompilation of 東方紅魔郷　～ the Embodiment of Scarlet Devil.
- **Team Shanghai Alice (ZUN)** for *東方紅魔郷　～ the Embodiment of Scarlet Devil.*

## Contributing

Questions and bug reports are welcome in [GitHub Issues](https://github.com/nicobm/th06-rs/issues). Pull requests are accepted; keep the crate 100% safe Rust, avoid adding copyrighted game data, and make sure formatting, Clippy, and the test suite pass before opening one.

## License

Released under the **MIT License** ([`LICENSE`](LICENSE), © 2026 Nicolás (nicobm)), based on [GensokyoClub/th06](https://github.com/GensokyoClub/th06) (CC0 1.0 Universal). Original Touhou Project assets and music remain the property of Team Shanghai Alice and are not included in this repository.
