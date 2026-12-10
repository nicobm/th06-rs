#![allow(non_snake_case)]
//! `TextHelper.hpp` / `TextHelper.cpp` — the GDI text-to-texture helper.
//!
//! GDI and D3D device calls go through the inert objects in [`super::shims`].
//! The pixel-format table, buffer stride calculation, alpha manipulation and
//! the ordering of the text/shadow draws are ported from the C++ source.

use std::ffi::{c_char, c_void, CStr, CString};
use std::ptr;

use crate::compat::{D3DCOLOR, LONG, RECT};
use crate::core::COLOR_WHITE;

use super::shims as dev;

/// `struct TextFont` — `std::string name` is represented by a NUL-terminated
/// `Vec<u8>`. This is a file-local helper, so its layout is not asserted.
#[repr(C)]
pub struct TextFont {
    pub font: dev::HFONT,
    pub width: i32,
    pub height: i32,
    pub name: Vec<u8>,
    pub weight: i32,
}

impl Drop for TextFont {
    fn drop(&mut self) {
        self.Release();
    }
}

impl TextFont {
    /// `TextFont::TextFont()`
    #[must_use]
    pub fn new() -> Self {
        Self {
            font: ptr::null_mut(),
            width: 0,
            height: 16,
            name: c_string_bytes(dev::TH_FONT_NAME),
            weight: dev::FW_SEMIBOLD,
        }
    }

    pub fn SetName(&mut self, value: &str) {
        self.name = c_string_bytes(value);
    }

    pub fn SetFontSize(&mut self, h: i32, w: i32) {
        self.height = h;
        self.width = w;
    }

    #[must_use]
    pub fn GetFont(&self) -> dev::HFONT {
        self.font
    }

    /// `HFONT TextFont::Create()`
    pub fn Create(&mut self) -> dev::HFONT {
        self.Release();
        let face = CStr::from_bytes_with_nul(&self.name).unwrap_or(c"");
        self.font = dev::create_font(
            self.height,
            self.width,
            0,
            0,
            self.weight,
            dev::FALSE,
            dev::FALSE,
            dev::FALSE,
            dev::DEFAULT_CHARSET,
            dev::OUT_DEFAULT_PRECIS,
            dev::CLIP_DEFAULT_PRECIS,
            dev::DEFAULT_QUALITY,
            dev::FF_MODERN | dev::DEFAULT_PITCH,
            face,
        );
        self.font
    }

    /// `void TextFont::Release()`
    pub fn Release(&mut self) {
        if !self.font.is_null() {
            dev::delete_object(self.font);
            self.font = ptr::null_mut();
        }
    }
}

/// `RECT` uses `LONG` (32-bit on the original build, 64-bit on Linux x86-64).
fn make_rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
    RECT {
        left: left as LONG,
        top: top as LONG,
        right: right as LONG,
        bottom: bottom as LONG,
    }
}

fn c_string_bytes(value: &str) -> Vec<u8> {
    match CString::new(value) {
        Ok(s) => s.as_bytes_with_nul().to_vec(),
        Err(_) => vec![0],
    }
}

/// `struct FormatInfo`
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FormatInfo {
    pub format: dev::D3DFormat,
    pub bitCount: i32,
    pub alphaMask: u32,
    pub redMask: u32,
    pub greenMask: u32,
    pub blueMask: u32,
}

/// `g_FormatInfoArray` — the last entry is the `(D3DFORMAT)-1` sentinel.
pub static G_FORMAT_INFO_ARRAY: [FormatInfo; 7] = [
    FormatInfo {
        format: dev::D3DFormat::X8R8G8B8,
        bitCount: 32,
        alphaMask: 0x0000_0000,
        redMask: 0x00ff_0000,
        greenMask: 0x0000_ff00,
        blueMask: 0x0000_00ff,
    },
    FormatInfo {
        format: dev::D3DFormat::A8R8G8B8,
        bitCount: 32,
        alphaMask: 0xff00_0000,
        redMask: 0x00ff_0000,
        greenMask: 0x0000_ff00,
        blueMask: 0x0000_00ff,
    },
    FormatInfo {
        format: dev::D3DFormat::X1R5G5B5,
        bitCount: 16,
        alphaMask: 0x0000_0000,
        redMask: 0x0000_7c00,
        greenMask: 0x0000_03e0,
        blueMask: 0x0000_001f,
    },
    FormatInfo {
        format: dev::D3DFormat::R5G6B5,
        bitCount: 16,
        alphaMask: 0x0000_0000,
        redMask: 0x0000_f800,
        greenMask: 0x0000_07e0,
        blueMask: 0x0000_001f,
    },
    FormatInfo {
        format: dev::D3DFormat::A1R5G5B5,
        bitCount: 16,
        alphaMask: 0x0000_8000,
        redMask: 0x0000_7c00,
        greenMask: 0x0000_03e0,
        blueMask: 0x0000_001f,
    },
    FormatInfo {
        format: dev::D3DFormat::A4R4G4B4,
        bitCount: 16,
        alphaMask: 0x0000_f000,
        redMask: 0x0000_0f00,
        greenMask: 0x0000_00f0,
        blueMask: 0x0000_000f,
    },
    FormatInfo {
        format: dev::D3DFormat::ForceDword,
        bitCount: 0,
        alphaMask: 0,
        redMask: 0,
        greenMask: 0,
        blueMask: 0,
    },
];

/// `class TextHelper` (0x24 bytes on the original 32-bit build).
#[repr(C)]
pub struct TextHelper {
    pub format: dev::D3DFormat,
    pub width: i32,
    pub height: i32,
    pub imageSizeInBytes: u32,
    pub imageWidthInBytes: i32,
    pub hdc: dev::HDC,
    pub gdiObj: dev::HGDIOBJ,
    pub gdiObj2: dev::HGDIOBJ,
    pub buffer: *mut c_void,
}

#[cfg(target_pointer_width = "32")]
const _: () = assert!(std::mem::size_of::<TextHelper>() == 0x24);

impl Default for TextHelper {
    /// `TextHelper::TextHelper()`
    fn default() -> Self {
        Self {
            format: dev::D3DFormat::ForceDword,
            width: 0,
            height: 0,
            imageSizeInBytes: 0,
            imageWidthInBytes: 0,
            hdc: ptr::null_mut(),
            gdiObj: ptr::null_mut(),
            gdiObj2: ptr::null_mut(),
            buffer: ptr::null_mut(),
        }
    }
}

impl Drop for TextHelper {
    fn drop(&mut self) {
        self.ReleaseBuffer();
    }
}

impl TextHelper {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// `void TextHelper::ClearBuffer()`
    pub fn ClearBuffer(&mut self) {
        if self.buffer.is_null() {
            return;
        }
        // SAFETY: `buffer` points to the DIB section with `imageSizeInBytes`
        // writable bytes, allocated in `TryAllocateBuffer`.
        unsafe {
            ptr::write_bytes(self.buffer.cast::<u8>(), 0, self.imageSizeInBytes as usize);
        }
    }

    /// `bool TextHelper::ReleaseBuffer()`
    pub fn ReleaseBuffer(&mut self) -> bool {
        if self.hdc.is_null() {
            return false;
        }
        let _ = dev::select_object(self.hdc, self.gdiObj);
        dev::delete_dc(self.hdc);
        dev::delete_object(self.gdiObj2);
        self.format = dev::D3DFormat::ForceDword;
        self.width = 0;
        self.height = 0;
        self.hdc = ptr::null_mut();
        self.gdiObj2 = ptr::null_mut();
        self.gdiObj = ptr::null_mut();
        self.buffer = ptr::null_mut();
        true
    }

    /// `bool TextHelper::AllocateBufferWithFallback(...)`
    pub fn AllocateBufferWithFallback(
        &mut self,
        width: i32,
        height: i32,
        format: dev::D3DFormat,
    ) -> bool {
        if self.TryAllocateBuffer(width, height, format) {
            return true;
        }
        if format == dev::D3DFormat::A1R5G5B5 || format == dev::D3DFormat::A4R4G4B4 {
            return self.TryAllocateBuffer(width, height, dev::D3DFormat::A8R8G8B8);
        }
        if format == dev::D3DFormat::R5G6B5 {
            return self.TryAllocateBuffer(width, height, dev::D3DFormat::X8R8G8B8);
        }
        false
    }

    /// `bool TextHelper::TryAllocateBuffer(...)`
    pub fn TryAllocateBuffer(&mut self, width: i32, height: i32, format: dev::D3DFormat) -> bool {
        self.ReleaseBuffer();
        let formatInfo = match Self::GetFormatInfo(format) {
            Some(info) => *info,
            None => return false,
        };
        // TODO(port): the original multiplies unchecked i32s; reject invalid
        // dimensions here rather than wrapping into a bogus allocation.
        if width <= 0 || height <= 0 {
            return false;
        }
        let imageWidthInBytes = ((((width * formatInfo.bitCount) / 8) + 3) / 4) * 4;
        let mut bitmapInfo = dev::BITMAPV4HEADER::default();
        bitmapInfo.bV4Size = std::mem::size_of::<dev::BITMAPV4HEADER>() as u32;
        bitmapInfo.bV4Width = width;
        bitmapInfo.bV4Height = -(height + 1);
        bitmapInfo.bV4Planes = 1;
        bitmapInfo.bV4BitCount = formatInfo.bitCount as u16;
        bitmapInfo.bV4SizeImage = (height * imageWidthInBytes) as u32;
        if format != dev::D3DFormat::X1R5G5B5 && format != dev::D3DFormat::X8R8G8B8 {
            bitmapInfo.bV4V4Compression = dev::BI_BITFIELDS;
            bitmapInfo.bV4RedMask = formatInfo.redMask;
            bitmapInfo.bV4GreenMask = formatInfo.greenMask;
            bitmapInfo.bV4BlueMask = formatInfo.blueMask;
            bitmapInfo.bV4AlphaMask = formatInfo.alphaMask;
        }
        let mut bitmapData: *mut c_void = ptr::null_mut();
        let bitmapObj = dev::create_dib_section(&bitmapInfo, &mut bitmapData);
        if bitmapObj.is_null() || bitmapData.is_null() {
            return false;
        }
        // SAFETY: `bitmapData` points to a freshly allocated DIB section of
        // `bV4SizeImage` bytes.
        unsafe {
            ptr::write_bytes(bitmapData.cast::<u8>(), 0, bitmapInfo.bV4SizeImage as usize);
        }
        let deviceContext = dev::create_compatible_dc(ptr::null_mut());
        let originalBitmapObj = dev::select_object(deviceContext, bitmapObj);
        self.hdc = deviceContext;
        self.gdiObj2 = bitmapObj;
        self.buffer = bitmapData;
        self.imageSizeInBytes = bitmapInfo.bV4SizeImage;
        self.gdiObj = originalBitmapObj;
        self.width = width;
        self.height = height;
        self.format = format;
        self.imageWidthInBytes = imageWidthInBytes;
        true
    }

    /// `FormatInfo *TextHelper::GetFormatInfo(D3DFORMAT format)`
    #[must_use]
    pub fn GetFormatInfo(format: dev::D3DFormat) -> Option<&'static FormatInfo> {
        let mut i = 0usize;
        while i < G_FORMAT_INFO_ARRAY.len()
            && G_FORMAT_INFO_ARRAY[i].format != dev::D3DFormat::ForceDword
            && G_FORMAT_INFO_ARRAY[i].format != format
        {
            i += 1;
        }
        if format == dev::D3DFormat::ForceDword {
            return None;
        }
        G_FORMAT_INFO_ARRAY.get(i)
    }

    /// `bool TextHelper::SetAlpha(u8 alpha)`
    pub fn SetAlpha(&mut self, alpha: u8) -> bool {
        if self.buffer.is_null() {
            return false;
        }
        let size = (self.imageWidthInBytes as isize).wrapping_mul(self.height as isize);
        if size <= 0 {
            return false;
        }
        let size = size as usize;
        // SAFETY: `size` is the number of bytes in the DIB section.
        let buffer = unsafe { std::slice::from_raw_parts_mut(self.buffer.cast::<u8>(), size) };
        match self.format {
            dev::D3DFormat::A8R8G8B8 => {
                let mut i = 2usize;
                while i < size {
                    buffer[i] = alpha;
                    i += 4;
                }
            }
            dev::D3DFormat::A1R5G5B5 => {
                let mut i = 1usize;
                while i < size {
                    buffer[i] = (buffer[i] & 0x7f) | if alpha != 0 { 0x80 } else { 0 };
                    i += 2;
                }
            }
            dev::D3DFormat::A4R4G4B4 => {
                let mut i = 1usize;
                while i < size {
                    buffer[i] = (buffer[i] & 0x0f) | (alpha & 0xf0);
                    i += 2;
                }
            }
            _ => return false,
        }
        true
    }

    /// `bool TextHelper::InvertAlpha(i32 x, i32 y, i32 width, i32 height)`
    ///
    /// `x` is unused by the original as well; the region is addressed as
    /// `buffer[y * width * 2]`.
    pub fn InvertAlpha(&mut self, _x: i32, y: i32, width: i32, height: i32) -> bool {
        let doubleArea = (width as isize)
            .wrapping_mul(height as isize)
            .wrapping_mul(2);
        let regionStart = (y as isize).wrapping_mul(width as isize).wrapping_mul(2);
        if doubleArea <= 0 || regionStart < 0 || self.buffer.is_null() {
            return false;
        }
        let doubleArea = doubleArea as usize;
        let start = regionStart as usize;
        // SAFETY: the region is inside the allocation when `RenderTextToTexture`
        // passes the sprite dimensions; guard the end against malformed calls.
        let region = unsafe {
            let total = (self.imageWidthInBytes as usize).wrapping_mul(self.height.max(0) as usize);
            if start.saturating_add(doubleArea) > total {
                return false;
            }
            std::slice::from_raw_parts_mut(self.buffer.cast::<u8>().add(start), doubleArea)
        };
        match self.format {
            dev::D3DFormat::A8R8G8B8 => {
                let mut i = 3usize;
                while i < doubleArea {
                    region[i] ^= 0xff;
                    i += 4;
                }
            }
            dev::D3DFormat::A1R5G5B5 => {
                // `A1R5G5B5` bitfield order (little endian): blue 0-4, green
                // 5-9, red 10-14, alpha 15.
                let mut i = 0usize;
                while i < doubleArea {
                    let word = u16::from_le_bytes([region[i], region[i + 1]]);
                    let mut blue = (word & 0x001f) as i32;
                    let mut green = ((word >> 5) & 0x1f) as i32;
                    let mut red = ((word >> 10) & 0x1f) as i32;
                    let alpha = (word >> 15) & 1;
                    if alpha == 0 {
                        red = 31 - i as i32 * 31 / doubleArea as i32 / 2;
                        green = 31 - i as i32 * 31 / doubleArea as i32 / 2;
                        blue = 31 - i as i32 * 31 / doubleArea as i32 / 4;
                    } else {
                        red -= red * i as i32 / doubleArea as i32 / 2;
                        green -= green * i as i32 / doubleArea as i32 / 2;
                        blue -= blue * i as i32 / doubleArea as i32 / 4;
                    }
                    let out = (blue as u16 & 0x1f)
                        | ((green as u16 & 0x1f) << 5)
                        | ((red as u16 & 0x1f) << 10)
                        | ((alpha as u16 ^ 1) << 15);
                    let bytes = out.to_le_bytes();
                    region[i] = bytes[0];
                    region[i + 1] = bytes[1];
                    i += 2;
                }
            }
            dev::D3DFormat::A4R4G4B4 => {
                let mut i = 1usize;
                while i < doubleArea {
                    region[i] ^= 0xf0;
                    i += 2;
                }
            }
            _ => return false,
        }
        true
    }

    /// `bool TextHelper::DrawString(...)`
    pub fn DrawString(
        &mut self,
        x: i32,
        y: i32,
        fontSize: i32,
        color: D3DCOLOR,
        shadow: D3DCOLOR,
        text: *const c_char,
    ) -> bool {
        let mut font = TextFont::new();
        font.SetFontSize(fontSize, 0);
        font.Create();
        self.DrawStringWithFont(x, y, font.GetFont(), color, shadow, text)
    }

    /// `bool TextHelper::DrawStringWithFont(...)`
    pub fn DrawStringWithFont(
        &mut self,
        x: i32,
        y: i32,
        font: dev::HFONT,
        color: D3DCOLOR,
        shadow: D3DCOLOR,
        text: *const c_char,
    ) -> bool {
        if text.is_null() || self.hdc.is_null() {
            return false;
        }
        // SAFETY: the caller supplies a NUL-terminated string (C++ `const char *`).
        let text = unsafe { CStr::from_ptr(text) }.to_bytes();
        let previous = dev::select_object(self.hdc, font);
        dev::set_bk_mode(self.hdc, dev::TRANSPARENT);
        if shadow != COLOR_WHITE {
            dev::set_text_color(self.hdc, shadow);
            let r0 = make_rect(x, y, x + self.width - 2, y + self.height - 2);
            let _ = dev::draw_text(self.hdc, text, &r0 as *const RECT as *mut RECT, 0);
            let r1 = make_rect(x + 2, y, x + self.width + 2, y + self.height);
            let r2 = make_rect(x + 1, y + 2, x + self.width + 1, y + self.height + 2);
            let r3 = r1;
            let r4 = make_rect(x, y + 2, x + self.width, y + self.height + 2);
            let r5 = make_rect(x + 2, y + 2, x + self.width + 2, y + self.height + 2);
            let _ = dev::draw_text(self.hdc, text, &r1 as *const RECT as *mut RECT, 0);
            let _ = dev::draw_text(self.hdc, text, &r2 as *const RECT as *mut RECT, 0);
            let _ = dev::draw_text(self.hdc, text, &r3 as *const RECT as *mut RECT, 0);
            let _ = dev::draw_text(self.hdc, text, &r4 as *const RECT as *mut RECT, 0);
            let _ = dev::draw_text(self.hdc, text, &r5 as *const RECT as *mut RECT, 0);
        }
        dev::set_text_color(self.hdc, color);
        let r = make_rect(x + 1, y + 1, x + self.width + 1, y + self.height + 1);
        let _ = dev::draw_text(self.hdc, text, &r as *const RECT as *mut RECT, 0);
        let _ = dev::select_object(self.hdc, previous);
        true
    }

    /// `bool TextHelper::CopyTextToSurface(LPDIRECT3DSURFACE8 outSurface)`
    pub fn CopyTextToSurface(&mut self, outSurface: *mut dev::Direct3DSurface8) -> bool {
        if !self.IsAllocated() || outSurface.is_null() || self.buffer.is_null() {
            return false;
        }
        // SAFETy: `outSurface` was checked above.
        let mut surfaceDesc = dev::D3DSurfaceDesc {
            format: dev::D3DFormat::Unknown,
            width: 0,
            height: 0,
        };
        unsafe { (*outSurface).GetDesc(&mut surfaceDesc) };
        let rectToLock = make_rect(0, 0, self.GetWidth(), self.GetHeight());
        let mut lockedRect = dev::D3DLockedRect {
            pitch: 0,
            pBits: ptr::null_mut(),
        };
        // SAFETY: `outSurface` is live and `lockedRect`/`rectToLock` are locals.
        if unsafe {
            (*outSurface).LockRect(&mut lockedRect, &rectToLock as *const RECT as *mut RECT, 0)
        } != 0
        {
            return false;
        }
        let dstWidthBytes = lockedRect.pitch;
        let srcWidthBytes = self.GetImageWidthInBytes();
        if dstWidthBytes <= 0 || srcWidthBytes <= 0 || lockedRect.pBits.is_null() {
            // Unlock before returning, like the original does after the copy.
            // SAFETY: `outSurface` is live.
            unsafe { (*outSurface).UnlockRect() };
            return false;
        }
        let srcBuf = self.buffer.cast::<u8>();
        let dstBuf = lockedRect.pBits.cast::<u8>();
        let copy = (srcWidthBytes.max(0) as usize).min(dstWidthBytes.max(0) as usize);
        // The original only copies when the surface and buffer formats match.
        let formats_match = surfaceDesc.format == self.GetFormat();
        // SAFETY: `srcBuf` owns `imageSizeInBytes` bytes; `dstBuf` is the locked
        // surface region with `dstWidthBytes` bytes per row.
        unsafe {
            if formats_match {
                for row in 0..self.GetHeight().max(0) {
                    let src = srcBuf.add(row as usize * srcWidthBytes as usize);
                    let dst = dstBuf.add(row as usize * dstWidthBytes as usize);
                    ptr::copy_nonoverlapping(src, dst, copy);
                }
            }
            (*outSurface).UnlockRect();
        }
        true
    }

    #[must_use]
    pub fn IsAllocated(&self) -> bool {
        !self.gdiObj2.is_null()
    }
    #[must_use]
    pub fn GetFormat(&self) -> dev::D3DFormat {
        self.format
    }
    #[must_use]
    pub fn GetWidth(&self) -> i32 {
        self.width
    }
    #[must_use]
    pub fn GetHeight(&self) -> i32 {
        self.height
    }
    #[must_use]
    pub fn GetImageWidthInBytes(&self) -> i32 {
        self.imageWidthInBytes
    }
    #[must_use]
    pub fn GetHDC(&self) -> dev::HDC {
        self.hdc
    }
    #[must_use]
    pub fn GetBuffer(&self) -> *mut u8 {
        self.buffer.cast::<u8>()
    }
}

pub const TEXT_BUFFER_HEIGHT: i32 = 64;

/// `void TextHelper_CreateTextBuffer()`
pub fn TextHelper_CreateTextBuffer() {
    let width = dev::GAME_WINDOW_WIDTH as u32;
    let mut surface: *mut dev::Direct3DSurface8 = ptr::null_mut();
    dev::supervisor(|s| {
        let _ = s.d3d_device.create_image_surface(
            width,
            TEXT_BUFFER_HEIGHT as u32,
            dev::D3DFormat::A1R5G5B5,
            &mut surface,
        );
    });
    dev::set_text_buffer_surface(surface);
}

/// `void TextHelper_ReleaseTextBuffer()`
pub fn TextHelper_ReleaseTextBuffer() {
    dev::release_text_buffer_surface();
}

/// `void TextHelper_RenderTextToTexture(...)`
#[allow(clippy::too_many_arguments)]
pub fn TextHelper_RenderTextToTexture(
    xPos: i32,
    yPos: i32,
    spriteWidth: i32,
    spriteHeight: i32,
    fontHeight: i32,
    fontWidth: i32,
    textColor: D3DCOLOR,
    shadowColor: D3DCOLOR,
    string: *const c_char,
    outTexture: *mut dev::Direct3DTexture8,
) {
    let face = match CString::new(dev::TH_FONT_NAME) {
        Ok(s) => s,
        Err(_) => return,
    };
    let font = dev::create_font(
        fontHeight * 2,
        fontWidth,
        0,
        0,
        dev::FW_BOLD,
        dev::FALSE,
        dev::FALSE,
        dev::FALSE,
        dev::SHIFTJIS_CHARSET,
        dev::OUT_DEFAULT_PRECIS,
        dev::CLIP_DEFAULT_PRECIS,
        dev::ANTIALIASED_QUALITY,
        dev::FF_ROMAN | dev::FIXED_PITCH,
        face.as_c_str(),
    );
    if outTexture.is_null() || string.is_null() {
        let _ = dev::delete_object(font);
        return;
    }
    // SAFETY: the caller passes a NUL-terminated string.
    let text = unsafe { CStr::from_ptr(string) }.to_bytes();

    dev::text_buffer_surface(|surface| {
        let surface = match surface {
            Some(s) => s,
            None => {
                let _ = dev::delete_object(font);
                return;
            }
        };
        let mut textSurfaceDesc = dev::D3DSurfaceDesc {
            format: dev::D3DFormat::Unknown,
            width: 0,
            height: 0,
        };
        surface.GetDesc(&mut textSurfaceDesc);
        let mut textHelper = TextHelper::new();
        textHelper.AllocateBufferWithFallback(
            textSurfaceDesc.width as i32,
            textSurfaceDesc.height as i32,
            textSurfaceDesc.format,
        );
        let hdc = textHelper.GetHDC();
        let h = dev::select_object(hdc, font);
        textHelper.InvertAlpha(0, 0, spriteWidth * 2, fontHeight * 2 + 6);
        dev::set_bk_mode(hdc, dev::TRANSPARENT);
        if shadowColor != COLOR_WHITE {
            // Render shadow.
            dev::set_text_color(hdc, shadowColor);
            let _ = dev::text_out(hdc, xPos * 2 + 3, 2, text);
        }
        // Render main text.
        dev::set_text_color(hdc, textColor);
        let _ = dev::text_out(hdc, xPos * 2, 0, text);
        let _ = dev::select_object(hdc, h);
        textHelper.InvertAlpha(0, 0, spriteWidth * 2, fontHeight * 2 + 6);
        textHelper.CopyTextToSurface(surface as *mut dev::Direct3DSurface8);
        let _ = dev::select_object(hdc, h);
    });
    let _ = dev::delete_object(font);

    let destRect = make_rect(0, yPos, spriteWidth, yPos + 16);
    let srcRect = make_rect(0, 0, spriteWidth * 2 - 2, fontHeight * 2 - 2);
    // SAFETY: `outTexture` was checked above and owns one surface at level 0.
    unsafe {
        let mut destSurface: *mut dev::Direct3DSurface8 = ptr::null_mut();
        if (*outTexture).GetSurfaceLevel(0, &mut destSurface) == 0 {
            let srcSurface: *const dev::Direct3DSurface8 = &(*outTexture).surface;
            dev::d3dx_load_surface_from_surface(destSurface, &destRect, srcSurface, &srcRect);
            dev::safe_release_borrowed_surface(destSurface);
        }
    }
    let _ = spriteHeight;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_info_lookup_and_masks() {
        let xrgb = TextHelper::GetFormatInfo(dev::D3DFormat::X8R8G8B8).expect("X8R8G8B8");
        assert_eq!(xrgb.bitCount, 32);
        assert_eq!(xrgb.alphaMask, 0);
        assert_eq!(xrgb.redMask, 0x00ff_0000);
        let a1 = TextHelper::GetFormatInfo(dev::D3DFormat::A1R5G5B5).expect("A1R5G5B5");
        assert_eq!(a1.bitCount, 16);
        assert_eq!(a1.alphaMask, 0x8000);
        assert!(TextHelper::GetFormatInfo(dev::D3DFormat::ForceDword).is_none());
        assert_eq!(G_FORMAT_INFO_ARRAY.len(), 7);
    }

    #[test]
    fn default_text_helper_is_unallocated() {
        let mut helper = TextHelper::new();
        assert!(!helper.IsAllocated());
        assert_eq!(helper.GetFormat(), dev::D3DFormat::ForceDword);
        assert_eq!(helper.GetWidth(), 0);
        assert_eq!(helper.GetHeight(), 0);
        assert!(!helper.ReleaseBuffer());
    }

    #[test]
    fn try_allocate_buffer_computes_stride_and_falls_back() {
        let mut helper = TextHelper::new();
        assert!(helper.TryAllocateBuffer(10, 4, dev::D3DFormat::A1R5G5B5));
        assert_eq!(helper.GetWidth(), 10);
        assert_eq!(helper.GetHeight(), 4);
        assert_eq!(helper.GetImageWidthInBytes(), 20); // ((10*16/8)+3)/4*4
        assert_eq!(helper.imageSizeInBytes, 80);
        assert_eq!(helper.GetFormat(), dev::D3DFormat::A1R5G5B5);
        helper.ClearBuffer();
        assert_eq!(helper.GetBuffer(), helper.buffer.cast::<u8>());
        assert!(helper.ReleaseBuffer());
        assert!(!helper.IsAllocated());

        // `AllocateBufferWithFallback` keeps the requested format when the
        // first allocation succeeds; the fallback only runs on failure.
        let mut helper = TextHelper::new();
        assert!(helper.AllocateBufferWithFallback(2, 2, dev::D3DFormat::A4R4G4B4));
        assert_eq!(helper.GetFormat(), dev::D3DFormat::A4R4G4B4);
        assert_eq!(helper.GetImageWidthInBytes(), 4);
        assert!(!helper.AllocateBufferWithFallback(2, 2, dev::D3DFormat::ForceDword));
    }

    #[test]
    fn set_alpha_touches_only_alpha_bytes() {
        let mut helper = TextHelper::new();
        assert!(helper.TryAllocateBuffer(2, 1, dev::D3DFormat::A8R8G8B8));
        // 2 pixels * 32bpp = 8 bytes per row.
        assert!(helper.SetAlpha(0x40));
        // SAFETY: the buffer is live and `imageSizeInBytes` bytes long.
        let bytes = unsafe {
            std::slice::from_raw_parts(helper.GetBuffer(), helper.imageSizeInBytes as usize)
        };
        assert_eq!(bytes[2], 0x40);
        assert_eq!(bytes[6], 0x40);
        assert!(bytes
            .iter()
            .enumerate()
            .all(|(i, &b)| i % 4 != 2 || b == 0x40));
        assert_eq!(bytes[0], 0);
        assert_eq!(
            TextHelper::GetFormatInfo(dev::D3DFormat::R5G6B5)
                .unwrap()
                .alphaMask,
            0
        );
    }

    #[test]
    fn invert_alpha_toggles_a1r5g5b5_alpha() {
        let mut helper = TextHelper::new();
        assert!(helper.TryAllocateBuffer(2, 2, dev::D3DFormat::A1R5G5B5));
        // 2 pixels * 16bpp = 4 bytes per row, 8 bytes total.
        assert!(helper.InvertAlpha(0, 0, 2, 2));
        // SAFETY: the buffer is live and 8 bytes long.
        let bytes = unsafe { std::slice::from_raw_parts(helper.GetBuffer(), 8) };
        assert_eq!(u16::from_le_bytes([bytes[0], bytes[1]]) & 0x8000, 0x8000);
        // Inverting again restores the original transparent pixels.
        assert!(helper.InvertAlpha(0, 0, 2, 2));
        let bytes = unsafe { std::slice::from_raw_parts(helper.GetBuffer(), 8) };
        assert_eq!(u16::from_le_bytes([bytes[0], bytes[1]]) & 0x8000, 0);
    }
}
