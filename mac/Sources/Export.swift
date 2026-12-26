import AppKit
import UniformTypeIdentifiers

enum Export {
    static var board = NSPasteboard.general // test thay bằng clipboard riêng
    /// Hàng đợi tuần tự: ảnh copy sau luôn ghi đè ảnh copy trước.
    private static let clipboard = DispatchQueue(label: "tshot.clipboard", qos: .userInitiated)
    private static let files = DispatchQueue(label: "tshot.files", qos: .userInitiated)

    static func copy(_ image: CGImage, scale: CGFloat, wait: Bool = false) {
        let work = {
            guard let png = encode(image, .png, scale: scale) else { return }
            board.clearContents()
            board.setData(png, forType: .png)
        }
        if wait { clipboard.sync(execute: work) } else { clipboard.async(execute: work) }
    }

    static func copy(_ text: String) {
        clipboard.async {
            board.clearContents()
            board.setString(text, forType: .string)
        }
    }

    static func save(_ image: CGImage, scale: CGFloat, to folder: URL,
                     done: @escaping (Result<(url: URL, bytes: Int), Error>) -> Void) {
        let name = fileName()
        files.async {
            let result = Result {
                guard let best = smallest(image, scale: scale) else { throw CocoaError(.fileWriteUnknown) }
                try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
                var url = folder.appendingPathComponent("\(name).\(best.ext)")
                var n = 2
                while FileManager.default.fileExists(atPath: url.path) {
                    url = folder.appendingPathComponent("\(name) (\(n)).\(best.ext)")
                    n += 1
                }
                try best.data.write(to: url, options: .atomic)
                return (url: url, bytes: best.data.count)
            }
            DispatchQueue.main.async { done(result) }
        }
    }

    /// Chờ các file đang ghi dở trước khi app thoát.
    static func flush() {
        clipboard.sync {}
        files.sync {}
    }

    private static func fileName() -> String {
        let format = DateFormatter()
        format.locale = Locale(identifier: "en_US_POSIX")
        format.dateFormat = "yyyy-MM-dd 'at' HH.mm.ss"
        return format.string(from: Date())
    }

    /// Nén song song mọi định dạng rồi giữ bản nhỏ nhất.
    static func candidates(_ image: CGImage, scale: CGFloat) -> [(data: Data, ext: String)] {
        let encoders: [(String, () -> Data?)] = [
            ("png", { encode(image, .png, scale: scale) }),
            ("jpg", { encode(image, .jpeg, scale: scale) }),
            ("webp", { webp(image, lossless: false) }),
            ("webp", { webp(image, lossless: true) }),
        ]
        var results = [Data?](repeating: nil, count: encoders.count)
        let lock = NSLock()
        DispatchQueue.concurrentPerform(iterations: encoders.count) { i in
            let data = encoders[i].1()
            lock.withLock { results[i] = data }
        }
        return zip(results, encoders).compactMap { data, encoder in data.map { ($0, encoder.0) } }
    }

    static func smallest(_ image: CGImage, scale: CGFloat) -> (data: Data, ext: String)? {
        candidates(image, scale: scale).min { $0.data.count < $1.data.count }
    }

    private static func encode(_ image: CGImage, _ type: UTType, scale: CGFloat) -> Data? {
        let data = NSMutableData()
        guard let dest = CGImageDestinationCreateWithData(data, type.identifier as CFString, 1, nil) else { return nil }
        CGImageDestinationAddImage(dest, image, [
            kCGImageDestinationLossyCompressionQuality: 0.85,
            kCGImagePropertyDPIWidth: 72 * scale,
            kCGImagePropertyDPIHeight: 72 * scale,
        ] as CFDictionary)
        return CGImageDestinationFinalize(dest) ? data as Data : nil
    }

    /// `image` phải là RGBX 8 bit, đúng như OverlayView.render() tạo ra.
    private static func webp(_ image: CGImage, lossless: Bool) -> Data? {
        guard let pixels = image.dataProvider?.data, let bytes = CFDataGetBytePtr(pixels) else { return nil }
        var out: UnsafeMutablePointer<UInt8>?
        let size = tshot_webp(bytes, Int32(image.width), Int32(image.height), Int32(image.bytesPerRow),
                              lossless ? 75 : 85, lossless ? 1 : 0, &out)
        guard size > 0, let out else { return nil }
        defer { tshot_webp_free(out) }
        return Data(bytes: out, count: size)
    }
}
