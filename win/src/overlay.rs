//! Cửa sổ phủ mọi màn hình: nhận chuột, bàn phím và vẽ. Thao tác nằm ở `editor`, cách vẽ nằm ở `draw`.
use crate::annotation::{Tool, P, TOOLS, TOOL_KEYS};
use crate::app;
use crate::draw::{self, blurs, rect, Bitmap, Canvas, Caption, GdiPlus, Path, ACCENT, PANEL, WHITE};
use crate::editor::{button, toolbar, Cursor, Editor, BUTTONS, CLOSE, COPY, REDO, SAVE, TIPS, UNDO, UPLOAD};
use crate::export::{self, Image};
use crate::image::{push, push_number, Rect};
use alloc::boxed::Box;
use alloc::vec::Vec;
use core::cell::Cell;
use core::mem::{size_of, zeroed};
use core::ptr::{null, null_mut};
use windows_sys::core::w;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Controls::{EM_GETSEL, EM_REPLACESEL, EM_SETSEL};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::Input::Ime::ImmAssociateContext;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

struct State {
    window: HWND,
    x: i32, // góc trên trái của mọi màn hình gộp lại
    y: i32,
    shot: Bitmap,
    ed: Editor,
    /// Ô EDIT vô hình lo việc gõ (bộ gõ tiếng Việt, dán, chọn, di chuyển con trỏ); chữ do mình tự vẽ.
    input: HWND,
    input_font: HFONT,
    caret_on: bool,
    anchor: Option<usize>, // đang kéo chuột để bôi chữ
    hover: Option<usize>,
    pressed: Option<usize>,
    painted: Rect, // phần giao diện chiếm ở lần vẽ trước
    caption: Caption,
    _gdi: GdiPlus, // tắt sau cùng
}

/// Việc cần làm sau một thông điệp.
enum Flow { Stay, Default, Close, Copy, Save, Upload }

/// Trạng thái được lấy ra trong lúc xử lý, nên thông điệp Windows gửi lồng vào sẽ thấy None và đi đường mặc định.
struct Slot(Cell<Option<Box<State>>>);
unsafe impl Sync for Slot {} // chỉ dùng ở luồng chính
static STATE: Slot = Slot(Cell::new(None));

pub unsafe fn register() {
    app::register(w!("TShotOverlay"), Some(proc), LoadCursorW(null_mut(), IDC_CROSS), CS_DBLCLKS);
}

pub unsafe fn begin(tool: usize, size: usize) {
    if let Some(state) = STATE.0.take() {
        STATE.0.set(Some(state));
        return;
    }
    let (x, y) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
    let (w, h) = (GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN));
    let Some(shot) = Bitmap::new(w, h) else { return };
    let screen = GetDC(null_mut());
    let ok = BitBlt(shot.dc, 0, 0, w, h, screen, x, y, SRCCOPY) != 0;
    ReleaseDC(null_mut(), screen);
    if !ok { return }

    let window = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, w!("TShotOverlay"), w!("TShot"), WS_POPUP,
                                 x, y, w, h, null_mut(), null_mut(), app::instance(), null());
    if window.is_null() { return }
    ImmAssociateContext(window, null_mut()); // để bộ gõ không nuốt phím tắt; ô gõ chữ vẫn có bộ gõ
    STATE.0.set(Some(Box::new(State {
        window, x, y, shot, ed: Editor::new(w, h, tool, size), input: null_mut(), input_font: null_mut(), caret_on: false,
        anchor: None, hover: None, pressed: None, painted: Rect::default(), caption: Caption::new(1.0), _gdi: GdiPlus::start(),
    })));
    ShowWindow(window, SW_SHOW);
    SetForegroundWindow(window);
}

unsafe extern "system" fn proc(window: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if message == WM_ERASEBKGND { return 1 }
    let Some(mut state) = STATE.0.take() else { return DefWindowProcW(window, message, wp, lp) };
    let flow = state.handle(message, wp, lp);
    let default = matches!(flow, Flow::Default);
    follow(state, flow);
    if default { return DefWindowProcW(window, message, wp, lp) }
    (message == WM_SETCURSOR) as LRESULT
}

/// Xem trước phím gõ vào ô chữ. Trả về true nếu đã xử lý, không chuyển tiếp nữa.
pub unsafe fn filter(message: &MSG) -> bool {
    if message.message != WM_KEYDOWN { return false }
    let Some(mut state) = STATE.0.take() else { return false };
    let flow = if message.hwnd == state.input { state.input_key(message.wParam as u16) } else { Flow::Default };
    let handled = !matches!(flow, Flow::Default);
    follow(state, flow);
    handled
}

/// Sau khi ô chữ nhận phím: con trỏ có thể đã dời.
pub unsafe fn after(message: &MSG) {
    if !matches!(message.message, WM_KEYDOWN | WM_CHAR) { return }
    let Some(mut state) = STATE.0.take() else { return };
    if message.hwnd == state.input {
        state.caret_on = true;
        state.refresh();
    }
    STATE.0.set(Some(state));
}

unsafe fn follow(mut state: Box<State>, flow: Flow) {
    let image = match flow {
        Flow::Stay | Flow::Default => {
            STATE.0.set(Some(state));
            return;
        }
        Flow::Close => None,
        Flow::Copy | Flow::Save | Flow::Upload => {
            state.end_typing();
            state.render()
        }
    };
    app::remember(TOOLS.iter().position(|t| *t == state.ed.tool).unwrap_or(1), state.ed.size);
    let ok = match (&flow, &image) {
        (Flow::Copy, Some(image)) => export::copy(image, state.window),
        _ => true,
    };
    if !state.input.is_null() { DeleteObject(state.input_font); }
    DestroyWindow(state.window);
    drop(state);
    if !ok { app::alert(w!("Couldn't copy the image to the clipboard.")) }
    match (flow, image) {
        (Flow::Save, Some(image)) => app::save(image, false),
        (Flow::Upload, Some(image)) => app::save(image, true),
        _ => {}
    }
}

unsafe fn is_down(key: VIRTUAL_KEY) -> bool {
    GetKeyState(key as i32) < 0
}

/// AltGr là Ctrl+Alt nên không tính là Ctrl.
unsafe fn is_ctrl() -> bool {
    is_down(VK_CONTROL) && !is_down(VK_MENU)
}

impl State {
    unsafe fn handle(&mut self, message: u32, wp: WPARAM, lp: LPARAM) -> Flow {
        let p = P { x: (lp as i16).max(0) as f32, y: ((lp >> 16) as i16).max(0) as f32 };
        let p = P { x: p.x.min(self.shot.w as f32 - 1.0), y: p.y.min(self.shot.h as f32 - 1.0) };
        match message {
            WM_PAINT => self.paint(),
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => self.press(p, message == WM_LBUTTONDBLCLK),
            WM_MOUSEMOVE => self.drag(p),
            WM_LBUTTONUP => return self.release(p),
            WM_RBUTTONUP if self.ed.region.is_none() => return Flow::Close,
            WM_KEYDOWN => return self.key(wp as u16),
            WM_COMMAND if lp == self.input as LPARAM && (wp >> 16) as u32 == EN_CHANGE => {
                self.sync();
                self.refresh();
            }
            WM_TIMER => {
                self.caret_on = !self.caret_on;
                if let Some(i) = self.ed.selected { self.invalidate(self.ed.items[i].rect().grow(4)) }
            }
            WM_SETCURSOR => {
                let mut at: POINT = zeroed();
                GetCursorPos(&mut at);
                self.set_cursor(P { x: (at.x - self.x) as f32, y: (at.y - self.y) as f32 });
            }
            WM_ACTIVATE if wp & 0xFFFF == WA_INACTIVE as usize => {
                // Người dùng chuyển sang app khác: giữ công ghi chú trong clipboard rồi đóng.
                self.end_typing();
                return if self.ed.items.is_empty() { Flow::Close } else { Flow::Copy };
            }
            WM_CLOSE | WM_DISPLAYCHANGE => return Flow::Close,
            WM_DPICHANGED => {} // giữ nguyên cỡ: cửa sổ phủ nhiều màn hình có tỉ lệ khác nhau
            _ => return Flow::Default,
        }
        Flow::Stay
    }

    // MARK: Bàn phím

    unsafe fn key(&mut self, key: u16) -> Flow {
        if self.ed.is_dragging() && key != VK_ESCAPE { return Flow::Stay }
        if is_ctrl() { return self.shortcut(key) }
        match key {
            VK_ESCAPE => return Flow::Close,
            VK_DELETE | VK_BACK => self.ed.delete_selected(),
            _ if self.ed.region.is_none() => return Flow::Default,
            _ => {
                if let Some(i) = TOOL_KEYS.iter().position(|k| *k as u16 == key) { return self.run(i) }
                if (VK_1..=VK_3).contains(&key) { return self.run(6 + (key - VK_1) as usize) }
                return Flow::Default;
            }
        }
        self.refresh();
        Flow::Stay
    }

    unsafe fn shortcut(&mut self, key: u16) -> Flow {
        match key {
            VK_C => self.run(COPY),
            VK_S => self.run(SAVE),
            VK_U => self.run(UPLOAD),
            VK_Z if is_down(VK_SHIFT) => self.run(REDO),
            VK_Z => self.run(UNDO),
            VK_Y => self.run(REDO),
            _ => Flow::Default,
        }
    }

    unsafe fn input_key(&mut self, key: u16) -> Flow {
        match key {
            VK_RETURN if is_down(VK_SHIFT) => {
                // Gõ dòng mới: EN_CHANGE tới lúc trạng thái đang được giữ nên tự cập nhật ở đây.
                SendMessageW(self.input, EM_REPLACESEL, 1, w!("\r\n") as LPARAM);
                self.sync();
            }
            VK_ESCAPE | VK_RETURN => self.end_typing(),
            VK_A if is_ctrl() => { SendMessageW(self.input, EM_SETSEL, 0, -1); }
            VK_C | VK_S | VK_U if is_ctrl() => return self.shortcut(key),
            _ => return Flow::Default,
        }
        self.refresh();
        Flow::Stay
    }

    /// Chạy nút `i` của thanh công cụ.
    unsafe fn run(&mut self, i: usize) -> Flow {
        if !(6..9).contains(&i) { self.end_typing() }
        match i {
            0..=5 => self.ed.choose(TOOLS[i]),
            6..=8 => {
                self.ed.resize(i - 6);
                self.measure();
            }
            UNDO | REDO => self.ed.step(i == UNDO),
            CLOSE => return Flow::Close,
            _ if self.ed.region.is_none() => {}
            SAVE => return Flow::Save,
            UPLOAD => return Flow::Upload,
            _ => return Flow::Copy,
        }
        self.refresh();
        Flow::Stay
    }

    // MARK: Chuột

    unsafe fn press(&mut self, p: P, double: bool) {
        SetCapture(self.window);
        if let Some(bar) = self.bar() {
            if bar.contains(p.x as i32, p.y as i32) {
                self.pressed = self.button_at(p);
                return;
            }
        }
        if self.ed.typing {
            match self.ed.selected.filter(|i| self.ed.items[*i].hit(p)) {
                Some(_) => {
                    let at = self.text_index(p);
                    self.anchor = Some(at);
                    SendMessageW(self.input, EM_SETSEL, at, at as LPARAM);
                }
                None => self.end_typing(), // click ra ngoài chỉ kết thúc gõ
            }
            self.refresh();
            return;
        }
        if self.ed.items.is_empty() { self.use_scale_at(p) }
        if self.ed.press(p, double) { self.begin_typing() }
        self.refresh();
    }

    unsafe fn drag(&mut self, p: P) {
        if let Some(anchor) = self.anchor {
            SendMessageW(self.input, EM_SETSEL, anchor, self.text_index(p) as LPARAM);
            self.refresh();
        } else if self.ed.is_dragging() {
            self.ed.drag(p);
            self.refresh();
        } else {
            let hover = self.button_at(p);
            if hover != self.hover {
                self.hover = hover;
                self.refresh();
            }
        }
        self.set_cursor(p);
    }

    unsafe fn release(&mut self, p: P) -> Flow {
        ReleaseCapture();
        self.anchor = None;
        if let Some(i) = self.pressed.take() {
            return if self.button_at(p) == Some(i) { self.run(i) } else { Flow::Stay };
        }
        if self.ed.release() {
            if let Some(image) = self.render() { export::copy(&image, self.window); }
        }
        self.refresh();
        self.set_cursor(p);
        Flow::Stay
    }

    unsafe fn set_cursor(&self, p: P) {
        let on_bar = self.bar().is_some_and(|bar| bar.contains(p.x as i32, p.y as i32));
        SetCursor(LoadCursorW(null_mut(), match self.ed.cursor(p) {
            _ if on_bar => IDC_ARROW,
            Cursor::Arrow => IDC_ARROW,
            Cursor::Cross => IDC_CROSS,
            Cursor::Beam => IDC_IBEAM,
            Cursor::Move => IDC_SIZEALL,
            Cursor::Vertical => IDC_SIZENS,
            Cursor::Horizontal => IDC_SIZEWE,
            Cursor::Falling => IDC_SIZENWSE,
            Cursor::Rising => IDC_SIZENESW,
        }));
    }

    /// Cỡ nét và giao diện theo tỉ lệ của màn hình đang chụp.
    unsafe fn use_scale_at(&mut self, p: P) {
        let monitor = MonitorFromPoint(POINT { x: self.x + p.x as i32, y: self.y + p.y as i32 }, MONITOR_DEFAULTTONEAREST);
        let (mut dpi, mut other) = (96, 96);
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut other);
        let scale = dpi as f32 / 96.0;
        if scale != self.ed.scale {
            self.ed.scale = scale;
            self.caption = Caption::new(scale);
        }
    }

    // MARK: Gõ chữ

    unsafe fn begin_typing(&mut self) {
        let Some(i) = self.ed.selected else { return };
        let item = &self.ed.items[i];
        let mut text = item.text.clone();
        text.push(0);
        // Cỡ 0: vẫn nhận bàn phím và bộ gõ nhưng không vẽ gì lên màn hình.
        let style = WS_CHILD | WS_VISIBLE | (ES_MULTILINE | ES_AUTOHSCROLL | ES_AUTOVSCROLL | ES_WANTRETURN) as u32;
        self.input = CreateWindowExW(0, w!("EDIT"), text.as_ptr(), style, item.a.x as i32, item.a.y as i32, 0, 0,
                                     self.window, null_mut(), app::instance(), null());
        self.input_font = draw::note_font(item.font());
        SendMessageW(self.input, WM_SETFONT, self.input_font as WPARAM, 0);
        SendMessageW(self.input, EM_SETSEL, text.len() - 1, text.len() as LPARAM - 1);
        SetFocus(self.input);
        SetTimer(self.window, 1, GetCaretBlinkTime().clamp(200, 2000), None);
        self.caret_on = true;
        self.measure();
    }

    unsafe fn end_typing(&mut self) {
        if !self.ed.typing { return }
        self.sync();
        self.ed.end_typing();
        KillTimer(self.window, 1);
        SetFocus(self.window);
        DestroyWindow(self.input);
        DeleteObject(self.input_font);
        self.input = null_mut();
    }

    /// Lấy chữ từ ô gõ sang ghi chú.
    unsafe fn sync(&mut self) {
        let mut text: Vec<u16> = Vec::new();
        text.resize(GetWindowTextLengthW(self.input) as usize + 1, 0);
        let n = GetWindowTextW(self.input, text.as_mut_ptr(), text.len() as i32);
        text.truncate(n as usize);
        if let Some(i) = self.ed.selected { self.ed.items[i].text = text }
        self.measure();
    }

    /// Đo lại khung của ghi chú chữ đang chọn.
    unsafe fn measure(&mut self) {
        let Some(item) = self.ed.selected.map(|i| &self.ed.items[i]).filter(|item| item.tool == Tool::Text) else { return };
        let text = item.text.clone();
        let (w, h) = draw::measure(self.shot.dc, &text, item.font());
        self.ed.set_text(text, w, h);
    }

    unsafe fn text_index(&self, p: P) -> usize {
        let Some(item) = self.ed.selected.map(|i| &self.ed.items[i]) else { return 0 };
        draw::index_at(self.shot.dc, &item.text, item.font(), p.x - item.a.x, (p.y - item.a.y).max(0.0))
    }

    // MARK: Bố cục

    fn bar(&self) -> Option<Rect> {
        let region = self.ed.region.filter(|_| !self.ed.is_framing())?;
        let at = POINT { x: self.x + region.x + region.w / 2, y: self.y + region.bottom() - 1 };
        let screen = unsafe {
            let mut info: MONITORINFO = zeroed();
            info.cbSize = size_of::<MONITORINFO>() as u32;
            GetMonitorInfoW(MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST), &mut info);
            let r = info.rcMonitor;
            Rect::new(r.left - self.x, r.top - self.y, r.right - self.x, r.bottom - self.y)
        };
        Some(toolbar(region, screen, self.ed.scale))
    }

    fn button_at(&self, p: P) -> Option<usize> {
        let bar = self.bar()?;
        (0..BUTTONS).find(|i| button(bar, *i, self.ed.scale).contains(p.x as i32, p.y as i32))
    }

    fn px(&self, v: f32) -> i32 { crate::annotation::round(v * self.ed.scale) }

    /// Nhãn kích thước: trên vùng chọn, hoặc bên trong nếu sát mép trên.
    unsafe fn size_label(&self, r: Rect) -> (Vec<u16>, Rect) {
        let mut text = Vec::new();
        push_number(&mut text, r.w as u32, 1);
        push(&mut text, " × ");
        push_number(&mut text, r.h as u32, 1);
        let (w, h) = self.caption.size(self.shot.dc, &text);
        let (w, h) = (w + self.px(12.0), h + self.px(4.0));
        let above = r.y - h - self.px(6.0);
        let y = if above < 0 { r.y + self.px(6.0) } else { above };
        (text, Rect { x: r.x.min(self.shot.w - w), y, w, h })
    }

    /// Tên và phím tắt của nút dưới con trỏ.
    unsafe fn tip(&self, bar: Rect) -> Option<(Vec<u16>, Rect)> {
        let i = self.hover?;
        let mut text = Vec::new();
        push(&mut text, TIPS[i]);
        let (w, h) = self.caption.size(self.shot.dc, &text);
        let (w, h, gap) = (w + self.px(16.0), h + self.px(8.0), self.px(6.0));
        let b = button(bar, i, self.ed.scale);
        let below = bar.bottom() + gap;
        let y = if below + h <= self.shot.h { below } else { bar.y - gap - h };
        Some((text, Rect { x: (b.x + b.w / 2 - w / 2).min(self.shot.w - w - 4).max(4), y, w, h }))
    }

    // MARK: Vẽ

    unsafe fn invalidate(&self, r: Rect) {
        InvalidateRect(self.window, &rect(r, 0, 0), 0);
    }

    /// Vẽ lại phần giao diện đang chiếm và phần vừa rời khỏi, không vẽ lại cả màn hình.
    unsafe fn refresh(&mut self) {
        let mut all = Rect::default();
        if let Some(region) = self.ed.region {
            all = region.grow(self.px(8.0)).union(self.size_label(region).1);
            if let Some(i) = self.ed.selected { all = all.union(self.ed.items[i].rect().grow(self.px(12.0))) }
            if let Some(bar) = self.bar() {
                all = all.union(bar);
                if let Some((_, tip)) = self.tip(bar) { all = all.union(tip) }
            }
        }
        let dirty = all.union(core::mem::replace(&mut self.painted, all));
        if !dirty.is_empty() { self.invalidate(dirty.grow(2)) }
    }

    /// Vùng chọn và ghi chú ở đủ pixel.
    unsafe fn render(&self) -> Option<Image> {
        let r = self.ed.region?;
        let out = Bitmap::new(r.w, r.h)?;
        BitBlt(out.dc, 0, 0, r.w, r.h, self.shot.dc, r.x, r.y, SRCCOPY);
        blurs(out.dc, r.x, r.y, &self.shot, &self.ed.items, r);
        Canvas::new(out.dc, self.shot.dc, r.x, r.y).annotations(&self.ed.items, r);
        Some(Image { pixels: out.pixels().to_vec(), w: r.w, scale: self.ed.scale })
    }

    unsafe fn paint(&mut self) {
        let mut ps: PAINTSTRUCT = zeroed();
        let screen = BeginPaint(self.window, &mut ps);
        let p = ps.rcPaint;
        let dirty = Rect::new(p.left, p.top, p.right, p.bottom);
        if !dirty.is_empty() {
            // Vẽ vào bitmap tạm đúng cỡ phần cần vẽ rồi mới đưa lên màn hình, để không nháy.
            let dc = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, dirty.w, dirty.h);
            let old = SelectObject(dc, bitmap);
            self.compose(dc, dirty);
            BitBlt(screen, dirty.x, dirty.y, dirty.w, dirty.h, dc, 0, 0, SRCCOPY);
            SelectObject(dc, old);
            DeleteObject(bitmap);
            DeleteDC(dc);
        }
        EndPaint(self.window, &ps);
    }

    /// Vẽ phần `dirty` của giao diện vào `dc`, góc trên trái của `dirty` là gốc.
    unsafe fn compose(&self, dc: HDC, dirty: Rect) {
        let (x, y, k) = (dirty.x, dirty.y, self.ed.scale);

        // Làm tối: trộn ảnh với nền đen.
        FillRect(dc, &rect(dirty, x, y), GetStockObject(BLACK_BRUSH) as HBRUSH);
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 153, AlphaFormat: 0 };
        AlphaBlend(dc, 0, 0, dirty.w, dirty.h, self.shot.dc, x, y, dirty.w, dirty.h, blend);

        let Some(region) = self.ed.region else { return };
        let seen = region.intersect(dirty);
        if !seen.is_empty() {
            BitBlt(dc, seen.x - x, seen.y - y, seen.w, seen.h, self.shot.dc, seen.x, seen.y, SRCCOPY);
            blurs(dc, x, y, &self.shot, &self.ed.items, seen);
        }
        FrameRect(dc, &rect(region.grow(1), x, y), GetStockObject(WHITE_BRUSH) as HBRUSH);

        let canvas = Canvas::new(dc, self.shot.dc, x, y);
        canvas.annotations(&self.ed.items, region);
        if !self.ed.is_selecting() {
            let (r, b) = (region.right() as f32, region.bottom() as f32);
            let (l, t) = (region.x as f32, region.y as f32);
            let (cx, cy) = ((l + r) / 2.0, (t + b) / 2.0);
            for (x, y) in [(l, t), (cx, t), (r, t), (l, cy), (r, cy), (l, b), (cx, b), (r, b)] { canvas.dot(P { x, y }, 3.0, k) }
        }
        self.selection(&canvas);

        let frame = |r: Rect| [r.x as f32, r.y as f32, r.right() as f32, r.bottom() as f32];
        let (size, size_box) = self.size_label(region);
        canvas.fill(&Path::rounded(frame(size_box), 4.0 * k), PANEL);
        let bar = self.bar();
        let tip = bar.and_then(|bar| self.tip(bar));
        if let Some(bar) = bar {
            canvas.fill(&Path::rounded(frame(bar), 10.0 * k), PANEL);
            for i in 0..BUTTONS { self.button(&canvas, bar, i) }
        }
        if let Some((_, tip)) = &tip { canvas.fill(&Path::rounded(frame(*tip), 6.0 * k), PANEL) }
        drop(canvas);

        self.caption.draw(dc, &size, size_box, x, y);
        if let Some((text, frame)) = tip { self.caption.draw(dc, &text, frame, x, y) }
    }

    unsafe fn button(&self, canvas: &Canvas, bar: Rect, i: usize) {
        let (r, k) = (button(bar, i, self.ed.scale), self.ed.scale);
        let on = i < 6 && TOOLS[i] == self.ed.tool || i == 6 + self.ed.size;
        let enabled = i != UNDO && i != REDO || i == UNDO && self.ed.can_undo() || i == REDO && self.ed.can_redo();
        let frame = [r.x as f32, r.y as f32, r.right() as f32, r.bottom() as f32];
        if on {
            canvas.fill(&Path::rounded(frame, 6.0 * k), ACCENT);
        } else if self.hover == Some(i) && enabled {
            canvas.fill(&Path::rounded(frame, 6.0 * k), 0x28FFFFFF);
        }
        if [6, UNDO, CLOSE].contains(&i) {
            let x = frame[0] - 5.5 * k;
            canvas.fill(&Path::rounded([x, frame[1] + 5.0 * k, x + k, frame[3] - 5.0 * k], 0.0), 0x2EFFFFFF);
        }
        let center = P { x: (frame[0] + frame[2]) / 2.0, y: (frame[1] + frame[3]) / 2.0 };
        canvas.icon(i, center, k, if enabled { WHITE } else { 0x50FFFFFF });
    }

    /// Dấu hiệu của ghi chú đang chọn, và con trỏ khi đang gõ.
    unsafe fn selection(&self, canvas: &Canvas) {
        let k = self.ed.scale;
        let Some(item) = self.ed.selected.map(|i| &self.ed.items[i]).filter(|_| !self.ed.is_dragging()) else { return };
        let handles = item.handles();
        for p in &handles { canvas.dot(*p, 4.5, k) }
        if !handles.is_empty() { return }
        let [l, t, r, b] = item.bounds();
        canvas.dashed(&Path::rounded([l - 5.0 * k, t - 4.0 * k, r + 5.0 * k, b + 4.0 * k], 4.0 * k), ACCENT, k);
        if !self.ed.typing { return }

        let (mut from, mut to) = (0u32, 0u32);
        SendMessageW(self.input, EM_GETSEL, &mut from as *mut u32 as WPARAM, &mut to as *mut u32 as LPARAM);
        let (from, to) = (from as usize, (to as usize).min(item.text.len()));
        if from >= to {
            if !self.caret_on { return }
            let (x, y, h) = draw::caret(self.shot.dc, &item.text, item.font(), to);
            canvas.fill(&Path::rounded([l + x, t + y, l + x + 2.0 * k, t + y + h], 0.0), draw::RED);
            return;
        }
        // Tô từng dòng của đoạn đang bôi.
        let mut start = from;
        while start < to {
            let end = item.text[start..to].iter().position(|c| *c == 10).map_or(to, |i| start + i);
            let (x0, y, h) = draw::caret(self.shot.dc, &item.text, item.font(), start);
            let (x1, _, _) = draw::caret(self.shot.dc, &item.text, item.font(), end);
            canvas.fill(&Path::rounded([l + x0, t + y, l + x1.max(x0 + 3.0 * k), t + y + h], 0.0), 0x660A84FF);
            start = end + 1;
        }
    }
}
