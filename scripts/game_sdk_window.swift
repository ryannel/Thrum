import AppKit
import Foundation

let env = ProcessInfo.processInfo.environment
func liveSitting(_ reference: String?) -> Bool {
    guard let reference, let account = getpwuid(getuid()) else { return false }
    let home = String(cString: account.pointee.pw_dir)
    var path = home + "/Library/Application Support/Thrum/panel-sitting/active.json"
    #if PANEL_DECISION_TEST
    if CommandLine.arguments.dropFirst().first == "--check-admission", let fake = env["PANEL_DECISION_RECORD"] {
        path = fake
    }
    #endif
    let record = open(path, O_RDONLY | O_CLOEXEC)
    guard record >= 0 else { return false }
    let file = FileHandle(fileDescriptor: record, closeOnDealloc: true)
    func held() -> Bool {
        flock(record, LOCK_SH | LOCK_NB) == -1 && errno == EWOULDBLOCK
    }
    guard held(), let data = try? file.readToEnd(),
          let row = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
          row["reference"] as? String == reference, let end = row["end"] as? Double else { return false }
    return end > Date().timeIntervalSince1970 && held()
}
let role = ["build", "review", "plan"].contains(env["ORCHESTRATE_ROLE"] ?? "")
if role, !liveSitting(env["THRUM_PANEL_SITTING"]) {
    FileHandle.standardError.write(Data("An attended window needs a live panel sitting. Use scripts/background_launch.py for a leased window or an off-screen route (MCP offscreen or thrum shot). For the built-in panel, end BLOCKED needs_access and name the sitting the lead or owner needs to grant with scripts/panel_sitting.py.\n".utf8))
    exit(75)
}
guard env["THRUM_BACKGROUND"] == "0" || (role && env["THRUM_REQUIRE_BUILTIN_DISPLAY"] == "1") else {
    FileHandle.standardError.write(Data("Foreground input requires an attended run with THRUM_BACKGROUND=0.\n".utf8))
    exit(75)
}
if CommandLine.arguments.dropFirst() == ["--check-admission"] { exit(0) }

let args = CommandLine.arguments
guard (2...3).contains(args.count), let process = Int32(args[1]) else { exit(2) }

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
if args.count == 3 && args[2] == "--wait-active" {
    let _: Bool = waitFor("frontmost AppKit application") { game.isActive ? true : nil }
}
