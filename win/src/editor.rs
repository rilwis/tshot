//! Toàn bộ thao tác trên ảnh chụp: chọn vùng, ghi chú, hoàn tác, thanh công cụ. Không gọi Windows nên test được trên mọi máy.
use crate::annotation::{distance, round, Annotation, Tool, P, TOOLS};
use crate::image::Rect;
use alloc::vec::Vec;
use core::mem::{replace, take};

#[derive(Clone)]
enum Drag {
    Region(P),
    Edge(i32, i32, Rect),
    MoveRegion(P, Rect),
    Create,
    Move(P, Annotation),
    Handle(usize),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cursor { Arrow, Cross, Beam, Move, Vertical, Horizontal, Falling, Rising }

pub struct Editor {
    pub width: i32,
    pub height: i32,
    pub scale: f32,
    pub region: Option<Rect>,
    pub items: Vec<Annotation>,
    pub selected: Option<usize>,
    /// Đang gõ chữ vào ghi chú `selected`.
    pub typing: bool,
    pub tool: Tool,
    pub size: usize,
    undo: Vec<Vec<Annotation>>,
    redo: Vec<Vec<Annotation>>,
    before: Vec<Annotation>, // trạng thái trước thao tác đang làm
    drag: Option<Drag>,
}

impl Editor {
    pub fn new(width: i32, height: i32, tool: usize, size: usize) -> Editor {
        Editor {
            width, height, scale: 1.0, region: None, items: Vec::new(), selected: None, typing: false,
            tool: *TOOLS.get(tool).unwrap_or(&Tool::Arrow), size: size.min(2),
            undo: Vec::new(), redo: Vec::new(), before: Vec::new(), drag: None,
        }
    }

    fn px(&self, v: f32) -> i32 { round(v * self.scale) }
    pub fn can_undo(&self) -> bool { !self.undo.is_empty() }
    pub fn can_redo(&self) -> bool { !self.redo.is_empty() }
    pub fn is_dragging(&self) -> bool { self.drag.is_some() }
    pub fn is_selecting(&self) -> bool { matches!(self.drag, Some(Drag::Region(_))) }
    /// Đang đổi vùng chụp thì ẩn thanh công cụ.
    pub fn is_framing(&self) -> bool {
        matches!(self.drag, Some(Drag::Region(_) | Drag::Edge(..) | Drag::MoveRegion(..)))
    }

    // MARK: Lệnh

    pub fn step(&mut self, back: bool) {
        let (from, to) = if back { (&mut self.undo, &mut self.redo) } else { (&mut self.redo, &mut self.undo) };
        if let Some(state) = from.pop() {
            to.push(replace(&mut self.items, state));
            self.selected = None;
        }
    }

    /// Ghi lại một bước hoàn tác nếu có thay đổi so với `before`.
    fn commit(&mut self) {
        let before = take(&mut self.before);
        if self.items != before {
            self.undo.push(before);
            self.redo.clear();
        }
    }

    pub fn choose(&mut self, tool: Tool) {
        self.tool = tool;
        self.selected = None;
    }

    /// Chữ đổi cỡ thì nơi gọi phải đo lại rồi gọi `set_text`.
    pub fn resize(&mut self, size: usize) {
        self.size = size;
        let Some(i) = self.selected else { return };
        if self.typing {
            self.items[i].size = size;
        } else {
            self.before = self.items.clone();
            self.items[i].size = size;
            self.commit();
        }
    }

    pub fn delete_selected(&mut self) {
        let Some(i) = self.selected.take() else { return };
        self.before = self.items.clone();
        self.items.remove(i);
        self.commit();
    }

    pub fn set_text(&mut self, text: Vec<u16>, w: f32, h: f32) {
        let Some(i) = self.selected else { return };
        let item = &mut self.items[i];
        item.text = text;
        item.b = P { x: item.a.x + w, y: item.a.y + h };
    }

    pub fn end_typing(&mut self) {
        if !replace(&mut self.typing, false) { return }
        self.drop_if_too_small();
        self.commit();
    }

    fn drop_if_too_small(&mut self) {
        if let Some(i) = self.selected {
            if self.items[i].is_too_small() {
                self.items.remove(i);
                self.selected = None;
            }
        }
    }

    // MARK: Chuột

    /// Cạnh/góc của vùng chọn nằm dưới con trỏ. Lệch ra ngoài để không vướng khi vẽ sát mép.
    fn edge(&self, p: P) -> Option<(i32, i32)> {
        let (r, x, y) = (self.region?, p.x as i32, p.y as i32);
        if !r.grow(self.px(7.0)).contains(x, y) { return None }
        let m = self.px(2.0);
        let side = |v: i32, low: i32, high: i32| if v < low + m { -1 } else if v >= high - m { 1 } else { 0 };
        let found = (side(x, r.x, r.right()), side(y, r.y, r.bottom()));
        (found != (0, 0)).then_some(found)
    }

    fn handle(&self, p: P) -> Option<usize> {
        self.items[self.selected?].handles().iter().position(|h| distance(*h, p) < 9.0 * self.scale)
    }

    /// Ghi chú có thể nắm ở điểm này, xét theo công cụ đang dùng. Vùng làm mờ luôn nằm dưới.
    fn target(&self, p: P) -> Option<usize> {
        let find = |blur: bool| self.items.iter().enumerate().rev().position(|(i, item)| {
            (item.tool == Tool::Blur) == blur && item.hit(p) && (self.tool == Tool::Select
                || item.tool == self.tool && (Some(i) == self.selected || self.tool == Tool::Text))
        });
        find(false).or_else(|| find(true)).map(|i| self.items.len() - 1 - i)
    }

    pub fn cursor(&self, p: P) -> Cursor {
        let Some(region) = self.region else { return Cursor::Cross };
        if let Some(Drag::MoveRegion(..) | Drag::Move(..)) = self.drag { return Cursor::Move }
        if self.typing && self.items[self.selected.unwrap_or(0)].hit(p) { return Cursor::Beam }
        if self.handle(p).is_some() { return Cursor::Cross }
        if let Some((dx, dy)) = self.edge(p) {
            return match dx * dy {
                1 => Cursor::Falling,
                -1 => Cursor::Rising,
                _ if dx != 0 => Cursor::Horizontal,
                _ => Cursor::Vertical,
            };
        }
        if !region.contains(p.x as i32, p.y as i32) {
            return if self.items.is_empty() { Cursor::Cross } else { Cursor::Arrow };
        }
        if self.tool == Tool::Select || self.target(p).is_some() { return Cursor::Move }
        if self.tool == Tool::Text { Cursor::Beam } else { Cursor::Cross }
    }

    /// Trả về true khi cần bắt đầu gõ chữ vào ghi chú `selected`.
    pub fn press(&mut self, p: P, double: bool) -> bool {
        self.before = self.items.clone();
        if let Some(i) = self.handle(p) {
            self.drag = Some(Drag::Handle(i));
            return false;
        }
        if let (Some((dx, dy)), Some(r)) = (self.edge(p), self.region) {
            self.drag = Some(Drag::Edge(dx, dy, r));
            return false;
        }
        let region = match self.region {
            Some(r) if r.contains(p.x as i32, p.y as i32) => r,
            _ => {
                self.selected = None;
                if self.items.is_empty() {
                    self.region = None;
                    self.drag = Some(Drag::Region(p));
                }
                return false;
            }
        };
        if let Some(i) = self.target(p) {
            self.selected = Some(i);
            self.size = self.items[i].size;
            if self.items[i].tool == Tool::Text && (self.tool == Tool::Text || double) {
                self.typing = true;
                return true;
            }
            self.drag = Some(Drag::Move(p, self.items[i].clone()));
        } else if self.tool == Tool::Select {
            self.selected = None;
            self.drag = Some(Drag::MoveRegion(p, region));
        } else {
            let mut item = Annotation { tool: self.tool, a: p, b: p, size: self.size, scale: self.scale, text: Vec::new() };
            self.selected = Some(self.items.len());
            match self.tool {
                Tool::Text => {
                    item.a.y -= item.font() * 0.67; // con trỏ chuột ở giữa dòng đầu
                    self.typing = true;
                }
                Tool::Number => self.drag = Some(Drag::Move(p, item.clone())),
                _ => self.drag = Some(Drag::Create),
            }
            self.items.push(item);
        }
        self.typing
    }

    pub fn drag(&mut self, p: P) {
        let least = self.px(10.0);
        let Some(drag) = self.drag.clone() else { return };
        match (drag, self.selected) {
            (Drag::Region(from), _) => {
                let at = |p: P| (p.x as i32, p.y as i32);
                self.region = Some(Rect::between(at(from), at(p), self.width, self.height));
            }
            (Drag::Edge(dx, dy, r), _) => {
                let (x, y) = (p.x as i32, p.y as i32);
                let (mut x0, mut y0, mut x1, mut y1) = (r.x, r.y, r.right(), r.bottom());
                if dx < 0 { x0 = x.min(x1 - least).max(0) } else if dx > 0 { x1 = (x + 1).max(x0 + least).min(self.width) }
                if dy < 0 { y0 = y.min(y1 - least).max(0) } else if dy > 0 { y1 = (y + 1).max(y0 + least).min(self.height) }
                self.region = Some(Rect::new(x0, y0, x1, y1));
            }
            (Drag::MoveRegion(from, r), _) => {
                self.region = Some(Rect {
                    x: (r.x + round(p.x - from.x)).min(self.width - r.w).max(0),
                    y: (r.y + round(p.y - from.y)).min(self.height - r.h).max(0),
                    ..r
                });
            }
            (Drag::Create, Some(i)) => self.items[i].b = p,
            (Drag::Handle(h), Some(i)) => self.items[i].move_handle(h, p),
            (Drag::Move(from, mut item), Some(i)) => {
                item.shift(p.x - from.x, p.y - from.y);
                self.items[i] = item;
            }
            _ => {}
        }
    }

    /// Trả về true khi vùng chụp vừa đổi nên cần copy lại.
    pub fn release(&mut self) -> bool {
        let Some(drag) = self.drag.take() else { return false };
        let changed = match drag {
            Drag::Region(_) => {
                let least = self.px(5.0);
                self.region = self.region.filter(|r| r.w >= least && r.h >= least);
                self.region.is_some()
            }
            Drag::Edge(_, _, old) | Drag::MoveRegion(_, old) => self.region != Some(old),
            Drag::Create | Drag::Handle(_) => { self.drop_if_too_small(); false }
            Drag::Move(..) => false,
        };
        self.commit();
        changed
    }
}

// MARK: Thanh công cụ

/// 0-5 công cụ, 6-8 cỡ, còn lại là lệnh.
pub const UNDO: usize = 9;
pub const REDO: usize = 10;
pub const CLOSE: usize = 11;
pub const SAVE: usize = 12;
pub const UPLOAD: usize = 13;
pub const COPY: usize = 14;
pub const BUTTONS: usize = 15;
pub const TIPS: [&str; BUTTONS] = [
    "Select (V)", "Arrow (A)", "Text (T)", "Rectangle (R)", "Pixelate (B)", "Number (N)", "Size S (1)", "Size M (2)", "Size L (3)",
    "Undo (Ctrl+Z)", "Redo (Ctrl+Shift+Z)", "Close (Esc)", "Save (Ctrl+S)", "Upload and copy link (Ctrl+U)", "Copy (Ctrl+C)",
];

/// Khung thanh công cụ: dưới vùng chọn, không đủ chỗ thì ở trên, rồi mới nằm trong. `screen` là màn hình chứa vùng chọn.
pub fn toolbar(region: Rect, screen: Rect, scale: f32) -> Rect {
    let px = |v: f32| round(v * scale);
    let (w, h, gap, margin) = (px(515.0), px(40.0), px(10.0), px(6.0));
    let mut y = region.bottom() + gap;
    if y + h > screen.bottom() - margin { y = region.y - h - gap }
    if y < screen.y + margin { y = region.bottom().min(screen.bottom()) - h - gap }
    let x = (region.right() - w).min(screen.right() - w - margin).max(screen.x + margin);
    Rect { x, y, w, h }
}

pub fn button(bar: Rect, i: usize, scale: f32) -> Rect {
    let px = |v: f32| round(v * scale);
    let groups = [6, UNDO, CLOSE].iter().filter(|start| i >= **start).count();
    Rect { x: bar.x + px((5 + 32 * i + 9 * groups) as f32), y: bar.y + px(5.0), w: px(30.0), h: px(30.0) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: i32, y: i32) -> P { P { x: x as f32, y: y as f32 } }

    fn drag(e: &mut Editor, from: (i32, i32), to: (i32, i32)) -> bool {
        e.press(p(from.0, from.1), false);
        e.drag(p(to.0, to.1));
        e.release()
    }

    fn editor(tool: Tool) -> Editor {
        let mut e = Editor::new(1000, 800, tool as usize, 1);
        assert!(drag(&mut e, (100, 100), (499, 399)));
        assert_eq!(e.region, Some(Rect { x: 100, y: 100, w: 400, h: 300 }));
        e
    }

    #[test]
    fn region_is_selected_resized_and_moved() {
        let mut e = Editor::new(1000, 800, 1, 1);
        assert!(!drag(&mut e, (10, 10), (12, 12))); // chỉ click
        assert_eq!(e.region, None);

        let mut e = editor(Tool::Select);
        assert!(drag(&mut e, (501, 250), (599, 250)));
        assert_eq!(e.region, Some(Rect { x: 100, y: 100, w: 500, h: 300 }));
        assert!(drag(&mut e, (98, 98), (900, 900))); // không lật ngược
        assert_eq!(e.region, Some(Rect { x: 590, y: 390, w: 10, h: 10 }));

        let mut e = editor(Tool::Select);
        assert!(!drag(&mut e, (200, 200), (200, 200))); // không đổi thì không copy lại
        assert!(drag(&mut e, (200, 200), (-900, 9000)));
        assert_eq!(e.region, Some(Rect { x: 0, y: 500, w: 400, h: 300 }));
        assert!(!e.can_undo());
    }

    #[test]
    fn a_new_region_replaces_the_old_one_only_without_annotations() {
        let mut e = editor(Tool::Arrow);
        drag(&mut e, (700, 500), (800, 600));
        assert_eq!(e.region, Some(Rect { x: 700, y: 500, w: 101, h: 101 }));
        drag(&mut e, (710, 510), (780, 580));
        assert_eq!(e.items.len(), 1);
        drag(&mut e, (100, 100), (300, 300));
        assert_eq!(e.region, Some(Rect { x: 700, y: 500, w: 101, h: 101 }));
        assert_eq!(e.selected, None);
    }

    #[test]
    fn annotations_are_created_edited_and_undone() {
        let mut e = editor(Tool::Arrow);
        drag(&mut e, (150, 150), (152, 152)); // quá nhỏ
        assert!(e.items.is_empty() && !e.can_undo());
        assert!(!drag(&mut e, (150, 150), (250, 250)));
        drag(&mut e, (250, 250), (300, 200)); // kéo đầu mũi tên
        assert_eq!(e.items[0].b, p(300, 200));
        e.resize(2);
        e.choose(Tool::Select);
        drag(&mut e, (225, 175), (235, 185));
        assert_eq!((e.items[0].a, e.items[0].size), (p(160, 160), 2));
        e.delete_selected();
        assert!(e.items.is_empty());
        for _ in 0..5 { e.step(true) }
        assert!(e.items.is_empty() && !e.can_undo());
        e.step(true); // không còn gì để hoàn tác
        for _ in 0..4 { e.step(false) }
        assert_eq!(e.items[0].a, p(160, 160));
        drag(&mut e, (235, 185), (240, 190));
        assert!(!e.can_redo());
    }

    #[test]
    fn text_is_typed_and_empty_text_disappears() {
        let mut e = editor(Tool::Text);
        assert!(e.press(p(200, 200), false) && e.typing);
        e.set_text("  ".encode_utf16().collect(), 10.0, 30.0);
        e.end_typing();
        assert!(e.items.is_empty() && !e.can_undo() && !e.typing);

        e.press(p(200, 200), false);
        e.set_text("Chào".encode_utf16().collect(), 60.0, 30.0);
        e.end_typing();
        assert_eq!((e.items.len(), e.can_undo()), (1, true));
        assert!(e.press(p(230, 200), false)); // bấm lại để sửa
        e.set_text(Vec::new(), 4.0, 30.0);
        e.end_typing();
        assert!(e.items.is_empty());
        e.step(true);
        assert_eq!(e.items.len(), 1);

        e.choose(Tool::Select);
        assert!(!e.press(p(230, 200), false));
        e.release();
        assert!(e.press(p(230, 200), true)); // nhấn đúp
    }

    #[test]
    fn blur_is_below_and_other_tools_draw_over() {
        let mut e = editor(Tool::Number);
        drag(&mut e, (200, 200), (200, 200));
        e.choose(Tool::Blur);
        drag(&mut e, (150, 150), (300, 300));
        e.choose(Tool::Select);
        e.press(p(200, 200), false);
        assert_eq!(e.selected, Some(0));
        e.release();
        e.press(p(250, 250), false);
        assert_eq!(e.selected, Some(1));
        e.release();
        e.choose(Tool::Rect);
        drag(&mut e, (160, 160), (290, 290));
        assert_eq!(e.items.len(), 3);
    }

    #[test]
    fn cursors() {
        let mut e = editor(Tool::Arrow);
        for (at, c) in [((98, 98), Cursor::Falling), ((501, 98), Cursor::Rising), ((501, 250), Cursor::Horizontal),
                        ((250, 402), Cursor::Vertical), ((250, 250), Cursor::Cross), ((700, 700), Cursor::Cross)] {
            assert_eq!(e.cursor(p(at.0, at.1)), c);
        }
        drag(&mut e, (150, 150), (250, 250));
        assert_eq!(e.cursor(p(700, 700)), Cursor::Arrow);
        assert_eq!(e.cursor(p(200, 200)), Cursor::Move);
    }

    #[test]
    fn toolbar_stays_on_screen() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let screen = Rect::new(-1920, 0, 0, 1080);
            for r in [Rect::new(-1900, 10, -1800, 60), Rect::new(-300, 900, 0, 1080), Rect::new(-1920, 0, 0, 1080)] {
                let bar = toolbar(r, screen, scale);
                assert_eq!(bar.intersect(screen), bar);
                for i in 0..BUTTONS {
                    let b = button(bar, i, scale);
                    assert_eq!(b.intersect(bar), b);
                    if i > 0 { assert!(b.x >= button(bar, i - 1, scale).right()) }
                }
            }
        }
    }
}
