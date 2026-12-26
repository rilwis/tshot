import AppKit

enum Tool: Int, CaseIterable {
    case select, arrow, text, rect, blur, number

    var key: String { ["v", "a", "t", "r", "b", "n"][rawValue] }
    var title: String { ["Select", "Arrow", "Text", "Rectangle", "Pixelate", "Number"][rawValue] }
    var symbol: String {
        ["cursorarrow", "arrow.up.right", "textformat", "rectangle", "checkerboard.rectangle", "1.circle.fill"][rawValue]
    }
}

struct Annotation: Equatable {
    var tool: Tool
    var a: CGPoint // điểm đầu / góc / tâm số / góc trên trái của text
    var b: CGPoint
    var size: Int // 0 = S, 1 = M, 2 = L
    var text = ""

    static let red = NSColor(srgbRed: 1, green: 0.18, blue: 0.18, alpha: 1)

    var rect: CGRect { CGRect(a, b) }
    var line: CGFloat { (tool == .arrow ? [4, 6.5, 10] : [2.5, 4, 6])[size] }
    var radius: CGFloat { [11, 15, 21][size] }
    static func font(_ size: Int) -> NSFont { .systemFont(ofSize: [16, 22, 32][size], weight: .bold) }

    var bounds: CGRect {
        switch tool {
        case .number: return CGRect(x: a.x - radius, y: a.y - radius, width: radius * 2, height: radius * 2)
        case .text: return CGRect(origin: a, size: TextLayout(text, size: size).size)
        default: return rect
        }
    }

    /// Các điểm kéo để đổi cỡ.
    var handles: [CGPoint] {
        switch tool {
        case .arrow: return [a, b]
        case .rect, .blur: return [a, CGPoint(x: b.x, y: a.y), b, CGPoint(x: a.x, y: b.y)]
        default: return []
        }
    }

    mutating func moveHandle(_ i: Int, to p: CGPoint) {
        if tool == .arrow {
            if i == 0 { a = p } else { b = p }
            return
        }
        if i == 0 || i == 3 { a.x = p.x } else { b.x = p.x }
        if i == 0 || i == 1 { a.y = p.y } else { b.y = p.y }
    }

    mutating func move(dx: CGFloat, dy: CGFloat) {
        a.x += dx; a.y += dy
        b.x += dx; b.y += dy
    }

    var isTooSmall: Bool {
        switch tool {
        case .arrow: return hypot(b.x - a.x, b.y - a.y) < 8
        case .rect, .blur: return rect.width < 5 || rect.height < 5
        case .text: return text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        default: return false
        }
    }

    func hit(_ p: CGPoint) -> Bool {
        switch tool {
        case .arrow:
            let d = CGPoint(x: b.x - a.x, y: b.y - a.y)
            let len2 = max(d.x * d.x + d.y * d.y, 1)
            let t = min(max(((p.x - a.x) * d.x + (p.y - a.y) * d.y) / len2, 0), 1)
            return hypot(p.x - a.x - t * d.x, p.y - a.y - t * d.y) < line + 6
        case .rect:
            let m = line / 2 + 5
            return rect.insetBy(dx: -m, dy: -m).contains(p) && !rect.insetBy(dx: m, dy: m).contains(p)
        case .blur: return rect.contains(p)
        case .number: return hypot(p.x - a.x, p.y - a.y) < radius + 3
        case .text: return bounds.insetBy(dx: -4, dy: -4).contains(p)
        case .select: return false
        }
    }

    /// Vẽ trong hệ tọa độ lật (gốc trên trái). `shadowScale` bù cho việc bóng không theo CTM.
    func draw(_ ctx: CGContext, number: Int, shadowScale: CGFloat, image: CGImage, canvas: CGRect) {
        ctx.saveGState()
        defer { ctx.restoreGState() }
        if tool == .blur {
            guard let mosaic = mosaic(of: image, canvas: canvas) else { return }
            ctx.addPath(.rounded(rect, 4))
            ctx.clip()
            ctx.interpolationQuality = .none
            ctx.drawFlipped(mosaic, in: rect)
            return
        }

        ctx.setShadow(offset: CGSize(width: 0, height: -1.5 * shadowScale), blur: 4 * shadowScale,
                      color: NSColor.black.withAlphaComponent(0.45).cgColor)
        ctx.beginTransparencyLayer(auxiliaryInfo: nil)
        defer { ctx.endTransparencyLayer() }
        ctx.setFillColor(Self.red.cgColor)
        ctx.setStrokeColor(Self.red.cgColor)
        ctx.setLineJoin(.round)

        switch tool {
        case .arrow:
            ctx.addPath(arrowPath)
            ctx.setLineWidth(1.5)
            ctx.drawPath(using: .fillStroke)
        case .rect:
            ctx.addPath(CGPath.rounded(rect, line * 1.25))
            ctx.setLineWidth(line)
            ctx.strokePath()
        case .number:
            ctx.fillEllipse(in: bounds)
            let label = NSAttributedString(string: "\(number)", attributes: [
                .font: NSFont.systemFont(ofSize: radius * (number > 9 ? 1.05 : 1.25), weight: .bold),
                .foregroundColor: NSColor.white,
            ])
            let s = label.size()
            label.draw(at: CGPoint(x: a.x - s.width / 2, y: a.y - s.height / 2))
        case .text:
            TextLayout(text, size: size).draw(at: a)
        case .select, .blur: break
        }
    }

    /// Thu nhỏ vùng che còn mỗi ô một pixel (màu trung bình); khi phóng to lại thành các ô vuông đều.
    private func mosaic(of image: CGImage, canvas: CGRect) -> CGImage? {
        let block: CGFloat = [8, 12, 18][size]
        let scale = CGFloat(image.width) / canvas.width
        let columns = max(1, (rect.width / block).rounded()), rows = max(1, (rect.height / block).rounded())
        guard let space = CGColorSpace(name: CGColorSpace.sRGB),
              let part = image.cropping(to: rect.applying(CGAffineTransform(scaleX: scale, y: scale)).integral),
              let ctx = CGContext(data: nil, width: Int(columns), height: Int(rows), bitsPerComponent: 8, bytesPerRow: 0,
                                  space: space, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue) else { return nil }
        ctx.interpolationQuality = .high
        ctx.draw(part, in: CGRect(x: 0, y: 0, width: columns, height: rows))
        return ctx.makeImage()
    }

    /// Thân thon dần từ đuôi tới đầu, đầu nhọn đặc.
    private var arrowPath: CGPath {
        let length = hypot(b.x - a.x, b.y - a.y)
        let head = min(line * 4.5, length * 0.7)
        let k = head / 4.5 // thu nhỏ cả mũi tên khi nó quá ngắn
        let neck = length - head * 0.85
        let points = [
            CGPoint(x: 0, y: -k * 0.12), CGPoint(x: neck, y: -k * 0.6), CGPoint(x: length - head, y: -k * 1.75),
            CGPoint(x: length, y: 0),
            CGPoint(x: length - head, y: k * 1.75), CGPoint(x: neck, y: k * 0.6), CGPoint(x: 0, y: k * 0.12),
        ]
        let path = CGMutablePath()
        let turn = CGAffineTransform(translationX: a.x, y: a.y).rotated(by: atan2(b.y - a.y, b.x - a.x))
        path.addLines(between: points, transform: turn)
        path.closeSubpath()
        return path
    }
}

/// Vẽ chữ đỏ viền trắng. Dùng chung cho lúc gõ và lúc xuất ảnh nên hai bên giống hệt nhau.
final class OutlineLayoutManager: NSLayoutManager {
    override func showCGGlyphs(_ glyphs: UnsafePointer<CGGlyph>, positions: UnsafePointer<CGPoint>, count: Int,
                               font: NSFont, textMatrix: CGAffineTransform,
                               attributes: [NSAttributedString.Key: Any] = [:], in ctx: CGContext) {
        func show() {
            super.showCGGlyphs(glyphs, positions: positions, count: count, font: font,
                               textMatrix: textMatrix, attributes: attributes, in: ctx)
        }
        ctx.saveGState()
        ctx.setTextDrawingMode(.stroke)
        ctx.setStrokeColor(.white)
        ctx.setLineJoin(.round)
        ctx.setLineWidth(max(3, font.pointSize * 0.17))
        show()
        ctx.restoreGState()
        show()
    }
}

struct TextLayout {
    let storage: NSTextStorage
    let manager = OutlineLayoutManager()
    let container = NSTextContainer(size: CGSize(width: 1e5, height: 1e5))

    static func attributes(_ size: Int) -> [NSAttributedString.Key: Any] {
        [.font: Annotation.font(size), .foregroundColor: Annotation.red]
    }

    init(_ text: String, size: Int) {
        storage = NSTextStorage(string: text, attributes: Self.attributes(size))
        container.lineFragmentPadding = 0
        manager.addTextContainer(container)
        storage.addLayoutManager(manager)
        manager.ensureLayout(for: container)
    }

    var size: CGSize { manager.usedRect(for: container).size }

    func draw(at p: CGPoint) {
        manager.drawGlyphs(forGlyphRange: manager.glyphRange(for: container), at: p)
    }
}

extension CGRect {
    init(_ a: CGPoint, _ b: CGPoint) {
        self.init(x: min(a.x, b.x), y: min(a.y, b.y), width: abs(a.x - b.x), height: abs(a.y - b.y))
    }
}

extension CGPath {
    static func rounded(_ rect: CGRect, _ radius: CGFloat) -> CGPath {
        let r = min(radius, rect.width / 2, rect.height / 2)
        return CGPath(roundedRect: rect, cornerWidth: r, cornerHeight: r, transform: nil)
    }
}

extension CGContext {
    /// Vẽ ảnh đúng chiều trong hệ tọa độ lật.
    func drawFlipped(_ image: CGImage, in rect: CGRect) {
        saveGState()
        translateBy(x: rect.minX, y: rect.maxY)
        scaleBy(x: 1, y: -1)
        draw(image, in: CGRect(origin: .zero, size: rect.size))
        restoreGState()
    }
}
