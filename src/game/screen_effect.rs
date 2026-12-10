//! `ScreenEffect.hpp` / `ScreenEffect.cpp` — fade and screen-shake jobs.
//!
//! The C++ code uses a global `g_FuncChain` and a DirectX 8 device. Both are
//! reached through the core chain and the inert shims in [`super::shims`];
//! all fade/shake arithmetic and callback control flow are translated as-is.

use std::cell::RefCell;
use std::ptr;

use crate::compat::{c_void, failed, D3DCOLOR, D3DXVECTOR3, FALSE};
use crate::core::{
    color_rgb, color_set_unmasked, func_chain, ramp_down, ramp_up, ChainCallbackResult, ChainElem,
    FloatRect, ZunResult, ZunTimer, TH_CHAIN_PRIO_CALC_SCREENEFFECT,
    TH_CHAIN_PRIO_DRAW_SCREENEFFECT,
};

use super::shims::{
    anm_manager, game_manager, supervisor, GAME_REGION_HEIGHT, GAME_REGION_POS_BOTTOM,
    GAME_REGION_POS_RIGHT, GAME_REGION_POS_X, GAME_REGION_POS_Y, GAME_REGION_WIDTH,
    GAME_WINDOW_HEIGHT, GAME_WINDOW_WIDTH,
};

/// `enum ScreenEffectType`
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenEffectType {
    FadeIn = 0,
    Shake = 1,
    FadeOut = 2,
}

/// `struct ScreenEffect` (0x30 bytes on the original 32-bit build).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct ScreenEffect {
    /// C++ field `type` (a Rust keyword).
    pub type_: i32,
    pub calc_chain: *mut ChainElem,
    pub draw_chain: *mut ChainElem,
    /// `unreferenced_fields(0x4)` in the C++ struct.
    pub unreferenced: [u8; 4],
    pub fade_alpha: i32,
    pub duration: i32,
    /// `effectParam1`: an RGB fade colour, or the base view offset for shakes.
    pub generic_param: i32,
    /// `effectParam2`: the shakiness multiplier over time.
    pub shakiness_param: i32,
    pub unused_param: i32,
    pub timer: ZunTimer,
}

impl Default for ScreenEffect {
    fn default() -> Self {
        Self {
            type_: 0,
            calc_chain: ptr::null_mut(),
            draw_chain: ptr::null_mut(),
            unreferenced: [0; 4],
            fade_alpha: 0,
            duration: 0,
            generic_param: 0,
            shakiness_param: 0,
            unused_param: 0,
            timer: ZunTimer::default(),
        }
    }
}

// `ScreenEffect g_ScreenEffect; // UNUSED FOREVER`
thread_local! {
    pub static G_SCREEN_EFFECT: RefCell<ScreenEffect> = RefCell::new(ScreenEffect::default());
}

// TODO(port): these D3D8 constants belong in `crate::compat` once the
// DirectX 8 enums are ported. Values are the ones from d3d8types.h.
const D3DCLEAR_TARGET: u32 = 0x0000_0001;
const D3DCLEAR_ZBUFFER: u32 = 0x0000_0004;
const D3DTSS_COLOROP: u32 = 1;
const D3DTSS_COLORARG1: u32 = 2;
const D3DTSS_ALPHAOP: u32 = 4;
const D3DTSS_ALPHAARG1: u32 = 5;
const D3DTOP_SELECTARG1: u32 = 2;
const D3DTOP_MODULATE: u32 = 4;
const D3DTA_TEXTURE: u32 = 0x0000_0002;
const D3DTA_DIFFUSE: u32 = 0x0000_0010;
const D3DRS_ZWRITEENABLE: u32 = 14;
const D3DRS_DESTBLEND: u32 = 19;
const D3DRS_ZFUNC: u32 = 199;
const D3DCMP_LESSEQUAL: u32 = 3;
const D3DCMP_ALWAYS: u32 = 8;
const D3DBLEND_INVSRCALPHA: u32 = 6;
const D3DFVF_XYZRHW: u32 = 0x0000_0004;
const D3DFVF_DIFFUSE: u32 = 0x0000_0040;
const D3DPT_TRIANGLESTRIP: u32 = 3;

/// `struct VertexDiffuseXyzrwh` from `AnmManager.hpp` (0x14 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VertexDiffuseXyzrwh {
    pub position: D3DXVECTOR3,
    pub position_w: f32,
    pub diffuse: D3DCOLOR,
}

/// `void ScreenEffect_Clear(D3DCOLOR color)`
pub fn screen_effect_clear(color: D3DCOLOR) {
    supervisor(|sup| {
        for _ in 0..2 {
            sup.d3d_device.clear(
                0,
                ptr::null(),
                D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER,
                color,
                1.0,
                0,
            );
            if failed(sup.d3d_device.present()) {
                let params = sup.present_parameters;
                sup.d3d_device.reset(&params);
            }
        }
    });
}

/// `void ScreenEffect_SetViewport(D3DCOLOR color)`
pub fn screen_effect_set_viewport(color: D3DCOLOR) {
    supervisor(|sup| {
        sup.viewport.x = 0;
        sup.viewport.y = 0;
        sup.viewport.width = GAME_WINDOW_WIDTH as u32;
        sup.viewport.height = GAME_WINDOW_HEIGHT as u32;
        sup.viewport.minZ = 0.0;
        sup.viewport.maxZ = 1.0;
        let viewport = sup.viewport;
        sup.d3d_device.set_viewport(&viewport);
    });
    screen_effect_clear(color);
}

/// `ChainCallbackResult ScreenEffect_CalcFadeIn(ScreenEffect *effect)`
#[must_use]
pub fn screen_effect_calc_fade_in(effect: &mut ScreenEffect) -> ChainCallbackResult {
    if effect.duration != 0 {
        effect.fade_alpha =
            ramp_down(255.0, effect.timer.value_f32(), effect.duration as f32) as i32;
        if effect.fade_alpha < 0 {
            effect.fade_alpha = 0;
        }
    }

    if effect.timer >= effect.duration {
        return ChainCallbackResult::ContinueAndRemoveJob;
    }

    effect.timer += 1;
    ChainCallbackResult::Continue
}

extern "C" fn screen_effect_calc_fade_in_chain(arg: *mut c_void) -> ChainCallbackResult {
    // SAFETY: `arg` is the `ScreenEffect` allocated by `register_chain` and
    // installed as this chain element's argument.
    screen_effect_calc_fade_in(unsafe { &mut *(arg as *mut ScreenEffect) })
}

/// `void ScreenEffect_DrawRect(FloatRect *rect, D3DCOLOR rectColor)`
pub fn screen_effect_draw_rect(rect: &FloatRect, rect_color: D3DCOLOR) {
    let mut vertices = [VertexDiffuseXyzrwh::default(); 4];
    vertices[0].position = D3DXVECTOR3::new(rect.left, rect.top, 0.0);
    vertices[1].position = D3DXVECTOR3::new(rect.right, rect.top, 0.0);
    vertices[2].position = D3DXVECTOR3::new(rect.left, rect.bottom, 0.0);
    vertices[3].position = D3DXVECTOR3::new(rect.right, rect.bottom, 0.0);
    for vertex in &mut vertices {
        vertex.position_w = 1.0;
        vertex.diffuse = rect_color;
    }

    supervisor(|sup| {
        if sup.is_color_compositing_disabled() == FALSE {
            sup.d3d_device
                .set_texture_stage_state(0, D3DTSS_ALPHAOP, D3DTOP_SELECTARG1);
            sup.d3d_device
                .set_texture_stage_state(0, D3DTSS_COLOROP, D3DTOP_SELECTARG1);
        }
        sup.d3d_device
            .set_texture_stage_state(0, D3DTSS_ALPHAARG1, D3DTA_DIFFUSE);
        sup.d3d_device
            .set_texture_stage_state(0, D3DTSS_COLORARG1, D3DTA_DIFFUSE);
        if sup.is_depth_test_disabled() == FALSE {
            sup.d3d_device.set_render_state(D3DRS_ZFUNC, D3DCMP_ALWAYS);
            sup.d3d_device
                .set_render_state(D3DRS_ZWRITEENABLE, FALSE as u32);
        }

        sup.d3d_device
            .set_render_state(D3DRS_DESTBLEND, D3DBLEND_INVSRCALPHA);
        sup.d3d_device
            .set_vertex_shader(D3DFVF_DIFFUSE | D3DFVF_XYZRHW);
        // `vertices` is alive for the whole call; the shim does not retain
        // the pointer (a real D3D8 device copies the vertices immediately).
        sup.d3d_device.draw_primitive_up(
            D3DPT_TRIANGLESTRIP,
            2,
            vertices.as_ptr() as *const c_void,
            std::mem::size_of::<VertexDiffuseXyzrwh>() as u32,
        );
    });

    anm_manager(|anm| {
        anm.clear_vertex_shader();
        anm.clear_sprite();
        anm.clear_texture();
        anm.clear_color_op();
        anm.clear_blend_mode();
        anm.clear_z_write();
    });

    supervisor(|sup| {
        if sup.is_color_compositing_disabled() == FALSE {
            sup.d3d_device
                .set_texture_stage_state(0, D3DTSS_ALPHAOP, D3DTOP_MODULATE);
            sup.d3d_device
                .set_texture_stage_state(0, D3DTSS_COLOROP, D3DTOP_MODULATE);
        }
        sup.d3d_device
            .set_texture_stage_state(0, D3DTSS_ALPHAARG1, D3DTA_TEXTURE);
        sup.d3d_device
            .set_texture_stage_state(0, D3DTSS_COLORARG1, D3DTA_TEXTURE);
        sup.d3d_device
            .set_render_state(D3DRS_ZFUNC, D3DCMP_LESSEQUAL);
    });
}

/// `ChainCallbackResult ScreenEffect_CalcFadeOut(ScreenEffect *effect)`
#[must_use]
pub fn screen_effect_calc_fade_out(effect: &mut ScreenEffect) -> ChainCallbackResult {
    if effect.duration != 0 {
        effect.fade_alpha = ramp_up(255.0, effect.timer.value_f32(), effect.duration as f32) as i32;
        if effect.fade_alpha < 0 {
            effect.fade_alpha = 0;
        }
    }

    if effect.timer >= effect.duration {
        return ChainCallbackResult::ContinueAndRemoveJob;
    }

    effect.timer += 1;
    ChainCallbackResult::Continue
}

extern "C" fn screen_effect_calc_fade_out_chain(arg: *mut c_void) -> ChainCallbackResult {
    // SAFETY: see `screen_effect_calc_fade_in_chain`.
    screen_effect_calc_fade_out(unsafe { &mut *(arg as *mut ScreenEffect) })
}

/// The fade rectangle used by `ScreenEffect_DrawFadeIn`.
#[must_use]
pub fn fade_in_rect() -> FloatRect {
    FloatRect {
        left: 0.0,
        top: 0.0,
        right: GAME_WINDOW_WIDTH as f32,
        bottom: GAME_WINDOW_HEIGHT as f32,
    }
}

/// `static ChainCallbackResult ScreenEffect_DrawFadeIn(ScreenEffect *effect)`
#[must_use]
pub fn screen_effect_draw_fade_in(effect: &mut ScreenEffect) -> ChainCallbackResult {
    let fade_rect = fade_in_rect();
    supervisor(|sup| {
        sup.viewport.x = 0;
        sup.viewport.y = 0;
        sup.viewport.width = GAME_WINDOW_WIDTH as u32;
        sup.viewport.height = GAME_WINDOW_HEIGHT as u32;
        let viewport = sup.viewport;
        sup.d3d_device.set_viewport(&viewport);
    });
    screen_effect_draw_rect(
        &fade_rect,
        color_set_unmasked(effect.generic_param as u32, effect.fade_alpha as u32),
    );
    ChainCallbackResult::Continue
}

extern "C" fn screen_effect_draw_fade_in_chain(arg: *mut c_void) -> ChainCallbackResult {
    // SAFETY: `arg` is the `ScreenEffect` owned by this chain element.
    screen_effect_draw_fade_in(unsafe { &mut *(arg as *mut ScreenEffect) })
}

/// The fade rectangle used by `ScreenEffect_DrawFadeOut`.
#[must_use]
pub fn fade_out_rect() -> FloatRect {
    FloatRect {
        left: GAME_REGION_POS_X,
        top: GAME_REGION_POS_Y,
        right: GAME_REGION_POS_RIGHT,
        bottom: GAME_REGION_POS_BOTTOM,
    }
}

/// `static ChainCallbackResult ScreenEffect_DrawFadeOut(ScreenEffect *effect)`
#[must_use]
pub fn screen_effect_draw_fade_out(effect: &mut ScreenEffect) -> ChainCallbackResult {
    let fade_rect = fade_out_rect();
    screen_effect_draw_rect(
        &fade_rect,
        color_set_unmasked(effect.generic_param as u32, effect.fade_alpha as u32),
    );
    ChainCallbackResult::Continue
}

extern "C" fn screen_effect_draw_fade_out_chain(arg: *mut c_void) -> ChainCallbackResult {
    // SAFETY: `arg` is the `ScreenEffect` owned by this chain element.
    screen_effect_draw_fade_out(unsafe { &mut *(arg as *mut ScreenEffect) })
}

/// The interpolated shake magnitude, lifted out of the original inline
/// expression so it can be tested without global state.
#[must_use]
pub fn shake_screen_offset(timer: i32, duration: i32, base: i32, shakiness: i32) -> f32 {
    ((timer as f32 * (shakiness - base) as f32) / duration as f32) + base as f32
}

/// `static ChainCallbackResult ScreenEffect_ShakeScreen(ScreenEffect *effect)`
#[must_use]
pub fn screen_effect_shake_screen(effect: &mut ScreenEffect) -> ChainCallbackResult {
    if game_manager(|m| m.is_time_stopped) != 0 {
        game_manager(|mgr| {
            mgr.game_region_position.x = GAME_REGION_POS_X;
            mgr.game_region_position.y = GAME_REGION_POS_Y;
            mgr.game_region_size.x = GAME_REGION_WIDTH;
            mgr.game_region_size.y = GAME_REGION_HEIGHT;
        });
        return ChainCallbackResult::Continue;
    }

    effect.timer += 1;
    if effect.timer >= effect.duration {
        game_manager(|mgr| {
            mgr.game_region_position.x = GAME_REGION_POS_X;
            mgr.game_region_position.y = GAME_REGION_POS_Y;
            mgr.game_region_size.x = GAME_REGION_WIDTH;
            mgr.game_region_size.y = GAME_REGION_HEIGHT;
        });
        return ChainCallbackResult::ContinueAndRemoveJob;
    }

    let screen_offset = shake_screen_offset(
        effect.timer.current,
        effect.duration,
        effect.generic_param,
        effect.shakiness_param,
    );

    // The two calls to `GetRandomU32InRange(3)` happen before the switches.
    let x_choice = crate::core::RNG.with(|r| r.borrow_mut().get_random_u32_in_range(3));
    let y_choice = crate::core::RNG.with(|r| r.borrow_mut().get_random_u32_in_range(3));

    game_manager(|mgr| {
        match x_choice {
            0 => {
                mgr.game_region_position.x = GAME_REGION_POS_X;
                mgr.game_region_size.x = GAME_REGION_WIDTH;
            }
            1 => {
                mgr.game_region_position.x = GAME_REGION_POS_X + screen_offset;
                mgr.game_region_size.x = GAME_REGION_WIDTH - screen_offset;
            }
            2 => {
                mgr.game_region_position.x = GAME_REGION_POS_X;
                mgr.game_region_size.x = GAME_REGION_WIDTH - screen_offset;
            }
            _ => {}
        }

        match y_choice {
            0 => {
                mgr.game_region_position.y = GAME_REGION_POS_Y;
                mgr.game_region_size.y = GAME_REGION_HEIGHT;
            }
            1 => {
                mgr.game_region_position.y = GAME_REGION_POS_Y + screen_offset;
                mgr.game_region_size.y = GAME_REGION_HEIGHT - screen_offset;
            }
            2 => {
                mgr.game_region_position.y = GAME_REGION_POS_Y;
                mgr.game_region_size.y = GAME_REGION_HEIGHT - screen_offset;
            }
            _ => {}
        }
    });

    ChainCallbackResult::Continue
}

extern "C" fn screen_effect_shake_screen_chain(arg: *mut c_void) -> ChainCallbackResult {
    // SAFETY: `arg` is the `ScreenEffect` owned by this chain element.
    screen_effect_shake_screen(unsafe { &mut *(arg as *mut ScreenEffect) })
}

/// `static ZunResult ScreenEffect_AddedCallback(ScreenEffect *effect)`
#[must_use]
pub fn screen_effect_added_callback(effect: &mut ScreenEffect) -> ZunResult {
    effect.timer.current = 0;
    ZunResult::ZunSuccess
}

extern "C" fn screen_effect_added_callback_chain(arg: *mut c_void) -> ZunResult {
    // SAFETY: `arg` is the `ScreenEffect` owned by this chain element.
    screen_effect_added_callback(unsafe { &mut *(arg as *mut ScreenEffect) })
}

/// `static ZunResult ScreenEffect_DeletedCallback(ScreenEffect *effect)`
#[must_use]
pub fn screen_effect_deleted_callback(effect: *mut ScreenEffect) -> ZunResult {
    if effect.is_null() {
        return ZunResult::ZunSuccess;
    }
    // SAFETY: `effect` is the heap-allocated object from `register_chain`
    // whose chain element is being destroyed.
    unsafe {
        if !(*effect).calc_chain.is_null() {
            (*(*effect).calc_chain).deleted_callback = None;
        }
        if !(*effect).draw_chain.is_null() {
            func_chain().cut((*effect).draw_chain);
            (*effect).draw_chain = ptr::null_mut();
        }
        drop(Box::from_raw(effect));
    }
    ZunResult::ZunSuccess
}

extern "C" fn screen_effect_deleted_callback_chain(arg: *mut c_void) -> ZunResult {
    screen_effect_deleted_callback(arg as *mut ScreenEffect)
}

/// `ScreenEffect *ScreenEffect_RegisterChain(i32 type, u32 duration, ...)`.
///
/// The four arguments after `type_` are `effectParam1`, `effectParam2` and
/// the unused parameter, matching the C++ signature. On allocation/chain
/// failure the C++ function returns `NULL`.
#[must_use]
pub fn screen_effect_register_chain(
    type_: i32,
    duration: u32,
    effect_param1: u32,
    effect_param2: u32,
    unused_effect_param: u32,
) -> *mut ScreenEffect {
    let calc_chain: *mut ChainElem;
    let mut draw_chain: *mut ChainElem = ptr::null_mut();

    // `#pragma var_order(calcChain, drawChain, effect)`
    match type_ {
        t if t == ScreenEffectType::FadeIn as i32 => {
            calc_chain = func_chain().create_elem(screen_effect_calc_fade_in_chain);
            draw_chain = func_chain().create_elem(screen_effect_draw_fade_in_chain);
        }
        t if t == ScreenEffectType::Shake as i32 => {
            calc_chain = func_chain().create_elem(screen_effect_shake_screen_chain);
        }
        t if t == ScreenEffectType::FadeOut as i32 => {
            calc_chain = func_chain().create_elem(screen_effect_calc_fade_out_chain);
            draw_chain = func_chain().create_elem(screen_effect_draw_fade_out_chain);
        }
        // The C++ switch has no `default`, so an unknown type dereferences a
        // null chain. Returning null is the safe equivalent of that failure.
        _ => return ptr::null_mut(),
    }

    let effect = Box::into_raw(Box::new(ScreenEffect::default()));
    if effect.is_null() {
        return ptr::null_mut();
    }

    // SAFETY: both elements were just allocated by `Chain::create_elem` and
    // are uniquely owned here.
    unsafe {
        (*calc_chain).added_callback = Some(screen_effect_added_callback_chain);
        (*calc_chain).deleted_callback = Some(screen_effect_deleted_callback_chain);
        (*calc_chain).arg = effect as *mut c_void;

        (*effect).type_ = type_;
        (*effect).duration = duration as i32;
        (*effect).generic_param = effect_param1 as i32;
        (*effect).shakiness_param = effect_param2 as i32;
        (*effect).unused_param = unused_effect_param as i32;
    }

    if func_chain().add_to_calc_chain(calc_chain, TH_CHAIN_PRIO_CALC_SCREENEFFECT)
        != ZunResult::ZunSuccess
    {
        return ptr::null_mut();
    }

    if !draw_chain.is_null() {
        // SAFETY: `draw_chain` was allocated above and has not been linked
        // into a chain yet.
        unsafe {
            (*draw_chain).arg = effect as *mut c_void;
        }
        func_chain().add_to_draw_chain(draw_chain, TH_CHAIN_PRIO_DRAW_SCREENEFFECT);
    }

    // SAFETY: `effect` is still the live allocation from this function.
    unsafe {
        (*effect).calc_chain = calc_chain;
        (*effect).draw_chain = draw_chain;
    }
    effect
}

/// `SCREEN_EFFECT_FADE_OUT(duration, color)`
#[must_use]
pub fn screen_effect_fade_out(duration: u32, color: D3DCOLOR) -> *mut ScreenEffect {
    screen_effect_register_chain(
        ScreenEffectType::FadeOut as i32,
        duration,
        color_rgb(color),
        0,
        0,
    )
}

/// `SCREEN_EFFECT_FADE_IN(duration, color)`
#[must_use]
pub fn screen_effect_fade_in(duration: u32, color: D3DCOLOR) -> *mut ScreenEffect {
    screen_effect_register_chain(
        ScreenEffectType::FadeIn as i32,
        duration,
        color_rgb(color),
        0,
        0,
    )
}

#[cfg(test)]
mod tests {
    use std::mem::offset_of;
    #[cfg(target_pointer_width = "32")]
    use std::mem::size_of;

    use super::*;

    #[test]
    fn enum_values() {
        assert_eq!(ScreenEffectType::FadeIn as i32, 0);
        assert_eq!(ScreenEffectType::Shake as i32, 1);
        assert_eq!(ScreenEffectType::FadeOut as i32, 2);
    }

    #[test]
    fn field_order() {
        assert_eq!(offset_of!(ScreenEffect, type_), 0);
        assert!(offset_of!(ScreenEffect, calc_chain) < offset_of!(ScreenEffect, draw_chain));
        assert!(offset_of!(ScreenEffect, draw_chain) < offset_of!(ScreenEffect, unreferenced));
        assert!(offset_of!(ScreenEffect, unreferenced) < offset_of!(ScreenEffect, fade_alpha));
        assert!(offset_of!(ScreenEffect, duration) < offset_of!(ScreenEffect, generic_param));
        assert!(
            offset_of!(ScreenEffect, generic_param) < offset_of!(ScreenEffect, shakiness_param)
        );
        assert!(offset_of!(ScreenEffect, shakiness_param) < offset_of!(ScreenEffect, unused_param));
        assert!(offset_of!(ScreenEffect, unused_param) < offset_of!(ScreenEffect, timer));
        assert_eq!(offset_of!(VertexDiffuseXyzrwh, position), 0);
        assert!(
            offset_of!(VertexDiffuseXyzrwh, position_w) < offset_of!(VertexDiffuseXyzrwh, diffuse)
        );
    }

    #[test]
    fn fade_calculations_match_macros() {
        let mut effect = ScreenEffect {
            duration: 10,
            ..ScreenEffect::default()
        };
        assert_eq!(
            screen_effect_calc_fade_in(&mut effect),
            ChainCallbackResult::Continue
        );
        assert_eq!(effect.fade_alpha, 255);
        effect.timer.current = 5;
        assert_eq!(
            screen_effect_calc_fade_in(&mut effect),
            ChainCallbackResult::Continue
        );
        assert_eq!(effect.fade_alpha, 127);
        effect.timer.current = 11;
        assert_eq!(
            screen_effect_calc_fade_in(&mut effect),
            ChainCallbackResult::ContinueAndRemoveJob
        );

        let mut effect = ScreenEffect {
            duration: 10,
            ..ScreenEffect::default()
        };
        effect.timer.current = 5;
        assert_eq!(
            screen_effect_calc_fade_out(&mut effect),
            ChainCallbackResult::Continue
        );
        assert_eq!(effect.fade_alpha, 127);
        // Zero duration never divides by zero in the original either.
        let mut effect = ScreenEffect::default();
        assert_eq!(
            screen_effect_calc_fade_out(&mut effect),
            ChainCallbackResult::ContinueAndRemoveJob
        );
        assert_eq!(effect.fade_alpha, 0);
    }

    #[test]
    fn shake_offset_is_linear() {
        assert_eq!(shake_screen_offset(0, 8, 4, 12), 4.0);
        assert_eq!(shake_screen_offset(4, 8, 4, 12), 8.0);
        assert_eq!(shake_screen_offset(8, 8, 4, 12), 12.0);
    }

    #[test]
    fn rects_match_original_constants() {
        let fade_in = fade_in_rect();
        assert_eq!(
            (fade_in.left, fade_in.top, fade_in.right, fade_in.bottom),
            (0.0, 0.0, 640.0, 480.0)
        );
        let fade_out = fade_out_rect();
        assert_eq!((fade_out.left, fade_out.top), (32.0, 16.0));
        assert_eq!((fade_out.right, fade_out.bottom), (416.0, 464.0));
    }

    #[cfg(target_pointer_width = "32")]
    #[test]
    fn original_sizes() {
        assert_eq!(size_of::<ScreenEffect>(), 0x30);
        assert_eq!(size_of::<VertexDiffuseXyzrwh>(), 0x14);
    }
}
