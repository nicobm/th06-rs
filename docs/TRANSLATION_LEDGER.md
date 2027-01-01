# Translation ledger

This ledger measures how much of the C++ reference reconstruction is covered
by the Rust port, and how much of that coverage is backed by Rust module tests.
It is computed by the Rust tool `tools/bin/port-ledger.rs`; no Python, shell
scripting or manual counting is used for the published numbers.

The port uses three C++ references: [Cirno-Labs/th06](https://github.com/Cirno-Labs/th06)
(GPL-3.0, primary behavior, naming, layout and replay-parity reference),
[GensokyoClub/th06](https://github.com/GensokyoClub/th06) (CC0, original port
base and data-layout reference), and [N0zoM1z0/th06](https://github.com/N0zoM1z0/th06)
(MIT, strict authored-function and relocation audit reference).

## What the percentages mean

The denominator is the set of **authored, byte-exact functions** recorded by
the reference C++ repository. The bundled snapshot
`tools/port-ledger/cxx-authored.csv` contains their aggregate function and
machine-code byte counts per C++ module.

Unlike the `th10` reference repository, the th06 reference does not publish
`config/functions.csv`, `config/function-origins.csv`, or `config/matches.csv`.
Its authoritative inventory is:

- `config/mapping.csv`: the address-ordered function table with name, address
  and size. The ledger uses the first 510 entries up to the third-party
  library boundary at `0x43d160`, matching
  `scripts/update_decompile_stats.py`.
- `config/implemented.csv`: the 510 reference functions marked as implemented.
- `config/ghidra_ns_to_obj.csv`: the translation-unit mapping used to attribute
  functions to C++ modules. Modern class-qualified names fall back to their
  class token, and a small explicit alias table covers renamed or inline
  helpers (`AnmVmBase::Initialize`, `Ending_RegisterChain`,
  `UpdateSpellEffects`, `BulletBase::BulletBase`). The two static `DebugPrint`
  copies are attributed to the preceding object in the address-ordered table
  (`Global` and `ResultScreen`).

At reference commit `c1000abb`, `scripts/update_decompile_stats.py` reports
100.0% functions implemented and 100.0% byte accuracy for those 510 functions.
Because that repository has no per-function origin/match ledger, the snapshot
treats its 510-function game boundary as the authored exact set claimed by that
100% status and sums the per-function sizes from `mapping.csv`. This is a
documented limitation: the ledger cannot independently re-classify per-function
origins or re-run the PE byte comparison without the original executable and
build artifacts. `--reference` validates the boundary, module attribution,
byte totals and `implemented.csv` count against a local checkout. Supporting
translation units that have no functions before the game boundary (for example
`LzEncode`, `IPbg3Writer`, `Pbg3Writer`, and `MemoryPbg3Reader`) are outside the
denominator even though their Rust implementations exist.

Each C++ module is mapped to one or more Rust targets in
`tools/port-ledger/ledger.tsv` with one of four conservative statuses:

- `verified`: a Rust implementation exists and at least one mapped Rust target
  contains automated tests (`#[test]` or `#[cfg(test)]`).
- `ported`: a Rust implementation exists and is wired, but the module does not
  meet the `verified` test rule or is platform I/O/startup wiring rather than a
  unit-tested translation unit.
- `partial`: a Rust implementation exists with a known approximation,
  replacement, or incomplete fidelity detail. The limitation is recorded in
  the notes.
- `excluded`: debug-only or non-runtime C++ code intentionally not ported.

The `Rust implementation present` row is the sum of `verified`, `ported`, and
`partial`. The `Rust verified` row counts only `verified`. A high coverage
percentage is a measure of translated C++ source, not a proof of identical
runtime behavior; correctness still relies on `cargo test`, real-asset checks,
and gameplay verification.

In particular, the platform-oriented layers call into pure-Rust replacements:
`zwave` uses a pure-Rust DirectSound buffer model with the `oxisound` mixer;
`MidiOutput` drives a pure-Rust software synthesizer fed by the
frame-pumped timer; and `TextHelper` rasterizes its GDI `DrawText`/`TextOut`
calls into DIB sections with `ab_glyph` or a bitmap fallback. The original
Windows APIs are therefore replaced by tested Linux backends rather than
omitted behavior. The `main` module is `verified`: its Win32/Direct3D8 window
calls are backed by the Wayland/wgpu platform, and tests plus live asset
gameplay verification cover the frame loop, device retry/recovery, present and
single-instance paths.

## How to run it

Run from the repository root:

```bash
# Print the summary table
cargo run --release --bin port-ledger

# Regenerate README.md and this document
cargo run --release --bin port-ledger -- --write

# CI-style check that generated sections are current
cargo run --release --bin port-ledger -- --check

# Also validate the bundled C++ snapshot against a local reference checkout
cargo run --release --bin port-ledger -- --reference /path/to/th06-reference --check
```

When C++ coverage changes, update `tools/port-ledger/cxx-authored.csv` from the
reference checkout (`config/mapping.csv` joined with
`config/ghidra_ns_to_obj.csv`, stopping at `0x43d160`), adjust
`tools/port-ledger/ledger.tsv`, then run `--write` and `--check`.

## Generated ledger

<!-- TRANSLATION-LEDGER:START -->
> Generated by `cargo run --release --bin port-ledger -- --write`. Do not edit the table manually.

### Summary

| Measure | Functions | Authored C++ bytes |
| :--- | ---: | ---: |
| C++ reference authored functions exact | 510 / 510 (100.00%) | 241,266 / 241,266 (100.00%) |
| Rust implementation present (verified + ported + partial) | 510 / 510 (100.00%) | 241,266 / 241,266 (100.00%) |
| Rust verified by module tests | 510 / 510 (100.00%) | 241,266 / 241,266 (100.00%) |

### Per-module ledger

| C++ module | Rust target(s) | Status | Functions | Bytes | Notes |
| :--- | :--- | :--- | ---: | ---: | :--- |
| `MainMenu` | `src/mainmenu.rs`<br>`src/unsorted.rs` | verified | 21 | 20,301 | Title, options, replay browser, difficulty/character selection, cursor and configuration flows; options defaults preserve the live window mode and Key Config accepts ESC as a bindable key with swap semantics |
| `ResultScreen` | `src/resultscreen.rs`<br>`src/unsorted.rs` | verified | 24 | 17,904 | Score.dat parsing/writing, rankings, name entry, replay save/load and result menu flows |
| `SpriteEngine` | `src/spriteengine.rs`<br>`src/common.rs` | verified | 37 | 17,687 | ANM archive loading, VM opcodes, sprites, draw transforms, surfaces and text/surface helpers; GPU state bridged to the wgpu platform |
| `Gui` | `src/gui.rs`<br>`src/unsorted.rs` | verified | 29 | 17,049 | HUD, spellcard and MSG dialogue VM, portraits, bonus panels and pause/result state |
| `EclManager` | `src/enemyscript.rs`<br>`src/enemy.rs` | verified | 16 | 16,943 | ECL bytecode VM, tagged stack, arithmetic, jumps and host opcodes |
| `Player` | `src/player.rs` | verified | 30 | 16,910 | Movement, options, shots, collision, bombs, death/respawn and draw routines |
| `BulletManager` | `src/bullet.rs`<br>`src/unsorted.rs` | verified | 17 | 15,821 | Bullet and laser pools, spawn patterns, EX state machine, graze/cancel items and draw passes |
| `EnemyEclInstr` | `src/enemyscriptpattern.rs` | verified | 17 | 10,587 | Seventeen boss and stage EX instructions with original difficulty branches and bugs |
| `EnemyManager` | `src/enemy.rs`<br>`src/unsorted.rs` | verified | 18 | 9,540 | Enemy slots, ECL timeline, spell effects, callbacks and drops |
| `AsciiText` | `src/ascii.rs`<br>`src/unsorted.rs` | verified | 21 | 9,398 | ASCII queues, popups, PauseMenu pause/retry menus, formatting and glyph selection |
| `Global` | `src/chain.rs`<br>`src/system.rs`<br>`src/rng.rs`<br>`src/utils.rs`<br>`src/common.rs` | verified | 34 | 8,782 | Chain, RNG, error context, file-system helpers, controller input, D3DX math and running-instance guard; Linux input backend replaces Win32/DirectInput |
| `BombData` | `src/bomb.rs` | verified | 9 | 8,352 | Reimu and Marisa bomb calc/draw routines, damage regions, timers and ANM scripts |
| `Supervisor` | `src/system.rs` | verified | 23 | 6,913 | Configuration, PBG3 archive setup, state machine, chain registration, audio selection and frame timing; startup always forces fullscreen while preserving other saved settings; tracks whether config came from file or defaults for startup diagnostics |
| `Stage` | `src/stage.rs`<br>`src/player.rs` | verified | 12 | 6,722 | STD stage-data interpreter, object scripts, camera/fog helpers and draw passes |
| `zwave` | `src/dsutil.rs` | verified | 29 | 6,715 | DirectSound COM moves to the pure-Rust buffer/device layer plus oxisound mixer; WAV parsing, classes, buffer positions, volume, looping, notifications, streaming and control flow are implemented and tested; exposes synchronous stream status, SFX clip count and TH06_AUDIO_DEBUG diagnostics; creates or repairs the 256-byte PulseAudio cookie before opening the native output stream |
| `Ending` | `src/ending.rs`<br>`src/unsorted.rs` | verified | 10 | 6,179 | Staff-roll opcode interpreter, fades, ending selection, parser and chain callbacks |
| `MidiOutput` | `src/sound.rs`<br>`src/dsutil.rs` | verified | 28 | 5,729 | WinMM MIDI output is replaced by the pure-Rust software synthesizer fed by the frame-pumped multimedia timer; file parsing, delta timing, looping, fades, channel state, pitch bend, message packing and playback are implemented and tested |
| `main` | `src/system.rs`<br>`src/platform.rs` | verified | 8 | 5,510 | WinMain/GameWindow frame loop, present/device recovery, window procedure and state wiring on the Wayland/winit + wgpu platform using sctk's pure-Rust fallback window frame (no sctk-adwaita/fontconfig or external fc-match/gsettings/dbus-send calls); build identity is read with pure-Rust gix (no git/ldconfig subprocess); 640x480 logical offscreen scene blit handles 4:3 scaling with lower fill cost; tests cover frame/time helpers, canvas fit, key rebinding, window placement, device retry/init/present paths, single-instance guard and live asset gameplay; prints seven-line startup subsystem diagnostics before the title screen and writes one bounded startup-failure.log only when a startup check fails |
| `SoundPlayer` | `src/sound.rs`<br>`src/dsutil.rs` | verified | 14 | 4,626 | Sound queues, WAV/BGM loading, loop points, fades and SE/BGM playback through the pure-Rust oxisound mixer; gated TH06_AUDIO_DEBUG logs cover BGM/SFX load, decode errors and playback start/stop/fade |
| `EffectManager` | `src/effect.rs` | verified | 15 | 4,465 | Particle pool, effect callbacks, spawning, update and draw jobs |
| `GameManager` | `src/gamemanager.rs` | verified | 13 | 4,443 | Stage lifecycle, score/config state, camera setup and update/draw chain callbacks |
| `ItemManager` | `src/item.rs` | verified | 5 | 4,261 | Item pool, gravity, attraction, pickup, power conversion and draw routines |
| `MusicRoom` | `src/musicscreen.rs` | verified | 8 | 3,956 | Music room menu, track selection, comments parser and chain callbacks |
| `ReplayManager` | `src/replay.rs`<br>`src/unsorted.rs` | verified | 11 | 3,918 | Replay recording, playback, fast-forward, stage snapshots, checksum/obfuscation and on-disk format; 113 bundled v1.02h replays tracked by replay-parity (111 verified, 2 known desyncs) |
| `ScreenEffect` | `src/screeneffect.rs`<br>`src/unsorted.rs` | verified | 11 | 2,910 | Fade in/out, screen shake, viewport and rectangle draw jobs |
| `TextHelper` | `src/textsurface.rs`<br>`src/spriteengine.rs`<br>`src/sound.rs` | verified | 11 | 2,283 | Win32 GDI calls are replaced by a pure-Rust ab_glyph/bitmap rasterizer over DIB sections; buffer allocation, pixel formats, alpha inversion, DrawText/TextOut, surface copy and the RenderTextToTexture pipeline are implemented and tested |
| `DatArchive` | `src/archive.rs` | verified | 9 | 1,651 | PBG3 header parsing, entry lookup, LZSS decompression and archive loading |
| `FileBitStream` | `src/filebitstream.rs` | verified | 12 | 721 | Bit-level PBG3 archive reader, seeks, offset and checksum tracking with module-local bit-stream and file round-trip tests |
| `File` | `src/file.rs` | verified | 12 | 700 | Win32 file API wrapper mapped to safe std::fs handles while preserving open/read/write/seek semantics |
| `BitStream` | `src/bitstream.rs` | verified | 6 | 290 | Base archive reader trait, varint/string decoding and shared virtual method defaults |
<!-- TRANSLATION-LEDGER:END -->
