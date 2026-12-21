# th06-rs _(th06)_

Rust translation of the th06 (東方紅魔郷　～ the Embodiment of Scarlet Devil.) decompilation

**100% playable.** Pure safe Rust translation of [GensokyoClub/th06](https://github.com/GensokyoClub/th06)'s byte-matching C++ decompilation of **東方紅魔郷　～ the Embodiment of Scarlet Devil.** (v1.02h) for 64-bit Linux. Wayland-only, no C/C++ game code, no game data. The repository is `th06-rs`; the Cargo package and binary are `th06`.

## Install

Dependencies: Rust + `gcc`/`cc`, a Wayland session, Vulkan (or OpenGL/Mesa Zink fallback), PipeWire/PulseAudio, and optional Japanese fonts (a built-in ASCII fallback is used otherwise).

```bash
cargo build --release
cargo run --release -- install "/path/to/touhou6_assets.zip"
th06
```

`--release` is recommended for playable performance.

## Usage

```bash
th06
th06 --assets "/path/to/touhou6_folder"
```

Use `TH06_BACKEND=gl` to force OpenGL/Zink and `TH06_NO_AUDIO=1` to disable audio. Controls: `WASD` move, `J` shoot/confirm, `K` bomb/cancel, `L` focus, `I` skip dialogue, `F11`/`Alt+Enter` fullscreen, `Esc` pause; classic arrows/`Z`/`X`/`Shift` also work. USB/Bluetooth gamepads use the Xbox layout.

## Required Game Files

No game data is included. Supply your own Japanese v1.02h copy:

| File | SHA-256 |
| :--- | :--- |
| `紅魔郷IN.DAT` | `65d7ee9c4303bcb39f5f08a0ceaf7004e47fccc8242fd73db54b31a911f41af0` |
| `紅魔郷MD.DAT` | `8f8db1918842857a63eb7c76e7f971fb931203a6239c26828304fa3ce12da911` |
| `紅魔郷ST.DAT` | `0f834a35aef2d73b05cffecc830c017dacbcc6f11b9a0611a9da2f3970a112e7` |
| `紅魔郷CM.DAT` | `a899853d04e214ae4df8090bad7fd42698527027aa9dfccb4650fbb1d7828a0a` |
| `紅魔郷ED.DAT` | `3fbb51f00785c98d6b4141a7a5a303f5955df3d181d2f220c2c6e81d717e9fee` |
| `紅魔郷TL.DAT` | `c05f4fa755602f9369d7cebd5689cf3655ec81bb746f5b269ee0faf3d5f0a020` |

Also provide `bgm/th06_01.wav` … `bgm/th06_17.wav` (17 PCM tracks). ASCII names such as `IN.DAT` are accepted; `th06.exe` is never needed.

## Technologies

- Rust 2024, `#![forbid(unsafe_code)]`, no `unwrap`/`panic` lint violations.
- `winit` (Wayland-only) + pure-Rust `xkbcommon-rs`; `wgpu` (Vulkan, OpenGL fallback).
- Pure-Rust `oxisound-pulse` stereo audio over PulseAudio/PipeWire sockets.
- `ab_glyph`, `flate2` pure-Rust backend, `png`, `jpeg-decoder`; no SDL, X11, or C/C++ build dependencies.

## Thanks

- [GensokyoClub/th06](https://github.com/GensokyoClub/th06) for the byte-matching C++ decompilation.
- Team Shanghai Alice (ZUN) for *東方紅魔郷　～ the Embodiment of Scarlet Devil.*

## Contributing

Questions and pull requests are welcome in [GitHub Issues](https://github.com/nicobm/th06-rs/issues). Keep the crate 100% safe Rust and do not add copyrighted game data.

## License

MIT. See [LICENSE](LICENSE). © 2026 Nicolás (nicobm), based on GensokyoClub/th06 (CC0 1.0 Universal). Touhou Project assets remain © Team Shanghai Alice.
