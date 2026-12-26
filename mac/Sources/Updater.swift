import AppKit
import Security

/// Hỏi GitHub mỗi ngày xem có bản mới không. Có thì báo qua `onFound`.
@MainActor
final class Updater {
    struct Release: Decodable {
        struct Asset: Decodable { let name: String, browser_download_url: URL }
        let tag_name: String
        let assets: [Asset]
    }

    nonisolated static let page = URL(string: "https://github.com/rilwis/tshot/releases/latest")!
    private static let feed = URL(string: "https://api.github.com/repos/rilwis/tshot/releases/latest")!
    private static let current = version(of: Bundle.main.bundleURL)

    private let network = URLSession(configuration: .ephemeral)
    private var lastCheck = Date.distantPast
    private var onFound: () -> Void = {}
    private(set) var available: Release?

    nonisolated init() {}

    /// Thử lại mỗi giờ cho tới khi hỏi được, rồi nghỉ một ngày. Timer 24 giờ sẽ bị trễ vì không chạy khi máy ngủ.
    func start(onFound: @escaping () -> Void) {
        self.onFound = onFound
        let timer = Timer(timeInterval: 3600, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { self?.checkIfDue() }
        }
        timer.tolerance = 600
        RunLoop.main.add(timer, forMode: .common)
        checkIfDue()
    }

    private func checkIfDue() {
        guard Date().timeIntervalSince(lastCheck) > 86_400 else { return }
        Task {
            guard let (data, _) = try? await network.data(from: Self.feed),
                  let release = try? JSONDecoder().decode(Release.self, from: data) else { return }
            lastCheck = Date()
            available = Self.isNewer(release.tag_name, than: Self.current) ? release : nil
            if available != nil { onFound() }
        }
    }

    nonisolated static func isNewer(_ a: String, than b: String) -> Bool {
        a.compare(b, options: .numeric) == .orderedDescending
    }

    private nonisolated static func version(of app: URL) -> String {
        NSDictionary(contentsOf: app.appendingPathComponent("Contents/Info.plist"))?["CFBundleShortVersionString"] as? String ?? ""
    }

    /// Tải bản mới, đợi tới lúc `isIdle` rồi thay app đang chạy và mở lại.
    func install(isIdle: () -> Bool) async throws {
        guard let release = available, let asset = release.assets.first(where: { $0.name == "TShot.dmg" }) else { throw CocoaError(.fileNoSuchFile) }
        let files = FileManager.default, app = Bundle.main.bundleURL
        let temp = try files.url(for: .itemReplacementDirectory, in: .userDomainMask, appropriateFor: app, create: true)
        defer { try? files.removeItem(at: temp) }
        let new = temp.appendingPathComponent("TShot.app")
        let (dmg, _) = try await network.download(from: asset.browser_download_url)
        defer { try? files.removeItem(at: dmg) }
        try await Task.detached {
            let disk = temp.appendingPathComponent("disk").path
            try Self.run("/usr/bin/hdiutil", "attach", "-quiet", "-nobrowse", "-readonly", "-mountpoint", disk, dmg.path)
            defer { try? Self.run("/usr/bin/hdiutil", "detach", "-quiet", "-force", disk) }
            try Self.run("/usr/bin/ditto", disk + "/TShot.app", new.path)
            try Self.verify(new)
            // Chữ ký không cho biết bản nào mới hơn: chặn việc đưa lại một bản cũ có chữ ký thật.
            guard Self.version(of: new) == release.tag_name else { throw CocoaError(.fileReadCorruptFile) }
        }.value
        while !isIdle() { try await Task.sleep(for: .seconds(2)) }
        _ = try files.replaceItemAt(app, withItemAt: new)
        relaunch(app)
    }

    /// Bản mới phải được ký bằng đúng chứng chỉ của app đang chạy.
    private nonisolated static func verify(_ app: URL) throws {
        func check(_ status: OSStatus) throws {
            if status != errSecSuccess { throw NSError(domain: NSOSStatusErrorDomain, code: Int(status)) }
        }
        var me: SecCode?, mine: SecStaticCode?, new: SecStaticCode?, requirement: SecRequirement?
        try check(SecCodeCopySelf([], &me))
        try check(SecCodeCopyStaticCode(me!, [], &mine))
        try check(SecCodeCopyDesignatedRequirement(mine!, [], &requirement))
        try check(SecStaticCodeCreateWithPath(app as CFURL, [], &new))
        let flags = SecCSFlags(rawValue: kSecCSStrictValidate | kSecCSCheckAllArchitectures | kSecCSCheckNestedCode)
        try check(SecStaticCodeCheckValidity(new!, flags, requirement))
    }

    private nonisolated static func run(_ tool: String, _ arguments: String...) throws {
        let process = try Process.run(URL(fileURLWithPath: tool), arguments: arguments)
        process.waitUntilExit()
        if process.terminationStatus != 0 { throw CocoaError(.fileReadCorruptFile) }
    }

    /// Đợi app thoát hẳn mới mở lại, vì TShot chỉ cho chạy một bản. `-g` để không cướp focus của app đang dùng.
    private func relaunch(_ app: URL) {
        let script = "while kill -0 $0 2>/dev/null; do sleep 0.1; done; exec open -g \"$1\""
        _ = try? Process.run(URL(fileURLWithPath: "/bin/sh"), arguments: ["-c", script, "\(getpid())", app.path])
        NSApp.terminate(nil)
    }
}
