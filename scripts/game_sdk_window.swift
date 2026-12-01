import AppKit
import CoreGraphics
import Foundation

let args = CommandLine.arguments
guard args.count == 3, let process = Int32(args[1]) else { exit(2) }

let stops = Date().addingTimeInterval(15)
func hasWindow() -> Bool {
    let windows = CGWindowListCopyWindowInfo(.excludeDesktopElements, kCGNullWindowID)
        as? [[String: Any]] ?? []
    return windows.contains {
        $0[kCGWindowOwnerPID as String] as? Int32 == process
            && $0[kCGWindowLayer as String] as? Int == 0
    }
}
while !hasWindow() && Date() < stops {
    Thread.sleep(forTimeInterval: 0.05)
}
guard hasWindow(), let game = NSRunningApplication(processIdentifier: process) else { exit(4) }
let activation = game.activate()
print("game_pid=\(process) activation=\(activation)")
guard args[2] == "skylark" else { exit(0) }
guard CGPreflightPostEventAccess() else { exit(2) }

let source = CGEventSource(stateID: .hidSystemState)
func key(_ code: CGKeyCode, _ down: Bool) {
    guard let event = CGEvent(keyboardEventSource: source, virtualKey: code, keyDown: down) else {
        exit(3)
    }
    event.postToPid(process)
    print("key=\(code) down=\(down)")
}
func tap(_ code: CGKeyCode) {
    key(code, true)
    Thread.sleep(forTimeInterval: 0.075)
    key(code, false)
}
Thread.sleep(forTimeInterval: 0.45)
key(2, true)
tap(49)
tap(53)
Thread.sleep(forTimeInterval: 0.20)
tap(53)
tap(48)
Thread.sleep(forTimeInterval: 0.25)
tap(48)
Thread.sleep(forTimeInterval: 0.25)
key(2, false)
