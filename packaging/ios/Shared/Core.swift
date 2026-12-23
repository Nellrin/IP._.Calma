import Foundation

/// The tasks, the figures and the drawings, which live in Rust (`src/widget.rs`).
enum Core {
    /// The folder that the app shares with its widgets. A tool such as AltStore gives the
    /// group another name, and writes it in Info.plist.
    static let folder: URL = {
        let renamed = Bundle.main.object(forInfoDictionaryKey: "ALTAppGroups") as? [String]
        let group = renamed?.first ?? "group.app.calma.todo"
        return FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: group)
            ?? URL.documentsDirectory
    }()

    static func ask(_ what: String, _ more: [String: Any] = [:]) -> Data {
        var request = more
        request["dir"] = folder.path
        request["what"] = what
        guard let json = try? JSONSerialization.data(withJSONObject: request) else { return Data() }
        return json.withUnsafeBytes { bytes in
            var size = 0
            let start = bytes.bindMemory(to: UInt8.self).baseAddress
            guard let answer = calma_call(start, json.count, &size) else { return Data() }
            defer { calma_free(answer, size) }
            return Data(bytes: answer, count: size)
        }
    }
}
