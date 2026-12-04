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
if requested == "toggle-bright" {
    func checkbox(_ node: AXUIElement) -> AXUIElement? {
        let children = attribute(node, kAXChildrenAttribute) as? [AXUIElement] ?? []
        for (index, child) in children.enumerated() {
            if attribute(child, kAXValueAttribute) as? String == "Bright status",
               children.indices.contains(index + 1),
               attribute(children[index + 1], kAXRoleAttribute) as? String == kAXCheckBoxRole {
                return children[index + 1]
            }
            if let found = checkbox(child) { return found }
        }
        return nil
    }
    let windows = attribute(app, kAXWindowsAttribute) as? [AXUIElement] ?? []
    guard let button = windows.lazy.compactMap(checkbox).first,
          AXUIElementPerformAction(button, kAXPressAction as CFString) == .success else {
        fail("could not press Bright status in the game panel")
    }
    exit(0)
}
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
if requested == "MouseLeft" {
    guard let window = gameWindow(),
          let position = attribute(window, kAXPositionAttribute) else {
        fail("game window has no position")
    }
    var origin = CGPoint.zero
    guard AXValueGetValue(position as! AXValue, .cgPoint, &origin) else {
        fail("could not read game window position")
    }
    let point = CGPoint(x: origin.x + 120, y: origin.y + 120)
    var receiver: AXUIElement?
    var receiverPid: pid_t = 0
    guard AXUIElementCopyElementAtPosition(AXUIElementCreateSystemWide(),
              Float(point.x), Float(point.y), &receiver) == .success,
          let receiver, AXUIElementGetPid(receiver, &receiverPid) == .success,
          receiverPid == pid else {
        fail("the left button's screen point does not belong to the game")
    }
    // A window-server mouse event is hit-tested at its screen location. Posting
    // directly to the process delivers keys but can omit the native window target.
    for type in [CGEventType.mouseMoved, .leftMouseDown, .leftMouseUp] {
        guard let event = CGEvent(mouseEventSource: nil, mouseType: type,
                                  mouseCursorPosition: point, mouseButton: .left) else {
            fail("cannot prepare the left button")
        }
        event.setIntegerValueField(.mouseEventClickState, value: 1)
        event.post(tap: .cghidEventTap)
        Thread.sleep(forTimeInterval: 0.05)
    }
    exit(0)
}
let key = requested == "F2" ? 120 : 122
for down in [true, true, false] {
    guard let event = CGEvent(keyboardEventSource: nil, virtualKey: CGKeyCode(key), keyDown: down) else {
        fatalError("cannot prepare the F1 key")
    }
    event.postToPid(pid)
    Thread.sleep(forTimeInterval: 0.05)
}
