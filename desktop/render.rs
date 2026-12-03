use crate::model::Rect;
use std::{collections::HashMap, ffi::c_void, ptr};
use windows_sys::Win32::{
    Foundation::*, Graphics::Gdi::*, System::Memory::*, UI::WindowsAndMessaging::*,
};
pub type Gp = *mut c_void;
#[repr(C)]
struct Startup {
    version: u32,
    callback: usize,
    suppress_thread: i32,
    suppress_codecs: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct RectF {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}
#[link(name = "gdiplus")]
extern "system" {
    fn GdiplusStartup(token: *mut usize, input: *const Startup, output: *mut c_void) -> i32;
    fn GdiplusShutdown(token: usize);
    fn GdipCreateBitmapFromScan0(
        w: i32,
        h: i32,
        stride: i32,
        format: i32,
        scan: *mut u8,
        out: *mut Gp,
    ) -> i32;
    fn GdipGetImageGraphicsContext(image: Gp, out: *mut Gp) -> i32;
    fn GdipDeleteGraphics(g: Gp) -> i32;
    fn GdipDisposeImage(image: Gp) -> i32;
    fn GdipSetSmoothingMode(g: Gp, mode: i32) -> i32;
    fn GdipSetPixelOffsetMode(g: Gp, mode: i32) -> i32;
    fn GdipSetTextRenderingHint(g: Gp, mode: i32) -> i32;
    fn GdipGraphicsClear(g: Gp, color: u32) -> i32;
    fn GdipFlush(g: Gp, intention: i32) -> i32;
    fn GdipCreateSolidFill(color: u32, out: *mut Gp) -> i32;
    fn GdipDeleteBrush(brush: Gp) -> i32;
    fn GdipCreateTexture(image: Gp, wrap_mode: i32, out: *mut Gp) -> i32;
    fn GdipScaleTextureTransform(brush: Gp, sx: f32, sy: f32, order: i32) -> i32;
    fn GdipTranslateTextureTransform(brush: Gp, dx: f32, dy: f32, order: i32) -> i32;
    fn GdipFillRectangle(g: Gp, b: Gp, x: f32, y: f32, w: f32, h: f32) -> i32;
    fn GdipFillEllipse(g: Gp, b: Gp, x: f32, y: f32, w: f32, h: f32) -> i32;
    fn GdipCreatePath(mode: i32, out: *mut Gp) -> i32;
    fn GdipAddPathArc(p: Gp, x: f32, y: f32, w: f32, h: f32, start: f32, sweep: f32) -> i32;
    fn GdipClosePathFigure(p: Gp) -> i32;
    fn GdipFillPath(g: Gp, b: Gp, p: Gp) -> i32;
    fn GdipDeletePath(p: Gp) -> i32;
    fn GdipCreateFontFamilyFromName(name: *const u16, collection: Gp, out: *mut Gp) -> i32;
    fn GdipDeleteFontFamily(f: Gp) -> i32;
    fn GdipCreateFont(f: Gp, size: f32, style: i32, unit: i32, out: *mut Gp) -> i32;
    fn GdipDeleteFont(f: Gp) -> i32;
    fn GdipCreateStringFormat(flags: i32, language: u16, out: *mut Gp) -> i32;
    fn GdipDeleteStringFormat(f: Gp) -> i32;
    fn GdipSetStringFormatTrimming(f: Gp, trimming: i32) -> i32;
    fn GdipSetStringFormatAlign(f: Gp, align: i32) -> i32;
    fn GdipMeasureString(
        g: Gp,
        text: *const u16,
        len: i32,
        font: Gp,
        rect: *const RectF,
        format: Gp,
        bounds: *mut RectF,
        fitted: *mut i32,
        lines: *mut i32,
    ) -> i32;
    fn GdipSaveGraphics(g: Gp, state: *mut u32) -> i32;
    fn GdipRestoreGraphics(g: Gp, state: u32) -> i32;
    fn GdipTranslateWorldTransform(g: Gp, x: f32, y: f32, order: i32) -> i32;
    fn GdipScaleWorldTransform(g: Gp, x: f32, y: f32, order: i32) -> i32;
    fn GdipSetClipRect(g: Gp, x: f32, y: f32, w: f32, h: f32, mode: i32) -> i32;
    fn GdipCreatePen1(color: u32, width: f32, unit: i32, pen: *mut Gp) -> i32;
    fn GdipDrawPath(g: Gp, pen: Gp, path: Gp) -> i32;
    fn GdipDeletePen(pen: Gp) -> i32;
    fn GdipDrawString(
        g: Gp,
        text: *const u16,
        len: i32,
        font: Gp,
        rect: *const RectF,
        format: Gp,
        brush: Gp,
    ) -> i32;
    fn GdipDrawImageRectI(g: Gp, image: Gp, x: i32, y: i32, w: i32, h: i32) -> i32;
    fn GdipLoadImageFromStream(stream: *mut c_void, out: *mut Gp) -> i32;
    fn GdipGetImageWidth(image: Gp, width: *mut u32) -> i32;
    fn GdipGetImageHeight(image: Gp, height: *mut u32) -> i32;
    fn GdipSetInterpolationMode(g: Gp, mode: i32) -> i32;
    fn GdipSaveImageToFile(
        image: Gp,
        file: *const u16,
        clsid: *const u8,
        params: *const c_void,
    ) -> i32;
}
#[link(name = "ole32")]
extern "system" {
    fn CreateStreamOnHGlobal(mem: HGLOBAL, delete: i32, stream: *mut *mut c_void) -> i32;
}
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
pub fn argb(s: &str, alpha: u8) -> u32 {
    u32::from_str_radix(s.trim_start_matches('#'), 16)
        .map(|rgb| ((alpha as u32) << 24) | rgb)
        .unwrap_or(0xff739dad)
}
pub struct Engine(usize);
impl Engine {
    pub fn start() -> Result<Self, String> {
        let mut token = 0;
        let input = Startup {
            version: 1,
            callback: 0,
            suppress_thread: 0,
            suppress_codecs: 0,
        };
        if unsafe { GdiplusStartup(&mut token, &input, ptr::null_mut()) } != 0 {
            Err("无法初始化 Windows 绘图".into())
        } else {
            Ok(Self(token))
        }
    }
}
impl Drop for Engine {
    fn drop(&mut self) {
        unsafe {
            GdiplusShutdown(self.0);
        }
    }
}
pub struct Image {
    pub raw: Gp,
    stream: *mut c_void,
    _pixels: Option<Vec<u32>>,
}
impl Image {
    pub fn pixels(w: i32, h: i32, mut pixels: Vec<u32>) -> Option<Self> {
        if w <= 0 || h <= 0 || pixels.len() != (w * h) as usize {
            return None;
        }
        let mut raw = ptr::null_mut();
        unsafe {
            (GdipCreateBitmapFromScan0(
                w,
                h,
                w * 4,
                0x000e200b,
                pixels.as_mut_ptr() as *mut u8,
                &mut raw,
            ) == 0)
                .then_some(Self {
                    raw,
                    stream: ptr::null_mut(),
                    _pixels: Some(pixels),
                })
        }
    }
    pub fn icon(icon: HICON) -> Option<Self> {
        // Read the icon's real alpha channel. GDI+'s HICON constructor discards
        // alpha for some shell icons, producing the black rectangle/bottom edge.
        unsafe {
            let mut info: ICONINFO = std::mem::zeroed();
            if GetIconInfo(icon, &mut info) == 0 {
                return None;
            }
            let result = (|| {
                let mut bitmap: BITMAP = std::mem::zeroed();
                let source = if !info.hbmColor.is_null() {
                    info.hbmColor
                } else {
                    info.hbmMask
                };
                if GetObjectW(
                    source,
                    std::mem::size_of::<BITMAP>() as i32,
                    &mut bitmap as *mut _ as *mut c_void,
                ) == 0
                {
                    return None;
                }
                let w = bitmap.bmWidth;
                let h = if info.hbmColor.is_null() {
                    bitmap.bmHeight / 2
                } else {
                    bitmap.bmHeight
                };
                if w <= 0 || h <= 0 || w > 512 || h > 512 {
                    return None;
                }
                let dc = CreateCompatibleDC(ptr::null_mut());
                if dc.is_null() {
                    return None;
                }
                let mut bi: BITMAPINFO = std::mem::zeroed();
                bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
                bi.bmiHeader.biWidth = w;
                bi.bmiHeader.biHeight = -h;
                bi.bmiHeader.biPlanes = 1;
                bi.bmiHeader.biBitCount = 32;
                // Composite against black and white and recover coverage from
                // their difference. This also supports legacy AND/XOR masks and
                // preserves opaque black details; no color-key heuristic is used.
                let len = (w * h) as usize;
                let mut bits = ptr::null_mut();
                let dib = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
                if dib.is_null() {
                    DeleteDC(dc);
                    return None;
                }
                let old = SelectObject(dc, dib);
                let buffer = std::slice::from_raw_parts_mut(bits as *mut u32, len);
                buffer.fill(0xff000000);
                DrawIconEx(dc, 0, 0, icon, w, h, 0, ptr::null_mut(), DI_NORMAL);
                GdiFlush();
                let mut pixels = buffer.to_vec();
                buffer.fill(0xffffffff);
                DrawIconEx(dc, 0, 0, icon, w, h, 0, ptr::null_mut(), DI_NORMAL);
                GdiFlush();
                for (black, white) in pixels.iter_mut().zip(buffer.iter()) {
                    let difference = [0, 8, 16]
                        .into_iter()
                        .map(|shift| {
                            ((white >> shift) & 255).saturating_sub((*black >> shift) & 255)
                        })
                        .max()
                        .unwrap_or(255);
                    let alpha = 255 - difference;
                    *black = if alpha == 0 {
                        0
                    } else {
                        (alpha << 24) | (*black & 0xffffff)
                    };
                }
                SelectObject(dc, old);
                DeleteObject(dib);
                DeleteDC(dc);
                let mut raw = ptr::null_mut();
                (GdipCreateBitmapFromScan0(
                    w,
                    h,
                    w * 4,
                    0x000e200b,
                    pixels.as_mut_ptr() as *mut u8,
                    &mut raw,
                ) == 0)
                    .then_some(Self {
                        raw,
                        stream: ptr::null_mut(),
                        _pixels: Some(pixels),
                    })
            })();
            if !info.hbmColor.is_null() {
                DeleteObject(info.hbmColor);
            }
            if !info.hbmMask.is_null() {
                DeleteObject(info.hbmMask);
            }
            result
        }
    }
    pub fn bytes(data: &[u8]) -> Option<Self> {
        Self::bytes_sized(data, 192)
    }
    pub fn dimensions(&self) -> (u32, u32) {
        let (mut w, mut h) = (0, 0);
        unsafe {
            GdipGetImageWidth(self.raw, &mut w);
            GdipGetImageHeight(self.raw, &mut h);
        }
        (w, h)
    }
    pub fn bytes_sized(data: &[u8], limit: u32) -> Option<Self> {
        unsafe {
            let mem = GlobalAlloc(GMEM_MOVEABLE, data.len());
            if mem.is_null() {
                return None;
            }
            let dest = GlobalLock(mem);
            if dest.is_null() {
                GlobalFree(mem);
                return None;
            }
            ptr::copy_nonoverlapping(data.as_ptr(), dest as *mut u8, data.len());
            GlobalUnlock(mem);
            let mut stream = ptr::null_mut();
            if CreateStreamOnHGlobal(mem, 1, &mut stream) != 0 {
                GlobalFree(mem);
                return None;
            }
            let mut raw = ptr::null_mut();
            if GdipLoadImageFromStream(stream, &mut raw) != 0 {
                release(stream);
                return None;
            }
            let (mut w, mut h) = (0, 0);
            GdipGetImageWidth(raw, &mut w);
            GdipGetImageHeight(raw, &mut h);
            if w == 0 || h == 0 || w > 16384 || h > 16384 || w as u64 * h as u64 > 64_000_000 {
                GdipDisposeImage(raw);
                release(stream);
                return None;
            }
            // Detach every decoded image from its stream and codec. Keeping a
            // small source image alive used to retain both the compressed bytes
            // and the decoder's full-resolution storage until application exit.
            let source = Self {
                raw,
                stream,
                _pixels: None,
            };
            let scale = (limit.max(1) as f32 / w.max(h) as f32).min(1.);
            let (w, h) = (
                (w as f32 * scale).round().max(1.) as i32,
                (h as f32 * scale).round().max(1.) as i32,
            );
            let target = Self::pixels(w, h, vec![0; (w * h) as usize])?;
            let mut g = ptr::null_mut();
            if GdipGetImageGraphicsContext(target.raw, &mut g) != 0 {
                return None;
            }
            GdipSetInterpolationMode(g, 7);
            let status = GdipDrawImageRectI(g, source.raw, 0, 0, w, h);
            GdipDeleteGraphics(g);
            (status == 0).then_some(target)
        }
    }
    pub fn background_effects(&mut self, sigma: f32, opacity: f32) {
        let (w, h) = self.dimensions();
        if let Some(pixels) = &mut self._pixels {
            if sigma > 0.05 {
                gaussian_blur(pixels, w as usize, h as usize, sigma);
            }
            let alpha = (opacity.clamp(0., 100.) * 255. / 100.).round() as u32;
            if alpha < 255 {
                for p in pixels {
                    *p = [0, 8, 16, 24].into_iter().fold(0, |out, shift| {
                        out | ((((*p >> shift) & 255) * alpha + 127) / 255) << shift
                    });
                }
            }
        }
    }
}

// A normalized, separable Gaussian runs once when a background changes. It
// operates on bounded premultiplied pixels and releases scratch storage here.
fn gaussian_blur(pixels: &mut [u32], w: usize, h: usize, sigma: f32) {
    let radius = (sigma * 3.).ceil() as i32;
    let mut kernel: Vec<f32> = (-radius..=radius)
        .map(|x| (-(x * x) as f32 / (2. * sigma * sigma)).exp())
        .collect();
    let sum: f32 = kernel.iter().sum();
    for k in &mut kernel {
        *k /= sum;
    }
    let mut scratch = vec![0; pixels.len()];
    for vertical in [false, true] {
        let (source, target): (&[u32], &mut [u32]) = if vertical {
            (&scratch, pixels)
        } else {
            (pixels, &mut scratch)
        };
        for y in 0..h {
            for x in 0..w {
                let mut channels = [0f32; 4];
                for (index, weight) in kernel.iter().enumerate() {
                    let delta = index as i32 - radius;
                    let (sx, sy) = if vertical {
                        (x, (y as i32 + delta).clamp(0, h as i32 - 1) as usize)
                    } else {
                        ((x as i32 + delta).clamp(0, w as i32 - 1) as usize, y)
                    };
                    let p = source[sy * w + sx];
                    for (channel, value) in channels.iter_mut().enumerate() {
                        *value += ((p >> (channel * 8)) & 255) as f32 * weight;
                    }
                }
                target[y * w + x] = channels.iter().enumerate().fold(0, |out, (n, v)| {
                    out | (v.round().clamp(0., 255.) as u32) << (n * 8)
                });
            }
        }
    }
}
unsafe fn release(p: *mut c_void) {
    if !p.is_null() {
        let table = *(p as *const *const usize);
        let f: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(*table.add(2));
        f(p);
    }
}
impl Drop for Image {
    fn drop(&mut self) {
        unsafe {
            GdipDisposeImage(self.raw);
            release(self.stream);
        }
    }
}
pub struct Canvas {
    pub w: i32,
    pub h: i32,
    pub scale: f32,
    pub dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    image: Gp,
    g: Gp,
    fonts: HashMap<(u32, bool, bool), Gp>,
    family: Gp,
    family_name: String,
    glyph_family: Gp,
}
impl Canvas {
    pub fn new(w: i32, h: i32, scale: f32) -> Result<Self, String> {
        unsafe {
            let dc = CreateCompatibleDC(ptr::null_mut());
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = w;
            info.bmiHeader.biHeight = -h;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biCompression = BI_RGB;
            let mut bits = ptr::null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
            if bitmap.is_null() {
                DeleteDC(dc);
                return Err("无法创建绘图缓冲区".into());
            }
            let old = SelectObject(dc, bitmap);
            let mut image = ptr::null_mut();
            let mut g = ptr::null_mut();
            if GdipCreateBitmapFromScan0(w, h, w * 4, 0x000e200b, bits as *mut u8, &mut image) != 0
                || GdipGetImageGraphicsContext(image, &mut g) != 0
            {
                if !g.is_null() {
                    GdipDeleteGraphics(g);
                }
                if !image.is_null() {
                    GdipDisposeImage(image);
                }
                SelectObject(dc, old);
                DeleteObject(bitmap);
                DeleteDC(dc);
                return Err("无法创建透明画布".into());
            }
            GdipSetSmoothingMode(g, 4);
            GdipSetPixelOffsetMode(g, 4);
            GdipSetTextRenderingHint(g, 4);
            let mut family = ptr::null_mut();
            let mut glyph_family = ptr::null_mut();
            GdipCreateFontFamilyFromName(
                wide("Microsoft YaHei UI").as_ptr(),
                ptr::null_mut(),
                &mut family,
            );
            GdipCreateFontFamilyFromName(
                wide("Segoe MDL2 Assets").as_ptr(),
                ptr::null_mut(),
                &mut glyph_family,
            );
            Ok(Self {
                w,
                h,
                scale,
                dc,
                bitmap,
                old,
                bits: bits as *mut u32,
                image,
                g,
                fonts: HashMap::new(),
                family,
                family_name: "Microsoft YaHei UI".into(),
                glyph_family,
            })
        }
    }
    pub fn clear(&mut self, color: u32) {
        unsafe {
            GdipGraphicsClear(self.g, color);
        }
    }
    pub fn set_font_family(&mut self, name: &str) {
        if self.family_name == name {
            return;
        }
        unsafe {
            let mut family = ptr::null_mut();
            if GdipCreateFontFamilyFromName(wide(name).as_ptr(), ptr::null_mut(), &mut family) != 0
                || family.is_null()
            {
                return;
            }
            self.fonts.retain(|(_, _, glyph), font| {
                if !*glyph {
                    GdipDeleteFont(*font);
                }
                *glyph
            });
            GdipDeleteFontFamily(self.family);
            self.family = family;
            self.family_name = name.into();
        }
    }
    pub fn rect(&self, r: Rect, color: u32) {
        unsafe {
            let mut b = ptr::null_mut();
            GdipCreateSolidFill(color, &mut b);
            GdipFillRectangle(
                self.g,
                b,
                r.x * self.scale,
                r.y * self.scale,
                r.w * self.scale,
                r.h * self.scale,
            );
            GdipDeleteBrush(b);
        }
    }
    pub fn round(&self, r: Rect, radius: f32, color: u32) {
        if radius <= 0. {
            self.rect(r, color);
            return;
        }
        unsafe {
            let mut b = ptr::null_mut();
            GdipCreateSolidFill(color, &mut b);
            self.fill_round(r, radius, b);
            GdipDeleteBrush(b);
        }
    }
    fn fill_round(&self, r: Rect, radius: f32, brush: Gp) {
        unsafe {
            let s = self.scale;
            let (x, y, w, h) = (r.x * s, r.y * s, r.w * s, r.h * s);
            let d = (radius * 2. * s).min(w).min(h).max(0.1);
            let mut p = ptr::null_mut();
            GdipCreatePath(0, &mut p);
            GdipAddPathArc(p, x, y, d, d, 180., 90.);
            GdipAddPathArc(p, x + w - d, y, d, d, 270., 90.);
            GdipAddPathArc(p, x + w - d, y + h - d, d, d, 0., 90.);
            GdipAddPathArc(p, x, y + h - d, d, d, 90., 90.);
            GdipClosePathFigure(p);
            GdipFillPath(self.g, brush, p);
            GdipDeletePath(p);
        }
    }
    pub fn circle(&self, r: Rect, color: u32) {
        unsafe {
            let mut b = ptr::null_mut();
            GdipCreateSolidFill(color, &mut b);
            GdipFillEllipse(
                self.g,
                b,
                r.x * self.scale,
                r.y * self.scale,
                r.w * self.scale,
                r.h * self.scale,
            );
            GdipDeleteBrush(b);
        }
    }
    pub fn shadow(&self, r: Rect, radius: f32, opacity: f32) {
        for i in (1..=8).rev() {
            let d = i as f32;
            self.round(
                Rect::new(r.x - d, r.y - d + 3., r.w + d * 2., r.h + d * 2.),
                radius + d,
                ((opacity * 0.25).round() as u32).min(18) << 24,
            );
        }
    }
    pub fn stroke_round(&self, r: Rect, radius: f32, width: f32, color: u32) {
        if width <= 0. {
            return;
        }
        unsafe {
            let s = self.scale;
            let (x, y, w, h) = (r.x * s, r.y * s, r.w * s, r.h * s);
            let d = (radius * 2. * s).min(w).min(h).max(0.1);
            let mut p = ptr::null_mut();
            let mut pen = ptr::null_mut();
            GdipCreatePath(0, &mut p);
            GdipAddPathArc(p, x, y, d, d, 180., 90.);
            GdipAddPathArc(p, x + w - d, y, d, d, 270., 90.);
            GdipAddPathArc(p, x + w - d, y + h - d, d, d, 0., 90.);
            GdipAddPathArc(p, x, y + h - d, d, d, 90., 90.);
            GdipClosePathFigure(p);
            GdipCreatePen1(color, width * s, 2, &mut pen);
            GdipDrawPath(self.g, pen, p);
            GdipDeletePen(pen);
            GdipDeletePath(p);
        }
    }
    pub fn save_transform(&self) -> u32 {
        let mut state = 0;
        unsafe {
            GdipSaveGraphics(self.g, &mut state);
        }
        state
    }
    pub fn restore_transform(&self, state: u32) {
        unsafe {
            GdipRestoreGraphics(self.g, state);
        }
    }
    pub fn translate(&self, x: f32, y: f32) {
        unsafe {
            GdipTranslateWorldTransform(self.g, x * self.scale, y * self.scale, 0);
        }
    }
    pub fn scale_about(&self, x: f32, y: f32, factor: f32) {
        unsafe {
            GdipTranslateWorldTransform(self.g, x * self.scale, y * self.scale, 0);
            GdipScaleWorldTransform(self.g, factor, factor, 0);
            GdipTranslateWorldTransform(self.g, -x * self.scale, -y * self.scale, 0);
        }
    }
    pub fn clip(&self, r: Rect) {
        unsafe {
            GdipSetClipRect(
                self.g,
                r.x * self.scale,
                r.y * self.scale,
                r.w * self.scale,
                r.h * self.scale,
                0,
            );
        }
    }
    pub fn measure_text(&mut self, text: &str, size: f32, max_width: f32) -> (f32, f32) {
        unsafe {
            let key = ((size * self.scale * 10.) as u32, false, false);
            let font = *self.fonts.entry(key).or_insert_with(|| {
                let mut f = ptr::null_mut();
                GdipCreateFont(self.family, size * self.scale, 0, 2, &mut f);
                f
            });
            let layout = RectF {
                x: 0.,
                y: 0.,
                w: max_width * self.scale,
                h: 10000.,
            };
            let mut bounds = RectF {
                x: 0.,
                y: 0.,
                w: 0.,
                h: 0.,
            };
            let txt = wide(text);
            let mut format = ptr::null_mut();
            GdipCreateStringFormat(0, 0, &mut format);
            GdipMeasureString(
                self.g,
                txt.as_ptr(),
                (txt.len() - 1) as i32,
                font,
                &layout,
                format,
                &mut bounds,
                ptr::null_mut(),
                ptr::null_mut(),
            );
            GdipDeleteStringFormat(format);
            (bounds.w / self.scale, bounds.h / self.scale)
        }
    }
    pub fn wrapped_text(&mut self, text: &str, r: Rect, size: f32, color: u32, align: i32) {
        self.draw_text_format(text, r, size, color, false, align, false, 0);
    }
    pub fn text(&mut self, text: &str, r: Rect, size: f32, color: u32, bold: bool, align: i32) {
        self.draw_text(text, r, size, color, bold, align, false);
    }
    pub fn glyph(&mut self, text: &str, r: Rect, size: f32, color: u32) {
        self.draw_text(text, r, size, color, false, 1, true);
    }
    fn draw_text(
        &mut self,
        text: &str,
        r: Rect,
        size: f32,
        color: u32,
        bold: bool,
        align: i32,
        glyph: bool,
    ) {
        self.draw_text_format(text, r, size, color, bold, align, glyph, 0x1000);
    }
    fn draw_text_format(
        &mut self,
        text: &str,
        r: Rect,
        size: f32,
        color: u32,
        bold: bool,
        align: i32,
        glyph: bool,
        flags: i32,
    ) {
        unsafe {
            let key = ((size * self.scale * 10.) as u32, bold, glyph);
            let font = *self.fonts.entry(key).or_insert_with(|| {
                let mut f = ptr::null_mut();
                GdipCreateFont(
                    if glyph {
                        self.glyph_family
                    } else {
                        self.family
                    },
                    size * self.scale,
                    if bold { 1 } else { 0 },
                    2,
                    &mut f,
                );
                f
            });
            let mut b = ptr::null_mut();
            let mut format = ptr::null_mut();
            GdipCreateSolidFill(color, &mut b);
            GdipCreateStringFormat(flags, 0, &mut format);
            GdipSetStringFormatTrimming(format, 3);
            GdipSetStringFormatAlign(format, align);
            let rect = RectF {
                x: r.x * self.scale,
                y: r.y * self.scale,
                w: r.w * self.scale,
                h: r.h * self.scale,
            };
            let txt = wide(text);
            GdipDrawString(
                self.g,
                txt.as_ptr(),
                (txt.len() - 1) as i32,
                font,
                &rect,
                format,
                b,
            );
            GdipDeleteStringFormat(format);
            GdipDeleteBrush(b);
        }
    }
    pub fn image(&self, image: &Image, r: Rect) {
        unsafe {
            GdipDrawImageRectI(
                self.g,
                image.raw,
                (r.x * self.scale) as i32,
                (r.y * self.scale) as i32,
                (r.w * self.scale) as i32,
                (r.h * self.scale) as i32,
            );
        }
    }
    pub fn image_cover_round(&self, image: &Image, r: Rect, radius: f32) {
        let (w, h) = image.dimensions();
        let (w, h) = (w as f32, h as f32);
        let s = self.scale;
        let scale = (r.w * s / w).max(r.h * s / h);
        let x = r.x * s + (r.w * s - w * scale) / 2.;
        let y = r.y * s + (r.h * s - h * scale) / 2.;
        unsafe {
            const WRAP_TILE_FLIP_XY: i32 = 3;
            const MATRIX_APPEND: i32 = 1;
            let mut brush = ptr::null_mut();
            if GdipCreateTexture(image.raw, WRAP_TILE_FLIP_XY, &mut brush) == 0 {
                if GdipScaleTextureTransform(brush, scale, scale, MATRIX_APPEND) == 0
                    && GdipTranslateTextureTransform(brush, x, y, MATRIX_APPEND) == 0
                {
                    // Filling the path antialiases the rounded edge; clipping to
                    // a GDI+ path would give the wallpaper a hard, jagged edge.
                    self.fill_round(r, radius, brush);
                }
                GdipDeleteBrush(brush);
            }
        }
    }
    pub fn raw_pixels(&mut self, pixels: &[u32]) {
        assert_eq!(pixels.len(), (self.w * self.h) as usize);
        unsafe {
            ptr::copy_nonoverlapping(pixels.as_ptr(), self.bits, pixels.len());
        }
    }
    #[cfg(test)]
    pub fn pixel(&self, x: usize, y: usize) -> u32 {
        assert!(x < self.w as usize && y < self.h as usize);
        unsafe { *self.bits.add(y * self.w as usize + x) }
    }
    /// Cache a mirror of the edge-facing portion with a premultiplied fade.
    /// This happens only after an icon/appearance change, never each frame.
    pub fn reflection(&self, side: &str, opacity: f32, length: f32) -> Option<Image> {
        let vertical = matches!(side, "left" | "right");
        let depth = ((if vertical { self.w } else { self.h }) as f32 * length / 100.)
            .round()
            .max(1.) as i32;
        let (w, h) = if vertical {
            (depth, self.h)
        } else {
            (self.w, depth)
        };
        let source = unsafe { std::slice::from_raw_parts(self.bits, (self.w * self.h) as usize) };
        let mut pixels = vec![0u32; (w * h) as usize];
        for y in 0..h {
            for x in 0..w {
                let distance = match side {
                    "top" => h - 1 - y,
                    "left" => w - 1 - x,
                    "right" => x,
                    _ => y,
                };
                let (sx, sy) = match side {
                    "top" => (x, h - 1 - y),
                    "left" => (w - 1 - x, y),
                    "right" => (self.w - 1 - x, y),
                    _ => (x, self.h - 1 - y),
                };
                let p = source[(sy * self.w + sx) as usize];
                let a = (opacity / 100.) * (1. - distance as f32 / depth as f32).powf(1.5);
                // All BGRA channels must fade together because source is PARGB.
                pixels[(y * w + x) as usize] = [0, 8, 16, 24].into_iter().fold(0, |v, shift| {
                    v | ((((p >> shift) & 255) as f32 * a).round() as u32) << shift
                });
            }
        }
        Image::pixels(w, h, pixels)
    }
    pub fn present(&self, window: HWND, layered: bool) {
        if layered {
            self.present_alpha(window, 255);
            return;
        }
        unsafe {
            let dc = GetDC(window);
            BitBlt(dc, 0, 0, self.w, self.h, self.dc, 0, 0, SRCCOPY);
            ReleaseDC(window, dc);
        }
    }
    /// Copy an already rasterized frame without redrawing its text and paths.
    pub fn copy_from(&mut self, source: &Canvas) {
        assert_eq!((self.w, self.h), (source.w, source.h));
        unsafe {
            GdipFlush(source.g, 1);
            GdipFlush(self.g, 1);
            ptr::copy_nonoverlapping(source.bits, self.bits, (self.w * self.h) as usize);
        }
    }
    /// Composite a cached, premultiplied tile at native pixel size. The clip
    /// keeps the fixed toolbar and footer intact during scrolling/transitions.
    pub fn composite(
        &mut self,
        source: &Canvas,
        source_y: i32,
        x: i32,
        y: i32,
        height: i32,
        clip: Rect,
    ) {
        unsafe {
            GdipFlush(source.g, 1);
            GdipFlush(self.g, 1);
            let state = SaveDC(self.dc);
            IntersectClipRect(
                self.dc,
                (clip.x * self.scale).round() as i32,
                (clip.y * self.scale).round() as i32,
                ((clip.x + clip.w) * self.scale).round() as i32,
                ((clip.y + clip.h) * self.scale).round() as i32,
            );
            AlphaBlend(
                self.dc,
                x,
                y,
                source.w,
                height,
                source.dc,
                0,
                source_y,
                source.w,
                height,
                BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                },
            );
            GdiFlush();
            RestoreDC(self.dc, state);
        }
    }
    pub fn present_alpha(&self, window: HWND, alpha: u8) {
        unsafe {
            let size = SIZE {
                cx: self.w,
                cy: self.h,
            };
            let source = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: alpha,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            UpdateLayeredWindow(
                window,
                ptr::null_mut(),
                ptr::null(),
                &size,
                self.dc,
                &source,
                0,
                &blend,
                ULW_ALPHA,
            );
        }
    }
    pub fn save_png(&self, path: &std::path::Path) -> Result<(), String> {
        unsafe {
            // Standard PNG encoder CLSID. No codec discovery or external process is needed.
            let clsid: [u8; 16] = [
                0x06, 0xf4, 0x7c, 0x55, 0x04, 0x1a, 0xd3, 0x11, 0x9a, 0x73, 0x00, 0x00, 0xf8, 0x1e,
                0xf3, 0x2e,
            ];
            if GdipSaveImageToFile(
                self.image,
                wide(&path.to_string_lossy()).as_ptr(),
                clsid.as_ptr(),
                ptr::null(),
            ) == 0
            {
                Ok(())
            } else {
                Err("PNG 编码失败".into())
            }
        }
    }
}
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            for f in self.fonts.values() {
                GdipDeleteFont(*f);
            }
            GdipDeleteFontFamily(self.family);
            GdipDeleteFontFamily(self.glyph_family);
            GdipDeleteGraphics(self.g);
            GdipDisposeImage(self.image);
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gaussian_and_opacity_preserve_premultiplied_color() {
        let _engine = Engine::start().unwrap();
        let mut image = Image::pixels(9, 9, vec![0xff804020; 81]).unwrap();
        image.background_effects(2., 50.);
        assert!(image
            ._pixels
            .as_ref()
            .unwrap()
            .iter()
            .all(|p| *p == 0x80402010));
        let mut pixels = vec![0xff000000; 81];
        pixels[40] = 0xffffffff;
        gaussian_blur(&mut pixels, 9, 9, 1.);
        assert!(pixels[40] & 255 < 255 && pixels[40] & 255 > 0);
        assert_eq!(pixels[39], pixels[41]);
        assert_eq!(pixels[31], pixels[49]);
        assert_eq!(pixels[39], pixels[31]);
        assert!(pixels.iter().all(|p| p >> 24 == 255));
    }
    #[test]
    fn decoded_images_release_stream_and_keep_only_bounded_pixels() {
        let _engine = Engine::start().unwrap();
        let image = Image::bytes_sized(crate::background::BUILTINS[0], 192).unwrap();
        assert!(image.stream.is_null());
        let (w, h) = image.dimensions();
        assert_eq!(w.max(h), 192);
        assert_eq!(image._pixels.as_ref().unwrap().len(), (w * h) as usize);
        let small = Image::bytes_sized(crate::background::BUILTINS[0], 2048).unwrap();
        assert!(small.stream.is_null());
    }
    #[test]
    fn reflections_mirror_content_and_fade_premultiplied_alpha() {
        let _engine = Engine::start().unwrap();
        let mut c = Canvas::new(8, 8, 1.).unwrap();
        let pixels: Vec<u32> = (0..8)
            .flat_map(|y| (0..8).map(move |x| 0xff000000 | (y * 24) << 16 | x * 24))
            .collect();
        c.raw_pixels(&pixels);
        for side in ["top", "bottom", "left", "right"] {
            let reflection = c.reflection(side, 50., 50.).unwrap();
            let p = reflection._pixels.as_ref().unwrap();
            assert_eq!(p.len(), 32);
            assert!(p
                .iter()
                .all(|p| [0, 8, 16].into_iter().all(|s| (p >> s) & 255 <= p >> 24)));
            let (near, far) = match side {
                "top" => (24, 0),
                "bottom" => (0, 24),
                "left" => (3, 0),
                _ => (0, 3),
            };
            assert!((p[near] >> 24) > (p[far] >> 24));
            if side == "bottom" {
                assert_eq!((p[0] >> 16) & 255, 84);
            }
            if side == "right" {
                assert_eq!(p[0] & 255, 84);
            }
        }
    }
    #[test]
    fn native_icons_keep_transparent_edges_and_premultiplied_channels() {
        let _engine = Engine::start().unwrap();
        let icon = unsafe { LoadIconW(ptr::null_mut(), IDI_APPLICATION) };
        assert!(!icon.is_null());
        let image = Image::icon(icon).unwrap();
        let pixels = image._pixels.as_ref().unwrap();
        assert!(pixels.iter().any(|p| *p == 0));
        assert!(pixels.iter().any(|p| *p >> 24 > 200));
        assert!(pixels.iter().all(|p| [0, 8, 16]
            .into_iter()
            .all(|shift| (*p >> shift) & 255 <= *p >> 24)));
    }
}
