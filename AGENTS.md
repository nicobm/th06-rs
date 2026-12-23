# Agent instructions

## Source of truth

- Primary C++ reference: [Cirno-Labs/th06](https://github.com/Cirno-Labs/th06) (GPL-3.0, behavior, names, structure and replay parity).
- Additional references: [GensokyoClub/th06](https://github.com/GensokyoClub/th06) (CC0, original port base and data layouts) and [N0zoM1z0/th06](https://github.com/N0zoM1z0/th06) (MIT, strict byte/relocation audit methodology).
- This repository (`th06-rs`) is a pure-Rust port. Keep it safe Rust: `#![forbid(unsafe_code)]` and the crate's `unwrap`/`panic` clippy denies must stay satisfied.
- All code, tools, generators, tests, scripts and automation in this repository must always be written in Rust, the only programming language used here. Do not add Python, shell, JavaScript, Perl or any other language scripts; add a Cargo binary/example/test under `tools/` or `src/` instead.
- Compare functions, opcodes, states and mechanics directly against the C++ reference. Do not invent rules or "improve" game behavior.
- Keep the existing architecture, module layout, naming and style.
- Add or update tests for pure logic, formats, replay, ECL, RNG, collisions and edge cases when behavior changes.
- Avoid long visual-debugging loops: use the C++ source, logs and tests to isolate differences. Inspect captures only when verifying rendering or UI.

## Workflow

- Read this file and inspect neighboring code before editing.
- Make focused changes consistent with the local style.
- Verify before committing:

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release
cargo run --release --bin port-ledger -- --check
cargo run --release --bin verify-ledger -- --check
```

- If the C++ checkout is available locally, also validate the snapshot:

```bash
cargo run --release --bin port-ledger -- --reference /path/to/th06-reference --check
```

- Commit in English with a summary and technical description. Do not push.

## Translation ledger

Ledger files:

- `tools/port-ledger/ledger.tsv`: C++ module -> Rust target(s), status and notes.
- `tools/port-ledger/cxx-authored.csv`: aggregated snapshot of authored byte-exact C++ functions and bytes per module.
- `tools/bin/port-ledger.rs`: Rust generator/validator.
- `docs/TRANSLATION_LEDGER.md`: methodology, reference limitations and generated module table.
- `README.md`: generated **Translation Ledger** summary section.

Allowed statuses in `ledger.tsv`:

- `verified`: Rust implementation exists and at least one mapped target has tests (`#[test]` or `#[cfg(test)]`).
- `ported`: Rust implementation exists and is wired, but does not meet the `verified` test rule (or is platform/startup wiring).
- `partial`: Rust implementation exists with a known approximation or difference; explain it in `notes`.
- `excluded`: debug/test/non-runtime C++ code intentionally not ported; use `-` as target and explain in `notes`.

The `th06` reference does not publish th10-style `functions.csv`, `function-origins.csv` or `matches.csv`; its inventory comes from `config/mapping.csv` up to the third-party boundary `0x43d160`, `config/implemented.csv` and `config/ghidra_ns_to_obj.csv`. Do not claim more precision than that; document any change to the reference in `docs/TRANSLATION_LEDGER.md`.

Whenever a translation, file move, test, approximation or parity change happens:

1. Update the matching row(s) in `tools/port-ledger/ledger.tsv` in the same change.
2. If C++ coverage changed, refresh `tools/port-ledger/cxx-authored.csv` from the reference checkout and validate with `--reference`.
3. Regenerate docs with `cargo run --release --bin port-ledger -- --write`.
4. Verify with `cargo run --release --bin port-ledger -- --check`.
5. Never hand-edit the generated marker blocks in `README.md` or `docs/TRANSLATION_LEDGER.md`.
6. Do not inflate statuses: coverage percentage is translated C++ code, not proof of full semantic/behavioral correctness.

A change is not finished until it compiles, tests pass, clippy passes, the ledger passes `--check`, the touched module row reflects its real state, and the commit is in English without pushing.

## Verification ledger

The complementary verification ledger tracks golden format/pipeline coverage, required headless/live-asset scenarios and engineering guardrails:

- `tools/verify-ledger/formats.tsv`: required format/pipeline checks mapped to real Rust test functions.
- `tools/verify-ledger/scenarios.tsv`: required headless and live-asset scenarios mapped to tests or `verify_gameplay` cases (`-` marks uncovered gaps).
- `tools/bin/verify-ledger.rs`: Rust generator/validator.
- `docs/VERIFICATION_LEDGER.md`: methodology and generated verification tables.
- `README.md`: generated **Verification Ledger** summary section.

When adding or renaming tests, gameplay cases, formats or scenarios, update the matching TSV row with the real evidence, then run:

```bash
cargo run --release --bin verify-ledger -- --write
cargo run --release --bin verify-ledger -- --check
```

Do not mark a scenario covered from a test that does not exist or invent coverage numbers; `-` rows are honest documented gaps. Run `cargo test` and `verify_gameplay` with real assets to prove the listed evidence passes.

## Interactive live testing vs headless verification

- When improving actual game features/behavior and doing live tests or playtests, the human participates and watches the screen. Use the normal visible Wayland window and do **not** set `TH06_HEADLESS` or `TH06_FAST_FRAMES`.
- The headless/fast-forward mode (`TH06_HEADLESS=1`, `TH06_FAST_FRAMES=1`) exists **only for automated verification tests backing the Verification Ledger** (`tools/verify_gameplay.rs` / `verify_gameplay` cases and verification captures). It must not be used for manual debugging, interactive sessions, or gameplay work where a person needs to observe or intervene.
- The test-only environment hooks must leave the normal visible game path unchanged when unset.
