//! Placeholders for game-wide objects that either have not been ported yet or
//! whose owning module cannot be referenced from `src/system/` yet.
//!
//! Every item below is deliberately inert: it preserves the call sequence and
//! the numeric constants of the original build so the translated game loop in
//! [`crate::system::supervisor`], [`crate::system::game_manager`] and
//! [`crate::system::main_loop`] stays comparable to the C++ source. No DirectX,
//! DirectInput, Win32, audio or asset work happens here.
//!
//! TODO(port): replace each shim with the real module when that module is
//! available through `src/lib.rs`, then remove the duplicate definitions.

use std::cell::{Cell, RefCell};
use std::ffi::{c_char, c_void, CString};

use crate::compat::{
    BOOL, DWORD, FALSE, HANDLE, HINSTANCE, HRESULT, HWND, LPARAM, LRESULT, MSG, TRUE, UINT,
};
use crate::core::{ChainElem, ZunResult};

/// A `ChainElem` that can be placed in a `static` (`ChainElem::new` is not const).
#[must_use]
pub const fn empty_chain_elem() -> ChainElem {
    ChainElem {
        priority: 0,
        allocated: 0,
        callback: None,
        added_callback: None,
        deleted_callback: None,
        prev: std::ptr::null_mut(),
        next: std::ptr::null_mut(),
        self_ptr: std::ptr::null_mut(),
        arg: std::ptr::null_mut(),
    }
}

// ---------------------------------------------------------------------------
// i18n constants. `TH_LANG` is `TH_JP` in this build of the 1.02h decomp.
// ---------------------------------------------------------------------------

pub const CONFIG_FILE: &str = "東方紅魔郷.cfg";
/// Backwards-compatible alias for the canonical visible game title.
pub const WINDOW_TITLE: &str = crate::GAME_TITLE;
/// Default Wayland window size for the Rust port (the original D3D backbuffer
/// is 640x480 and is scaled to fill this window).
pub const WAYLAND_WINDOW_WIDTH: u32 = 1024;
pub const WAYLAND_WINDOW_HEIGHT: u32 = 768;
pub const IN_DAT_FILE: &str = "紅魔郷IN.dat";
pub const MD_DAT_FILE: &str = "紅魔郷MD.dat";
pub const ST_DAT_FILE: &str = "紅魔郷ST.dat";
pub const CM_DAT_FILE: &str = "紅魔郷CM.dat";
pub const ED_DAT_FILE: &str = "紅魔郷ED.dat";
pub const TL_DAT_FILE: &str = "紅魔郷TL.dat";

pub const ERR_ALREADY_RUNNING: &str = "二つは起動できません\n";
pub const ERR_D3D_COULD_NOT_CREATE_OBJ: &str =
    "Direct3D オブジェクトは何故か作成出来なかった\n";
pub const ERR_NO_PAD_FOUND: &str = "使えるパッドが存在しないようです、残念\n";
pub const ERR_NO_VERTEX_BUFFER: &str = "頂点バッファの使用を抑制します\n";
pub const ERR_NO_FOG: &str = "フォグの使用を抑制します\n";
pub const ERR_USE_16BIT_TEXTURES: &str = "16Bit のテクスチャの使用を強制します\n";
pub const ERR_FORCE_BACKBUFFER_CLEAR: &str = "バックバッファの消去を強制します\n";
pub const ERR_DONT_RENDER_ITEMS: &str = "ゲーム周りのアイテムの描画を抑制します\n";
pub const ERR_NO_GOURAUD_SHADING: &str = "グーローシェーディングを抑制します\n";
pub const ERR_NO_DEPTH_TESTING: &str = "デプステストを抑制します\n";
pub const ERR_FORCE_60FPS_MODE: &str = "６０フレーム強制モードにします\n";
pub const ERR_NO_TEXTURE_COLOR_COMPOSITING: &str =
    "テクスチャの色合成を抑制しますn";
pub const ERR_LAUNCH_WINDOWED: &str = "ウィンドウモードで起動します\n";
pub const ERR_FORCE_REFERENCE_RASTERIZER: &str =
    "リファレンスラスタライザを強制します\n";
pub const ERR_DO_NOT_USE_DIRECTINPUT: &str =
    "パッド、キーボードの入力に DirectInput を使用しません\n";
pub const ERR_OPTION_CHANGED_RESTART: &str =
    "再起動を要するオプションが変更されたので再起動します\n";
pub const ERR_CONFIG_NOT_FOUND: &str = "コンフィグデータが見つからないので初期化しました\n";
pub const ERR_CONFIG_CORRUPTED: &str = "コンフィグデータが破壊されていたので再初期化しました\n";
pub const ERR_NO_WAVE_FILE: &str = "wave データが無いので、midi にします\n";
pub const ERR_SCREEN_INIT_32BITS: &str = "初回起動、画面を 32Bits で初期化しました\n";
pub const ERR_SCREEN_INIT_16BITS: &str = "初回起動、画面を 16Bits で初期化しました\n";
pub const ERR_SET_REFRESH_RATE_60HZ: &str = "リフレッシュレートを60Hzに変更します\n";
pub const ERR_TL_HAL_UNAVAILABLE: &str = "T&L HAL は使用できないようです\n";
pub const ERR_HAL_UNAVAILABLE: &str = "HAL も使用できないようです\n";
pub const ERR_D3D_INIT_FAILED: &str = "Direct3D の初期化に失敗、これではゲームは出来ません\n";
pub const ERR_BACKBUFFER_NONLOCKED: &str = "バックバッファをロック不可能にしてみます\n";
pub const ERR_CANT_CHANGE_REFRESH_RATE_FORCE_VSYNC: &str =
    "リフレッシュレートが変更できません、vsync 非同期に変更します\n";
pub const USING_REF_MODE: &str = "REF で動作しますが、重すぎて恐らくゲームになりません...\n";
pub const USING_HAL_MODE: &str = "HAL で動作します\n";
pub const USING_TL_HAL_MODE: &str = "T&L HAL で動作しま〜す\n";
pub const ERR_NO_SUPPORT_FOR_D3DTEXOPCAPS_ADD: &str =
    "D3DTEXOPCAPS_ADD をサポートしていません、色加算エミュレートモードで動作します\n";
pub const ERR_CANT_FORCE_60FPS_NO_ASYNC_FLIP: &str =
    "ビデオカードが非同期フリップをサポートしていません、Force60Frameで動作できません\n";
pub const ERR_D3DFMT_A8R8G8B8_UNSUPPORTED: &str =
    "D3DFMT_A8R8G8B8 をサポートしていません、減色モードで動作します\n";
pub const ERR_FILE_CANNOT_BE_EXPORTED: &str = "ファイルが書き出せません %s\n";
pub const ERR_FOLDER_HAS_WRITE_PROTECT_OR_DISK_FULL: &str =
    "フォルダが書込み禁止属性になっているか、ディスクがいっぱいいっぱいになってませんか？\n";
pub const ERR_DIRECTINPUT_NOT_AVAILABLE: &str = "DirectInput が使用できません\n";
pub const ERR_DIRECTINPUT_SETDATAFORMAT_NOT_AVAILABLE: &str =
    "DirectInput SetDataFormat が使用できません\n";
pub const ERR_DIRECTINPUT_SETCOOPERATIVELEVEL_NOT_AVAILABLE: &str =
    "DirectInput SetCooperativeLevel が使用できません\n";
pub const ERR_DIRECTINPUT_ACQUIRE_NOT_AVAILABLE: &str = "DirectInput Acquire が使用できません\n";
pub const ERR_DIRECTINPUT_INITIALIZED: &str = "DirectInput は正常に初期化されました\n";
pub const ERR_PAD_FOUND: &str = "有効なパッドを発見しました\n";
pub const ERR_ASCIIMANAGER_INIT_FAILED: &str = "error : 文字の初期化に失敗しました\n";
pub const ERR_WRONG_DATA_VERSION: &str = "error : データのバージョンが違います\n";
pub const ERR_GAMEMANAGER_FAILED_TO_INITIALIZE_STAGE: &str =
    "error : 背景データの初期化に失敗しました\n";
pub const ERR_GAMEMANAGER_FAILED_TO_INITIALIZE_PLAYER: &str =
    "error : プレイヤーの初期化に失敗しました\n";
pub const ERR_GAMEMANAGER_FAILED_TO_INITIALIZE_BULLETMANAGER: &str =
    "error : 敵弾の初期化に失敗しました\n";
pub const ERR_GAMEMANAGER_FAILED_TO_INITIALIZE_ENEMYMANAGER: &str =
    "error : 敵の初期化に失敗しました\n";
pub const ERR_GAMEMANAGER_FAILED_TO_INITIALIZE_ECLMANAGER: &str =
    "error : 敵頭脳の初期化に失敗しました\n";
pub const ERR_GAMEMANAGER_FAILED_TO_INITIALIZE_EFFECTMANAGER: &str =
    "error : エフェクトの初期化に失敗しました\n";
pub const ERR_GAMEMANAGER_FAILED_TO_INITIALIZE_GUI: &str = "error : 2D表示の初期化に失敗しました\n";

// ---------------------------------------------------------------------------
// DirectX 8 constants and inert device/interface stand-ins.
// ---------------------------------------------------------------------------

pub const D3D_SDK_VERSION: UINT = 220;
pub const D3DADAPTER_DEFAULT: UINT = 0;
pub const D3DDEVTYPE_HAL: u32 = 1;
pub const D3DDEVTYPE_REF: u32 = 2;
pub const D3DCREATE_HARDWARE_VERTEXPROCESSING: DWORD = 0x0000_0040;
pub const D3DCREATE_SOFTWARE_VERTEXPROCESSING: DWORD = 0x0000_0020;
pub const D3DFMT_R5G6B5: u32 = 23;
pub const D3DFMT_X8R8G8B8: u32 = 22;
pub const D3DFMT_A8R8G8B8: u32 = 21;
pub const D3DFMT_D16: u32 = 80;
pub const D3DSWAPEFFECT_FLIP: u32 = 2;
pub const D3DSWAPEFFECT_COPY: u32 = 3;
pub const D3DSWAPEFFECT_COPY_VSYNC: u32 = 4;
pub const D3DPRESENT_INTERVAL_ONE: DWORD = 1;
pub const D3DPRESENT_INTERVAL_IMMEDIATE: DWORD = 0x8000_0000;
pub const D3DPRESENTFLAG_LOCKABLE_BACKBUFFER: DWORD = 0x0000_0001;
pub const D3DRTYPE_TEXTURE: u32 = 3;
pub const D3DTEXOPCAPS_ADD: DWORD = 0x0000_0040;
pub const D3DTS_VIEW: u32 = 2;
pub const D3DTS_PROJECTION: u32 = 3;
pub const D3DCLEAR_TARGET: DWORD = 0x0000_0001;
pub const D3DCLEAR_ZBUFFER: DWORD = 0x0000_0002;
pub const D3D_OK: HRESULT = 0;
pub const D3DERR_DEVICENOTRESET: HRESULT = 0x8876_0869u32 as i32;

pub const D3DRS_ZENABLE: u32 = 7;
pub const D3DRS_FILLMODE: u32 = 8;
pub const D3DRS_LIGHTING: u32 = 137;
pub const D3DRS_SHADEMODE: u32 = 9;
pub const D3DRS_ZWRITEENABLE: u32 = 14;
pub const D3DRS_ALPHATESTENABLE: u32 = 15;
pub const D3DRS_LASTPIXEL: u32 = 16;
pub const D3DRS_SRCBLEND: u32 = 19;
pub const D3DRS_DESTBLEND: u32 = 20;
pub const D3DRS_CULLMODE: u32 = 22;
pub const D3DRS_ZFUNC: u32 = 23;
pub const D3DRS_ALPHAREF: u32 = 24;
pub const D3DRS_ALPHAFUNC: u32 = 25;
pub const D3DRS_DITHERENABLE: u32 = 26;
pub const D3DRS_ALPHABLENDENABLE: u32 = 27;
pub const D3DRS_FOGENABLE: u32 = 28;
pub const D3DRS_FOGCOLOR: u32 = 34;
pub const D3DRS_FOGTABLEMODE: u32 = 35;
pub const D3DRS_FOGSTART: u32 = 36;
pub const D3DRS_FOGEND: u32 = 37;
pub const D3DRS_FOGDENSITY: u32 = 38;
pub const D3DRS_RANGEFOGENABLE: u32 = 48;
pub const D3DRS_STENCILENABLE: u32 = 52;

pub const D3DCULL_NONE: u32 = 1;
pub const D3DSHADE_GOURAUD: u32 = 2;
pub const D3DSHADE_FLAT: u32 = 1;
pub const D3DBLEND_SRCALPHA: u32 = 5;
pub const D3DBLEND_INVSRCALPHA: u32 = 6;
pub const D3DCMP_LESSEQUAL: u32 = 4;
pub const D3DCMP_ALWAYS: u32 = 8;
pub const D3DCMP_GREATEREQUAL: u32 = 7;
pub const D3DFOG_LINEAR: u32 = 3;

pub const D3DTSS_COLOROP: u32 = 1;
pub const D3DTSS_COLORARG1: u32 = 2;
pub const D3DTSS_COLORARG2: u32 = 3;
pub const D3DTSS_ALPHAOP: u32 = 4;
pub const D3DTSS_ALPHAARG1: u32 = 5;
pub const D3DTSS_ALPHAARG2: u32 = 6;
pub const D3DTSS_MIPFILTER: u32 = 18;
pub const D3DTSS_MAGFILTER: u32 = 16;
pub const D3DTSS_MINFILTER: u32 = 17;
pub const D3DTSS_ADDRESSU: u32 = 13;
pub const D3DTSS_ADDRESSV: u32 = 14;
pub const D3DTSS_ADDRESSW: u32 = 25;
pub const D3DTSS_TEXTURETRANSFORMFLAGS: u32 = 24;

pub const D3DTOP_SELECTARG1: u32 = 2;
pub const D3DTOP_MODULATE: u32 = 4;
pub const D3DTA_TEXTURE: u32 = 0x0000_0002;
pub const D3DTA_DIFFUSE: u32 = 0;
pub const D3DTA_TFACTOR: u32 = 3;
pub const D3DTEXF_NONE: u32 = 0;
pub const D3DTEXF_LINEAR: u32 = 2;
pub const D3DTTFF_COUNT2: u32 = 2;
pub const D3DTADDRESS_WRAP: u32 = 1;
pub const D3DTADDRESS_CLAMP: u32 = 3;

/// `D3DCAPS8` from the DirectX 8 SDK: 48 DWORD-sized fields (0xc0 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
#[expect(non_snake_case, reason = "DirectX SDK field names are kept verbatim")]
pub struct D3dCaps {
    pub DeviceType: DWORD,
    pub AdapterId: DWORD,
    pub Caps: DWORD,
    pub Caps2: DWORD,
    pub Caps3: DWORD,
    pub PresentationIntervals: DWORD,
    pub CursorCaps: DWORD,
    pub DevCaps: DWORD,
    pub PrimitiveMiscCaps: DWORD,
    pub RasterCaps: DWORD,
    pub ZCmpCaps: DWORD,
    pub SrcBlendCaps: DWORD,
    pub DestBlendCaps: DWORD,
    pub AlphaCmpCaps: DWORD,
    pub ShadeCaps: DWORD,
    pub TextureCaps: DWORD,
    pub TextureFilterCaps: DWORD,
    pub CubeTextureFilterCaps: DWORD,
    pub VolumeTextureFilterCaps: DWORD,
    pub TextureAddressCaps: DWORD,
    pub VolumeTextureAddressCaps: DWORD,
    pub LineCaps: DWORD,
    pub MaxTextureWidth: DWORD,
    pub MaxTextureHeight: DWORD,
    pub MaxTextureRepeat: DWORD,
    pub MaxTextureAspectRatio: DWORD,
    pub MaxAnisotropy: DWORD,
    pub MaxVertexW: f32,
    pub GuardBandLeft: f32,
    pub GuardBandTop: f32,
    pub GuardBandRight: f32,
    pub GuardBandBottom: f32,
    pub ExtentsAdjust: f32,
    pub StencilCaps: DWORD,
    pub FVFCaps: DWORD,
    pub TextureOpCaps: DWORD,
    pub MaxTextureBlendStages: DWORD,
    pub MaxSimultaneousTextures: DWORD,
    pub VertexProcessingCaps: DWORD,
    pub MaxActiveLights: DWORD,
    pub MaxUserClipPlanes: DWORD,
    pub MaxVertexBlendMatrices: DWORD,
    pub MaxVertexBlendMatrixIndex: DWORD,
    pub MaxPointSize: f32,
    pub MaxPrimitiveCount: DWORD,
    pub MaxVertexIndex: DWORD,
    pub MaxStreams: DWORD,
    pub MaxStreamStride: DWORD,
}

const _: () = assert!(std::mem::size_of::<D3dCaps>() == 0xc0);

impl D3dCaps {
    /// All-zero capabilities, usable in a `static` initializer.
    #[must_use]
    pub const fn zeroed() -> Self {
        Self {
            DeviceType: 0,
            AdapterId: 0,
            Caps: 0,
            Caps2: 0,
            Caps3: 0,
            PresentationIntervals: 0,
            CursorCaps: 0,
            DevCaps: 0,
            PrimitiveMiscCaps: 0,
            RasterCaps: 0,
            ZCmpCaps: 0,
            SrcBlendCaps: 0,
            DestBlendCaps: 0,
            AlphaCmpCaps: 0,
            ShadeCaps: 0,
            TextureCaps: 0,
            TextureFilterCaps: 0,
            CubeTextureFilterCaps: 0,
            VolumeTextureFilterCaps: 0,
            TextureAddressCaps: 0,
            VolumeTextureAddressCaps: 0,
            LineCaps: 0,
            MaxTextureWidth: 0,
            MaxTextureHeight: 0,
            MaxTextureRepeat: 0,
            MaxTextureAspectRatio: 0,
            MaxAnisotropy: 0,
            MaxVertexW: 0.0,
            GuardBandLeft: 0.0,
            GuardBandTop: 0.0,
            GuardBandRight: 0.0,
            GuardBandBottom: 0.0,
            ExtentsAdjust: 0.0,
            StencilCaps: 0,
            FVFCaps: 0,
            TextureOpCaps: 0,
            MaxTextureBlendStages: 0,
            MaxSimultaneousTextures: 0,
            VertexProcessingCaps: 0,
            MaxActiveLights: 0,
            MaxUserClipPlanes: 0,
            MaxVertexBlendMatrices: 0,
            MaxVertexBlendMatrixIndex: 0,
            MaxPointSize: 0.0,
            MaxPrimitiveCount: 0,
            MaxVertexIndex: 0,
            MaxStreams: 0,
            MaxStreamStride: 0,
        }
    }
}

impl Default for D3dCaps {
    fn default() -> Self {
        // A permissive capability set keeps the original fallback branches
        // reachable but does not require real hardware.
        let mut caps = Self::zeroed();
        caps.DeviceType = D3DDEVTYPE_HAL;
        caps.PresentationIntervals = D3DPRESENT_INTERVAL_ONE | D3DPRESENT_INTERVAL_IMMEDIATE;
        caps.TextureOpCaps = D3DTEXOPCAPS_ADD;
        caps
    }
}

/// `D3DPRESENT_PARAMETERS` field order is kept; TODO(port): drive a real device.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
#[expect(non_snake_case, reason = "DirectX SDK field names are kept verbatim")]
pub struct D3dPresentParameters {
    pub BackBufferWidth: UINT,
    pub BackBufferHeight: UINT,
    pub BackBufferFormat: u32,
    pub BackBufferCount: UINT,
    pub MultiSampleType: u32,
    pub MultiSampleQuality: DWORD,
    pub SwapEffect: u32,
    pub hDeviceWindow: HWND,
    pub Windowed: BOOL,
    pub EnableAutoDepthStencil: BOOL,
    pub AutoDepthStencilFormat: u32,
    pub Flags: DWORD,
    pub FullScreen_RefreshRateInHz: UINT,
    pub FullScreen_PresentationInterval: UINT,
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<D3dPresentParameters>() == 0x38);

impl Default for D3dPresentParameters {
    fn default() -> Self {
        Self {
            BackBufferWidth: 0,
            BackBufferHeight: 0,
            BackBufferFormat: 0,
            BackBufferCount: 0,
            MultiSampleType: 0,
            MultiSampleQuality: 0,
            SwapEffect: 0,
            hDeviceWindow: std::ptr::null_mut(),
            Windowed: FALSE,
            EnableAutoDepthStencil: FALSE,
            AutoDepthStencilFormat: 0,
            Flags: 0,
            FullScreen_RefreshRateInHz: 0,
            FullScreen_PresentationInterval: 0,
        }
    }
}

/// TODO(port): `IDirect3DDevice8`. Every method is a no-op except the two
/// result fields, which let tests exercise the original failure branches.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct D3dDeviceShim {
    pub present_result: HRESULT,
    pub test_cooperative_level_result: HRESULT,
    pub reset_result: HRESULT,
    pub viewport: crate::compat::D3DVIEWPORT8,
}

impl Default for D3dDeviceShim {
    fn default() -> Self {
        Self {
            present_result: D3D_OK,
            test_cooperative_level_result: D3D_OK,
            reset_result: D3D_OK,
            viewport: crate::compat::D3DVIEWPORT8 {
                x: 0,
                y: 0,
                width: 640,
                height: 480,
                minZ: 0.0,
                maxZ: 1.0,
            },
        }
    }
}

impl D3dDeviceShim {
    /// TODO(port): `IDirect3DDevice8::ResourceManagerDiscardBytes`.
    pub fn resource_manager_discard_bytes(&mut self, _bytes: DWORD) {}
    /// TODO(port): `IDirect3DDevice8::GetAvailableTextureMem`.
    #[must_use]
    pub fn get_available_texture_mem(&self) -> u32 {
        0
    }
    /// TODO(port): `IDirect3DDevice8::TestCooperativeLevel`.
    #[must_use]
    pub fn test_cooperative_level(&self) -> HRESULT {
        self.test_cooperative_level_result
    }
    /// TODO(port): `IDirect3DDevice8::Present`.
    #[must_use]
    pub fn present(&mut self) -> HRESULT {
        #[cfg(feature = "vulkan")]
        crate::platform::present();
        self.present_result
    }
    /// TODO(port): `IDirect3DDevice8::Reset`.
    #[must_use]
    pub fn reset(&mut self, _params: &D3dPresentParameters) -> HRESULT {
        self.reset_result
    }
    /// TODO(port): `IDirect3DDevice8::GetViewport`.
    pub fn get_viewport(&self, out: &mut crate::compat::D3DVIEWPORT8) {
        *out = self.viewport;
    }
    /// `IDirect3DDevice8::SetViewport`.
    pub fn set_viewport(&mut self, viewport: &crate::compat::D3DVIEWPORT8) {
        self.viewport = *viewport;
        #[cfg(feature = "vulkan")]
        crate::platform::set_viewport(
            viewport.x,
            viewport.y,
            viewport.width,
            viewport.height,
            viewport.minZ,
            viewport.maxZ,
        );
    }
    /// `IDirect3DDevice8::GetDeviceCaps`.
    pub fn get_device_caps(&self, caps: &mut D3dCaps) {
        *caps = D3dCaps::default();
    }
    /// `IDirect3DDevice8::SetTransform`.
    pub fn set_transform(&mut self, _state: u32, _matrix: &crate::compat::D3DXMATRIX) {}
    /// `IDirect3DDevice8::Clear`.
    pub fn clear(
        &mut self,
        _count: DWORD,
        _rects: *const c_void,
        flags: DWORD,
        color: crate::compat::D3DCOLOR,
        _z: f32,
        _stencil: DWORD,
    ) {
        #[cfg(feature = "vulkan")]
        crate::platform::clear(flags, color);
        #[cfg(not(feature = "vulkan"))]
        let _ = (flags, color);
    }
    /// `IDirect3DDevice8::BeginScene`.
    pub fn begin_scene(&mut self) {}
    /// `IDirect3DDevice8::EndScene`.
    pub fn end_scene(&mut self) {}
    /// `IDirect3DDevice8::SetTexture`.
    pub fn set_texture(&mut self, _stage: DWORD, _texture: *mut c_void) {}
    /// `IDirect3DDevice8::SetRenderState`.
    pub fn set_render_state(&mut self, state: u32, value: DWORD) {
        #[cfg(feature = "vulkan")]
        match state {
            D3DRS_FOGENABLE => crate::platform::set_fog(Some(value != 0), None, None, None),
            D3DRS_FOGCOLOR => crate::platform::set_fog(None, Some(value), None, None),
            D3DRS_FOGSTART => {
                crate::platform::set_fog(None, None, Some(f32::from_bits(value)), None)
            }
            D3DRS_FOGEND => crate::platform::set_fog(None, None, None, Some(f32::from_bits(value))),
            D3DRS_ZFUNC => crate::platform::set_z_test(value != D3DCMP_ALWAYS),
            D3DRS_ZWRITEENABLE => crate::platform::set_z_write(value != 0),
            _ => {}
        }
        #[cfg(not(feature = "vulkan"))]
        let _ = (state, value);
    }
    /// TODO(port): `IDirect3DDevice8::SetTextureStageState`.
    pub fn set_texture_stage_state(&mut self, _stage: DWORD, _state: u32, _value: DWORD) {}
    /// `IDirect3DDevice8::SetVertexShader`.
    pub fn set_vertex_shader(&mut self, _shader: u32) {}
    /// `IDirect3DDevice8::DrawPrimitiveUP`.
    pub fn draw_primitive_up(
        &mut self,
        primitive_type: u32,
        count: u32,
        vertices: &[(f32, f32, f32, crate::compat::D3DCOLOR)],
    ) {
        queue_d3d_primitive_up(primitive_type, count, vertices);
    }
}

#[cfg(feature = "vulkan")]
const D3DPT_TRIANGLESTRIP_RAW: u32 = 5;

/// Shared helper used by UI/game/system D3D shims to queue 2D untextured
/// `VertexDiffuseXyzrwh` triangle-strip quads onto the Vulkan/GL renderer.
pub fn queue_d3d_primitive_up(
    primitive_type: u32,
    count: u32,
    vertices: &[(f32, f32, f32, crate::compat::D3DCOLOR)],
) {
    #[cfg(feature = "vulkan")]
    if primitive_type == D3DPT_TRIANGLESTRIP_RAW && count == 2 && vertices.len() >= 4 {
        let quad = [vertices[0], vertices[1], vertices[2], vertices[3]];
        crate::platform::queue_colored_rect_xyzrwh(&quad, false);
    }
    #[cfg(not(feature = "vulkan"))]
    let _ = (primitive_type, count, vertices);
}

thread_local! {
    static FALLBACK_D3D_DEVICE: RefCell<D3dDeviceShim> =
        RefCell::new(D3dDeviceShim::default());
}

/// Applies `f` to the live `D3dDeviceShim` (or a thread-local fallback
/// in asset-less unit tests).
pub fn with_d3d_device<R>(f: impl FnOnce(&mut D3dDeviceShim) -> R) -> R {
    let has_live = crate::system::supervisor::with_supervisor(|s| s.d3d_device.is_some());
    if has_live {
        crate::system::supervisor::with_supervisor(|s| {
            f(s.d3d_device
                .as_deref_mut()
                .expect("checked live d3d_device"))
        })
    } else {
        FALLBACK_D3D_DEVICE.with(|cell| f(&mut cell.borrow_mut()))
    }
}

/// TODO(port): `IDirect3D8`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct D3dInterfaceShim {
    pub create_device_result: HRESULT,
    pub check_device_format_result: HRESULT,
    pub display_format: u32,
}

impl Default for D3dInterfaceShim {
    fn default() -> Self {
        Self {
            create_device_result: D3D_OK,
            check_device_format_result: D3D_OK,
            display_format: D3DFMT_X8R8G8B8,
        }
    }
}

impl D3dInterfaceShim {
    /// TODO(port): `IDirect3D8::GetAdapterDisplayMode`.
    pub fn get_adapter_display_mode(&self, _adapter: UINT, out_format: &mut u32) {
        *out_format = self.display_format;
    }
    /// TODO(port): `IDirect3D8::CreateDevice`.
    pub fn create_device(
        &self,
        _adapter: UINT,
        _device_type: u32,
        _window: HWND,
        _behavior: DWORD,
        _params: &D3dPresentParameters,
        _out: &mut Option<Box<D3dDeviceShim>>,
    ) -> HRESULT {
        self.create_device_result
    }
    /// TODO(port): `IDirect3D8::CheckDeviceFormat`.
    #[must_use]
    pub fn check_device_format(
        &self,
        _adapter: UINT,
        _device_type: u32,
        _adapter_format: u32,
        _usage: DWORD,
        _resource_type: u32,
        _check_format: u32,
    ) -> HRESULT {
        self.check_device_format_result
    }
}

// ---------------------------------------------------------------------------
// DirectInput shims.
// ---------------------------------------------------------------------------

pub const DIRECTINPUT_VERSION: DWORD = 0x0800;
pub const GUID_SYS_KEYBOARD: u32 = 0;
pub const DIPROP_RANGE: u32 = 4;
/// `sizeof(DIPROPHEADER)` (`dwSize`, `dwHeaderSize`, `dwObj`, `dwHow`).
pub const DIPROPHEADER_SIZE: DWORD = 16;
pub const DIPH_BYID: DWORD = 2;
pub const DI8DEVCLASS_GAMECTRL: u32 = 4;
pub const DIEDFL_ATTACHEDONLY: DWORD = 1;
pub const DIDFT_AXIS: DWORD = 0x0000_0003;
pub const DIDFT_ALL: DWORD = 0;
pub const DISCL_NONEXCLUSIVE: DWORD = 0x0000_0002;
pub const DISCL_FOREGROUND: DWORD = 0x0000_0004;
pub const DISCL_NOWINKEY: DWORD = 0x0000_0010;
pub const DISCL_EXCLUSIVE: DWORD = 0x0000_0001;

/// `DIDEVCAPS` from the DirectInput 8 SDK (15 DWORD fields).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
#[expect(
    non_snake_case,
    reason = "DirectInput SDK field names are kept verbatim"
)]
pub struct DidevCaps {
    pub dwSize: DWORD,
    pub dwFlags: DWORD,
    pub dwDevType: DWORD,
    pub dwAxes: DWORD,
    pub dwButtons: DWORD,
    pub dwPOV: DWORD,
    pub dwMinPollInterval: DWORD,
    pub dwMaxPollInterval: DWORD,
    pub dwReserved1: DWORD,
    pub dwReserved2: DWORD,
    pub dwFFSamplePeriod: DWORD,
    pub dwFFMinTimeResolution: DWORD,
    pub dwFirmwareRevision: DWORD,
    pub dwHardwareRevision: DWORD,
    pub dwFFDriverVersion: DWORD,
}

const _: () = assert!(std::mem::size_of::<DidevCaps>() == 0x3c);

/// `DIPROPRANGE`/`DIPROPHEADER` subset used by the axis-range callback.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
#[expect(
    non_snake_case,
    reason = "DirectInput SDK field names are kept verbatim"
)]
pub struct DipropRange {
    pub dwSize: DWORD,
    pub dwHeaderSize: DWORD,
    pub dwObj: DWORD,
    pub dwHow: DWORD,
    pub lMin: i32,
    pub lMax: i32,
}

impl DipropRange {
    /// `DIPROPRANGE` for an axis object, as filled by
    /// `EnumGameControllerObjectsCallback` (`-1000..1000`).
    #[must_use]
    pub fn for_axis(object_type: DWORD) -> Self {
        Self {
            dwSize: std::mem::size_of::<Self>() as DWORD,
            dwHeaderSize: DIPROPHEADER_SIZE,
            dwObj: object_type,
            dwHow: DIPH_BYID,
            lMin: -1000,
            lMax: 1000,
        }
    }
}

/// TODO(port): `IDirectInput8`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DinputShim {
    pub create_device_result: HRESULT,
    pub enum_devices_result: HRESULT,
}

impl Default for DinputShim {
    fn default() -> Self {
        Self {
            create_device_result: D3D_OK,
            enum_devices_result: D3D_OK,
        }
    }
}

impl DinputShim {
    /// TODO(port): `IDirectInput8::CreateDevice`.
    pub fn create_device(
        &self,
        _guid: u32,
        out: &mut Option<Box<DinputDeviceShim>>,
        _unused: *mut c_void,
    ) -> HRESULT {
        if crate::compat::succeeded(self.create_device_result) {
            *out = Some(Box::new(DinputDeviceShim::default()));
        }
        self.create_device_result
    }
    /// TODO(port): `IDirectInput8::EnumDevices`. No attached pad is reported.
    pub fn enum_devices(
        &self,
        _device_class: u32,
        _callback: usize,
        _context: *mut c_void,
        _flags: DWORD,
    ) -> HRESULT {
        self.enum_devices_result
    }
}

/// TODO(port): `IDirectInputDevice8`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DinputDeviceShim {
    pub set_data_format_result: HRESULT,
    pub set_cooperative_level_result: HRESULT,
    pub acquire_result: HRESULT,
}

impl Default for DinputDeviceShim {
    fn default() -> Self {
        Self {
            set_data_format_result: D3D_OK,
            set_cooperative_level_result: D3D_OK,
            acquire_result: D3D_OK,
        }
    }
}

impl DinputDeviceShim {
    /// TODO(port): `IDirectInputDevice8::SetDataFormat`.
    pub fn set_data_format(&self, _format: *const c_void) -> HRESULT {
        self.set_data_format_result
    }
    /// TODO(port): `IDirectInputDevice8::SetCooperativeLevel`.
    pub fn set_cooperative_level(&self, _window: HWND, _level: DWORD) -> HRESULT {
        self.set_cooperative_level_result
    }
    /// TODO(port): `IDirectInputDevice8::Acquire`.
    pub fn acquire(&self) -> HRESULT {
        self.acquire_result
    }
    /// TODO(port): `IDirectInputDevice8::Unacquire`.
    pub fn unacquire(&self) {}
    /// TODO(port): `IDirectInputDevice8::GetCapabilities`.
    pub fn get_capabilities(&self, caps: &mut DidevCaps) {
        caps.dwSize = std::mem::size_of::<DidevCaps>() as DWORD;
    }
    /// TODO(port): `IDirectInputDevice8::EnumObjects`.
    pub fn enum_objects(&self, _callback: usize, _context: *mut c_void, _scope: DWORD) -> HRESULT {
        D3D_OK
    }
    /// TODO(port): `IDirectInputDevice8::SetProperty` (axis range).
    pub fn set_property(&self, _property: u32, _range: *const DipropRange) -> HRESULT {
        D3D_OK
    }
}

/// TODO(port): `DirectInput8Create`.
#[must_use]
pub fn direct_input8_create(
    _instance: HINSTANCE,
    _version: DWORD,
    _iid: *const c_void,
    out: &mut Option<Box<DinputShim>>,
    _unused: *mut c_void,
) -> HRESULT {
    *out = Some(Box::new(DinputShim::default()));
    D3D_OK
}

/// TODO(port): `GetWindowLong(hwnd, GWL_HINSTANCE)`.
#[must_use]
pub fn get_window_long(_window: HWND, _index: i32) -> isize {
    0
}

// ---------------------------------------------------------------------------
// Win32 / multimedia no-op shims. Values are deterministic so tests can drive
// the original frame loop without a display or a timer.
// ---------------------------------------------------------------------------

static MONOTONIC_START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

thread_local! {
    static WIN32_TIME: Cell<Option<DWORD>> = const { Cell::new(None) };
    static WIN32_LAST_ERROR: Cell<DWORD> = const { Cell::new(0) };
    static WIN32_MUTEX: Cell<Option<HANDLE>> = const { Cell::new(None) };
    static D3D_IFACE: Cell<Option<D3dInterfaceShim>> = const { Cell::new(None) };
    static CONTROLLER_INPUT: Cell<u16> = const { Cell::new(0) };
}

/// Keeps the singleton-instance abstract Unix socket alive for the process.
#[cfg(target_os = "linux")]
static INSTANCE_LOCK: std::sync::Mutex<Option<std::os::unix::net::UnixListener>> =
    std::sync::Mutex::new(None);

static DUMMY_MUTEX: u8 = 0;
static DUMMY_WINDOW: u8 = 0;

/// Monotonic millisecond clock (`timeGetTime`), with an optional test override.
#[must_use]
pub fn time_get_time() -> DWORD {
    if let Some(overridden) = WIN32_TIME.with(|c| c.get()) {
        return overridden;
    }
    // Offset by 1000ms so `startup_time_before_menu_music > 0` matches Win32.
    1000u32.wrapping_add(
        MONOTONIC_START
            .get_or_init(std::time::Instant::now)
            .elapsed()
            .as_millis() as DWORD,
    )
}
/// Sets the fake millisecond clock used by [`time_get_time`].
pub fn set_time_get_time(value: DWORD) {
    WIN32_TIME.with(|c| c.set(Some(value)));
}
/// TODO(port): `timeBeginPeriod`.
pub fn time_begin_period(_period: UINT) {}
/// TODO(port): `timeEndPeriod`.
pub fn time_end_period(_period: UINT) {}

/// TODO(port): `GetLastError`.
#[must_use]
pub fn get_last_error() -> DWORD {
    WIN32_LAST_ERROR.with(|c| c.get())
}
/// Sets the fake value returned by [`get_last_error`].
pub fn set_last_error(value: DWORD) {
    WIN32_LAST_ERROR.with(|c| c.set(value));
}

/// `CreateMutex`: uses a process-wide abstract Unix socket on Linux so a
/// second instance detects `ERROR_ALREADY_EXISTS` without filesystem residue.
#[must_use]
pub fn create_mutex(
    _attributes: *const c_void,
    _initial_owner: BOOL,
    _name: *const c_char,
) -> HANDLE {
    WIN32_LAST_ERROR.with(|c| c.set(0));
    if let Some(handle) = WIN32_MUTEX.with(|c| c.get()) {
        return handle;
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::linux::net::SocketAddrExt;
        use std::os::unix::net::{SocketAddr, UnixListener};
        const ERROR_ALREADY_EXISTS: DWORD = 183;
        let mut guard = match INSTANCE_LOCK.lock() {
            Ok(guard) => guard,
            Err(_) => return std::ptr::null_mut(),
        };
        if guard.is_some() {
            set_last_error(ERROR_ALREADY_EXISTS);
            return &DUMMY_MUTEX as *const u8 as HANDLE;
        }
        let addr = match SocketAddr::from_abstract_name(b"Touhou Koumakyou App") {
            Ok(addr) => addr,
            Err(_) => return std::ptr::null_mut(),
        };
        match UnixListener::bind_addr(&addr) {
            Ok(listener) => {
                *guard = Some(listener);
                &DUMMY_MUTEX as *const u8 as HANDLE
            }
            Err(err) if err.kind() == std::io::ErrorKind::AddrInUse => {
                set_last_error(ERROR_ALREADY_EXISTS);
                &DUMMY_MUTEX as *const u8 as HANDLE
            }
            Err(_) => std::ptr::null_mut(),
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        &DUMMY_MUTEX as *const u8 as HANDLE
    }
}
/// Overrides the handle returned by [`create_mutex`]; null simulates failure.
pub fn set_mutex_handle(handle: HANDLE) {
    WIN32_MUTEX.with(|c| c.set(Some(handle)));
}

/// TODO(port): `SystemParametersInfo`.
pub fn system_parameters_info(
    _action: UINT,
    _param: UINT,
    _value: *mut c_void,
    _update: UINT,
) -> BOOL {
    TRUE
}
/// TODO(port): `PeekMessage`. No messages are queued in this translation.
#[must_use]
pub fn peek_message(
    _msg: *mut MSG,
    _window: HWND,
    _filter_min: UINT,
    _filter_max: UINT,
    _remove: UINT,
) -> BOOL {
    FALSE
}
/// TODO(port): `TranslateMessage`.
pub fn translate_message(_msg: *const MSG) {}
/// TODO(port): `DispatchMessage`.
pub fn dispatch_message(_msg: *const MSG) -> LRESULT {
    0
}
/// TODO(port): `ShowCursor`.
#[must_use]
pub fn show_cursor(_show: BOOL) -> i32 {
    0
}
/// TODO(port): `SetCursor`.
pub fn set_cursor(_cursor: HANDLE) -> HANDLE {
    std::ptr::null_mut()
}
/// TODO(port): `LoadCursor`.
#[must_use]
pub fn load_cursor(_instance: HINSTANCE, _name: usize) -> HANDLE {
    std::ptr::null_mut()
}
/// TODO(port): `GetStockObject`.
#[must_use]
pub fn get_stock_object(_object: i32) -> HANDLE {
    std::ptr::null_mut()
}
/// `WNDCLASS` field order (0x28 bytes on 32-bit Win32).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
#[expect(non_snake_case, reason = "Win32 SDK field names are kept verbatim")]
pub struct WndClass {
    pub style: UINT,
    pub lpfnWndProc: usize,
    pub cbClsExtra: i32,
    pub cbWndExtra: i32,
    pub hInstance: HINSTANCE,
    pub hIcon: HANDLE,
    pub hCursor: HANDLE,
    pub hbrBackground: HANDLE,
    pub lpszMenuName: *const c_char,
    pub lpszClassName: *const c_char,
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<WndClass>() == 0x28);

/// TODO(port): `RegisterClass`.
#[must_use]
pub fn register_class(_class: *const WndClass) -> u16 {
    0
}
/// TODO(port): `CreateWindow`; returns a stable dummy handle.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn create_window(
    _class: *const c_char,
    _title: *const c_char,
    _style: DWORD,
    _x: i32,
    _y: i32,
    _width: i32,
    _height: i32,
    _parent: HWND,
    _menu: HANDLE,
    _instance: HINSTANCE,
    _param: *mut c_void,
) -> HWND {
    &DUMMY_WINDOW as *const u8 as HWND
}
/// TODO(port): `ShowWindow`.
pub fn show_window(_window: HWND, _command: i32) -> BOOL {
    FALSE
}
/// TODO(port): `MoveWindow`.
pub fn move_window(_window: HWND, _x: i32, _y: i32, _w: i32, _h: i32, _repaint: BOOL) -> BOOL {
    FALSE
}
/// TODO(port): `DestroyWindow`.
pub fn destroy_window(_window: HWND) -> BOOL {
    FALSE
}
/// TODO(port): `GetSystemMetrics`.
#[must_use]
pub fn get_system_metrics(_index: i32) -> i32 {
    0
}

/// TODO(port): `Direct3DCreate8`. Returns a dummy interface by default.
#[must_use]
pub fn direct3d_create8(_version: UINT) -> Option<Box<D3dInterfaceShim>> {
    Some(Box::new(
        D3D_IFACE.with(|c| c.get().unwrap_or_default()),
    ))
}
/// Overrides the interface returned by [`direct3d_create8`].
pub fn set_d3d_interface(iface: Option<D3dInterfaceShim>) {
    D3D_IFACE.with(|c| c.set(iface));
}

/// Reads live Wayland keyboard bits OR'd with plug-and-play Linux gamepad
/// bits (or the test override when set via [`set_controller_input`]).
#[must_use]
pub fn controller_get_input() -> u16 {
    let overridden = CONTROLLER_INPUT.with(|c| c.get());
    if overridden != 0 {
        return overridden;
    }
    let mut bits = 0u16;
    #[cfg(feature = "vulkan")]
    if crate::platform::is_initialized() {
        bits |= crate::platform::raw_input_bits();
    }
    let (pad_x, pad_y) = super::supervisor::with_supervisor(|s| (s.cfg.pad_x_axis, s.cfg.pad_y_axis));
    bits |= super::controller::poll_input_bits(controller_mapping(), pad_x, pad_y);
    bits
}
/// Sets the fake button mask returned by [`controller_get_input`].
pub fn set_controller_input(value: u16) {
    CONTROLLER_INPUT.with(|c| c.set(value));
}
/// Returns the live 32-button state array (`0x80` when pressed) from connected
/// Linux gamepads, matching `Controller::GetControllerState`.
#[must_use]
pub fn controller_get_state() -> [u8; 32] {
    super::controller::poll_raw_button_state()
}
/// Returns the button count of the connected Linux gamepad (`0` if none),
/// matching `Controller::GetJoystickCaps`.
#[must_use]
pub fn controller_get_joystick_caps() -> u16 {
    super::controller::joystick_caps()
}
/// `Controller::ResetKeyboard`.
pub fn controller_reset_keyboard() {}

// ---------------------------------------------------------------------------
// Game objects whose modules are not reachable from `src/lib.rs` yet.
// ---------------------------------------------------------------------------

/// Bridge to the real `MidiOutput` in `crate::sound::midi_output`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct MidiOutputShim {
    pub last_file_idx: u32,
    pub fade_out_ms: f32,
}

impl MidiOutputShim {
    pub fn read_file_data(&mut self, idx: u32, path: &str) {
        self.last_file_idx = idx;
        let _ = crate::sound::midi_output::with_midi_output_or_init(|m| {
            m.ReadFileData(idx as usize, path)
        });
    }
    pub fn play_file(&mut self, idx: i32) {
        self.last_file_idx = idx as u32;
        if idx >= 0 {
            let _ = crate::sound::midi_output::with_midi_output_or_init(|m| {
                m.PlayFile(idx as usize)
            });
        }
    }
    pub fn load_and_play(&mut self, path: &str) {
        let _ = crate::sound::midi_output::with_midi_output_or_init(|m| m.LoadAndPlay(path));
    }
    pub fn stop_playback(&mut self) {
        let _ = crate::sound::midi_output::with_midi_output_or_init(|m| m.StopPlayback());
    }
    pub fn set_fade_out(&mut self, ms: f32) {
        self.fade_out_ms = ms;
        let _ = crate::sound::midi_output::with_midi_output_or_init(|m| {
            m.SetFadeOut(ms.max(0.0) as u32)
        });
    }
    pub fn unprepare_header(&mut self, header: LPARAM) {
        if let Ok(slot) = usize::try_from(header) {
            let _ =
                crate::sound::midi_output::with_midi_output_or_init(|m| m.UnprepareHeader(slot));
        }
    }
}

/// TODO(port): `SoundPlayer` from `SoundPlayer.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SoundPlayerShim {
    pub last_sound_id: i32,
    pub wav_loaded: BOOL,
    pub pos_loaded: BOOL,
    pub bgm_fade_seconds: f32,
}

impl SoundPlayerShim {
    pub fn update_fades(&mut self) {
        crate::sound::sound_player::with_sound_player(|p| p.UpdateFades());
    }
    pub fn init_sound_buffers(&mut self) {
        let _ = crate::sound::sound_player::with_sound_player(|p| p.InitSoundBuffers());
    }
    pub fn initialize_dsound(&mut self, window: HWND) {
        let _ = crate::sound::sound_player::with_sound_player(|p| p.InitializeDSound(window));
    }
    pub fn release(&mut self) {
        let _ = crate::sound::sound_player::with_sound_player(|p| p.Release());
    }
    pub fn load_wav(&mut self, path: &str) -> BOOL {
        let res = crate::sound::sound_player::with_sound_player(|p| p.LoadWav(path));
        self.wav_loaded = if res.is_success() { TRUE } else { FALSE };
        self.wav_loaded
    }
    pub fn load_pos(&mut self, path: &str) -> i32 {
        let res = crate::sound::sound_player::with_sound_player(|p| p.LoadPos(path));
        self.pos_loaded = if res.is_success() { TRUE } else { FALSE };
        res as i32
    }
    pub fn play_bgm(&mut self, is_looping: BOOL) {
        let _ = crate::sound::sound_player::with_sound_player(|p| p.PlayBGM(is_looping));
    }
    pub fn stop_bgm(&mut self) {
        crate::sound::sound_player::with_sound_player(|p| p.StopBGM());
    }
    pub fn fade_out(&mut self, seconds: f32) {
        self.bgm_fade_seconds = seconds;
        crate::sound::sound_player::with_sound_player(|p| p.FadeOut(seconds));
    }
    pub fn play_sound_id(&mut self, id: i32) {
        self.last_sound_id = id;
        crate::sound::sound_player::with_sound_player(|p| p.PlaySoundId(id, 0));
    }
    pub fn play_sounds(&mut self) {
        crate::sound::sound_player::with_sound_player(|p| p.PlaySounds());
    }
}

/// Bridge to the real `AnmManager` in `crate::spriteengine`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct AnmManagerShim {
    pub last_anm: i32,
}

impl AnmManagerShim {
    pub fn clear_vertex_shader(&mut self) {
        crate::spriteengine::anm_manager(|m| m.clear_vertex_shader());
    }
    pub fn clear_sprite(&mut self) {
        crate::spriteengine::anm_manager(|m| m.clear_sprite());
    }
    pub fn clear_texture(&mut self) {
        crate::spriteengine::anm_manager(|m| m.clear_texture());
    }
    pub fn clear_color_op(&mut self) {
        crate::spriteengine::anm_manager(|m| m.clear_color_op());
    }
    pub fn clear_blend_mode(&mut self) {
        crate::spriteengine::anm_manager(|m| m.clear_blend_mode());
    }
    pub fn clear_z_write(&mut self) {
        crate::spriteengine::anm_manager(|m| m.clear_z_write());
    }
    pub fn setup_vertex_buffer(&mut self) {
        crate::spriteengine::anm_manager(|m| m.setup_vertex_buffer());
    }
    pub fn release_vertex_buffer(&mut self) {
        crate::spriteengine::anm_manager(|m| m.release_vertex_buffer());
    }
    pub fn release_current_surfaces(&mut self) {
        crate::spriteengine::anm_manager(|m| m.release_current_surfaces());
    }
    pub fn back_buffer_effects(&mut self) {
        crate::spriteengine::anm_manager(|m| m.back_buffer_effects());
    }
    pub fn load_anm(&mut self, idx: i32, path: &str, offset: i32) -> ZunResult {
        self.last_anm = idx;
        crate::spriteengine::anm_manager(|m| m.load_anm(idx, path, offset))
    }
    pub fn unload_anm(&mut self, idx: i32) {
        crate::spriteengine::anm_manager(|m| m.unload_anm(idx));
    }
    pub fn load_surface(&mut self, surface: i32, path: &str) -> ZunResult {
        crate::spriteengine::anm_manager(|m| m.load_surface(surface, path))
    }
    pub fn unload_surface(&mut self, surface: i32) {
        crate::spriteengine::anm_manager(|m| m.unload_surface(surface));
    }
    pub fn copy_surface_to_back_buffer(
        &mut self,
        file: i32,
        src_x: i32,
        src_y: i32,
        dst_x: i32,
        dst_y: i32,
    ) {
        crate::spriteengine::anm_manager(|m| {
            m.copy_surface_to_back_buffer(file, src_x, src_y, dst_x, dst_y)
        });
    }
}

/// TODO(port): `Player` from `Player.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct PlayerShim {
    pub unused: u8,
}
/// TODO(port): `BulletManager` from `BulletManager.hpp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct BulletManagerShim {
    pub unused: u8,
}
/// TODO(port): `Gui` from `Gui.hpp` (the real port lives in `crate::ui::gui`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GuiShim {
    pub unused: u8,
}
/// Bridge to the real `Stage` in `crate::player::stage`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct StageShim {
    pub sky_fog_color: crate::compat::D3DCOLOR,
    pub sky_needs_setup: BOOL,
    pub song_paths: [&'static str; 8],
}

impl Default for StageShim {
    fn default() -> Self {
        Self {
            sky_fog_color: crate::core::COLOR_BLACK,
            sky_needs_setup: FALSE,
            song_paths: ["", "", "", "", "", "", "", ""],
        }
    }
}
thread_local! {
    static ANM_MANAGER: std::cell::RefCell<AnmManagerShim> =
        std::cell::RefCell::new(AnmManagerShim::default());
    static SOUND_PLAYER: std::cell::RefCell<SoundPlayerShim> =
        std::cell::RefCell::new(SoundPlayerShim::default());
    static MIDI_OUTPUT: std::cell::RefCell<MidiOutputShim> =
        std::cell::RefCell::new(MidiOutputShim::default());
    static STAGE: std::cell::RefCell<StageShim> = std::cell::RefCell::new(StageShim::default());
}

pub fn anm_manager<R>(f: impl FnOnce(&mut AnmManagerShim) -> R) -> R {
    ANM_MANAGER.with(|cell| f(&mut cell.borrow_mut()))
}
pub fn sound_player<R>(f: impl FnOnce(&mut SoundPlayerShim) -> R) -> R {
    SOUND_PLAYER.with(|cell| f(&mut cell.borrow_mut()))
}
pub fn midi_output<R>(f: impl FnOnce(&mut MidiOutputShim) -> R) -> R {
    MIDI_OUTPUT.with(|cell| f(&mut cell.borrow_mut()))
}
pub fn stage<R>(f: impl FnOnce(&mut StageShim) -> R) -> R {
    let (sky_fog_color, sky_needs_setup) =
        crate::player::stage::with_stage(|real| (real.sky.fog_color, real.sky_needs_setup as BOOL));
    let (result, new_sky_needs_setup) = STAGE.with(|cell| {
        let mut shim = cell.borrow_mut();
        shim.sky_fog_color = sky_fog_color;
        shim.sky_needs_setup = sky_needs_setup;
        let result = f(&mut shim);
        (result, (shim.sky_needs_setup != FALSE) as i8)
    });
    crate::player::stage::with_stage(|real| {
        real.sky_needs_setup = new_sky_needs_setup;
    });
    result
}

/// Reads `std_file->songPaths[idx]` from the live `Stage`.
#[must_use]
pub fn stage_song_path(idx: usize) -> String {
    crate::player::stage::with_stage(|stg| {
        let Some(header) = stg.std_header() else {
            return String::new();
        };
        let Some(bytes) = header.song_paths.get(idx) else {
            return String::new();
        };
        let len = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        String::from_utf8_lossy(&bytes[..len]).into_owned()
    })
}
/// Delegates to the real `EclManager` in `src/combat/ecl_manager.rs` so the
/// stage's enemy scripts and the enemy manager share one loaded ECL file.
pub fn ecl_manager<R>(f: impl FnOnce(&mut crate::combat::ecl_manager::EclManager) -> R) -> R {
    crate::combat::ecl_manager::ecl_manager(f)
}

// ---------------------------------------------------------------------------
// Chain-registration shims. The modules that own these managers are either
// already available through `lib.rs` (delegated to below) or still being
// ported (inert stand-ins, marked TODO(port)).
// ---------------------------------------------------------------------------

/// Delegates to `MainMenu_RegisterChain` in `src/screens/main_menu.rs`.
pub fn main_menu_register_chain(from_replay: BOOL) -> ZunResult {
    crate::screens::main_menu::main_menu_register_chain(from_replay)
}
/// Delegates to `ResultScreen_RegisterChain` in `src/screens/result_screen.rs`.
pub fn result_screen_register_chain(from_game: bool) -> ZunResult {
    crate::screens::result_screen::result_screen_register_chain(from_game as BOOL)
}
/// Delegates to `Ending_RegisterChain` in `src/screens/ending.rs`.
pub fn ending_register_chain() -> ZunResult {
    crate::screens::ending::ending_register_chain()
}
/// Delegates to `Stage_RegisterChain` in `src/player/stage.rs`.
pub fn stage_register_chain(stage: i32) -> ZunResult {
    crate::player::stage::Stage_RegisterChain(stage as u32)
}
/// Delegates to `Stage_CutChain` in `src/player/stage.rs`.
pub fn stage_cut_chain() {
    crate::player::stage::Stage_CutChain();
}
/// Delegates to `Player_RegisterChain` in `src/player/player.rs`.
pub fn player_register_chain(unk: u8) -> ZunResult {
    crate::player::player::Player_RegisterChain(unk)
}
/// Delegates to `Player_CutChain` in `src/player/player.rs`.
pub fn player_cut_chain() {
    crate::player::player::Player_CutChain();
}
/// Delegates to `BulletManager_RegisterChain` in `src/combat/bullet.rs`.
///
/// The C string must stay alive only for the duration of this call: the
/// bullet manager stores the raw pointer but never dereferences it after
/// registration (its `added_callback` runs synchronously here).
pub fn bullet_manager_register_chain(anm_path: &str) -> ZunResult {
    let path = to_c_string(anm_path).unwrap_or_default();
    crate::combat::bullet::register_chain(path.as_ptr())
}
/// Delegates to `BulletManager_CutChain` in `src/combat/bullet.rs`.
pub fn bullet_manager_cut_chain() {
    crate::combat::bullet::cut_chain();
}
/// Delegates to `EnemyManager_RegisterChain` in `src/combat/enemy_manager.rs`.
///
/// The two paths are dereferenced only by the synchronous `added_callback`
/// invoked from inside `register_chain`, so the `CString`s only need to live
/// for the duration of this call.
pub fn enemy_manager_register_chain(anm1: Option<&str>, anm2: Option<&str>) -> ZunResult {
    crate::combat::enemy_manager::register_chain(anm1, anm2)
}
/// Delegates to `EnemyManager_CutChain` in `src/combat/enemy_manager.rs`.
pub fn enemy_manager_cut_chain() {
    crate::combat::enemy_manager::cut_chain();
}
/// Delegates to `TextHelper_CreateTextBuffer` in `src/sound/text_helper.rs`.
pub fn text_helper_create_text_buffer() {
    crate::sound::text_helper::TextHelper_CreateTextBuffer();
}
/// Delegates to `TextHelper_ReleaseTextBuffer` in `src/sound/text_helper.rs`.
pub fn text_helper_release_text_buffer() {
    crate::sound::text_helper::TextHelper_ReleaseTextBuffer();
}

pub fn ascii_manager_register_chain() -> ZunResult {
    crate::ui::ascii_manager::ascii_manager_register_chain()
}
pub fn ascii_manager_cut_chain() {
    crate::ui::ascii_manager::ascii_manager_cut_chain();
}
pub fn gui_register_chain() -> ZunResult {
    crate::ui::gui::gui_register_chain()
}
pub fn gui_cut_chain() {
    crate::ui::gui::gui_cut_chain();
}
pub fn music_room_register_chain() -> ZunResult {
    crate::game::music_room::music_room_register_chain()
}
pub fn effect_manager_register_chain() -> ZunResult {
    crate::game::effect_manager::effect_manager_register_chain()
}
pub fn effect_manager_cut_chain() {
    crate::game::effect_manager::effect_manager_cut_chain();
}
pub fn screen_effect_set_viewport(color: crate::compat::D3DCOLOR) {
    crate::game::screen_effect::screen_effect_set_viewport(color);
}
pub fn screen_effect_fade_out(duration: u32, color: crate::compat::D3DCOLOR) {
    let _ = crate::game::screen_effect::screen_effect_fade_out(duration, color);
}
pub fn replay_register_chain(mode: i32, path: &str) -> ZunResult {
    crate::replay::register_chain(mode, path)
}
pub fn save_replay(path: &str, name: &[u8]) {
    crate::replay::save_replay(path, name);
}

// ---------------------------------------------------------------------------
// Small C-string helpers.
// ---------------------------------------------------------------------------

/// Copies `src` into a fixed `char[N]`, NUL-terminating it (unbounded `strcpy`
/// in the original is capped here so hostile input cannot overflow).
pub fn copy_c_string<const N: usize>(dst: &mut [c_char; N], src: &str) {
    let bytes = src.as_bytes();
    let limit = bytes.len().min(N.saturating_sub(1));
    for (slot, byte) in dst[..limit].iter_mut().zip(bytes[..limit].iter()) {
        *slot = *byte as c_char;
    }
    for slot in dst[limit..].iter_mut() {
        *slot = 0;
    }
}

/// Compares a fixed `char[N]` against a UTF-8 string, matching `strcmp == 0`.
#[must_use]
pub fn c_string_eq<const N: usize>(buf: &[c_char; N], src: &str) -> bool {
    let len = buf.iter().position(|&b| b == 0).unwrap_or(N);
    let src_bytes = src.as_bytes();
    len == src_bytes.len()
        && buf[..len]
            .iter()
            .zip(src_bytes.iter())
            .all(|(&a, &b)| a as u8 == b)
}

/// Converts a Rust string to an owned C string; `None` when it contains NUL.
#[must_use]
pub fn to_c_string(src: &str) -> Option<CString> {
    CString::new(src).ok()
}

/// `strrchr(path, '.')` style extension replacement. Returns `(wav, pos)`.
#[must_use]
pub fn audio_paths(path: &str) -> (String, String) {
    let stem = match path.rfind('.') {
        Some(idx) => &path[..idx],
        None => path,
    };
    (format!("{stem}.wav"), format!("{stem}.pos"))
}

// ---------------------------------------------------------------------------
// Controller mapping global (`g_ControllerMapping`).
// ---------------------------------------------------------------------------

thread_local! {
    static G_CONTROLLER_MAPPING: Cell<crate::core::ControllerMapping> =
        const { Cell::new(super::controller::default_xbox_mapping()) };
}

#[must_use]
pub fn controller_mapping() -> crate::core::ControllerMapping {
    G_CONTROLLER_MAPPING.with(Cell::get)
}

pub fn set_controller_mapping(mapping: crate::core::ControllerMapping) {
    G_CONTROLLER_MAPPING.with(|c| c.set(mapping));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_game_title_matches_required_unicode() {
        let title = crate::GAME_TITLE;
        assert_eq!(
            title,
            "東方紅魔郷　～ the Embodiment of Scarlet Devil."
        );
        let chars: Vec<char> = title.chars().collect();
        assert_eq!(chars[5], '　');
        assert_eq!(chars[6], '\u{FF5E}');
        assert_eq!(chars[7], ' ');
        assert!(title.ends_with('.'));
        assert_eq!(WINDOW_TITLE, title);
    }

    #[test]
    fn d3d_constants_and_layouts() {
        assert_eq!(std::mem::size_of::<D3dCaps>(), 0xc0);
        #[cfg(target_pointer_width = "32")]
        assert_eq!(std::mem::size_of::<D3dPresentParameters>(), 0x38);
        #[cfg(target_pointer_width = "64")]
        assert_eq!(std::mem::size_of::<D3dPresentParameters>(), 0x40);
        assert_eq!(std::mem::size_of::<DidevCaps>(), 0x3c);
        assert_eq!(D3DFMT_R5G6B5, 23);
        assert_eq!(D3DSWAPEFFECT_FLIP, 2);
        assert_eq!(D3DCLEAR_ZBUFFER, 2);
        assert_eq!(D3DCMP_GREATEREQUAL, 7);
        assert_eq!(D3DFOG_LINEAR, 3);
        assert_eq!(D3DTSS_MIPFILTER, 18);
        assert_eq!(D3DTSS_MAGFILTER, 16);
        assert_eq!(D3DTSS_MINFILTER, 17);
        assert_eq!(D3DTSS_ADDRESSU, 13);
        assert_eq!(D3DTSS_ADDRESSV, 14);
        assert_eq!(D3DTSS_ADDRESSW, 25);
        assert_eq!(D3DTA_DIFFUSE, 0);
        assert_eq!(D3DTA_TFACTOR, 3);
        assert_eq!(D3DTEXF_LINEAR, 2);
        assert_eq!(DIPH_BYID, 2);
        assert_eq!(DIEDFL_ATTACHEDONLY, 1);
        assert_eq!(DIDFT_AXIS, 3);
        assert_eq!(DIDFT_ALL, 0);
        assert_eq!(DI8DEVCLASS_GAMECTRL, 4);
        assert_eq!(DIPROP_RANGE, 4);
        assert_eq!(DIPROPHEADER_SIZE, 16);
        let range = DipropRange::for_axis(0x0000_0101);
        assert_eq!(range.dwSize, std::mem::size_of::<DipropRange>() as DWORD);
        assert_eq!(range.dwHeaderSize, 16);
        assert_eq!(range.dwObj, 0x0000_0101);
        assert_eq!(range.dwHow, DIPH_BYID);
        assert_eq!((range.lMin, range.lMax), (-1000, 1000));
        assert_eq!(crate::compat::SPI_GETSCREENSAVEACTIVE, 0x10);
        assert_eq!(crate::compat::SPI_GETLOWPOWERACTIVE, 0x53);
        assert_eq!(crate::compat::SPI_GETPOWEROFFACTIVE, 0x54);
        assert_eq!(crate::compat::SPI_SETSCREENSAVEACTIVE, 0x11);
        assert_eq!(crate::compat::SPI_SETLOWPOWERACTIVE, 0x55);
        assert_eq!(crate::compat::SPI_SETPOWEROFFACTIVE, 0x56);
        assert_eq!(std::mem::offset_of!(DipropRange, dwObj), 8);
        assert_eq!(std::mem::offset_of!(DipropRange, dwHow), 12);
        const _: () = assert!(D3D_OK == 0);
        const _: () = assert!(D3DERR_DEVICENOTRESET < 0);
    }

    #[test]
    fn chain_elem_is_empty() {
        let elem = empty_chain_elem();
        assert!(elem.prev.is_null());
        assert!(elem.next.is_null());
        assert!(elem.callback.is_none());
    }

    #[test]
    fn c_string_helpers() {
        let mut buffer = [0 as c_char; 32];
        copy_c_string(&mut buffer, "data/title.anm");
        assert!(c_string_eq(&buffer, "data/title.anm"));
        assert!(!c_string_eq(&buffer, "data/other.anm"));
        copy_c_string(&mut buffer, &"x".repeat(64));
        assert_eq!(buffer[31], 0);
        assert!(to_c_string("ok\0bad").is_none());
    }

    #[test]
    fn audio_extension_replacement() {
        assert_eq!(
            audio_paths("bgm/th06_01.mid"),
            ("bgm/th06_01.wav".into(), "bgm/th06_01.pos".into())
        );
        assert_eq!(
            audio_paths("bgm/song"),
            ("bgm/song.wav".into(), "bgm/song.pos".into())
        );
    }

    #[test]
    fn device_shim_failure_branch_is_driveable() {
        let mut device = D3dDeviceShim::default();
        assert_eq!(device.present(), D3D_OK);
        device.present_result = -1;
        assert!(crate::compat::failed(device.present()));
        device.test_cooperative_level_result = D3DERR_DEVICENOTRESET;
        assert_eq!(device.test_cooperative_level(), D3DERR_DEVICENOTRESET);
    }
}
