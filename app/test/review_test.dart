import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:nkcleaner/features/review.dart';
import 'package:nkcleaner/src/rust/api/engine.dart';
import 'package:nkcleaner/src/rust/frb_generated.dart';
import 'package:nkcleaner/state/app_state.dart';
import 'package:nkcleaner/theme/onyx.dart';
import 'package:nkcleaner/widgets/common.dart';

import 'items_test.dart' show item;

/// Stands in for the engine: just enough to make an [AppState].
class _Engine implements RustLibApi {
  @override
  ScanOptions crateApiEngineLoadSettings({String? file}) => _Options();
  @override
  String? crateApiEngineConfigProblem() => null;
  @override
  LastScan? crateApiEngineLastScan() => null;
  @override
  String crateApiEngineHomeDir() => '/home/me';
  @override
  bool crateApiEngineHasFullDiskAccess() => true;
  @override
  Future<List<Volume>> crateApiEngineVolumes() async => [];
  @override
  Future<List<HistoryEntry>> crateApiEngineHistory({
    required int limit,
  }) async => [];
  @override
  Future<List<String>> crateApiEngineAppsToQuit({
    required List<String> paths,
  }) async => [];
  @override
  Stream<CleanUpdate> crateApiEngineClean({
    required List<String> paths,
    required CleanMethod method,
    required bool allowCommands,
  }) => const Stream.empty();

  @override
  dynamic noSuchMethod(Invocation i) => super.noSuchMethod(i);
}

class _Options implements ScanOptions {
  @override
  dynamic noSuchMethod(Invocation i) => super.noSuchMethod(i);
}

void main() {
  setUpAll(() => RustLib.initMock(api: _Engine()));

  /// The state after a clean that skipped [paths], which stay selected.
  AppState afterClean(List<String> paths, {bool selected = true}) {
    final state = AppState()..lastFreed = 5;
    for (final p in paths) {
      state.cleanResults.add(
        CleanResultItem(
          path: p,
          bytes: 10,
          status: CleanStatus.skipped,
          detail: 'VS Code is running',
        ),
      );
      if (!selected) continue;
      state.candidates[p] = item(p, label: 'Cache of $p');
      state.selected.add(p);
    }
    return state;
  }

  Future<void> show(WidgetTester tester, AppState state) async {
    tester.view.physicalSize = const Size(1000, 640);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(
      MaterialApp(
        theme: Onyx.theme(),
        home: AppScope(
          state: state,
          child: const Scaffold(body: ReviewPage()),
        ),
      ),
    );
    await tester.pump();
  }

  final many = [for (var i = 0; i < 40; i++) '/home/me/cache$i'];

  bool onScreen(WidgetTester tester, Finder f) {
    final box = tester.getRect(f);
    return box.top >= 0 && box.bottom <= 640;
  }

  testWidgets('a long list of skipped items scrolls, and so do the items', (
    tester,
  ) async {
    await show(tester, afterClean(many));
    final list = find.byType(Scrollable).first;
    final lastSkipped = find.textContaining('Skipped: ~/cache39 ');
    final lastItem = find.text('Cache of ${many.last}');

    await tester.scrollUntilVisible(lastSkipped, 200, scrollable: list);
    await tester.pumpAndSettle();
    expect(onScreen(tester, lastSkipped), isTrue);

    await tester.scrollUntilVisible(lastItem, 200, scrollable: list);
    await tester.pumpAndSettle();
    expect(onScreen(tester, lastItem), isTrue);
    expect(
      onScreen(tester, find.textContaining('Clean ')),
      isTrue,
      reason: 'the button stays in place',
    );

    // Cleaning again starts at the top, where the result is shown.
    await tester.tap(find.textContaining('Clean '));
    await tester.pumpAndSettle();
    await tester.tap(find.byType(FilledButton).last);
    await tester.pumpAndSettle();
    expect(tester.state<ScrollableState>(list).position.pixels, 0);
  });

  testWidgets('it also scrolls when nothing is selected any more', (
    tester,
  ) async {
    await show(tester, afterClean(many, selected: false));
    final empty = find.text('Run a scan first');
    await tester.scrollUntilVisible(
      empty,
      200,
      scrollable: find.byType(Scrollable).first,
    );
    expect(empty, findsOneWidget);
  });
}
