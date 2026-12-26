//! Vẽ ghi chú và giao diện bằng GDI/GDI+ có sẵn trong Windows.
use crate::annotation::{round, Annotation, Tool, P};
use crate::image::{mosaic, push_number, Rect};
use alloc::vec::Vec;
use core::mem::{size_of, zeroed};
use core::ptr::{null, null_mut};
use windows_sys::core::{w, PCWSTR};
use windows_sys::Win32::Foundation::{POINT, SIZE};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Graphics::GdiPlus::*;

pub const RED: u32 = 0xFFFF2E2E;
pub const WHITE: u32 = 0xFFFFFFFF;
pub const ACCENT: u32 = 0xFF0A84FF;
pub const PANEL: u32 = 0xFF212121;
/// Đo và lấy nét chữ ở cỡ lớn hơn rồi thu lại, vì GDI làm tròn về số nguyên.
const FINE: f32 = 16.0;
const NEWLINE: u16 = 10;
const FACE: PCWSTR = w!("Segoe UI");

/// Ảnh 32 bit trong bộ nhớ, hàng trên trước.
pub struct Bitmap {
    pub dc: HDC,
    bitmap: HBITMAP,
    pixels: *const u32,
    pub w: i32,
    pub h: i32,
}

impl Bitmap {
    pub unsafe fn new(w: i32, h: i32) -> Option<Bitmap> {
        let mut info: BITMAPINFO = zeroed();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = w;
        info.bmiHeader.biHeight = -h; // âm: hàng trên trước
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut pixels = null_mut();
        let bitmap = CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut pixels, null_mut(), 0);
        if bitmap.is_null() { return None }
        let dc = CreateCompatibleDC(null_mut());
        SelectObject(dc, bitmap);
        Some(Bitmap { dc, bitmap, pixels: pixels as *const u32, w, h })
    }

    pub fn pixels(&self) -> &[u32] {
        unsafe {
            GdiFlush();
            core::slice::from_raw_parts(self.pixels, self.w as usize * self.h as usize)
        }
    }
}

impl Drop for Bitmap {
    fn drop(&mut self) {
        unsafe {
            DeleteDC(self.dc);
            DeleteObject(self.bitmap);
        }
    }
}

// MARK: Chữ

unsafe fn font(px: f32, weight: FONT_WEIGHT, face: PCWSTR) -> HFONT {
    CreateFontW(-round(px), 0, 0, 0, weight as i32, 0, 0, 0, DEFAULT_CHARSET as _, OUT_DEFAULT_PRECIS as _,
                CLIP_DEFAULT_PRECIS as _, CLEARTYPE_QUALITY as _, 0, face)
}

/// Font của ghi chú ở cỡ thật, cho ô gõ chữ.
pub unsafe fn note_font(px: f32) -> HFONT {
    font(px, FW_BOLD, FACE)
}

/// Chọn font cỡ lớn vào `dc`, chạy `f` với chiều cao dòng, rồi trả lại như cũ.
unsafe fn with_font<T>(dc: HDC, px: f32, face: PCWSTR, f: impl FnOnce(i32) -> T) -> T {
    let font = font(px * FINE, FW_BOLD, face);
    let old = SelectObject(dc, font);
    let mut metrics: TEXTMETRICW = zeroed();
    GetTextMetricsW(dc, &mut metrics);
    let result = f(metrics.tmHeight);
    SelectObject(dc, old);
    DeleteObject(font);
    result
}

fn trim(line: &[u16]) -> &[u16] {
    line.strip_suffix(&[13]).unwrap_or(line)
}

unsafe fn width(dc: HDC, text: &[u16]) -> i32 {
    let mut size: SIZE = zeroed();
    GetTextExtentPoint32W(dc, text.as_ptr(), text.len() as i32, &mut size);
    size.cx
}

pub unsafe fn measure(dc: HDC, text: &[u16], px: f32) -> (f32, f32) {
    with_font(dc, px, FACE, |height| {
        let (mut w, mut lines) = (0, 0);
        for line in text.split(|c| *c == NEWLINE) {
            w = w.max(width(dc, trim(line)));
            lines += 1;
        }
        ((w as f32 / FINE).max(4.0), (lines * height) as f32 / FINE)
    })
}

/// Vị trí con trỏ trước ký tự `at`, tính từ góc trên trái của chữ, và chiều cao dòng.
pub unsafe fn caret(dc: HDC, text: &[u16], px: f32, at: usize) -> (f32, f32, f32) {
    let before = &text[..at.min(text.len())];
    let line = before.iter().filter(|c| **c == NEWLINE).count() as i32;
    let start = before.iter().rposition(|c| *c == NEWLINE).map_or(0, |i| i + 1);
    with_font(dc, px, FACE, |height| {
        (width(dc, trim(&before[start..])) as f32 / FINE, (line * height) as f32 / FINE, height as f32 / FINE)
    })
}

/// Ký tự gần điểm (x, y) nhất, để đặt con trỏ bằng chuột.
pub unsafe fn index_at(dc: HDC, text: &[u16], px: f32, x: f32, y: f32) -> usize {
    with_font(dc, px, FACE, |height| {
        let row = (y * FINE) as i32 / height.max(1);
        let (mut start, mut last) = (0, 0);
        for (i, line) in text.split(|c| *c == NEWLINE).enumerate() {
            last = start;
            if i as i32 >= row { break }
            start += line.len() + 1;
        }
        let line = trim(text[last..].split(|c| *c == NEWLINE).next().unwrap_or(&[]));
        let mut n = 0;
        while n < line.len() && (width(dc, &line[..n]) + width(dc, &line[..n + 1])) as f32 / 2.0 < x * FINE { n += 1 }
        if n < line.len() && line[n] & 0xFC00 == 0xDC00 { n += 1 } // không cắt đôi emoji
        last + n
    })
}

// MARK: Hình

pub struct Path(*mut GpPath);

impl Drop for Path {
    fn drop(&mut self) { unsafe { GdipDeletePath(self.0); } }
}

impl Path {
    unsafe fn new() -> Path {
        let mut path = null_mut();
        GdipCreatePath(FillModeWinding, &mut path);
        Path(path)
    }

    pub unsafe fn polygon(points: &[P]) -> Path {
        let path = Path::new();
        GdipAddPathPolygon(path.0, points.as_ptr() as *const PointF, points.len() as i32);
        path
    }

    /// Đường gấp khúc hở.
    unsafe fn lines(points: &[P]) -> Path {
        let path = Path::new();
        GdipAddPathLine2(path.0, points.as_ptr() as *const PointF, points.len() as i32);
        path
    }

    pub unsafe fn circle(c: P, r: f32) -> Path {
        let path = Path::new();
        GdipAddPathEllipse(path.0, c.x - r, c.y - r, r * 2.0, r * 2.0);
        path
    }

    pub unsafe fn rounded([l, t, r, b]: [f32; 4], radius: f32) -> Path {
        let path = Path::new();
        let d = (radius * 2.0).min(r - l).min(b - t);
        if d < 0.1 {
            GdipAddPathRectangle(path.0, l, t, r - l, b - t);
            return path;
        }
        GdipAddPathArc(path.0, l, t, d, d, 180.0, 90.0);
        GdipAddPathArc(path.0, r - d, t, d, d, 270.0, 90.0);
        GdipAddPathArc(path.0, r - d, b - d, d, d, 0.0, 90.0);
        GdipAddPathArc(path.0, l, b - d, d, d, 90.0, 90.0);
        GdipClosePathFigure(path.0);
        path
    }

    /// Nét của chữ, góc trên trái ở `at`. `dc` không được là nơi đang vẽ bằng GDI+.
    pub unsafe fn text(dc: HDC, text: &[u16], px: f32, face: PCWSTR, at: P) -> Path {
        let (points, kinds) = with_font(dc, px, face, |height| {
            SetBkMode(dc, TRANSPARENT as _); // không thì khung nền cũng thành nét
            BeginPath(dc);
            for (i, line) in text.split(|c| *c == NEWLINE).enumerate() {
                let line = trim(line);
                TextOutW(dc, 0, i as i32 * height, line.as_ptr(), line.len() as i32);
            }
            EndPath(dc);
            let n = GetPath(dc, null_mut(), null_mut(), 0).max(0);
            let mut points: Vec<POINT> = Vec::new();
            points.resize(n as usize, POINT { x: 0, y: 0 });
            let mut kinds: Vec<u8> = Vec::new();
            kinds.resize(n as usize, 0);
            if n > 0 { GetPath(dc, points.as_mut_ptr(), kinds.as_mut_ptr(), n); }
            AbortPath(dc);
            (points, kinds)
        });
        if points.is_empty() { return Path::new() }
        let points: Vec<P> = points.iter().map(|p| P { x: at.x + p.x as f32 / FINE, y: at.y + p.y as f32 / FINE }).collect();
        // GDI: 6 = bắt đầu, 2 = thẳng, 4 = cong, +1 = khép. GDI+: 0, 1, 3, +0x80.
        let kinds: Vec<u8> = kinds.iter().map(|k| match k & 6 { 6 => 0, 2 => 1, _ => 3 } | (k & 1) << 7).collect();
        let mut path = null_mut();
        GdipCreatePath2(points.as_ptr() as *const PointF, kinds.as_ptr(), points.len() as i32, FillModeWinding, &mut path);
        Path(path)
    }

    /// Chữ nằm giữa điểm `c`.
    unsafe fn centered(dc: HDC, text: &[u16], px: f32, face: PCWSTR, c: P) -> Path {
        let (w, h) = with_font(dc, px, face, |height| (width(dc, text) as f32 / FINE, height as f32 / FINE));
        Path::text(dc, text, px, face, P { x: c.x - w / 2.0, y: c.y - h / 2.0 })
    }
}

/// Bút vẽ GDI+ trên một DC, gốc tọa độ là góc trên trái của ảnh chụp. Khi còn mở thì không vẽ GDI lên DC đó.
pub struct Canvas {
    g: *mut GpGraphics,
    text_dc: HDC,
}

impl Drop for Canvas {
    fn drop(&mut self) { unsafe { GdipDeleteGraphics(self.g); } }
}

impl Canvas {
    pub unsafe fn new(dc: HDC, text_dc: HDC, x: i32, y: i32) -> Canvas {
        let mut g = null_mut();
        GdipCreateFromHDC(dc, &mut g);
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        GdipTranslateWorldTransform(g, -x as f32, -y as f32, MatrixOrderPrepend);
        Canvas { g, text_dc }
    }

    pub unsafe fn fill(&self, path: &Path, color: u32) {
        let mut brush = null_mut();
        GdipCreateSolidFill(color, &mut brush);
        GdipFillPath(self.g, brush as *mut GpBrush, path.0);
        GdipDeleteBrush(brush as *mut GpBrush);
    }

    pub unsafe fn stroke(&self, path: &Path, color: u32, width: f32) {
        self.pen(path, color, width, false);
    }

    pub unsafe fn dashed(&self, path: &Path, color: u32, width: f32) {
        self.pen(path, color, width, true);
    }

    unsafe fn pen(&self, path: &Path, color: u32, width: f32, dashed: bool) {
        let mut pen = null_mut();
        GdipCreatePen1(color, width, UnitPixel, &mut pen);
        GdipSetPenLineJoin(pen, LineJoinRound);
        if dashed {
            GdipSetPenDashStyle(pen, DashStyleDash);
        } else {
            GdipSetPenStartCap(pen, LineCapRound);
            GdipSetPenEndCap(pen, LineCapRound);
        }
        GdipDrawPath(self.g, pen, path.0);
        GdipDeletePen(pen);
    }

    /// Bóng mềm: chồng vài nét đen mờ, càng ra ngoài càng nhạt. `width` là bề dày nét của hình.
    unsafe fn shadow(&self, path: &Path, width: f32, scale: f32) {
        GdipTranslateWorldTransform(self.g, 0.0, 1.5 * scale, MatrixOrderPrepend);
        for spread in [1.5, 3.0, 4.5, 6.0] { self.stroke(path, 0x1C000000, width + spread * scale) }
        GdipTranslateWorldTransform(self.g, 0.0, -1.5 * scale, MatrixOrderPrepend);
    }

    pub unsafe fn dot(&self, p: P, r: f32, scale: f32) {
        let path = Path::circle(p, r * scale);
        self.fill(&path, WHITE);
        self.stroke(&path, ACCENT, 1.5 * scale);
    }

    /// Mọi ghi chú trừ vùng làm mờ, chỉ vẽ trong `region`.
    pub unsafe fn annotations(&self, items: &[Annotation], region: Rect) {
        GdipSetClipRectI(self.g, region.x, region.y, region.w, region.h, CombineModeReplace);
        let mut number = 0;
        for item in items {
            if item.tool == Tool::Number { number += 1 }
            self.annotation(item, number);
        }
        GdipResetClip(self.g);
    }

    unsafe fn annotation(&self, item: &Annotation, number: u32) {
        let k = item.scale;
        match item.tool {
            Tool::Arrow => {
                let path = Path::polygon(&item.arrow());
                self.shadow(&path, 1.5 * k, k);
                self.stroke(&path, RED, 1.5 * k);
                self.fill(&path, RED);
            }
            Tool::Rect => {
                let path = Path::rounded(item.bounds(), item.line() * 1.25);
                self.shadow(&path, item.line(), k);
                self.stroke(&path, RED, item.line());
            }
            Tool::Number => {
                let path = Path::circle(item.a, item.radius());
                self.shadow(&path, 0.0, k);
                self.fill(&path, RED);
                let mut text = Vec::new();
                push_number(&mut text, number, 1);
                let px = item.radius() * if number > 9 { 1.05 } else { 1.25 };
                self.fill(&self.label(&text, px, item.a), WHITE);
            }
            Tool::Text => {
                let path = Path::text(self.text_dc, &item.text, item.font(), FACE, item.a);
                let outline = (item.font() * 0.17).max(3.0 * k);
                self.shadow(&path, outline, k);
                self.stroke(&path, WHITE, outline);
                self.fill(&path, RED);
            }
            Tool::Blur | Tool::Select => {}
        }
    }

    /// Chữ số hoặc chữ in hoa, căn giữa theo mắt nhìn: Segoe UI để chừa phía trên nhiều hơn phía dưới.
    unsafe fn label(&self, text: &[u16], px: f32, c: P) -> Path {
        Path::centered(self.text_dc, text, px, FACE, P { x: c.x, y: c.y - px * 0.064 })
    }

    /// Hình trên nút `i` của thanh công cụ, giữa điểm `c`.
    pub unsafe fn icon(&self, i: usize, c: P, k: f32, color: u32) {
        let at = |x: f32, y: f32| P { x: c.x + x * k, y: c.y + y * k };
        let frame = |l: f32, t: f32, r: f32, b: f32| [c.x + l * k, c.y + t * k, c.x + r * k, c.y + b * k];
        let line = 1.6 * k;
        match i {
            0 => {
                let points = [(-5.0, -8.0), (-5.0, 6.0), (-1.7, 3.0), (0.4, 7.7), (2.8, 6.6), (0.7, 2.1), (5.0, 1.7)];
                self.fill(&Path::polygon(&points.map(|(x, y)| at(x, y))), color);
            }
            1 => {
                self.stroke(&Path::lines(&[at(-6.0, 6.0), at(6.0, -6.0)]), color, line);
                self.stroke(&Path::lines(&[at(-2.0, -6.0), at(6.0, -6.0), at(6.0, 2.0)]), color, line);
            }
            2 => self.fill(&self.label(&[b'T' as u16], 17.0 * k, c), color),
            3 => self.stroke(&Path::rounded(frame(-8.0, -6.0, 8.0, 6.0), 1.5 * k), color, line),
            4 => {
                self.stroke(&Path::rounded(frame(-8.0, -6.0, 8.0, 6.0), 1.5 * k), color, 1.2 * k);
                for (x, y) in [(-8.0, -6.0), (0.0, -6.0), (-4.0, -2.0), (4.0, -2.0), (-8.0, 2.0), (0.0, 2.0)] {
                    self.fill(&Path::rounded(frame(x, y, x + 4.0, y + 4.0), 0.0), color);
                }
            }
            5 => {
                self.fill(&Path::circle(c, 8.0 * k), color);
                self.fill(&self.label(&[b'1' as u16], 11.0 * k, c), PANEL);
            }
            6..=8 => self.fill(&Path::circle(c, [2.5, 4.0, 6.0][i - 6] * k), color),
            // Hoàn tác, làm lại, đóng, lưu, upload, copy: font icon có sẵn từ Windows 10.
            _ => {
                let glyph = [0xE7A7, 0xE7A6, 0xE711, 0xE74E, 0xE898, 0xE8C8][i - 9];
                self.fill(&Path::centered(self.text_dc, &[glyph], 15.0 * k, w!("Segoe MDL2 Assets"), c), color);
            }
        }
    }
}

// MARK: GDI

/// Các vùng làm mờ, vẽ bằng GDI trước khi mở `Canvas`. `clip` theo tọa độ ảnh, `dc` có gốc ở (x, y).
pub unsafe fn blurs(dc: HDC, x: i32, y: i32, shot: &Bitmap, items: &[Annotation], clip: Rect) {
    let brush = GetStockObject(DC_BRUSH) as HBRUSH;
    for item in items.iter().filter(|item| item.tool == Tool::Blur) {
        mosaic(shot.pixels(), shot.w, item.rect(), item.block(), clip, |cell, c| {
            let cell = cell.intersect(clip);
            SetDCBrushColor(dc, (c & 0xFF) << 16 | c & 0xFF00 | c >> 16 & 0xFF);
            FillRect(dc, &rect(cell, x, y), brush);
        });
    }
}

pub fn rect(r: Rect, x: i32, y: i32) -> windows_sys::Win32::Foundation::RECT {
    windows_sys::Win32::Foundation::RECT { left: r.x - x, top: r.y - y, right: r.right() - x, bottom: r.bottom() - y }
}

/// Chữ nhỏ của giao diện, cỡ tính theo màn hình 100%.
pub struct Caption {
    font: HFONT,
}

impl Drop for Caption {
    fn drop(&mut self) { unsafe { DeleteObject(self.font); } }
}

impl Caption {
    pub unsafe fn new(scale: f32) -> Caption {
        Caption { font: font(12.0 * scale, FW_SEMIBOLD, FACE) }
    }

    pub unsafe fn size(&self, dc: HDC, text: &[u16]) -> (i32, i32) {
        let old = SelectObject(dc, self.font);
        let mut size: SIZE = zeroed();
        GetTextExtentPoint32W(dc, text.as_ptr(), text.len() as i32, &mut size);
        SelectObject(dc, old);
        (size.cx, size.cy)
    }

    pub unsafe fn draw(&self, dc: HDC, text: &[u16], frame: Rect, x: i32, y: i32) {
        let old = SelectObject(dc, self.font);
        SetTextColor(dc, 0xFFFFFF);
        SetBkMode(dc, TRANSPARENT as _);
        DrawTextW(dc, text.as_ptr(), text.len() as i32, &mut rect(frame, x, y), DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
        SelectObject(dc, old);
    }
}

/// Bật GDI+ trong lúc cần, tắt khi xong.
pub struct GdiPlus(usize);

impl GdiPlus {
    pub unsafe fn start() -> GdiPlus {
        let input = GdiplusStartupInput { GdiplusVersion: 1, DebugEventCallback: 0, SuppressBackgroundThread: 0, SuppressExternalCodecs: 0 };
        let mut token = 0;
        GdiplusStartup(&mut token, &input, null::<GdiplusStartupOutput>() as *mut _);
        GdiPlus(token)
    }
}

impl Drop for GdiPlus {
    fn drop(&mut self) { unsafe { GdiplusShutdown(self.0) } }
}
