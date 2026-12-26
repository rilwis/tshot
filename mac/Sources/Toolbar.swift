import AppKit

enum Command { case undo, redo, copy, save, upload, close }

final class Toolbar: NSView {
    private var tools: [IconButton] = []
    private var sizes: [IconButton] = []
    private var undo: IconButton!
    private var redo: IconButton!
    private let tip = NSView()
    private let tipLabel = NSTextField(labelWithString: "")

    override var isFlipped: Bool { true }
    override var isHidden: Bool { didSet { if isHidden { tip.isHidden = true } } }

    init(onTool: @escaping (Tool) -> Void, onSize: @escaping (Int) -> Void, onCommand: @escaping (Command) -> Void) {
        super.init(frame: .zero)
        wantsLayer = true
        layer?.backgroundColor = NSColor(white: 0.13, alpha: 0.97).cgColor
        layer?.cornerRadius = 10
        layer?.borderWidth = 0.5
        layer?.borderColor = NSColor(white: 1, alpha: 0.2).cgColor

        tools = Tool.allCases.map { tool in
            IconButton(symbol: tool.symbol, tip: "\(tool.title) (\(tool.key.uppercased()))") { onTool(tool) }
        }
        sizes = (0..<3).map { i in
            IconButton(dot: [5, 8, 12][i], tip: "Size \(["S", "M", "L"][i]) (\(i + 1))") { onSize(i) }
        }
        undo = IconButton(symbol: "arrow.uturn.backward", tip: "Undo (⌘Z)") { onCommand(.undo) }
        redo = IconButton(symbol: "arrow.uturn.forward", tip: "Redo (⇧⌘Z)") { onCommand(.redo) }
        let actions = [
            IconButton(symbol: "xmark", tip: "Close (Esc)") { onCommand(.close) },
            IconButton(symbol: "square.and.arrow.down", tip: "Save (⌘S)") { onCommand(.save) },
            IconButton(symbol: "square.and.arrow.up", tip: "Upload and copy link (⌘U)") { onCommand(.upload) },
            IconButton(symbol: "doc.on.doc", tip: "Copy (⌘C)") { onCommand(.copy) },
        ]

        let groups: [[IconButton]] = [tools, sizes, [undo, redo], actions]
        var x: CGFloat = 5
        for (i, group) in groups.enumerated() {
            if i > 0 {
                let line = NSView(frame: CGRect(x: x + 4, y: 10, width: 1, height: 20))
                line.wantsLayer = true
                line.layer?.backgroundColor = NSColor(white: 1, alpha: 0.18).cgColor
                addSubview(line)
                x += 9
            }
            for button in group {
                button.frame = CGRect(x: x, y: 5, width: 30, height: 30)
                addSubview(button)
                x += 32
            }
        }
        frame.size = CGSize(width: x + 3, height: 40)

        tip.wantsLayer = true
        tip.layer?.backgroundColor = layer?.backgroundColor
        tip.layer?.cornerRadius = 6
        tip.isHidden = true
        tipLabel.font = .systemFont(ofSize: 12, weight: .medium)
        tipLabel.textColor = .white
        tipLabel.setFrameOrigin(CGPoint(x: 8, y: 4))
        tip.addSubview(tipLabel)
    }

    required init?(coder: NSCoder) { fatalError() }

    func update(tool: Tool, size: Int, canUndo: Bool, canRedo: Bool) {
        for (i, button) in tools.enumerated() { button.isOn = i == tool.rawValue }
        for (i, button) in sizes.enumerated() { button.isOn = i == size }
        undo.isEnabled = canUndo
        redo.isEnabled = canRedo
    }

    /// Tự vẽ nhãn: tooltip của macOS mặc định không hiện khi app không active, và luôn hiện trễ. `p` theo tọa độ của superview.
    func hover(_ p: CGPoint) {
        guard let superview, let button = hitTest(p) as? IconButton else { tip.isHidden = true; return }
        if tip.superview == nil { superview.addSubview(tip) } // nằm ngoài khung toolbar nên không thể là con của toolbar
        tipLabel.stringValue = button.tip
        tipLabel.sizeToFit()
        let size = CGSize(width: tipLabel.frame.width + 16, height: tipLabel.frame.height + 8)
        let x = min(frame.minX + button.frame.midX - size.width / 2, superview.bounds.width - size.width - 4)
        let below = frame.maxY + 6
        tip.frame = CGRect(x: max(4, x).rounded(), y: below + size.height <= superview.bounds.height ? below : frame.minY - 6 - size.height,
                           width: size.width, height: size.height)
        tip.isHidden = false
    }

    override func mouseDown(with event: NSEvent) {} // không để click lọt xuống vùng vẽ
}

final class IconButton: NSButton {
    let tip: String
    private let run: () -> Void
    var isOn = false { didSet { layer?.backgroundColor = isOn ? NSColor.controlAccentColor.cgColor : nil } }

    init(symbol: String? = nil, dot: CGFloat = 0, tip: String, run: @escaping () -> Void) {
        self.tip = tip
        self.run = run
        super.init(frame: .zero)
        if let symbol {
            image = NSImage(systemSymbolName: symbol, accessibilityDescription: tip)?
                .withSymbolConfiguration(.init(pointSize: 14, weight: .medium))
        } else {
            image = NSImage(size: CGSize(width: dot, height: dot), flipped: false) {
                NSColor.black.setFill()
                NSBezierPath(ovalIn: $0).fill()
                return true
            }
            image?.isTemplate = true
        }
        isBordered = false
        imagePosition = .imageOnly
        contentTintColor = .white
        setAccessibilityLabel(tip)
        refusesFirstResponder = true
        wantsLayer = true
        layer?.cornerRadius = 6
        target = self
        action = #selector(fire)
    }

    required init?(coder: NSCoder) { fatalError() }
    @objc private func fire() { run() }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
}
