# TH06 v1.02h Replay Corpus

This directory bundles 113 player recordings (`.rpy`) of TH06 v1.02h:

- The 17 World Record recordings from the
  [Embodiment of Scarlet Devil world record table](https://maribelhearn.com/wr)
  via the `Cirno-Labs/th06` replay corpus. They cover all four shot types
  (`ReimuA`, `ReimuB`, `MarisaA`, `MarisaB`) across Easy, Normal, Hard, and
  Lunatic, plus `ReimuA` on Extra (93 stages).
- 30 additional Reimu Normal recordings (`ReimuA` and `ReimuB`) from the
  user-provided `normal reimu replays EoSD.zip` bundle (179 stages, including
  one 5-stage run).
- 66 additional Reimu Normal recordings (`ReimuA` and `ReimuB`) from the
  user-provided `more touhou 6 reimu normal replays.zip` bundle (375 exact
  stages across the 64 passing runs; two `ReimuB` runs are known desyncs).

All 113 files are v1.02h (`T6RP` version `0x0102`). 111 pass exact-score
`replay-parity` verification (647 stages exact); `th6_ud1614.rpy` and
`th6_ud2015.rpy` are tracked as `desync` in the verification ledger because
the engine currently ends them in a premature game over in Stage 2 and Stage 4
respectively. Ten th06nc remake replays (`0x010f`) from the first bundle were
excluded because they do not match the v1.02h format.

`manifest.json` retains each recording's provenance, credited player, date,
shot type, difficulty, expected final score, and SHA-1 hash. The recordings
belong to their respective players and contain only player input streams and
metadata—no copyrighted game assets.

Run full 1:1 behavioral parity verification against your local TH06 assets:

```bash
cargo run --release --bin replay-parity -- --assets /path/to/touhou6_assets
```
