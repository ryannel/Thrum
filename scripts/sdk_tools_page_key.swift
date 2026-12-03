import AppKit
import ApplicationServices
import CoreGraphics

guard (2...3).contains(CommandLine.arguments.count),
      let pid = Int32(CommandLine.arguments[1]) else {
    fatalError("expected a game PID and optional F1, F2 or activate")
}
let requested = CommandLine.arguments.dropFirst(2).first
func attribute(_ node: AXUIElement, _ key: String) -> Any? {
    var value: CFTypeRef?
    return AXUIElementCopyAttributeValue(node, key as CFString, &value) == .success ? value : nil
}
func gameWindow() -> AXUIElement? {
    let app = AXUIElementCreateApplication(pid)
    let windows = attribute(app, kAXWindowsAttribute) as? [AXUIElement] ?? []
    return windows.first {
        attribute($0, kAXSubroleAttribute) as? String == kAXStandardWindowSubrole
    }
}
if requested == "panel" || requested == "position" {
    guard AXIsProcessTrusted() else { fatalError("no existing accessibility access") }
    let app = AXUIElementCreateApplication(pid)
    let windows = attribute(app, kAXWindowsAttribute) as? [AXUIElement] ?? []
    if requested == "position" {
        guard let window = gameWindow() else { fatalError("no game window") }
        var point = CGPoint(x: 55, y: 130)
        guard let value = AXValueCreate(.cgPoint, &point),
              AXUIElementSetAttributeValue(window, kAXPositionAttribute as CFString, value) == .success else {
            fatalError("could not position the game beside the tools")
        }
    } else {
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
    }
    exit(0)
}
let deadline = Date().addingTimeInterval(10)
while Date() < deadline {
    if let game = NSRunningApplication(processIdentifier: pid),
       game.isFinishedLaunching {
        game.activate()
        if game.isActive { break }
    }
    Thread.sleep(forTimeInterval: 0.1)
}
guard NSRunningApplication(processIdentifier: pid)?.isActive == true else {
    fatalError("game \(pid) did not become active")
}
if requested == "activate" { exit(0) }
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
