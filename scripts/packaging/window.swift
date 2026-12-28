import AppKit
import CoreGraphics
import Foundation

// 只检查自己的主窗口是否出现，不截屏，不需要读取其他应用的窗口标题。
let env = ProcessInfo.processInfo.environment
guard env["GITHUB_ACTIONS"] == "true", env["RUNNER_ENVIRONMENT"] == "github-hosted",
      let temp = env["RUNNER_TEMP"], CommandLine.arguments.count == 2,
      let pid = Int32(CommandLine.arguments[1]) else {
    fatalError("窗口验收仅在 GitHub 托管的临时系统上运行")
}
let root = URL(fileURLWithPath: temp).resolvingSymlinksInPath().path + "/"
let deadline = Date().addingTimeInterval(70)
while Date() < deadline {
    if let app = NSRunningApplication(processIdentifier: pid), app.isFinishedLaunching,
       app.bundleIdentifier == "com.questpilot.desktop",
       let bundle = app.bundleURL?.resolvingSymlinksInPath().path, bundle.hasPrefix(root) {
        let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID)
        let visible = (windows as? [[String: Any]] ?? []).contains { row in
            guard let owner = row[kCGWindowOwnerPID as String] as? NSNumber, owner.int32Value == pid,
                  let bounds = row[kCGWindowBounds as String] as? [String: NSNumber] else { return false }
            return (bounds["Width"]?.intValue ?? 0) >= 700 && (bounds["Height"]?.intValue ?? 0) >= 400
        }
        if visible {
            Thread.sleep(forTimeInterval: 3)
            guard !app.isTerminated, app.terminate() else { fatalError("无法正常关闭主窗口") }
            exit(0)
        }
    }
    RunLoop.current.run(until: Date().addingTimeInterval(0.25))
}
fatalError("没有出现 QuestPilot 主窗口")
