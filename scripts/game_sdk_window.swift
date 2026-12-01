import AppKit
import CoreGraphics
import Foundation

let args = CommandLine.arguments
guard args.count == 4, let process = Int32(args[1]) else { exit(2) }

func waitFor<T>(_ description: String, _ observe: () -> T?) -> T {
    let stops = ProcessInfo.processInfo.systemUptime + 15
    while ProcessInfo.processInfo.systemUptime < stops && kill(process, 0) == 0 {
        if let observed = observe() {
            return observed
        }
        Thread.sleep(forTimeInterval: 0.05)
    }
    print("game_pid=\(process) stopped waiting for \(description)")
    exit(4)
}

let game = waitFor("AppKit activation") {
    let game = NSRunningApplication(processIdentifier: process)
    return game?.activationPolicy == .regular ? game : nil
}
let activation = game.activate()
print("game_pid=\(process) activation=\(activation)")
guard args[2] == "skylark" else { exit(0) }
guard CGPreflightPostEventAccess() else { exit(2) }

let witness = URL(fileURLWithPath: args[3])
let _: Bool = waitFor("initial pointer capture") {
    let events = try? String(contentsOf: witness, encoding: .utf8)
    return events?.split(separator: "\n").contains("pointer true") == true ? true : nil
}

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
