import 'package:flutter_test/flutter_test.dart';
import 'package:nkcleaner/src/rust/api/engine.dart';
import 'package:nkcleaner/state/app_state.dart';
import 'package:nkcleaner/widgets/common.dart';

CandidateItem item(
  String path, {
  String label = 'Cache',
  RiskLevel risk = RiskLevel.safe,
  int bytes = 10,
  bool recent = false,
  bool reportOnly = false,
  String? blocked,
  String? command,
}) => CandidateItem(
  path: path,
  kind: ItemKind.globalCache,
  ruleId: 'x',
  ecosystem: 'x',
  label: label,
  risk: risk,
  physicalBytes: bytes,
  reclaimableBytes: bytes,
  files: 1,
  projectDirty: false,
  recent: recent,
  reportOnly: reportOnly,
  blocked: blocked,
  command: command,
);

void main() {
  test('only safe items of projects not in use are selected at first', () {
    expect(AppState.preselect(item('/a')), isTrue);
    expect(AppState.preselect(item('/a', recent: true)), isFalse);
    expect(AppState.preselect(item('/a', blocked: 'tracked')), isFalse);
    expect(AppState.preselect(item('/a', command: 'x prune')), isFalse);
    expect(AppState.preselect(item('/a', risk: RiskLevel.caution)), isFalse);
  });

  test('what is only shown counts when there is nothing else', () {
    final shown = item('/a/worktrees', bytes: 500, reportOnly: true);
    expect(AppState.totalBytes([item('/a/build'), shown]), 10);
    expect(AppState.totalBytes([shown]), 500);
  });

  test('titles tell items with the same label apart', () {
    final items = [
      item('/c/Studio1/index', label: 'IDE'),
      item('/c/Studio2/index', label: 'IDE'),
      item('/c/Studio2/tmp', label: 'IDE'),
      item('/c/pip', label: 'pip'),
    ];
    expect(items.map((i) => titleAmong(i, items)), [
      'IDE · Studio1/index',
      'IDE · Studio2/index',
      'IDE · tmp',
      'pip',
    ]);
  });
}
