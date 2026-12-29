import 'dart:io' show Platform;

/// Wording and lookups that differ between operating systems.
final bool isWindows = Platform.isWindows;
final bool isMacOS = Platform.isMacOS;

/// What the OS calls the place deleted files go.
final String trashName = isWindows ? 'Recycle Bin' : 'Trash';
final String moveToTrash = 'Move to $trashName';

final String revealLabel = isWindows
    ? 'Show in Explorer'
    : isMacOS
    ? 'Show in Finder'
    : 'Show in file manager';

final String monospaceFont = isWindows
    ? 'Consolas'
    : isMacOS
    ? 'Menlo'
    : 'monospace';

/// Examples of the caches a scan covers on this OS.
final String cacheExamples = isWindows
    ? 'Gradle, pub, npm, NuGet, Cargo, VS Code, JetBrains and more'
    : isMacOS
    ? 'Xcode, Gradle, pub, npm, Cargo, CocoaPods, Homebrew and more'
    : 'Gradle, pub, npm, pip, Cargo, Go, VS Code, JetBrains and more';

/// Index of the volume to feature: the one that holds the home folder, which on
/// Linux can be a `/home` partition and on Windows a drive other than C:. On
/// macOS it is always `/`, which shares its space with the data volume. The
/// first one if none is found, -1 if there are no volumes.
int mainVolumeIndex(List<String> mountPoints, String home, {bool? macOS}) {
  if (mountPoints.isEmpty) return -1;
  if (macOS ?? isMacOS) {
    final root = mountPoints.indexOf('/');
    return root < 0 ? 0 : root;
  }
  // Compare with a separator at the end, so `/home` does not hold `/home2/a`.
  String key(String path) {
    final p = path.toLowerCase().replaceAll('\\', '/');
    return p.endsWith('/') ? p : '$p/';
  }

  var best = 0;
  var bestLength = 0;
  for (final (i, m) in mountPoints.indexed) {
    final k = key(m);
    if (key(home).startsWith(k) && k.length > bestLength) {
      best = i;
      bestLength = k.length;
    }
  }
  return best;
}

/// A volume's name as the OS file manager shows it, e.g. `Local Disk (C:)`.
String volumeLabel(String name, String mountPoint, {bool? macOS}) {
  final mac = macOS ?? isMacOS;
  if (mountPoint == '/') return mac ? 'Macintosh HD' : 'System disk';
  final drive = RegExp(r'^([A-Za-z]:)\\?$').firstMatch(mountPoint)?.group(1);
  if (drive != null) return '${name.isEmpty ? 'Local Disk' : name} ($drive)';
  // On Linux the name is a device such as /dev/sda1; the folder says more.
  if (name.isEmpty || name.startsWith('/dev/')) {
    return mountPoint.split('/').lastWhere((s) => s.isNotEmpty);
  }
  return name;
}

/// Where the app's icon is while it runs without a window.
final String iconPlace = isMacOS
    ? 'menu bar'
    : isWindows
    ? 'notification area of the taskbar'
    : 'top bar';
