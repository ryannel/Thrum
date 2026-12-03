import AppKit
import CoreGraphics

guard CommandLine.arguments.count == 2,
      let pid = Int32(CommandLine.arguments[1]),
      let game = NSRunningApplication(processIdentifier: pid),
      CGPreflightPostEventAccess() else {
    fatalError("cannot post a key to the game without existing event access")
}
game.activate()
Thread.sleep(forTimeInterval: 0.3)
for down in [true, true, false] {
    guard let event = CGEvent(keyboardEventSource: nil, virtualKey: CGKeyCode(122), keyDown: down) else {
        fatalError("cannot prepare the F1 key")
    }
    event.postToPid(pid)
    Thread.sleep(forTimeInterval: 0.05)
}
