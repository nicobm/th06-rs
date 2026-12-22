//! `player.cpp` — player movement, shooting, bombs and collision handling.
//!
//! Struct layouts are byte-for-byte mirrors of the 32-bit original (the
//! `ZUN_ASSERT_TYPE` sizes from the header are asserted below). C++ pointers
//! are kept as raw pointers, chain callbacks are `extern "C"` wrappers around
//! ordinary Rust functions, and the managers that are not ported yet are
//! reached through [`crate::player::shims`].
//!
//! The Cirno `/src` layout keeps `player.cpp` at the crate root; its shims live
//! in the `player/` subdirectory.

#![allow(non_snake_case, non_camel_case_types)]

pub mod shims;

use std::ffi::c_void;

use crate::compat::{BOOL, D3DXVECTOR3, FALSE, TRUE};
use crate::core::{
    built_since, button, color_set_alpha, cur_frame_input, is_pressed, radians, ramp_down, ramp_up,
    reduce_angle_add, set_vec_corners, zun_min, zun_square, ChainAddedCallback,
    ChainCallback, ChainCallbackResult, ChainDeletedCallback, ChainElem, Float2, ZunResult,
    ZunTimer, BUILD_ORDER_102B, TH_CHAIN_PRIO_CALC_PLAYER, TH_CHAIN_PRIO_DRAW_HIGH_PRIO_PLAYER,
    TH_CHAIN_PRIO_DRAW_LOW_PRIO_PLAYER,
};
use crate::game::{
    AnmAutoRotate, AnmScriptMarisa, AnmScriptPlayer, AnmScriptPlayerOption, AnmVm,
    ANM_OFFSET_PLAYER, ANM_SCRIPT_PLAYER_BULLET_HIT_OFFSET,
};

use crate::player::shims::*;

pub use self::shims::*;
pub use crate::stage as stage;
pub use crate::stage::*;

// ---------------------------------------------------------------------------
// Enums and constants from Player.hpp
// ---------------------------------------------------------------------------

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerDirection {
    MOVEMENT_NONE = 0,
    MOVEMENT_UP = 1,
    MOVEMENT_DOWN = 2,
    MOVEMENT_LEFT = 3,
    MOVEMENT_RIGHT = 4,
    MOVEMENT_UP_LEFT = 5,
    MOVEMENT_UP_RIGHT = 6,
    MOVEMENT_DOWN_LEFT = 7,
    MOVEMENT_DOWN_RIGHT = 8,
}

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Character {
    REIMU = 0,
    MARISA = 1,
}

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShotType {
    SHOT_TYPE_A = 0,
    SHOT_TYPE_B = 1,
}

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerBulletType {
    PLAYER_BULLET_DEFAULT = 0,
    PLAYER_BULLET_HOMING = 1,
    PLAYER_BULLET_ACCELERATE = 2,
    PLAYER_LASER = 3,
}

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerState {
    PLAYER_STATE_ALIVE = 0,
    PLAYER_STATE_SPAWNING = 1,
    PLAYER_STATE_DEAD = 2,
    PLAYER_STATE_INVULNERABLE = 3,
}

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptionState {
    OPTION_HIDDEN = 0,
    OPTION_UNFOCUSED = 1,
    OPTION_FOCUSING = 2,
    OPTION_FOCUSED = 3,
    OPTION_UNFOCUSING = 4,
}

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerBulletState {
    PLAYER_BULLET_STATE_INACTIVE = 0,
    PLAYER_BULLET_STATE_FIRED = 1,
    PLAYER_BULLET_STATE_COLLIDED = 2,
}

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CollisionResult {
    COLLISION_NONE = 0,
    COLLISION_HIT = 1,
    COLLISION_GRAZE = 2,
}

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GrazeResult {
    GRAZE_FALSE = 0,
    GRAZE_TRUE = 1,
    CANCELED_BY_BOMB = 2,
}

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerBulletSpawnIndex {
    BULLET_SPAWN_PLAYER = 0,
    BULLET_SPAWN_OPTIONS = 1,
}

pub const MAX_BOMB_PROJECTILES: usize = 8;
pub const VMS_PER_BOMB_PROJECTILE: usize = 4;
pub const REIMU_A_BOMB_PROJECTILES: usize = 8;
pub const REIMU_B_BOMB_PROJECTILES: usize = 4;
pub const MARISA_A_BOMB_PROJECTILES: usize = 8;
pub const MARISA_B_BOMB_PROJECTILES: usize = 4;

pub const MAX_PLAYER_BULLETS: usize = 80;
pub const MAX_DAMAGE_REGION_COUNT: usize = 32;
pub const MAX_CANCEL_REGION_COUNT: usize = 16;
pub const PLAYER_SHOT_TIMER_COUNT: usize = 2;
pub const MAX_PLAYER_OPTION_COUNT: usize = 2;
pub const SHOT_TIMER_MAX: i32 = 30;

pub type FireBulletResult = i32;
pub const FBR_STOP_SPAWNING: FireBulletResult = -2;
pub const FBR_SPAWN_MORE: FireBulletResult = -1;

pub type FireBulletCallback =
    Option<fn(&mut Player, usize, i32, i32) -> FireBulletResult>;
pub type BombCallback = Option<fn(&mut Player)>;

/// `SPAWN_FROM_OPTION(idx)` from `Player.hpp`.
#[must_use]
pub const fn spawn_from_option(idx: i32) -> i32 {
    idx + 1
}

/// `OPTION_SPAWN_INDEX(bullet)` from `Player.hpp`.
#[must_use]
pub const fn option_spawn_index(spawn_position_idx: i16) -> i16 {
    spawn_position_idx - PlayerBulletSpawnIndex::BULLET_SPAWN_OPTIONS as i16
}

// ---------------------------------------------------------------------------
// Data structures from Player.hpp
// ---------------------------------------------------------------------------

// Compile-time mirrors of the `ZUN_ASSERT_TYPE` declarations in Player.hpp.
#[cfg(target_pointer_width = "32")]
const _: () = {
    assert!(std::mem::size_of::<PlayerRect>() == 0x10);
    assert!(std::mem::size_of::<PlayerBullet>() == 0x158);
    assert!(std::mem::size_of::<BombInfo>() == 0x231c);
    assert!(std::mem::size_of::<CharacterData>() == 0x18);
    assert!(std::mem::size_of::<ShtEntry>() == 0x24);
    assert!(std::mem::size_of::<PowerData>() == 0xc);
    assert!(std::mem::size_of::<Player>() == 0x98f0);
};

/// `struct PlayerRect` (0x10 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlayerRect {
    pub pos: Float2,
    pub size: Float2,
}

/// `struct PlayerBullet` (0x158 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct PlayerBullet {
    pub vm: AnmVm,
    pub position: D3DXVECTOR3,
    pub size: D3DXVECTOR3,
    pub velocity: Float2,
    pub offset: Float2,
    pub speed: f32,
    pub angle: f32,
    pub lifetime: ZunTimer,
    pub damage: i16,
    pub bullet_state: i16,
    pub bullet_type: i16,
    pub delay_timer_idx: i16,
    pub spawn_position_idx: i16,
    /// `alignment_padding(0x2)` in the C++ struct.
    pub alignment_padding: [u8; 2],
}

impl PlayerBullet {
    pub const ZERO: Self = Self {
        vm: AnmVm::ZERO,
        position: D3DXVECTOR3::new(0.0, 0.0, 0.0),
        size: D3DXVECTOR3::new(0.0, 0.0, 0.0),
        velocity: Float2 { x: 0.0, y: 0.0 },
        offset: Float2 { x: 0.0, y: 0.0 },
        speed: 0.0,
        angle: 0.0,
        lifetime: ZunTimer::ZERO,
        damage: 0,
        bullet_state: 0,
        bullet_type: 0,
        delay_timer_idx: 0,
        spawn_position_idx: 0,
        alignment_padding: [0; 2],
    };
}

impl Default for PlayerBullet {
    fn default() -> Self {
        Self {
            vm: AnmVm::default(),
            position: D3DXVECTOR3::default(),
            size: D3DXVECTOR3::default(),
            velocity: Float2::default(),
            offset: Float2::default(),
            speed: 0.0,
            angle: 0.0,
            lifetime: ZunTimer::default(),
            damage: 0,
            bullet_state: 0,
            bullet_type: 0,
            delay_timer_idx: 0,
            spawn_position_idx: 0,
            alignment_padding: [0; 2],
        }
    }
}

/// `struct BombInfo` (0x231c bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct BombInfo {
    pub is_active: BOOL,
    pub duration: i32,
    pub timer: ZunTimer,
    pub calc: BombCallback,
    pub draw: BombCallback,
    pub projectile_state: [i32; MAX_BOMB_PROJECTILES],
    pub projectile_custom: [f32; MAX_BOMB_PROJECTILES],
    pub projectile_position: [D3DXVECTOR3; MAX_BOMB_PROJECTILES],
    pub projectile_velocity: [D3DXVECTOR3; MAX_BOMB_PROJECTILES],
    pub vms: [AnmVm; MAX_BOMB_PROJECTILES * VMS_PER_BOMB_PROJECTILE],
}

impl BombInfo {
    pub const ZERO: Self = Self {
        is_active: FALSE,
        duration: 0,
        timer: ZunTimer::ZERO,
        calc: None,
        draw: None,
        projectile_state: [0; MAX_BOMB_PROJECTILES],
        projectile_custom: [0.0; MAX_BOMB_PROJECTILES],
        projectile_position: [D3DXVECTOR3::new(0.0, 0.0, 0.0); MAX_BOMB_PROJECTILES],
        projectile_velocity: [D3DXVECTOR3::new(0.0, 0.0, 0.0); MAX_BOMB_PROJECTILES],
        vms: [AnmVm::ZERO; MAX_BOMB_PROJECTILES * VMS_PER_BOMB_PROJECTILE],
    };
}

impl Default for BombInfo {
    fn default() -> Self {
        Self {
            is_active: FALSE,
            duration: 0,
            timer: ZunTimer::default(),
            calc: None,
            draw: None,
            projectile_state: [0; MAX_BOMB_PROJECTILES],
            projectile_custom: [0.0; MAX_BOMB_PROJECTILES],
            projectile_position: [D3DXVECTOR3::default(); MAX_BOMB_PROJECTILES],
            projectile_velocity: [D3DXVECTOR3::default(); MAX_BOMB_PROJECTILES],
            vms: [AnmVm::default(); MAX_BOMB_PROJECTILES * VMS_PER_BOMB_PROJECTILE],
        }
    }
}

/// `struct CharacterData` (0x18 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct CharacterData {
    pub linear_movement_speed: f32,
    pub linear_movement_speed_focus: f32,
    pub diagonal_movement_speed: f32,
    pub diagonal_movement_speed_focus: f32,
    pub fire_bullet_callback: FireBulletCallback,
    pub fire_bullet_focus_callback: FireBulletCallback,
}

impl Default for CharacterData {
    fn default() -> Self {
        Self {
            linear_movement_speed: 0.0,
            linear_movement_speed_focus: 0.0,
            diagonal_movement_speed: 0.0,
            diagonal_movement_speed_focus: 0.0,
            fire_bullet_callback: None,
            fire_bullet_focus_callback: None,
        }
    }
}

pub use crate::combat::bullet_data::{
    PowerData, ShtEntry, G_POWER_DATA_MARISA_A, G_POWER_DATA_MARISA_B, G_POWER_DATA_REIMU_A,
    G_POWER_DATA_REIMU_B,
};

/// `struct Player` (0x98f0 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Player {
    pub vm: AnmVm,
    pub option_vms: [AnmVm; MAX_PLAYER_OPTION_COUNT + 1],
    pub position: D3DXVECTOR3,
    /// `unused_field(D3DXVECTOR3)` in the C++ struct.
    pub unused_position: D3DXVECTOR3,
    pub hitbox_top_left: D3DXVECTOR3,
    pub hitbox_bottom_right: D3DXVECTOR3,
    pub grab_item_top_left: D3DXVECTOR3,
    pub grab_item_bottom_right: D3DXVECTOR3,
    pub hitbox_size: D3DXVECTOR3,
    pub grab_item_size: D3DXVECTOR3,
    pub option_position: [D3DXVECTOR3; MAX_PLAYER_OPTION_COUNT],
    pub damage_region_position: [D3DXVECTOR3; MAX_DAMAGE_REGION_COUNT],
    pub damage_region_size: [D3DXVECTOR3; MAX_DAMAGE_REGION_COUNT],
    pub damage_region_damage: [i32; MAX_DAMAGE_REGION_COUNT],
    pub damage_region_damage_dealt: [i32; MAX_DAMAGE_REGION_COUNT],
    pub cancel_regions: [PlayerRect; MAX_CANCEL_REGION_COUNT],
    pub shot_timer: [ZunTimer; PLAYER_SHOT_TIMER_COUNT],
    pub speed_multiplier_during_bomb: Float2,
    pub respawn_timer: i32,
    pub bullet_grace_period: i32,
    pub player_state: i8,
    pub unk_9e1: u8,
    pub orb_state: i8,
    pub is_focused: i8,
    pub particle_timer: u8,
    /// `alignment_padding(0x3)` in the C++ struct.
    pub alignment_padding: [u8; 3],
    pub focus_movement_timer: ZunTimer,
    pub character_data: CharacterData,
    pub player_direction: i32,
    pub previous_speed: Float2,
    pub previous_frame_input: i16,
    /// `alignment_padding(0x2)` in the C++ struct.
    pub direction_alignment_padding: [u8; 2],
    pub position_of_last_enemy_hit: D3DXVECTOR3,
    pub bullets: [PlayerBullet; MAX_PLAYER_BULLETS],
    pub fire_bullet_timer: ZunTimer,
    pub state_timer: ZunTimer,
    pub fire_bullet_callback: FireBulletCallback,
    pub fire_bullet_focus_callback: FireBulletCallback,
    pub bomb: BombInfo,
    pub calc_chain: *mut ChainElem,
    pub draw_chain: *mut ChainElem,
    pub draw_effects_chain: *mut ChainElem,
}

impl Default for Player {
    fn default() -> Self {
        Self::new()
    }
}

impl Player {
    /// Mirrors `ZERO_MEMORY(player)` in `RegisterChain`.
    #[must_use]
    pub fn new() -> Self {
        Self {
            vm: AnmVm::ZERO,
            option_vms: [AnmVm::ZERO; MAX_PLAYER_OPTION_COUNT + 1],
            position: D3DXVECTOR3::default(),
            unused_position: D3DXVECTOR3::default(),
            hitbox_top_left: D3DXVECTOR3::default(),
            hitbox_bottom_right: D3DXVECTOR3::default(),
            grab_item_top_left: D3DXVECTOR3::default(),
            grab_item_bottom_right: D3DXVECTOR3::default(),
            hitbox_size: D3DXVECTOR3::default(),
            grab_item_size: D3DXVECTOR3::default(),
            option_position: [D3DXVECTOR3::default(); MAX_PLAYER_OPTION_COUNT],
            damage_region_position: [D3DXVECTOR3::default(); MAX_DAMAGE_REGION_COUNT],
            damage_region_size: [D3DXVECTOR3::default(); MAX_DAMAGE_REGION_COUNT],
            damage_region_damage: [0; MAX_DAMAGE_REGION_COUNT],
            damage_region_damage_dealt: [0; MAX_DAMAGE_REGION_COUNT],
            cancel_regions: [PlayerRect::default(); MAX_CANCEL_REGION_COUNT],
            shot_timer: [ZunTimer::ZERO; PLAYER_SHOT_TIMER_COUNT],
            speed_multiplier_during_bomb: Float2::default(),
            respawn_timer: 0,
            bullet_grace_period: 0,
            player_state: 0,
            unk_9e1: 0,
            orb_state: 0,
            is_focused: 0,
            particle_timer: 0,
            alignment_padding: [0; 3],
            focus_movement_timer: ZunTimer::ZERO,
            character_data: CharacterData::default(),
            player_direction: 0,
            previous_speed: Float2::default(),
            previous_frame_input: 0,
            direction_alignment_padding: [0; 2],
            position_of_last_enemy_hit: D3DXVECTOR3::default(),
            bullets: [PlayerBullet::ZERO; MAX_PLAYER_BULLETS],
            fire_bullet_timer: ZunTimer::ZERO,
            state_timer: ZunTimer::ZERO,
            fire_bullet_callback: None,
            fire_bullet_focus_callback: None,
            bomb: BombInfo::ZERO,
            calc_chain: std::ptr::null_mut(),
            draw_chain: std::ptr::null_mut(),
            draw_effects_chain: std::ptr::null_mut(),
        }
    }

    /// `ZunResult HandleInput()` (Player.cpp:708).
    pub fn HandleInput(&mut self) -> ZunResult {
        let mut option_offset_x: f32;
        let mut option_offset_y: f32;

        let _previous_direction = self.player_direction;
        self.player_direction = PlayerDirection::MOVEMENT_NONE as i32;
        if is_pressed(button::TH_BUTTON_UP) {
            self.player_direction = PlayerDirection::MOVEMENT_UP as i32;
            if is_pressed(button::TH_BUTTON_LEFT) {
                self.player_direction = PlayerDirection::MOVEMENT_UP_LEFT as i32;
            }
            if is_pressed(button::TH_BUTTON_RIGHT) {
                self.player_direction = PlayerDirection::MOVEMENT_UP_RIGHT as i32;
            }
        } else if is_pressed(button::TH_BUTTON_DOWN) {
            self.player_direction = PlayerDirection::MOVEMENT_DOWN as i32;
            if is_pressed(button::TH_BUTTON_LEFT) {
                self.player_direction = PlayerDirection::MOVEMENT_DOWN_LEFT as i32;
            }
            if is_pressed(button::TH_BUTTON_RIGHT) {
                self.player_direction = PlayerDirection::MOVEMENT_DOWN_RIGHT as i32;
            }
        } else {
            if is_pressed(button::TH_BUTTON_LEFT) {
                self.player_direction = PlayerDirection::MOVEMENT_LEFT as i32;
            }
            if is_pressed(button::TH_BUTTON_RIGHT) {
                self.player_direction = PlayerDirection::MOVEMENT_RIGHT as i32;
            }
        }

        self.is_focused = is_pressed(button::TH_BUTTON_FOCUS) as i8;

        let (speed_x, speed_y) = movement_speeds(
            self.player_direction,
            self.is_focused != 0,
            &self.character_data,
        );

        // The original has two independent `if / else if` chains here.
        if speed_x < 0.0 && self.previous_speed.x >= 0.0 {
            anm_manager(|m| {
                m.set_script(
                    &mut self.vm,
                    AnmScriptPlayer::AnmScriptPlayerMovingLeft as i32,
                )
            });
        } else if speed_x == 0.0 && self.previous_speed.x < 0.0 {
            anm_manager(|m| {
                m.set_script(
                    &mut self.vm,
                    AnmScriptPlayer::AnmScriptPlayerStoppingLeft as i32,
                )
            });
        }
        if speed_x > 0.0 && self.previous_speed.x <= 0.0 {
            anm_manager(|m| {
                m.set_script(
                    &mut self.vm,
                    AnmScriptPlayer::AnmScriptPlayerMovingRight as i32,
                )
            });
        } else if speed_x == 0.0 && self.previous_speed.x > 0.0 {
            anm_manager(|m| {
                m.set_script(
                    &mut self.vm,
                    AnmScriptPlayer::AnmScriptPlayerStoppingRight as i32,
                )
            });
        }

        self.previous_speed.x = speed_x;
        self.previous_speed.y = speed_y;

        let game_speed = supervisor(|s| s.game_speed);
        self.position.x += speed_x * self.speed_multiplier_during_bomb.x * game_speed;
        self.position.y += speed_y * self.speed_multiplier_during_bomb.y * game_speed;

        let area_pos = game_manager(|g| g.player_movement_area_top_left_pos);
        let area_size = game_manager(|g| g.player_movement_area_size);
        if self.position.x < area_pos.x {
            self.position.x = area_pos.x;
        } else if self.position.x > area_pos.x + area_size.x {
            self.position.x = area_pos.x + area_size.x;
        }
        if self.position.y < area_pos.y {
            self.position.y = area_pos.y;
        } else if self.position.y > area_pos.y + area_size.y {
            self.position.y = area_pos.y + area_size.y;
        }

        self.hitbox_top_left = self.position - self.hitbox_size;
        self.hitbox_bottom_right = self.position + self.hitbox_size;
        self.grab_item_top_left = self.position - self.grab_item_size;
        self.grab_item_bottom_right = self.position + self.grab_item_size;
        self.option_position[0] = self.position;
        self.option_position[1] = self.position;

        option_offset_x = 0.0;
        option_offset_y = 0.0;

        if game_manager(|g| g.current_power) < LEVEL_1 as u16 {
            self.orb_state = OptionState::OPTION_HIDDEN as i8;
        } else if self.orb_state == OptionState::OPTION_HIDDEN as i8 {
            self.orb_state = OptionState::OPTION_UNFOCUSED as i8;
        }

        // The C++ `switch` falls through from UNFOCUSED -> FOCUSING and from
        // FOCUSED/FOCUSING -> UNFOCUSING via the CASE_ORB_* labels. The loop
        // below replays those transitions exactly once per input frame.
        let mut orb = self.orb_state;
        loop {
            match orb {
                x if x == OptionState::OPTION_HIDDEN as i8 => {
                    self.focus_movement_timer.set_current(0);
                    break;
                }
                x if x == OptionState::OPTION_UNFOCUSED as i8 => {
                    option_offset_x = 24.0;
                    self.focus_movement_timer.set_current(0);
                    if self.is_focused != 0 {
                        self.orb_state = OptionState::OPTION_FOCUSING as i8;
                        orb = self.orb_state;
                        continue;
                    }
                    break;
                }
                x if x == OptionState::OPTION_FOCUSING as i8 => {
                    self.focus_movement_timer.tick();
                    let mut intermediate = self.focus_movement_timer.value_f32() / 8.0;
                    option_offset_y = (1.0 - intermediate) * 32.0 + -32.0;
                    intermediate *= intermediate;
                    option_offset_x = -16.0 * intermediate + 24.0;

                    if self.focus_movement_timer >= 8 {
                        self.orb_state = OptionState::OPTION_FOCUSED as i8;
                    }
                    if self.is_focused == 0 {
                        self.orb_state = OptionState::OPTION_UNFOCUSING as i8;
                        self.focus_movement_timer
                            .set_current(8 - self.focus_movement_timer.current);
                        orb = self.orb_state;
                        continue;
                    }
                    break;
                }
                x if x == OptionState::OPTION_FOCUSED as i8 => {
                    option_offset_x = 8.0;
                    option_offset_y = -32.0;
                    self.focus_movement_timer.set_current(0);
                    if self.is_focused == 0 {
                        self.orb_state = OptionState::OPTION_UNFOCUSING as i8;
                        orb = self.orb_state;
                        continue;
                    }
                    break;
                }
                x if x == OptionState::OPTION_UNFOCUSING as i8 => {
                    self.focus_movement_timer.tick();
                    let mut intermediate = self.focus_movement_timer.value_f32() / 8.0;
                    option_offset_y = 32.0 * intermediate + -32.0;
                    intermediate *= intermediate;
                    intermediate = 1.0 - intermediate;
                    option_offset_x = -16.0 * intermediate + 24.0;
                    if self.focus_movement_timer >= 8 {
                        self.orb_state = OptionState::OPTION_UNFOCUSED as i8;
                    }
                    if self.is_focused != 0 {
                        self.orb_state = OptionState::OPTION_FOCUSING as i8;
                        self.focus_movement_timer
                            .set_current(8 - self.focus_movement_timer.current);
                        orb = self.orb_state;
                        continue;
                    }
                    break;
                }
                _ => break,
            }
        }

        self.option_position[0].x -= option_offset_x;
        self.option_position[1].x += option_offset_x;
        self.option_position[0].y += option_offset_y;
        self.option_position[1].y += option_offset_y;

        if is_pressed(button::TH_BUTTON_SHOOT) && gui(|g| g.is_msg_active()) == FALSE {
            StartFiring(self);
        }
        self.previous_frame_input = cur_frame_input() as i16;
        ZunResult::ZunSuccess
    }

    /// `f32 AngleFrom(D3DXVECTOR3 *pos)` (Player.cpp:1232).
    #[must_use]
    pub fn AngleFrom(&self, pos: &D3DXVECTOR3) -> f32 {
        let rel_x = pos.x - self.position.x;
        let rel_y = pos.y - self.position.y;
        if rel_y == 0.0 && rel_x == 0.0 {
            return radians(90.0);
        }
        rel_y.atan2(rel_x)
    }

    /// `f32 AngleTo(D3DXVECTOR3 *pos)` (Player.cpp:1245).
    #[must_use]
    pub fn AngleTo(&self, pos: &D3DXVECTOR3) -> f32 {
        let rel_x = self.position.x - pos.x;
        let rel_y = self.position.y - pos.y;
        if rel_y == 0.0 && rel_x == 0.0 {
            return radians(90.0);
        }
        rel_y.atan2(rel_x)
    }

    /// `i32 CheckGraze(D3DXVECTOR3 *position, D3DXVECTOR3 *size)`.
    pub fn CheckGraze(&mut self, position: &D3DXVECTOR3, size: &D3DXVECTOR3) -> GrazeResult {
        let mut bullet_top_left = D3DXVECTOR3::default();
        let mut bullet_bottom_right = D3DXVECTOR3::default();
        bullet_top_left.x = position.x - size.x / 2.0 - 20.0;
        bullet_top_left.y = position.y - size.y / 2.0 - 20.0;
        bullet_bottom_right.x = position.x + size.x / 2.0 + 20.0;
        bullet_bottom_right.y = position.y + size.y / 2.0 + 20.0;

        for region in &self.cancel_regions {
            if region.size.x == 0.0 {
                continue;
            }
            let top_left_x = region.pos.x - region.size.x / 2.0;
            let top_left_y = region.pos.y - region.size.y / 2.0;
            let bottom_right_x = region.size.x / 2.0 + region.pos.x;
            let bottom_right_y = region.size.y / 2.0 + region.pos.y;
            // Bomb clips the bullet's hitbox, destroying it upon return.
            if !(top_left_x > bullet_bottom_right.x
                || bottom_right_x < bullet_top_left.x
                || top_left_y > bullet_bottom_right.y
                || bottom_right_y < bullet_top_left.y)
            {
                return GrazeResult::CANCELED_BY_BOMB;
            }
        }

        if self.player_state == PlayerState::PLAYER_STATE_DEAD as i8
            || self.player_state == PlayerState::PLAYER_STATE_SPAWNING as i8
        {
            return GrazeResult::GRAZE_FALSE;
        }
        if self.hitbox_top_left.x > bullet_bottom_right.x
            || self.hitbox_bottom_right.x < bullet_top_left.x
            || self.hitbox_top_left.y > bullet_bottom_right.y
            || self.hitbox_bottom_right.y < bullet_top_left.y
        {
            return GrazeResult::GRAZE_FALSE;
        }

        self.Graze(position);
        GrazeResult::GRAZE_TRUE
    }

    /// `i32 CheckHit(D3DXVECTOR3 *position, D3DXVECTOR3 *size)`.
    pub fn CheckHit(
        &mut self,
        position: &D3DXVECTOR3,
        size: &D3DXVECTOR3,
    ) -> CollisionResult {
        let mut bullet_top_left = D3DXVECTOR3::default();
        let mut bullet_bottom_right = D3DXVECTOR3::default();
        bullet_top_left.x = position.x - size.x / 2.0;
        bullet_top_left.y = position.y - size.y / 2.0;
        bullet_bottom_right.x = position.x + size.x / 2.0;
        bullet_bottom_right.y = position.y + size.y / 2.0;

        for region in &self.cancel_regions {
            if region.size.x == 0.0 {
                continue;
            }
            let top_left_x = region.pos.x - region.size.x / 2.0;
            let top_left_y = region.pos.y - region.size.y / 2.0;
            let bottom_right_x = region.pos.x + region.size.x / 2.0;
            let bottom_right_y = region.pos.y + region.size.y / 2.0;
            if !(top_left_x > bullet_bottom_right.x
                || bottom_right_x < bullet_top_left.x
                || top_left_y > bullet_bottom_right.y
                || bottom_right_y < bullet_top_left.y)
            {
                return CollisionResult::COLLISION_GRAZE;
            }
        }
        if self.hitbox_top_left.x > bullet_bottom_right.x
            || self.hitbox_top_left.y > bullet_bottom_right.y
            || self.hitbox_bottom_right.x < bullet_top_left.x
            || self.hitbox_bottom_right.y < bullet_top_left.y
        {
            return CollisionResult::COLLISION_NONE;
        }
        if self.player_state != PlayerState::PLAYER_STATE_ALIVE as i8 {
            return CollisionResult::COLLISION_HIT;
        }
        self.Die();
        CollisionResult::COLLISION_HIT
    }

    /// `BOOL CalcItemBoxCollision(D3DXVECTOR3 *, D3DXVECTOR3 *)`.
    #[must_use]
    pub fn CalcItemBoxCollision(
        &self,
        item_position: &D3DXVECTOR3,
        item_size: &D3DXVECTOR3,
    ) -> BOOL {
        if self.player_state != PlayerState::PLAYER_STATE_ALIVE as i8
            && self.player_state != PlayerState::PLAYER_STATE_INVULNERABLE as i8
        {
            return FALSE;
        }
        let item_top_left = *item_position - *item_size / 2.0;
        let item_bottom_right = *item_position + *item_size / 2.0;
        if self.grab_item_top_left.x > item_bottom_right.x
            || self.grab_item_bottom_right.x < item_top_left.x
            || self.grab_item_top_left.y > item_bottom_right.y
            || self.grab_item_bottom_right.y < item_top_left.y
        {
            FALSE
        } else {
            TRUE
        }
    }

    /// `i32 CheckLaserHit(D3DXVECTOR3 *laserCenter, D3DXVECTOR3 *laserSize,
    /// D3DXVECTOR3 *laserPosition, f32 angle, BOOL canGraze)`.
    pub fn CheckLaserHit(
        &mut self,
        laser_center: &D3DXVECTOR3,
        laser_size: &D3DXVECTOR3,
        laser_position: &D3DXVECTOR3,
        angle: f32,
        can_graze: BOOL,
    ) -> CollisionResult {
        // `laserTopLeft` is reused for the rotated player-relative position
        // and then for the laser's own corners, exactly as in the C++.
        let mut laser_bottom_right = D3DXVECTOR3::default();
        let mut laser_top_left = self.position - *laser_position;
        crate::core::rotate_point(&mut laser_bottom_right, &laser_top_left, angle);
        laser_bottom_right.z = 0.0;
        laser_top_left = laser_bottom_right + *laser_position;
        let player_relative_top_left = laser_top_left - self.hitbox_size;
        let player_relative_bottom_right = laser_top_left + self.hitbox_size;

        laser_top_left = *laser_center - *laser_size / 2.0;
        laser_bottom_right = *laser_center + *laser_size / 2.0;

        let clips = !(player_relative_top_left.x > laser_bottom_right.x
            || player_relative_bottom_right.x < laser_top_left.x
            || player_relative_top_left.y > laser_bottom_right.y
            || player_relative_bottom_right.y < laser_top_left.y);
        if !clips {
            if can_graze == FALSE {
                return CollisionResult::COLLISION_NONE;
            }
            laser_top_left.x -= 48.0;
            laser_top_left.y -= 48.0;
            laser_bottom_right.x += 48.0;
            laser_bottom_right.y += 48.0;
            if player_relative_top_left.x > laser_bottom_right.x
                || player_relative_bottom_right.x < laser_top_left.x
                || player_relative_top_left.y > laser_bottom_right.y
                || player_relative_bottom_right.y < laser_top_left.y
            {
                return CollisionResult::COLLISION_NONE;
            }
            if self.player_state == PlayerState::PLAYER_STATE_DEAD as i8
                || self.player_state == PlayerState::PLAYER_STATE_SPAWNING as i8
            {
                return CollisionResult::COLLISION_NONE;
            }
            let grazed_position = self.position;
            self.Graze(&grazed_position);
            return CollisionResult::COLLISION_GRAZE;
        }

        // LASER_COLLISION:
        if self.player_state != PlayerState::PLAYER_STATE_ALIVE as i8 {
            return CollisionResult::COLLISION_NONE;
        }
        self.Die();
        CollisionResult::COLLISION_HIT
    }

    /// `i32 CalcDamage(D3DXVECTOR3 *enemyPos, D3DXVECTOR3 *enemySize,
    /// BOOL *hitByBomb)`.
    pub fn CalcDamage(
        &mut self,
        enemy_position: &D3DXVECTOR3,
        enemy_size: &D3DXVECTOR3,
        hit_by_bomb: &mut BOOL,
    ) -> i32 {
        let mut enemy_top_left = D3DXVECTOR3::default();
        let mut enemy_bottom_right = D3DXVECTOR3::default();
        set_vec_corners(
            &mut enemy_top_left,
            &mut enemy_bottom_right,
            enemy_position,
            enemy_size,
        );

        *hit_by_bomb = FALSE;
        let mut damage = 0i32;

        for i in 0..MAX_PLAYER_BULLETS {
            let bullet = &mut self.bullets[i];
            if bullet.bullet_state == PlayerBulletState::PLAYER_BULLET_STATE_INACTIVE as i16
                || (bullet.bullet_state != PlayerBulletState::PLAYER_BULLET_STATE_FIRED as i16
                    && bullet.bullet_type != PlayerBulletType::PLAYER_BULLET_ACCELERATE as i16)
            {
                continue;
            }

            let mut bullet_top_left = D3DXVECTOR3::default();
            let mut bullet_bottom_right = D3DXVECTOR3::default();
            set_vec_corners(
                &mut bullet_top_left,
                &mut bullet_bottom_right,
                &bullet.position,
                &bullet.size,
            );
            if bullet_top_left.y > enemy_bottom_right.y
                || bullet_top_left.x > enemy_bottom_right.x
                || bullet_bottom_right.y < enemy_top_left.y
                || bullet_bottom_right.x < enemy_top_left.x
            {
                continue;
            }

            if self.bomb.is_active == FALSE {
                damage += bullet.damage as i32;
            } else {
                // Bullets do less damage during bombs.
                let reduced = bullet.damage / 3;
                damage += if reduced != 0 { reduced as i32 } else { 1 };
            }

            if bullet.bullet_type == PlayerBulletType::PLAYER_BULLET_ACCELERATE as i16 {
                bullet.damage /= 4;
                if bullet.damage == 0 {
                    bullet.damage = 1;
                }
                match bullet.vm.script_id as i32 {
                    x if x == AnmScriptMarisa::AnmScriptMarisaMissileTiny as i32 => {
                        bullet.size.x = 32.0;
                        bullet.size.y = 32.0;
                    }
                    x if x == AnmScriptMarisa::AnmScriptMarisaMissileSmall as i32 => {
                        bullet.size.x = 42.0;
                        bullet.size.y = 42.0;
                    }
                    x if x == AnmScriptMarisa::AnmScriptMarisaMissileMedium as i32 => {
                        bullet.size.x = 48.0;
                        bullet.size.y = 48.0;
                    }
                    x if x == AnmScriptMarisa::AnmScriptMarisaMissileLarge as i32 => {
                        bullet.size.x = 48.0;
                        bullet.size.y = 48.0;
                    }
                    _ => {}
                }
                if bullet.lifetime.current % 6 == 0 {
                    effect_manager(|m| {
                        m.spawn_particles(
                            PARTICLE_SPARK_RED,
                            &bullet.position,
                            1,
                            crate::core::COLOR_WHITE,
                        )
                    });
                }
            }

            if bullet.bullet_type != PlayerBulletType::PLAYER_LASER as i16 {
                if bullet.bullet_state == PlayerBulletState::PLAYER_BULLET_STATE_FIRED as i16 {
                    // Hit effects are a constant offset from the bullet's script.
                    let hit_script =
                        bullet.vm.script_id as i32 + ANM_SCRIPT_PLAYER_BULLET_HIT_OFFSET;
                    anm_manager(|m| m.set_script(&mut bullet.vm, hit_script));
                    effect_manager(|m| {
                        m.spawn_particles(
                            PARTICLE_SPARK_RED,
                            &bullet.position,
                            1,
                            crate::core::COLOR_WHITE,
                        )
                    });
                    bullet.position.z = 0.1;
                }
                bullet.bullet_state = PlayerBulletState::PLAYER_BULLET_STATE_COLLIDED as i16;
                bullet.velocity.x /= 8.0;
                bullet.velocity.y /= 8.0;
            } else {
                self.particle_timer = self.particle_timer.wrapping_add(1);
                if self.particle_timer.is_multiple_of(8) {
                    let mut spark_pos = *enemy_position;
                    spark_pos.x = bullet.position.x;
                    effect_manager(|m| {
                        m.spawn_particles(
                            PARTICLE_SPARK_RED,
                            &spark_pos,
                            1,
                            crate::core::COLOR_WHITE,
                        )
                    });
                }
            }
        }

        for i in 0..MAX_DAMAGE_REGION_COUNT {
            if self.damage_region_size[i].x <= 0.0 {
                continue;
            }
            let top_left = self.damage_region_position[i] - self.damage_region_size[i] / 2.0;
            let bottom_right = self.damage_region_position[i] + self.damage_region_size[i] / 2.0;
            if top_left.x > enemy_bottom_right.x
                || bottom_right.x < enemy_top_left.x
                || top_left.y > enemy_bottom_right.y
                || bottom_right.y < enemy_top_left.y
            {
                continue;
            }
            damage += self.damage_region_damage[i];
            self.damage_region_damage_dealt[i] += self.damage_region_damage[i];
            self.particle_timer = self.particle_timer.wrapping_add(1);
            if self.particle_timer.is_multiple_of(4) {
                effect_manager(|m| {
                    m.spawn_particles(
                        PARTICLE_BOMB_FLASH,
                        enemy_position,
                        1,
                        crate::core::COLOR_WHITE,
                    )
                });
            }
            if self.bomb.is_active != FALSE {
                *hit_by_bomb = TRUE;
            }
        }
        damage
    }

    /// `void Graze(D3DXVECTOR3 *grazedPosition)` (Player.cpp:657).
    pub fn Graze(&mut self, grazed_position: &D3DXVECTOR3) {
        // The graze-in-bomb behaviour was removed in 1.02b; this build is
        // 1.02h, so the test is always taken.
        if !(built_since(BUILD_ORDER_102B) && self.bomb.is_active != FALSE) {
            game_manager(|g| {
                if g.graze_in_stage < 9999 {
                    g.graze_in_stage += 1;
                }
                if g.graze_in_total < 999999 {
                    g.graze_in_total += 1;
                }
            });
        }

        let particle_position = (self.position + *grazed_position) / 2.0;
        effect_manager(|m| {
            m.spawn_particles(
                PARTICLE_SPARK_SMALL,
                &particle_position,
                1,
                crate::core::COLOR_WHITE,
            )
        });
        game_manager(|g| g.add_score(500));
        game_manager(|g| g.increase_subrank(6));
        gui(|g| g.redraw_frames.set_graze_counter(2));
        sound_player(|s| s.PlaySoundId(SOUND_GRAZE, 0));
    }

    /// `void Die()` (Player.cpp:684).
    pub fn Die(&mut self) {
        enemy_manager(|m| m.spellcard.is_capturing = FALSE);
        effect_manager(|m| {
            m.spawn_particles(
                PARTICLE_FLASH,
                &self.position,
                1,
                crate::core::COLOR_NEONBLUE,
            )
        });
        effect_manager(|m| {
            m.spawn_particles(
                PARTICLE_SPARK_GREEN,
                &self.position,
                16,
                crate::core::COLOR_WHITE,
            )
        });
        self.player_state = PlayerState::PLAYER_STATE_DEAD as i8;
        self.state_timer.set_current(0);
        sound_player(|s| s.PlaySoundId(SOUND_PICHUN, 0));
        game_manager(|g| {
            g.deaths += 1;
        });
        for timer in &mut self.shot_timer {
            timer.set_current(2);
        }
    }

    /// The `spawning:` label in `OnUpdate` (Player.cpp:1129).
    fn spawning_step(&mut self) {
        self.bullet_grace_period = 90;
        let scale_factor = 1.0 - self.state_timer.value_f32() / 30.0;
        self.vm.scale_y = 2.0 * scale_factor + 1.0;
        self.vm.scale_x = 1.0 - scale_factor;
        self.vm.flags.set_blend_mode_bit(true);
        self.speed_multiplier_during_bomb.x = 1.0;
        self.speed_multiplier_during_bomb.y = 1.0;
        self.vm.color = color_set_alpha(
            crate::core::COLOR_WHITE,
            ramp_up(255.0, self.state_timer.current as f32, 30.0) as u32,
        );
        self.respawn_timer = 0;
        if self.state_timer >= 30 {
            self.player_state = PlayerState::PLAYER_STATE_INVULNERABLE as i8;
            self.vm.scale_y = 1.0;
            self.vm.scale_x = 1.0;
            self.vm.color = crate::core::COLOR_WHITE;
            self.vm.flags.set_blend_mode_bit(false);
            self.state_timer.set_current(240);
            self.respawn_timer = 6;
        }
    }
}

/// The `switch (playerDirection)` of `HandleInput`, kept as a pure
/// helper so it can be checked independently of the global input state.
#[must_use]
pub fn movement_speeds(direction: i32, focus: bool, data: &CharacterData) -> (f32, f32) {
    let mut speed_x = 0.0f32;
    let mut speed_y = 0.0f32;
    match direction {
        x if x == PlayerDirection::MOVEMENT_RIGHT as i32 => {
            speed_x = if focus {
                data.linear_movement_speed_focus
            } else {
                data.linear_movement_speed
            };
        }
        x if x == PlayerDirection::MOVEMENT_LEFT as i32 => {
            speed_x = if focus {
                -data.linear_movement_speed_focus
            } else {
                -data.linear_movement_speed
            };
        }
        x if x == PlayerDirection::MOVEMENT_UP as i32 => {
            speed_y = if focus {
                -data.linear_movement_speed_focus
            } else {
                -data.linear_movement_speed
            };
        }
        x if x == PlayerDirection::MOVEMENT_DOWN as i32 => {
            speed_y = if focus {
                data.linear_movement_speed_focus
            } else {
                data.linear_movement_speed
            };
        }
        x if x == PlayerDirection::MOVEMENT_UP_LEFT as i32 => {
            speed_x = if focus {
                -data.diagonal_movement_speed_focus
            } else {
                -data.diagonal_movement_speed
            };
            speed_y = speed_x;
        }
        x if x == PlayerDirection::MOVEMENT_DOWN_LEFT as i32 => {
            speed_x = if focus {
                -data.diagonal_movement_speed_focus
            } else {
                -data.diagonal_movement_speed
            };
            speed_y = -speed_x;
        }
        x if x == PlayerDirection::MOVEMENT_UP_RIGHT as i32 => {
            speed_x = if focus {
                data.diagonal_movement_speed_focus
            } else {
                data.diagonal_movement_speed
            };
            speed_y = -speed_x;
        }
        x if x == PlayerDirection::MOVEMENT_DOWN_RIGHT as i32 => {
            speed_x = if focus {
                data.diagonal_movement_speed_focus
            } else {
                data.diagonal_movement_speed
            };
            speed_y = speed_x;
        }
        _ => {}
    }
    (speed_x, speed_y)
}

// ---------------------------------------------------------------------------
// Static data from Player.cpp / BulletData.hpp
// ---------------------------------------------------------------------------

/// TODO(port): replace with the real `BombData` implementations from
pub use crate::combat::bomb_data::{BombData, BOMB_DATA as G_BOMB_DATA};

// ---------------------------------------------------------------------------
// Bullet spawning / updating (static functions in Player.cpp)
// ---------------------------------------------------------------------------

fn fire_single_bullet_fields(
    shot_timer: &mut [ZunTimer; PLAYER_SHOT_TIMER_COUNT],
    player_pos: D3DXVECTOR3,
    option_position: &[D3DXVECTOR3; MAX_PLAYER_OPTION_COUNT],
    bullet: &mut PlayerBullet,
    entry_idx: i32,
    fire_timer: i32,
    power_data: &[PowerData],
) -> FireBulletResult {
    let mut power_idx = 0usize;
    let current_power = game_manager(|g| g.current_power as i32);
    while power_idx < power_data.len()
        && current_power >= power_data[power_idx].next_power_threshold
    {
        power_idx += 1;
    }
    // TODO(port): real power tables always end at LEVEL_UNREACHABLE.
    if power_idx >= power_data.len() || power_data[power_idx].entries == 0 {
        return FBR_STOP_SPAWNING;
    }
    let level = &power_data[power_idx];
    if entry_idx < 0 || entry_idx >= level.num_entries {
        return FBR_STOP_SPAWNING;
    }
    let Some(sht_entry) = level.entries_slice().get(entry_idx as usize) else {
        return FBR_STOP_SPAWNING;
    };

    let mut shoot_bullet = false;
    if sht_entry.bullet_type == PlayerBulletType::PLAYER_LASER as u8 {
        let delay_timer_idx = sht_entry.delay as usize;
        if delay_timer_idx < PLAYER_SHOT_TIMER_COUNT && shot_timer[delay_timer_idx] == 0 {
            shot_timer[delay_timer_idx].set_current(sht_entry.fire_rate as i32);
            bullet.delay_timer_idx = sht_entry.delay;
            bullet.spawn_position_idx = sht_entry.spawn_position_idx as i16;
            bullet.offset.x = sht_entry.offset.x;
            bullet.offset.y = sht_entry.offset.y;
            shoot_bullet = true;
        }
    } else if fire_timer % sht_entry.fire_rate as i32 == sht_entry.delay as i32 {
        shoot_bullet = true;
    }

    if shoot_bullet {
        anm_manager(|m| m.set_script(&mut bullet.vm, sht_entry.anm_script as i32));

        if sht_entry.spawn_position_idx == PlayerBulletSpawnIndex::BULLET_SPAWN_PLAYER as u8 {
            bullet.position = player_pos;
        } else {
            let idx = option_spawn_index(sht_entry.spawn_position_idx as i16) as usize;
            if idx < MAX_PLAYER_OPTION_COUNT {
                bullet.position = option_position[idx];
            }
        }
        bullet.position.x += sht_entry.offset.x;
        bullet.position.y += sht_entry.offset.y;
        bullet.position.z = 0.495;

        bullet.size.x = sht_entry.size.x;
        bullet.size.y = sht_entry.size.y;
        bullet.size.z = 1.0;
        bullet.angle = sht_entry.angle;
        bullet.speed = sht_entry.speed;

        bullet.velocity.x = sht_entry.angle.cos() * sht_entry.speed;
        bullet.velocity.y = sht_entry.angle.sin() * sht_entry.speed;

        bullet.lifetime.set_current(0);
        bullet.bullet_type = sht_entry.bullet_type as i16;
        bullet.damage = sht_entry.damage as i16;
        if is_valid_sfx(sht_entry.shoot_sfx) {
            sound_player(|s| s.PlaySoundId(sht_entry.shoot_sfx as i32, 0));
        }
        return (entry_idx >= level.num_entries - 1) as FireBulletResult;
    }

    if entry_idx >= level.num_entries - 1 {
        FBR_STOP_SPAWNING
    } else {
        FBR_SPAWN_MORE
    }
}

/// `static FireBulletResult FireSingleBullet(...)` (Player.cpp:22).
pub fn FireSingleBullet(
    player: &mut Player,
    bullet: &mut PlayerBullet,
    entry_idx: i32,
    fire_timer: i32,
    power_data: &[PowerData],
) -> FireBulletResult {
    fire_single_bullet_fields(
        &mut player.shot_timer,
        player.position,
        &player.option_position,
        bullet,
        entry_idx,
        fire_timer,
        power_data,
    )
}

fn FireBulletReimuA(
    player: &mut Player,
    bullet_idx: usize,
    entry_idx: i32,
    fire_timer: i32,
) -> FireBulletResult {
    fire_single_bullet_fields(
        &mut player.shot_timer,
        player.position,
        &player.option_position,
        &mut player.bullets[bullet_idx],
        entry_idx,
        fire_timer,
        &G_POWER_DATA_REIMU_A,
    )
}

fn FireBulletReimuB(
    player: &mut Player,
    bullet_idx: usize,
    entry_idx: i32,
    fire_timer: i32,
) -> FireBulletResult {
    fire_single_bullet_fields(
        &mut player.shot_timer,
        player.position,
        &player.option_position,
        &mut player.bullets[bullet_idx],
        entry_idx,
        fire_timer,
        &G_POWER_DATA_REIMU_B,
    )
}

fn FireBulletMarisaA(
    player: &mut Player,
    bullet_idx: usize,
    entry_idx: i32,
    fire_timer: i32,
) -> FireBulletResult {
    fire_single_bullet_fields(
        &mut player.shot_timer,
        player.position,
        &player.option_position,
        &mut player.bullets[bullet_idx],
        entry_idx,
        fire_timer,
        &G_POWER_DATA_MARISA_A,
    )
}

fn FireBulletMarisaB(
    player: &mut Player,
    bullet_idx: usize,
    entry_idx: i32,
    fire_timer: i32,
) -> FireBulletResult {
    fire_single_bullet_fields(
        &mut player.shot_timer,
        player.position,
        &player.option_position,
        &mut player.bullets[bullet_idx],
        entry_idx,
        fire_timer,
        &G_POWER_DATA_MARISA_B,
    )
}

pub static G_CHAR_DATA: [CharacterData; 5] = [
    CharacterData {
        linear_movement_speed: 4.0,
        linear_movement_speed_focus: 2.0,
        diagonal_movement_speed: 4.0,
        diagonal_movement_speed_focus: 2.0,
        fire_bullet_callback: Some(FireBulletReimuA),
        fire_bullet_focus_callback: Some(FireBulletReimuA),
    },
    CharacterData {
        linear_movement_speed: 4.0,
        linear_movement_speed_focus: 2.0,
        diagonal_movement_speed: 4.0,
        diagonal_movement_speed_focus: 2.0,
        fire_bullet_callback: Some(FireBulletReimuB),
        fire_bullet_focus_callback: Some(FireBulletReimuB),
    },
    CharacterData {
        linear_movement_speed: 5.0,
        linear_movement_speed_focus: 2.5,
        diagonal_movement_speed: 5.0,
        diagonal_movement_speed_focus: 2.5,
        fire_bullet_callback: Some(FireBulletMarisaA),
        fire_bullet_focus_callback: Some(FireBulletMarisaA),
    },
    CharacterData {
        linear_movement_speed: 5.0,
        linear_movement_speed_focus: 2.5,
        diagonal_movement_speed: 5.0,
        diagonal_movement_speed_focus: 2.5,
        fire_bullet_callback: Some(FireBulletMarisaB),
        fire_bullet_focus_callback: Some(FireBulletMarisaB),
    },
    // "Rin???" — unused entry with NULL callbacks in the original.
    CharacterData {
        linear_movement_speed: 4.0,
        linear_movement_speed_focus: 2.0,
        diagonal_movement_speed: 4.0,
        diagonal_movement_speed_focus: 2.0,
        fire_bullet_callback: None,
        fire_bullet_focus_callback: None,
    },
];

/// `static void FireShots(Player *player, i32 fireTimer)` (Player.cpp:125).
pub fn FireShots(player: &mut Player, fire_timer: i32) {
    let mut entry_idx = 0i32;
    for i in 0..MAX_PLAYER_BULLETS {
        if player.bullets[i].bullet_state
            != PlayerBulletState::PLAYER_BULLET_STATE_INACTIVE as i16
        {
            continue;
        }
        loop {
            // WHILE_LOOP:
            let callback = if player.is_focused == 0 {
                player.fire_bullet_callback
            } else {
                player.fire_bullet_focus_callback
            };
            let bullet_result = match callback {
                Some(f) => f(player, i, entry_idx, fire_timer),
                None => FBR_STOP_SPAWNING,
            };
            let bullet = &mut player.bullets[i];
            if bullet_result >= 0 {
                bullet.vm.pos.x = bullet.position.x;
                bullet.vm.pos.y = bullet.position.y;
                bullet.vm.pos.z = 0.495;
                bullet.bullet_state = PlayerBulletState::PLAYER_BULLET_STATE_FIRED as i16;
            }
            if bullet_result == FBR_STOP_SPAWNING {
                return;
            }
            if bullet_result > 0 {
                return;
            }
            entry_idx += 1;
            if bullet_result != FBR_SPAWN_MORE {
                break;
            }
        }
    }
}

/// `static void UpdateBullets(Player *player)` (Player.cpp:172).
pub fn UpdateBullets(player: &mut Player) {
    for timer in &mut player.shot_timer {
        if timer.current != 0 {
            timer.decrement(1);
        }
    }

    let game_speed = supervisor(|s| s.game_speed);
    for i in 0..MAX_PLAYER_BULLETS {
        let bullet = &mut player.bullets[i];
        if bullet.bullet_state == PlayerBulletState::PLAYER_BULLET_STATE_INACTIVE as i16 {
            continue;
        }

        match bullet.bullet_type as i32 {
            x if x == PlayerBulletType::PLAYER_BULLET_HOMING as i32 => {
                if bullet.bullet_state == PlayerBulletState::PLAYER_BULLET_STATE_FIRED as i16 {
                    if player.position_of_last_enemy_hit.x > -100.0
                        && bullet.lifetime.current < 40
                        && bullet.lifetime.has_ticked()
                    {
                        let mut vector_x = player.position_of_last_enemy_hit.x - bullet.position.x;
                        let mut vector_y = player.position_of_last_enemy_hit.y - bullet.position.y;
                        let mut vec_length = (zun_square(vector_x) + zun_square(vector_y)).sqrt()
                            / (bullet.speed / 4.0);
                        if vec_length < 1.0 {
                            vec_length = 1.0;
                        }
                        vector_x = vector_x / vec_length + bullet.velocity.x;
                        vector_y = vector_y / vec_length + bullet.velocity.y;
                        vec_length = (zun_square(vector_x) + zun_square(vector_y)).sqrt();
                        bullet.speed = zun_min(vec_length, 10.0);
                        if bullet.speed < 1.0 {
                            bullet.speed = 1.0;
                        }
                        bullet.velocity.x = vector_x * bullet.speed / vec_length;
                        bullet.velocity.y = vector_y * bullet.speed / vec_length;
                    } else if bullet.speed < 10.0 {
                        bullet.speed += 0.33333333;
                        let vector_x = bullet.velocity.x;
                        let vector_y = bullet.velocity.y;
                        let vec_length = (zun_square(vector_x) + zun_square(vector_y)).sqrt();
                        bullet.velocity.x = vector_x * bullet.speed / vec_length;
                        bullet.velocity.y = vector_y * bullet.speed / vec_length;
                    }
                }
            }
            x if x == PlayerBulletType::PLAYER_BULLET_ACCELERATE as i32 => {
                if bullet.bullet_state == PlayerBulletState::PLAYER_BULLET_STATE_FIRED as i16 {
                    bullet.velocity.y -= 0.3;
                }
            }
            x if x == PlayerBulletType::PLAYER_LASER as i32 => {
                let idx = option_spawn_index(bullet.spawn_position_idx) as usize;
                if player.shot_timer[bullet.delay_timer_idx as usize] == 70
                    || player.shot_timer[bullet.delay_timer_idx as usize] == 1
                {
                    bullet.vm.pending_interrupt = 1;
                }
                if idx < MAX_PLAYER_OPTION_COUNT {
                    bullet.position = player.option_position[idx];
                }
                bullet.position.x += bullet.offset.x;
                bullet.position.y /= 2.0;
                bullet.position.z = 0.44;
                bullet.vm.scale_y = bullet.position.y * 2.0 / 14.0;
                bullet.size.y = bullet.position.y * 2.0;
            }
            _ => {}
        }

        bullet.position.x += bullet.velocity.x * game_speed;
        bullet.position.y += bullet.velocity.y * game_speed;
        bullet.vm.pos.x = bullet.position.x;
        bullet.vm.pos.y = bullet.position.y;
        bullet.vm.pos.z = bullet.position.z;

        if bullet.bullet_type != PlayerBulletType::PLAYER_LASER as i16 {
            let (width, height) = sprite_size(&bullet.vm);
            let in_bounds = game_manager(|g| {
                g.is_in_bounds(bullet.position.x, bullet.position.y, width, height)
            });
            if in_bounds == FALSE {
                bullet.bullet_state = PlayerBulletState::PLAYER_BULLET_STATE_INACTIVE as i16;
            }
        }
        if anm_manager(|m| m.run_anm(&mut bullet.vm)) != SCRIPT_RUNNING {
            bullet.bullet_state = PlayerBulletState::PLAYER_BULLET_STATE_INACTIVE as i16;
        }
        bullet.lifetime.tick();
    }
}

/// `static void DrawBullets(Player *player)` (Player.cpp:291).
pub fn DrawBullets(player: &mut Player) {
    for bullet in &mut player.bullets {
        if bullet.bullet_state != PlayerBulletState::PLAYER_BULLET_STATE_FIRED as i16 {
            continue;
        }
        if bullet.vm.auto_rotate != AnmAutoRotate::AnmAutoRotateOff as i16 {
            bullet.vm.rotation.z = radians(90.0) - reduce_angle_add(bullet.angle, radians(180.0));
        }
        anm_manager(|m| m.draw_3d(&bullet.vm));
    }
}

/// `static void DrawHitBullets(Player *player)` (Player.cpp:310).
pub fn DrawHitBullets(player: &mut Player) {
    for bullet in &mut player.bullets {
        if bullet.bullet_state != PlayerBulletState::PLAYER_BULLET_STATE_COLLIDED as i16 {
            continue;
        }
        if bullet.vm.auto_rotate != AnmAutoRotate::AnmAutoRotateOff as i16 {
            bullet.vm.rotation.z = radians(90.0) - reduce_angle_add(bullet.angle, radians(180.0));
        }
        bullet.vm.pos.z = 0.4;
        anm_manager(|m| m.draw_3d(&bullet.vm));
    }
}

/// `static ZunResult UpdateFiring(Player *player)` (Player.cpp:329).
pub fn UpdateFiring(player: &mut Player) -> ZunResult {
    if player.fire_bullet_timer.current < 0 {
        return ZunResult::ZunSuccess;
    }
    let bomb_blocks = player.bomb.is_active != FALSE
        && game_manager(|g| g.character) == Character::MARISA as u8
        && game_manager(|g| g.shot_type) == ShotType::SHOT_TYPE_B as u8;
    if player.fire_bullet_timer.has_ticked() && !bomb_blocks {
        FireShots(player, player.fire_bullet_timer.current);
    }
    player.fire_bullet_timer.tick();
    if player.fire_bullet_timer.current >= SHOT_TIMER_MAX
        || player.player_state == PlayerState::PLAYER_STATE_DEAD as i8
        || player.player_state == PlayerState::PLAYER_STATE_SPAWNING as i8
    {
        player.fire_bullet_timer.set_current(-1);
    }
    ZunResult::ZunSuccess
}

/// `static void StartFiring(Player *player)` (Player.cpp:699).
pub fn StartFiring(player: &mut Player) {
    if player.fire_bullet_timer.current < 0 {
        player.fire_bullet_timer.set_current(0);
    }
}

// ---------------------------------------------------------------------------
// Chain callbacks
// ---------------------------------------------------------------------------

/// `static ChainCallbackResult OnUpdate(Player *player)`.
pub fn OnUpdate(player: &mut Player) -> ChainCallbackResult {
    if game_manager(|g| g.is_time_stopped) != 0 {
        return ChainCallbackResult::Continue;
    }
    for region in &mut player.damage_region_size {
        region.x = 0.0;
    }
    for region in &mut player.cancel_regions {
        region.size.x = 0.0;
    }

    if player.bomb.is_active != FALSE {
        if let Some(calc) = player.bomb.calc {
            // The callback is one of `G_BOMB_DATA`, which only needs the
            // player pointer installed by `RegisterChain`.
            calc(player);
        }
    } else if gui(|g| g.is_msg_active()) == FALSE
        && player.respawn_timer != 0
        && game_manager(|g| g.bombs_remaining) > 0
        && crate::core::was_pressed(button::TH_BUTTON_BOMB)
        && player.bomb.calc.is_some()
    {
        game_manager(|g| {
            g.bombs_used += 1;
            g.bombs_remaining -= 1;
        });
        gui(|g| g.redraw_frames.set_bomb_icons(2));
        player.bomb.is_active = TRUE;
        player.bomb.timer.set_current(0);
        player.bomb.duration = 999;
        if let Some(calc) = player.bomb.calc {
            calc(player);
        }
        enemy_manager(|m| m.spellcard.is_capturing = FALSE);
        game_manager(|g| g.decrease_subrank(200));
        let (ticks_active, capturing) =
            enemy_manager(|m| (m.spellcard.ticks_active, m.spellcard.is_capturing));
        let _ = capturing;
        enemy_manager(|m| m.spellcard.used_bomb_tick = ticks_active);
    }

    if player.player_state == PlayerState::PLAYER_STATE_DEAD as i8 {
        if player.respawn_timer != 0 {
            player.respawn_timer -= 1;
            if player.respawn_timer == 0 {
                game_manager(|g| g.full_power_score_idx = 0);
                let lives = game_manager(|g| g.lives_remaining);
                if lives > 0 {
                    let pos = player.position;
                    item_manager(|m| {
                        m.spawn_item(&pos, ITEM_POWER_BIG, ITEM_STATE_SPAWNED_BY_PLAYER_DEATH);
                        for _ in 0..5 {
                            m.spawn_item(
                                &pos,
                                ITEM_POWER_SMALL,
                                ITEM_STATE_SPAWNED_BY_PLAYER_DEATH,
                            );
                        }
                    });
                    game_manager(|g| {
                        if g.current_power as i32 <= POWER_PER_LEVEL {
                            g.current_power = 0;
                        } else {
                            g.current_power -= POWER_PER_LEVEL as u16;
                        }
                    });
                    gui(|g| g.redraw_frames.set_power_gauge(2));
                } else {
                    let pos = player.position;
                    item_manager(|m| {
                        for _ in 0..5 {
                            m.spawn_item(&pos, ITEM_FULL_POWER, ITEM_STATE_SPAWNED_BY_PLAYER_DEATH);
                        }
                    });
                    game_manager(|g| {
                        g.current_power = 0;
                        // Disable earning lives from score after a continue.
                        g.lives_earned = -1;
                    });
                    gui(|g| g.redraw_frames.set_power_gauge(2));
                }
                game_manager(|g| g.decrease_subrank(1600));
            }
        } else {
            let scale_factor = player.state_timer.value_f32() / 30.0;
            player.vm.scale_y = 3.0 * scale_factor + 1.0;
            player.vm.scale_x = 1.0 - scale_factor;
            player.vm.color = color_set_alpha(
                crate::core::COLOR_WHITE,
                ramp_down(255.0, player.state_timer.value_f32(), 30.0) as u32,
            );
            player.vm.flags.set_blend_mode_bit(true);
            player.previous_speed.x = 0.0;
            player.previous_speed.y = 0.0;
            if player.state_timer >= 30 {
                player.player_state = PlayerState::PLAYER_STATE_SPAWNING as i8;
                let region_size = game_manager(|g| g.game_region_size);
                player.position.x = region_size.x / 2.0;
                player.position.y = region_size.y - 64.0;
                player.position.z = 0.2;
                player.state_timer.set_current(0);
                player.vm.scale_y = 3.0;
                player.vm.scale_x = 3.0;
                anm_manager(|m| {
                    m.set_script(&mut player.vm, AnmScriptPlayer::AnmScriptPlayerIdle as i32)
                });
                let lives = game_manager(|g| g.lives_remaining);
                if lives <= 0 {
                    game_manager(|g| g.is_in_retry_menu = 1);
                } else {
                    let bombs = supervisor(|s| {
                        let gm = game_manager(|g| {
                            (g.difficulty, g.is_in_practice_mode, g.bombs_remaining)
                        });
                        if gm.0 < EXTRA && gm.1 == 0 {
                            s.default_config.bomb_count as i8
                        } else {
                            DEFAULT_BOMB_COUNT as i8
                        }
                    });
                    game_manager(|g| {
                        g.lives_remaining -= 1;
                        g.bombs_remaining = bombs;
                    });
                    gui(|g| {
                        g.redraw_frames.set_life_icons(2);
                        g.redraw_frames.set_bomb_icons(2);
                    });
                    player.spawning_step(); // `goto spawning`
                }
            }
        }
    } else if player.player_state == PlayerState::PLAYER_STATE_SPAWNING as i8 {
        player.spawning_step();
    }

    if player.bullet_grace_period != 0 {
        player.bullet_grace_period -= 1;
        bullet_manager(|m| m.DespawnBullets(BULLET_CLEAR));
    }
    if player.player_state == PlayerState::PLAYER_STATE_INVULNERABLE as i8 {
        player.state_timer.decrement(1);
        if player.state_timer.current <= 0 {
            player.player_state = PlayerState::PLAYER_STATE_ALIVE as i8;
            player.state_timer.set_current(0);
            player.vm.flags.set_color_op_bit(false);
            player.vm.color = crate::core::COLOR_WHITE;
        } else if player.state_timer.current % 8 < 2 {
            player.vm.flags.set_color_op_bit(true);
            player.vm.color = 0xff40_4040;
        } else {
            player.vm.flags.set_color_op_bit(false);
            player.vm.color = crate::core::COLOR_WHITE;
        }
    } else {
        player.state_timer.tick();
    }

    if player.player_state != PlayerState::PLAYER_STATE_DEAD as i8
        && player.player_state != PlayerState::PLAYER_STATE_SPAWNING as i8
    {
        player.HandleInput();
    }
    anm_manager(|m| m.run_anm(&mut player.vm));
    UpdateBullets(player);
    if player.orb_state != OptionState::OPTION_HIDDEN as i8 {
        anm_manager(|m| {
            let _ = m.run_anm(&mut player.option_vms[0]);
            let _ = m.run_anm(&mut player.option_vms[1]);
        });
    }
    player.position_of_last_enemy_hit = D3DXVECTOR3::new(-999.0, -999.0, 0.0);
    UpdateFiring(player);
    ChainCallbackResult::Continue
}

/// `static ChainCallbackResult OnDraw(Player *player)`.
pub fn OnDraw(player: &mut Player) -> ChainCallbackResult {
    DrawBullets(player);
    if player.bomb.is_active != FALSE
        && let Some(draw) = player.bomb.draw {
            // The draw callback is one of `G_BOMB_DATA`.
            draw(player);
        }
    let region_pos = game_manager(|g| g.game_region_position);
    player.vm.pos.x = region_pos.x + player.position.x;
    player.vm.pos.y = region_pos.y + player.position.y;
    player.vm.pos.z = 0.49;
    if game_manager(|g| g.is_in_retry_menu) == 0 {
        anm_manager(|m| m.draw_2d(&player.vm));
        if player.orb_state != OptionState::OPTION_HIDDEN as i8
            && (player.player_state == PlayerState::PLAYER_STATE_ALIVE as i8
                || player.player_state == PlayerState::PLAYER_STATE_INVULNERABLE as i8)
        {
            player.option_vms[0].pos = player.option_position[0];
            player.option_vms[1].pos = player.option_position[1];
            player.option_vms[0].pos.x += region_pos.x;
            player.option_vms[0].pos.y += region_pos.y;
            player.option_vms[1].pos.x += region_pos.x;
            player.option_vms[1].pos.y += region_pos.y;
            player.option_vms[0].pos.z = 0.491;
            player.option_vms[1].pos.z = 0.491;
            anm_manager(|m| {
                m.draw_2d_rotated(&player.option_vms[0]);
                m.draw_2d_rotated(&player.option_vms[1]);
            });
        }
    }
    ChainCallbackResult::Continue
}

/// `static ChainCallbackResult OnDraw2(Player *player)`.
pub fn OnDraw2(player: &mut Player) -> ChainCallbackResult {
    DrawHitBullets(player);
    ChainCallbackResult::Continue
}

/// `static ZunResult AddedCallback(Player *player)`.
pub fn AddedCallback(player: &mut Player) -> ZunResult {
    match game_manager(|g| g.character) as i32 {
        x if x == Character::REIMU as i32 => {
            if supervisor(|s| s.is_not_loading_next_stage()) != FALSE
                && anm_manager(|m| {
                    m.load_anm(ANM_FILE_PLAYER, "data/player00.anm", ANM_OFFSET_PLAYER)
                })
                .is_error()
            {
                return ZunResult::ZunError;
            }
            anm_manager(|m| {
                m.set_script(&mut player.vm, AnmScriptPlayer::AnmScriptPlayerIdle as i32)
            });
        }
        x if x == Character::MARISA as i32 => {
            if supervisor(|s| s.is_not_loading_next_stage()) != FALSE
                && anm_manager(|m| {
                    m.load_anm(ANM_FILE_PLAYER, "data/player01.anm", ANM_OFFSET_PLAYER)
                })
                .is_error()
            {
                return ZunResult::ZunError;
            }
            anm_manager(|m| {
                m.set_script(&mut player.vm, AnmScriptPlayer::AnmScriptPlayerIdle as i32)
            });
        }
        _ => {}
    }

    let region_size = game_manager(|g| g.game_region_size);
    player.position.x = region_size.x / 2.0;
    player.position.y = region_size.y - 64.0;
    player.position.z = 0.49;
    player.option_position[0].z = 0.49;
    player.option_position[1].z = 0.49;
    for region in &mut player.damage_region_size {
        region.x = 0.0;
    }
    player.hitbox_size.x = 1.25;
    player.hitbox_size.y = 1.25;
    player.hitbox_size.z = 5.0;
    player.grab_item_size.x = 12.0;
    player.grab_item_size.y = 12.0;
    player.grab_item_size.z = 5.0;
    player.player_direction = PlayerDirection::MOVEMENT_NONE as i32;

    let shottype = game_manager(|g| g.current_shottype()) as usize;
    // TODO(port): `g_CharData` has five entries, but shottype_id only yields
    // 0..3; keep the bounds check so bad global state cannot cause UB.
    if shottype >= G_CHAR_DATA.len() {
        return ZunResult::ZunError;
    }
    player.character_data = G_CHAR_DATA[shottype];
    let sqrt_two = std::f32::consts::SQRT_2;
    player.character_data.diagonal_movement_speed =
        player.character_data.linear_movement_speed / sqrt_two;
    player.character_data.diagonal_movement_speed_focus =
        player.character_data.linear_movement_speed_focus / sqrt_two;
    player.fire_bullet_callback = player.character_data.fire_bullet_callback;
    player.fire_bullet_focus_callback = player.character_data.fire_bullet_focus_callback;
    player.player_state = PlayerState::PLAYER_STATE_SPAWNING as i8;
    player.state_timer.set_current(120);
    player.orb_state = OptionState::OPTION_HIDDEN as i8;
    anm_manager(|m| {
        m.set_script(
            &mut player.option_vms[0],
            AnmScriptPlayerOption::AnmScriptPlayerOptionLeft as i32,
        );
        m.set_script(
            &mut player.option_vms[1],
            AnmScriptPlayerOption::AnmScriptPlayerOptionRight as i32,
        );
    });
    for bullet in &mut player.bullets {
        bullet.bullet_state = PlayerBulletState::PLAYER_BULLET_STATE_INACTIVE as i16;
    }
    player.fire_bullet_timer.set_current(-1);
    player.bomb.calc = G_BOMB_DATA[shottype].calc;
    player.bomb.draw = G_BOMB_DATA[shottype].draw;
    player.bomb.is_active = FALSE;
    for timer in &mut player.shot_timer {
        timer.set_current(0);
    }
    player.speed_multiplier_during_bomb.x = 1.0;
    player.speed_multiplier_during_bomb.y = 1.0;
    player.respawn_timer = 8;
    ZunResult::ZunSuccess
}

/// `static ZunResult DeletedCallback(Player *player)`.
pub fn DeletedCallback(_player: &mut Player) -> ZunResult {
    if supervisor(|s| s.is_not_loading_next_stage()) != FALSE {
        anm_manager(|m| m.unload_anm(ANM_FILE_PLAYER));
    }
    ZunResult::ZunSuccess
}

thread_local! {
    static G_PLAYER: std::cell::RefCell<Player> =
        std::cell::RefCell::new(Player::new());
}

/// Applies `f` to the global `g_Player`.
pub fn with_player<R>(f: impl FnOnce(&mut Player) -> R) -> R {
    G_PLAYER.with(|cell| f(&mut cell.borrow_mut()))
}

extern "C" fn player_on_update(_arg: *mut c_void) -> ChainCallbackResult {
    with_player(OnUpdate)
}

extern "C" fn player_on_draw(_arg: *mut c_void) -> ChainCallbackResult {
    with_player(OnDraw)
}

extern "C" fn player_on_draw_effects(_arg: *mut c_void) -> ChainCallbackResult {
    with_player(OnDraw2)
}

extern "C" fn player_added_callback(_arg: *mut c_void) -> ZunResult {
    with_player(AddedCallback)
}

extern "C" fn player_deleted_callback(_arg: *mut c_void) -> ZunResult {
    with_player(DeletedCallback)
}

/// `ZunResult RegisterChain(u8 unk)`.
pub fn RegisterChain(unk: u8) -> ZunResult {
    let chain = crate::core::func_chain();
    let (calc_chain, draw_chain, draw_effects_chain) = with_player(|player| {
        *player = Player::new(); // ZERO_MEMORY(player)
        player.state_timer.set_current(0);
        player.unk_9e1 = unk;

        player.calc_chain = chain.create_elem_with(
            player_on_update as ChainCallback,
            std::ptr::null_mut(),
            Some(player_added_callback as ChainAddedCallback),
            Some(player_deleted_callback as ChainDeletedCallback),
        );
        player.draw_chain = chain.create_elem_with(
            player_on_draw as ChainCallback,
            std::ptr::null_mut(),
            None,
            None,
        );
        player.draw_effects_chain = chain.create_elem_with(
            player_on_draw_effects as ChainCallback,
            std::ptr::null_mut(),
            None,
            None,
        );
        (
            player.calc_chain,
            player.draw_chain,
            player.draw_effects_chain,
        )
    });
    if chain
        .add_to_calc_chain(calc_chain, TH_CHAIN_PRIO_CALC_PLAYER)
        .is_error()
    {
        return ZunResult::ZunError;
    }
    chain.add_to_draw_chain(draw_chain, TH_CHAIN_PRIO_DRAW_LOW_PRIO_PLAYER);
    chain.add_to_draw_chain(draw_effects_chain, TH_CHAIN_PRIO_DRAW_HIGH_PRIO_PLAYER);
    ZunResult::ZunSuccess
}

/// `void RemoveChain()`.
pub fn RemoveChain() {
    let chain = crate::core::func_chain();
    let (calc_chain, draw_chain, draw_effects_chain) = with_player(|player| {
        let handles = (
            player.calc_chain,
            player.draw_chain,
            player.draw_effects_chain,
        );
        player.calc_chain = std::ptr::null_mut();
        player.draw_chain = std::ptr::null_mut();
        player.draw_effects_chain = std::ptr::null_mut();
        handles
    });
    chain.cut(calc_chain);
    chain.cut(draw_chain);
    chain.cut(draw_effects_chain);
}

/// Gensokyo-era `Player` method aliases kept while call sites migrate.
impl Player {
    pub fn HandlePlayerInputs(&mut self) -> ZunResult {
        self.HandleInput()
    }
    #[must_use]
    pub fn AngleFromPlayer(&self, pos: &D3DXVECTOR3) -> f32 {
        self.AngleFrom(pos)
    }
    #[must_use]
    pub fn AngleToPlayer(&self, pos: &D3DXVECTOR3) -> f32 {
        self.AngleTo(pos)
    }
    pub fn CheckCollision(
        &mut self,
        position: &D3DXVECTOR3,
        size: &D3DXVECTOR3,
    ) -> CollisionResult {
        self.CheckHit(position, size)
    }
    pub fn CalcLaserHitbox(
        &mut self,
        laser_center: &D3DXVECTOR3,
        laser_size: &D3DXVECTOR3,
        laser_position: &D3DXVECTOR3,
        angle: f32,
        can_graze: BOOL,
    ) -> CollisionResult {
        self.CheckLaserHit(laser_center, laser_size, laser_position, angle, can_graze)
    }
    pub fn CalcDamageToEnemy(
        &mut self,
        enemy_position: &D3DXVECTOR3,
        enemy_size: &D3DXVECTOR3,
        hit_by_bomb: &mut BOOL,
    ) -> i32 {
        self.CalcDamage(enemy_position, enemy_size, hit_by_bomb)
    }
    pub fn ScoreGraze(&mut self, grazed_position: &D3DXVECTOR3) {
        self.Graze(grazed_position);
    }
}

pub fn Player_OnUpdate(player: &mut Player) -> ChainCallbackResult {
    OnUpdate(player)
}
pub fn Player_OnDraw(player: &mut Player) -> ChainCallbackResult {
    OnDraw(player)
}
pub fn Player_OnDrawEffects(player: &mut Player) -> ChainCallbackResult {
    OnDraw2(player)
}
pub fn Player_AddedCallback(player: &mut Player) -> ZunResult {
    AddedCallback(player)
}
pub fn Player_DeletedCallback(player: &mut Player) -> ZunResult {
    DeletedCallback(player)
}
pub fn Player_RegisterChain(unk: u8) -> ZunResult {
    RegisterChain(unk)
}
pub fn Player_CutChain() {
    RemoveChain();
}
pub fn UpdatePlayerBullets(player: &mut Player) {
    UpdateBullets(player);
}
pub fn UpdateFireBulletsTimer(player: &mut Player) -> ZunResult {
    UpdateFiring(player)
}
pub fn SpawnBullets(player: &mut Player, fire_timer: i32) {
    FireShots(player, fire_timer);
}
pub fn StartFireBulletTimer(player: &mut Player) {
    StartFiring(player);
}
pub fn DrawBulletExplosions(player: &mut Player) {
    DrawHitBullets(player);
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use std::mem::offset_of;

    use super::*;

    #[test]
    fn enum_discriminants() {
        assert_eq!(PlayerDirection::MOVEMENT_NONE as i32, 0);
        assert_eq!(PlayerDirection::MOVEMENT_DOWN_RIGHT as i32, 8);
        assert_eq!(Character::MARISA as i32, 1);
        assert_eq!(ShotType::SHOT_TYPE_B as i32, 1);
        assert_eq!(PlayerBulletType::PLAYER_LASER as i32, 3);
        assert_eq!(PlayerState::PLAYER_STATE_INVULNERABLE as i32, 3);
        assert_eq!(OptionState::OPTION_UNFOCUSING as i32, 4);
        assert_eq!(PlayerBulletState::PLAYER_BULLET_STATE_COLLIDED as i32, 2);
        assert_eq!(CollisionResult::COLLISION_GRAZE as i32, 2);
        assert_eq!(GrazeResult::CANCELED_BY_BOMB as i32, 2);
        assert_eq!(PlayerBulletSpawnIndex::BULLET_SPAWN_OPTIONS as i32, 1);
    }

    #[test]
    fn constants_and_helpers() {
        assert_eq!(MAX_PLAYER_BULLETS, 80);
        assert_eq!(MAX_DAMAGE_REGION_COUNT, 32);
        assert_eq!(MAX_CANCEL_REGION_COUNT, 16);
        assert_eq!(PLAYER_SHOT_TIMER_COUNT, 2);
        assert_eq!(SHOT_TIMER_MAX, 30);
        assert_eq!(FBR_STOP_SPAWNING, -2);
        assert_eq!(FBR_SPAWN_MORE, -1);
        assert_eq!(spawn_from_option(0), 1);
        assert_eq!(option_spawn_index(2), 1);
        assert_eq!(G_CHAR_DATA.len(), 5);
        assert_eq!(G_BOMB_DATA.len(), 4);
    }

    #[test]
    fn movement_speeds_match_switch() {
        let data = G_CHAR_DATA[0];
        assert_eq!(
            movement_speeds(PlayerDirection::MOVEMENT_NONE as i32, false, &data),
            (0.0, 0.0)
        );
        assert_eq!(
            movement_speeds(PlayerDirection::MOVEMENT_RIGHT as i32, false, &data),
            (4.0, 0.0)
        );
        assert_eq!(
            movement_speeds(PlayerDirection::MOVEMENT_RIGHT as i32, true, &data),
            (2.0, 0.0)
        );
        assert_eq!(
            movement_speeds(PlayerDirection::MOVEMENT_LEFT as i32, false, &data),
            (-4.0, 0.0)
        );
        assert_eq!(
            movement_speeds(PlayerDirection::MOVEMENT_UP as i32, true, &data),
            (0.0, -2.0)
        );
        assert_eq!(
            movement_speeds(PlayerDirection::MOVEMENT_DOWN as i32, false, &data),
            (0.0, 4.0)
        );
        // `g_CharData` stores diagonal speeds directly; the
        // `AddedCallback` divides them by sqrt(2) when installing them.
        assert_eq!(
            movement_speeds(PlayerDirection::MOVEMENT_UP_LEFT as i32, false, &data),
            (-4.0, -4.0)
        );
        assert_eq!(
            movement_speeds(PlayerDirection::MOVEMENT_UP_LEFT as i32, true, &data),
            (-2.0, -2.0)
        );
        assert_eq!(
            movement_speeds(PlayerDirection::MOVEMENT_DOWN_RIGHT as i32, true, &data),
            (2.0, 2.0)
        );
    }

    #[test]
    fn angle_helpers() {
        let mut player = Player::new();
        player.position = D3DXVECTOR3::new(10.0, 20.0, 0.0);
        let pos = D3DXVECTOR3::new(10.0, 20.0, 0.0);
        assert!((player.AngleFrom(&pos) - radians(90.0)).abs() < 1e-6);
        assert!((player.AngleTo(&pos) - radians(90.0)).abs() < 1e-6);
        assert!(
            (player.AngleTo(&D3DXVECTOR3::new(20.0, 20.0, 0.0)) - radians(180.0)).abs()
                < 1e-6
        );
    }

    #[test]
    fn collisions_and_item_box() {
        let mut player = Player::new();
        assert_eq!(player.shot_timer[0].previous, 0);
        assert_eq!(player.bomb.timer.previous, 0);
        assert_eq!(player.vm.sprite_id, 0);
        player.player_state = PlayerState::PLAYER_STATE_ALIVE as i8;
        player.position = D3DXVECTOR3::new(100.0, 100.0, 0.0);
        player.hitbox_size = D3DXVECTOR3::new(2.0, 2.0, 1.0);
        player.hitbox_top_left = player.position - player.hitbox_size;
        player.hitbox_bottom_right = player.position + player.hitbox_size;
        player.grab_item_size = D3DXVECTOR3::new(10.0, 10.0, 1.0);
        player.grab_item_top_left = player.position - player.grab_item_size;
        player.grab_item_bottom_right = player.position + player.grab_item_size;

        let far = D3DXVECTOR3::new(500.0, 500.0, 0.0);
        let size = D3DXVECTOR3::new(4.0, 4.0, 1.0);
        assert_eq!(
            player.CheckHit(&far, &size),
            CollisionResult::COLLISION_NONE
        );
        assert_eq!(player.CheckGraze(&far, &size), GrazeResult::GRAZE_FALSE);
        assert_eq!(player.CalcItemBoxCollision(&far, &size), FALSE);
        assert_eq!(player.CalcItemBoxCollision(&player.position, &size), TRUE);

        // A cancel region returns GRAZE/COLLISION_GRAZE before the hitbox test.
        player.cancel_regions[0].pos = Float2 { x: 500.0, y: 500.0 };
        player.cancel_regions[0].size = Float2 { x: 20.0, y: 20.0 };
        assert_eq!(
            player.CheckHit(&far, &size),
            CollisionResult::COLLISION_GRAZE
        );
        assert_eq!(
            player.CheckGraze(&far, &size),
            GrazeResult::CANCELED_BY_BOMB
        );
    }

    #[test]
    fn added_callback_initializes_player() {
        let prev_state = supervisor(|s| {
            let prev = s.cur_state;
            // Skip loading `data/player00.anm` when unit tests run without assets.
            s.cur_state = crate::system::supervisor::SupervisorState::NextStage as i32;
            prev
        });
        let res = with_player(AddedCallback);
        supervisor(|s| s.cur_state = prev_state);
        assert_eq!(res, ZunResult::ZunSuccess);
        with_player(|player| {
            assert_eq!(
                player.player_state,
                PlayerState::PLAYER_STATE_SPAWNING as i8
            );
            assert_eq!(player.orb_state, OptionState::OPTION_HIDDEN as i8);
            assert_eq!(player.hitbox_size.x, 1.25);
            assert_eq!(player.grab_item_size.y, 12.0);
            assert_eq!(player.fire_bullet_timer.current, -1);
            assert_eq!(player.respawn_timer, 8);
            assert_eq!(player.state_timer.current, 120);
            assert!(player.bomb.calc.is_some());
            assert!(player.bomb.draw.is_some());
            assert!((player.character_data.linear_movement_speed - 4.0).abs() < 1e-6);
        });
    }

    #[test]
    fn fire_single_bullet_spawns_one_stub_bullet() {
        let mut bullet = PlayerBullet::default();
        let result = with_player(|player| {
            let _ = AddedCallback(player);
            FireSingleBullet(player, &mut bullet, 0, 0, &G_POWER_DATA_REIMU_A)
        });
        assert_eq!(result, 1);
        assert_eq!(
            bullet.bullet_type,
            PlayerBulletType::PLAYER_BULLET_DEFAULT as i16
        );
        assert_eq!(bullet.position.z, 0.495);
        assert_eq!(bullet.size.z, 1.0);
    }

    #[test]
    fn field_order() {
        assert_eq!(offset_of!(PlayerRect, pos), 0);
        assert!(offset_of!(PlayerRect, size) == 8);
        assert_eq!(offset_of!(PlayerBullet, vm), 0);
        assert!(offset_of!(PlayerBullet, position) < offset_of!(PlayerBullet, size));
        assert!(offset_of!(PlayerBullet, velocity) < offset_of!(PlayerBullet, lifetime));
        assert!(offset_of!(PlayerBullet, lifetime) < offset_of!(PlayerBullet, damage));
        assert_eq!(offset_of!(BombInfo, is_active), 0);
        assert!(offset_of!(BombInfo, timer) < offset_of!(BombInfo, calc));
        assert!(offset_of!(BombInfo, projectile_position) < offset_of!(BombInfo, vms));
        assert!(
            offset_of!(CharacterData, linear_movement_speed)
                < offset_of!(CharacterData, fire_bullet_callback)
        );
        assert!(offset_of!(ShtEntry, fire_rate) < offset_of!(ShtEntry, offset));
        assert!(offset_of!(ShtEntry, damage) < offset_of!(ShtEntry, anm_script));
        assert!(offset_of!(PowerData, entries) == 8);
        assert_eq!(offset_of!(Player, vm), 0);
        assert!(offset_of!(Player, option_vms) < offset_of!(Player, position));
        assert!(offset_of!(Player, hitbox_size) < offset_of!(Player, option_position));
        assert!(offset_of!(Player, cancel_regions) < offset_of!(Player, shot_timer));
        assert!(
            offset_of!(Player, damage_region_damage)
                < offset_of!(Player, damage_region_damage_dealt)
        );
        assert!(offset_of!(Player, bullets) < offset_of!(Player, fire_bullet_timer));
        assert!(offset_of!(Player, bomb) < offset_of!(Player, calc_chain));
        assert!(offset_of!(Player, calc_chain) < offset_of!(Player, draw_chain));
        assert!(offset_of!(Player, draw_chain) < offset_of!(Player, draw_effects_chain));
    }

    #[cfg(target_pointer_width = "32")]
    #[test]
    fn original_sizes() {
        assert_eq!(std::mem::size_of::<PlayerRect>(), 0x10);
        assert_eq!(std::mem::size_of::<PlayerBullet>(), 0x158);
        assert_eq!(std::mem::size_of::<BombInfo>(), 0x231c);
        assert_eq!(std::mem::size_of::<CharacterData>(), 0x18);
        assert_eq!(std::mem::size_of::<ShtEntry>(), 0x24);
        assert_eq!(std::mem::size_of::<PowerData>(), 0xc);
        assert_eq!(std::mem::size_of::<Player>(), 0x98f0);
    }
}
