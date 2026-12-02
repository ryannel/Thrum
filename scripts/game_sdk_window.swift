import AppKit
import Foundation

let args = CommandLine.arguments
guard args.count == 2, let process = Int32(args[1]) else { exit(2) }

let stops = ProcessInfo.processInfo.systemUptime + 25
func waitFor<T>(_ description: String, _ observe: () -> T?) -> T {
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
