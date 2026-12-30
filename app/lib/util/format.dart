/// Decimal units, matching Finder and the CLI.
String formatBytes(int bytes) {
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  if (bytes < 1000) return '$bytes B';
  var v = bytes.toDouble();
  var i = 0;
  while (v >= 1000 && i < units.length - 1) {
    v /= 1000;
    i++;
  }
  return '${v.toStringAsFixed(v >= 100 ? 0 : 1)} ${units[i]}';
}

/// Bytes per second.
String formatRate(int bytesPerSecond) => '${formatBytes(bytesPerSecond)}/s';

/// Time since the computer started: "6d 4h", "3h 12m" or "12m".
String formatUptime(int seconds) {
  final d = Duration(seconds: seconds);
  if (d.inDays > 0) return '${d.inDays}d ${d.inHours % 24}h';
  if (d.inHours > 0) return '${d.inHours}h ${d.inMinutes % 60}m';
  return '${d.inMinutes}m';
}

/// Thousands separators: 12345 -> "12,345".
String formatCount(int n) {
  final s = n.abs().toString();
  final b = StringBuffer(n < 0 ? '-' : '');
  for (var i = 0; i < s.length; i++) {
    if (i > 0 && (s.length - i) % 3 == 0) b.write(',');
    b.write(s[i]);
  }
  return b.toString();
}

String formatAge(int? unixSeconds) {
  if (unixSeconds == null) return 'unknown';
  final then = DateTime.fromMillisecondsSinceEpoch(unixSeconds * 1000);
  final d = DateTime.now().difference(then);
  if (d.inDays >= 365) return '${d.inDays ~/ 365}y ago';
  if (d.inDays >= 30) return '${d.inDays ~/ 30}mo ago';
  if (d.inDays >= 1) return '${d.inDays}d ago';
  if (d.inHours >= 1) return '${d.inHours}h ago';
  return 'just now';
}

/// Unknown dates count as new.
bool isOlderThan(int? unixSeconds, int days) =>
    unixSeconds != null &&
    DateTime.now()
            .difference(DateTime.fromMillisecondsSinceEpoch(unixSeconds * 1000))
            .inDays >=
        days;

String formatDateTime(int unixSeconds) {
  final t = DateTime.fromMillisecondsSinceEpoch(unixSeconds * 1000);
  String two(int n) => n.toString().padLeft(2, '0');
  return '${t.year}-${two(t.month)}-${two(t.day)} ${two(t.hour)}:${two(t.minute)}';
}

/// Replace the home folder prefix with `~`.
String shortPath(String path, String home) {
  if (home.isEmpty || !path.startsWith(home)) return path;
  final rest = path.substring(home.length);
  // `/Users/al` is not a parent of `/Users/alice`.
  if (rest.isNotEmpty && !rest.startsWith('/') && !rest.startsWith('\\')) {
    return path;
  }
  return '~$rest';
}

/// Folder and file names in [path], which may use `/` or `\`.
List<String> pathParts(String path) =>
    path.split(RegExp(r'[\\/]')).where((s) => s.isNotEmpty).toList();

/// The last name in [path].
String baseName(String path) {
  final parts = pathParts(path);
  return parts.isEmpty ? path : parts.last;
}

/// [path] without its last name.
String parentPath(String path) {
  final i = path.lastIndexOf(RegExp(r'[\\/]'));
  return i <= 0 ? path : path.substring(0, i);
}

/// Every folder from [root] down to [path], which is [root] or inside it.
List<String> breadcrumbs(String root, String path) {
  final separator = root.contains(r'\') ? r'\' : '/';
  final out = [root];
  for (final name in path.substring(root.length).split(separator)) {
    if (name.isEmpty) continue;
    final last = out.last;
    out.add(last.endsWith(separator) ? '$last$name' : '$last$separator$name');
  }
  return out;
}

/// The last [n] names in [path] (all of them if there are fewer).
String pathTail(String path, int n) {
  final parts = pathParts(path);
  return parts.sublist(parts.length > n ? parts.length - n : 0).join('/');
}

/// Path of [path] relative to [root], or [path] itself.
String relativeTo(String path, String root) {
  if (path.startsWith('$root/')) return path.substring(root.length + 1);
  if (path.startsWith('$root\\')) return path.substring(root.length + 1);
  return path;
}

const ecosystemNames = <String, String>{
  'flutter': 'Flutter',
  'node': 'Node.js',
  'rust': 'Rust',
  'gradle': 'Gradle',
  'maven': 'Maven',
  'swiftpm': 'SwiftPM',
  'xcode': 'Xcode',
  'python': 'Python',
  'cmake': 'CMake',
  'dotnet': '.NET',
  'unity': 'Unity',
  'elixir': 'Elixir',
  'haskell': 'Haskell',
  'zig': 'Zig',
  'php': 'PHP',
  'pub': 'Dart pub',
  'npm': 'npm',
  'yarn': 'Yarn',
  'pnpm': 'pnpm',
  'cargo': 'Cargo',
  'cocoapods': 'CocoaPods',
  'homebrew': 'Homebrew',
  'jetbrains': 'JetBrains',
  'go': 'Go',
  'pip': 'pip',
  'vscode': 'VS Code',
  'nuget': 'NuGet',
  'scoop': 'Scoop',
  'vcpkg': 'vcpkg',
  'composer': 'Composer',
  'terragrunt': 'Terragrunt',
  'agent_worktrees': 'Agent worktrees',
};

String ecosystemName(String id) => ecosystemNames[id] ?? id;
