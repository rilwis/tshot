import AppKit

/// Gửi ảnh tới server/index.php và nhận về link.
enum Upload {
    /// Đổi cùng lúc với server/index.php và win/src/upload.rs. Dùng host riêng: defaults write com.rilwis.tshot server https://…
    static var server = UserDefaults.standard.string(forKey: "server").flatMap(URL.init) ?? URL(string: "https://tshot.invalid/")!
    /// Số ảnh đang gửi, chỉ dùng ở luồng chính.
    private(set) static var pending = 0

    struct Failure: LocalizedError { let errorDescription: String? }

    static func send(_ image: CGImage, scale: CGFloat, done: @escaping (Result<URL, Error>) -> Void) {
        pending += 1
        Task.detached(priority: .userInitiated) {
            let result: Result<URL, Error>
            do { result = .success(try await post(image, scale)) } catch { result = .failure(error) }
            await MainActor.run {
                pending -= 1
                done(result)
            }
        }
    }

    private static func post(_ image: CGImage, _ scale: CGFloat) async throws -> URL {
        guard let best = Export.smallest(image, scale: scale) else { throw CocoaError(.fileWriteUnknown) }
        var request = URLRequest(url: server, timeoutInterval: 30)
        request.httpMethod = "POST"
        request.setValue("image/\(best.ext)", forHTTPHeaderField: "Content-Type")
        let (data, response) = try await URLSession.shared.upload(for: request, from: best.data)
        let status = (response as? HTTPURLResponse)?.statusCode ?? 0
        let text = String(decoding: data, as: UTF8.self)
        if status == 201, let link = URL(string: text), link.host == server.host { return link }
        // Script trả lời bằng một câu ngắn; trang lỗi của web server thì không đưa cho người dùng.
        let isPlain = response.mimeType == "text/plain" && status >= 400 && text.count < 200
        throw Failure(errorDescription: isPlain ? text : "The server gave an unexpected answer (\(status)).")
    }
}
