import AppKit
import Carbon.HIToolbox

@_silgen_name("CGSSetSymbolicHotKeyEnabled")
private func CGSSetSymbolicHotKeyEnabled(_ key: Int32, _ enabled: Bool) -> Int32
@_silgen_name("CGSIsSymbolicHotKeyEnabled")
private func CGSIsSymbolicHotKeyEnabled(_ key: Int32) -> Bool

/// Chiếm Cmd+Shift+4 của macOS khi app chạy, trả lại khi thoát.
enum HotKey {
    private static let systemKey: Int32 = 30 // "Save picture of selected area as a file"
    private static let savedState = "systemHotKeyWasEnabled"
    private static var ref: EventHotKeyRef?
    private static var action: () -> Void = {}

    static func install(_ action: @escaping () -> Void) -> Bool {
        self.action = action
        // Còn giá trị cũ nghĩa là lần trước app bị crash: giữ trạng thái gốc đó.
        if UserDefaults.standard.object(forKey: savedState) == nil {
            UserDefaults.standard.set(CGSIsSymbolicHotKeyEnabled(systemKey), forKey: savedState)
        }
        _ = CGSSetSymbolicHotKeyEnabled(systemKey, false)

        var spec = EventTypeSpec(eventClass: OSType(kEventClassKeyboard), eventKind: UInt32(kEventHotKeyPressed))
        InstallEventHandler(GetApplicationEventTarget(), { _, _, _ in
            HotKey.action()
            return noErr
        }, 1, &spec, nil, nil)
        let id = EventHotKeyID(signature: 0x5453_4854, id: 1)
        return RegisterEventHotKey(UInt32(kVK_ANSI_4), UInt32(cmdKey | shiftKey), id,
                                   GetApplicationEventTarget(), 0, &ref) == noErr
    }

    static func restore() {
        if let ref { UnregisterEventHotKey(ref) }
        ref = nil
        guard let enabled = UserDefaults.standard.object(forKey: savedState) as? Bool else { return }
        _ = CGSSetSymbolicHotKeyEnabled(systemKey, enabled)
        UserDefaults.standard.removeObject(forKey: savedState)
    }
}
