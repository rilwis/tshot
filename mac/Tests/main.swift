// Lái OverlayView bằng sự kiện chuột/phím giả trên một ảnh dựng sẵn, rồi kiểm tra kết quả.
import AppKit

let out = CommandLine.arguments[1]
let app = NSApplication.shared
app.setActivationPolicy(.prohibited)
UserDefaults.standard.set(1, forKey: "tool")
UserDefaults.standard.set(1, forKey: "size")

Export.board = NSPasteboard(name: .init("tshot.test"))

var failures = 0
func check(_ ok: Bool, _ name: String) {
    print(ok ? "ok   " : "FAIL ", name)
    if !ok { failures += 1 }
}

let W: CGFloat = 1000, H: CGFloat = 640
func sample() -> CGImage {
    let ctx = CGContext(data: nil, width: Int(W * 2), height: Int(H * 2), bitsPerComponent: 8, bytesPerRow: 0,
                        space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)!
    ctx.translateBy(x: 0, y: H * 2)
    ctx.scaleBy(x: 2, y: -2)
    NSGraphicsContext.current = NSGraphicsContext(cgContext: ctx, flipped: true)
    NSColor(srgbRed: 0.95, green: 0.96, blue: 0.98, alpha: 1).setFill()
    CGRect(x: 0, y: 0, width: W, height: H).fill()
    NSColor(srgbRed: 0.16, green: 0.2, blue: 0.3, alpha: 1).setFill()
    CGRect(x: 0, y: 0, width: 220, height: H).fill()
    for i in 0..<22 {
        ("Dòng \(i): The quick brown fox jumps over the lazy dog, số thẻ 4242 4242" as NSString)
            .draw(at: CGPoint(x: 250, y: 20 + CGFloat(i) * 27), withAttributes: [.font: NSFont.systemFont(ofSize: 15), .foregroundColor: NSColor.black])
    }
    return ctx.makeImage()!
}

var shot = sample()
let window = OverlayPanel(contentRect: CGRect(x: 0, y: 0, width: W, height: H), styleMask: [.borderless], backing: .buffered, defer: false)
var view = OverlayView(frame: CGRect(x: 0, y: 0, width: W, height: H), image: shot, scale: 2)
window.contentView = view

func mouse(_ type: NSEvent.EventType, _ x: CGFloat, _ y: CGFloat, clicks: Int = 1) -> NSEvent {
    NSEvent.mouseEvent(with: type, location: CGPoint(x: x, y: H - y), modifierFlags: [], timestamp: 0,
                       windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: clicks, pressure: 1)!
}
func drag(_ x0: CGFloat, _ y0: CGFloat, _ x1: CGFloat, _ y1: CGFloat) {
    view.mouseDown(with: mouse(.leftMouseDown, x0, y0))
    view.mouseDragged(with: mouse(.leftMouseDragged, (x0 + x1) / 2, (y0 + y1) / 2))
    view.mouseDragged(with: mouse(.leftMouseDragged, x1, y1))
    view.mouseUp(with: mouse(.leftMouseUp, x1, y1))
}
func click(_ x: CGFloat, _ y: CGFloat) {
    view.mouseDown(with: mouse(.leftMouseDown, x, y))
    view.mouseUp(with: mouse(.leftMouseUp, x, y))
}
func key(_ s: String, code: UInt16 = 0, _ flags: NSEvent.ModifierFlags = []) {
    let e = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: flags, timestamp: 0, windowNumber: window.windowNumber,
                             context: nil, characters: s, charactersIgnoringModifiers: s, isARepeat: false, keyCode: code)!
    if !view.performKeyEquivalent(with: e) { view.keyDown(with: e) }
}
func type(_ s: String) {
    let editor = view.subviews.compactMap { $0 as? NSTextView }.first
    editor?.insertText(s, replacementRange: NSRange(location: NSNotFound, length: 0))
}
func write(_ image: CGImage, _ name: String) {
    try! NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: "\(out)/\(name).png"))
}
func screen(_ name: String) {
    let rep = view.bitmapImageRepForCachingDisplay(in: view.bounds)!
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    let ctx = NSGraphicsContext.current!.cgContext
    ctx.draw(shot, in: view.bounds)
    let top = view.bitmapImageRepForCachingDisplay(in: view.bounds)!
    view.cacheDisplay(in: view.bounds, to: top)
    ctx.draw(top.cgImage!, in: view.bounds)
    write(rep.cgImage!, name)
}

click(500, 300)
check(view.region == nil, "click không kéo thì không tạo vùng")
drag(150, 40, 850, 500)
check(view.region == CGRect(x: 150, y: 40, width: 700, height: 460), "tạo vùng chọn")
drag(853, 503, 870, 520)
check(view.region == CGRect(x: 150, y: 40, width: 720, height: 480), "kéo góc để chỉnh vùng")
check(view.render().map { $0.width == 1440 && $0.height == 960 } == true, "xuất đủ pixel Retina")
if let r = view.render(), let crop = shot.cropping(to: CGRect(x: 300, y: 80, width: 1440, height: 960)) {
    let a = NSBitmapImageRep(cgImage: r), b = NSBitmapImageRep(cgImage: crop)
    let same = stride(from: 0, to: 960, by: 37).allSatisfy { y in
        stride(from: 0, to: 1440, by: 41).allSatisfy { x in a.colorAt(x: x, y: y) == b.colorAt(x: x, y: y) }
    }
    check(same, "ảnh xuất khớp từng pixel với ảnh gốc")
}

key("v"); drag(400, 300, 380, 330)
check(view.region == CGRect(x: 130, y: 70, width: 720, height: 480), "kéo cả vùng bằng công cụ chọn")
drag(400, 300, 0, 0)
check(view.region == CGRect(x: 0, y: 0, width: 720, height: 480), "vùng không ra khỏi màn hình")
drag(100, 100, 250, 140)
check(view.region == CGRect(x: 150, y: 40, width: 720, height: 480), "kéo vùng về chỗ cũ")

key("a"); drag(330, 420, 560, 250)
key("r"); drag(560, 180, 830, 245)
key("b"); drag(560, 330, 840, 400)
key("n"); click(200, 100); click(200, 160); click(200, 220)
check(view.annotations.filter { $0.tool == .number }.count == 3, "đánh số liên tiếp")
key("t"); click(300, 450)
type("Lỗi ở đây: Tiếng Việt")
screen("1-dang-go")
view.endEditing()
check(view.annotations.last?.text == "Lỗi ở đây: Tiếng Việt", "gõ text")
let before = view.annotations
key("v")
view.mouseDown(with: mouse(.leftMouseDown, 200, 160)); view.mouseUp(with: mouse(.leftMouseUp, 200, 160))
key("", code: 51)
check(view.annotations.count == before.count - 1, "xóa số ở giữa")
screen("2-man-hinh")
key("z", .command)
check(view.annotations == before, "undo")
key("z", [.command, .shift])
check(view.annotations.count == before.count - 1, "redo")
drag(330, 420, 350, 440)
check(view.annotations[0].a == CGPoint(x: 350, y: 440), "kéo đầu mũi tên / di chuyển")
key("3")
check(view.annotations[0].size == 2, "đổi cỡ ghi chú đang chọn")
key("t"); click(500, 130); view.endEditing()
check(view.annotations.count == before.count - 1, "text rỗng thì bỏ")

Export.flush()
let copied = Export.board.data(forType: .png).flatMap { NSBitmapImageRep(data: $0) }
check(copied?.pixelsWide == 1440 && copied?.size.width == 720, "tự copy ảnh Retina vào clipboard sau khi chọn vùng")

let final = view.render()!
let folder = URL(fileURLWithPath: out).appendingPathComponent("luu")
try? FileManager.default.removeItem(at: folder)
var saved: [URL] = []
for _ in 0..<2 { Export.save(final, scale: 2, to: folder) { if case .success(let f) = $0 { saved.append(f.url) } } }
let limit = Date() + 20
while saved.count < 2, Date() < limit { RunLoop.main.run(until: Date() + 0.05) }
print("     ", saved.map(\.lastPathComponent))
check(Set(saved).count == 2 && saved.allSatisfy { FileManager.default.fileExists(atPath: $0.path) }, "lưu file, trùng tên thì không ghi đè")

// Upload tới server/index.php thật, chạy bằng PHP trên máy này.
func upload() -> Result<URL, Error>? {
    var result: Result<URL, Error>?
    Upload.send(final, scale: 2) { result = $0 }
    let limit = Date() + 20
    while result == nil, Date() < limit { RunLoop.main.run(until: Date() + 0.05) }
    return result
}
Upload.server = URL(string: "http://127.0.0.1:8098/")!
if case .failure = upload() { check(true, "không có server thì báo lỗi") } else { check(false, "không có server thì báo lỗi") }
if let php = ["/opt/homebrew/bin/php", "/usr/local/bin/php"].first(where: FileManager.default.isExecutableFile) {
    let www = URL(fileURLWithPath: out).appendingPathComponent("server/www")
    try? FileManager.default.removeItem(at: www.deletingLastPathComponent())
    try! FileManager.default.createDirectory(at: www.appendingPathComponent("i"), withIntermediateDirectories: true)
    let script = try! String(contentsOfFile: "../server/index.php", encoding: .utf8)
    try! script.replacingOccurrences(of: "https://tshot.link", with: "http://127.0.0.1:8098")
        .write(to: www.appendingPathComponent("index.php"), atomically: true, encoding: .utf8)
    let web = Process()
    web.executableURL = URL(fileURLWithPath: php)
    web.arguments = ["-d", "post_max_size=11M", "-S", "127.0.0.1:8098", "-t", www.path, www.path + "/index.php"]
    web.standardError = FileHandle.nullDevice
    try! web.run()
    RunLoop.main.run(until: Date() + 1)
    let answer = upload()
    print("     ", answer.map { "\($0)" } ?? "hết giờ")
    let link = try? answer?.get()
    let stored = link.flatMap { try? Data(contentsOf: www.appendingPathComponent($0.path)) }
    check(stored != nil && stored == Export.smallest(final, scale: 2)?.data, "upload và nhận link")
    web.terminate()
} else { print("      không có PHP, bỏ qua phần upload") }
check(Upload.pending == 0, "không còn ảnh đang gửi")
write(final, "3-xuat")
for item in Export.candidates(final, scale: 2) {
    print("      \(item.ext): \(item.data.count / 1024) KB")
    let source = CGImageSourceCreateWithData(item.data as CFData, nil)
    let decoded = source.flatMap { CGImageSourceCreateImageAtIndex($0, 0, nil) }
    check(decoded?.width == final.width && decoded?.height == final.height, "đọc lại được \(item.ext)")
}
// Ảnh minh họa cho README: cwebp -lossless -z 9 mac/.build/test/screenshot.png -o docs/screenshot.webp
func demo() -> CGImage {
    let ctx = CGContext(data: nil, width: Int(W * 2), height: Int(H * 2), bitsPerComponent: 8, bytesPerRow: 0,
                        space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)!
    ctx.translateBy(x: 0, y: H * 2)
    ctx.scaleBy(x: 2, y: -2)
    NSGraphicsContext.current = NSGraphicsContext(cgContext: ctx, flipped: true)
    func color(_ hex: Int) -> NSColor {
        NSColor(srgbRed: CGFloat(hex >> 16) / 255, green: CGFloat(hex >> 8 & 255) / 255, blue: CGFloat(hex & 255) / 255, alpha: 1)
    }
    func box(_ x: CGFloat, _ y: CGFloat, _ w: CGFloat, _ h: CGFloat, _ hex: Int, _ r: CGFloat = 0) {
        color(hex).setFill()
        NSBezierPath(roundedRect: CGRect(x: x, y: y, width: w, height: h), xRadius: r, yRadius: r).fill()
    }
    func text(_ s: String, _ x: CGFloat, _ y: CGFloat, _ size: CGFloat, _ hex: Int, _ weight: NSFont.Weight = .regular) {
        (s as NSString).draw(at: CGPoint(x: x, y: y), withAttributes: [.font: NSFont.systemFont(ofSize: size, weight: weight), .foregroundColor: color(hex)])
    }
    box(0, 0, W, H, 0xF3F5F9)
    box(0, 0, 180, H, 0x1E2536)
    text("Acme Store", 24, 24, 17, 0xFFFFFF, .bold)
    for (i, item) in ["Dashboard", "Orders", "Customers", "Products", "Settings"].enumerated() {
        if i == 0 { box(12, 70, 156, 34, 0x3B4A6B, 7) }
        text(item, 28, 78 + CGFloat(i) * 42, 14, i == 0 ? 0xFFFFFF : 0xA9B3C9, .medium)
    }
    text("Dashboard", 212, 28, 24, 0x1E2536, .bold)
    for (i, card) in [("Revenue", "$48,290"), ("Orders", "1,204"), ("Refunds", "37")].enumerated() {
        let x = 212 + CGFloat(i) * 256
        box(x, 76, 240, 92, 0xFFFFFF, 10)
        text(card.0, x + 18, 90, 13, 0x7A8499, .medium)
        text(card.1, x + 18, 114, 27, 0x1E2536, .bold)
    }
    box(212, 186, 752, 214, 0xFFFFFF, 10)
    text("Sales this week", 230, 200, 14, 0x1E2536, .semibold)
    for (i, h) in [70, 96, 84, 120, 42, 134, 110].enumerated() {
        box(246 + CGFloat(i) * 102, 384 - CGFloat(h), 58, CGFloat(h), i == 4 ? 0xF2A65A : 0x5B8DEF, 5)
    }
    box(212, 418, 752, 190, 0xFFFFFF, 10)
    text("Latest customers", 230, 432, 14, 0x1E2536, .semibold)
    for (i, row) in [("Jane Cooper", "jane@example.com", "$320.00"), ("Robert Fox", "robert@example.com", "$89.50"),
                     ("Leslie Webb", "leslie@example.com", "$1,150.00"), ("Guy Hawkins", "guy@example.com", "$42.00")].enumerated() {
        let y = 464 + CGFloat(i) * 34
        text(row.0, 230, y, 14, 0x1E2536, .medium)
        text(row.1, 440, y, 14, 0x566078)
        text(row.2, 840, y, 14, 0x1E2536, .medium)
    }
    return ctx.makeImage()!
}
shot = demo()
view = OverlayView(frame: view.frame, image: shot, scale: 2)
window.contentView = view
drag(196, 62, 980, 526)
key("2")
key("r"); drag(640, 254, 726, 392)
key("a"); drag(530, 220, 634, 272)
key("t"); click(364, 214); type("Why the drop?"); view.endEditing()
key("b"); drag(434, 460, 602, 520)
key("n"); click(432, 92); click(688, 92); click(944, 92)
key("v")
screen("screenshot")

let bar = view.subviews.compactMap { $0 as? Toolbar }.first!
var tip: NSView { view.subviews.last! }
func hover(_ button: NSView) -> String? {
    view.mouseMoved(with: mouse(.mouseMoved, bar.frame.minX + button.frame.midX, bar.frame.minY + button.frame.midY))
    return tip.isHidden ? nil : (tip.subviews.first as? NSTextField)?.stringValue
}
let buttons = bar.subviews.compactMap { $0 as? IconButton }
check(buttons.allSatisfy { hover($0) == $0.tip }, "hover hiện tên và phím tắt của mọi nút")
check(buttons.allSatisfy { hover($0) != nil && view.bounds.contains(tip.frame) && !tip.frame.intersects(bar.frame) }, "nhãn nằm trong màn hình")
_ = hover(buttons[1])
screen("4-hover")
view.mouseMoved(with: mouse(.mouseMoved, 500, 300))
check(tip.isHidden, "rời nút thì ẩn nhãn")
check(Updater.isNewer("1.0.10", than: "1.0.9") && !Updater.isNewer("1.0.1", than: "1.0.1") && !Updater.isNewer("1.0.1", than: "1.1.0"), "so sánh version")
Export.flush()

print(failures == 0 ? "TẤT CẢ ĐẠT" : "\(failures) LỖI")
exit(failures == 0 ? 0 : 1)
