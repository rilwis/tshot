import AppKit

final class OverlayView: NSView, NSTextViewDelegate {
    private enum Drag {
        case region(CGPoint)
        case regionEdge(dx: Int, dy: Int, CGRect)
        case regionMove(CGPoint, CGRect)
        case create
        case move(CGPoint, Annotation)
        case handle(Int)
    }

    let image: CGImage
    let scale: CGFloat
    weak var session: Session?

    private(set) var region: CGRect?
    private(set) var annotations: [Annotation] = []
    private var undoStack: [[Annotation]] = []
    private var redoStack: [[Annotation]] = []
    private var before: [Annotation] = [] // trạng thái trước thao tác đang làm
    private var selected: Int?
    private var drag: Drag?
    private var editor: NSTextView?

    private var tool = Tool(rawValue: UserDefaults.standard.object(forKey: "tool") as? Int ?? 1) ?? .arrow {
        didSet { UserDefaults.standard.set(tool.rawValue, forKey: "tool") }
    }
    private var size = min(max(UserDefaults.standard.object(forKey: "size") as? Int ?? 1, 0), 2) {
        didSet { UserDefaults.standard.set(size, forKey: "size") }
    }

    private lazy var toolbar = Toolbar(
        onTool: { [weak self] in self?.choose($0) },
        onSize: { [weak self] in self?.resize(to: $0) },
        onCommand: { [weak self] in self?.run($0) })

    init(frame: CGRect, image: CGImage, scale: CGFloat) {
        self.image = image
        self.scale = scale
        super.init(frame: frame)
        toolbar.isHidden = true
        addSubview(toolbar)
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseMoved, .activeAlways, .inVisibleRect], owner: self))
    }

    required init?(coder: NSCoder) { fatalError() }
    override var isFlipped: Bool { true }
    override var acceptsFirstResponder: Bool { true }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

    // MARK: Lệnh

    private func run(_ command: Command) {
        endEditing()
        switch command {
        case .undo: step(from: \.undoStack, to: \.redoStack)
        case .redo: step(from: \.redoStack, to: \.undoStack)
        case .copy: session?.copyAndClose()
        case .save: session?.saveAndClose()
        case .upload: session?.uploadAndClose()
        case .close: session?.close()
        }
    }

    private func step(from: ReferenceWritableKeyPath<OverlayView, [[Annotation]]>,
                      to: ReferenceWritableKeyPath<OverlayView, [[Annotation]]>) {
        guard let state = self[keyPath: from].popLast() else { return }
        self[keyPath: to].append(annotations)
        annotations = state
        selected = nil
        refresh()
    }

    /// Ghi lại một bước undo nếu có thay đổi so với `before`.
    private func commit() {
        if annotations != before {
            undoStack.append(before)
            redoStack = []
        }
        refresh()
    }

    private func choose(_ new: Tool) {
        endEditing()
        tool = new
        selected = nil
        refresh()
    }

    private func resize(to new: Int) {
        size = new
        if let editor, let i = selected {
            annotations[i].size = new
            editor.typingAttributes = TextLayout.attributes(new)
            editor.textStorage?.setAttributes(TextLayout.attributes(new), range: NSRange(location: 0, length: editor.string.utf16.count))
            fitEditor()
        } else if let i = selected {
            before = annotations
            annotations[i].size = new
            commit()
        }
        refresh()
    }

    private func deleteSelected() {
        guard let i = selected else { return }
        before = annotations
        annotations.remove(at: i)
        selected = nil
        commit()
    }

    private func refresh() {
        toolbar.update(tool: tool, size: size, canUndo: !undoStack.isEmpty, canRedo: !redoStack.isEmpty)
        placeToolbar()
        needsDisplay = true
    }

    private func placeToolbar() {
        var hidden = false
        switch drag {
        case .region, .regionEdge, .regionMove: hidden = true
        default: break
        }
        guard let region, !hidden else { toolbar.isHidden = true; return }
        let s = toolbar.frame.size
        var y = region.maxY + 10
        if y + s.height > bounds.maxY - 6 { y = region.minY - s.height - 10 }
        if y < 6 { y = region.maxY - s.height - 10 }
        let x = min(max(region.maxX - s.width, 6), bounds.maxX - s.width - 6)
        toolbar.setFrameOrigin(CGPoint(x: x.rounded(), y: y.rounded()))
        toolbar.isHidden = false
    }

    // MARK: Bàn phím

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        let flags = event.modifierFlags.intersection([.command, .shift, .option, .control])
        guard flags.contains(.command), let key = event.charactersIgnoringModifiers?.lowercased() else { return false }
        switch (key, flags) {
        case ("c", .command): run(.copy)
        case ("s", .command): run(.save)
        case ("u", .command): run(.upload)
        case ("z", _) where editor != nil:
            flags.contains(.shift) ? editor?.undoManager?.redo() : editor?.undoManager?.undo()
        case ("z", .command): run(.undo)
        case ("z", [.command, .shift]): run(.redo)
        case ("a", .command): editor?.selectAll(nil)
        case ("v", .command): editor?.pasteAsPlainText(nil)
        case ("x", .command): editor?.cut(nil)
        default: return false
        }
        return true
    }

    override func keyDown(with event: NSEvent) {
        switch event.keyCode {
        case 53: session?.close()
        case 51, 117: deleteSelected()
        default:
            guard region != nil, drag == nil, let key = event.charactersIgnoringModifiers?.lowercased() else { return }
            if let tool = Tool.allCases.first(where: { $0.key == key }) { choose(tool) }
            if let n = Int(key), 1...3 ~= n { resize(to: n - 1) }
        }
    }

    // MARK: Chuột

    private func point(_ event: NSEvent) -> CGPoint {
        let p = convert(event.locationInWindow, from: nil)
        return CGPoint(x: min(max(p.x, 0), bounds.maxX), y: min(max(p.y, 0), bounds.maxY))
    }

    /// Cạnh/góc của vùng chọn nằm dưới con trỏ. Lệch ra ngoài để không vướng khi vẽ sát mép.
    private func edge(at p: CGPoint) -> (dx: Int, dy: Int)? {
        guard let r = region, r.insetBy(dx: -7, dy: -7).contains(p) else { return nil }
        let dx = p.x < r.minX + 2 ? -1 : p.x > r.maxX - 2 ? 1 : 0
        let dy = p.y < r.minY + 2 ? -1 : p.y > r.maxY - 2 ? 1 : 0
        return dx == 0 && dy == 0 ? nil : (dx, dy)
    }

    private func handle(at p: CGPoint) -> Int? {
        guard let i = selected else { return nil }
        return annotations[i].handles.firstIndex { hypot($0.x - p.x, $0.y - p.y) < 9 }
    }

    /// Ghi chú có thể nắm ở điểm này, xét theo công cụ đang dùng.
    private func target(at p: CGPoint) -> Int? {
        let order = annotations.indices.reversed().sorted { a, b in
            annotations[a].tool != .blur && annotations[b].tool == .blur // blur luôn nằm dưới
        }
        return order.first { i in
            let item = annotations[i]
            return item.hit(p) && (tool == .select || (item.tool == tool && (i == selected || tool == .text)))
        }
    }

    override func mouseMoved(with event: NSEvent) {
        updateCursor(convert(event.locationInWindow, from: nil))
    }

    private func updateCursor(_ p: CGPoint) {
        toolbar.hover(p)
        let cursor: NSCursor
        if !toolbar.isHidden, toolbar.frame.contains(p) {
            cursor = .arrow
        } else if let editor, editor.frame.contains(p) {
            cursor = .iBeam
        } else if handle(at: p) != nil {
            cursor = .crosshair
        } else if let e = edge(at: p) {
            let position: NSCursor.FrameResizePosition = switch (e.dx, e.dy) {
            case (-1, -1): .topLeft
            case (1, -1): .topRight
            case (-1, 1): .bottomLeft
            case (1, 1): .bottomRight
            case (-1, _): .left
            case (1, _): .right
            case (_, -1): .top
            default: .bottom
            }
            cursor = .frameResize(position: position, directions: .all)
        } else if let region, !region.contains(p) {
            cursor = annotations.isEmpty ? .crosshair : .arrow
        } else if region != nil, target(at: p) != nil {
            cursor = .openHand
        } else {
            cursor = region != nil && tool == .select ? .openHand : region != nil && tool == .text ? .iBeam : .crosshair
        }
        cursor.set()
    }

    override func mouseDown(with event: NSEvent) {
        window?.makeKey()
        guard session?.claim(self) ?? true else { return }
        let p = point(event)
        if editor != nil {
            endEditing() // click ra ngoài chỉ kết thúc gõ
            return
        }
        before = annotations

        if let i = handle(at: p) {
            drag = .handle(i)
        } else if let e = edge(at: p), let region {
            drag = .regionEdge(dx: e.dx, dy: e.dy, region)
        } else if region?.contains(p) != true {
            guard annotations.isEmpty else { selected = nil; refresh(); return }
            region = nil
            drag = .region(p)
        } else if let i = target(at: p) {
            selected = i
            size = annotations[i].size
            if annotations[i].tool == .text, tool == .text || event.clickCount == 2 {
                beginEditing(i)
                return
            }
            drag = .move(p, annotations[i])
        } else if tool == .select, let region {
            selected = nil
            drag = .regionMove(p, region)
        } else {
            annotations.append(Annotation(tool: tool, a: p, b: p, size: size))
            selected = annotations.count - 1
            switch tool {
            case .text:
                annotations[selected!].a.y -= Annotation.font(size).pointSize * 0.6
                beginEditing(selected!)
                return
            case .number: drag = .move(p, annotations[selected!])
            default: drag = .create
            }
        }
        refresh()
    }

    override func mouseDragged(with event: NSEvent) {
        let p = point(event)
        switch drag {
        case .region(let start):
            region = CGRect(CGPoint(x: start.x.rounded(), y: start.y.rounded()), CGPoint(x: p.x.rounded(), y: p.y.rounded()))
        case .regionEdge(let dx, let dy, let r):
            var a = r.origin, b = CGPoint(x: r.maxX, y: r.maxY)
            if dx < 0 { a.x = min(p.x.rounded(), b.x - 10) } else if dx > 0 { b.x = max(p.x.rounded(), a.x + 10) }
            if dy < 0 { a.y = min(p.y.rounded(), b.y - 10) } else if dy > 0 { b.y = max(p.y.rounded(), a.y + 10) }
            region = CGRect(a, b)
        case .regionMove(let start, let r):
            NSCursor.closedHand.set()
            region = CGRect(x: min(max((r.minX + p.x - start.x).rounded(), 0), bounds.maxX - r.width),
                            y: min(max((r.minY + p.y - start.y).rounded(), 0), bounds.maxY - r.height),
                            width: r.width, height: r.height)
        case .create: annotations[selected!].b = p
        case .handle(let i): annotations[selected!].moveHandle(i, to: p)
        case .move(let start, let original):
            var item = original
            item.move(dx: p.x - start.x, dy: p.y - start.y)
            annotations[selected!] = item
        case nil: return
        }
        placeToolbar()
        needsDisplay = true
    }

    override func mouseUp(with event: NSEvent) {
        guard let done = drag else { return }
        drag = nil
        switch done {
        case .region:
            if let r = region, r.width < 5 || r.height < 5 { region = nil }
            copyToClipboard()
        case .regionEdge: copyToClipboard()
        case .regionMove(_, let old): if region != old { copyToClipboard() }
        case .create, .handle:
            if let i = selected, annotations[i].isTooSmall {
                annotations.remove(at: i)
                selected = nil
            }
        case .move: break
        }
        commit()
        updateCursor(point(event))
    }

    private func copyToClipboard() {
        guard let image = render() else { return }
        Export.copy(image, scale: scale)
    }

    // MARK: Gõ văn bản

    private func beginEditing(_ i: Int) {
        let item = annotations[i]
        let layout = TextLayout(item.text, size: item.size)
        layout.container.widthTracksTextView = false
        let view = NSTextView(frame: CGRect(origin: item.a, size: .zero), textContainer: layout.container)
        view.textContainerInset = .zero
        view.drawsBackground = false
        view.isRichText = false
        view.allowsUndo = true
        view.isAutomaticQuoteSubstitutionEnabled = false
        view.isAutomaticDashSubstitutionEnabled = false
        view.isAutomaticSpellingCorrectionEnabled = false
        view.isContinuousSpellCheckingEnabled = false
        view.typingAttributes = TextLayout.attributes(item.size)
        view.insertionPointColor = Annotation.red
        view.delegate = self
        // NSTextView không giữ text storage tự tạo.
        objc_setAssociatedObject(view, &Self.storageKey, layout.storage, .OBJC_ASSOCIATION_RETAIN)
        editor = view
        addSubview(view, positioned: .below, relativeTo: toolbar)
        fitEditor()
        window?.makeFirstResponder(view)
        refresh()
    }

    private static var storageKey = 0

    private func fitEditor() {
        guard let editor, let manager = editor.layoutManager, let container = editor.textContainer, let i = selected else { return }
        manager.ensureLayout(for: container)
        let used = manager.usedRect(for: container).size
        let line = manager.defaultLineHeight(for: Annotation.font(annotations[i].size))
        editor.frame = CGRect(x: annotations[i].a.x, y: annotations[i].a.y,
                              width: max(used.width, 4) + 6, height: max(used.height, line))
        needsDisplay = true
    }

    func textDidChange(_ notification: Notification) { fitEditor() }

    func textView(_ textView: NSTextView, doCommandBy selector: Selector) -> Bool {
        switch selector {
        case #selector(cancelOperation(_:)): endEditing()
        case #selector(insertNewline(_:)):
            if NSApp.currentEvent?.modifierFlags.contains(.shift) == true { return false }
            endEditing()
        default: return false
        }
        return true
    }

    /// Chốt đoạn text đang gõ (nếu có) thành ghi chú.
    func endEditing() {
        guard let view = editor, let i = selected else { return }
        if view.hasMarkedText() { view.unmarkText() }
        editor = nil
        annotations[i].text = view.string
        view.delegate = nil
        view.removeFromSuperview()
        window?.makeFirstResponder(self)
        if annotations[i].isTooSmall {
            annotations.remove(at: i)
            selected = nil
        }
        commit()
    }

    // MARK: Vẽ

    private func drawAnnotations(_ ctx: CGContext, shadowScale: CGFloat) {
        var number = 0
        let items = annotations.enumerated()
        for layer in [true, false] {
            for (i, item) in items where (item.tool == .blur) == layer {
                if item.tool == .number { number += 1 }
                if editor != nil, i == selected { continue }
                item.draw(ctx, number: number, shadowScale: shadowScale, image: image, canvas: bounds)
            }
        }
    }

    /// Ảnh cuối cùng (vùng chọn + ghi chú) ở đủ pixel, dạng RGBX sRGB.
    func render() -> CGImage? {
        guard let region, let space = CGColorSpace(name: CGColorSpace.sRGB),
              let ctx = CGContext(data: nil, width: Int(region.width * scale), height: Int(region.height * scale),
                                  bitsPerComponent: 8, bytesPerRow: 0, space: space,
                                  bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue) else { return nil }
        ctx.translateBy(x: 0, y: CGFloat(ctx.height))
        ctx.scaleBy(x: scale, y: -scale)
        ctx.translateBy(x: -region.minX, y: -region.minY)
        NSGraphicsContext.saveGraphicsState()
        defer { NSGraphicsContext.restoreGraphicsState() }
        NSGraphicsContext.current = NSGraphicsContext(cgContext: ctx, flipped: true)
        ctx.interpolationQuality = .none
        ctx.drawFlipped(image, in: bounds)
        drawAnnotations(ctx, shadowScale: scale)
        return ctx.makeImage()
    }

    override func draw(_ dirtyRect: NSRect) {
        guard let ctx = NSGraphicsContext.current?.cgContext else { return }
        ctx.setFillColor(NSColor.black.withAlphaComponent(0.4).cgColor)
        ctx.addRect(bounds)
        if let region { ctx.addRect(region) }
        ctx.fillPath(using: .evenOdd)
        guard let region else { return }

        ctx.saveGState()
        ctx.clip(to: region)
        drawAnnotations(ctx, shadowScale: 1)
        ctx.restoreGState()

        ctx.setStrokeColor(.white)
        ctx.setLineWidth(1)
        ctx.stroke(region.insetBy(dx: -0.5, dy: -0.5))
        if case .region = drag {} else {
            for x in [region.minX, region.midX, region.maxX] {
                for y in [region.minY, region.midY, region.maxY] where x != region.midX || y != region.midY {
                    dot(ctx, CGPoint(x: x, y: y), 3)
                }
            }
        }
        drawSelection(ctx)
        drawSizeLabel(region)
    }

    private func dot(_ ctx: CGContext, _ p: CGPoint, _ r: CGFloat) {
        let rect = CGRect(x: p.x - r, y: p.y - r, width: r * 2, height: r * 2)
        ctx.setFillColor(.white)
        ctx.fillEllipse(in: rect)
        ctx.setStrokeColor(NSColor.controlAccentColor.cgColor)
        ctx.setLineWidth(1.5)
        ctx.strokeEllipse(in: rect)
    }

    private func drawSelection(_ ctx: CGContext) {
        guard let i = selected, drag == nil else { return }
        let item = annotations[i]
        for p in item.handles { dot(ctx, p, 4.5) }
        guard item.handles.isEmpty else { return }
        let box = (editor?.frame ?? item.bounds).insetBy(dx: -5, dy: -4)
        ctx.setStrokeColor(NSColor.controlAccentColor.cgColor)
        ctx.setLineWidth(1)
        ctx.setLineDash(phase: 0, lengths: [4, 3])
        ctx.addPath(.rounded(box, 4))
        ctx.strokePath()
        ctx.setLineDash(phase: 0, lengths: [])
    }

    private func drawSizeLabel(_ region: CGRect) {
        let label = NSAttributedString(string: "\(Int(region.width * scale)) × \(Int(region.height * scale))", attributes: [
            .font: NSFont.monospacedDigitSystemFont(ofSize: 11, weight: .medium), .foregroundColor: NSColor.white,
        ])
        let s = label.size()
        let y = region.minY - s.height - 12
        let box = CGRect(x: min(region.minX, bounds.maxX - s.width - 12), y: y < 2 ? region.minY + 6 : y,
                         width: s.width + 12, height: s.height + 6)
        NSColor(white: 0.1, alpha: 0.85).setFill()
        NSBezierPath(roundedRect: box, xRadius: 4, yRadius: 4).fill()
        label.draw(at: CGPoint(x: box.minX + 6, y: box.minY + 3))
    }
}
