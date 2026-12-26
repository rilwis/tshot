//! Xử lý pixel thuần, không gọi Windows. Ảnh nguồn là BGRX, hàng trên trước.
use alloc::vec::Vec;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    /// Từ hai góc, không tính cạnh phải và cạnh dưới.
    pub fn new(x0: i32, y0: i32, x1: i32, y1: i32) -> Rect {
        Rect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 }
    }

    /// Vùng giữa hai điểm, tính cả pixel ở hai đầu, không ra khỏi ảnh `w` × `h`.
    pub fn between(a: (i32, i32), b: (i32, i32), w: i32, h: i32) -> Rect {
        let clamp = |v: i32, max: i32| v.max(0).min(max - 1);
        Rect::new(clamp(a.0.min(b.0), w), clamp(a.1.min(b.1), h), clamp(a.0.max(b.0), w) + 1, clamp(a.1.max(b.1), h) + 1)
    }

    pub fn right(&self) -> i32 { self.x + self.w }
    pub fn bottom(&self) -> i32 { self.y + self.h }
    pub fn is_empty(&self) -> bool { self.w <= 0 || self.h <= 0 }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    pub fn grow(&self, d: i32) -> Rect {
        Rect::new(self.x - d, self.y - d, self.right() + d, self.bottom() + d)
    }

    pub fn union(&self, o: Rect) -> Rect {
        if self.is_empty() { return o }
        if o.is_empty() { return *self }
        Rect::new(self.x.min(o.x), self.y.min(o.y), self.right().max(o.right()), self.bottom().max(o.bottom()))
    }

    pub fn intersect(&self, o: Rect) -> Rect {
        Rect::new(self.x.max(o.x), self.y.max(o.y), self.right().min(o.right()), self.bottom().min(o.bottom()))
    }
}

fn stride(w: i32) -> usize {
    (w as usize * 3 + 3) & !3
}

/// Đổi ảnh rộng `w` thành `CF_DIB` 24 bit (hàng dưới trước).
/// Dùng 24 bit vì nhiều app hiểu nhầm byte alpha bằng 0 của ảnh 32 bit là trong suốt.
pub fn dib(src: &[u32], w: i32) -> Vec<u8> {
    let h = src.len() / w as usize;
    let size = stride(w) * h;
    let mut out = Vec::with_capacity(40 + size);
    out.resize(40, 0);
    out[0] = 40;
    out[4..8].copy_from_slice(&w.to_le_bytes());
    out[8..12].copy_from_slice(&(h as i32).to_le_bytes());
    out[12] = 1; // số mặt phẳng màu
    out[14] = 24;
    out[20..24].copy_from_slice(&(size as u32).to_le_bytes());
    for row in src.chunks_exact(w as usize).rev() {
        for pixel in row { out.extend_from_slice(&pixel.to_le_bytes()[..3]) }
        out.resize((out.len() - 40).next_multiple_of(4) + 40, 0);
    }
    out
}

/// Chia `r` thành các ô cỡ gần `block`, gọi `put` với màu trung bình của từng ô chạm vào `clip`.
pub fn mosaic(src: &[u32], width: i32, r: Rect, block: i32, clip: Rect, mut put: impl FnMut(Rect, u32)) {
    if r.is_empty() || block < 1 { return }
    let image = Rect { x: 0, y: 0, w: width, h: src.len() as i32 / width };
    let count = |length: i32| ((length + block / 2) / block).max(1);
    let (columns, rows) = (count(r.w), count(r.h));
    let at = |i: i32, n: i32, length: i32| (i as i64 * length as i64 / n as i64) as i32;
    for j in 0..rows {
        for i in 0..columns {
            let cell = Rect::new(r.x + at(i, columns, r.w), r.y + at(j, rows, r.h),
                                 r.x + at(i + 1, columns, r.w), r.y + at(j + 1, rows, r.h));
            let part = cell.intersect(image);
            if part.is_empty() || cell.intersect(clip).is_empty() { continue }
            let mut sum = [0u64; 3];
            for y in part.y..part.bottom() {
                for pixel in &src[(y * width + part.x) as usize..][..part.w as usize] {
                    for (k, s) in sum.iter_mut().enumerate() { *s += (pixel >> (8 * k) & 0xFF) as u64 }
                }
            }
            let n = part.w as u64 * part.h as u64;
            put(cell, sum.iter().rev().fold(0, |color, s| color << 8 | ((s + n / 2) / n) as u32));
        }
    }
}

/// Thêm một số nguyên, đệm số 0 cho đủ `digits` chữ số.
pub fn push_number(out: &mut Vec<u16>, value: u32, digits: usize) {
    let mut buffer = [b'0' as u16; 10];
    let (mut v, mut n) = (value, 0);
    while v > 0 || n < digits.max(1) {
        buffer[n] = b'0' as u16 + (v % 10) as u16;
        v /= 10;
        n += 1;
    }
    out.extend(buffer[..n].iter().rev());
}

pub fn push(out: &mut Vec<u16>, text: &str) {
    out.extend(text.encode_utf16());
}

/// "62 KB" hoặc "1.3 MB".
pub fn push_bytes(out: &mut Vec<u16>, bytes: u32) {
    if bytes < 1_000_000 {
        push_number(out, bytes.div_ceil(1000), 1);
        push(out, " KB");
    } else {
        push_number(out, bytes / 1_000_000, 1);
        push(out, ".");
        push_number(out, bytes / 100_000 % 10, 1);
        push(out, " MB");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn between_is_inclusive_and_clamped() {
        assert_eq!(Rect::between((10, 20), (4, 5), 100, 100), Rect { x: 4, y: 5, w: 7, h: 16 });
        assert_eq!(Rect::between((-50, 3), (500, 3), 100, 100), Rect { x: 0, y: 3, w: 100, h: 1 });
    }

    #[test]
    fn dib_is_bottom_up_and_padded() {
        let out = dib(&[1, 2, 3, 0xFF000004, 5, 0x060708], 3);
        assert_eq!(out.len(), 40 + 12 * 2);
        assert_eq!(out[40..52], [4, 0, 0, 5, 0, 0, 8, 7, 6, 0, 0, 0]);
        assert_eq!(out[52..64], [1, 0, 0, 2, 0, 0, 3, 0, 0, 0, 0, 0]);
        assert_eq!((out[0], out[4], out[8], out[12], out[14], out[20]), (40, 3, 2, 1, 24, 24));
    }

    #[test]
    fn mosaic_averages_and_covers_everything() {
        let src: Vec<u32> = (0..100).map(|i| if i % 10 < 5 { 0x000000 } else { 0x0A1428 }).collect();
        let all = Rect::new(0, 0, 10, 10);
        let mut cells = Vec::new();
        mosaic(&src, 10, all, 10, all, |r, c| cells.push((r, c)));
        assert_eq!(cells, [(all, 0x050A14)]);

        let (r, mut area) = (Rect::new(-3, 2, 8, 13), 0); // lòi ra ngoài ảnh
        mosaic(&src, 10, r, 3, r, |c, _| { assert_eq!(c.intersect(r), c); area += c.w * c.h });
        assert!(area <= 121 && area >= 8 * 8);
    }

    #[test]
    fn texts() {
        let text = |f: &dyn Fn(&mut Vec<u16>)| { let mut v = Vec::new(); f(&mut v); String::from_utf16(&v).unwrap() };
        assert_eq!(text(&|v| push_number(v, 0, 1)), "0");
        assert_eq!(text(&|v| push_number(v, 7, 2)), "07");
        assert_eq!(text(&|v| push_number(v, u32::MAX, 1)), "4294967295");
        assert_eq!(text(&|v| push_bytes(v, 61_200)), "62 KB");
        assert_eq!(text(&|v| push_bytes(v, 1_390_000)), "1.3 MB");
    }
}
