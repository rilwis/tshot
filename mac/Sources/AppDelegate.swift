import AppKit
import ServiceManagement

final class AppDelegate: NSObject, NSApplicationDelegate, NSMenuDelegate {
    private var status: NSStatusItem!
    private let folderItem = NSMenuItem(title: "", action: #selector(chooseFolder), keyEquivalent: "")
    private let loginItem = NSMenuItem(title: "Open at Login", action: #selector(toggleLogin), keyEquivalent: "")
    private let updateItem = NSMenuItem(title: "", action: #selector(updateFromMenu), keyEquivalent: "")
    private let updater = Updater()
    private var isUpdating = false
    private var session: Session?
    private var isCapturing = false
    private var isQuitting = false
    private var signals: [DispatchSourceSignal] = []

    private var folder: URL {
        UserDefaults.standard.string(forKey: "folder").map { URL(fileURLWithPath: $0) }
            ?? FileManager.default.urls(for: .picturesDirectory, in: .userDomainMask)[0]
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        let id = Bundle.main.bundleIdentifier ?? ""
        if NSRunningApplication.runningApplications(withBundleIdentifier: id).count > 1 { exit(0) }

        // `kill` cũng phải trả lại phím tắt cho macOS.
        for number in [SIGTERM, SIGINT, SIGHUP] {
            signal(number, SIG_IGN)
            let source = DispatchSource.makeSignalSource(signal: number, queue: .main)
            source.setEventHandler { NSApp.terminate(nil) }
            source.resume()
            signals.append(source)
        }

        let menu = NSMenu()
        menu.delegate = self
        let capture = menu.addItem(withTitle: "Capture Area", action: #selector(capture), keyEquivalent: "4")
        capture.keyEquivalentModifierMask = [.command, .shift]
        menu.addItem(.separator())
        menu.addItem(folderItem)
        menu.addItem(loginItem)
        menu.addItem(.separator())
        menu.addItem(updateItem)
        let about = menu.addItem(withTitle: "About TShot", action: #selector(about), keyEquivalent: "")
        menu.addItem(withTitle: "Quit TShot", action: #selector(NSApplication.terminate), keyEquivalent: "q")
        for item in [capture, folderItem, loginItem, updateItem, about] { item.target = self }

        status = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
        status.button?.image = NSImage(systemSymbolName: "crop", accessibilityDescription: "TShot")
        status.menu = menu

        if !HotKey.install({ [weak self] in self?.capture() }) {
            alert("Couldn’t register ⌘⇧4", "Another app may be using this shortcut. You can still capture from the menu bar.")
        }
        if !CGPreflightScreenCaptureAccess() { CGRequestScreenCaptureAccess() }
        updater.start { [weak self] in self?.update { _ in } }
    }

    /// Chờ ảnh đang gửi, để người dùng không mất cả ảnh lẫn link.
    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        isQuitting = Upload.pending > 0
        return isQuitting ? .terminateLater : .terminateNow
    }

    func applicationWillTerminate(_ notification: Notification) {
        HotKey.restore()
        Export.flush()
    }

    func menuNeedsUpdate(_ menu: NSMenu) {
        folderItem.title = "Save to: \((folder.path as NSString).abbreviatingWithTildeInPath)…"
        loginItem.state = SMAppService.mainApp.status == .enabled ? .on : .off
        updateItem.isHidden = updater.available == nil
        updateItem.title = isUpdating ? "Updating…" : "Update to \(updater.available?.tag_name ?? "")"
    }

    /// Bấm trong menu chỉ cần khi lần tự cài không thành, nên lúc đó mới báo lỗi.
    @objc private func updateFromMenu() {
        update { [weak self] error in
            let ok = self?.alert("Couldn’t update TShot", "\(error.localizedDescription)\n\nYou can download the new version and replace the app yourself.",
                                 button: "Open Download Page", cancel: true)
            if ok == true { NSWorkspace.shared.open(Updater.page) }
        }
    }

    private func update(onError: @escaping (Error) -> Void) {
        guard !isUpdating else { return }
        isUpdating = true
        Task { @MainActor in
            do {
                try await updater.install(isIdle: { session == nil && !isCapturing && NSApp.modalWindow == nil && Upload.pending == 0 })
            } catch {
                isUpdating = false
                onError(error)
            }
        }
    }

    @objc private func capture() {
        guard session == nil, !isCapturing else { return }
        guard CGPreflightScreenCaptureAccess() else { return askPermission() }
        isCapturing = true
        Task { @MainActor in
            defer { isCapturing = false }
            do {
                let shots = try await Capture.allScreens()
                guard !shots.isEmpty else { throw CocoaError(.featureUnsupported) }
                session = Session(shots: shots, onSave: { [weak self] in self?.save($0, $1) },
                                  onUpload: { [weak self] in self?.upload($0, $1) },
                                  onEnd: { [weak self] in self?.session = nil })
            } catch {
                alert("Couldn’t capture the screen", error.localizedDescription)
            }
        }
    }

    private func save(_ image: CGImage, _ scale: CGFloat) {
        Export.save(image, scale: scale, to: folder) { [weak self] result in
            switch result {
            case .success(let file):
                let bytes = ByteCountFormatter.string(fromByteCount: Int64(file.bytes), countStyle: .file)
                Toast.show("Saved · \(bytes)", file.url.lastPathComponent) {
                    NSWorkspace.shared.activateFileViewerSelecting([file.url])
                }
            case .failure(let error):
                Export.copy(image, scale: scale)
                self?.alert("Couldn’t save the file", "\(error.localizedDescription)\n\nThe image was copied to the clipboard so you don’t lose it.")
            }
        }
    }

    private func upload(_ image: CGImage, _ scale: CGFloat) {
        Upload.send(image, scale: scale) { [weak self] result in
            switch result {
            case .success(let link):
                Export.copy(link.absoluteString)
                Toast.show("Link copied", link.absoluteString) { NSWorkspace.shared.open(link) }
            case .failure(let error):
                Export.copy(image, scale: scale)
                self?.alert("Couldn’t upload the image", "\(error.localizedDescription)\n\nThe image was copied to the clipboard so you don’t lose it.")
            }
            if self?.isQuitting == true, Upload.pending == 0 { NSApp.reply(toApplicationShouldTerminate: true) }
        }
    }

    @objc private func chooseFolder() {
        let panel = NSOpenPanel()
        panel.canChooseFiles = false
        panel.canChooseDirectories = true
        panel.canCreateDirectories = true
        panel.directoryURL = folder
        panel.prompt = "Choose"
        NSApp.activate()
        if panel.runModal() == .OK, let url = panel.url { UserDefaults.standard.set(url.path, forKey: "folder") }
    }

    @objc private func toggleLogin() {
        do {
            let service = SMAppService.mainApp
            if service.status == .enabled { try service.unregister() } else { try service.register() }
        } catch {
            alert("Couldn’t change Open at Login", error.localizedDescription)
        }
    }

    @objc private func about() {
        NSApp.activate()
        NSApp.orderFrontStandardAboutPanel(options: [.credits: Self.credits, .version: ""]) // version rỗng thì ẩn số build
    }

    static var credits: NSAttributedString {
        let center = NSMutableParagraphStyle()
        center.alignment = .center
        let style: [NSAttributedString.Key: Any] = [.font: NSFont.systemFont(ofSize: 11), .foregroundColor: NSColor.labelColor, .paragraphStyle: center]
        let year = Calendar(identifier: .gregorian).component(.year, from: Date())
        let text = NSMutableAttributedString(string: "Copyright © \(year) Tran Ngoc Tuan Anh\n", attributes: style)
        text.append(NSAttributedString(string: "rilwis.com", attributes: style.merging([.link: URL(string: "https://rilwis.com")!]) { $1 }))
        return text
    }

    private func askPermission() {
        CGRequestScreenCaptureAccess()
        let ok = alert("TShot needs screen recording access",
                       "Turn on TShot in System Settings → Privacy & Security → Screen & System Audio Recording, then reopen the app.",
                       button: "Open System Settings", cancel: true)
        if ok { NSWorkspace.shared.open(URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture")!) }
    }

    @discardableResult
    private func alert(_ title: String, _ text: String, button: String = "OK", cancel: Bool = false) -> Bool {
        let alert = NSAlert()
        alert.messageText = title
        alert.informativeText = text
        alert.addButton(withTitle: button)
        if cancel { alert.addButton(withTitle: "Not Now") }
        NSApp.activate()
        return alert.runModal() == .alertFirstButtonReturn
    }
}
