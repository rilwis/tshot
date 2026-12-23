import AppKit

/// Thông báo nhỏ ở góc trên phải, tự biến mất. Bấm vào để chạy `onClick`.
final class Toast: NSView {
    private static var panel: NSPanel?
    private let onClick: () -> Void

    static func show(_ title: String, _ detail: String, onClick: @escaping () -> Void) {
        panel?.orderOut(nil)
        guard let area = (NSScreen.screens.first { $0.frame.contains(NSEvent.mouseLocation) } ?? .main)?.visibleFrame else { return }
        let view = Toast(title, detail, onClick)
        let new = NSPanel(contentRect: CGRect(x: area.maxX - view.frame.width - 14, y: area.maxY - view.frame.height - 14,
                                              width: view.frame.width, height: view.frame.height),
                          styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        new.level = .statusBar
        new.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
        new.hidesOnDeactivate = false
        new.isReleasedWhenClosed = false
        new.isOpaque = false
        new.backgroundColor = .clear
        new.contentView = view
        new.orderFrontRegardless()
        panel = new
        DispatchQueue.main.asyncAfter(deadline: .now() + 4) { if panel === new { hide() } }
    }

    private static func hide() {
        panel?.orderOut(nil)
        panel = nil
    }

    private init(_ title: String, _ detail: String, _ onClick: @escaping () -> Void) {
        self.onClick = onClick
        super.init(frame: CGRect(x: 0, y: 0, width: 300, height: 56))
        wantsLayer = true
        layer?.backgroundColor = NSColor(white: 0.13, alpha: 0.97).cgColor
        layer?.cornerRadius = 12
        for (text, y, weight, alpha) in [(title, 29.0, NSFont.Weight.semibold, 1.0), (detail, 10.0, .regular, 0.7)] {
            let label = NSTextField(labelWithString: text)
            label.font = .systemFont(ofSize: 12, weight: weight)
            label.textColor = NSColor(white: 1, alpha: alpha)
            label.lineBreakMode = .byTruncatingMiddle
            label.frame = CGRect(x: 14, y: y, width: 272, height: 17)
            addSubview(label)
        }
    }

    required init?(coder: NSCoder) { fatalError() }
    override func hitTest(_ point: NSPoint) -> NSView? { frame.contains(point) ? self : nil }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override func mouseDown(with event: NSEvent) {
        Self.hide()
        onClick()
    }
}
