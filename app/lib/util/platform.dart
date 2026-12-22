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

final String monospaceFont = isWindows ? 'Consolas' : 'Menlo';

/// Examples of the caches a scan covers on this OS.
final String cacheExamples = isWindows
    ? 'Gradle, pub, npm, NuGet, Cargo, VS Code, JetBrains and more'
    : 'Xcode, Gradle, pub, npm, Cargo, CocoaPods, Homebrew and more';

/// Index of the volume to feature: `/`, or on Windows the drive that holds the
/// home folder. The first one if neither is found, -1 if there are none.
int mainVolumeIndex(List<String> mountPoints, String home) {
  if (mountPoints.isEmpty) return -1;
  final root = mountPoints.indexOf('/');
  if (root >= 0) return root;
  final h = home.toLowerCase();
  final i = mountPoints.indexWhere((m) => h.startsWith(m.toLowerCase()));
  return i < 0 ? 0 : i;
}

/// A volume's name as the OS file manager shows it, e.g. `Local Disk (C:)`.
String volumeLabel(String name, String mountPoint) {
  if (mountPoint == '/') return 'Macintosh HD';
  final drive = RegExp(r'^([A-Za-z]:)\\?$').firstMatch(mountPoint)?.group(1);
  if (drive != null) return '${name.isEmpty ? 'Local Disk' : name} ($drive)';
  return name.isEmpty ? mountPoint : name;
}
