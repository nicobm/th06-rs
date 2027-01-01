# th06-rs _(th06)_

Rust translation of the th06 (東方紅魔郷　～ the Embodiment of Scarlet Devil.) C++ decompilation, cross-checked against the references from [Cirno-Labs/th06](https://github.com/Cirno-Labs/th06), [GensokyoClub/th06](https://github.com/GensokyoClub/th06), and [N0zoM1z0/th06](https://github.com/N0zoM1z0/th06).

**100% playable.** Pure safe Rust translation of the **東方紅魔郷　～ the Embodiment of Scarlet Devil.** (v1.02h) C++ decompilation for 64-bit Linux. Wayland-only, no C/C++ game code, no game data. The repository is `th06-rs`; the Cargo package and binary are `th06`.

## Install

Dependencies: Rust toolchain only at build time (all Cargo crates and the build script are pure Rust; no C compiler, `git`, `ldconfig`, or fontconfig lookup required), plus a Wayland session with `libxkbcommon`, runtime `libwayland-client`, Vulkan or OpenGL/Mesa Zink, and PipeWire/PulseAudio. No external `fc-match`/`fc-list`/`gsettings`/`dbus-send` calls are used for window decorations; Japanese fonts are not needed for the game itself. The build is either pure Vulkan or pure OpenGL/EGL, never both:

```bash
# Pure Vulkan (default):
cargo build --release
# Pure OpenGL/EGL without Vulkan (for hosts without Vulkan):
cargo build --release --no-default-features --features gl
cargo run --release -- install "/path/to/touhou6_assets.zip"
th06
```

At build time `build.rs` checks for a Vulkan loader and ICD JSON on the host and warns with the exact pure-GL command when the default Vulkan-only build is requested on a machine without Vulkan. `--release` is recommended for playable performance.

## Usage

```bash
th06
th06 --assets "/path/to/touhou6_folder"
th06 --version    # th06 v1.0.0 (commit <short-hash>)
```

Use `TH06_NO_AUDIO=1` to disable audio. Controls: `WASD` move, `J` shoot/confirm, `K` bomb/cancel, `L` focus, `I` skip dialogue, `Enter` accept, `Esc` pause/back, `F11`/`Alt+Enter` fullscreen; classic arrows/`Z`/`X`/`Shift` also work. USB/Bluetooth gamepads use the Xbox layout with plug-and-play hotplug.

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
- `winit` (Wayland-only, no `sctk-adwaita`/fontconfig; `xkbcommon-dl` over runtime `libxkbcommon`); `wgpu` (pure Vulkan default, or pure OpenGL/EGL via `--no-default-features --features gl`).
- Pure-Rust `oxisound-pulse` stereo audio over PulseAudio/PipeWire sockets.
- `ab_glyph`, `flate2` pure-Rust backend, `png`, `jpeg-decoder`; no SDL, X11, C/C++ build dependencies, or vendored crates. Build-time git identity uses the pure-Rust `gix` crate.

## Translation Ledger

The generated coverage and verification ledger is documented in
[docs/TRANSLATION_LEDGER.md](docs/TRANSLATION_LEDGER.md). Percentages are
computed by `cargo run --release --bin port-ledger` from the C++ authored
function snapshot and the Rust module ledger.

<!-- PORT-LEDGER:START -->
| Measure | Functions | Authored C++ bytes |
| :--- | ---: | ---: |
| C++ reference authored functions exact | 510 / 510 (100.00%) | 241,266 / 241,266 (100.00%) |
| Rust implementation present (verified + ported + partial) | 510 / 510 (100.00%) | 241,266 / 241,266 (100.00%) |
| Rust verified by module tests | 510 / 510 (100.00%) | 241,266 / 241,266 (100.00%) |
<!-- PORT-LEDGER:END -->

## Verification Ledger

The generated verification coverage ledger is documented in
[docs/VERIFICATION_LEDGER.md](docs/VERIFICATION_LEDGER.md). Percentages are
computed by `cargo run --release --bin verify-ledger` from Rust test evidence,
required runtime scenario rows, the 113 bundled TH06 v1.02h `.rpy` recordings
in `tools/replays/` (111 exact-score verified runs spanning 647 stages — 17
World Record runs across Easy/Normal/Hard/Lunatic and Extra plus 94 additional
Reimu Normal runs — and 2 tracked desync runs), and repository guardrails.
Reproduce the 1:1 replay parity check against your local
assets with:

```bash
cargo run --release --bin replay-parity -- --assets "/path/to/touhou6_folder"
```

<!-- VERIFY-LEDGER:START -->
| Metric | Covered | Required | Coverage |
| :--- | ---: | ---: | ---: |
| Golden format / pipeline checks | 14 | 14 | 100.00% |
| Headless scenarios | 16 | 16 | 100.00% |
| Live-asset scenarios | 20 | 20 | 100.00% |
| All required scenarios | 36 | 36 | 100.00% |
| World-record replay parity (1:1) | 111 | 113 | 98.23% |
| World-record replay stages exact | 647 | 659 | 98.18% |
| Engineering guardrails | 3 | 3 | 100.00% |
<!-- VERIFY-LEDGER:END -->

## Thanks

- [Cirno-Labs/th06](https://github.com/Cirno-Labs/th06) for the primary clean-room C++ decompilation, naming, structure and replay-parity reference.
- [GensokyoClub/th06](https://github.com/GensokyoClub/th06) for the original CC0 port base, function/struct inventory and data layouts.
- [N0zoM1z0/th06](https://github.com/N0zoM1z0/th06) for strict authored-function verification, relocation inventories and two-oracle audit methodology.
- Team Shanghai Alice (ZUN) for *東方紅魔郷　～ the Embodiment of Scarlet Devil.*

## Contributing

Questions and pull requests are welcome in [GitHub Issues](https://github.com/nicobm/th06-rs/issues). Keep the crate 100% safe Rust and do not add copyrighted game data. All repository code and tooling must be written in Rust—no Python, shell or other language scripts. Contributions are accepted under GPL-3.0-only.

## License

GPL-3.0-only. See [LICENSE](LICENSE) and [NOTICE](NOTICE). © 2026 Nicolás (nicobm). Cirno-Labs/th06 (GPL-3.0), GensokyoClub/th06 (CC0 1.0 Universal), and N0zoM1z0/th06 (MIT) are used as references; incorporated code retains its upstream attribution and license terms. Touhou Project assets remain © Team Shanghai Alice.
