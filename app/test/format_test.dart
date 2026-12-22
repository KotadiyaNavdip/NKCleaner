import 'package:flutter_test/flutter_test.dart';
import 'package:nkcleaner/util/format.dart';
import 'package:nkcleaner/util/platform.dart';

void main() {
  test('formatBytes uses decimal units', () {
    expect(formatBytes(0), '0 B');
    expect(formatBytes(999), '999 B');
    expect(formatBytes(1500), '1.5 KB');
    expect(formatBytes(20100000000), '20.1 GB');
    expect(formatBytes(439000000), '439 MB');
  });

  test('formatCount adds thousands separators', () {
    expect(formatCount(0), '0');
    expect(formatCount(999), '999');
    expect(formatCount(1284), '1,284');
    expect(formatCount(1234567), '1,234,567');
    expect(formatCount(-4500), '-4,500');
  });

  test('shortPath and relativeTo', () {
    expect(shortPath('/Users/a/code/app', '/Users/a'), '~/code/app');
    expect(shortPath('/opt/x', '/Users/a'), '/opt/x');
    expect(relativeTo('/p/app/ios/Pods', '/p/app'), 'ios/Pods');
    expect(relativeTo('/other', '/p/app'), '/other');
    expect(shortPath('/Users/a', '/Users/a'), '~');
    expect(shortPath('/Users/abc/x', '/Users/a'), '/Users/abc/x');
  });

  test('Windows paths', () {
    const home = r'C:\Users\a';
    expect(shortPath(r'C:\Users\a\code\app', home), r'~\code\app');
    expect(shortPath(r'C:\Users\abc', home), r'C:\Users\abc');
    expect(relativeTo(r'D:\app\ios\Pods', r'D:\app'), r'ios\Pods');
    expect(baseName(r'D:\code\my app'), 'my app');
    expect(baseName('/code/app/'), 'app');
    expect(baseName('/'), '/');
    expect(
      pathTail(r'C:\Users\a\AppData\Roaming\Cursor\Cache', 2),
      'Cursor/Cache',
    );
    expect(pathTail('Cache', 2), 'Cache');
  });

  test('main volume and volume names', () {
    expect(mainVolumeIndex([], '/Users/a'), -1);
    expect(mainVolumeIndex(['/Volumes/x', '/'], '/Users/a'), 1);
    expect(mainVolumeIndex([r'C:\', r'D:\'], r'd:\Users\a'), 1);
    expect(mainVolumeIndex([r'C:\'], r'E:\a'), 0);
    expect(volumeLabel('disk3s1', '/'), 'Macintosh HD');
    expect(volumeLabel('', r'C:\'), 'Local Disk (C:)');
    expect(volumeLabel('Data', r'D:\'), 'Data (D:)');
    expect(volumeLabel('Backup', '/Volumes/Backup'), 'Backup');
  });

  test('formatAge', () {
    final now = DateTime.now().millisecondsSinceEpoch ~/ 1000;
    expect(formatAge(null), 'unknown');
    expect(formatAge(now - 3 * 86400), '3d ago');
    expect(formatAge(now - 400 * 86400), '1y ago');
  });
}
