//! `BombData.hpp` / `BombData.cpp` — the four player bombs.
//!
//! Every calc/draw routine keeps the original timer phases, damage/cancel
//! region setup, anm script offsets and sound/screen-effect calls. Rendering
//! itself goes through the no-op animation-manager shim.

#![allow(non_snake_case)]

use crate::compat::{D3DCOLOR, FALSE};
use crate::core::{
    color_set_alpha, ramp_up, reduce_angle_add, with_rng, FloatRect, COLOR_BLACK, COLOR_NEONBLUE,
    COLOR_WHITE, ZUN_2PI, ZUN_HALF_PI, ZUN_PI,
};
use crate::game::AnmScriptFace;

use super::bullet::sprite_height;
use super::shims::*;

/// `struct BombData` — the `calc`/`draw` callbacks for one character/shottype.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct BombData {
    pub calc: BombCallback,
    pub draw: BombCallback,
}

/// `g_BombData` style table for the four shottypes (Reimu A/B, Marisa A/B).
pub const BOMB_DATA: [BombData; 4] = [
    BombData {
        calc: Some(BombReimuACalc),
        draw: Some(BombReimuADraw),
    },
    BombData {
        calc: Some(BombReimuBCalc),
        draw: Some(BombReimuBDraw),
    },
    BombData {
        calc: Some(BombMarisaACalc),
        draw: Some(BombMarisaADraw),
    },
    BombData {
        calc: Some(BombMarisaBCalc),
        draw: Some(BombMarisaBDraw),
    },
];

const PARTICLE_SPARK_GREEN: i32 = 6;

/// `static void DarkenViewport(Player *player)`.
fn DarkenViewport(player: &Player) {
    let viewport = FloatRect {
        left: GAME_REGION_POS_X,
        top: GAME_REGION_POS_Y,
        right: GAME_REGION_POS_RIGHT,
        bottom: GAME_REGION_POS_BOTTOM,
    };
    let timer = player.bomb.timer.current;
    let duration = player.bomb.duration;
    let darkness_level = if timer < 60 {
        let darkening_time_left = ramp_up(176.0, timer as f32, 60.0);
        if darkening_time_left >= 176.0 {
            176
        } else {
            darkening_time_left as i32
        }
    } else if timer >= duration - 60 {
        let darkening_time_left = ramp_up(176.0, duration as f32 - timer as f32, 60.0);
        if darkening_time_left < 0.0 {
            0
        } else {
            darkening_time_left as i32
        }
    } else {
        176
    };
    ScreenEffect_DrawRect(
        &viewport,
        color_set_alpha(COLOR_BLACK, darkness_level as D3DCOLOR),
    );
}

/// `void BombReimuACalc(Player *player)`.
pub extern "C" fn BombReimuACalc(player_ptr: *mut Player) {
    // SAFETY: `player_ptr` is `&g_Player` supplied by the chain callback.
    let player = unsafe { &mut *player_ptr };
    if player.bomb.timer.current >= player.bomb.duration {
        gui(|g| g.EndPlayerSpellcard());
        player.bomb.is_active = FALSE;
        return;
    }
    if player.bomb.timer.has_ticked() && player.bomb.timer == 0 {
        gui(|g| {
            g.ShowBombNamePortrait(
                AnmScriptFace::AnmScriptFaceBombPortrait as i32,
                TH_REIMU_A_BOMB_NAME,
            )
        });
        player.bomb.duration = 300;
        player.state_timer.set_current(360);
        for state in player.bomb.projectile_state.iter_mut() {
            *state = 0;
        }
        item_manager(|mgr| mgr.MagnetAllItems());
        effect_manager(|mgr| {
            let _ = mgr.SpawnParticles(PARTICLE_FLASH, &player.position, 1, COLOR_NEONBLUE);
        });
        player.cancel_regions[8].pos.x = player.position.x;
        player.cancel_regions[8].pos.y = player.position.y;
        player.cancel_regions[8].size.x = 256.0;
        player.cancel_regions[8].size.y = 256.0;
    }

    let timer = player.bomb.timer.current;
    if (60..180).contains(&timer) && timer % 16 == 0 {
        let i = (timer - 60) / 16;
        if i != 0 && (i as usize) < REIMU_A_BOMB_PROJECTILES {
            let idx = i as usize;
            player.bomb.projectile_state[idx] = 1;
            player.bomb.projectile_custom[idx] = 4.0;
            player.bomb.projectile_position[idx] = player.position;
            let angle_x = with_rng(|rng| rng.get_random_f32_in_range(ZUN_2PI)) - ZUN_PI;
            player.bomb.projectile_velocity[idx].x =
                angle_x.cos() * player.bomb.projectile_custom[idx];
            player.bomb.projectile_velocity[idx].y =
                angle_x.sin() * player.bomb.projectile_custom[idx];
            player.damage_region_damage_dealt[idx] = 0;
            let base = idx * VMS_PER_BOMB_PROJECTILE;
            anm_manager(|anm| {
                for j in 0..VMS_PER_BOMB_PROJECTILE {
                    anm.SetNewScript(&mut player.bomb.vms[base + j], 0x485 + j as i32);
                }
            });
            sound_player(|s| s.PlaySoundId(SOUND_FANTASY_SEAL_START));
        }
    }

    player.player_state = PLAYER_STATE_INVULNERABLE;
    for i in 0..REIMU_A_BOMB_PROJECTILES {
        if player.bomb.projectile_state[i] == 0 {
            continue;
        }
        if player.bomb.projectile_state[i] == 1 {
            if player.bomb.timer.has_ticked() {
                let bomb_pivot = if player.position_of_last_enemy_hit.x > -100.0 {
                    player.position_of_last_enemy_hit
                } else {
                    player.position
                };
                let mut angle_x = bomb_pivot.x - player.bomb.projectile_position[i].x;
                let mut angle_y = bomb_pivot.y - player.bomb.projectile_position[i].y;
                let mut vec_length = (angle_x * angle_x + angle_y * angle_y).sqrt()
                    / (player.bomb.projectile_custom[i] / 8.0);
                if vec_length < 1.0 {
                    vec_length = 1.0;
                }
                angle_x = angle_x / vec_length + player.bomb.projectile_velocity[i].x;
                angle_y = angle_y / vec_length + player.bomb.projectile_velocity[i].y;
                vec_length = (angle_x * angle_x + angle_y * angle_y).sqrt();
                player.bomb.projectile_custom[i] = vec_length.min(10.0);
                if player.bomb.projectile_custom[i] < 1.0 {
                    player.bomb.projectile_custom[i] = 1.0;
                }
                player.bomb.projectile_velocity[i].x =
                    angle_x * player.bomb.projectile_custom[i] / vec_length;
                player.bomb.projectile_velocity[i].y =
                    angle_y * player.bomb.projectile_custom[i] / vec_length;

                player.damage_region_size[i].x = 48.0;
                player.damage_region_size[i].y = 48.0;
                player.damage_region_position[i] = player.bomb.projectile_position[i];
                player.damage_region_damage[i] = 8;
                player.cancel_regions[i].pos.x = player.bomb.projectile_position[i].x;
                player.cancel_regions[i].pos.y = player.bomb.projectile_position[i].y;
                player.cancel_regions[i].size.x = 48.0;
                player.cancel_regions[i].size.y = 48.0;

                if player.damage_region_damage_dealt[i] >= 100
                    || player.bomb.timer.current >= player.bomb.duration - 30
                {
                    let pos = player.bomb.projectile_position[i];
                    effect_manager(|mgr| {
                        let _ = mgr.SpawnParticles(PARTICLE_SPARK_GREEN, &pos, 8, COLOR_WHITE);
                        let _ = mgr.SpawnParticles(PARTICLE_FLASH, &pos, 1, COLOR_NEONBLUE);
                    });
                    player.bomb.projectile_state[i] = 2;
                    let base = i * VMS_PER_BOMB_PROJECTILE;
                    for j in 0..VMS_PER_BOMB_PROJECTILE {
                        player.bomb.vms[base + j].pending_interrupt = 1;
                    }
                    player.damage_region_size[i].x = 256.0;
                    player.damage_region_size[i].y = 256.0;
                    player.damage_region_damage[i] = 200;
                    player.cancel_regions[i].size.x = 256.0;
                    player.cancel_regions[i].size.y = 256.0;
                    // ZUN moment: `projectileVelocity[i] / 8.0f;` with no assignment.
                    sound_player(|s| s.PlaySoundId(SOUND_FANTASY_SEAL_ATTACK));
                    let _ = ScreenEffect_RegisterChain(SCREEN_EFFECT_SHAKE, 16, 8, 0, 0);
                }
            }
        } else if player.bomb.projectile_state[i] != 0 && player.bomb.timer.has_ticked() {
            player.bomb.projectile_state[i] += 1;
            if player.bomb.projectile_state[i] >= 30 {
                player.bomb.projectile_state[i] = 0;
            }
        }
        player.bomb.projectile_position[i].x += game_speed() * player.bomb.projectile_velocity[i].x;
        player.bomb.projectile_position[i].y += game_speed() * player.bomb.projectile_velocity[i].y;
        anm_manager(|anm| {
            let base = i * VMS_PER_BOMB_PROJECTILE;
            for j in 0..VMS_PER_BOMB_PROJECTILE {
                let _ = anm.RunAnm(&mut player.bomb.vms[base + j]);
            }
        });
    }
    player.bomb.timer.tick();
}

/// `void BombReimuADraw(Player *player)`.
pub extern "C" fn BombReimuADraw(player_ptr: *mut Player) {
    // SAFETY: `player_ptr` is `&g_Player`.
    let player = unsafe { &mut *player_ptr };
    DarkenViewport(player);
    let region = game_manager(|g| g.game_region_position);
    anm_manager(|anm| {
        let mut idx = 0usize;
        for i in 0..REIMU_A_BOMB_PROJECTILES {
            if player.bomb.projectile_state[i] == 0 {
                idx += VMS_PER_BOMB_PROJECTILE;
                continue;
            }
            for _ in 0..VMS_PER_BOMB_PROJECTILE {
                let vm = &mut player.bomb.vms[idx];
                vm.pos = player.bomb.projectile_position[i] + vm.offset;
                vm.pos.x += region.x;
                vm.pos.y += region.y;
                vm.pos.z = 0.0;
                anm.Draw2D(vm);
                idx += 1;
            }
        }
    });
}

/// `void BombReimuBCalc(Player *player)`.
pub extern "C" fn BombReimuBCalc(player_ptr: *mut Player) {
    // SAFETY: `player_ptr` is `&g_Player`.
    let player = unsafe { &mut *player_ptr };
    if player.bomb.timer.current >= player.bomb.duration {
        gui(|g| g.EndPlayerSpellcard());
        player.bomb.is_active = FALSE;
        return;
    }
    if player.bomb.timer.has_ticked() && player.bomb.timer == 0 {
        item_manager(|mgr| mgr.MagnetAllItems());
        gui(|g| {
            g.ShowBombNamePortrait(
                AnmScriptFace::AnmScriptFaceEnemySpellcardPortrait as i32,
                TH_REIMU_B_BOMB_NAME,
            )
        });
        player.bomb.duration = 140;
        player.state_timer.set_current(200);
        anm_manager(|anm| {
            for i in 0..REIMU_B_BOMB_PROJECTILES {
                anm.SetNewScript(&mut player.bomb.vms[i], 0x489 + i as i32);
            }
        });
        sound_player(|s| s.PlaySoundId(SOUND_CHARGE_2));
        player.bomb.projectile_position[0].x = player.position.x;
        player.bomb.projectile_position[0].y = GAME_REGION_CENTER_Y;
        player.bomb.projectile_position[0].z = 0.42;
        player.bomb.projectile_position[1].x = GAME_REGION_CENTER_X;
        player.bomb.projectile_position[1].y = player.position.y;
        player.bomb.projectile_position[1].z = 0.415;
        player.bomb.projectile_position[2].x = player.position.x;
        player.bomb.projectile_position[2].y = GAME_REGION_CENTER_Y;
        player.bomb.projectile_position[2].z = 0.41;
        player.bomb.projectile_position[3].x = GAME_REGION_CENTER_X;
        player.bomb.projectile_position[3].y = player.position.y;
        player.bomb.projectile_position[3].z = 0.405;
        let _ = ScreenEffect_RegisterChain(SCREEN_EFFECT_SHAKE, 60, 2, 6, 0);
    } else {
        if player.bomb.timer == 60 {
            let _ = ScreenEffect_RegisterChain(SCREEN_EFFECT_SHAKE, 80, 20, 0, 0);
        }
        player.cancel_regions[0].size.x = 62.0;
        player.cancel_regions[0].size.y = GAME_REGION_HEIGHT;
        player.cancel_regions[1].size.x = GAME_REGION_WIDTH;
        player.cancel_regions[1].size.y = 62.0;
        player.cancel_regions[2].size.x = 62.0;
        player.cancel_regions[2].size.y = GAME_REGION_HEIGHT;
        player.cancel_regions[3].size.x = GAME_REGION_WIDTH;
        player.cancel_regions[3].size.y = 62.0;
        for i in 0..REIMU_B_BOMB_PROJECTILES {
            anm_manager(|anm| anm.RunAnm(&mut player.bomb.vms[i]));
            if player.bomb.timer.has_ticked() && player.bomb.timer.current % 2 != 0 {
                player.cancel_regions[i].pos.x =
                    player.bomb.projectile_position[i].x + player.bomb.vms[i].offset.x;
                player.cancel_regions[i].pos.y =
                    player.bomb.projectile_position[i].y + player.bomb.vms[i].offset.y;
                player.damage_region_size[i].x = player.cancel_regions[i].size.x;
                player.damage_region_size[i].y = player.cancel_regions[i].size.y;
                player.damage_region_position[i] =
                    player.bomb.projectile_position[i] + player.bomb.vms[i].offset;
                player.damage_region_damage[i] = 8;
            }
        }
    }
    player.player_state = PLAYER_STATE_INVULNERABLE;
    player.bomb.timer.tick();
}

/// `void BombReimuBDraw(Player *player)`.
pub extern "C" fn BombReimuBDraw(player_ptr: *mut Player) {
    // SAFETY: `player_ptr` is `&g_Player`.
    let player = unsafe { &mut *player_ptr };
    DarkenViewport(player);
    let region = game_manager(|g| g.game_region_position);
    anm_manager(|anm| {
        for i in 0..REIMU_B_BOMB_PROJECTILES {
            let vm = &mut player.bomb.vms[i];
            vm.pos = player.bomb.projectile_position[i] + vm.offset;
            vm.pos.x += region.x;
            vm.pos.y += region.y;
            vm.pos.z = 0.0;
            anm.Draw2DRotated(vm);
        }
    });
}

/// `void BombMarisaACalc(Player *player)`.
pub extern "C" fn BombMarisaACalc(player_ptr: *mut Player) {
    // SAFETY: `player_ptr` is `&g_Player`.
    let player = unsafe { &mut *player_ptr };
    if player.bomb.timer.current >= player.bomb.duration {
        gui(|g| g.EndPlayerSpellcard());
        player.bomb.is_active = FALSE;
        return;
    }
    if player.bomb.timer.has_ticked() && player.bomb.timer == 0 {
        item_manager(|mgr| mgr.MagnetAllItems());
        gui(|g| {
            g.ShowBombNamePortrait(
                AnmScriptFace::AnmScriptFaceEnemySpellcardPortrait as i32,
                TH_MARISA_A_BOMB_NAME,
            )
        });
        player.bomb.duration = 250;
        player.state_timer.set_current(300);
        for i in 0..MARISA_A_BOMB_PROJECTILES {
            // 3 star colours; only 8 VMs so the split is 3/3/2.
            anm_manager(|anm| anm.SetNewScript(&mut player.bomb.vms[i], 0x405 + (i % 3) as i32));
            player.bomb.projectile_position[i] = player.position;
            let star_angle = i as f32 * ZUN_2PI / 8.0;
            player.bomb.projectile_velocity[i].x = star_angle.cos() * 2.0;
            player.bomb.projectile_velocity[i].y = star_angle.sin() * 2.0;
            player.bomb.projectile_velocity[i].z = 0.0;
        }
        sound_player(|s| s.PlaySoundId(SOUND_CHARGE_2));
        let _ = ScreenEffect_RegisterChain(SCREEN_EFFECT_SHAKE, 120, 4, 1, 0);
    } else {
        for i in 0..MARISA_A_BOMB_PROJECTILES {
            player.bomb.projectile_position[i] += player.bomb.projectile_velocity[i] * game_speed();
            if player.bomb.timer.has_ticked() && player.bomb.timer.current % 3 != 0 {
                player.cancel_regions[i].pos.x = player.bomb.projectile_position[i].x;
                player.cancel_regions[i].pos.y = player.bomb.projectile_position[i].y;
                player.cancel_regions[i].size.x = 128.0;
                player.cancel_regions[i].size.y = 128.0;
                player.damage_region_size[i].x = 128.0;
                player.damage_region_size[i].y = 128.0;
                player.damage_region_position[i] = player.bomb.projectile_position[i];
                player.damage_region_damage[i] = 8;
            }
            anm_manager(|anm| anm.RunAnm(&mut player.bomb.vms[i]));
        }
    }
    player.player_state = PLAYER_STATE_INVULNERABLE;
    player.bomb.timer.tick();
}

/// `void BombMarisaADraw(Player *player)`.
pub extern "C" fn BombMarisaADraw(player_ptr: *mut Player) {
    // SAFETY: `player_ptr` is `&g_Player`.
    let player = unsafe { &mut *player_ptr };
    DarkenViewport(player);
    let region = game_manager(|g| g.game_region_position);
    anm_manager(|anm| {
        for i in 0..MARISA_A_BOMB_PROJECTILES {
            let vm = &mut player.bomb.vms[i];
            vm.pos = player.bomb.projectile_position[i];
            vm.pos.x += region.x;
            vm.pos.y += region.y;
            vm.pos.z = 0.0;
            vm.scale_x = 3.2;
            vm.scale_y = 3.2;
            anm.Draw2DRotated(vm);

            vm.pos -= player.bomb.projectile_velocity[i] * 6.0;
            vm.pos.x -= 32.0;
            vm.pos.y -= 32.0;
            vm.pos.z = 0.0;
            vm.scale_x = 2.2;
            vm.scale_y = 2.2;
            anm.Draw2DRotated(vm);

            vm.pos -= player.bomb.projectile_velocity[i] * 2.0;
            vm.pos.x += 64.0;
            vm.pos.y += 64.0;
            vm.pos.z = 0.0;

            vm.pos -= player.bomb.projectile_velocity[i] * 2.0;
            vm.pos.x -= 32.0;
            vm.pos.y -= 32.0;
            vm.pos.z = 0.0;
            vm.scale_x = 1.0;
            vm.scale_y = 1.0;
            anm.Draw2DRotated(vm);
        }
    });
}

/// `void BombMarisaBCalc(Player *player)`.
pub extern "C" fn BombMarisaBCalc(player_ptr: *mut Player) {
    // SAFETY: `player_ptr` is `&g_Player`.
    let player = unsafe { &mut *player_ptr };
    if player.bomb.timer.current >= player.bomb.duration {
        gui(|g| g.EndPlayerSpellcard());
        player.bomb.is_active = FALSE;
        player.speed_multiplier_during_bomb.x = 1.0;
        player.speed_multiplier_during_bomb.y = 1.0;
        return;
    }
    if player.bomb.timer.has_ticked() && player.bomb.timer == 0 {
        item_manager(|mgr| mgr.MagnetAllItems());
        gui(|g| {
            g.ShowBombNamePortrait(
                AnmScriptFace::AnmScriptFaceBombPortrait as i32,
                TH_MARISA_B_BOMB_NAME,
            )
        });
        player.bomb.duration = 300;
        player.state_timer.set_current(360);
        for i in 0..MARISA_B_BOMB_PROJECTILES {
            anm_manager(|anm| anm.SetNewScript(&mut player.bomb.vms[i], 0x408 + i as i32));
            player.bomb.projectile_position[i] = player.position;
        }
        sound_player(|s| s.PlaySoundId(SOUND_MASTER_SPARK));
        player.speed_multiplier_during_bomb.x = 0.3;
        player.speed_multiplier_during_bomb.y = 0.3;
    } else {
        if player.bomb.timer == 60 {
            let _ = ScreenEffect_RegisterChain(SCREEN_EFFECT_SHAKE, 60, 1, 7, 0);
        } else if player.bomb.timer == 120 {
            let _ = ScreenEffect_RegisterChain(SCREEN_EFFECT_SHAKE, 200, 24, 0, 0);
        }
        if player.bomb.timer.has_ticked() && player.bomb.timer.current % 4 != 0 {
            player.cancel_regions[0].pos.x = GAME_REGION_CENTER_X;
            player.cancel_regions[0].pos.y = player.position.y / 2.0;
            player.cancel_regions[0].size.x = GAME_REGION_WIDTH;
            player.cancel_regions[0].size.y = player.position.y;
            player.damage_region_size[0].x = GAME_REGION_WIDTH;
            player.damage_region_size[0].y = player.position.y;
            player.damage_region_position[0].x = player.cancel_regions[0].pos.x;
            player.damage_region_position[0].y = player.cancel_regions[0].pos.y;
            player.damage_region_damage[0] = 12;
        }
        anm_manager(|anm| {
            for i in 0..4 {
                let _ = anm.RunAnm(&mut player.bomb.vms[i]);
            }
        });
    }
    player.player_state = PLAYER_STATE_INVULNERABLE;
    player.bomb.timer.tick();
}

/// `void BombMarisaBDraw(Player *player)`.
pub extern "C" fn BombMarisaBDraw(player_ptr: *mut Player) {
    // SAFETY: `player_ptr` is `&g_Player`.
    let player = unsafe { &mut *player_ptr };
    DarkenViewport(player);
    let region = game_manager(|g| g.game_region_position);
    anm_manager(|anm| {
        for i in 0..MARISA_B_BOMB_PROJECTILES {
            let vm = &mut player.bomb.vms[i];
            let mut angle = ((ZUN_PI / 5.0) * i as f32) / 3.0 - ZUN_PI + ZUN_2PI / 5.0;
            let height = sprite_height(vm);
            vm.pos = player.position;
            vm.pos.x += (angle.cos() * height * vm.scale_y) / 2.0;
            vm.pos.y += (angle.sin() * height * vm.scale_y) / 2.0;
            angle = ZUN_HALF_PI - angle;
            vm.rotation.z = reduce_angle_add(angle, ZUN_PI);
            vm.pos.x += region.x;
            vm.pos.y += region.y;
            vm.pos.z = 0.0;
            anm.Draw2DRotated(vm);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bomb_table() {
        assert_eq!(BOMB_DATA.len(), 4);
        assert!(BOMB_DATA[0].calc.is_some());
        assert!(BOMB_DATA[3].draw.is_some());
        assert_eq!(PARTICLE_SPARK_GREEN, 6);
    }

    #[test]
    fn callbacks_are_callable() {
        player(|p| {
            let mut bomb = *p;
            bomb.bomb.duration = 0;
            BombReimuACalc(&mut bomb as *mut Player);
            assert_eq!(bomb.bomb.is_active, FALSE);
        });
    }
}
