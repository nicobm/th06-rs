//! `Effect.hpp` — generic effect slots and their update callbacks.

use crate::compat::{D3DXQUATERNION, D3DXVECTOR3};
use crate::core::ZunTimer;

use crate::spriteengine::anm_vm::AnmVm;

/// `enum EffectCallbackResult`
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectCallbackResult {
    EffectCallbackResultStop = 0,
    EffectCallbackResultDone = 1,
}

/// `typedef EffectCallbackResult (*EffectUpdateCallback)(Effect *)`
///
/// `Option<extern "C" fn ...>` preserves the nullable function pointer:
/// `None` is the null representation (niche optimization), so it has the same
/// size as a raw function pointer on both 32- and 64-bit targets.
pub type EffectUpdateCallback = Option<fn(&mut Effect) -> EffectCallbackResult>;

/// `struct Effect` (0x17c bytes on the original 32-bit build).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Effect {
    pub vm: AnmVm,
    pub position: D3DXVECTOR3,
    pub velocity: D3DXVECTOR3,
    pub acceleration: D3DXVECTOR3,
    pub offset: D3DXVECTOR3,
    pub direction: D3DXVECTOR3,
    pub quaternion: D3DXQUATERNION,
    pub radius: f32,
    pub angle: f32,
    pub timer: ZunTimer,
    /// `unreferenced_fields(0x4)` in the C++ struct.
    pub unreferenced: [u8; 4],
    pub update_callback: EffectUpdateCallback,
    pub in_use_flag: i8,
    pub effect_id: i8,
    pub is_fading_out: i8,
    pub fade_out_timer: i8,
}

impl Default for Effect {
    fn default() -> Self {
        Self {
            vm: AnmVm::ZERO,
            position: D3DXVECTOR3::default(),
            velocity: D3DXVECTOR3::default(),
            acceleration: D3DXVECTOR3::default(),
            offset: D3DXVECTOR3::default(),
            direction: D3DXVECTOR3::default(),
            quaternion: D3DXQUATERNION::default(),
            radius: 0.0,
            angle: 0.0,
            timer: ZunTimer::ZERO,
            unreferenced: [0; 4],
            update_callback: None,
            in_use_flag: 0,
            effect_id: 0,
            is_fading_out: 0,
            fade_out_timer: 0,
        }
    }
}

/// `struct EffectInfo` (0x8 bytes on the original 32-bit build).
#[repr(C)]
// No `PartialEq`: comparing function pointers is unreliable and `ZunTimer`
// in `Effect` deliberately implements only `PartialEq<i32>`.
#[derive(Clone, Copy, Debug, Default)]
pub struct EffectInfo {
    pub anm_script: i32,
    pub update_callback: EffectUpdateCallback,
}

#[cfg(test)]
mod tests {
    use std::mem::offset_of;
    #[cfg(target_pointer_width = "32")]
    use std::mem::size_of;

    use super::*;

    #[test]
    fn callback_results() {
        assert_eq!(EffectCallbackResult::EffectCallbackResultStop as i32, 0);
        assert_eq!(EffectCallbackResult::EffectCallbackResultDone as i32, 1);
    }

    #[test]
    fn field_order() {
        assert_eq!(offset_of!(Effect, vm), 0);
        assert!(offset_of!(Effect, position) < offset_of!(Effect, velocity));
        assert!(offset_of!(Effect, velocity) < offset_of!(Effect, acceleration));
        assert!(offset_of!(Effect, acceleration) < offset_of!(Effect, offset));
        assert!(offset_of!(Effect, offset) < offset_of!(Effect, direction));
        assert!(offset_of!(Effect, direction) < offset_of!(Effect, quaternion));
        assert!(offset_of!(Effect, quaternion) < offset_of!(Effect, radius));
        assert!(offset_of!(Effect, radius) < offset_of!(Effect, angle));
        assert!(offset_of!(Effect, angle) < offset_of!(Effect, timer));
        assert!(offset_of!(Effect, timer) < offset_of!(Effect, unreferenced));
        assert!(offset_of!(Effect, unreferenced) < offset_of!(Effect, update_callback));
        assert!(offset_of!(Effect, update_callback) < offset_of!(Effect, in_use_flag));
        assert!(offset_of!(Effect, in_use_flag) < offset_of!(Effect, effect_id));
        assert!(offset_of!(Effect, effect_id) < offset_of!(Effect, is_fading_out));
        assert!(offset_of!(Effect, is_fading_out) < offset_of!(Effect, fade_out_timer));

        assert_eq!(offset_of!(EffectInfo, anm_script), 0);
        assert!(offset_of!(EffectInfo, anm_script) < offset_of!(EffectInfo, update_callback));
    }

    #[test]
    fn default_callback_is_none() {
        let effect = Effect::default();
        assert!(effect.update_callback.is_none());
        assert_eq!(effect.vm.sprite_id, 0);
        assert_eq!(effect.timer.previous, 0);
    }

    #[cfg(target_pointer_width = "32")]
    #[test]
    fn original_sizes() {
        assert_eq!(size_of::<Effect>(), 0x17c);
        assert_eq!(size_of::<EffectInfo>(), 0x8);
    }
}
