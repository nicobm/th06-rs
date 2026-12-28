//! Headless TH06 v1.02h Replay Parity Oracle.
//!
//! Plays real `.rpy` replay recordings through the live `th06-rs` engine
//! (`Chain::run_calc_chain` + `Chain::run_draw_chain`) without any window or
//! GPU rasterizer, verifying 1:1 behavioral parity against the original game:
//! - Every recorded stage is played in order to natural completion.
//! - Every stage ends with the exact recorded score (down to the last point).
//! - The final score matches the `.rpy` header (and optional expected score).
//! - No desync, early game-over, or frame-limit timeout occurs.
//!
//! Usage:
//!   cargo run --release --bin replay-parity -- --assets <DIR> <REPLAY.rpy> [...]
//!   cargo run --release --bin replay-parity -- --assets <DIR> --dir <REPLAYS_DIR>

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::panic)]

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use th06::assets::{dir_has_required_dats, init_from_dir, set_assets_root_override};
use th06::chain::func_chain;
use th06::common::TRUE;
use th06::gamemanager::with_game_manager;
use th06::replay::{ReplayFileHeader, ValidateReplay};
use th06::system::supervisor::{
    supervisor_register_chain, with_supervisor, MusicMode, SupervisorState,
};

const MAX_FRAMES_PER_REPLAY: u64 = 400_000;

#[derive(Clone, Debug)]
struct ExpectedStage {
    stage_num: usize, // 1-based (1..=7)
    expected_end_score: i32,
    expected_end_frame: i32,
    initial_lives: i8,
    initial_bombs: i8,
}

const STAGE_HEADER_SIZE: usize = 16;

#[derive(Clone, Copy, Debug)]
struct StageHeader {
    score: i32,
    lives_remaining: i8,
    bombs_remaining: i8,
}

#[derive(Clone, Debug)]
struct ReplayPlan {
    path: PathBuf,
    difficulty: i32,
    shottype_id: u8,
    final_score: i32,
    stages: Vec<ExpectedStage>,
}

#[derive(Clone, Debug)]
struct ObservedStage {
    stage_num: usize,
    end_score: i32,
    frames: u64,
    lives: i8,
    bombs: i8,
    rng_seed: u16,
    rng_count: u32,
}

fn read_stage_header(bytes: &[u8], off: usize) -> Option<StageHeader> {
    let b = bytes.get(off..off + STAGE_HEADER_SIZE)?;
    Some(StageHeader {
        score: i32::from_le_bytes([b[0], b[1], b[2], b[3]]),
        lives_remaining: b[9] as i8,
        bombs_remaining: b[10] as i8,
    })
}

fn stage_end_frame(bytes: &[u8], stage_off: usize) -> i32 {
    let mut idx = 0usize;
    let mut last_real_frame = 0i32;
    while let Some(off) = stage_off
        .checked_add(STAGE_HEADER_SIZE)
        .and_then(|o| o.checked_add(idx.checked_mul(8)?))
    {
        let Some(b) = bytes.get(off..off + 8) else {
            break;
        };
        let frame_num = i32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        if frame_num >= 9_999_999 {
            break;
        }
        last_real_frame = frame_num;
        idx += 1;
    }
    last_real_frame
}

fn parse_replay_plan(path: &Path) -> Result<ReplayPlan, String> {
    let mut bytes = fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    if ValidateReplay(&mut bytes).is_error() {
        return Err(format!("{}: invalid replay header/checksum", path.display()));
    }
    let header = ReplayFileHeader::from_bytes(&bytes)
        .ok_or_else(|| format!("{}: truncated replay header", path.display()))?;

    let mut raw_stages: Vec<(usize, StageHeader, i32)> = Vec::new();
    for (idx, &offset) in header.stage_replay_data.iter().enumerate() {
        if offset == 0 {
            continue;
        }
        let off = offset as usize;
        let stage_hdr = read_stage_header(&bytes, off)
            .ok_or_else(|| format!("{}: bad stage {} offset {off:#x}", path.display(), idx + 1))?;
        let end_frame = stage_end_frame(&bytes, off);
        raw_stages.push((idx + 1, stage_hdr, end_frame));
    }
    if raw_stages.is_empty() {
        return Err(format!("{}: replay contains 0 stages", path.display()));
    }

    let mut stages = Vec::with_capacity(raw_stages.len());
    for (stage_num, hdr, end_frame) in raw_stages {
        stages.push(ExpectedStage {
            stage_num,
            expected_end_score: hdr.score,
            expected_end_frame: end_frame,
            initial_lives: hdr.lives_remaining,
            initial_bombs: hdr.bombs_remaining,
        });
    }

    Ok(ReplayPlan {
        path: path.to_path_buf(),
        difficulty: header.difficulty as i32,
        shottype_id: header.shottype_id,
        final_score: header.score,
        stages,
    })
}

fn run_single_replay(assets_dir: &Path, plan: &ReplayPlan) -> Result<Vec<ObservedStage>, String> {
    let abs_assets = fs::canonicalize(assets_dir).unwrap_or_else(|_| assets_dir.to_path_buf());
    let abs_replay = fs::canonicalize(&plan.path).unwrap_or_else(|_| plan.path.clone());
    let replay_str = abs_replay.to_string_lossy().into_owned();

    set_assets_root_override(abs_assets.clone());
    let _ = env::set_current_dir(&abs_assets);
    init_from_dir(&abs_assets);

    // Reset chains and configure silent, zero-frameskip, 1x-speed playback.
    func_chain().release();
    with_supervisor(|s| {
        s.cfg.music_mode = MusicMode::Off as u8;
        s.cfg.play_sounds = 0;
        s.cfg.frameskip_config = 0;
        s.cfg.windowed = 1;
        s.framerate_multiplier = 1.0;
        s.game_speed = 1.0;
    });

    if supervisor_register_chain().is_error() {
        return Err("supervisor_register_chain failed".to_owned());
    }

    let first = &plan.stages[0];
    with_game_manager(|gm| {
        gm.is_in_replay = TRUE;
        gm.demo_mode = 0;
        gm.demo_frames = 0;
        gm.is_in_practice_mode = 0;
        gm.set_replay_path(&replay_str);
        gm.difficulty = plan.difficulty;
        gm.character = plan.shottype_id / 2;
        gm.shot_type = plan.shottype_id % 2;
        gm.current_stage = (first.stage_num as i32) - 1;
        gm.lives_remaining = first.initial_lives;
        gm.bombs_remaining = first.initial_bombs;
    });

    // Transition directly from MainMenu into GameManager on the first calc tick.
    with_supervisor(|s| {
        s.wanted_state = SupervisorState::MainMenu as i32;
        s.cur_state = SupervisorState::GameManager as i32;
    });

    let mut observed: Vec<ObservedStage> = Vec::new();
    let mut active_stage: Option<usize> = None;
    let mut stage_frames: u64 = 0;
    let mut last_score: i32 = 0;
    let mut last_lives: i8 = first.initial_lives;
    let mut last_bombs: i8 = first.initial_bombs;
    let mut entered_game = false;
    let mut finished_naturally = false;
    let trace_stage: Option<usize> = env::var("TH06_TRACE_STAGE")
        .ok()
        .and_then(|v| v.parse().ok());

    for _step in 0..MAX_FRAMES_PER_REPLAY {
        #[cfg(feature = "platform")]
        th06::platform::begin_frame();
        let calc_res = func_chain().run_calc_chain();
        let _ = func_chain().run_draw_chain();
        #[cfg(feature = "platform")]
        th06::platform::begin_frame();

        let (cur_state, wanted_state) = with_supervisor(|s| (s.cur_state, s.wanted_state));
        let (stage_now, score_now, lives_now, bombs_now, in_game) = with_game_manager(|gm| {
            (
                gm.current_stage as usize,
                gm.score as i32,
                gm.lives_remaining,
                gm.bombs_remaining,
                cur_state == SupervisorState::GameManager as i32,
            )
        });

        if in_game {
            entered_game = true;
            if let Some(prev) = active_stage {
                if stage_now != prev && stage_now > 0 {
                    let (rng_seed, rng_count) =
                        th06::core::with_rng(|r| (r.seed, r.generation_count));
                    observed.push(ObservedStage {
                        stage_num: prev,
                        end_score: last_score,
                        frames: stage_frames,
                        lives: last_lives,
                        bombs: last_bombs,
                        rng_seed,
                        rng_count,
                    });
                    active_stage = Some(stage_now);
                    stage_frames = 1;
                } else {
                    stage_frames += 1;
                }
            } else if stage_now > 0 {
                active_stage = Some(stage_now);
                stage_frames = 1;
            }
            if trace_stage == Some(stage_now)
                && (lives_now != last_lives || bombs_now != last_bombs || stage_frames <= 5)
            {
                let (rng_seed, rng_count) = th06::core::with_rng(|r| (r.seed, r.generation_count));
                let (px, py, pstate) = th06::player::with_player(|p| {
                    (p.position.x, p.position.y, p.player_state)
                });
                eprintln!(
                    "  [trace S{stage_now} f={stage_frames}] score={score_now} lives={lives_now} bombs={bombs_now} pos=({px:.4},{py:.4}) pstate={pstate} rng=0x{rng_seed:04x}#{rng_count}"
                );
            }
            last_score = score_now;
            last_lives = lives_now;
            last_bombs = bombs_now;
        }

        // Detect natural replay end (transition back to MainMenu / MainMenuReplay / Ending / ResultScreen).
        if entered_game
            && cur_state != SupervisorState::GameManager as i32
            && cur_state != SupervisorState::NextStage as i32
            && wanted_state != SupervisorState::NextStage as i32
        {
            if let Some(prev) = active_stage.take() {
                let (rng_seed, rng_count) =
                    th06::core::with_rng(|r| (r.seed, r.generation_count));
                observed.push(ObservedStage {
                    stage_num: prev,
                    end_score: last_score,
                    frames: stage_frames,
                    lives: last_lives,
                    bombs: last_bombs,
                    rng_seed,
                    rng_count,
                });
            }
            finished_naturally = true;
            break;
        }

        if calc_res <= 0 {
            break;
        }
    }

    func_chain().release();

    if !finished_naturally {
        return Err(format!(
            "did not finish naturally within {MAX_FRAMES_PER_REPLAY} frames (stages observed: {}, last score: {last_score})",
            observed.len()
        ));
    }

    Ok(observed)
}

fn verify_plan(plan: &ReplayPlan, observed: &[ObservedStage]) -> Result<(), String> {
    if observed.len() != plan.stages.len() {
        return Err(format!(
            "stage count mismatch: expected {} stages, played {} (last observed: {:?})",
            plan.stages.len(),
            observed.len(),
            observed.last()
        ));
    }
    for (exp, obs) in plan.stages.iter().zip(observed.iter()) {
        if obs.stage_num != exp.stage_num {
            return Err(format!(
                "stage order mismatch: expected Stage {}, got Stage {}",
                exp.stage_num, obs.stage_num
            ));
        }
        if obs.end_score != exp.expected_end_score {
            return Err(format!(
                "Stage {} DESYNC: expected end score {}, got {} (diff {:+}, frames={}, expected_end_frame={}, lives={}, bombs={}, rng=0x{:04x}#{})",
                exp.stage_num,
                exp.expected_end_score,
                obs.end_score,
                obs.end_score - exp.expected_end_score,
                obs.frames,
                exp.expected_end_frame,
                obs.lives,
                obs.bombs,
                obs.rng_seed,
                obs.rng_count,
            ));
        }
    }
    if let Some(last) = observed.last()
        && last.end_score != plan.final_score
    {
        return Err(format!(
            "final score mismatch: expected {}, got {}",
            plan.final_score, last.end_score
        ));
    }
    Ok(())
}

fn collect_replays(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| format!("read_dir {}: {e}", dir.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("rpy"))
        {
            out.push(path);
        }
    }
    out.sort();
    Ok(out)
}

fn main() -> ExitCode {
    let mut assets_dir: Option<PathBuf> = None;
    let mut replays: Vec<PathBuf> = Vec::new();

    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--assets" => {
                let Some(val) = args.next() else {
                    eprintln!("error: --assets requires a directory");
                    return ExitCode::from(2);
                };
                assets_dir = Some(PathBuf::from(val));
            }
            "--dir" => {
                let Some(val) = args.next() else {
                    eprintln!("error: --dir requires a directory");
                    return ExitCode::from(2);
                };
                match collect_replays(Path::new(&val)) {
                    Ok(mut list) => replays.append(&mut list),
                    Err(e) => {
                        eprintln!("error: {e}");
                        return ExitCode::from(2);
                    }
                }
            }
            "-h" | "--help" => {
                println!(
                    "Usage: replay-parity --assets <ASSETS_DIR> [--dir <REPLAY_DIR>] [REPLAY.rpy ...]\n\
                     When no replay files or --dir are passed, defaults to tools/replays/."
                );
                return ExitCode::SUCCESS;
            }
            other => replays.push(PathBuf::from(other)),
        }
    }

    let Some(assets_dir) = assets_dir else {
        eprintln!("error: --assets <DIR> is required");
        return ExitCode::from(2);
    };
    if !dir_has_required_dats(&assets_dir) {
        eprintln!(
            "error: {} does not contain the 6 required TH06 .DAT files",
            assets_dir.display()
        );
        return ExitCode::from(2);
    }
    if replays.is_empty() {
        let default_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tools/replays");
        if default_dir.is_dir() {
            match collect_replays(&default_dir) {
                Ok(mut list) => replays.append(&mut list),
                Err(e) => {
                    eprintln!("error: {e}");
                    return ExitCode::from(2);
                }
            }
        }
    }
    if replays.is_empty() {
        eprintln!("error: pass at least one .rpy file or --dir <REPLAY_DIR>");
        return ExitCode::from(2);
    }

    let mut passed = 0usize;
    let total = replays.len();

    for path in &replays {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        let plan = match parse_replay_plan(path) {
            Ok(plan) => plan,
            Err(err) => {
                eprintln!("[FAIL] {name}: {err}");
                continue;
            }
        };
        match run_single_replay(&assets_dir, &plan) {
            Ok(observed) => match verify_plan(&plan, &observed) {
                Ok(()) => {
                    passed += 1;
                    println!(
                        "[PASS] {name}: {} stage(s), exact score {}",
                        observed.len(),
                        plan.final_score,
                    );
                }
                Err(err) => {
                    eprintln!("[FAIL] {name}: {err}");
                    for obs in &observed {
                        eprintln!(
                            "       Stage {}: score={} frames={} lives={} bombs={} rng=0x{:04x}#{}",
                            obs.stage_num,
                            obs.end_score,
                            obs.frames,
                            obs.lives,
                            obs.bombs,
                            obs.rng_seed,
                            obs.rng_count
                        );
                    }
                }
            },
            Err(err) => {
                eprintln!("[FAIL] {name}: {err}");
            }
        }
    }

    println!("Replay parity summary: {passed} / {total} passed");
    if passed == total {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
