//! Một ghi chú và hình học của nó. Tọa độ là pixel trên ảnh chụp; `scale` là tỉ lệ của màn hình (1 = 100%).
use crate::image::Rect;
use alloc::vec::Vec;

#[derive(Clone, Copy, PartialEq, Debug)]
#[repr(C)] // cùng dạng với PointF của GDI+
pub struct P {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tool { Select, Arrow, Text, Rect, Blur, Number }

pub const TOOLS: [Tool; 6] = [Tool::Select, Tool::Arrow, Tool::Text, Tool::Rect, Tool::Blur, Tool::Number];
pub const TOOL_KEYS: &[u8; 6] = b"VATRBN";

#[derive(Clone, PartialEq, Debug)]
pub struct Annotation {
    pub tool: Tool,
    pub a: P, // điểm đầu / góc / tâm số / góc trên trái của chữ
    pub b: P, // điểm cuối / góc đối diện
    pub size: usize, // 0 = S, 1 = M, 2 = L
    pub scale: f32,
    pub text: Vec<u16>,
}

fn sqrt(v: f32) -> f32 {
    extern "C" { fn sqrt(v: f64) -> f64; }
    unsafe { sqrt(v as f64) as f32 }
}

pub fn distance(a: P, b: P) -> f32 {
    sqrt((a.x - b.x) * (a.x - b.x) + (a.y - b.y) * (a.y - b.y))
}

pub fn round(v: f32) -> i32 {
    (if v < 0.0 { v - 0.5 } else { v + 0.5 }) as i32
}

impl Annotation {
    pub fn line(&self) -> f32 {
        self.scale * if self.tool == Tool::Arrow { [4.0, 6.5, 10.0] } else { [2.5, 4.0, 6.0] }[self.size]
    }
    pub fn radius(&self) -> f32 { self.scale * [11.0, 15.0, 21.0][self.size] }
    pub fn font(&self) -> f32 { self.scale * [16.0, 22.0, 32.0][self.size] }
    pub fn block(&self) -> i32 { round(self.scale * [8.0, 12.0, 18.0][self.size]) }

    /// Trái, trên, phải, dưới.
    pub fn bounds(&self) -> [f32; 4] {
        let (a, b, r) = (self.a, self.b, self.radius());
        match self.tool {
            Tool::Number => [a.x - r, a.y - r, a.x + r, a.y + r],
            _ => [a.x.min(b.x), a.y.min(b.y), a.x.max(b.x), a.y.max(b.y)],
        }
    }

    pub fn rect(&self) -> Rect {
        let [l, t, r, b] = self.bounds();
        Rect::new(round(l), round(t), round(r), round(b))
    }

    /// Các điểm kéo để đổi cỡ.
    pub fn handles(&self) -> Vec<P> {
        let (a, b) = (self.a, self.b);
        match self.tool {
            Tool::Arrow => [a, b].into(),
            Tool::Rect | Tool::Blur => [a, P { x: b.x, y: a.y }, b, P { x: a.x, y: b.y }].into(),
            _ => Vec::new(),
        }
    }

    pub fn move_handle(&mut self, i: usize, p: P) {
        if self.tool == Tool::Arrow {
            if i == 0 { self.a = p } else { self.b = p }
            return;
        }
        if i == 0 || i == 3 { self.a.x = p.x } else { self.b.x = p.x }
        if i < 2 { self.a.y = p.y } else { self.b.y = p.y }
    }

    pub fn shift(&mut self, dx: f32, dy: f32) {
        for p in [&mut self.a, &mut self.b] {
            p.x += dx;
            p.y += dy;
        }
    }

    pub fn is_too_small(&self) -> bool {
        let [l, t, r, b] = self.bounds();
        match self.tool {
            Tool::Arrow => distance(self.a, self.b) < 8.0 * self.scale,
            Tool::Rect | Tool::Blur => r - l < 5.0 * self.scale || b - t < 5.0 * self.scale,
            Tool::Text => self.text.iter().all(|c| matches!(c, 9 | 10 | 13 | 32)),
            _ => false,
        }
    }

    pub fn hit(&self, p: P) -> bool {
        let (a, b, k) = (self.a, self.b, self.scale);
        let inside = |m: f32| {
            let [l, t, r, b] = self.bounds();
            p.x >= l - m && p.x < r + m && p.y >= t - m && p.y < b + m
        };
        match self.tool {
            Tool::Arrow => {
                let d = P { x: b.x - a.x, y: b.y - a.y };
                let t = ((p.x - a.x) * d.x + (p.y - a.y) * d.y) / (d.x * d.x + d.y * d.y).max(1.0);
                let t = t.max(0.0).min(1.0);
                distance(p, P { x: a.x + t * d.x, y: a.y + t * d.y }) < self.line() + 6.0 * k
            }
            Tool::Rect => {
                let m = self.line() / 2.0 + 5.0 * k;
                inside(m) && !inside(-m)
            }
            Tool::Blur => inside(0.0),
            Tool::Number => distance(p, a) < self.radius() + 3.0 * k,
            Tool::Text => inside(4.0 * k),
            Tool::Select => false,
        }
    }

    /// Thân thon dần từ đuôi tới đầu, đầu nhọn đặc.
    pub fn arrow(&self) -> [P; 7] {
        let (a, b) = (self.a, self.b);
        let length = distance(a, b).max(0.01);
        let head = (self.line() * 4.5).min(length * 0.7);
        let k = head / 4.5; // thu nhỏ cả mũi tên khi nó quá ngắn
        let neck = length - head * 0.85;
        let (cos, sin) = ((b.x - a.x) / length, (b.y - a.y) / length);
        [(0.0, -0.12), (neck, -0.6), (length - head, -1.75), (length, 0.0), (length - head, 1.75), (neck, 0.6), (0.0, 0.12)]
            .map(|(x, y)| P { x: a.x + x * cos - y * k * sin, y: a.y + x * sin + y * k * cos })
    }
}
