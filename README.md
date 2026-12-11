# th06-rs

A **complete, 100% pure-Rust translation** of [GensokyoClub/th06](https://github.com/GensokyoClub/th06)'s **100% byte-matching C++ decompilation** of **Touhou 06 (`東方紅魔郷 ～ the Embodiment of Scarlet Devil`, version 1.02h)** — **not a static recompilation**. Technically, this project is a faithful source-level translation of that byte-matching decompilation, designed to match its gameplay accuracy, physics, RNG, and data-format compatibility while running natively on **64-bit Linux** with **Wayland** (`winit`), **Vulkan** (`wgpu`) + **OpenGL / Mesa Zink fallback**, an **800×600** window scaling the original 640×480 canvas, and a pure-Rust **`dlopen("libasound.so.2")` stereo audio mixer** — completely offline with **no SDL, no X11, no C/C++ game code, and no `-devel` build packages**.

> **Important:** This repository contains **no game data or copyrighted assets**. You must legally own a copy of *Touhou Koumakyou ~ the Embodiment of Scarlet Devil* (v1.02h, original Japanese edition) by Team Shanghai Alice and supply your own game files.

---

## Byte-Matching Decompilation Translation vs. Linux Porting

- **[GensokyoClub/th06](https://github.com/GensokyoClub/th06)** is a **100% byte-matching C++ decompilation** targeting the 32-bit Windows MSVC 7.0 executable instruction for instruction.
- **`th06-rs`** translates that complete decompilation into native **64-bit Linux (`x86_64`)** Rust (not a static recompilation of the `.exe`), preserving:
  - **Byte-exact 2002 on-disk binary formats**: PBG3 + LZSS archives, `.ANM` / `.STD` / `.ECL` / `.MSG` parsers, the fixed `0x50`-byte 32-bit-field `.rpy` replay header + obfuscation + checksums (so original `.rpy` replays stay 100% compatible), `score.dat` records, `.cfg` settings, and RIFF/WAVE headers (verified by [`agent_tools/byte_exact.rs`](agent_tools/byte_exact.rs)).
  - **Exact 1.02h gameplay logic, deterministic PRNG, physics, frame timings, and ZUN quirks** matching the byte-matching C++ decompilation.
  - **Clean Linux-native architecture** on top: Wayland input/windowing, Vulkan + OpenGL/Mesa Zink rendering, Shift-JIS (CP932) text decoding with system font fallback, runtime-ALSA (`libasound.so.2`) stereo BGM/SFX mixing, and ergonomic **WASD + JKL** keyboard bindings alongside classic controls.

---

## Required Game Assets & Verification (v1.02h Japanese)

The authentic v1.02h release of Touhou 06 is **100% in Japanese** (encoded in Shift-JIS). No official English translation ever existed; English versions circulate only as community fan patches (`th06e_*` or `thpatch`/`thcrap`).

To help verify you are using an unmodified v1.02h Japanese dump, compare your files against the official **SHA-256** checksums (matching [GensokyoClub/th06](https://github.com/GensokyoClub/th06)):

| Canonical File (Kanji) | ASCII Alias | Role | Official v1.02h SHA-256 |
| :--- | :--- | :--- | :--- |
| `東方紅魔郷.exe` | *(optional reference)* | Original v1.02h executable (version check only; never executed) | `9f76483c46256804792399296619c1274363c31cd8f1775fafb55106fb852245` |
| `紅魔郷IN.DAT` | `IN.DAT` | Shared menus, sprites, shots, SFX, fonts | `65d7ee9c4303bcb39f5f08a0ceaf7004e47fccc8242fd73db54b31a911f41af0` |
| `紅魔郷MD.DAT` | `MD.DAT` | MIDI music tracks | `8f8db1918842857a63eb7c76e7f971fb931203a6239c26828304fa3ce12da911` |
| `紅魔郷ST.DAT` | `ST.DAT` | Stage backgrounds, enemies, ECL scripts, MSG dialogues | `0f834a35aef2d73b05cffecc830c017dacbcc6f11b9a0611a9da2f3970a112e7` |
| `紅魔郷CM.DAT` | `CM.DAT` | Player & bomb/bullet resources | `a899853d04e214ae4df8090bad7fd42698527027aa9dfccb4650fbb1d7828a0a` |
| `紅魔郷ED.DAT` | `ED.DAT` | Ending screens & staff roll | `3fbb51f00785c98d6b4141a7a5a303f5955df3d181d2f220c2c6e81d717e9fee` |
| `紅魔郷TL.DAT` | `TL.DAT` | Title screen & menu backgrounds | `c05f4fa755602f9369d7cebd5689cf3655ec81bb746f5b269ee0faf3d5f0a020` |
| `bgm/th06_*.wav` (+ `.pos`) | `bgm/th06_*.wav` | 17 stereo PCM soundtrack tracks + loop point files | *(varies by CD/rip)* |

Both Kanji (`紅魔郷IN.DAT`) and clean ASCII (`IN.DAT`) names are accepted automatically, and clean dumps are prioritized over `th06e_*` patched archives if both exist in the same folder.

---

## System Dependencies (Linux)

Cargo manages all Rust crates automatically, and **`th06-rs` requires zero C/C++ `-devel` packages (`alsa-lib-devel`, `libasound2-dev`, `pkg-config`, SDL, X11 headers)** to compile. Wayland (`libwayland-client.so`), Vulkan/OpenGL drivers, and ALSA audio (`libasound.so.2`) are all loaded dynamically at runtime via `dlopen`. On Fedora Workstation or inside a Silverblue `toolbox`, installing `cargo` (+ `gcc`/linker) is sufficient:

| Distribution | Build-time Packages | Runtime & Optional Japanese Fonts |
| :--- | :--- | :--- |
| **Fedora / Workstation / Silverblue `toolbox`** | `cargo` `gcc` | `wayland-libs` `mesa-vulkan-drivers` `alsa-lib` `google-droid-sans-fonts` *(usually pre-installed)* |
| **Debian / Ubuntu** | `cargo` `gcc` | `libwayland-client0` `mesa-vulkan-drivers` `libasound2t64` *(or `libasound2`)* `fonts-droid-fallback` |
| **Arch Linux** | `rust` `gcc` | `wayland` `vulkan-icd-loader` `alsa-lib` `noto-fonts-cjk` |
| **Alpine Linux (`musl`)** | `rust` `cargo` `gcc` `musl-dev` | `wayland-libs-client` `vulkan-loader` `mesa-vulkan-dri3` `alsa-lib` *(build dynamically; see below)* |

> **Missing Japanese fonts?** Building **never fails** and the game **never crashes** if Japanese TrueType fonts (`DroidSansFallbackFull.ttf` / Noto CJK) are absent on a minimal system — `th06-rs` gracefully falls back to its built-in 5×7 ASCII bitmap font.

### Alpine Linux (`musl`) Note

Because `winit` and `wgpu` load `libwayland-client.so` and `libvulkan.so` dynamically via `dlopen`, compile dynamically on `musl` targets:

```bash
RUSTFLAGS="-C target-feature=-crt-static" cargo build --release --bin th06
```

---

## Building, Verifying & Installing (User-Local, No `sudo`)

### 1. Build `th06`

```bash
cargo build --release --bin th06
```

### 2. Verify your game folder or `.zip` archive

Point `verify` at either a **directory** (any nesting depth is scanned recursively) or a **`.zip` archive**:

```bash
cargo run --release -- verify "/path/to/Touhou 6 - The Embodiment of Scarlet Devil.zip"
# or with an extracted folder:
cargo run --release -- verify "/path/to/touhou6_folder"
```

### 3. Install cleanly into `~/.local` + Desktop Entry

`install` accepts either a **folder (any directory tree)** or a **`.zip` archive**, validates all 6 `.DAT` archives, installs without root privileges, and creates an application menu entry with the `TH06` icon:

```bash
cargo run --release -- install "/path/to/Touhou 6 - The Embodiment of Scarlet Devil.zip"
```

What gets installed:
- Binary: `~/.local/bin/th06`
- Game data, saves (`score.dat`, `cfg.cfg`), and `replay/`: `~/.local/share/th06-rs/`
- Application icon: `~/.local/share/icons/hicolor/scalable/apps/th06-rs.svg`
- Desktop launcher: `~/.local/share/applications/th06-rs.desktop`

After installing, launch **Touhou 06: Embodiment of Scarlet Devil (th06-rs)** from your desktop menu or run:

```bash
th06
```

*(If you run `th06` before supplying assets, it prints terminal instructions explaining which v1.02h assets are required and how to pass them via `install` or `--assets`.)*

### Running without installing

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

---

## Controls

Both ergonomic **WASD + JKL** and classic Touhou bindings are active simultaneously:

| Action | Primary (WASD + JKL) | Classic Alternatives |
| :--- | :--- | :--- |
| Move | `W` / `A` / `S` / `D` | Arrow keys |
| Shoot / Confirm | `J` | `Z`, `Space` |
| Bomb / Cancel | `K` | `X` |
| Focus (slow movement) | `L` | `Left Shift` / `Right Shift` |
| Pause (in-game) | `Enter` | — |
| Back / Cancel (menus) | `Esc` | `K`, `X` |
| Fast-forward dialogue | `U` | `Left Ctrl` / `Right Ctrl` |
| Toggle Fullscreen | `F11` / `Alt+Enter` | — |
| Instant Quit (when paused) | `Q` | — |

---

## Graphics, Audio & Runtime Dependencies

- **Window size**: `800×600` Wayland window scaling the logical `640×480` canvas, with automatic 4:3 pillarboxed/letterboxed scaling (black bars, no widescreen stretch) in fullscreen (`F11`, `Alt+Enter`, or Options → `Mode`).
- **Graphics**: Defaults to **Vulkan** (`wgpu::Backends::VULKAN`) with automatic fallback to **OpenGL / Mesa Zink** (`wgpu::Backends::GL`). Force GL/Zink anytime with:
  ```bash
  TH06_BACKEND=gl th06
  ```
- **Audio**: Non-blocking pure-Rust runtime-ALSA (`dlopen("libasound.so.2")`) stereo mixer for WAV BGM tracks (with `.pos` loop points and fade-outs) and polyphonic sound effects (`TH06_NO_AUDIO=1` disables audio output).
- **Zero `-devel` build dependencies**: `cargo build` needs only Rust/Cargo and a linker. During `cargo build`, `build.rs` automatically checks for the Linux runtime libraries below and prints a distro-specific install command if any are missing:
  - **Wayland keyboard**: `libxkbcommon.so.0`
  - **Wayland display**: `libwayland-client.so.0`
  - **Audio**: `libasound.so.2` (plus PipeWire/PulseAudio ALSA bridge on modern desktops)
  - **Graphics**: Vulkan driver (`libvulkan.so.1`) or OpenGL/Mesa Zink (`libEGL.so.1`)
  - **Japanese CJK fonts** (optional, for crisp dialogue/Music Room text — falls back to a built-in bitmap font if absent)

  Most desktop Linux installs already include these. On minimal environments (such as a fresh Fedora Silverblue `toolbox` container or minimal Debian/Void):
  - **Fedora / Silverblue (`toolbox`)**: `sudo dnf install libxkbcommon alsa-lib pipewire-alsa` *(or simply exit `toolbox` and launch `~/.local/bin/th06` directly on the Silverblue host)*
  - **Debian / Ubuntu**: `sudo apt install libxkbcommon0 libwayland-client0 libasound2t64`
  - **Arch Linux**: `sudo pacman -S libxkbcommon wayland alsa-lib pipewire-alsa`
  - **Void Linux**: `sudo xbps-install libxkbcommon wayland alsa-lib`
  - **Alpine Linux**: `sudo apk add libxkbcommon wayland-libs-client alsa-lib`

---

## Project Layout

```text
th06-rs/
├── build.rs               # Pure-Rust Linux runtime dependency detector & distro hints
├── Cargo.toml             # Crate manifest (kept at repo root for standard Cargo/IDE tooling)
├── Cargo.lock             # Pinned pure-Rust dependency lockfile
├── LICENSE.md             # MIT License + GensokyoClub/th06 attribution
├── assets/
│   └── th06-rs.svg        # Original TH06 scalable launcher icon
├── agent_tools/           # Test utilities, integration checks & gameplay verifier
└── src/
    ├── lib.rs             # Crate root exporting engine submodules
    ├── anm/               # Sprite animation scripts, texture atlas & text rendering
    ├── assets/            # Asset resolution & Kanji/ASCII archive discovery
    ├── audio/             # DirectSound compat + runtime-ALSA (`libasound.so.2`) mixer (`output.rs`)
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

```bash
cargo fmt --check
cargo test                 # 200+ unit tests + 6 byte-exact tests
cargo build --examples     # helper utilities in agent_tools/
```

End-to-end live Wayland verification (tests title screen, menu navigation, Stage 1 gameplay, and OpenGL/Zink fallback against real assets):

```bash
python3 agent_tools/verify_gameplay.py "/path/to/touhou6_folder"
```

---

## License

Released under the **MIT License** (`LICENSE.md`), based on [GensokyoClub/th06](https://github.com/GensokyoClub/th06) (CC0 1.0 Universal). Original Touhou Project assets and music remain the property of Team Shanghai Alice and are not included in this repository.
