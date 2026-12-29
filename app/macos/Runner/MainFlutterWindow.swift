import Cocoa
import FlutterMacOS
import UserNotifications

class MainFlutterWindow: NSWindow {
  override func awakeFromNib() {
    let flutterViewController = FlutterViewController()
    let windowFrame = self.frame
    self.contentViewController = flutterViewController
    self.setFrame(windowFrame, display: true)

    RegisterGeneratedPlugins(registry: flutterViewController)
    Desktop.shared = Desktop(
      window: self, messenger: flutterViewController.engine.binaryMessenger)
    // Without a visible window the engine would not start by itself.
    if AppDelegate.inBackground { flutterViewController.engine.run(withEntrypoint: nil) }

    super.awakeFromNib()
  }

  // Command-W and the red button.
  override func close() {
    if let desktop = Desktop.shared, desktop.keepsRunning {
      desktop.hide()
    } else {
      super.close()
    }
  }
}

/// The icon in the menu bar, the window and notifications, for
/// `lib/state/background.dart`. The other systems have the same methods.
class Desktop: NSObject, UNUserNotificationCenterDelegate {
  static var shared: Desktop?

  private let window: NSWindow
  private let channel: FlutterMethodChannel
  private var icon: NSStatusItem?
  private let status = NSMenuItem(title: "", action: nil, keyEquivalent: "")
  private let scan = NSMenuItem(title: "Scan Now", action: nil, keyEquivalent: "")

  /// Whether the app stays when its window closes. Never without an icon to
  /// get back to it.
  var keepsRunning: Bool { icon != nil }

  init(window: NSWindow, messenger: FlutterBinaryMessenger) {
    self.window = window
    channel = FlutterMethodChannel(name: "nkcleaner/desktop", binaryMessenger: messenger)
    super.init()
    channel.setMethodCallHandler { [weak self] call, result in
      self?.handle(call, result) ?? result(nil)
    }
    // A click can also be what starts the app, so this can't wait.
    UNUserNotificationCenter.current().delegate = self
  }

  private func handle(_ call: FlutterMethodCall, _ result: @escaping FlutterResult) {
    let args = call.arguments as? [String: Any] ?? [:]
    switch call.method {
    case "setIcon":
      setIcon(args["status"] as? String ?? "", canScan: args["canScan"] as? Bool ?? false)
      result(nil)
    case "removeIcon":
      if let icon = icon { NSStatusBar.system.removeStatusItem(icon) }
      icon = nil
      result(nil)
    case "startedHidden":
      result(AppDelegate.inBackground)
    case "isVisible":
      result(window.isVisible)
    case "show":
      show()
      result(nil)
    case "askToNotify":
      UNUserNotificationCenter.current().requestAuthorization(options: [.alert]) { granted, _ in
        DispatchQueue.main.async { result(granted) }
      }
    case "notify":
      notify(args["title"] as? String ?? "", args["body"] as? String ?? "")
      result(nil)
    default:
      result(FlutterMethodNotImplemented)
    }
  }

  private func setIcon(_ text: String, canScan: Bool) {
    status.title = text
    scan.isEnabled = canScan
    if icon != nil { return }
    let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
    item.button?.image = NSImage(
      systemSymbolName: "sparkles", accessibilityDescription: "NKCleaner")
    let menu = NSMenu()
    menu.autoenablesItems = false
    status.isEnabled = false
    scan.target = self
    scan.action = #selector(scanNow)
    let open = NSMenuItem(title: "Open NKCleaner", action: #selector(show), keyEquivalent: "")
    open.target = self
    let quit = NSMenuItem(
      title: "Quit NKCleaner", action: #selector(NSApplication.terminate), keyEquivalent: "")
    menu.items = [open, scan, .separator(), status, .separator(), quit]
    item.menu = menu
    icon = item
  }

  @objc private func scanNow() { channel.invokeMethod("scan", arguments: nil) }

  @objc func show() {
    NSApp.setActivationPolicy(.regular)
    window.makeKeyAndOrderFront(nil)
    NSApp.activate(ignoringOtherApps: true)
  }

  func hide() {
    window.orderOut(nil)
    // No icon in the Dock for an app without a window.
    NSApp.setActivationPolicy(.accessory)
  }

  private func notify(_ title: String, _ body: String) {
    let content = UNMutableNotificationContent()
    content.title = title
    content.body = body
    // The same name each time, so that a new one takes the old one's place.
    UNUserNotificationCenter.current().add(
      UNNotificationRequest(identifier: "scan", content: content, trigger: nil))
  }

  func userNotificationCenter(
    _ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse,
    withCompletionHandler completionHandler: @escaping () -> Void
  ) {
    show()
    channel.invokeMethod("results", arguments: nil)
    completionHandler()
  }
}
