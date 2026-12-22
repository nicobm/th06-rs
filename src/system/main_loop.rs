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

use super::shims::{self, D3dDeviceShim, CONFIG_FILE};

/// Resolves the config file using the Linux `cfg.cfg` alias, preferring an
/// existing `東方紅魔郷.cfg` or `cfg.cfg`, and defaults to `cfg.cfg` on first
/// run so it matches the installer and README.
fn resolved_config_path() -> String {
    crate::assets::resolve_path_or_default(CONFIG_FILE)
        .to_string_lossy()
        .into_owned()
}
use super::supervisor::{
    supervisor_register_chain, with_supervisor, GAME_WINDOW_HEIGHT, GAME_WINDOW_WIDTH,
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

thread_local! {
    static G_GAME_WINDOW: std::cell::RefCell<GameWindow> =
        const { std::cell::RefCell::new(GameWindow::new()) };
}

/// Applies `f` to the global `g_GameWindow`.
pub fn with_game_window<R>(f: impl FnOnce(&mut GameWindow) -> R) -> R {
    G_GAME_WINDOW.with(|cell| f(&mut cell.borrow_mut()))
}

thread_local! {
    static TICK_COUNT_TO_EFFECTIVE_FRAMERATE: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
    static LAST_FRAME_TIME: std::cell::Cell<Option<f64>> = const { std::cell::Cell::new(None) };
}

fn last_frame_time() -> f64 {
    LAST_FRAME_TIME.with(|c| {
        if let Some(value) = c.get() {
            value
        } else {
            // Default C++ build: `static f64 g_LastFrameTime = timeGetTime()`.
            let now = shims::time_get_time() as f64;
            c.set(Some(now));
            now
        }
    })
}
fn set_last_frame_time(value: f64) {
    LAST_FRAME_TIME.with(|c| c.set(Some(value)));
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

/// Remaining wall-clock time until the next 60 Hz frame deadline.
#[must_use]
pub fn remaining_frame_sleep_ms(delta_ms: f64) -> f64 {
    (FRAME_TIME - delta_ms).clamp(0.0, 1000.0)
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

/// `CheckForRunningGameInstance`: `CreateMutex` is backed by a process-wide
/// abstract Unix socket on Linux, so a second instance sees
/// `ERROR_ALREADY_EXISTS`.
pub fn check_for_running_game_instance() -> crate::core::ZunResult {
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
    let present_failed = with_supervisor(|s| {
        s.d3d_device
            .as_deref_mut()
            .is_some_and(|dev| crate::compat::failed(dev.present()))
    });
    if present_failed {
        shims::anm_manager(|anm| anm.release_current_surfaces());
        with_supervisor(|s| {
            let params = s.present_parameters;
            if let Some(dev) = s.d3d_device.as_deref_mut() {
                let _ = dev.reset(&params);
            }
        });
        game_window_init_d3d_device();
        with_supervisor(|s| s.force_redraw_frames = 2);
    }
    shims::anm_manager(|anm| anm.back_buffer_effects());
    with_supervisor(|s| {
        if s.force_redraw_frames != 0 {
            s.force_redraw_frames -= 1;
        }
    });
}

/// The `end_frame_skip:` block of `GameWindow::Render`.
fn finish_frame() {
    game_window_present();
    let speed = with_supervisor(|s| {
        if s.framerate_multiplier == 0.0 {
            None
        } else {
            Some(s.framerate_multiplier)
        }
    });
    match speed {
        None => {
            if tick_count() >= 2 {
                shims::time_begin_period(1);
                let cur_time = shims::time_get_time();
                with_supervisor(|s| {
                    let last = (s.last_frame_time as u32).min(cur_time);
                    let delta = (cur_time - last) as f64;
                    s.game_speed = effective_game_speed(delta, s.cfg.frameskip_config);
                    s.last_frame_time = cur_time as i32;
                });
                shims::time_end_period(1);
                reset_tick_count();
            }
        }
        Some(multiplier) => with_supervisor(|s| s.game_speed = multiplier),
    }
    with_game_window(|w| w.cur_frame_ticks = 0);
    increment_tick_count();
}

/// `GameWindow::Render` — the central frame limiter and chain dispatch.
pub fn game_window_render() -> RenderResult {
    #[cfg(feature = "vulkan")]
    if crate::platform::is_closing() {
        with_game_window(|w| w.is_app_closing = TRUE);
        return RenderResult::ExitSuccess;
    }
    if with_game_window(|w| w.is_app_active == FALSE) {
        return RenderResult::KeepRunning;
    }
    crate::sound::shims::pump_timers();

    // C++ uses `goto skip_frame` / `goto end_frame_skip`. `skip_frame` is the
    // label inside the `curFrameTicks == 0` block that runs the calc chain
    // even when the tick counter is nonzero, so track the jump explicitly.
    let mut skip_frame = false;
    loop {
        let run_skip_frame = std::mem::take(&mut skip_frame);
        let cur_ticks = with_game_window(|w| w.cur_frame_ticks);
        if cur_ticks == 0 || run_skip_frame {
            let frameskip = with_supervisor(|s| s.cfg.frameskip_config);
            if frameskip <= cur_ticks {
                let fog_color = shims::stage(|stage| stage.sky_fog_color);
                let force_clear = with_supervisor(|s| {
                    let force_clear = s.should_force_backbuffer_clear();
                    if force_clear != FALSE {
                        let viewport = crate::compat::D3DVIEWPORT8 {
                            x: 0,
                            y: 0,
                            width: GAME_WINDOW_WIDTH as u32,
                            height: GAME_WINDOW_HEIGHT as u32,
                            minZ: 0.0,
                            maxZ: 1.0,
                        };
                        let vp = s.viewport;
                        if let Some(dev) = s.d3d_device.as_deref_mut() {
                            dev.set_viewport(&viewport);
                            dev.clear(
                                0,
                                std::ptr::null(),
                                shims::D3DCLEAR_TARGET | shims::D3DCLEAR_ZBUFFER,
                                fog_color,
                                1.0,
                                0,
                            );
                            dev.set_viewport(&vp);
                        }
                    }
                    if let Some(dev) = s.d3d_device.as_deref_mut() {
                        dev.begin_scene();
                    }
                    force_clear
                });
                #[cfg(feature = "vulkan")]
                {
                    let in_gameplay =
                        crate::system::game_manager::with_game_manager(|gm| gm.is_in_gameplay);
                    if in_gameplay != 0 && force_clear == FALSE {
                        crate::platform::clear(shims::D3DCLEAR_TARGET, fog_color);
                    }
                    crate::platform::begin_frame();
                }
                #[cfg(not(feature = "vulkan"))]
                let _ = force_clear;
                let res = func_chain().run_draw_chain();
                #[cfg(feature = "vulkan")]
                crate::platform::end_frame();
                with_supervisor(|s| {
                    if let Some(dev) = s.d3d_device.as_deref_mut() {
                        dev.end_scene();
                        dev.set_texture(0, std::ptr::null_mut());
                    }
                });
                let _ = res;
            }

            with_supervisor(|s| {
                s.viewport.x = 0;
                s.viewport.y = 0;
                s.viewport.width = GAME_WINDOW_WIDTH as u32;
                s.viewport.height = GAME_WINDOW_HEIGHT as u32;
                let vp = s.viewport;
                if let Some(dev) = s.d3d_device.as_deref_mut() {
                    dev.set_viewport(&vp);
                }
            });
            let res = func_chain().run_calc_chain();
            shims::sound_player(|player| player.play_sounds());
            if res == 0 {
                return RenderResult::ExitSuccess;
            }
            if res == -1 {
                return RenderResult::ExitError;
            }
            with_game_window(|w| w.cur_frame_ticks = w.cur_frame_ticks.wrapping_add(1));
        }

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
        let (is_windowed, run_at_60, frameskip_cfg) = with_supervisor(|s| {
            (
                s.is_windowed(),
                s.should_run_at_60fps(),
                s.cfg.frameskip_config,
            )
        });
        let cur_ticks = with_game_window(|w| w.cur_frame_ticks);
        if (wayland_live || is_windowed != FALSE || run_at_60 != FALSE) && cur_ticks != 0 {
            with_supervisor(|s| s.framerate_multiplier = 1.0);
            shims::time_begin_period(1);
            let cur_time = if std::env::var_os("TH06_FAST_FRAMES").is_some() {
                // Test harness fast-forward: let each logical frame advance one
                // 60 Hz tick without waiting on the compositor's wall clock.
                last_frame_time() + FRAME_TIME + 1.0
            } else {
                shims::time_get_time() as f64
            };
            let (last, delta) = frame_delta(last_frame_time(), cur_time);
            set_last_frame_time(last);
            shims::time_end_period(1);

            if delta >= FRAME_TIME {
                let (last, _) = advance_frame_time(last, delta);
                set_last_frame_time(last);
                // BUG preserved: on the first call `last` is the uptime.
                if frameskip_cfg < cur_ticks {
                    // `goto end_frame_skip`
                    finish_frame();
                    return RenderResult::KeepRunning;
                }
                // `goto skip_frame`
                skip_frame = true;
                continue;
            } else if wayland_live
                && std::env::var_os("TH06_FAST_BOOT").is_none()
                && std::env::var_os("TH06_EXIT_AFTER_FRAMES").is_none()
            {
                let sleep_ms = remaining_frame_sleep_ms(delta);
                if sleep_ms > 0.0 {
                    std::thread::sleep(std::time::Duration::from_secs_f64(sleep_ms / 1000.0));
                }
            }
        }

        let (is_windowed, run_at_60, frameskip_cfg) = with_supervisor(|s| {
            (
                s.is_windowed(),
                s.should_run_at_60fps(),
                s.cfg.frameskip_config,
            )
        });
        let cur_ticks = with_game_window(|w| w.cur_frame_ticks);
        if !wayland_live && is_windowed == FALSE && run_at_60 == FALSE {
            if frameskip_cfg >= cur_ticks {
                game_window_present();
                skip_frame = true;
                continue;
            }
            // `end_frame_skip:`
            finish_frame();
        }
        return RenderResult::KeepRunning;
    }
}

/// `GameWindow_WindowProc`.
pub fn game_window_window_proc(_hwnd: HWND, msg: UINT, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        MM_MOM_DONE => {
            with_supervisor(|s| {
                if let Some(midi) = s.midi_output.as_deref_mut() {
                    midi.unprepare_header(lparam);
                }
            });
        }
        WM_ACTIVATEAPP => {
            with_game_window(|window| {
                window.is_app_active = wparam as BOOL;
                window.show_cursor = if window.is_app_active != FALSE {
                    FALSE
                } else {
                    TRUE
                };
            });
        }
        WM_SETCURSOR => {
            let windowed = with_supervisor(|s| s.cfg.windowed);
            if windowed == 0 {
                if with_game_window(|w| w.show_cursor != FALSE) {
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
            with_game_window(|w| w.is_app_closing = TRUE);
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
    if iface.is_none() {
        GAME_ERROR_CONTEXT.with(|ctx| {
            ctx.borrow_mut().fatal(shims::ERR_D3D_COULD_NOT_CREATE_OBJ)
        });
        return 1;
    }
    with_supervisor(|s| s.d3d_iface = iface);
    0
}

fn create_shim_device() -> Option<Box<D3dDeviceShim>> {
    Some(Box::new(D3dDeviceShim::default()))
}

/// `(style, x, y)` passed to `CreateWindow` for windowed/fullscreen modes.
#[must_use]
pub fn game_window_placement(windowed: bool) -> (DWORD, i32, i32) {
    if windowed {
        (
            WS_VISIBLE | WS_MINIMIZEBOX | WS_SYSMENU,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
        )
    } else {
        (WS_OVERLAPPEDWINDOW, 0, 0)
    }
}

/// `GameWindow_CreateGameWindow`.
pub fn game_window_create_game_window(h_instance: HINSTANCE) {
    with_game_window(|window| {
        window.is_app_active = FALSE;
        window.show_cursor = FALSE;
    });
    let is_windowed = windowed();
    let (width, height) = if !is_windowed {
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
    if let Err(error) = crate::platform::init_windowed(
        super::shims::WAYLAND_WINDOW_WIDTH,
        super::shims::WAYLAND_WINDOW_HEIGHT,
        crate::GAME_TITLE,
        is_windowed,
    ) {
        crate::debug_print!("Wayland/Vulkan init failed: {error}");
    }
    #[cfg(feature = "vulkan")]
    {
        // With Wayland there is no Win32 WM_ACTIVATEAPP message to set this.
        with_game_window(|window| window.is_app_active = TRUE);
    }
    let class = shims::to_c_string("BASE").unwrap_or_default();
    let title = shims::to_c_string(crate::GAME_TITLE).unwrap_or_default();
    let wnd_class = shims::WndClass {
        style: 0,
        lpfnWndProc: game_window_window_proc as *const () as usize,
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: h_instance,
        hIcon: std::ptr::null_mut(),
        hCursor: shims::load_cursor(std::ptr::null_mut(), IDC_ARROW),
        hbrBackground: shims::get_stock_object(WHITE_BRUSH),
        lpszMenuName: std::ptr::null(),
        lpszClassName: class.as_ptr(),
    };
    let _ = shims::register_class(&wnd_class);
    let (style, x, y) = game_window_placement(is_windowed);
    let hwnd = shims::create_window(
        class.as_ptr(),
        title.as_ptr(),
        style,
        x,
        y,
        width,
        height,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        h_instance,
        std::ptr::null_mut(),
    );
    with_game_window(|window| window.window = hwnd);
    with_supervisor(|s| s.hwnd_game_window = hwnd);
}

fn windowed() -> bool {
    with_supervisor(|s| s.cfg.windowed != 0)
}

/// `GameWindow_InitD3dRendering`.
#[expect(
    clippy::too_many_lines,
    reason = "faithful translation of the D3D8 setup loop"
)]
pub fn game_window_init_d3d_rendering() -> i32 {
    let window = with_game_window(|w| w.window);
    let init_res = with_supervisor(|s| {
        let mut using_d3d_hal = true;
        let mut present_params = shims::D3dPresentParameters::default();
        let mut display_format: u32 = 0;
        if let Some(iface) = s.d3d_iface.as_deref() {
            iface.get_adapter_display_mode(shims::D3DADAPTER_DEFAULT, &mut display_format);
        }

        if s.cfg.windowed == 0 {
            if s.is_16bit_color_mode() == TRUE {
                present_params.BackBufferFormat = shims::D3DFMT_R5G6B5;
                s.cfg.color_mode_16bit = TRUE as u8;
            } else if s.cfg.color_mode_16bit == 0xff {
                if display_format == shims::D3DFMT_X8R8G8B8
                    || display_format == shims::D3DFMT_A8R8G8B8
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
                present_params.FullScreen_PresentationInterval =
                    shims::D3DPRESENT_INTERVAL_IMMEDIATE;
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
        s.lockable_backbuffer = TRUE as u8;
        s.present_parameters = present_params;

        'device: loop {
            if s.is_reference_rasterizer_mode() != FALSE {
                if create_device_ref(s, window, &present_params) {
                    log(shims::USING_REF_MODE);
                    s.has_d3d_hardware_vertex_processing = FALSE as u8;
                    using_d3d_hal = false;
                    break 'device;
                }
                if retry_device(s, &mut present_params) {
                    continue 'device;
                }
                fatal(shims::ERR_D3D_INIT_FAILED);
                s.d3d_iface = None;
                return 1;
            }

            let hardware = match s.d3d_iface.as_deref() {
                None => crate::compat::E_FAIL,
                Some(iface) => iface.create_device(
                    0,
                    shims::D3DDEVTYPE_HAL,
                    window,
                    shims::D3DCREATE_HARDWARE_VERTEXPROCESSING,
                    &present_params,
                    &mut s.d3d_device,
                ),
            };
            if crate::compat::succeeded(hardware) {
                log(shims::USING_TL_HAL_MODE);
                s.has_d3d_hardware_vertex_processing = TRUE as u8;
                if s.d3d_device.is_none() {
                    s.d3d_device = create_shim_device();
                }
                break 'device;
            }
            log(shims::ERR_TL_HAL_UNAVAILABLE);

            let software = match s.d3d_iface.as_deref() {
                None => crate::compat::E_FAIL,
                Some(iface) => iface.create_device(
                    0,
                    shims::D3DDEVTYPE_HAL,
                    window,
                    shims::D3DCREATE_SOFTWARE_VERTEXPROCESSING,
                    &present_params,
                    &mut s.d3d_device,
                ),
            };
            if crate::compat::succeeded(software) {
                log(shims::USING_HAL_MODE);
                s.has_d3d_hardware_vertex_processing = FALSE as u8;
                if s.d3d_device.is_none() {
                    s.d3d_device = create_shim_device();
                }
                break 'device;
            }
            log(shims::ERR_HAL_UNAVAILABLE);

            if create_device_ref(s, window, &present_params) {
                log(shims::USING_REF_MODE);
                s.has_d3d_hardware_vertex_processing = FALSE as u8;
                using_d3d_hal = false;
                break 'device;
            }
            if retry_device(s, &mut present_params) {
                continue 'device;
            }
            fatal(shims::ERR_D3D_INIT_FAILED);
            s.d3d_iface = None;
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
        let view = s.view_matrix;
        let proj = s.projection_matrix;
        let mut vp = s.viewport;
        let mut caps = s.d3d_caps;
        if let Some(dev) = s.d3d_device.as_deref_mut() {
            dev.set_transform(shims::D3DTS_VIEW, &view);
            dev.set_transform(shims::D3DTS_PROJECTION, &proj);
            dev.get_viewport(&mut vp);
            dev.get_device_caps(&mut caps);
        }
        s.viewport = vp;
        s.d3d_caps = caps;
        if s.is_hardware_blending_disabled() == FALSE
            && s.d3d_caps.TextureOpCaps & shims::D3DTEXOPCAPS_ADD == 0
        {
            log(shims::ERR_NO_SUPPORT_FOR_D3DTEXOPCAPS_ADD);
            s.cfg.opts
                .set(super::supervisor::OPT_USE_SW_TEXTURE_BLENDING, TRUE);
        }
        if s.should_run_at_60fps() != FALSE
            && s.d3d_caps.PresentationIntervals & shims::D3DPRESENT_INTERVAL_IMMEDIATE == 0
        {
            log(shims::ERR_CANT_FORCE_60FPS_NO_ASYNC_FLIP);
            s.cfg.opts.set(7, FALSE); // force60Fps
        }
        if s.is_16bit_color_mode() == FALSE && using_d3d_hal
            && let Some(iface) = s.d3d_iface.as_deref() {
                let ok = iface.check_device_format(
                    0,
                    shims::D3DDEVTYPE_HAL,
                    present_params.BackBufferFormat,
                    0,
                    shims::D3DRTYPE_TEXTURE,
                    shims::D3DFMT_A8R8G8B8,
                ) == shims::D3D_OK;
                if ok {
                    s.color_mode_16_bits = TRUE as u8;
                } else {
                    s.color_mode_16_bits = FALSE as u8;
                    s.cfg.opts.set(2, TRUE); // force16bitColorMode
                    log(shims::ERR_D3DFMT_A8R8G8B8_UNSUPPORTED);
                }
            }
        0
    });
    if init_res != 0 {
        return init_res;
    }
    game_window_init_d3d_device();
    shims::screen_effect_set_viewport(COLOR_NONE);
    with_game_window(|w| w.is_app_closing = FALSE);
    with_supervisor(|s| {
        s.last_frame_time = 0;
        s.framerate_multiplier = 0.0;
    });
    0
}

fn create_device_ref(
    s: &mut super::supervisor::Supervisor,
    window: HWND,
    params: &shims::D3dPresentParameters,
) -> bool {
    let result = match s.d3d_iface.as_deref() {
        None => crate::compat::E_FAIL,
        Some(iface) => iface.create_device(
            0,
            shims::D3DDEVTYPE_REF,
            window,
            shims::D3DCREATE_SOFTWARE_VERTEXPROCESSING,
            params,
            &mut s.d3d_device,
        ),
    };
    if crate::compat::succeeded(result) {
        if s.d3d_device.is_none() {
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
    let configured = with_supervisor(|s| {
        let depth = if s.is_depth_test_disabled() == FALSE {
            TRUE
        } else {
            FALSE
        };
        let shade = if s.is_shading_disabled() == FALSE {
            shims::D3DSHADE_GOURAUD
        } else {
            shims::D3DSHADE_FLAT
        };
        let zfunc = if s.is_depth_test_disabled() == FALSE {
            shims::D3DCMP_LESSEQUAL
        } else {
            shims::D3DCMP_ALWAYS
        };
        let fog = if s.is_fog_disabled() == FALSE {
            TRUE
        } else {
            FALSE
        };
        let alpha_op = if s.is_color_compositing_disabled() == FALSE {
            shims::D3DTOP_MODULATE
        } else {
            shims::D3DTOP_SELECTARG1
        };
        let alpha_arg2 = if s.is_vertex_buffer_disabled() == FALSE {
            shims::D3DTA_TFACTOR
        } else {
            shims::D3DTA_DIFFUSE
        };
        let color_op = if s.is_color_compositing_disabled() == FALSE {
            shims::D3DTOP_MODULATE
        } else {
            shims::D3DTOP_SELECTARG1
        };
        let color_arg2 = if s.is_vertex_buffer_disabled() == FALSE {
            shims::D3DTA_TFACTOR
        } else {
            shims::D3DTA_DIFFUSE
        };
        let Some(device) = s.d3d_device.as_deref_mut() else {
            return false;
        };
        device.set_render_state(shims::D3DRS_ZENABLE, depth as DWORD);
        device.set_render_state(shims::D3DRS_LIGHTING, FALSE as DWORD);
        device.set_render_state(shims::D3DRS_CULLMODE, shims::D3DCULL_NONE);
        device.set_render_state(shims::D3DRS_ALPHABLENDENABLE, TRUE as DWORD);
        device.set_render_state(shims::D3DRS_SHADEMODE, shade);
        device.set_render_state(shims::D3DRS_SRCBLEND, shims::D3DBLEND_SRCALPHA);
        device.set_render_state(shims::D3DRS_DESTBLEND, shims::D3DBLEND_INVSRCALPHA);
        device.set_render_state(shims::D3DRS_ZFUNC, zfunc);
        device.set_render_state(shims::D3DRS_ALPHATESTENABLE, TRUE as DWORD);
        device.set_render_state(shims::D3DRS_ALPHAREF, 4);
        device.set_render_state(shims::D3DRS_ALPHAFUNC, shims::D3DCMP_GREATEREQUAL);
        device.set_render_state(shims::D3DRS_FOGENABLE, fog as DWORD);
        device.set_render_state(shims::D3DRS_FOGDENSITY, 1.0f32.to_bits());
        device.set_render_state(shims::D3DRS_FOGTABLEMODE, shims::D3DFOG_LINEAR);
        device.set_render_state(shims::D3DRS_FOGCOLOR, crate::core::COLOR_MEDIUM_GREY);
        device.set_render_state(shims::D3DRS_FOGSTART, 1000.0f32.to_bits());
        device.set_render_state(shims::D3DRS_FOGEND, 5000.0f32.to_bits());

        device.set_texture_stage_state(0, shims::D3DTSS_ALPHAOP, alpha_op);
        device.set_texture_stage_state(0, shims::D3DTSS_ALPHAARG1, shims::D3DTA_TEXTURE);
        device.set_texture_stage_state(0, shims::D3DTSS_ALPHAARG2, alpha_arg2);
        device.set_texture_stage_state(0, shims::D3DTSS_COLOROP, color_op);
        device.set_texture_stage_state(0, shims::D3DTSS_COLORARG1, shims::D3DTA_TEXTURE);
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
        true
    });
    if !configured {
        return;
    }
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

    crate::system::supervisor::install_timer_hooks();
    crate::assets::init_from_current_dir();

    if !check_for_running_game_instance().is_success() {
        flush();
        return 1;
    }
    // `CheckDirectXVersion` is compiled out for 1.02h.

    let config_path = resolved_config_path();
    let config_failed = with_supervisor(|s| {
        s.h_instance = h_instance;
        s.load_config(&config_path).is_error()
    });
    if config_failed {
        flush();
        return -1;
    }
    if game_window_init_d3d_interface() != 0 {
        flush();
        return 1;
    }

    with_game_window(|window| {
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
    });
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

    loop {
        game_window_create_game_window(h_instance);
        if game_window_init_d3d_rendering() != 0 {
            flush();
            return 1;
        }
        let hwnd = with_game_window(|w| w.window);
        shims::sound_player(|player| player.initialize_dsound(hwnd));
        let _ = shims::controller_get_joystick_caps();
        shims::controller_reset_keyboard();
        // TODO(port): `g_AnmManager = ZUN_NEW(AnmManager)` — the shim is a
        // thread-local default object and needs no allocation here.

        if supervisor_register_chain().is_success() {
            if with_supervisor(|s| s.is_windowed() == FALSE) {
                let _ = shims::show_cursor(FALSE);
            }
            with_game_window(|w| w.cur_frame_ticks = 0);
            'pump: while with_game_window(|w| w.is_app_closing == FALSE) {
                let mut msg = MSG::default();
                if shims::peek_message(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != FALSE {
                    shims::translate_message(&msg);
                    let _ = shims::dispatch_message(&msg);
                } else {
                    let coop = with_supervisor(|s| {
                        s.d3d_device
                            .as_deref_mut()
                            .map_or(shims::D3D_OK, |dev| dev.test_cooperative_level())
                    });
                    if coop == shims::D3D_OK {
                        render_result = game_window_render();
                        if render_result != RenderResult::KeepRunning {
                            break 'pump;
                        }
                    } else if coop == shims::D3DERR_DEVICENOTRESET {
                        shims::anm_manager(|anm| anm.release_current_surfaces());
                        let reset = with_supervisor(|s| {
                            let params = s.present_parameters;
                            s.d3d_device
                                .as_deref_mut()
                                .map_or(crate::compat::E_FAIL, |dev| dev.reset(&params))
                        });
                        if reset != shims::D3D_OK {
                            break 'pump;
                        }
                        game_window_init_d3d_device();
                        with_supervisor(|s| s.force_redraw_frames = 3);
                    }
                }
            }
        }

        func_chain().release();
        shims::sound_player(|player| player.release());
        // TODO(port): delete `g_AnmManager` once it is heap allocated.
        with_supervisor(|s| s.d3d_device = None);
        {
            let hwnd = with_game_window(|w| w.window);
            let _ = shims::show_window(hwnd, 0);
            let _ = shims::move_window(hwnd, 0, 0, 0, 0, FALSE);
            let _ = shims::destroy_window(hwnd);
        }

        if render_result == RenderResult::ExitError {
            GAME_ERROR_CONTEXT.with(|ctx| {
                let mut ctx = ctx.borrow_mut();
                ctx.reset_context();
                ctx.log(shims::ERR_OPTION_CHANGED_RESTART);
            });
            if with_supervisor(|s| s.is_windowed() == FALSE) {
                let _ = shims::show_cursor(TRUE);
            }
            continue;
        }

        {
            let bytes = with_supervisor(|s| s.cfg.to_bytes());
            let config_path = resolved_config_path();
            let _ = crate::core::file_system::write_data_to_file(&config_path, &bytes);
        }
        let window = with_game_window(|w| *w);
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
        with_supervisor(|s| s.d3d_iface = None);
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
        assert_eq!(
            game_window_placement(true),
            (
                WS_VISIBLE | WS_MINIMIZEBOX | WS_SYSMENU,
                CW_USEDEFAULT,
                CW_USEDEFAULT
            )
        );
        assert_eq!(game_window_placement(false), (WS_OVERLAPPEDWINDOW, 0, 0));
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
        assert!((remaining_frame_sleep_ms(0.0) - FRAME_TIME).abs() < 1e-9);
        assert_eq!(remaining_frame_sleep_ms(FRAME_TIME), 0.0);
        assert_eq!(remaining_frame_sleep_ms(100.0), 0.0);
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
        with_game_window(|window| {
            window.is_app_closing = FALSE;
            window.is_app_active = FALSE;
        });
        game_window_window_proc(std::ptr::null_mut(), WM_ACTIVATEAPP, TRUE as WPARAM, 0);
        assert_eq!(with_game_window(|w| w.is_app_active), TRUE);
        assert_eq!(with_game_window(|w| w.show_cursor), FALSE);
        game_window_window_proc(std::ptr::null_mut(), WM_ACTIVATEAPP, FALSE as WPARAM, 0);
        assert_eq!(with_game_window(|w| w.show_cursor), TRUE);
        game_window_window_proc(std::ptr::null_mut(), WM_CLOSE, 0, 0);
        assert_eq!(with_game_window(|w| w.is_app_closing), TRUE);
        with_game_window(|w| w.is_app_closing = FALSE);
    }

    #[test]
    fn d3d_interface_device_retry_and_present_paths() {
        assert_eq!(game_window_init_d3d_interface(), 0);
        assert!(with_supervisor(|s| s.d3d_iface.is_some()));

        with_supervisor(|s| {
            s.d3d_device = Some(Box::new(D3dDeviceShim::default()));
            s.cfg.opts.bits |= 1 << 7; // force60Fps
            s.vsync_enabled = FALSE;
            s.lockable_backbuffer = TRUE as u8;
        });
        let mut params = shims::D3dPresentParameters::default();
        assert!(with_supervisor(|s| retry_device(s, &mut params)));
        assert_eq!(params.FullScreen_RefreshRateInHz, 0);
        assert_eq!(params.FullScreen_PresentationInterval, shims::D3DPRESENT_INTERVAL_IMMEDIATE);
        assert_eq!(with_supervisor(|s| s.vsync_enabled), TRUE);

        params.Flags = shims::D3DPRESENTFLAG_LOCKABLE_BACKBUFFER;
        assert!(with_supervisor(|s| {
            s.cfg.opts.bits &= !(1 << 7);
            s.vsync_enabled = FALSE;
            retry_device(s, &mut params)
        }));
        assert_eq!(params.Flags, 0);
        assert_eq!(with_supervisor(|s| s.lockable_backbuffer), FALSE as u8);

        let created = with_supervisor(|s| {
            s.d3d_iface = Some(Box::new(shims::D3dInterfaceShim::default()));
            s.d3d_device = None;
            let p = shims::D3dPresentParameters::default();
            let ok = create_device_ref(s, std::ptr::null_mut(), &p);
            (ok, s.d3d_device.is_some())
        });
        assert_eq!(created, (true, true));
        let failed = with_supervisor(|s| {
            s.d3d_iface = Some(Box::new(shims::D3dInterfaceShim {
                create_device_result: crate::compat::E_FAIL,
                ..Default::default()
            }));
            s.d3d_device = None;
            let p = shims::D3dPresentParameters::default();
            let ok = create_device_ref(s, std::ptr::null_mut(), &p);
            (ok, s.d3d_device.is_none())
        });
        assert_eq!(failed, (false, true));

        shims::stage(|s| s.sky_needs_setup = FALSE);
        with_supervisor(|s| s.d3d_device = Some(Box::new(D3dDeviceShim::default())));
        game_window_init_d3d_device();
        assert_eq!(shims::stage(|s| s.sky_needs_setup), TRUE);

        with_supervisor(|s| {
            s.force_redraw_frames = 1;
            if let Some(dev) = s.d3d_device.as_deref_mut() {
                dev.present_result = shims::D3D_OK;
            }
        });
        game_window_present();
        assert_eq!(with_supervisor(|s| s.force_redraw_frames), 0);

        with_supervisor(|s| {
            s.force_redraw_frames = 0;
            if let Some(dev) = s.d3d_device.as_deref_mut() {
                dev.present_result = crate::compat::E_FAIL;
            }
        });
        game_window_present();
        assert_eq!(with_supervisor(|s| s.force_redraw_frames), 1);
    }

    #[test]
    fn running_instance_guard_and_inactive_render() {
        assert!(check_for_running_game_instance().is_success());
        with_game_window(|w| w.is_app_active = FALSE);
        assert_eq!(game_window_render(), RenderResult::KeepRunning);
    }

    #[cfg(target_pointer_width = "32")]
    #[test]
    fn original_size() {
        assert_eq!(std::mem::size_of::<GameWindow>(), 0x20);
    }
}
