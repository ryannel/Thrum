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
            "temporary": temporary, "shared": shared,
            "refresh_hz": screen.maximumFramesPerSecond,
            "mode_refresh_hz": CGDisplayCopyDisplayMode(id)?.refreshRate ?? 0] as [String: Any]
}
// The frontmost application, its frontmost ordinary window and the pointer, read from the window
// server with no grant: the key window of another process is not readable, so its front window stands in.
func front() -> [String: Any] {
    let pid = NSWorkspace.shared.frontmostApplication?.processIdentifier ?? 0
    let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements],
                                          kCGNullWindowID) as? [[String: Any]] ?? []
    let window = list.first { ($0[kCGWindowOwnerPID as String] as? Int32) == pid
        && ($0[kCGWindowLayer as String] as? Int) == 0 }
    let pointer = NSEvent.mouseLocation
    return ["front": pid, "front_app": NSWorkspace.shared.frontmostApplication?.bundleIdentifier ?? "",
            "front_window": window?[kCGWindowNumber as String] as? Int ?? 0,
            "pointer": [pointer.x, pointer.y], "unix": Date().timeIntervalSince1970]
}
func builtinAsleep() -> Bool {
    var ids = [CGDirectDisplayID](repeating: 0, count: 32)
    var count: UInt32 = 0
    CGGetOnlineDisplayList(32, &ids, &count)
    return ids.prefix(Int(count)).contains { CGDisplayIsBuiltin($0) == 1 && CGDisplayIsAsleep($0) == 1 }
        || !ids.prefix(Int(count)).contains { CGDisplayIsBuiltin($0) == 1 }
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
if arguments == ["front"] {
    emit(["event": "front"].merging(front()) { a, _ in a })
    exit(0)
}
// A PNG's size, whether it is blank (one colour), its distinct colours and a digest of its pixels.
if arguments.count == 2 && arguments[0] == "image" {
    guard let source = CGImageSourceCreateWithURL(URL(fileURLWithPath: arguments[1]) as CFURL, nil),
          let image = CGImageSourceCreateImageAtIndex(source, 0, nil) else {
        emit(["event": "image", "produced": false]); exit(0)
    }
    let width = image.width, height = image.height
    var pixels = [UInt32](repeating: 0, count: width * height)
    let context = CGContext(data: &pixels, width: width, height: height, bitsPerComponent: 8,
                            bytesPerRow: width * 4, space: CGColorSpaceCreateDeviceRGB(),
                            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    context.draw(image, in: CGRect(x: 0, y: 0, width: width, height: height))
    var colours = Set<UInt32>()
    var digest: UInt64 = 1469598103934665603
    for pixel in pixels {
        if colours.count < 100000 { colours.insert(pixel) }
        digest = (digest ^ UInt64(pixel)) &* 1099511628211
    }
    emit(["event": "image", "produced": true, "width": width, "height": height,
          "distinct_colours": colours.count, "blank": colours.count <= 1, "digest": String(digest, radix: 16)])
    exit(0)
}
// The pointer, in window-server points from the main display's top-left, and the display under it, every 10 ms
// for SECONDS, with the number of windows a given process owns on any display. It reads; it moves nothing.
if arguments.count == 3 && arguments[0] == "pointer-watch", let seconds = Double(arguments[1]),
   let owner = Int32(arguments[2]) {
    let end = Date().addingTimeInterval(seconds)
    emit(["event": "ready", "unix": Date().timeIntervalSince1970])
    while Date() < end {
        let event = CGEvent(source: nil)
        let point = event?.location ?? .zero
        var display: CGDirectDisplayID = 0
        var count: UInt32 = 0
        CGGetDisplaysWithPoint(point, 1, &display, &count)
        let all = CGWindowListCopyWindowInfo([.optionAll], kCGNullWindowID) as? [[String: Any]] ?? []
        let owned = all.filter { ($0[kCGWindowOwnerPID as String] as? Int32) == owner }.count
        emit(["event": "pointer", "unix": Date().timeIntervalSince1970, "x": point.x, "y": point.y,
              "display": count > 0 ? Int(display) : 0, "owner_windows": owned])
        Thread.sleep(forTimeInterval: 0.01)
    }
    exit(0)
}
if arguments == ["console"] {
    let session = CGSessionCopyCurrentDictionary() as? [String: Any]
    let locked = session?["CGSSessionScreenIsLocked"] as? Bool == true
    emit(["event": "console", "awake": !locked && session?["kCGSSessionOnConsoleKey"] as? Bool == true])
    exit(0)
}
guard let mode = arguments.first, ["witness", "cover", "observe", "physical-cover", "lifetime", "cover-rect"].contains(mode),
      let index = arguments.dropFirst().first.flatMap(Int.init),
      screens.indices.contains(index - 1) else {
    fatalError("usage: observer screens | console | front | image PATH | (witness | cover | observe | physical-cover | lifetime | cover-rect) display-index [run-area | cover rect]")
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
// An optional run area, "x,y,width,height" in points from the display's top-left corner:
// overlays then stay inside it, less any part the menu bar covers, as thrum-app places windows.
var visible = screen.visibleFrame
if mode != "cover-rect", let area = arguments.dropFirst(2).first {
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
    } else if mode == "cover-rect" {
        // WP18's cover: "x,y,width,height" in window-server points from the main display's top-left,
        // opaque, input-ignoring and ordered behind every other window.
        let v = arguments[2].split(separator: ",").compactMap { Double($0) }
        precondition(v.count == 4, "cover rect must be x,y,width,height")
        let top = NSScreen.screens[0].frame.maxY
        area = NSRect(x: v[0], y: top - v[1] - v[3], width: v[2], height: v[3])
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
      "time": clock(), "unix": Date().timeIntervalSince1970, "displays": displays,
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
         "layer": w[kCGWindowLayer as String], "bounds": w[kCGWindowBounds as String],
         "alpha": w[kCGWindowAlpha as String]]
    }.map { $0.compactMapValues { $0 } }
    var ids = [CGDirectDisplayID](repeating: 0, count: 128)
    var count: UInt32 = 0
    precondition(CGGetOnlineDisplayList(UInt32(ids.count), &ids, &count) == .success)
    let online = Array(ids.prefix(Int(count))).sorted()
    let geometry = mode == "lifetime" ? online.map { ["id": $0, "bounds": bounds(CGDisplayBounds($0))] as [String: Any] } : []
    let row: [String: Any] = ["event": "stack", "online": online, "main": CGMainDisplayID(),
                               "display_bounds": geometry, "builtin_asleep": builtinAsleep(),
                               "cover_key": physicalCover?.isKeyWindow ?? false,
                               "probe_key": physicalProbe?.isKeyWindow ?? false,
                               "probe_visible": physicalProbe?.occlusionState.contains(.visible) ?? false, "front": workspace.frontmostApplication?.processIdentifier ?? 0,
                               "witness_key": panel?.isKeyWindow ?? false, "windows": windows]
    let bytes = try! JSONSerialization.data(withJSONObject: row, options: [.sortedKeys])
    if bytes != previous {
        var sample = row
        sample["time"] = clock()
        sample["unix"] = Date().timeIntervalSince1970
        emit(sample)
        previous = bytes
    }
}
withExtendedLifetime((token, panel, physicalProbe, physicalCover, timer)) { RunLoop.main.run() }
