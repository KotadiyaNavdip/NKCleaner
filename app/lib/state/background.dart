import 'dart:async';

import 'package:flutter/services.dart';

import '../src/rust/api/engine.dart' as rust;
import '../src/rust/api/engine.dart' show LastScan, RiskLevel, ScanEvery;
import '../util/format.dart';
import '../util/platform.dart';
import 'app_state.dart';

/// The icon in the menu bar or the notification area, and scans without being
/// asked. Such a scan never cleans: it only says what it found.
class Background {
  Background(this.state);
  final AppState state;

  /// The runner's side: `MainFlutterWindow.swift`, `flutter_window.cpp` and
  /// `my_application.cc`.
  static const _channel = MethodChannel('nkcleaner/desktop');

  /// Less than this is not worth a message.
  static const _worthALook = 1000 * 1000 * 1000;

  Timer? _timer;

  /// What the icon shows, or null without one.
  (String, bool)? _shown;

  /// The scan that runs now was started here.
  bool _scanning = false;

  Future<void> start() async {
    _channel.setMethodCallHandler(_onCall);
    state.addListener(_update);
    _update();
    // Started without a window, but the setting is off: don't hide.
    if (!state.options.keepRunning &&
        await _channel.invokeMethod<bool>('startedHidden') == true) {
      await _channel.invokeMethod('show');
    }
    // The first look comes after a while, to leave the computer alone while it
    // is still starting.
    _timer = Timer.periodic(const Duration(minutes: 5), (_) {
      _update();
      scanIfDue();
    });
  }

  void dispose() {
    _timer?.cancel();
    state.removeListener(_update);
    _channel.setMethodCallHandler(null);
  }

  Future<void> _onCall(MethodCall call) async {
    switch (call.method) {
      case 'scan':
        if (!state.busy) _scan();
      case 'results':
        state.go(AppPage.dashboard);
    }
  }

  void _scan() {
    _scanning = true;
    state.startScan();
  }

  Future<void> scanIfDue() async {
    final o = state.options;
    if (!o.keepRunning || state.busy || !rust.scanIsDue(every: o.scanEvery)) {
      return;
    }
    // A new scan would take away the list the user is looking at.
    if (state.hasResults && await _isVisible()) return;
    if (!state.busy) _scan();
  }

  Future<bool> _isVisible() async =>
      await _channel.invokeMethod<bool>('isVisible') ?? true;

  void _update() {
    if (_scanning && !state.scanning) {
      _scanning = false;
      _tell();
    }
    final show = state.options.keepRunning
        ? (iconStatus(state, DateTime.now()), !state.busy)
        : null;
    if (show == _shown) return;
    _shown = show;
    if (show case (final status, final canScan)) {
      _channel.invokeMethod('setIcon', {'status': status, 'canScan': canScan});
    } else {
      _channel.invokeMethod('removeIcon');
    }
  }

  /// Say what the scan found, unless the user can see it.
  Future<void> _tell() async {
    final summary = state.summary;
    if (summary == null || summary.cancelled) return;
    final bytes = state.recoverable(RiskLevel.safe);
    if (bytes < _worthALook || await _isVisible()) return;
    await _channel.invokeMethod('notify', {
      'title': '${formatBytes(bytes)} can be cleaned',
      'body': 'NKCleaner looked, but removed nothing. Open it to choose.',
    });
  }

  /// Let the system ask the user about messages, where it does (macOS).
  static Future<void> askToNotify() async {
    if (isMacOS) await _channel.invokeMethod('askToNotify');
  }

  static String iconStatus(AppState state, DateTime now) =>
      state.scanning ? 'Scanning…' : lastScanText(state.lastScan, now);

  static String lastScanText(LastScan? last, DateTime now) {
    if (last == null) return 'Not scanned yet';
    final at = DateTime.fromMillisecondsSinceEpoch(last.at * 1000);
    final days = DateTime.utc(
      now.year,
      now.month,
      now.day,
    ).difference(DateTime.utc(at.year, at.month, at.day)).inDays;
    final when = switch (days) {
      <= 0 => 'today',
      1 => 'yesterday',
      _ => '$days days ago',
    };
    return 'Scanned $when: ${formatBytes(last.bytes)} to clean';
  }
}

extension ScanEveryText on ScanEvery {
  String get label => switch (this) {
    ScanEvery.never => 'Never',
    ScanEvery.day => 'Every day',
    ScanEvery.week => 'Every week',
  };
}
