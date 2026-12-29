import 'package:flutter_test/flutter_test.dart';
import 'package:nkcleaner/src/rust/api/engine.dart' show LastScan;
import 'package:nkcleaner/state/background.dart';

void main() {
  test('says when the last scan was', () {
    String text(DateTime at) => Background.lastScanText(
      LastScan(at: at.millisecondsSinceEpoch ~/ 1000, bytes: 3200000000),
      DateTime(2026, 12, 30, 0, 10),
    );
    expect(Background.lastScanText(null, DateTime.now()), 'Not scanned yet');
    expect(
      text(DateTime(2026, 12, 30, 0, 5)),
      'Scanned today: 3.2 GB to clean',
    );
    expect(text(DateTime(2026, 12, 29, 23, 59)), contains('yesterday'));
    expect(text(DateTime(2026, 12, 23, 12)), contains('7 days ago'));
    expect(text(DateTime(2026, 12, 31)), contains('today'));
  });
}
