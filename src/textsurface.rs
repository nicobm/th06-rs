#![allow(non_snake_case)]
//! `textsurface.cpp` and the GDI/DIB text helper from the Cirno-Labs/th06
//! `textsurface.cpp` / `unsorted41e940.cpp` / `system.cpp` layout.
//!
//! The GDI text drawing calls are implemented as a pure-Rust subset over the
//! DIB buffers in [`crate::sound::shims`] (`ab_glyph` with a 5x7 bitmap
//! fallback). The pixel-format table, buffer stride calculation, alpha
//! manipulation and the ordering of the text/shadow draws are ported from the
//! C++ source.

use std::ffi::{c_void, CStr, CString};
use std::ptr;

use crate::common::{D3DCOLOR, LONG, RECT};
use crate::core::COLOR_WHITE;

use crate::sound::shims as dev;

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

impl Default for TextFont {
    fn default() -> Self {
        Self::new()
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

    /// Returns a copy of the DIB backing buffer bytes, if allocated.
    #[must_use]
    pub fn buffer_slice(&self) -> Option<Vec<u8>> {
        if self.buffer.is_null() {
            return None;
        }
        let len = self.imageSizeInBytes as usize;
        dev::with_dib_bytes(self.gdiObj2, |b| b.get(..len).unwrap_or(b).to_vec())
    }

    fn with_buffer_mut<R>(&mut self, f: impl FnOnce(&mut [u8]) -> R) -> Option<R> {
        if self.buffer.is_null() {
            return None;
        }
        let len = self.imageSizeInBytes as usize;
        dev::with_dib_bytes_mut(self.gdiObj2, |b| {
            let capped = len.min(b.len());
            f(&mut b[..capped])
        })
    }

    /// `void TextHelper::ClearBuffer()`
    pub fn ClearBuffer(&mut self) {
        let _ = self.with_buffer_mut(|buf| buf.fill(0));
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
        if width <= 0 || height <= 0 || formatInfo.bitCount <= 0 {
            return false;
        }
        let imageWidthInBytes = ((((width * formatInfo.bitCount) / 8) + 3) / 4) * 4;
        let mut bitmapInfo = dev::BITMAPV4HEADER {
            bV4Size: std::mem::size_of::<dev::BITMAPV4HEADER>() as u32,
            bV4Width: width,
            bV4Height: -(height + 1),
            bV4Planes: 1,
            bV4BitCount: formatInfo.bitCount as u16,
            bV4SizeImage: (height * imageWidthInBytes) as u32,
            ..Default::default()
        };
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
        let deviceContext = dev::create_compatible_dc(ptr::null_mut());
        let originalBitmapObj = dev::select_object(deviceContext, bitmapObj);
        self.hdc = deviceContext;
        self.gdiObj2 = bitmapObj;
        self.buffer = bitmapData;
        self.imageSizeInBytes = bitmapInfo.bV4SizeImage;
        self.ClearBuffer();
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
        let size = (self.imageWidthInBytes as isize).wrapping_mul(self.height as isize);
        if size <= 0 {
            return false;
        }
        let size = size as usize;
        let format = self.format;
        self.with_buffer_mut(|full| {
            let Some(buffer) = full.get_mut(..size) else {
                return false;
            };
            match format {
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
        })
        .unwrap_or(false)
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
        let Some(end) = start.checked_add(doubleArea) else {
            return false;
        };
        let format = self.format;
        self.with_buffer_mut(|full| {
            let Some(region) = full.get_mut(start..end) else {
                return false;
            };
            match format {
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
                        // C++ toggles alpha first, then tests the new value:
                        // original alpha 0 -> new 1 -> darken existing color;
                        // original alpha 1 -> new 0 -> generate a gradient.
                        if alpha == 0 {
                            red -= red * i as i32 / doubleArea as i32 / 2;
                            green -= green * i as i32 / doubleArea as i32 / 2;
                            blue -= blue * i as i32 / doubleArea as i32 / 4;
                        } else {
                            red = 31 - i as i32 * 31 / doubleArea as i32 / 2;
                            green = 31 - i as i32 * 31 / doubleArea as i32 / 2;
                            blue = 31 - i as i32 * 31 / doubleArea as i32 / 4;
                        }
                        let out = (blue as u16 & 0x1f)
                            | ((green as u16 & 0x1f) << 5)
                            | ((red as u16 & 0x1f) << 10)
                            | ((alpha ^ 1) << 15);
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
        })
        .unwrap_or(false)
    }

    /// `bool TextHelper::DrawString(...)`
    pub fn DrawString(
        &mut self,
        x: i32,
        y: i32,
        fontSize: i32,
        color: D3DCOLOR,
        shadow: D3DCOLOR,
        text: &[u8],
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
        text: &[u8],
    ) -> bool {
        if self.hdc.is_null() {
            return false;
        }
        let previous = dev::select_object(self.hdc, font);
        dev::set_bk_mode(self.hdc, dev::TRANSPARENT);
        if shadow != COLOR_WHITE {
            dev::set_text_color(self.hdc, shadow);
            let r0 = make_rect(x, y, x + self.width - 2, y + self.height - 2);
            let _ = dev::draw_text(self.hdc, text, Some(&r0), 0);
            let r1 = make_rect(x + 2, y, x + self.width + 2, y + self.height);
            let r2 = make_rect(x + 1, y + 2, x + self.width + 1, y + self.height + 2);
            let r3 = r1;
            let r4 = make_rect(x, y + 2, x + self.width, y + self.height + 2);
            let r5 = make_rect(x + 2, y + 2, x + self.width + 2, y + self.height + 2);
            let _ = dev::draw_text(self.hdc, text, Some(&r1), 0);
            let _ = dev::draw_text(self.hdc, text, Some(&r2), 0);
            let _ = dev::draw_text(self.hdc, text, Some(&r3), 0);
            let _ = dev::draw_text(self.hdc, text, Some(&r4), 0);
            let _ = dev::draw_text(self.hdc, text, Some(&r5), 0);
        }
        dev::set_text_color(self.hdc, color);
        let r = make_rect(x + 1, y + 1, x + self.width + 1, y + self.height + 1);
        let _ = dev::draw_text(self.hdc, text, Some(&r), 0);
        let _ = dev::select_object(self.hdc, previous);
        true
    }

    /// `bool TextHelper::CopyTextToSurface(LPDIRECT3DSURFACE8 outSurface)`
    pub fn CopyTextToSurface(&mut self, outSurface: &mut dev::Direct3DSurface8) -> bool {
        if !self.IsAllocated() || self.buffer.is_null() {
            return false;
        }
        let mut surfaceDesc = dev::D3DSurfaceDesc {
            format: dev::D3DFormat::Unknown,
            width: 0,
            height: 0,
        };
        outSurface.GetDesc(&mut surfaceDesc);
        let srcWidthBytes = self.GetImageWidthInBytes();
        let srcFormat = self.GetFormat();
        let height = self.GetHeight().max(0) as usize;
        let (dstWidthBytes, dstPixels) = outSurface.lock_pixels();
        if dstWidthBytes <= 0 || srcWidthBytes <= 0 {
            return false;
        }
        let dstStride = dstWidthBytes as usize;
        let srcStride = srcWidthBytes as usize;
        let copy = srcStride.min(dstStride);
        // The original only copies when the surface and buffer formats match.
        if surfaceDesc.format == srcFormat {
            let Some(srcBuf) = self.buffer_slice() else {
                return false;
            };
            for row in 0..height {
                let s_from = row * srcStride;
                let d_from = row * dstStride;
                if let (Some(src_row), Some(dst_row)) = (
                    srcBuf.get(s_from..s_from + copy),
                    dstPixels.get_mut(d_from..d_from + copy),
                ) {
                    dst_row.copy_from_slice(src_row);
                }
            }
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
    let mut surface: Option<Box<dev::Direct3DSurface8>> = None;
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
    _fontWidth: i32,
    textColor: D3DCOLOR,
    shadowColor: D3DCOLOR,
    string: &[u8],
    outTexture: Option<&mut dev::Direct3DTexture8>,
) {
    let face = match CString::new(dev::TH_FONT_NAME) {
        Ok(s) => s,
        Err(_) => return,
    };
    let font = dev::create_font(
        fontHeight * 2,
        // The C++ passes width 0 and ignores the function's `fontWidth`
        // parameter when creating the font.
        0,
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
    let outTexture = match outTexture {
        Some(tex) => tex,
        None => {
            let _ = dev::delete_object(font);
            return;
        }
    };
    let text = string;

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
        textHelper.CopyTextToSurface(surface);
        let _ = dev::select_object(hdc, h);

        let destRect = make_rect(0, yPos, spriteWidth, yPos + 16);
        let srcRect = make_rect(0, 0, spriteWidth * 2 - 2, fontHeight * 2 - 2);
        surface.copy_rect_to_surface(&mut outTexture.surface, &destRect, &srcRect);
    });
    let _ = dev::delete_object(font);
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
    fn surface_copy_converts_pixel_format_and_scales_rectangles() {
        let src = dev::Direct3DSurface8 {
            desc: dev::D3DSurfaceDesc {
                format: dev::D3DFormat::A1R5G5B5,
                width: 2,
                height: 1,
            },
            pitch: 4,
            // pixel 0: opaque red (0xfc00), pixel 1: opaque blue (0x801f).
            pixels: vec![0x00, 0xfc, 0x1f, 0x80],
        };
        let mut dst = dev::Direct3DSurface8 {
            desc: dev::D3DSurfaceDesc {
                format: dev::D3DFormat::A8R8G8B8,
                width: 2,
                height: 1,
            },
            pitch: 8,
            pixels: vec![0; 8],
        };
        let dest_rect = crate::common::RECT {
            left: 0,
            top: 0,
            right: 2,
            bottom: 1,
        };
        let src_rect = crate::common::RECT {
            left: 0,
            top: 0,
            right: 2,
            bottom: 1,
        };
        assert_eq!(
            src.copy_rect_to_surface(&mut dst, &dest_rect, &src_rect),
            crate::common::S_OK
        );
        // A8R8G8B8 is stored BGRA in memory.
        assert_eq!(&dst.pixels[0..4], &[0, 0, 255, 255]);
        assert_eq!(&dst.pixels[4..8], &[255, 0, 0, 255]);
    }

    #[test]
    fn draw_string_rasterizes_glyphs_into_dib_buffer() {
        dev::reset_gdi_instrumentation();
        let mut helper = TextHelper::new();
        assert!(helper.TryAllocateBuffer(64, 24, dev::D3DFormat::A1R5G5B5));
        assert!(helper.DrawString(
            1,
            1,
            16,
            crate::core::COLOR_WHITE,
            crate::core::COLOR_WHITE,
            b"A",
        ));
        let bytes = helper.buffer_slice().expect("buffer allocated");
        let words: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        // White glyph pixels retain the RGB bits and clear the alpha bit so
        // the second `InvertAlpha` pass exposes them as the text mask.
        assert!(words
            .iter()
            .any(|&word| (word & 0x7fff) != 0 && (word & 0x8000) == 0));
        assert!(dev::gdi_draw_calls() >= 1);
        assert!(helper.ReleaseBuffer());

        let mut text_out_helper = TextHelper::new();
        assert!(text_out_helper.TryAllocateBuffer(64, 24, dev::D3DFormat::A8R8G8B8));
        let hdc = text_out_helper.GetHDC();
        let font = dev::create_font(
            16,
            0,
            0,
            0,
            dev::FW_BOLD,
            dev::FALSE,
            dev::FALSE,
            dev::FALSE,
            dev::DEFAULT_CHARSET,
            dev::OUT_DEFAULT_PRECIS,
            dev::CLIP_DEFAULT_PRECIS,
            dev::DEFAULT_QUALITY,
            dev::FF_MODERN | dev::DEFAULT_PITCH,
            c"MS Gothic",
        );
        let previous = dev::select_object(hdc, font);
        dev::set_text_color(hdc, 0x0033_2211);
        assert_eq!(dev::text_out(hdc, 2, 2, b"B"), dev::TRUE);
        let pixels = text_out_helper.buffer_slice().expect("buffer allocated");
        // GDI COLORREF is 0x00BBGGRR, so D3DCOLOR 0x00332211 paints
        // [blue=0x33, green=0x22, red=0x11, alpha=0] in BGRA memory.
        assert!(pixels.as_chunks::<4>().0.iter().any(|px| {
            px[0] == 0x33 && px[1] == 0x22 && px[2] == 0x11 && px[3] == 0
        }));
        let _ = dev::select_object(hdc, previous);
        let _ = dev::delete_object(font);
    }

    #[test]
    fn render_text_to_texture_copies_glyph_pixels_to_output_surface() {
        let text_surface = dev::Direct3DSurface8 {
            desc: dev::D3DSurfaceDesc {
                format: dev::D3DFormat::A1R5G5B5,
                width: 640,
                height: 64,
            },
            pitch: 1280,
            pixels: vec![0u8; 1280 * 64],
        };
        dev::set_text_buffer_surface(Some(Box::new(text_surface)));
        let mut texture = dev::Direct3DTexture8 {
            surface: dev::Direct3DSurface8 {
                desc: dev::D3DSurfaceDesc {
                    format: dev::D3DFormat::A8R8G8B8,
                    width: 640,
                    height: 64,
                },
                pitch: 2560,
                pixels: vec![0u8; 2560 * 64],
            },
        };
        TextHelper_RenderTextToTexture(
            4,
            4,
            320,
            16,
            16,
            0,
            crate::core::COLOR_WHITE,
            crate::core::COLOR_WHITE,
            b"A",
            Some(&mut texture),
        );
        let visible = texture
            .surface
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| pixel[3] != 0)
            .count();
        assert!(visible > 0, "expected glyph pixels with non-zero alpha");
        for row in 0..64usize {
            for col in 0..640usize {
                let idx = (row * 640 + col) * 4;
                if !(4..20).contains(&row) || col >= 320 {
                    assert!(
                        texture.surface.pixels[idx..idx + 4]
                            .iter()
                            .all(|&byte| byte == 0),
                        "unexpected pixel outside destination rect at {row},{col}"
                    );
                }
            }
        }
        dev::release_text_buffer_surface();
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
        assert!(!helper.TryAllocateBuffer(2, 2, dev::D3DFormat::Unknown));
    }

    #[test]
    fn set_alpha_touches_only_alpha_bytes() {
        let mut helper = TextHelper::new();
        assert!(helper.TryAllocateBuffer(2, 1, dev::D3DFormat::A8R8G8B8));
        // 2 pixels * 32bpp = 8 bytes per row.
        assert!(helper.SetAlpha(0x40));
        let bytes = helper.buffer_slice().expect("buffer allocated");
        assert_eq!(bytes[2], 0x40);
        assert_eq!(bytes[6], 0x40);
        assert!(bytes
            .iter()
            .enumerate()
            .all(|(i, &b)| i % 4 != 2 || b == 0x40));
        assert_eq!(bytes[0], 0);
        assert_eq!(
            TextHelper::GetFormatInfo(dev::D3DFormat::R5G6B5)
                .expect("R5G6B5 format info")
                .alphaMask,
            0
        );
    }

    #[test]
    fn invert_alpha_toggles_a1r5g5b5_alpha() {
        let mut helper = TextHelper::new();
        assert!(helper.TryAllocateBuffer(2, 1, dev::D3DFormat::A1R5G5B5));
        // 2 pixels * 16bpp = 4 bytes total.
        let words = [
            0x8000u16, // black, alpha 1 -> new alpha 0 -> gradient
            0x0000u16, // black, alpha 0 -> new alpha 1 -> stays black
        ];
        assert!(helper
            .with_buffer_mut(|bytes| {
                bytes[0..2].copy_from_slice(&words[0].to_le_bytes());
                bytes[2..4].copy_from_slice(&words[1].to_le_bytes());
            })
            .is_some());
        assert!(helper.InvertAlpha(0, 0, 2, 1));
        let bytes = helper.buffer_slice().expect("buffer allocated");
        let first = u16::from_le_bytes([bytes[0], bytes[1]]);
        // Original alpha 1 toggles to 0 and takes the gradient branch:
        // red/green = 31 - i*31/doubleArea/2; blue = 31 - i*31/doubleArea/4.
        // doubleArea = 2*1*2 = 4, i = 0.
        assert_eq!(first & 0x8000, 0);
        assert_eq!((first >> 10) & 0x1f, 31);
        assert_eq!((first >> 5) & 0x1f, 31);
        assert_eq!(first & 0x1f, 31);
        let second = u16::from_le_bytes([bytes[2], bytes[3]]);
        // Original alpha 0 toggles to 1 and takes the darken branch; black
        // stays black.
        assert_eq!(second, 0x8000);
    }
}
