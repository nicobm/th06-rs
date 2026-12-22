# Translation ledger

This ledger measures how much of the C++ reference reconstruction is covered
by the Rust port, and how much of that coverage is backed by Rust module tests.
It is computed by the Rust tool `tools/bin/port-ledger.rs`; no Python, shell
scripting or manual counting is used for the published numbers.

## What the percentages mean

The denominator is the set of **authored, byte-exact functions** recorded by
the reference C++ repository (`GensokyoClub/th06`). The bundled snapshot
`tools/port-ledger/cxx-authored.csv` contains their aggregate function and
machine-code byte counts per C++ module.

Unlike the `th10` reference repository, `GensokyoClub/th06` does not publish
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
the `zwave` DirectSound device layer uses the pure-Rust `oxisound` mixer,
`MidiOutput` keeps the parser and message packing and drives a pure-Rust
software synthesizer for MIDI mode but does not reproduce the WinMM synthesizer
timbre, and `TextHelper` rasterizes its GDI `DrawText`/`TextOut`
calls into DIB sections with `ab_glyph` or a bitmap fallback instead of the
original Win32 font pipeline. These are recorded as `partial`. The `main`
module is `verified`: its Win32/Direct3D8 window calls are backed by the
Wayland/wgpu platform, and tests plus live asset gameplay verification cover
the frame loop, device retry/recovery, present and single-instance paths.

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
cargo run --release --bin port-ledger -- --reference /path/to/GensokyoClub/th06 --check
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
| Rust verified by module tests | 442 / 510 (86.67%) | 226,539 / 241,266 (93.90%) |
| Rust ported (not unit-verified per module) | 0 / 510 (0.00%) | 0 / 241,266 (0.00%) |
| Rust partial / approximate | 68 / 510 (13.33%) | 14,727 / 241,266 (6.10%) |
| Excluded (debug-only C++ code) | 0 / 510 (0.00%) | 0 / 241,266 (0.00%) |

### Per-module ledger

| C++ module | Rust target(s) | Status | Functions | Bytes | Notes |
| :--- | :--- | :--- | ---: | ---: | :--- |
| `MainMenu` | `src/screens/main_menu.rs`<br>`src/screens/shims.rs` | verified | 21 | 20,301 | Title, options, replay browser, difficulty/character selection, cursor and configuration flows |
| `ResultScreen` | `src/screens/result_screen.rs`<br>`src/screens/shims.rs` | verified | 24 | 17,904 | Score.dat parsing/writing, rankings, name entry, replay save/load and result menu flows |
| `AnmManager` | `src/anm/anm_manager.rs`<br>`src/anm/shims.rs`<br>`src/game/anm_vm.rs`<br>`src/game/anm_idx.rs`<br>`src/compat/d3dx.rs` | verified | 37 | 17,687 | ANM archive loading, VM opcodes, sprites, draw transforms, surfaces and text/surface helpers; GPU state bridged to the wgpu platform |
| `Gui` | `src/ui/gui.rs`<br>`src/ui/shims.rs` | verified | 29 | 17,049 | HUD, spellcard and MSG dialogue VM, portraits, bonus panels and pause/result state |
| `EclManager` | `src/combat/ecl_manager.rs`<br>`src/combat/enemy.rs` | verified | 16 | 16,943 | ECL bytecode VM, tagged stack, arithmetic, jumps and host opcodes |
| `Player` | `src/player/player.rs`<br>`src/player/shims.rs` | verified | 30 | 16,910 | Movement, options, shots, collision, bombs, death/respawn and draw routines |
| `BulletManager` | `src/combat/bullet.rs`<br>`src/combat/shims.rs` | verified | 17 | 15,821 | Bullet and laser pools, spawn patterns, EX state machine, graze/cancel items and draw passes |
| `EnemyEclInstr` | `src/combat/enemy_ecl_instr.rs` | verified | 17 | 10,587 | Seventeen boss and stage EX instructions with original difficulty branches and bugs |
| `EnemyManager` | `src/combat/enemy_manager.rs`<br>`src/combat/enemy.rs`<br>`src/combat/shims.rs` | verified | 18 | 9,540 | Enemy slots, ECL timeline, spell effects, callbacks and drops |
| `AsciiManager` | `src/ui/ascii_manager.rs`<br>`src/ui/shims.rs` | verified | 21 | 9,398 | ASCII queues, popups, StageMenu pause/retry menus, formatting and glyph selection |
| `Global` | `src/core/chain.rs`<br>`src/core/global.rs`<br>`src/core/rng.rs`<br>`src/core/zun_math.rs`<br>`src/system/controller.rs`<br>`src/system/main_loop.rs`<br>`src/compat/d3dx.rs` | verified | 34 | 8,782 | Chain, RNG, error context, file-system helpers, controller input, D3DX math and running-instance guard; Linux input backend replaces Win32/DirectInput |
| `BombData` | `src/combat/bomb_data.rs` | verified | 9 | 8,352 | Reimu and Marisa bomb calc/draw routines, damage regions, timers and ANM scripts |
| `Supervisor` | `src/system/supervisor.rs`<br>`src/system/shims.rs` | verified | 23 | 6,913 | Configuration, PBG3 archive setup, state machine, chain registration, audio selection and frame timing |
| `Stage` | `src/player/stage.rs`<br>`src/player/shims.rs` | verified | 12 | 6,722 | STD stage-data interpreter, object scripts, camera/fog helpers and draw passes |
| `zwave` | `src/audio/zwave.rs`<br>`src/audio/dsound_shim.rs`<br>`src/audio/output.rs` | partial | 29 | 6,715 | DirectSound COM/WinMM device layer is replaced by an inert shim plus the pure-Rust oxisound mixer; WAV format parsing, buffer state and class control flow are implemented and tested |
| `Ending` | `src/screens/ending.rs`<br>`src/screens/shims.rs` | verified | 10 | 6,179 | Staff-roll opcode interpreter, fades, ending selection, parser and chain callbacks |
| `MidiOutput` | `src/sound/midi_output.rs`<br>`src/sound/shims.rs`<br>`src/audio/output.rs` | partial | 28 | 5,729 | MIDI file parsing, delta-time decoding, timer pumping, message packing and a pure-Rust software synthesizer now drive MIDI-mode playback through oxisound; the original WinMM MIDI device and synthesizer timbre are approximated rather than reproduced |
| `main` | `src/system/main_loop.rs`<br>`src/system/shims.rs`<br>`src/platform/mod.rs` | verified | 8 | 5,510 | WinMain/GameWindow frame loop, present/device recovery, window procedure and state wiring on the Wayland/winit + wgpu platform; tests cover frame/time helpers, window placement, device retry/init/present paths, single-instance guard and live asset gameplay |
| `SoundPlayer` | `src/sound/sound_player.rs`<br>`src/sound/shims.rs`<br>`src/audio/output.rs`<br>`src/audio/dsound_shim.rs` | verified | 14 | 4,626 | Sound queues, WAV/BGM loading, loop points, fades and SE/BGM playback through the pure-Rust oxisound mixer |
| `EffectManager` | `src/game/effect_manager.rs`<br>`src/game/effect.rs` | verified | 15 | 4,465 | Particle pool, effect callbacks, spawning, update and draw jobs |
| `GameManager` | `src/system/game_manager.rs` | verified | 13 | 4,443 | Stage lifecycle, score/config state, camera setup and update/draw chain callbacks |
| `ItemManager` | `src/game/item_manager.rs` | verified | 5 | 4,261 | Item pool, gravity, attraction, pickup, power conversion and draw routines |
| `MusicRoom` | `src/game/music_room.rs` | verified | 8 | 3,956 | Music room menu, track selection, comments parser and chain callbacks |
| `ReplayManager` | `src/replay/manager.rs`<br>`src/replay/file_format.rs`<br>`src/replay/shims.rs`<br>`src/game/replay_data.rs` | verified | 11 | 3,918 | Replay recording, playback, fast-forward, stage snapshots, checksum/obfuscation and on-disk format |
| `ScreenEffect` | `src/game/screen_effect.rs`<br>`src/game/shims.rs` | verified | 11 | 2,910 | Fade in/out, screen shake, viewport and rectangle draw jobs |
| `TextHelper` | `src/sound/text_helper.rs`<br>`src/anm/shims.rs`<br>`src/sound/shims.rs` | partial | 11 | 2,283 | Buffer allocation, format conversion, alpha inversion and draw sequencing are ported, and the GDI DrawText/TextOut calls now rasterize glyphs into DIB sections with a pure-Rust ab_glyph/bitmap fallback instead of the original Win32 font pipeline |
| `Pbg3Archive` | `src/pbg3/pbg3_archive.rs`<br>`src/pbg3/pbg3_entry.rs` | verified | 9 | 1,651 | PBG3 header parsing, entry lookup, LZSS decompression and archive loading |
| `Pbg3Reader` | `src/pbg3/pbg3_reader.rs` | verified | 12 | 721 | Bit-level PBG3 archive reader, seeks, offset and checksum tracking with module-local bit-stream and file round-trip tests |
| `FileAbstraction` | `src/pbg3/file_abstraction.rs` | verified | 12 | 700 | Win32 file API wrapper mapped to safe std::fs handles while preserving open/read/write/seek semantics |
| `IPbg3Reader` | `src/pbg3/ipbg3_reader.rs` | verified | 6 | 290 | Base archive reader trait, varint/string decoding and shared virtual method defaults |
<!-- TRANSLATION-LEDGER:END -->
