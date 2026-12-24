# Handover: EaRA replay parity

> Historical note: this handover was written on the former `cirno-rewrite`
> branch, which has since been folded into `main`. The observations and next
> steps below are retained for reference; re-run the replay corpus against
> current `main` to confirm EaRA parity.

Status as of 2026-12-23 (historical, on `cirno-rewrite`):

## Current state

- 16 of 17 reference replays pass with exact expected final scores.
- Only `th6_udEaRA.rpy` (Easy / ReimuA) was still failing at the time of this
  handover.
- This commit keeps three intended reference-parity fixes and removes all
  temporary replay-debug instrumentation:
  - `Rng::get_random_f32` uses the explicit `4_294_967_296.0_f32` denominator.
  - ReimuA homing speed increment is `0.33333334f32`.
  - ECL `PlayerPosX/Y/Z` operands map to explicit axis indices `0/1/2` in
    `ResolveOperand` and `math_inc_dec_readonly`, with a regression test.
- The branch was not to be merged into `main` until EaRA parity was fixed.

## EaRA stage 5 oracle and observations

- Stage 5 start matches the replay header exactly:
  - seed `0x8aca` (35530), power `128`, lives `4`, bombs `1`, rank `20`,
    combo `0`/`30`, items total `475`, score `105700900`.
- Expected stage 5 end score: `151209550`.
- Expected stage 5 input length: last stored input frame `21633`.
- Replay header RNG oracle after stage 5 (calls made by `SaveReplay`):
  - `key` range-128 result = `66` (stored byte `130`),
    `randomByte` = `127`, `randomFill[0]` = `243`,
    `randomFill[1]` = `192`.
  - Candidate end seeds:
    `0x8033, 0x80f3, 0x8113, 0x8393, 0x83d3, 0xb453, 0xb4b3, 0xb573`.
  - Corresponding generation indices from stage-start seed `0x8aca`:
    `56645, 54789, 9879, 49412, 34250, 23890, 7274, 38668`
    (mod 65536; RNG period is 65536).
- Current normal run dies at stage-5 frames:
  - `1570` at `(195.147, 45.657)` from aimed bullets script `0x203`.
  - `2234` at `(8.000, 271.431)` from a bullet spawned at frame `2073`,
    script `0x202`, timer `146`, speed `1.122`, angle `2.866`.
  - `2643`, `3026`, `3653`; game over around `3685`, final score
    `108845750`.
- The frame-1570 death is almost certainly intended (opening bomb at frame
  ~213, then death to refill bombs, matching similar Easy routes).
- Input at frame `2288` is `0x083` (right + bomb + shoot). It looks like an
  intentional third bomb while alive; our run dies at `2234` and misses it.
  This implies the frame-2234 hit is the first clearly wrong outcome, or the
  result of an earlier divergence.
- Skip-death-at-2234 diagnostic still fails: stage-5 end score `109382270`,
  seed `0xac08`, gen `15554`; not a header candidate.
- RNG-call shifts at frame 2073 over a sparse range `[-200, 200]` never
  produced the expected score or a header candidate
  (`/tmp/opencode/shift_results.txt`). This is not enough to rule out an RNG
  offset, but also points at earlier non-RNG state divergence.

## What was already verified

- All ReimuA shot tables are bit-exact against Cirno.
- Stage-5 start seed/state matches the replay header.
- RNG call sites observed in stage-5 frames 1800-2075 match expected
  mechanics: random sprite opcode 16, effect `Drift`/`DriftFast`, bullet
  random aim, ECL `op77` delayed shoot interval, `DropItems`, bomb orb spawn,
  and screen-shake RNG.
- Full stage-5 RNG trace for frames 0-2300 was captured with temporary
  instrumentation (now removed):
  - First calls: 2 `EnemyManager` AddedCallback calls at frame 0, then 7 orb
    spawn calls at frames 294..390.
  - No other RNG calls before frame 441 (timeline spawn at `t=440`).
- Stage 5 ECL timeline/enemy events up to frame ~2300 were logged; no
  `op121`/`op122` occurs before frame ~3373.
- Player movement from replay inputs matches the C++ formulas.

## Useful temporary artifacts in `/tmp/opencode`

These are outside the repository and may disappear; regenerate if needed.

- `/tmp/opencode/eatra_full_rng.log`: full stage-5 RNG/ECL/player trace up
  to frame 2300 (from the temporary instrumentation removed before commit).
- `/tmp/opencode/rng_by_frame.txt`: per-frame RNG call-source summary.
- `/tmp/opencode/trace_rng_th6_udEa*.log`: per-replay reference traces from
  earlier verification runs.
- `/tmp/opencode/trace_ra.log`, `/tmp/opencode/randspr.log`,
  `/tmp/opencode/trace_op_th6_udEaRA.log`: older EaRA diagnostic traces.
- `/tmp/opencode/shift_results.txt`: frame-2073 RNG-shift scan results.
- `/tmp/opencode/replay_info.rs` + binary: decodes replay stage headers and
  last input frames.
- `/tmp/opencode/replay_inputs.rs` + binary: dumps replay input changes.
- `/tmp/opencode/th06-cirno/src/`: primary Cirno-Labs/th06 C++ reference.
- `/tmp/opencode/th06-cxx/src/`: GensokyoClub C++ reference.
- `/tmp/opencode/replay_test/`: sandbox assets used for headless runs.

## Suggested next steps

1. Focus on the first divergence before frame 2234. Re-add a minimal,
   env-gated diagnostic only if needed, then remove it before committing.
2. Compare the deterministic frame-441..469 opening sequence against the C++
   formulas: bomb orb spawn positions/velocities from seed `0x8aca`, sub-0
   enemies spawned at timeline `t=440`, orb hit timing, `hitCounter` particle
   spawns at frames 459/463/464/466/467, orb burst at 469, and screen shake.
3. Re-check code paths unique to this replay:
   - item collection crossing full power during the second bomb (deferred
     `ClearAllToItems` handling in `ItemManager`),
   - ReimuA bomb orb hit/effect timing and full-power bullet cancellation,
   - ReimuA homing target/shot interactions,
   - ECL branches/opcodes reached only after the frame-1570 death.
4. Test candidate fixes by running EaRA to completion and checking:
   - final score `151209550`,
   - final RNG seed in the candidate set above.
5. Re-run all 17 replays with exact final scores.
6. Run verification before committing:
   ```bash
   cargo test
   cargo clippy --all-targets -- -D warnings
   cargo build --release
   cargo run --release --bin port-ledger -- --check
   cargo run --release --bin verify-ledger -- --check
   ```
7. Commit in English; originally this work stayed on `cirno-rewrite` and was
   not pushed or merged into `main` until EaRA parity was fixed.

## Headless replay run pattern

```bash
cp /tmp/opencode/th06-cirno/replays/th6_udEaRA.rpy \
  /tmp/opencode/replay_test/replay/th6_udEaRA.rpy
cd /tmp/opencode/replay_test
TH06_ASSETS_DIR=/tmp/opencode/replay_test \
TH06_HEADLESS=1 TH06_FAST_FRAMES=1 TH06_NO_AUDIO=1 \
TH06_EXIT_AFTER_FRAMES=120000 \
TH06_SCRIPT_KEYS='90-93:shoot,115-118:down,135-138:down,160-163:shoot,285-288:shoot,340-343:shoot' \
/home/vm/Documentos/GitHub/th06-rs/target/release/th06
```

Run replay processes sequentially; the single-instance guard rejects parallel
runs unless explicitly overridden in temporary diagnostics.
