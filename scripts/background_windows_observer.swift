import AppKit
import CoreGraphics

// Window-server metadata only. No desktop pixels, AX, activation or posted events.
let app = NSApplication.shared
app.setActivationPolicy(.accessory)
let arguments = Array(CommandLine.arguments.dropFirst())
let screens = NSScreen.screens
func bounds(_ r: NSRect) -> [CGFloat] {
    [r.minX, r.minY, r.width, r.height]
}
func emit(_ row: [String: Any]) {
    let line = try! JSONSerialization.data(withJSONObject: row, options: [.sortedKeys])
    FileHandle.standardOutput.write(line + Data([10]))
}
let displays = screens.enumerated().map { index, screen in
    ["index": index + 1, "id": screen.deviceDescription[NSDeviceDescriptionKey("NSScreenNumber")] as! UInt32,
     "name": screen.localizedName, "frame": bounds(screen.frame), "visible": bounds(screen.visibleFrame),
     "scale": screen.backingScaleFactor,
     "builtin": CGDisplayIsBuiltin(screen.deviceDescription[NSDeviceDescriptionKey("NSScreenNumber")] as! UInt32) != 0] as [String: Any]
}
if arguments.count == 2 && arguments.first == "settings" {
    let inputs = ProcessInfo.processInfo.environment
    let row = ["THRUM_BACKGROUND": inputs["THRUM_BACKGROUND"] ?? "",
               "THRUM_DISPLAY": inputs["THRUM_DISPLAY"] ?? "",
               "pid": String(ProcessInfo.processInfo.processIdentifier)]
    try! JSONSerialization.data(withJSONObject: row).write(to: URL(fileURLWithPath: arguments[1]))
    // Allow open -W to register its exit observer before this tiny bundle exits.
    RunLoop.main.run(until: Date().addingTimeInterval(0.35))
    exit(0)
}
if arguments == ["screens"] {
    emit(["event": "screens", "displays": displays])
    exit(0)
}
if arguments == ["console"] {
    let session = CGSessionCopyCurrentDictionary() as? [String: Any]
    let locked = session?["CGSSessionScreenIsLocked"] as? Bool == true
    emit(["event": "console", "awake": !locked && session?["kCGSSessionOnConsoleKey"] as? Bool == true])
    exit(0)
}
guard let mode = arguments.first, ["witness", "cover", "observe"].contains(mode),
      let index = arguments.dropFirst().first.flatMap(Int.init),
      screens.indices.contains(index - 1) else {
    fatalError("usage: observer screens | console | (witness | cover | observe) display-index [width height]")
}

let workspace = NSWorkspace.shared
let clock = { ProcessInfo.processInfo.systemUptime }
let token = workspace.notificationCenter.addObserver(forName: NSWorkspace.didActivateApplicationNotification,
                                                       object: nil, queue: .main) { (note: Notification) in
    if let running = note.userInfo?[NSWorkspace.applicationUserInfoKey] as? NSRunningApplication {
        emit(["event": "activation", "pid": running.processIdentifier, "time": clock()])
    }
}
let screen = screens[index - 1]
let visible = screen.visibleFrame
let panel: NSPanel?
if mode == "observe" {
    panel = nil
} else {
    let area: NSRect
    if mode == "cover" {
        // Windowed match's client is 640×360 physical pixels at [400, 64] points.
        // Leave the host exposed and allow a margin for the client's titlebar.
        let width = 640 / screen.backingScaleFactor
        let height = 360 / screen.backingScaleFactor
        let x = min(400, max(0, visible.width - width))
        area = NSRect(x: visible.minX + x - 12, y: visible.maxY - 64 - height - 58,
                      width: width + 24, height: height + 72)
    } else {
        area = NSRect(x: visible.midX - 60, y: visible.midY - 40, width: 120, height: 80)
    }
    let overlay = NSPanel(contentRect: area, styleMask: [.borderless, .nonactivatingPanel],
                          backing: .buffered, defer: false)
    overlay.backgroundColor = NSColor(white: 0.25, alpha: 1)
    overlay.isOpaque = true
    overlay.hasShadow = false
    overlay.ignoresMouseEvents = true
    overlay.hidesOnDeactivate = false
    overlay.isFloatingPanel = false
    overlay.level = .normal
    overlay.order(.below, relativeTo: 0)
    panel = overlay
}
emit(["event": "ready", "pid": ProcessInfo.processInfo.processIdentifier,
      "front": workspace.frontmostApplication?.processIdentifier ?? 0,
      "number": panel?.windowNumber ?? 0, "frame": bounds(panel?.frame ?? .zero),
      "time": clock(), "displays": displays])

// Keep changes, not repeated desktop snapshots. Frontmost polling backs up the
// workspace notification in case it arrives after the process has terminated.
var previous: Data?
let timer = Timer.scheduledTimer(withTimeInterval: 0.02, repeats: true) { _ in
    let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements],
                                         kCGNullWindowID) as? [[String: Any]] ?? []
    let windows = list.map { w in
        ["pid": w[kCGWindowOwnerPID as String], "number": w[kCGWindowNumber as String],
         "layer": w[kCGWindowLayer as String], "bounds": w[kCGWindowBounds as String]]
    }.map { $0.compactMapValues { $0 } }
    let row: [String: Any] = ["event": "stack", "front": workspace.frontmostApplication?.processIdentifier ?? 0,
                               "witness_key": panel?.isKeyWindow ?? false, "windows": windows]
    let bytes = try! JSONSerialization.data(withJSONObject: row, options: [.sortedKeys])
    if bytes != previous {
        var sample = row
        sample["time"] = clock()
        emit(sample)
        previous = bytes
    }
}
withExtendedLifetime((token, panel, timer)) { RunLoop.main.run() }
