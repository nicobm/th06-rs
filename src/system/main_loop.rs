//! `main.cpp` — `WinMain`, `GameWindow`, D3D 8 init/present and the window
//! procedure.
//!
//! Win32 and DirectX calls are routed through the documented no-ops in
//! [`super::shims`]; the frame limiter, message pump, device-recovery path and
//! state transitions keep the original control flow.

use std::ffi::c_void;

use crate::compat::{d3dx_matrix_look_at_lh, d3dx_matrix_perspective_fov_lh};
use crate::compat::{
    BOOL, FALSE, HINSTANCE, HWND, LPARAM, LRESULT, MSG, PM_REMOVE, SPIF_SENDCHANGE,
    SPI_GETLOWPOWERACTIVE, SPI_GETPOWEROFFACTIVE, SPI_GETSCREENSAVEACTIVE, SPI_SETLOWPOWERACTIVE,
    SPI_SETPOWEROFFACTIVE, SPI_SETSCREENSAVEACTIVE, TRUE, WPARAM,
};
use crate::core::{func_chain, COLOR_NONE, GAME_ERROR_CONTEXT, ZUN_PI};

use super::shims::{self, D3dDeviceShim, Global, CONFIG_FILE};
use super::supervisor::{
    supervisor, supervisor_register_chain, GAME_WINDOW_HEIGHT, GAME_WINDOW_WIDTH,
};

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenderResult {
    KeepRunning = 0,
    ExitSuccess = 1,
    ExitError = 2,
}

pub const FRAME_TIME: f64 = 1000.0 / 60.0;

// Win32 message/constants used by the original window procedure and setup.
pub const WM_CLOSE: UINT = 0x0010;
pub const WM_ACTIVATEAPP: UINT = 0x001c;
pub const WM_SETCURSOR: UINT = 0x0020;
pub const MM_MOM_DONE: UINT = 0x03bc;
pub const IDC_ARROW: usize = 32512;
pub const WHITE_BRUSH: i32 = 0;
pub const WS_OVERLAPPEDWINDOW: DWORD = 0x00cf_0000;
pub const WS_VISIBLE: DWORD = 0x1000_0000;
pub const WS_MINIMIZEBOX: DWORD = 0x0002_0000;
pub const WS_SYSMENU: DWORD = 0x0008_0000;
pub const CW_USEDEFAULT: i32 = i32::MIN;
pub const SM_CXFIXEDFRAME: i32 = 7;
pub const SM_CYFIXEDFRAME: i32 = 8;
pub const SM_CYCAPTION: i32 = 4;

use crate::compat::{DWORD, UINT};

/// `struct GameWindow`, 0x20 bytes on the original 32-bit build.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct GameWindow {
    pub window: HWND,
    pub is_app_closing: BOOL,
    pub is_app_active: BOOL,
    pub show_cursor: BOOL,
    pub cur_frame_ticks: u8,
    pub alignment_padding: [u8; 3],
    pub screen_save_active: BOOL,
    pub low_power_active: BOOL,
    pub power_off_active: BOOL,
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<GameWindow>() == 0x20);

impl GameWindow {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            window: std::ptr::null_mut(),
            is_app_closing: FALSE,
            is_app_active: FALSE,
            show_cursor: FALSE,
            cur_frame_ticks: 0,
            alignment_padding: [0; 3],
            screen_save_active: FALSE,
            low_power_active: FALSE,
            power_off_active: FALSE,
        }
    }
}

impl Default for GameWindow {
    fn default() -> Self {
        Self::new()
    }
}

static G_GAME_WINDOW: Global<GameWindow> = Global::new(GameWindow::new());

#[must_use]
pub fn game_window() -> &'static mut GameWindow {
    G_GAME_WINDOW.get()
}

thread_local! {
    static TICK_COUNT_TO_EFFECTIVE_FRAMERATE: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
    static LAST_FRAME_TIME: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) };
}

fn last_frame_time() -> f64 {
    LAST_FRAME_TIME.with(|c| c.get())
}
fn set_last_frame_time(value: f64) {
    LAST_FRAME_TIME.with(|c| c.set(value));
}
fn tick_count() -> i32 {
    TICK_COUNT_TO_EFFECTIVE_FRAMERATE.with(|c| c.get())
}
fn increment_tick_count() {
    TICK_COUNT_TO_EFFECTIVE_FRAMERATE.with(|c| c.set(c.get().wrapping_add(1)));
}
fn reset_tick_count() {
    TICK_COUNT_TO_EFFECTIVE_FRAMERATE.with(|c| c.set(0));
}

/// Pure form of the `curtime`/`delta` frame-limiter setup.
#[must_use]
pub fn frame_delta(last_time: f64, cur_time: f64) -> (f64, f64) {
    let adjusted = if cur_time < last_time {
        cur_time
    } else {
        last_time
    };
    (adjusted, (cur_time - adjusted).abs())
}

/// Pure form of the `FRAME_TIME` subtraction loop (`g_LastFrameTime` update).
#[must_use]
pub fn advance_frame_time(mut last_time: f64, mut delta: f64) -> (f64, f64) {
    while delta >= FRAME_TIME {
        last_time += FRAME_TIME;
        delta -= FRAME_TIME;
    }
    (last_time, delta)
}

/// Pure form of the effective-game-speed heuristic at `end_frame_skip`.
#[must_use]
pub fn effective_game_speed(delta_ms: f64, frameskip_config: u8) -> f32 {
    let mut delta = (delta_ms * 60.0) / 2.0 / 1000.0;
    delta /= f64::from(frameskip_config) + 1.0;
    if delta >= 0.865 {
        1.0
    } else if delta >= 0.6 {
        0.8
    } else {
        0.5
    }
}

/// `CheckForRunningGameInstance`.
pub fn check_for_running_game_instance() -> crate::core::ZunResult {
    // TODO(port): mutex is a no-op shim; a null handle simulates failure.
    let name = shims::to_c_string("Touhou Koumakyou App").unwrap_or_default();
    let mutex = shims::create_mutex(std::ptr::null(), TRUE, name.as_ptr());
    if mutex.is_null() {
        return crate::core::ZunResult::ZunError;
    }
    if shims::get_last_error() == ERROR_ALREADY_EXISTS {
        GAME_ERROR_CONTEXT.with(|ctx| ctx.borrow_mut().fatal(shims::ERR_ALREADY_RUNNING));
        return crate::core::ZunResult::ZunError;
    }
    crate::core::ZunResult::ZunSuccess
}

const ERROR_ALREADY_EXISTS: DWORD = 183;

/// `CheckDirectXVersion` — compiled out of 1.02h (`BUILT_BEFORE(102g)`).
#[allow(dead_code)]
pub fn check_directx_version() -> bool {
    // TODO(port): `GetDXVersion` shim; always succeeds for this build.
    false
}

/// `GameWindow_Present`.
pub fn game_window_present() {
    let present_failed = {
        let s = supervisor();
        if s.d3d_device.is_null() {
            false
        } else {
            // SAFETY: the device is owned by the supervisor and outlives this call.
            unsafe { crate::compat::failed((*s.d3d_device).present()) }
        }
    };
    if present_failed {
        shims::anm_manager(|anm| anm.release_current_surfaces());
        {
            let s = supervisor();
            // SAFETY: the device is owned by the supervisor.
            if !s.d3d_device.is_null() {
                unsafe {
                    let _ = (*s.d3d_device).reset(&s.present_parameters);
                };
            }
        }
        game_window_init_d3d_device();
        supervisor().force_redraw_frames = 2;
    }
    shims::anm_manager(|anm| anm.back_buffer_effects());
    let s = supervisor();
    if s.force_redraw_frames != 0 {
        s.force_redraw_frames -= 1;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FrameAction {
    None,
    SkipFrame,
    EndFrameSkip,
}

/// The `end_frame_skip:` block of `GameWindow::Render`.
fn finish_frame() {
    game_window_present();
    let speed = {
        let s = supervisor();
        if s.framerate_multiplier == 0.0 {
            None
        } else {
            Some(s.framerate_multiplier)
        }
    };
    let s = supervisor();
    match speed {
        None => {
            if tick_count() >= 2 {
                shims::time_begin_period(1);
                let cur_time = shims::time_get_time();
                let last = (s.last_frame_time as u32).min(cur_time);
                let delta = (cur_time - last) as f64;
                s.game_speed = effective_game_speed(delta, s.cfg.frameskip_config);
                s.last_frame_time = cur_time as i32;
                shims::time_end_period(1);
                reset_tick_count();
            }
        }
        Some(multiplier) => s.game_speed = multiplier,
    }
    game_window().cur_frame_ticks = 0;
    increment_tick_count();
}

/// `GameWindow::Render` — the central frame limiter and chain dispatch.
pub fn game_window_render(window: &mut GameWindow) -> RenderResult {
    #[cfg(feature = "vulkan")]
    if crate::platform::is_closing() {
        window.is_app_closing = TRUE;
        return RenderResult::ExitSuccess;
    }
    if window.is_app_active == FALSE {
        return RenderResult::KeepRunning;
    }

    'frame: loop {
        if window.cur_frame_ticks == 0 {
            let frameskip = supervisor().cfg.frameskip_config;
            if frameskip <= window.cur_frame_ticks {
                let s = supervisor();
                if s.should_force_backbuffer_clear() != FALSE {
                    let viewport = crate::compat::D3DVIEWPORT8 {
                        x: 0,
                        y: 0,
                        width: GAME_WINDOW_WIDTH as u32,
                        height: GAME_WINDOW_HEIGHT as u32,
                        minZ: 0.0,
                        maxZ: 1.0,
                    };
                    if !s.d3d_device.is_null() {
                        // SAFETY: the device is owned by the supervisor.
                        unsafe {
                            (*s.d3d_device).set_viewport(&viewport);
                            (*s.d3d_device).clear(
                                0,
                                std::ptr::null(),
                                shims::D3DCLEAR_TARGET | shims::D3DCLEAR_ZBUFFER,
                                shims::stage(|stage| stage.sky_fog_color),
                                1.0,
                                0,
                            );
                            (*s.d3d_device).set_viewport(&s.viewport);
                        }
                    }
                }
                if !s.d3d_device.is_null() {
                    // SAFETY: the device is owned by the supervisor.
                    unsafe { (*s.d3d_device).begin_scene() };
                }
                #[cfg(feature = "vulkan")]
                {
                    if crate::system::game_manager::game_manager().is_in_gameplay != 0
                        && s.should_force_backbuffer_clear() == FALSE
                    {
                        crate::platform::clear(
                            shims::D3DCLEAR_TARGET,
                            shims::stage(|stage| stage.sky_fog_color),
                        );
                    }
                    crate::platform::begin_frame();
                }
                let res = func_chain().run_draw_chain();
                #[cfg(feature = "vulkan")]
                crate::platform::end_frame();
                if !s.d3d_device.is_null() {
                    // SAFETY: the device is owned by the supervisor.
                    unsafe {
                        (*s.d3d_device).end_scene();
                        (*s.d3d_device).set_texture(0, std::ptr::null_mut());
                    }
                }
                let _ = res;
            }

            let s = supervisor();
            s.viewport.x = 0;
            s.viewport.y = 0;
            s.viewport.width = GAME_WINDOW_WIDTH as u32;
            s.viewport.height = GAME_WINDOW_HEIGHT as u32;
            if !s.d3d_device.is_null() {
                // SAFETY: the device is owned by the supervisor.
                unsafe { (*s.d3d_device).set_viewport(&s.viewport) };
            }
            let res = func_chain().run_calc_chain();
            shims::sound_player(|player| player.play_sounds());
            if res == 0 {
                return RenderResult::ExitSuccess;
            }
            if res == -1 {
                return RenderResult::ExitError;
            }
            window.cur_frame_ticks = window.cur_frame_ticks.wrapping_add(1);
        }

        let mut action = FrameAction::None;
        let wayland_live = {
            #[cfg(feature = "vulkan")]
            {
                crate::platform::is_initialized()
            }
            #[cfg(not(feature = "vulkan"))]
            {
                false
            }
        };
        {
            let s = supervisor();
            if wayland_live || s.is_windowed() != FALSE || s.should_run_at_60fps() != FALSE {
                if window.cur_frame_ticks != 0 {
                    s.framerate_multiplier = 1.0;
                    shims::time_begin_period(1);
                    let cur_time = shims::time_get_time() as f64;
                    let (last, delta) = frame_delta(last_frame_time(), cur_time);
                    set_last_frame_time(last);
                    shims::time_end_period(1);

                    if delta >= FRAME_TIME {
                        let (last, _) = advance_frame_time(last, delta);
                        set_last_frame_time(last);
                        // BUG preserved: on the first call `last` is the uptime.
                        action = if s.cfg.frameskip_config < window.cur_frame_ticks {
                            FrameAction::EndFrameSkip
                        } else {
                            FrameAction::SkipFrame
                        };
                    } else if wayland_live
                        && std::env::var_os("TH06_FAST_BOOT").is_none()
                        && std::env::var_os("TH06_EXIT_AFTER_FRAMES").is_none()
                    {
                        std::thread::sleep(std::time::Duration::from_millis(1));
                    }
                }
            }
        }
        match action {
            FrameAction::SkipFrame => continue 'frame,
            FrameAction::EndFrameSkip => {
                finish_frame();
                continue 'frame;
            }
            FrameAction::None => {}
        }

        let s = supervisor();
        if !wayland_live && s.is_windowed() == FALSE && s.should_run_at_60fps() == FALSE {
            if s.cfg.frameskip_config >= window.cur_frame_ticks {
                game_window_present();
                continue 'frame;
            }
            finish_frame();
        }
        return RenderResult::KeepRunning;
    }
}

/// `GameWindow_WindowProc`.
pub fn game_window_window_proc(_hwnd: HWND, msg: UINT, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        MM_MOM_DONE => {
            let s = supervisor();
            if !s.midi_output.is_null() {
                // SAFETY: `midi_output` is owned by the supervisor.
                unsafe { (*s.midi_output).unprepare_header(lparam) };
            }
        }
        WM_ACTIVATEAPP => {
            let window = game_window();
            window.is_app_active = wparam as BOOL;
            window.show_cursor = if window.is_app_active != FALSE {
                FALSE
            } else {
                TRUE
            };
        }
        WM_SETCURSOR => {
            let windowed = supervisor().cfg.windowed;
            if windowed == 0 {
                if game_window().show_cursor != FALSE {
                    let _ = shims::set_cursor(shims::load_cursor(std::ptr::null_mut(), IDC_ARROW));
                    let _ = shims::show_cursor(TRUE);
                } else {
                    let _ = shims::show_cursor(FALSE);
                    let _ = shims::set_cursor(std::ptr::null_mut());
                }
            } else {
                let _ = shims::set_cursor(shims::load_cursor(std::ptr::null_mut(), IDC_ARROW));
                let _ = shims::show_cursor(TRUE);
            }
            return 1;
        }
        WM_CLOSE => {
            game_window().is_app_closing = TRUE;
            return 1;
        }
        _ => {}
    }
    // TODO(port): `DefWindowProc`; the shim returns zero.
    0
}

/// `GameWindow_InitD3dInterface`.
pub fn game_window_init_d3d_interface() -> i32 {
    let iface = shims::direct3d_create8(shims::D3D_SDK_VERSION);
    if iface.is_null() {
        GAME_ERROR_CONTEXT.with(|ctx| {
            ctx.borrow_mut()
                .fatal("Direct3D object could not be created for some reason\n")
        });
        return 1;
    }
    supervisor().d3d_iface = iface;
    0
}

fn create_shim_device() -> *mut D3dDeviceShim {
    Box::into_raw(Box::new(D3dDeviceShim::default()))
}

/// `GameWindow_CreateGameWindow`.
pub fn game_window_create_game_window(h_instance: HINSTANCE) {
    let window = game_window();
    window.is_app_active = FALSE;
    window.show_cursor = FALSE;
    let _ = shims::register_class(std::ptr::null());

    let (width, height) = if supervisor().cfg.windowed == 0 {
        (GAME_WINDOW_WIDTH, GAME_WINDOW_HEIGHT)
    } else {
        (
            shims::get_system_metrics(SM_CXFIXEDFRAME) * 2 + GAME_WINDOW_WIDTH,
            GAME_WINDOW_HEIGHT
                + shims::get_system_metrics(SM_CYFIXEDFRAME) * 2
                + shims::get_system_metrics(SM_CYCAPTION),
        )
    };
    #[cfg(feature = "vulkan")]
    if let Err(error) = crate::platform::init(
        super::shims::WAYLAND_WINDOW_WIDTH,
        super::shims::WAYLAND_WINDOW_HEIGHT,
        super::shims::WINDOW_TITLE,
    ) {
        crate::debug_print!("Wayland/Vulkan init failed: {error}");
    }
    #[cfg(feature = "vulkan")]
    {
        // With Wayland there is no Win32 WM_ACTIVATEAPP message to set this.
        window.is_app_active = TRUE;
    }
    let class = shims::to_c_string("BASE").unwrap_or_default();
    let title = shims::to_c_string(super::shims::WINDOW_TITLE).unwrap_or_default();
    window.window = shims::create_window(
        class.as_ptr(),
        title.as_ptr(),
        if windowed() {
            WS_VISIBLE | WS_MINIMIZEBOX | WS_SYSMENU
        } else {
            WS_OVERLAPPEDWINDOW
        },
        0,
        0,
        width,
        height,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        h_instance,
        std::ptr::null_mut(),
    );
    supervisor().hwnd_game_window = window.window;
}

fn windowed() -> bool {
    supervisor().cfg.windowed != 0
}

/// `GameWindow_InitD3dRendering`.
#[expect(
    clippy::too_many_lines,
    reason = "faithful translation of the D3D8 setup loop"
)]
pub fn game_window_init_d3d_rendering() -> i32 {
    let s = supervisor();
    let mut using_d3d_hal = true;
    let mut present_params = shims::D3dPresentParameters::default();
    let mut display_format: u32 = 0;
    if !s.d3d_iface.is_null() {
        // SAFETY: the interface is owned by the supervisor.
        unsafe {
            (*s.d3d_iface).get_adapter_display_mode(shims::D3DADAPTER_DEFAULT, &mut display_format)
        };
    }

    if s.cfg.windowed == 0 {
        if s.is_16bit_color_mode() == TRUE {
            present_params.BackBufferFormat = shims::D3DFMT_R5G6B5;
            s.cfg.color_mode_16bit = TRUE as u8;
        } else if s.cfg.color_mode_16bit == 0xff {
            if display_format == shims::D3DFMT_X8R8G8B8 || display_format == shims::D3DFMT_A8R8G8B8
            {
                present_params.BackBufferFormat = shims::D3DFMT_X8R8G8B8;
                s.cfg.color_mode_16bit = FALSE as u8;
                log(shims::ERR_SCREEN_INIT_32BITS);
            } else {
                present_params.BackBufferFormat = shims::D3DFMT_R5G6B5;
                s.cfg.color_mode_16bit = TRUE as u8;
                log(shims::ERR_SCREEN_INIT_16BITS);
            }
        } else if s.cfg.color_mode_16bit == 0 {
            present_params.BackBufferFormat = shims::D3DFMT_X8R8G8B8;
        } else {
            present_params.BackBufferFormat = shims::D3DFMT_R5G6B5;
        }
        if s.is_forced_60_fps() == FALSE {
            present_params.FullScreen_PresentationInterval = shims::D3DPRESENT_INTERVAL_ONE;
        } else if crate::core::built_since(crate::core::BUILD_ORDER_102F) {
            present_params.FullScreen_RefreshRateInHz = 60;
            present_params.FullScreen_PresentationInterval = shims::D3DPRESENT_INTERVAL_ONE;
            log(shims::ERR_SET_REFRESH_RATE_60HZ);
        } else {
            present_params.FullScreen_PresentationInterval = shims::D3DPRESENT_INTERVAL_IMMEDIATE;
        }
        present_params.SwapEffect = if s.cfg.frameskip_config == 0 {
            shims::D3DSWAPEFFECT_FLIP
        } else {
            shims::D3DSWAPEFFECT_COPY_VSYNC
        };
    } else {
        present_params.BackBufferFormat = display_format;
        present_params.SwapEffect = shims::D3DSWAPEFFECT_COPY;
        present_params.Windowed = TRUE;
    }
    present_params.BackBufferWidth = GAME_WINDOW_WIDTH as u32;
    present_params.BackBufferHeight = GAME_WINDOW_HEIGHT as u32;
    present_params.EnableAutoDepthStencil = TRUE;
    present_params.AutoDepthStencilFormat = shims::D3DFMT_D16;
    present_params.Flags = shims::D3DPRESENTFLAG_LOCKABLE_BACKBUFFER;
    s.lockable_backbuffer = FALSE as u8;
    s.present_parameters = present_params;

    'device: loop {
        if s.is_reference_rasterizer_mode() != FALSE {
            if create_device_ref(s, &present_params) {
                log(shims::USING_REF_MODE);
                s.has_d3d_hardware_vertex_processing = FALSE as u8;
                using_d3d_hal = false;
                break 'device;
            }
            if retry_device(s, &mut present_params) {
                continue 'device;
            }
            fatal(shims::ERR_D3D_INIT_FAILED);
            if !s.d3d_iface.is_null() {
                // The D3D shim hands out a process-wide static interface, so it
                // must not be freed here.
                s.d3d_iface = std::ptr::null_mut();
            }
            return 1;
        }

        let window = game_window().window;
        // SAFETY: the interface is owned by the supervisor.
        let hardware = if s.d3d_iface.is_null() {
            crate::compat::E_FAIL
        } else {
            unsafe {
                (*s.d3d_iface).create_device(
                    0,
                    shims::D3DDEVTYPE_HAL,
                    window,
                    shims::D3DCREATE_HARDWARE_VERTEXPROCESSING,
                    &present_params,
                    &mut s.d3d_device,
                )
            }
        };
        if crate::compat::succeeded(hardware) {
            log(shims::USING_TL_HAL_MODE);
            s.has_d3d_hardware_vertex_processing = TRUE as u8;
            if s.d3d_device.is_null() {
                s.d3d_device = create_shim_device();
            }
            break 'device;
        }
        log(shims::ERR_TL_HAL_UNAVAILABLE);

        // SAFETY: the interface is owned by the supervisor.
        let software = if s.d3d_iface.is_null() {
            crate::compat::E_FAIL
        } else {
            unsafe {
                (*s.d3d_iface).create_device(
                    0,
                    shims::D3DDEVTYPE_HAL,
                    window,
                    shims::D3DCREATE_SOFTWARE_VERTEXPROCESSING,
                    &present_params,
                    &mut s.d3d_device,
                )
            }
        };
        if crate::compat::succeeded(software) {
            log(shims::USING_HAL_MODE);
            s.has_d3d_hardware_vertex_processing = FALSE as u8;
            if s.d3d_device.is_null() {
                s.d3d_device = create_shim_device();
            }
            break 'device;
        }
        log(shims::ERR_HAL_UNAVAILABLE);

        if create_device_ref(s, &present_params) {
            log(shims::USING_REF_MODE);
            s.has_d3d_hardware_vertex_processing = FALSE as u8;
            using_d3d_hal = false;
            break 'device;
        }
        if retry_device(s, &mut present_params) {
            continue 'device;
        }
        fatal(shims::ERR_D3D_INIT_FAILED);
        if !s.d3d_iface.is_null() {
            // The D3D shim hands out a process-wide static interface, so it
            // must not be freed here.
            s.d3d_iface = std::ptr::null_mut();
        }
        return 1;
    }

    let half_width = GAME_WINDOW_WIDTH as f32 / 2.0;
    let half_height = GAME_WINDOW_HEIGHT as f32 / 2.0;
    let aspect_ratio = GAME_WINDOW_WIDTH as f32 / GAME_WINDOW_HEIGHT as f32;
    let field_of_view_y = ZUN_PI / 6.0;
    let camera_distance = half_height / (field_of_view_y / 2.0).tan();
    s.view_matrix = d3dx_matrix_look_at_lh(
        &crate::compat::D3DXVECTOR3::new(half_width, -half_height, -camera_distance),
        &crate::compat::D3DXVECTOR3::new(half_width, -half_height, 0.0),
        &crate::compat::D3DXVECTOR3::new(0.0, 1.0, 0.0),
    );
    s.projection_matrix =
        d3dx_matrix_perspective_fov_lh(field_of_view_y, aspect_ratio, 100.0, 10000.0);
    if !s.d3d_device.is_null() {
        // SAFETY: the device is owned by the supervisor.
        unsafe {
            (*s.d3d_device).set_transform(shims::D3DTS_VIEW, &s.view_matrix);
            (*s.d3d_device).set_transform(shims::D3DTS_PROJECTION, &s.projection_matrix);
            (*s.d3d_device).get_viewport(&mut s.viewport);
            (*s.d3d_device).get_device_caps(&mut s.d3d_caps);
        }
    }
    if s.is_hardware_blending_disabled() == FALSE
        && s.d3d_caps.TextureOpCaps & shims::D3DTEXOPCAPS_ADD == 0
    {
        log(shims::ERR_NO_SUPPORT_FOR_D3DTEXOPCAPS_ADD);
        s.cfg.opts.set(10, TRUE); // useSwTextureBlending
    }
    if s.should_run_at_60fps() != FALSE
        && s.d3d_caps.PresentationIntervals & shims::D3DPRESENT_INTERVAL_IMMEDIATE == 0
    {
        log(shims::ERR_CANT_FORCE_60FPS_NO_ASYNC_FLIP);
        s.cfg.opts.set(7, FALSE); // force60Fps
    }
    if s.is_16bit_color_mode() == FALSE && using_d3d_hal && !s.d3d_iface.is_null() {
        // SAFETY: the interface is owned by the supervisor.
        let ok = unsafe {
            (*s.d3d_iface).check_device_format(
                0,
                shims::D3DDEVTYPE_HAL,
                present_params.BackBufferFormat,
                0,
                shims::D3DRTYPE_TEXTURE,
                shims::D3DFMT_A8R8G8B8,
            )
        } == shims::D3D_OK;
        if ok {
            s.color_mode_16_bits = TRUE as u8;
        } else {
            s.color_mode_16_bits = FALSE as u8;
            s.cfg.opts.set(2, TRUE); // force16bitColorMode
            log(shims::ERR_D3DFMT_A8R8G8B8_UNSUPPORTED);
        }
    }
    game_window_init_d3d_device();
    shims::screen_effect_set_viewport(COLOR_NONE);
    game_window().is_app_closing = FALSE;
    s.last_frame_time = 0;
    s.framerate_multiplier = 0.0;
    0
}

fn create_device_ref(
    s: &mut super::supervisor::Supervisor,
    params: &shims::D3dPresentParameters,
) -> bool {
    let window = game_window().window;
    // SAFETY: the interface is owned by the supervisor.
    let result = if s.d3d_iface.is_null() {
        crate::compat::E_FAIL
    } else {
        unsafe {
            (*s.d3d_iface).create_device(
                0,
                shims::D3DDEVTYPE_REF,
                window,
                shims::D3DCREATE_SOFTWARE_VERTEXPROCESSING,
                params,
                &mut s.d3d_device,
            )
        }
    };
    if crate::compat::succeeded(result) {
        if s.d3d_device.is_null() {
            s.d3d_device = create_shim_device();
        }
        true
    } else {
        false
    }
}

/// Retry branches of the original device-creation loop.
fn retry_device(
    s: &mut super::supervisor::Supervisor,
    params: &mut shims::D3dPresentParameters,
) -> bool {
    if crate::core::built_since(crate::core::BUILD_ORDER_102F)
        && s.is_forced_60_fps() != FALSE
        && s.vsync_enabled == FALSE
    {
        log(shims::ERR_CANT_CHANGE_REFRESH_RATE_FORCE_VSYNC);
        params.FullScreen_RefreshRateInHz = 0;
        s.vsync_enabled = TRUE;
        params.FullScreen_PresentationInterval = shims::D3DPRESENT_INTERVAL_IMMEDIATE;
        return true;
    }
    if params.Flags == shims::D3DPRESENTFLAG_LOCKABLE_BACKBUFFER {
        log(shims::ERR_BACKBUFFER_NONLOCKED);
        params.Flags = 0;
        s.lockable_backbuffer = FALSE as u8;
        return true;
    }
    false
}

/// `GameWindow_InitD3dDevice`. All D3D state calls are documented no-ops.
pub fn game_window_init_d3d_device() {
    let s = supervisor();
    if s.d3d_device.is_null() {
        return;
    }
    // SAFETY: the device is owned by the supervisor and outlives these calls.
    let device = unsafe { &mut *s.d3d_device };
    let depth = if s.is_depth_test_disabled() == FALSE {
        TRUE
    } else {
        FALSE
    };
    device.set_render_state(shims::D3DRS_ZENABLE, depth as DWORD);
    device.set_render_state(shims::D3DRS_LIGHTING, FALSE as DWORD);
    device.set_render_state(shims::D3DRS_CULLMODE, shims::D3DCULL_NONE);
    device.set_render_state(shims::D3DRS_ALPHABLENDENABLE, TRUE as DWORD);
    let shade = if s.is_shading_disabled() == FALSE {
        shims::D3DSHADE_GOURAUD
    } else {
        shims::D3DSHADE_FLAT
    };
    device.set_render_state(shims::D3DRS_SHADEMODE, shade);
    device.set_render_state(shims::D3DRS_SRCBLEND, shims::D3DBLEND_SRCALPHA);
    device.set_render_state(shims::D3DRS_DESTBLEND, shims::D3DBLEND_INVSRCALPHA);
    let zfunc = if s.is_depth_test_disabled() == FALSE {
        shims::D3DCMP_LESSEQUAL
    } else {
        shims::D3DCMP_ALWAYS
    };
    device.set_render_state(shims::D3DRS_ZFUNC, zfunc);
    device.set_render_state(shims::D3DRS_ALPHATESTENABLE, TRUE as DWORD);
    device.set_render_state(shims::D3DRS_ALPHAREF, 4);
    device.set_render_state(shims::D3DRS_ALPHAFUNC, shims::D3DCMP_GREATEREQUAL);
    let fog = if s.is_fog_disabled() == FALSE {
        TRUE
    } else {
        FALSE
    };
    device.set_render_state(shims::D3DRS_FOGENABLE, fog as DWORD);
    device.set_render_state(shims::D3DRS_FOGDENSITY, 1.0f32.to_bits());
    device.set_render_state(shims::D3DRS_FOGTABLEMODE, shims::D3DFOG_LINEAR);
    device.set_render_state(shims::D3DRS_FOGCOLOR, crate::core::COLOR_MEDIUM_GREY);
    device.set_render_state(shims::D3DRS_FOGSTART, 1000.0f32.to_bits());
    device.set_render_state(shims::D3DRS_FOGEND, 5000.0f32.to_bits());

    let alpha_op = if s.is_color_compositing_disabled() == FALSE {
        shims::D3DTOP_MODULATE
    } else {
        shims::D3DTOP_SELECTARG1
    };
    device.set_texture_stage_state(0, shims::D3DTSS_ALPHAOP, alpha_op);
    device.set_texture_stage_state(0, shims::D3DTSS_ALPHAARG1, shims::D3DTA_TEXTURE);
    let alpha_arg2 = if s.is_vertex_buffer_disabled() == FALSE {
        shims::D3DTA_TFACTOR
    } else {
        shims::D3DTA_DIFFUSE
    };
    device.set_texture_stage_state(0, shims::D3DTSS_ALPHAARG2, alpha_arg2);
    let color_op = if s.is_color_compositing_disabled() == FALSE {
        shims::D3DTOP_MODULATE
    } else {
        shims::D3DTOP_SELECTARG1
    };
    device.set_texture_stage_state(0, shims::D3DTSS_COLOROP, color_op);
    device.set_texture_stage_state(0, shims::D3DTSS_COLORARG1, shims::D3DTA_TEXTURE);
    let color_arg2 = if s.is_vertex_buffer_disabled() == FALSE {
        shims::D3DTA_TFACTOR
    } else {
        shims::D3DTA_DIFFUSE
    };
    device.set_texture_stage_state(0, shims::D3DTSS_COLORARG2, color_arg2);
    device.set_texture_stage_state(0, shims::D3DTSS_MIPFILTER, shims::D3DTEXF_NONE);
    device.set_texture_stage_state(0, shims::D3DTSS_MAGFILTER, shims::D3DTEXF_LINEAR);
    device.set_texture_stage_state(0, shims::D3DTSS_MINFILTER, shims::D3DTEXF_LINEAR);
    device.set_texture_stage_state(
        0,
        shims::D3DTSS_TEXTURETRANSFORMFLAGS,
        shims::D3DTTFF_COUNT2,
    );
    device.set_texture_stage_state(0, shims::D3DTSS_ADDRESSW, shims::D3DTADDRESS_CLAMP);
    device.set_texture_stage_state(0, shims::D3DTSS_ADDRESSU, shims::D3DTADDRESS_WRAP);
    device.set_texture_stage_state(0, shims::D3DTSS_ADDRESSV, shims::D3DTADDRESS_WRAP);
    shims::anm_manager(|anm| {
        anm.clear_blend_mode();
        anm.clear_color_op();
        anm.clear_vertex_shader();
        anm.clear_texture();
    });
    shims::stage(|stage| stage.sky_needs_setup = TRUE);
}

fn log(message: &str) {
    GAME_ERROR_CONTEXT.with(|ctx| ctx.borrow_mut().log(message));
}
fn fatal(message: &str) {
    GAME_ERROR_CONTEXT.with(|ctx| ctx.borrow_mut().fatal(message));
}
fn flush() {
    GAME_ERROR_CONTEXT.with(|ctx| ctx.borrow_mut().flush());
}

/// `WinMain`.
#[expect(
    clippy::too_many_lines,
    reason = "faithful translation of the message pump"
)]
pub fn win_main(
    h_instance: HINSTANCE,
    _prev_instance: HINSTANCE,
    _cmd_line: *mut i8,
    _show: i32,
) -> i32 {
    let mut render_result = RenderResult::KeepRunning;

    crate::assets::init_from_current_dir();

    if !check_for_running_game_instance().is_success() {
        flush();
        return 1;
    }
    // `CheckDirectXVersion` is compiled out for 1.02h.

    supervisor().h_instance = h_instance;
    if supervisor().load_config(CONFIG_FILE).is_error() {
        flush();
        return -1;
    }
    if game_window_init_d3d_interface() != 0 {
        flush();
        return 1;
    }

    let window = game_window();
    shims::system_parameters_info(
        SPI_GETSCREENSAVEACTIVE,
        0,
        &mut window.screen_save_active as *mut BOOL as *mut c_void,
        0,
    );
    shims::system_parameters_info(
        SPI_GETLOWPOWERACTIVE,
        0,
        &mut window.low_power_active as *mut BOOL as *mut c_void,
        0,
    );
    shims::system_parameters_info(
        SPI_GETPOWEROFFACTIVE,
        0,
        &mut window.power_off_active as *mut BOOL as *mut c_void,
        0,
    );
    shims::system_parameters_info(
        SPI_SETSCREENSAVEACTIVE,
        0,
        std::ptr::null_mut(),
        SPIF_SENDCHANGE,
    );
    shims::system_parameters_info(
        SPI_SETLOWPOWERACTIVE,
        0,
        std::ptr::null_mut(),
        SPIF_SENDCHANGE,
    );
    shims::system_parameters_info(
        SPI_SETPOWEROFFACTIVE,
        0,
        std::ptr::null_mut(),
        SPIF_SENDCHANGE,
    );

    set_last_frame_time(shims::time_get_time() as f64);

    loop {
        game_window_create_game_window(h_instance);
        if game_window_init_d3d_rendering() != 0 {
            flush();
            return 1;
        }
        shims::sound_player(|player| player.initialize_dsound(game_window().window));
        let _ = shims::controller_get_joystick_caps();
        shims::controller_reset_keyboard();
        // TODO(port): `g_AnmManager = ZUN_NEW(AnmManager)` — the shim is a
        // thread-local default object and needs no allocation here.

        if supervisor_register_chain().is_success() {
            if supervisor().is_windowed() == FALSE {
                let _ = shims::show_cursor(FALSE);
            }
            game_window().cur_frame_ticks = 0;
            'pump: loop {
                let mut msg = MSG::default();
                if shims::peek_message(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != FALSE {
                    shims::translate_message(&msg);
                    let _ = shims::dispatch_message(&msg);
                } else {
                    let coop = {
                        let s = supervisor();
                        if s.d3d_device.is_null() {
                            shims::D3D_OK
                        } else {
                            // SAFETY: the device is owned by the supervisor.
                            unsafe { (*s.d3d_device).test_cooperative_level() }
                        }
                    };
                    if coop == shims::D3D_OK {
                        render_result = game_window_render(game_window());
                        if render_result != RenderResult::KeepRunning {
                            break 'pump;
                        }
                    } else if coop == shims::D3DERR_DEVICENOTRESET {
                        shims::anm_manager(|anm| anm.release_current_surfaces());
                        let reset = {
                            let s = supervisor();
                            if s.d3d_device.is_null() {
                                crate::compat::E_FAIL
                            } else {
                                // SAFETY: the device is owned by the supervisor.
                                unsafe { (*s.d3d_device).reset(&s.present_parameters) }
                            }
                        };
                        if reset != shims::D3D_OK {
                            break 'pump;
                        }
                        game_window_init_d3d_device();
                        supervisor().force_redraw_frames = 3;
                    }
                }
            }
        }

        func_chain().release();
        shims::sound_player(|player| player.release());
        // TODO(port): delete `g_AnmManager` once it is heap allocated.
        {
            let s = supervisor();
            if !s.d3d_device.is_null() {
                // SAFETY: the device was allocated with Box by the D3D shim.
                unsafe { drop(Box::from_raw(s.d3d_device)) };
                s.d3d_device = std::ptr::null_mut();
            }
        }
        {
            let window = game_window();
            let _ = shims::show_window(window.window, 0);
            let _ = shims::move_window(window.window, 0, 0, 0, 0, FALSE);
            let _ = shims::destroy_window(window.window);
        }

        if render_result == RenderResult::ExitError {
            GAME_ERROR_CONTEXT.with(|ctx| {
                let mut ctx = ctx.borrow_mut();
                ctx.reset_context();
                ctx.log(shims::ERR_OPTION_CHANGED_RESTART);
            });
            if supervisor().is_windowed() == FALSE {
                let _ = shims::show_cursor(TRUE);
            }
            continue;
        }

        {
            let s = supervisor();
            // SAFETY: `GameConfiguration` is POD and the slice only reads it.
            let bytes = unsafe {
                std::slice::from_raw_parts(
                    &s.cfg as *const super::supervisor::GameConfiguration as *const u8,
                    std::mem::size_of::<super::supervisor::GameConfiguration>(),
                )
            };
            let _ = crate::core::file_system::write_data_to_file(CONFIG_FILE, bytes);
        }
        let window = *game_window();
        shims::system_parameters_info(
            SPI_SETSCREENSAVEACTIVE,
            window.screen_save_active as UINT,
            std::ptr::null_mut(),
            SPIF_SENDCHANGE,
        );
        shims::system_parameters_info(
            SPI_SETLOWPOWERACTIVE,
            window.low_power_active as UINT,
            std::ptr::null_mut(),
            SPIF_SENDCHANGE,
        );
        shims::system_parameters_info(
            SPI_SETPOWEROFFACTIVE,
            window.power_off_active as UINT,
            std::ptr::null_mut(),
            SPIF_SENDCHANGE,
        );
        {
            let s = supervisor();
            if !s.d3d_iface.is_null() {
                // The D3D shim hands out a process-wide static interface, so
                // it must not be freed here.
                s.d3d_iface = std::ptr::null_mut();
            }
        }
        let _ = shims::show_cursor(TRUE);
        flush();
        return 0;
    }
}

#[cfg(test)]
mod tests {
    use std::mem::offset_of;

    use super::*;

    #[test]
    fn render_result_and_window_layout() {
        assert_eq!(RenderResult::KeepRunning as i32, 0);
        assert_eq!(RenderResult::ExitSuccess as i32, 1);
        assert_eq!(RenderResult::ExitError as i32, 2);
        let window = GameWindow::default();
        assert_eq!(window.cur_frame_ticks, 0);
        assert!(offset_of!(GameWindow, window) < offset_of!(GameWindow, is_app_closing));
        assert!(
            offset_of!(GameWindow, cur_frame_ticks) < offset_of!(GameWindow, screen_save_active)
        );
    }

    #[test]
    fn frame_time_helpers() {
        assert!((FRAME_TIME - 16.666_666).abs() < 1e-3);
        let (last, delta) = frame_delta(100.0, 130.0);
        assert_eq!(last, 100.0);
        assert_eq!(delta, 30.0);
        let (last, delta) = frame_delta(200.0, 150.0);
        assert_eq!(last, 150.0);
        assert_eq!(delta, 0.0);
        let (last, delta) = advance_frame_time(0.0, 35.0);
        assert!((last - FRAME_TIME * 2.0).abs() < 1e-9);
        assert!((delta - (35.0 - FRAME_TIME * 2.0)).abs() < 1e-9);
    }

    #[test]
    fn effective_speed_thresholds() {
        // delta_ms * 60 / 2 / 1000 with frameskip 0.
        assert_eq!(effective_game_speed(28.9, 0), 1.0);
        assert_eq!(effective_game_speed(20.0, 0), 0.8);
        assert_eq!(effective_game_speed(10.0, 0), 0.5);
        assert_eq!(effective_game_speed(100.0, 1), 1.0);
    }

    #[test]
    fn window_proc_state_transitions() {
        let window = game_window();
        window.is_app_closing = FALSE;
        window.is_app_active = FALSE;
        game_window_window_proc(std::ptr::null_mut(), WM_ACTIVATEAPP, TRUE as WPARAM, 0);
        assert_eq!(game_window().is_app_active, TRUE);
        assert_eq!(game_window().show_cursor, FALSE);
        game_window_window_proc(std::ptr::null_mut(), WM_ACTIVATEAPP, FALSE as WPARAM, 0);
        assert_eq!(game_window().show_cursor, TRUE);
        game_window_window_proc(std::ptr::null_mut(), WM_CLOSE, 0, 0);
        assert_eq!(game_window().is_app_closing, TRUE);
        game_window().is_app_closing = FALSE;
    }

    #[cfg(target_pointer_width = "32")]
    #[test]
    fn original_size() {
        assert_eq!(std::mem::size_of::<GameWindow>(), 0x20);
    }
}
