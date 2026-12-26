import AppKit

final class OverlayPanel: NSPanel {
    override var canBecomeKey: Bool { true }
}

/// Một lần chụp: mỗi màn hình có một lớp phủ, chỉ một lớp phủ giữ vùng chọn.
final class Session: NSObject, NSWindowDelegate {
    private var panels: [OverlayPanel] = []
    private var observers: [NSObjectProtocol] = []
    private var isOpen = true
    private let onSave: (CGImage, CGFloat) -> Void
    private let onUpload: (CGImage, CGFloat) -> Void
    private let onEnd: () -> Void
    private(set) weak var active: OverlayView?

    init(shots: [Shot], onSave: @escaping (CGImage, CGFloat) -> Void,
         onUpload: @escaping (CGImage, CGFloat) -> Void, onEnd: @escaping () -> Void) {
        self.onSave = onSave
        self.onUpload = onUpload
        self.onEnd = onEnd
        super.init()
        for shot in shots {
            let panel = OverlayPanel(contentRect: shot.screen.frame, styleMask: [.borderless, .nonactivatingPanel],
                                     backing: .buffered, defer: false)
            panel.level = .screenSaver
            panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary, .ignoresCycle]
            panel.hidesOnDeactivate = false
            panel.isReleasedWhenClosed = false
            panel.animationBehavior = .none
            panel.hasShadow = false
            panel.acceptsMouseMovedEvents = true
            panel.delegate = self

            let back = NSView(frame: CGRect(origin: .zero, size: shot.screen.frame.size))
            back.wantsLayer = true
            back.layer?.contents = shot.image
            let view = OverlayView(frame: back.bounds, image: shot.image, scale: shot.screen.backingScaleFactor)
            view.session = self
            back.addSubview(view)
            panel.contentView = back
            panel.setFrame(shot.screen.frame, display: true)
            panel.orderFrontRegardless()
            panels.append(panel)
        }
        let mouse = NSEvent.mouseLocation
        let front = panels.first { $0.frame.contains(mouse) } ?? panels.first
        front?.makeKeyAndOrderFront(nil)
        front?.makeFirstResponder(front?.contentView?.subviews.first)
        NSCursor.crosshair.set()

        let center = NSWorkspace.shared.notificationCenter
        for name in [NSWorkspace.didActivateApplicationNotification, NSWorkspace.activeSpaceDidChangeNotification] {
            observers.append(center.addObserver(forName: name, object: nil, queue: .main) { [weak self] _ in
                self?.leave()
            })
        }
    }

    /// Lớp phủ đầu tiên có vùng chọn sẽ khóa các màn hình còn lại.
    func claim(_ view: OverlayView) -> Bool {
        if active == nil || active?.region == nil { active = view }
        return active === view
    }

    func copyAndClose() {
        guard let view = active, let image = view.render() else { return }
        let scale = view.scale
        close()
        Export.copy(image, scale: scale, wait: true)
    }

    func saveAndClose() { finish(onSave) }
    func uploadAndClose() { finish(onUpload) }

    private func finish(_ action: (CGImage, CGFloat) -> Void) {
        guard let view = active, let image = view.render() else { return }
        let scale = view.scale
        close()
        action(image, scale)
    }

    func close() {
        guard isOpen else { return }
        isOpen = false
        observers.forEach(NSWorkspace.shared.notificationCenter.removeObserver)
        for panel in panels {
            panel.delegate = nil
            panel.orderOut(nil)
            panel.contentView = nil
        }
        panels = []
        NSCursor.arrow.set()
        onEnd()
    }

    /// Người dùng chuyển sang app khác: giữ công ghi chú trong clipboard rồi đóng.
    private func leave() {
        guard isOpen else { return }
        active?.endEditing()
        if active?.annotations.isEmpty == false { copyAndClose() } else { close() }
    }

    func windowDidResignKey(_ notification: Notification) {
        DispatchQueue.main.async { [weak self] in
            guard let self, self.isOpen, !self.panels.contains(where: \.isKeyWindow) else { return }
            self.leave()
        }
    }
}
