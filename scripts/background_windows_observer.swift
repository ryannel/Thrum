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
    let id = screen.deviceDescription[NSDeviceDescriptionKey("NSScreenNumber")] as! UInt32
    let name = screen.localizedName
    // Match the repository's descriptor and name, not all external or virtual
    // monitors. Other pre-existing screens must persist. `T-*` displays are the
    // per-run displays of checkouts from before the shared display.
    let ours = CGDisplayVendorNumber(id) == 505 && CGDisplayModelNumber(id) == 1
    let shared = ours && name == "Thrum Shared Display"
    let temporary = shared || (ours && name.range(of: "^T-[0-9a-f]{10}$", options: .regularExpression) != nil)
    return ["index": index + 1, "id": id, "name": name, "frame": bounds(screen.frame),
            "visible": bounds(screen.visibleFrame), "scale": screen.backingScaleFactor,
            "builtin": CGDisplayIsBuiltin(id) == 1, "main": CGMainDisplayID() == id,
            "temporary": temporary, "shared": shared] as [String: Any]
}
if arguments.count == 2 && arguments.first == "settings" {
    let inputs = ProcessInfo.processInfo.environment
    let row = ["THRUM_BACKGROUND": inputs["THRUM_BACKGROUND"] ?? "",
               "THRUM_DISPLAY": inputs["THRUM_DISPLAY"] ?? "",
               "THRUM_VIRTUAL_DISPLAY_ID": inputs["THRUM_VIRTUAL_DISPLAY_ID"] ?? "",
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
guard let mode = arguments.first, ["witness", "cover", "observe", "physical-cover", "lifetime"].contains(mode),
      let index = arguments.dropFirst().first.flatMap(Int.init),
      screens.indices.contains(index - 1) else {
    fatalError("usage: observer screens | console | (witness | cover | observe | physical-cover | lifetime) display-index [run-area]")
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
let launch = ProcessInfo.processInfo.environment
let role = ["build", "review", "plan"].contains(launch["ORCHESTRATE_ROLE"] ?? "")
if role && mode != "observe" && mode != "lifetime" {
    let selected = displays[index - 1]
    let leased = selected["shared"] as? Bool == true
        && launch["THRUM_VIRTUAL_DISPLAY_ID"] == (selected["id"] as? UInt32).map(String.init)
        && launch["THRUM_DISPLAY"]?.hasSuffix(":" + (arguments.dropFirst(2).first ?? "")) == true
    if mode == "physical-cover" || !leased {
        let reader = Process()
        reader.executableURL = URL(fileURLWithPath: "/usr/bin/python3")
        reader.arguments = ["-E", "-s", URL(fileURLWithPath: #filePath).deletingLastPathComponent()
            .appendingPathComponent("panel_access.py").path]
        let admitted: Bool
        do {
            try reader.run()
            reader.waitUntilExit()
            admitted = reader.terminationStatus == 0
        } catch {
            admitted = false
        }
        if !admitted {
            FileHandle.standardError.write(Data("Window witnesses need a leased run area from scripts/background_launch.py or a live panel sitting. For panel work, end BLOCKED needs_access and name the sitting.\n".utf8))
            exit(75)
        }
    }
}
// An optional run area, "x,y,width,height" in points from the display's top-left corner:
// overlays then stay inside it, less any part the menu bar covers, as thrum-app places windows.
var visible = screen.visibleFrame
if let area = arguments.dropFirst(2).first {
    let v = area.split(separator: ",").compactMap { Double($0) }
    precondition(v.count == 4, "run area must be x,y,width,height")
    let f = screen.frame
    visible = NSRect(x: f.minX + v[0], y: f.maxY - v[1] - v[3], width: v[2], height: v[3])
        .intersection(screen.visibleFrame)
}
func overlay(_ area: NSRect) -> NSPanel {
    let panel = NSPanel(contentRect: area, styleMask: [.borderless, .nonactivatingPanel],
                        backing: .buffered, defer: false)
    panel.backgroundColor = NSColor(white: 0.25, alpha: 1)
    panel.isOpaque = true
    panel.hasShadow = false
    panel.ignoresMouseEvents = true
    panel.hidesOnDeactivate = false
    panel.isFloatingPanel = false
    panel.level = .normal
    return panel
}
var physicalCover: NSPanel?
var physicalProbe: NSPanel?
if mode == "physical-cover" {
    let physical = screens.first {
        let id = $0.deviceDescription[NSDeviceDescriptionKey("NSScreenNumber")] as! UInt32
        return CGDisplayIsBuiltin(id) == 1
    }!
    let probe = overlay(physical.frame.insetBy(dx: 20, dy: 45))
    let cover = overlay(physical.frame)
    probe.order(.below, relativeTo: 0)
    cover.order(.above, relativeTo: probe.windowNumber)
    physicalProbe = probe
    physicalCover = cover
}
let panel: NSPanel?
if mode == "observe" || mode == "lifetime" {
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
    let witness = overlay(area)
    witness.order(.below, relativeTo: 0)
    panel = witness
}

emit(["event": "ready", "pid": ProcessInfo.processInfo.processIdentifier,
      "front": workspace.frontmostApplication?.processIdentifier ?? 0,
      "number": panel?.windowNumber ?? 0, "frame": bounds(panel?.frame ?? .zero),
      "time": clock(), "displays": displays,
      "physical_probe": physicalProbe?.windowNumber ?? 0,
      "physical_cover": physicalCover?.windowNumber ?? 0])

// Keep changes, not repeated desktop snapshots. Frontmost polling backs up the
// workspace notification in case it arrives after the process has terminated.
var previous: Data?
let timer = Timer.scheduledTimer(withTimeInterval: 0.02, repeats: true) { _ in
    let options: CGWindowListOption = mode == "lifetime" ? [.excludeDesktopElements] :
        [.optionOnScreenOnly, .excludeDesktopElements]
    let list = CGWindowListCopyWindowInfo(options,
                                         kCGNullWindowID) as? [[String: Any]] ?? []
    let windows = list.map { w in
        let owner = w[kCGWindowOwnerPID as String] as? Int32 ?? -1
        return ["pid": w[kCGWindowOwnerPID as String], "number": w[kCGWindowNumber as String],
         "group": owner > 0 ? getpgid(owner) : -1,
         "layer": w[kCGWindowLayer as String], "bounds": w[kCGWindowBounds as String]]
    }.map { $0.compactMapValues { $0 } }
    var ids = [CGDirectDisplayID](repeating: 0, count: 128)
    var count: UInt32 = 0
    precondition(CGGetOnlineDisplayList(UInt32(ids.count), &ids, &count) == .success)
    let online = Array(ids.prefix(Int(count))).sorted()
    let geometry = mode == "lifetime" ? online.map { ["id": $0, "bounds": bounds(CGDisplayBounds($0))] as [String: Any] } : []
    let row: [String: Any] = ["event": "stack", "online": online, "main": CGMainDisplayID(),
                               "display_bounds": geometry,
                               "cover_key": physicalCover?.isKeyWindow ?? false,
                               "probe_key": physicalProbe?.isKeyWindow ?? false,
                               "probe_visible": physicalProbe?.occlusionState.contains(.visible) ?? false, "front": workspace.frontmostApplication?.processIdentifier ?? 0,
                               "witness_key": panel?.isKeyWindow ?? false, "windows": windows]
    let bytes = try! JSONSerialization.data(withJSONObject: row, options: [.sortedKeys])
    if bytes != previous {
        var sample = row
        sample["time"] = clock()
        emit(sample)
        previous = bytes
    }
}
withExtendedLifetime((token, panel, physicalProbe, physicalCover, timer)) { RunLoop.main.run() }
