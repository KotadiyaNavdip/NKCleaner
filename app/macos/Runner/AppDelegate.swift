import Cocoa
import FlutterMacOS

@main
class AppDelegate: FlutterAppDelegate {
  /// Started at sign-in: only the icon in the menu bar shows.
  static let inBackground = CommandLine.arguments.contains("--background")

  override func applicationWillFinishLaunching(_ notification: Notification) {
    if AppDelegate.inBackground { NSApp.setActivationPolicy(.accessory) }
    super.applicationWillFinishLaunching(notification)
  }

  override func applicationDidFinishLaunching(_ notification: Notification) {
    // No call to super: FlutterAppDelegate does not have this method.
    if AppDelegate.inBackground { return }
    mainFlutterWindow?.makeKeyAndOrderFront(nil)
    #if DEBUG
      // macOS draws no frames for a covered window, and tests wait for them.
      mainFlutterWindow?.orderFrontRegardless()
    #endif
  }

  override func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
    return !(Desktop.shared?.keepsRunning ?? false)
  }

  // The app was opened again, from the Dock, Finder or Launchpad.
  override func applicationShouldHandleReopen(
    _ sender: NSApplication, hasVisibleWindows flag: Bool
  ) -> Bool {
    if !flag { Desktop.shared?.show() }
    return true
  }

  override func applicationSupportsSecureRestorableState(_ app: NSApplication) -> Bool {
    return true
  }
}
