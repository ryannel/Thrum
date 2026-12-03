import AppKit
import CoreGraphics

guard (2...3).contains(CommandLine.arguments.count),
      let pid = Int32(CommandLine.arguments[1]),
      let game = NSRunningApplication(processIdentifier: pid),
      CGPreflightPostEventAccess() else {
    fatalError("cannot post a key to the game without existing event access")
}
let key = CommandLine.arguments.dropFirst(2).first == "F2" ? 120 : 122
game.activate()
Thread.sleep(forTimeInterval: 0.3)
for down in [true, true, false] {
    guard let event = CGEvent(keyboardEventSource: nil, virtualKey: CGKeyCode(key), keyDown: down) else {
        fatalError("cannot prepare the F1 key")
    }
    event.postToPid(pid)
    Thread.sleep(forTimeInterval: 0.05)
}
