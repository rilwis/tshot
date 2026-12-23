import AppKit
import ScreenCaptureKit

struct Shot {
    let screen: NSScreen
    let image: CGImage
}

enum Capture {
    /// Chụp mọi màn hình ở đủ độ phân giải pixel.
    @MainActor static func allScreens() async throws -> [Shot] {
        let content = try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: true)
        let me = content.applications.filter { $0.processID == getpid() }
        var shots: [Shot] = []
        for screen in NSScreen.screens {
            let id = screen.deviceDescription[NSDeviceDescriptionKey("NSScreenNumber")] as? CGDirectDisplayID
            guard let display = content.displays.first(where: { $0.displayID == id }) else { continue }
            let config = SCStreamConfiguration()
            config.width = Int(screen.frame.width * screen.backingScaleFactor)
            config.height = Int(screen.frame.height * screen.backingScaleFactor)
            config.showsCursor = false
            config.captureResolution = .best
            config.colorSpaceName = CGColorSpace.sRGB
            let filter = SCContentFilter(display: display, excludingApplications: me, exceptingWindows: [])
            let image = try await SCScreenshotManager.captureImage(contentFilter: filter, configuration: config)
            shots.append(Shot(screen: screen, image: image))
        }
        return shots
    }
}
