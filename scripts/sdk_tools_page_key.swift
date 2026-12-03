import AppKit
import ApplicationServices
import CoreGraphics

if CommandLine.arguments.dropFirst().first == "console" {
    let session = CGSessionCopyCurrentDictionary() as? [String: Any]
    let onConsole = session?["kCGSSessionOnConsoleKey"] as? Bool == true
    let locked = session?["CGSSessionScreenIsLocked"] as? Bool == true
    print(onConsole && !locked ? "awake" : "unavailable")
    exit(0)
}
guard (2...3).contains(CommandLine.arguments.count),
      let pid = Int32(CommandLine.arguments[1]) else {
    fatalError("expected a game PID and optional F1, F2, prepare or panel")
}
let requested = CommandLine.arguments.dropFirst(2).first
let app = AXUIElementCreateApplication(pid)
func attribute(_ node: AXUIElement, _ key: String) -> Any? {
    var value: CFTypeRef?
    return AXUIElementCopyAttributeValue(node, key as CFString, &value) == .success ? value : nil
}
func gameWindow() -> AXUIElement? {
    let windows = attribute(app, kAXWindowsAttribute) as? [AXUIElement] ?? []
    return windows.first {
        attribute($0, kAXSubroleAttribute) as? String == kAXStandardWindowSubrole
    }
}
func fail(_ message: String) -> Never {
    FileHandle.standardError.write(Data((message + "\n").utf8))
    exit(1)
}
guard AXIsProcessTrusted() else { fail("no existing accessibility access") }
if requested == "panel" {
    let windows = attribute(app, kAXWindowsAttribute) as? [AXUIElement] ?? []
    func controls(_ node: AXUIElement) -> [[String: Any]] {
        let keys = [kAXRoleAttribute, kAXTitleAttribute, kAXValueAttribute, kAXMinValueAttribute, kAXMaxValueAttribute]
        var row: [String: Any] = [:]
        for key in keys {
            if let value = attribute(node, key), value is NSString || value is NSNumber {
                row[key] = value
            }
        }
        return [row] + (attribute(node, kAXChildrenAttribute) as? [AXUIElement] ?? []).flatMap(controls)
    }
    let rows = windows.flatMap(controls)
    let bytes = try JSONSerialization.data(withJSONObject: rows, options: [.sortedKeys])
    print(String(decoding: bytes, as: UTF8.self))
    exit(0)
}
// Activation from an unattended helper is cooperative. Bring forward this
// specific window through Accessibility, which works from the verifier too.
let deadline = ProcessInfo.processInfo.systemUptime + 20
var focused = false
var placed = requested != "prepare"
var front = AXError.noValue
var raised = AXError.noValue
while ProcessInfo.processInfo.systemUptime < deadline && kill(pid, 0) == 0 {
    if let window = gameWindow() {
        if !placed {
            var point = CGPoint(x: 55, y: 130)
            if let value = AXValueCreate(.cgPoint, &point) {
                placed = AXUIElementSetAttributeValue(window, kAXPositionAttribute as CFString, value) == .success
            }
        }
        front = AXUIElementSetAttributeValue(app, kAXFrontmostAttribute as CFString, kCFBooleanTrue)
        raised = AXUIElementPerformAction(window, kAXRaiseAction as CFString)
        let focusedWindow = attribute(app, kAXFocusedWindowAttribute)
        if placed, raised == .success,
           NSWorkspace.shared.frontmostApplication?.processIdentifier == pid,
           let focusedWindow, CFEqual(focusedWindow as CFTypeRef, window) {
            focused = true
            break
        }
    }
    Thread.sleep(forTimeInterval: 0.1)
}
guard focused else {
    fail("game \(pid) could not receive window input (placed=\(placed), AX front=\(front.rawValue), AX raise=\(raised.rawValue), front PID=\(NSWorkspace.shared.frontmostApplication?.processIdentifier ?? 0))")
}
if requested == "prepare" { exit(0) }
guard CGPreflightPostEventAccess() else {
    fatalError("cannot post a key to the game without existing event access")
}
Thread.sleep(forTimeInterval: 0.3)
let key = requested == "F2" ? 120 : 122
for down in [true, true, false] {
    guard let event = CGEvent(keyboardEventSource: nil, virtualKey: CGKeyCode(key), keyDown: down) else {
        fatalError("cannot prepare the F1 key")
    }
    event.postToPid(pid)
    Thread.sleep(forTimeInterval: 0.05)
}
