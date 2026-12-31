# Replay parity desync investigation

Status: **unresolved checkpoint** (2026-12-31). The corpus in `tools/replays/`
contains 113 TH06 v1.02h replays: 111 pass `replay-parity` exactly and 2 are
recorded as `desync` in `tools/verify-ledger/replays.tsv`.

## Failing replays

Both are ReimuB / Normal / v1.02h (`T6RP` version `0x0102`).

### `th6_ud1614.rpy` (Clrscr) — Stage 2

- Replay header: final score `63,512,310`; 6 stages.
- Stage 2 expected end: score `9,669,430`, end frame `11,281`.
- Stage 2 start snapshot: lives 2, bombs 3, power 75, rank 24,
  point items 26, RNG seed `0x2252` (8786).
- Stage 3 start snapshot: lives 2, bombs 3, power 128, rank 32,
  point items 77, RNG seed `0x59f3` (23027).
- Stage 1 ends exactly and its actual end RNG seed equals the Stage 2
  snapshot seed `0x2252`.
- Our run first dies at game frame `6969`: player at
  `(190.662, 347.490)`, hit by bullet script `0x205`, color 6, size 4,
  `flags=0x4` (spawn-effect normal), fired at frame `6913` from
  `(192, 84)` with `angle1=1.51340`, Fan (`aim_mode=1`), `speed1=5.5`.
  Normal run then loses all 3 lives and game-overs in Stage 2 at frame
  `8320` with score `6,113,620`.
- Original Stage 2 has **no deaths**: Stage 3 start lives are still 2,
  Stage 2 has no Life item drops, and the end score is below the first
  10,000,000 extend.
- Active enemy bullet count at frame 6913 is only about 60, so this is
  not bullet-slot exhaustion.

### `th6_ud2015.rpy` (IIUITTO) — Stage 4

- Replay header: final score `80,946,020`; 6 stages.
- Stage 4 expected end: score `58,518,170`, end frame `18,238`.
- Stage 4 start snapshot: lives 7, bombs 2, power 128, rank 30,
  point items 190, RNG seed `0x17a6` (6054).
- Stage 5 start snapshot: lives 6, bombs 3, power 124, rank 16,
  point items 349, RNG seed `0x4d84` (19844).
- Stages 1-3 end exactly; each actual end RNG seed equals the next
  stage snapshot seed (`0x4d17`, `0xdd17`, `0x17a6`).
- Our normal run first hit is at game frame `11588` with player at
  `(186.652, 281.047)`, hit by bullet script `0x203`, color 2, size 6,
  `ex_flags=0x204`, spawned at frame `11523` from `(279.657, 67.154)`,
  CircleAimed (`aim_mode=2`), aimed at the player.
- Inputs at raw replay frames 11522..11594 contain no direction bits
  (0x5 until frame 11595's 0x85), so the player is stationary in that
  interval. The aimed bullet should therefore also hit the original
  unless player/boss/bullet state already differs earlier.
- Normal run then cascades through repeated deaths and game-overs in
  Stage 4 at frame `14419` with score `50,684,180`.

## Confirmed facts

- `replay-parity` compares stage end score and stage frame count; it does
  **not** compare intermediate state. The actual RNG stream state at
  stage end was verified separately on passing replays (for example
  `th6_ud4518.rpy` end-of-stage seeds equal all next-stage snapshot seeds
  exactly).
- Failing replays' stages before the failing stage match in score, frame
  count, state snapshots and RNG end seed.
- No Life item spawn exists in Stage 2 or Stage 4 ECL (raw ECL scan of
  `ecldata2.ecl` and `ecldata4.ecl`; Stage 3/5/7 contain `DropItemId 5`,
  Stage 2/4 contain none). A runtime `TH06_TRACE_LIFE` run confirmed only
  Stage 3's hidden Life spawn at frame 5271 in Stage 3.
- Global replay input offsets `-2..+2` were tested on Stage 2 of
  `1614`; offset 0 survives longest and every non-zero offset diverges
  much earlier. Input frame application matches C++ replay playback
  (`replay.frame` starts at 0 on every stage; entry frame `F` is applied
  on game frame `F+1`).
- The failing stages use the same ECL/ANM data as the 111 passing
  replays; this is not a missing-asset problem.

## Excluded / low-probability hypotheses

Full source audits against `Cirno-Labs/th06` were performed for:

- `bullet.rs` vs `bullet.cpp`
- `enemyscript.rs` / `enemyscriptpattern.rs` vs C++
- `enemy.rs` vs `enemy.cpp`
- `player.rs` / `item.rs` / `effect.rs` vs C++
- `spriteengine.rs` vs C++ (ANM VM, timing, `SpriteSetRand`, script end)
- `gui.rs` / `stage.rs` / `screeneffect.rs` vs C++ (MSG VM, skip/shoot,
  spellcard state, screen shake RNG, chain priorities)

No normal-path logic mismatch was found. Known edge differences that do
not look relevant to these two replays:

- SpawnLaser when all 64 slots are full (C++ one-past-end pointer vs Rust
  dummy handle). Stage 2 bullet count near frame 6913 is far below
  saturation.
- Bullet color-index clamping for out-of-range colors / malformed ANM or
  ECL data.
- NaN branch inversions in pattern helpers, invalid subroutine IDs,
  malformed scripts, >12 spell effects, >256-byte MSG string cap.
- `Player::AngleTo` / `AngleFrom` Rust names are swapped relative to C++
  but every call site was checked and compensates correctly.
- `ScriptFreezeOrSendOff` double-precision `sqrt` at a 128.0 branch.
- Scale interpolation float association in `spriteengine.rs` (visual VM
  scale only; hitboxes use unscaled sprite dimensions).
- Screen-shake expression floating-point association (would affect
  `arena[]`, but `1614` has no bombs/shake before its first hit).

## Experiments already tried (all reverted)

- Changing core trig (`sincosmul`, `fsincos_wrapper`, `rotate_point*`) to
  f64 sin/cos and single-rounding multiply did not change either failing
  replay's first hit, scores or frames.
- Single-rounding f64 emulation of bullet speed formula and bullet
  spawn-state movement (`velocity / 2.5`, etc.) did not change results.
- Single-rounding f64 emulation of `CheckGraze` start/end rects did not
  change results.
- Changing only the stage input offset by ±1/2 made both replays worse.
- Attempting to skip the first hit does not rescue the replay; the
  divergence already altered subsequent game state.

## Most promising remaining leads

1. **RNG / rank divergence from a rare boundary event.**
   - In `1614` Stage 2, our rank reaches 32 at game frame `6673`
     (`[RANK]` trace: graze amount 6), before the frame-6911 boss loop.
     The boss opening nonspell at frames 6911+ uses ECL `BulletRank`
     (`rankSpeedLow=-0.5`, `rankSpeedHigh=1.0`) and `BulletFan` count1
     values that depend on rank:
     - observed count1 values 3,4,5,... come from base 1,2,3,... plus
       `RankLerpInt(0,2)` (`rank/16`).
     - the hitting bullet at frame 6913 is opcode68 `count1=2`;
       at rank 32 the modifier is +2 (count1=4, even -> col0 angle adds
       `angle2 * 0.5`); at rank 31 modifier is +1 (count1=3, odd -> col0
       uses `angle1` directly), which changes the trajectory drastically.
     - `angle1` is set at the loop start by ECL `MathFloatAdd`
       `F0 = PlayerAngle + 0`, i.e. player position at frame 6911
       (`x=208.4192, y=381.7329`); player movement depends only on inputs
       and matched f32 rules in the audit.
   - A single earlier graze/item/rank or RNG call difference (even one
     graze effect's 2 random values, or one point/power item rank
     increment) is enough to change the boss pattern and cascade.
   - Potential places to inspect next: exact graze/rank timeline around
     frame 6673, item pickup boxes, effect spawn RNG, and any remaining
     chained floating-point expression that could flip a boundary check.

2. **x87 extended precision vs Rust f32 evaluation.**
   - C++ is built with MSVC 7 x87 arithmetic; multi-operation
     expressions may keep extra precision before storing to `f32`
     (e.g. `bullet->velocity / 2.5f * frameAdvance + pos`, enemy
     interpolation, `SinCosScale` extended multiply, player shot trig).
   - A 1-ULP change at a collision/graze/item boundary could be the first
     divergence. This is plausible but not yet demonstrated; targeted
     f64 single-rounding experiments have not changed the failing runs
     so far. The previous project commit `9ce59a4` fixed a real replay
     desync caused by MSVC double-precision `cosf/sinf` in the ReimuA
     bomb, so precision-sensitive branches are known to exist in this
     codebase.

3. **Frame-level reference oracle needed.**
   - `/tmp/opencode/th06-cxx` used for audits is ephemeral; re-clone the
     reference when continuing:
     `git clone --depth 1 https://github.com/Cirno-Labs/th06.git /var/tmp/th06-cxx`
   - The repository has no original `th06.exe` / Wine available locally,
     so C++ reference playback traces cannot currently be generated.
     Adding exported traces (or running the reference harness with an
     original executable elsewhere) would let us diff the first
     divergent calculation immediately.

## Suggested continuation workflow

1. Temporarily instrument `src/player.rs`, `src/item.rs`, `src/bullet.rs`,
   `src/enemy.rs`, `src/gamemanager.rs` and `src/rng.rs` (env-gated,
   reverted before commit) to log per-frame RNG generation count/source,
   graze count, rank/subrank and item pickups for `1614` Stage 2 and
   `2015` Stage 4.
2. Compare those traces against expected stage snapshot values and isolate
   the earliest event that can explain the rank/pattern difference (start
   with `1614` frame 6673 and `2015` frames 11523-11588).
3. Test candidate precision fixes as focused experiments; rerun both
   failing replays and then all 113 replays with `replay-parity`.
4. When fixed: add regression test(s), update
   `tools/verify-ledger/replays.tsv` statuses and notes from `desync` to
   `verified`, run `cargo test`, clippy, release build, both ledger
   commands, and commit in English.
5. If no fix is found, keep the two replays marked `desync` with this
   document as the investigation record.
