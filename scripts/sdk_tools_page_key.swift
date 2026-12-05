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
    fatalError("expected a game PID and panel or toggle-bright")
}
let requested = CommandLine.arguments.dropFirst(2).first
let app = AXUIElementCreateApplication(pid)
func attribute(_ node: AXUIElement, _ key: String) -> Any? {
    var value: CFTypeRef?
    return AXUIElementCopyAttributeValue(node, key as CFString, &value) == .success ? value : nil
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
fail("expected a direct panel query or AXPress action")
