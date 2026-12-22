import 'package:flutter_test/flutter_test.dart';
import 'package:nkcleaner/util/format.dart';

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
  });

  test('formatAge', () {
    final now = DateTime.now().millisecondsSinceEpoch ~/ 1000;
    expect(formatAge(null), 'unknown');
    expect(formatAge(now - 3 * 86400), '3d ago');
    expect(formatAge(now - 400 * 86400), '1y ago');
  });
}
