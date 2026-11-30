import CoreGraphics
import Foundation

let arguments = CommandLine.arguments
guard arguments.count > 5 else { exit(2) }
let receipt = URL(fileURLWithPath: arguments[1])
let launcher = Bundle.main.bundleIdentifier ?? ""
let before = CGPreflightScreenCaptureAccess()
var report: [String: Any] = [
    "api": "CGPreflightScreenCaptureAccess",
    "launcher": launcher,
    "launcher_pid": ProcessInfo.processInfo.processIdentifier,
    "launcher_executable": arguments[0],
    "screen_recording_before": before,
]
let write = {
    if let bytes = try? JSONSerialization.data(withJSONObject: report, options: [.prettyPrinted, .sortedKeys]) {
        try? bytes.write(to: receipt, options: .atomic)
    }
}
write()
guard !before else { exit(3) }

let child = Process()
child.executableURL = URL(fileURLWithPath: arguments[2])
child.currentDirectoryURL = URL(fileURLWithPath: arguments[3])
var environment = ProcessInfo.processInfo.environment
environment["PATH"] = arguments[4]
environment["CARGO_INCREMENTAL"] = "0"
child.arguments = Array(arguments.dropFirst(5))
child.environment = environment
let log = receipt.deletingPathExtension().appendingPathExtension("log")
_ = FileManager.default.createFile(atPath: log.path, contents: nil)
let output = try FileHandle(forWritingTo: log)
child.standardOutput = output
child.standardError = output
try child.run()
report["driver_pid"] = child.processIdentifier
child.waitUntilExit()
report["exit"] = child.terminationStatus
report["screen_recording_after"] = CGPreflightScreenCaptureAccess()
write()
exit(child.terminationStatus)
