# TH06 v1.02h World-Record Replay Corpus

These 17 player recordings (`.rpy`) come from the
[Embodiment of Scarlet Devil world record table](https://maribelhearn.com/wr)
via the `Cirno-Labs/th06` replay corpus. They cover all four shot types
(`ReimuA`, `ReimuB`, `MarisaA`, `MarisaB`) across Easy, Normal, Hard, and
Lunatic, plus `ReimuA` on Extra (97 stages total).

`manifest.json` retains each recording's source URL, credited player, date,
shot type, difficulty, expected final score, and SHA-1 hash. The recordings
belong to their respective players and contain only player input streams and
metadata—no copyrighted game assets.

Run full 1:1 behavioral parity verification against your local TH06 assets:

```bash
cargo run --release --bin replay-parity -- --assets /path/to/touhou6_assets
```
