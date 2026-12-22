//! `enemyscriptpattern.cpp` — the 17 ECL "ex instructions".
//!
//! These are the boss-specific helpers called by `ECL_OPCODE_EX_INS_CALL` and
//! once per frame by `ECL_OPCODE_EX_INS_REPEAT` (`funcSetFunc`). The original
//! control flow, per-difficulty branches and documented bugs are preserved.
//! Gensokyo `ExIns*` names remain as aliases below.

#![allow(non_snake_case)]

use crate::compat::{D3DXVECTOR3, FALSE};
use crate::core::{
    fsincos_wrapper, radians, ramp_down_range, rotate_point_in_place, sincosmul, with_rng,
    zun_square, COLOR_DEEPBLUE, COLOR_WHITE, ZUN_2PI, ZUN_HALF_PI, ZUN_PI,
};
use crate::game::{is_valid_script_id, NO_SCRIPT};

/// `ZUN_LERP` for vectors: `a + (b - a) * t`.
#[must_use]
const fn vec_lerp(a: D3DXVECTOR3, b: D3DXVECTOR3, t: f32) -> D3DXVECTOR3 {
    D3DXVECTOR3::new(
        a.x + (b.x - a.x) * t,
        a.y + (b.y - a.y) * t,
        a.z + (b.z - a.z) * t,
    )
}

use crate::bullet::{
    self, bullet_manager, BulletAimMode, BulletColor16, BulletColor8, BulletState, BulletType,
    LaserAimMode, LaserSprite, EX_ACCELERATION, MAX_ENEMY_BULLETS,
};
use crate::enemyscript::{arg_i32, ecl_manager};
use crate::enemy::{self, Enemy, EnemyShooter};
use crate::combat::shims::*;

const ENEMY_POS: usize = 0;
const PLAYER_POS: usize = 1;

/// `BULLET_SIZE_MEDIUM` as an f32 (sprite heights are floats).
const MEDIUM: f32 = bullet::BULLET_SIZE_MEDIUM as f32;

/// `enum PatchouliSpells`
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PatchouliSpells {
    FireEarthSignLavaCromlech = 0,
    WoodFireSignForestBlaze = 1,
    WaterWoodSignWaterElf = 2,
    MetalWaterSignMercuryPoison = 3,
    EarthMetalSignEmeraldMegalith = 4,
}

/// `g_PatchouliShottypeVars[CHARACTER_COUNT][SHOTTYPES_PER_CHARACTER][3]`.
pub const PATCHOULI_SHOTTYPE_VARS: [[[i32; 3]; 2]; 2] = [
    [
        [
            PatchouliSpells::FireEarthSignLavaCromlech as i32,
            PatchouliSpells::MetalWaterSignMercuryPoison as i32,
            PatchouliSpells::WoodFireSignForestBlaze as i32,
        ],
        [
            PatchouliSpells::WaterWoodSignWaterElf as i32,
            PatchouliSpells::MetalWaterSignMercuryPoison as i32,
            PatchouliSpells::EarthMetalSignEmeraldMegalith as i32,
        ],
    ],
    [
        [
            PatchouliSpells::WoodFireSignForestBlaze as i32,
            PatchouliSpells::EarthMetalSignEmeraldMegalith as i32,
            PatchouliSpells::FireEarthSignLavaCromlech as i32,
        ],
        [
            PatchouliSpells::EarthMetalSignEmeraldMegalith as i32,
            PatchouliSpells::WaterWoodSignWaterElf as i32,
            PatchouliSpells::MetalWaterSignMercuryPoison as i32,
        ],
    ],
];

/// `g_PatchouliSpells` random-order fallback for old builds (kept for parity).
const PATCHOULI_SPELL_ORDER: [u8; 5] = [
    PatchouliSpells::FireEarthSignLavaCromlech as u8,
    PatchouliSpells::WoodFireSignForestBlaze as u8,
    PatchouliSpells::WaterWoodSignWaterElf as u8,
    PatchouliSpells::MetalWaterSignMercuryPoison as u8,
    PatchouliSpells::EarthMetalSignEmeraldMegalith as u8,
];
const _: () = assert!(PATCHOULI_SPELL_ORDER.len() == 5);

/// `void ScriptFreezeBullets(Enemy *, EclRawInstr *)`.
pub fn ScriptFreezeBullets(
    enemy: &mut Enemy,
    cur_instr: usize,
) {
    // SAFETY: the instruction has one initialized i32 argument.
    let variant = arg_i32(cur_instr, 1);
    let pos = enemy.position;
    effect_manager(|mgr| {
        let _ = mgr.SpawnParticles(PARTICLE_FLASH, &pos, 1, COLOR_WHITE);
    });
    bullet_manager(|mgr| {
        for bullet in mgr.bullets.iter_mut() {
            if bullet.state == BulletState::Inactive || bullet.state == BulletState::Despawning {
                continue;
            }
            bullet.color = BulletColor16::White as i16;
            anm_manager(|anm| {
                let sprite = bullet.vm.base_sprite_id as i32 + bullet.color as i32;
                anm.SetSprite(&mut bullet.vm, sprite);
            });
            match variant {
                0 => {
                    bullet.speed = 0.0;
                    bullet.velocity = D3DXVECTOR3::new(0.0, 0.0, 0.0);
                }
                1 => {
                    bullet.ex_flags |= EX_ACCELERATION as u16;
                    bullet.ex_duration = 220;
                    bullet.timer.set_current(0);
                    let angle = with_rng(|rng| rng.get_random_f32_in_range(ZUN_2PI)) - ZUN_PI;
                    sincosmul(&mut bullet.ex_acceleration, angle, 0.01);
                }
                _ => {}
            }
        }
    });
}

/// `void ScriptShootFromRandomPoint(Enemy *, EclRawInstr *)`.
pub fn ScriptShootFromRandomPoint(
    enemy: &mut Enemy,
    cur_instr: usize,
) {
    // SAFETY: the instruction has one initialized i32 argument.
    let mut bullet_speed = arg_i32(cur_instr, 1) as f32;
    enemy.bullet_props.position = enemy.position + enemy.shoot_offset;
    let position = enemy.position;
    let shoot_offset = enemy.shoot_offset;
    let x =
        with_rng(|rng| rng.get_random_f32_in_range(bullet_speed)) + position.x - bullet_speed / 2.0;
    bullet_speed *= 0.75;
    let y =
        with_rng(|rng| rng.get_random_f32_in_range(bullet_speed)) + position.y - bullet_speed / 2.0;
    enemy.bullet_props.position.x = x;
    enemy.bullet_props.position.y = y;
    let _ = shoot_offset;
    bullet_manager(|mgr| mgr.SpawnBulletPattern(&enemy.bullet_props));
}

/// `void ScriptStarPattern(Enemy *, EclRawInstr *)`.
pub fn ScriptStarPattern(
    enemy: &mut Enemy,
    _cur_instr: usize,
) {
    if enemy.current_context.int2 >= enemy.current_context.int3 {
        enemy.current_context.func_set_func = None;
        return;
    }

    if enemy.current_context.int2 == 0 {
        let pos = enemy.position;
        let player_pos = player(|p| p.position);
        ecl_manager(|mgr| {
            mgr.extra.coords[ENEMY_POS] = pos;
            mgr.extra.coords[PLAYER_POS] = player_pos;
            mgr.extra.star_angle_table[0] =
                with_rng(|rng| rng.get_random_f32_in_range(ZUN_2PI)) - ZUN_PI;
            mgr.extra.star_angle_table[1] = crate::core::reduce_angle_add(
                mgr.extra.star_angle_table[0],
                4.0 * ZUN_PI / 5.0,
            );
        });
    }
    if enemy.current_context.int2 % 30 == 0 {
        ecl_manager(|mgr| {
            mgr.extra.star_angle_table[0] = mgr.extra.star_angle_table[1];
            for i in 0..5 {
                mgr.extra.star_angle_table[i + 1] = crate::core::reduce_angle_add(
                    mgr.extra.star_angle_table[i],
                    4.0 * ZUN_PI / 5.0,
                );
            }
        });
    }
    if enemy.current_context.int2 % 6 == 0 {
        let (enemy_coord, player_coord, star_angles) = ecl_manager(|mgr| {
            (
                mgr.extra.coords[ENEMY_POS],
                mgr.extra.coords[PLAYER_POS],
                mgr.extra.star_angle_table,
            )
        });
        let int2 = enemy.current_context.int2;
        let int3 = enemy.current_context.int3;
        let float3 = enemy.current_context.float3;
        let pattern_position = int2 as f32 / int3 as f32;
        let lerp_ratio = pattern_position * 0.1;
        let mut base_position = vec_lerp(enemy_coord, player_coord, lerp_ratio);
        base_position.z = 0.0;
        let pattern_position = pattern_position + 0.5;
        enemy.bullet_props.angle1 = (ZUN_PI / 3.0) * pattern_position;
        for i in 0..5 {
            let ratio = (int2 % 30) as f32 / 30.0;
            let mut offset = D3DXVECTOR3::default();
            let mut offset_max = D3DXVECTOR3::default();
            sincosmul(&mut offset, star_angles[i], float3);
            sincosmul(&mut offset_max, star_angles[i + 1], float3);
            let mut offset = vec_lerp(offset, offset_max, ratio);
            offset.z = 0.0;
            enemy.bullet_props.position = base_position + offset;
            let backup = enemy.bullet_props.speed1;
            enemy.bullet_props.speed1 +=
                with_rng(|rng| rng.get_random_f32_in_range(enemy.bullet_props.speed2));
            let props = enemy.bullet_props;
            bullet_manager(|mgr| {
                mgr.SpawnBulletPattern(&props);
            });
            enemy.bullet_props.speed1 = backup;
            enemy.bullet_props.angle1 -= (ZUN_PI / 6.0) * pattern_position;
        }
        sound_player(|s| s.PlaySoundId(SOUND_BULLET_4, 0));
    }
    enemy.current_context.int2 += 1;
}

/// `void ScriptGetShotTypeValues(Enemy *, EclRawInstr *)`.
pub fn ScriptGetShotTypeValues(
    enemy: &mut Enemy,
    _cur_instr: usize,
) {
    let (character, shot_type) = game_manager(|g| (g.character, g.shot_type));
    let row = (character as usize).min(1);
    let col = (shot_type as usize).min(1);
    let vars = PATCHOULI_SHOTTYPE_VARS[row][col];
    enemy.current_context.int1 = vars[0];
    enemy.current_context.int2 = vars[1];
    enemy.current_context.int3 = vars[2];
}

/// `void ScriptFreezeOrSendOff(Enemy *, EclRawInstr *)`.
pub fn ScriptFreezeOrSendOff(enemy: &mut Enemy, cur_instr: usize) {
    // SAFETY: the instruction has one initialized i32 argument.
    let time_stop = arg_i32(cur_instr, 1);
    if time_stop < 2 {
        let pos = enemy.position;
        effect_manager(|mgr| {
            let _ = mgr.SpawnParticles(PARTICLE_FLASH, &pos, 1, COLOR_WHITE);
        });
        game_manager(|g| g.is_time_stopped = time_stop as i8);
    } else {
        let mut bullets_left = if game_manager(|g| g.difficulty) <= Difficulty::Normal as i32 {
            14
        } else {
            52
        };
        bullet_manager(|mgr| {
            for bullet in mgr.bullets.iter_mut() {
                if bullet.state == BulletState::Inactive || bullet.state == BulletState::Despawning
                {
                    continue;
                }
                let height = bullet::sprite_height(&bullet.vm);
                if bullet.vm.sprite == 0
                    || height < MEDIUM
                    || bullet.color == BulletColor8::Green8 as i16
                    || with_rng(|rng| rng.get_random_u16() % 4 != 0)
                {
                    continue;
                }
                bullet.color = BulletColor8::Green8 as i16;
                anm_manager(|anm| {
                    let sprite = bullet.vm.base_sprite_id as i32 + bullet.color as i32;
                    anm.SetSprite(&mut bullet.vm, sprite);
                });
                let player_pos = player(|p| p.position);
                let dx = bullet.pos.x - player_pos.x;
                let dy = bullet.pos.y - player_pos.y;
                let distance = (zun_square(dx) + zun_square(dy)).sqrt();
                bullet.angle = if distance > 128.0 {
                    if game_manager(|g| g.difficulty) <= Difficulty::Normal as i32 {
                        with_rng(|rng| rng.get_random_f32_in_range(3.0 * ZUN_PI / 4.0))
                            + ZUN_PI / 4.0
                    } else {
                        with_rng(|rng| rng.get_random_f32_in_range(ZUN_2PI))
                    }
                } else {
                    let angle = player(|p| p.AngleFromPlayer(&bullet.pos));
                    angle + ZUN_HALF_PI + with_rng(|rng| rng.get_random_f32_in_range(ZUN_2PI))
                };
                sincosmul(&mut bullet.velocity, bullet.angle, bullet.speed);
                bullets_left -= 1;
                if bullets_left == 0 {
                    break;
                }
            }
        });
    }
    enemy.current_context.int2 = 0;
}

/// `void ScriptSideArcFans(Enemy *, EclRawInstr *)`.
pub fn ScriptSideArcFans(enemy: &mut Enemy, _cur_instr: usize) {
    let enemy_pos = enemy.position;
    let int2 = enemy.current_context.int2;
    if int2 % 9 != 0 {
        enemy.current_context.int2 += 1;
        return;
    }
    let pattern_position = int2 / 9;
    let normal = game_manager(|g| g.difficulty) <= Difficulty::Normal as i32;
    let player_pos = player(|p| p.position);
    let to_player = player_pos - enemy_pos;
    let len = to_player.length();
    let mut matrix_in = if len > 0.0 {
        to_player / len
    } else {
        D3DXVECTOR3::default()
    };
    let matrix_in_seed = if pattern_position & 1 != 0 {
        -256.0
    } else {
        256.0
    };
    let matrix_out_seed = 0.5 - pattern_position as f32 * 0.5 / 9.0;
    let mut matrix_out = to_player * matrix_out_seed;
    matrix_in = matrix_in * matrix_in_seed;
    let bp_position_offset = matrix_out + matrix_in;
    matrix_in = -matrix_in;

    matrix_out = matrix_in;
    let mut cos_out = (ZUN_PI / 4.0).cos();
    let mut sin_out = (ZUN_PI / 4.0).sin();
    matrix_in.x = matrix_out.x * cos_out + matrix_out.y * sin_out;
    matrix_in.y = -matrix_out.x * sin_out + matrix_out.y * cos_out;
    let angle = -ZUN_PI / 18.0;
    cos_out = angle.cos();
    sin_out = angle.sin();
    let mut bullet_angle = -ZUN_PI / 4.0;

    let mut props = EnemyShooter {
        sprite: BulletType::Dagger as i16,
        aim_mode: BulletAimMode::FanAimed as u16,
        count1: if normal { 1 } else { 3 },
        count2: 1,
        angle2: ZUN_PI / 6.0,
        flags: 0,
        color: BulletColor8::Blue8 as i16,
        speed1: 2.0,
        angle1: 0.0,
        ..Default::default()
    };

    for _ in 0..9 {
        matrix_out = matrix_in;
        matrix_in.x = matrix_out.x * cos_out + matrix_out.y * sin_out;
        matrix_in.y = -matrix_out.x * sin_out + matrix_out.y * cos_out;
        props.position = matrix_in + enemy_pos + bp_position_offset;
        if (pattern_position & 1 != 0) && normal {
            props.angle1 = bullet_angle;
        }
        bullet_manager(|mgr| {
            mgr.SpawnBulletPattern(&props);
        });
        bullet_angle += ZUN_PI / 18.0;
    }
    sound_player(|s| s.PlaySoundId(SOUND_BULLET, 0));
    enemy.current_context.int2 += 1;
}

/// `void ScriptSparkCircle(Enemy *, EclRawInstr *)`.
pub fn ScriptSparkCircle(enemy: &mut Enemy, _cur_instr: usize) {
    if enemy.flags.is_invisible() {
        enemy::ReleaseEnemyEffects(enemy);
        return;
    }
    enemy.bat_wing_effect_angle += radians(1.0);
    if enemy.bat_wing_effect_angle >= radians(45.0) {
        enemy.bat_wing_effect_angle -= radians(90.0);
    }
    let timer = enemy.bat_wing_effect_timer.current;
    let should_spawn = enemy.bat_wing_effect_timer.has_ticked()
        && (timer > 120
            || (timer > 60 && timer % 2 == 0)
            || (timer > 30 && timer % 4 == 0)
            || timer % 8 == 0);
    if should_spawn {
        let mut base_angle_modifier = timer % 16;
        base_angle_modifier =
            with_rng(|rng| rng.get_random_u16_in_range((base_angle_modifier / 2) as u16)) as i32
                + base_angle_modifier / 2;
        let distance_modifier = (base_angle_modifier as f32 * 160.0) / 16.0 + 32.0;
        let final_angle = enemy.bat_wing_effect_angle
            - (base_angle_modifier as f32 * radians(180.0)) / 40.0;
        let mut distance_modifier = distance_modifier;
        if distance_modifier < radians(-45.0) {
            distance_modifier += radians(90.0);
        }
        for side in [1.0f32, -1.0f32] {
            let mut particle_pos = enemy.position;
            particle_pos.x += side * final_angle.cos() * distance_modifier;
            particle_pos.y += final_angle.sin() * distance_modifier;
            let effect = effect_manager(|mgr| {
                mgr.SpawnParticles(PARTICLE_DIM_SPARK, &particle_pos, 1, COLOR_DEEPBLUE)
            });
            if effect != 0 {
                let vx = (with_rng(|rng| rng.get_random_f32_in_range(40.0)) - 20.0) / 60.0;
                let vy = 8.0 * base_angle_modifier as f32 / 60.0 - (4.0 / 15.0);
                crate::combat::shims::with_effect(effect, |eff| {
                    eff.velocity.x = vx;
                    eff.velocity.y = vy;
                    eff.velocity.z = 0.0;
                    eff.acceleration = -eff.velocity / 120.0;
                });
            }
        }
    }
    enemy.bat_wing_effect_timer.tick();
}

/// `void ScriptTwoRingShots(Enemy *, EclRawInstr *)`.
pub fn ScriptTwoRingShots(enemy: &mut Enemy, cur_instr: usize) {
    // SAFETY: the instruction has one initialized i32 argument.
    let attack_type = arg_i32(cur_instr, 1);
    let enemy_pos = enemy.position;
    let random_angle_modifier = with_rng(|rng| rng.get_random_f32_in_range(ZUN_2PI));
    let normal = game_manager(|g| g.difficulty) <= Difficulty::Normal as i32;

    for outer in 0..2 {
        let (mut laser_angle, angle_diff) = if outer == 0 {
            (-ZUN_PI + random_angle_modifier, ZUN_PI / 4.0)
        } else {
            (7.0 * -ZUN_PI / 8.0 + random_angle_modifier, -ZUN_PI / 4.0)
        };
        let mut positions = [D3DXVECTOR3::default(); 8];
        for pos in positions.iter_mut() {
            *pos = enemy_pos;
            pos.x += laser_angle.cos() * 32.0;
            pos.y += laser_angle.sin() * 32.0;
            laser_angle += ZUN_PI / 4.0;
        }
        laser_angle = if outer == 0 {
            -ZUN_PI + random_angle_modifier
        } else {
            7.0 * -ZUN_PI / 8.0 + random_angle_modifier
        };

        for inner in 0..3 {
            let length_multiplier = if inner < 2 { 112.0 } else { 480.0 };
            for pos in &mut positions {
                let mut props = EnemyShooter {
                    position: *pos,
                    sprite: LaserSprite::Beam as i16,
                    ..Default::default()
                };
                if attack_type == 0 {
                    props.color = if normal {
                        BulletColor16::Red as i16
                    } else {
                        BulletColor16::Cyan as i16
                    };
                    props.angle1 = laser_angle;
                    props.speed1 = 0.0;
                    props.set_start_offset(0.0);
                    let length = if normal { length_multiplier } else { 440.0 };
                    props.set_end_offset(length);
                    props.set_max_length(length);
                    props.set_max_width(if normal { 28.0 } else { 20.0 });
                    props.set_start_time(inner * 16 + 60);
                    props.set_duration(90 - inner * 16);
                    props.set_despawn_duration(16);
                    props.set_hitbox_start_time(50);
                    props.set_hitbox_end_delay(16);
                    props.flags = bullet::LASER_FLAG_UNUSED;
                    props.aim_mode = LaserAimMode::Unaimed as u16;
                    bullet_manager(|mgr| {
                        mgr.SpawnLaserPattern(&props);
                    });
                } else {
                    enemy.bullet_props.position = props.position;
                    bullet_manager(|mgr| mgr.SpawnBulletPattern(&enemy.bullet_props));
                }
                pos.x += laser_angle.cos() * length_multiplier;
                pos.y += laser_angle.sin() * length_multiplier;
                laser_angle += ZUN_PI / 4.0;
            }
            laser_angle += angle_diff - ZUN_2PI;
        }
    }
}

/// `void ScriptShootFromLargeBullets(Enemy *, EclRawInstr *)`.
pub fn ScriptShootFromLargeBullets(enemy: &mut Enemy, _cur_instr: usize) {
    let mut changed_bullets = 0i32;
    bullet_manager(|mgr| {
        for i in 0..MAX_ENEMY_BULLETS {
            let bullet = &mgr.bullets[i];
            if bullet.state == BulletState::Inactive || bullet.state == BulletState::Despawning {
                continue;
            }
            if bullet.vm.sprite == 0 || bullet::sprite_height(&bullet.vm) < MEDIUM {
                continue;
            }
            let props = EnemyShooter {
                position: bullet.pos,
                sprite: BulletType::Ball as i16,
                color: BulletColor16::DarkRed as i16,
                angle1: with_rng(|rng| rng.get_random_f32_in_range(ZUN_2PI)) - ZUN_PI,
                speed1: 0.0,
                count1: 1,
                count2: 1,
                flags: bullet::EX_SPAWN_EFFECT_LONG,
                aim_mode: BulletAimMode::Fan as u16,
                ..Default::default()
            };
            mgr.SpawnBulletPattern(&props);
            changed_bullets += 1;
        }
    });
    enemy.current_context.int3 = changed_bullets;
}

/// `void ScriptSwirlStoppedBullets(Enemy *, EclRawInstr *)`.
pub fn ScriptSwirlStoppedBullets(enemy: &mut Enemy, _cur_instr: usize) {
    let enemy_pos = enemy.position;
    let random_angle_modifier = with_rng(|rng| rng.get_random_f32_in_range(ZUN_2PI)) - ZUN_PI;
    effect_manager(|mgr| {
        let _ = mgr.SpawnParticles(PARTICLE_FLASH, &enemy_pos, 1, COLOR_WHITE);
    });
    bullet_manager(|mgr| {
        for bullet in mgr.bullets.iter_mut() {
            if bullet.state == BulletState::Inactive || bullet.state == BulletState::Despawning {
                continue;
            }
            if bullet.vm.sprite == 0
                || bullet::sprite_height(&bullet.vm) >= MEDIUM
                || bullet.speed != 0.0
            {
                continue;
            }
            bullet.ex_flags |= EX_ACCELERATION as u16;
            bullet.color = BulletColor16::Red as i16;
            anm_manager(|anm| {
                let sprite = bullet.vm.base_sprite_id as i32 + bullet.color as i32;
                anm.SetSprite(&mut bullet.vm, sprite);
            });
            bullet.speed = 0.01;
            bullet.timer.set_current(0);
            bullet.ex_duration = 120;
            let distance =
                zun_square(enemy_pos.x - bullet.pos.x) + zun_square(enemy_pos.y - bullet.pos.y);
            let distance = if distance > 0.1 { distance.sqrt() } else { 0.0 };
            sincosmul(
                &mut bullet.ex_acceleration,
                distance * ZUN_PI / 256.0 + random_angle_modifier,
                0.01,
            );
        }
    });
}

/// `void ScriptScatterStoppedBullets(Enemy *, EclRawInstr *)`.
pub fn ScriptScatterStoppedBullets(enemy: &mut Enemy, _cur_instr: usize) {
    let enemy_pos = enemy.position;
    // The C++ computes `unusedRandomAngle` before spawning the flash even
    // though it never reads it; keep the RNG advancement for determinism.
    let _unused_random_angle =
        with_rng(|rng| rng.get_random_f32_in_range(ZUN_2PI)) - ZUN_PI;
    effect_manager(|mgr| {
        let _ = mgr.SpawnParticles(PARTICLE_FLASH, &enemy_pos, 1, COLOR_WHITE);
    });
    bullet_manager(|mgr| {
        for bullet in mgr.bullets.iter_mut() {
            if bullet.state == BulletState::Inactive || bullet.state == BulletState::Despawning {
                continue;
            }
            if bullet.vm.sprite == 0
                || bullet::sprite_height(&bullet.vm) >= MEDIUM
                || bullet.speed != 0.0
            {
                continue;
            }
            bullet.ex_flags |= EX_ACCELERATION as u16;
            bullet.color = BulletColor16::Red as i16;
            anm_manager(|anm| {
                let sprite = bullet.vm.base_sprite_id as i32 + bullet.color as i32;
                anm.SetSprite(&mut bullet.vm, sprite);
            });
            bullet.speed = 0.01;
            bullet.timer.set_current(0);
            bullet.ex_duration = 120;
            let angle = with_rng(|rng| rng.get_random_f32_in_range(ZUN_2PI)) - ZUN_PI;
            sincosmul(&mut bullet.ex_acceleration, angle, 0.01);
        }
    });
}

/// `void ScriptSparksAndBombShield(Enemy *, EclRawInstr *)`.
pub fn ScriptSparksAndBombShield(
    enemy: &mut Enemy,
    cur_instr: usize,
) {
    if enemy.life <= 0 {
        return;
    }
    ScriptSparkCircle(enemy, cur_instr);
    let bomb_active = player(|p| p.bomb.is_active != FALSE);
    if bomb_active {
        if is_valid_script_id(enemy.anm_pose_left as i32) {
            anm_manager(|anm| anm.SetScript(&mut enemy.primary_vm, 0x1a5));
            enemy.anm_pose_left = NO_SCRIPT as i16;
        }
        enemy.flags.set_is_interactable(false);
        enemy.transform_timer.set_current(60);
    } else if enemy.transform_timer.current > 0 {
        enemy.transform_timer.decrement(1);
        if enemy.transform_timer.current == 0 {
            if !is_valid_script_id(enemy.anm_pose_left as i32) {
                anm_manager(|anm| anm.SetScript(&mut enemy.primary_vm, 0x100 + 160));
                enemy.anm_pose_left = 161;
            }
            enemy.flags.set_is_interactable(true);
        }
    }
}

/// `void ScriptShootFromLasers(Enemy *, EclRawInstr *)`.
fn active_laser_snapshot(handle: usize) -> Option<(f32, D3DXVECTOR3, f32, f32)> {
    crate::bullet::with_laser(handle, |l| {
        (l.in_use != FALSE).then_some((l.angle, l.pos, l.start_offset, l.end_offset))
    })
    .flatten()
}

pub fn ScriptShootFromLasers(enemy: &mut Enemy, _cur_instr: usize) {
    for i in 0..8 {
        let Some((angle, _, _, _)) = active_laser_snapshot(enemy.lasers[i]) else {
            continue;
        };
        let mut pos = D3DXVECTOR3::new(64.0, 0.0, 0.0);
        rotate_point_in_place(&mut pos, angle);
        pos += enemy.position;
        enemy.bullet_props.position = pos;
        bullet_manager(|mgr| mgr.SpawnBulletPattern(&enemy.bullet_props));
    }
}

/// `void ScriptArenaCircleShots(Enemy *, EclRawInstr *)`.
pub fn ScriptArenaCircleShots(enemy: &mut Enemy, cur_instr: usize) {
    // SAFETY: the instruction has one initialized i32 argument.
    let num_patterns = arg_i32(cur_instr, 1);
    let props0 = enemy.bullet_props;
    let mut base_angle = enemy.current_context.float2;
    let int3 = enemy.current_context.int3;
    if int3 % 6 == 0 && num_patterns != 0 {
        for _i in 0..num_patterns {
            let mut props = props0;
            sincosmul(&mut props.position, base_angle, enemy.current_context.float3);
            props.position.x += GAME_REGION_CENTER_X;
            props.position.y += GAME_REGION_CENTER_Y;
            props.angle1 = base_angle + enemy.current_context.float1;
            bullet_manager(|mgr| {
                mgr.SpawnBulletPattern(&props);
            });
            base_angle += ZUN_2PI / num_patterns as f32;
        }
    }
    enemy.current_context.int3 += 1;
}

/// `void ScriptShootAlongLasers(Enemy *, EclRawInstr *)`.
pub fn ScriptShootAlongLasers(enemy: &mut Enemy, _cur_instr: usize) {
    enemy.current_context.int3 = 0;
    for i in 0..8 {
        let Some((angle, laser_pos, start_offset, end_offset)) =
            active_laser_snapshot(enemy.lasers[i])
        else {
            continue;
        };
        let mut offset = start_offset;
        let (mut sine, mut cosine) = (0.0f32, 0.0f32);
        fsincos_wrapper(&mut sine, &mut cosine, angle);
        while end_offset > offset {
            let bullet_position = D3DXVECTOR3::new(
                cosine * offset + laser_pos.x,
                sine * offset + laser_pos.y,
                0.0,
            );
            enemy.bullet_props.position = bullet_position;
            bullet_manager(|mgr| mgr.SpawnBulletPattern(&enemy.bullet_props));
            offset += 48.0;
        }
        enemy.current_context.int3 += 1;
    }
}

/// `void ScriptBurstAroundLargeBullets(Enemy *, EclRawInstr *)`.
pub fn ScriptBurstAroundLargeBullets(enemy: &mut Enemy, cur_instr: usize) {
    let mut total_iterations = 0i32;
    let enemy_pos = enemy.position;
    bullet_manager(|mgr| {
        for i in 0..MAX_ENEMY_BULLETS {
            let bullet_pos = {
                let bullet = &mgr.bullets[i];
                if bullet.state == BulletState::Inactive || bullet.state == BulletState::Despawning {
                    continue;
                }
                if bullet.vm.sprite == 0 || bullet::sprite_height(&bullet.vm) < MEDIUM {
                    continue;
                }
                bullet.pos
            };
            total_iterations += 1;
            let enemy_angle = (bullet_pos.y - enemy_pos.y).atan2(bullet_pos.x - enemy_pos.x);
            for inner in mgr.bullets.iter_mut() {
                if inner.state == BulletState::Inactive || inner.state == BulletState::Despawning {
                    continue;
                }
                if inner.vm.sprite == 0
                    || bullet::sprite_height(&inner.vm) >= MEDIUM
                    || inner.speed != 0.0
                {
                    continue;
                }
                let distance = (zun_square(inner.pos.x - bullet_pos.x)
                    + zun_square(inner.pos.y - bullet_pos.y))
                .sqrt();
                if distance >= 64.0 {
                    continue;
                }
                inner.ex_flags |= EX_ACCELERATION as u16;
                inner.speed = 0.01;
                inner.timer.set_current(0);
                inner.ex_duration = 120;
                let bullets_angle = (inner.pos.y - enemy_pos.y).atan2(inner.pos.x - enemy_pos.x);
                inner.angle = (bullets_angle - enemy_angle) * 2.2 + enemy_angle;
                sincosmul(&mut inner.ex_acceleration, inner.angle, 0.01);
                inner.color += 1;
                anm_manager(|anm| {
                    let sprite = inner.vm.base_sprite_id as i32 + inner.color as i32;
                    anm.SetSprite(&mut inner.vm, sprite);
                });
            }
        }
    });
    ScriptSparksAndBombShield(enemy, cur_instr);
    enemy.current_context.int3 = total_iterations;
}

const RAGE_TIME_THRESHOLD: i32 = 7200;

/// `void ScriptFollowLife(Enemy *, EclRawInstr *)`.
pub fn ScriptFollowLife(
    enemy: &mut Enemy,
    cur_instr: usize,
) {
    let mut remaining_life = enemy.life;
    if enemy.phase_timer.current >= RAGE_TIME_THRESHOLD {
        remaining_life = 0;
    }
    // SAFETY: the instruction has one initialized i32 arg.
    let arg = arg_i32(cur_instr, 1);
    let ctx = &mut enemy.current_context;
    if arg == 0 {
        ctx.float3 = ramp_down_range(2.0, 1.0, remaining_life as f32, 6000.0);
        // C++ expands `RAMP_UP_RANGE(40, 240, remainingLife, 6000)` with
        // integer arithmetic before assigning to the i32 counter.
        ctx.counter1 = 40 + remaining_life * 240 / 6000;
    } else {
        let mut range_modifier = ramp_down_range(320.0, 160.0, remaining_life as f32, 6000.0);
        ctx.float2 = with_rng(|rng| rng.get_random_f32_in_range(range_modifier))
            + (192.0 - range_modifier / 2.0);
        range_modifier = ramp_down_range(128.0, 64.0, remaining_life as f32, 6000.0);
        ctx.float3 = with_rng(|rng| rng.get_random_f32_in_range(range_modifier))
            + (96.0 - range_modifier / 2.0);
    }
}

/// Gensokyo-era `ExIns*` aliases for the Cirno `Script*` instruction names.
pub fn ExInsCirnoRainbowBallJank(enemy: &mut Enemy, cur_instr: usize) {
    ScriptFreezeBullets(enemy, cur_instr);
}
pub fn ExInsShootAtRandomArea(enemy: &mut Enemy, cur_instr: usize) {
    ScriptShootFromRandomPoint(enemy, cur_instr);
}
pub fn ExInsShootStarPattern(enemy: &mut Enemy, cur_instr: usize) {
    ScriptStarPattern(enemy, cur_instr);
}
pub fn ExInsPatchouliShottypeSetVars(enemy: &mut Enemy, cur_instr: usize) {
    ScriptGetShotTypeValues(enemy, cur_instr);
}
pub fn ExInsStage56Func4(enemy: &mut Enemy, cur_instr: usize) {
    ScriptFreezeOrSendOff(enemy, cur_instr);
}
pub fn ExInsStage5Func5(enemy: &mut Enemy, cur_instr: usize) {
    ScriptSideArcFans(enemy, cur_instr);
}
pub fn ExInsBatWingEffect(enemy: &mut Enemy, cur_instr: usize) {
    ScriptSparkCircle(enemy, cur_instr);
}
pub fn ExInsStage6Func7(enemy: &mut Enemy, cur_instr: usize) {
    ScriptTwoRingShots(enemy, cur_instr);
}
pub fn ExInsStage6Func8(enemy: &mut Enemy, cur_instr: usize) {
    ScriptShootFromLargeBullets(enemy, cur_instr);
}
pub fn ExInsStage6Func9(enemy: &mut Enemy, cur_instr: usize) {
    ScriptSwirlStoppedBullets(enemy, cur_instr);
}
pub fn ExInsBatTransformation(enemy: &mut Enemy, cur_instr: usize) {
    ScriptSparksAndBombShield(enemy, cur_instr);
}
pub fn ExInsStage6Func11(enemy: &mut Enemy, cur_instr: usize) {
    ScriptScatterStoppedBullets(enemy, cur_instr);
}
pub fn ExInsStage4Func12(enemy: &mut Enemy, cur_instr: usize) {
    ScriptShootFromLasers(enemy, cur_instr);
}
pub fn ExInsStageXFunc13(enemy: &mut Enemy, cur_instr: usize) {
    ScriptArenaCircleShots(enemy, cur_instr);
}
pub fn ExInsStageXFunc14(enemy: &mut Enemy, cur_instr: usize) {
    ScriptShootAlongLasers(enemy, cur_instr);
}
pub fn ExInsStageXFunc15(enemy: &mut Enemy, cur_instr: usize) {
    ScriptBurstAroundLargeBullets(enemy, cur_instr);
}
pub fn ExInsFlandreFinalContextUpdate(enemy: &mut Enemy, cur_instr: usize) {
    ScriptFollowLife(enemy, cur_instr);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patchouli_table() {
        assert_eq!(PATCHOULI_SHOTTYPE_VARS.len(), 2);
        assert_eq!(PATCHOULI_SHOTTYPE_VARS[0][0][0], 0);
        assert_eq!(PATCHOULI_SHOTTYPE_VARS[1][1][2], 3);
        assert_eq!(PATCHOULI_SPELL_ORDER.len(), 5);
    }

    #[test]
    fn constants() {
        assert_eq!(MEDIUM, 30.0);
        assert_eq!(RAGE_TIME_THRESHOLD, 7200);
        assert_eq!(ENEMY_POS, 0);
        assert_eq!(PLAYER_POS, 1);
    }
}
