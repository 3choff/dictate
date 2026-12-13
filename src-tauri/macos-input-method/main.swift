import AppKit
import InputMethodKit
import Darwin

private let implicitRange = NSRange(location: NSNotFound, length: 0)
private weak var activeController: DictateInputController?
// The recording belongs to Dictate, while IMK controllers belong to text clients.
private var recordingSession: String?

@objc(DictateInputController)
final class DictateInputController: IMKInputController {
    private var liveSession: String?
    private var destinationPID: pid_t = 0
    private var provisionalText: String?
    private var markedStart: Int?
    private var previewsEnabled = true

    override func activateServer(_ sender: Any!) {
        super.activateServer(sender)
        if activeController !== self { clearTracking() }
        activeController = self
        liveSession = recordingSession
        previewsEnabled = true
        destinationPID = NSWorkspace.shared.frontmostApplication?.processIdentifier ?? 0
    }

    override func deactivateServer(_ sender: Any!) {
        restoreSelection()
        liveSession = nil
        if activeController === self { activeController = nil }
        super.deactivateServer(sender)
    }

    override func handle(_ event: NSEvent!, client sender: Any!) -> Bool {
        // Between utterances editing keys (including voice-generated Delete)
        // operate on the current selection without ending the IMK session.
        if event.type == .keyDown && !event.modifierFlags.contains(.control)
            && !event.modifierFlags.contains(.command) && liveSession != nil
            && event.cgEvent?.getIntegerValueField(.eventSourceUserData) != 100,
            let text = provisionalText {
            if let range = replacementRange(), let target = client() {
                target.insertText(text, replacementRange: range)
            }
            clearTracking()
            liveSession = nil
        }
        return false
    }

    private func clearTracking() {
        provisionalText = nil
        markedStart = nil
    }

    // InputMethodKit owns the marked span for this client. Its selection
    // can be relative, stale, or unavailable while composition is active.
    private func replacementRange() -> NSRange? {
        guard let text = provisionalText else { return implicitRange }
        guard let target = client(), let start = markedStart else { return nil }
        let marked = target.markedRange()
        if marked.location != NSNotFound && marked.length > 0 {
            return implicitRange
        }

        // Some editors commit marked text early. Only replace plain text
        // when the editor confirms both the contents and the selection.
        let selected = target.selectedRange()
        let expected = NSRange(location: start, length: text.utf16.count)
        guard selected == expected ||
                (selected.length == 0 && selected.location == NSMaxRange(expected)),
              target.attributedSubstring(from: expected)?.string == text else { return nil }
        return expected
    }

    private func restoreSelection() {
        if provisionalText != nil, let range = replacementRange(), let target = client() {
            let marked = target.markedRange()
            if marked.location != NSNotFound && marked.length > 0 {
                // Empty insertText can be ignored by Chromium clients.
                // Cancel the marked composition before executing a command.
                target.setMarkedText("", selectionRange: NSRange(location: 0, length: 0),
                                     replacementRange: range)
            } else {
                target.insertText("", replacementRange: range)
            }
        }
        clearTracking()
    }

    func receive(_ request: [String: Any]) -> [String: Any] {
        let operation = request["operation"] as? String ?? ""
        guard activeController === self,
            destinationPID == NSWorkspace.shared.frontmostApplication?.processIdentifier,
            let target = client() else {
            return deferUpdate(request)
        }
        if operation == "begin" {
            restoreSelection()
            previewsEnabled = true
            liveSession = UUID().uuidString
            recordingSession = liveSession
            return ["session": liveSession!]
        }
        if let token = recordingSession, token == request["session"] as? String,
            liveSession != token {
            clearTracking()
            liveSession = token
            previewsEnabled = true
        }
        guard let session = liveSession, session == request["session"] as? String else {
            return ["error": "The text input session changed. Start dictation again in the destination field."]
        }
        if operation == "partial" && !previewsEnabled { return ["ok": true] }
        let replacement: NSRange
        if let tracked = replacementRange() {
            replacement = tracked
        } else {
            // The user moved the caret, changed fields, or edited the preview.
            // Forget the old span and continue at the current native selection.
            // Never reuse a replacement range from the previous destination.
            clearTracking()
            previewsEnabled = true
            replacement = implicitRange
        }
        switch operation {
        case "partial":
            let text = request["text"] as? String ?? ""
            if text.isEmpty { restoreSelection(); return ["ok": true] }
            if provisionalText == nil {
                let selected = target.selectedRange()
                if selected.location == NSNotFound {
                    previewsEnabled = false
                    return ["ok": true]
                }
                if selected.length > 0 {
                    // Preserve native selections, including a previous voice
                    // command's Select All. Marking text here would collapse
                    // that selection before a subsequent editing command.
                    // The final result can replace it via insertText instead.
                    return ["ok": true]
                }
                markedStart = selected.location
            }
            target.setMarkedText(text, selectionRange: NSRange(location: text.utf16.count, length: 0), replacementRange: replacement)
            // Some clients publish their marked range asynchronously. Validate
            // before the next edit, after the client has processed this update.
            provisionalText = text
        case "commit":
            target.insertText(request["text"] as? String ?? "", replacementRange: replacement)
            clearTracking()
        case "clear":
            restoreSelection()
        case "end":
            restoreSelection()
            liveSession = nil
            recordingSession = nil
        default:
            return ["error": "Unknown composition operation."]
        }
        return ["ok": true]
    }
}

// A click on app chrome or an input-source transition is not a recording error.
// Keep the recording token so the next compatible IMK client can adopt it.
private func deferUpdate(_ request: [String: Any]) -> [String: Any] {
    let operation = request["operation"] as? String ?? ""
    guard operation != "begin", let token = recordingSession,
        token == request["session"] as? String else {
        return ["error": "Select Dictate Live in the input menu for the text field you want to dictate into."]
    }
    if operation == "end" { recordingSession = nil }
    return ["ok": true, "deferred": true]
}

private func reply(to data: Data) -> Data {
    let response: [String: Any]
    if let request = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
        let deadline = request["deadline"] as? Double,
        Date().timeIntervalSince1970 * 1000 < deadline {
        response = activeController?.receive(request)
            ?? deferUpdate(request)
    } else {
        response = ["error": "The composition request expired or was invalid."]
    }
    return (try? JSONSerialization.data(withJSONObject: response)) ?? Data()
}

private func startSocketServer() throws {
    let directory = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        .appendingPathComponent("com.3choff.dictate/ime", isDirectory: true)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true,
        attributes: [.posixPermissions: 0o700])
    chmod(directory.path, 0o700)
    let path = directory.appendingPathComponent("control.sock").path
    var address = sockaddr_un()
    address.sun_family = sa_family_t(AF_UNIX)
    let bytes = Array(path.utf8CString)
    guard bytes.count <= MemoryLayout.size(ofValue: address.sun_path) else {
        throw NSError(domain: "DictateInput", code: 1)
    }
    withUnsafeMutableBytes(of: &address.sun_path) { buffer in
        buffer.copyBytes(from: bytes.map { UInt8(bitPattern: $0) })
    }
    let descriptor = socket(AF_UNIX, SOCK_STREAM, 0)
    guard descriptor >= 0 else { throw NSError(domain: NSPOSIXErrorDomain, code: Int(errno)) }
    unlink(path)
    let bound = withUnsafePointer(to: &address) {
        $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
            bind(descriptor, $0, socklen_t(MemoryLayout<sockaddr_un>.size))
        }
    }
    guard bound == 0 && listen(descriptor, 4) == 0 else {
        close(descriptor)
        throw NSError(domain: NSPOSIXErrorDomain, code: Int(errno))
    }
    chmod(path, 0o600)
    DispatchQueue.global(qos: .userInitiated).async {
        while true {
            let connection = accept(descriptor, nil, nil)
            if connection < 0 { continue }
            var timeout = timeval(tv_sec: 2, tv_usec: 0)
            setsockopt(connection, SOL_SOCKET, SO_RCVTIMEO, &timeout, socklen_t(MemoryLayout<timeval>.size))
            setsockopt(connection, SOL_SOCKET, SO_SNDTIMEO, &timeout, socklen_t(MemoryLayout<timeval>.size))
            var noSignal: Int32 = 1
            setsockopt(connection, SOL_SOCKET, SO_NOSIGPIPE, &noSignal, socklen_t(MemoryLayout<Int32>.size))
            var data = Data()
            var buffer = [UInt8](repeating: 0, count: 4096)
            while data.count <= 1_048_576 {
                let count = read(connection, &buffer, buffer.count)
                if count <= 0 { break }
                data.append(contentsOf: buffer.prefix(count))
                if data.last == 10 { break }
            }
            if data.count <= 1_048_576 {
                let response = DispatchQueue.main.sync { reply(to: data) } + Data([10])
                response.withUnsafeBytes { raw in
                    var sent = 0
                    while sent < raw.count {
                        let count = write(connection, raw.baseAddress!.advanced(by: sent), raw.count - sent)
                        if count <= 0 { break }
                        sent += count
                    }
                }
            }
            close(connection)
        }
    }
}

final class AppDelegate: NSObject, NSApplicationDelegate {
    private var server: IMKServer?
    func applicationDidFinishLaunching(_ notification: Notification) {
        server = IMKServer(name: "com.3choff.inputmethod.DictateLive.connection",
            bundleIdentifier: "com.3choff.inputmethod.DictateLive")
        do { try startSocketServer() }
        catch { NSLog("Dictate Live could not start its local connection: %@", String(describing: error)) }
    }
}

let application = NSApplication.shared
let delegate = AppDelegate()
application.delegate = delegate
application.setActivationPolicy(.prohibited)
application.run()
