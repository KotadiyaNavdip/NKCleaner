import 'dart:io';

/// The signed-in user's full name, or their account name as a fallback. Not
/// final, so the screenshot generator can set a sample name.
String userFullName = _readFullName();

/// First name for the greeting, e.g. "Navdip".
String get userFirstName {
  final name = userFullName.trim();
  if (name.isEmpty) return 'there';
  final first = name.split(RegExp(r'\s+')).first;
  return first[0].toUpperCase() + first.substring(1);
}

/// One or two initials for the avatar, e.g. "NK".
String get userInitials {
  final words = userFullName
      .trim()
      .split(RegExp(r'\s+'))
      .where((w) => w.isNotEmpty)
      .toList();
  if (words.isEmpty) return '·';
  final letters = words.length == 1
      ? words.first.substring(0, 1)
      : words.first.substring(0, 1) + words.last.substring(0, 1);
  return letters.toUpperCase();
}

String greeting([DateTime? now]) {
  final h = (now ?? DateTime.now()).hour;
  if (h < 5) return 'Good evening';
  if (h < 12) return 'Good morning';
  if (h < 17) return 'Good afternoon';
  return 'Good evening';
}

String _readFullName() {
  if (Platform.isMacOS) {
    try {
      final r = Process.runSync('id', ['-F']);
      final out = (r.stdout as String).trim();
      if (r.exitCode == 0 && out.isNotEmpty) return out;
    } catch (_) {}
  }
  final env = Platform.environment;
  if (Platform.isLinux) {
    try {
      final r = Process.runSync('getent', ['passwd', env['USER'] ?? '']);
      final name = fullNameFromPasswd(r.stdout as String);
      if (r.exitCode == 0 && name.isNotEmpty) return name;
    } catch (_) {}
  }
  return env['USER'] ?? env['USERNAME'] ?? '';
}

/// The full name in a passwd line: `ann:x:1000:1000:Ann Lee,,,:/home/ann:/bin/sh`.
String fullNameFromPasswd(String line) {
  final fields = line.trim().split(':');
  return fields.length < 5 ? '' : fields[4].split(',').first.trim();
}
