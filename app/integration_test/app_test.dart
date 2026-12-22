import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';
import 'package:nkcleaner/main.dart';
import 'package:nkcleaner/src/rust/api/engine.dart';
import 'package:nkcleaner/src/rust/frb_generated.dart';
import 'package:nkcleaner/state/app_state.dart';

/// Polls until [cond] is true, pumping frames in between.
Future<void> pumpUntil(
  WidgetTester tester,
  bool Function() cond, {
  Duration timeout = const Duration(seconds: 60),
}) async {
  final end = DateTime.now().add(timeout);
  while (!cond()) {
    if (DateTime.now().isAfter(end)) fail('timed out');
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 100)),
    );
    await tester.pump();
  }
  await tester.pump(const Duration(milliseconds: 150));
}

/// The Scan button can be below the fold in a small window.
Future<void> tapScan(WidgetTester tester) async {
  await tester.ensureVisible(find.text('Scan'));
  await tester.pumpAndSettle();
  await tester.tap(find.text('Scan'));
}

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();
  setUpAll(() async => RustLib.init());

  testWidgets('dashboard loads and the bridge answers', (tester) async {
    expect(homeDir(), isNotEmpty);
    expect(defaultScanOptions().roots, isNotEmpty);
    expect(await volumes(), isNotEmpty);

    await tester.pumpWidget(NKCleanerApp(state: AppState()));
    await tester.pumpAndSettle();
    expect(find.text('Dashboard'), findsWidgets);
    expect(find.text('Scan'), findsOneWidget);
  });

  testWidgets('scan a fixture project, select its build folder and clean it', (
    tester,
  ) async {
    // A Flutter project that was last touched 30 days ago.
    final root = Directory.systemTemp
        .createTempSync('nkc_it_')
        .resolveSymbolicLinksSync();
    final sep = Platform.pathSeparator;
    final app = Directory('$root${sep}demo_app')..createSync();
    File('${app.path}/pubspec.yaml').writeAsStringSync('name: demo_app');
    File('${app.path}/build/app.dill')
      ..createSync(recursive: true)
      ..writeAsBytesSync(List.filled(3000000, 7));
    final old = DateTime.now().subtract(const Duration(days: 30));
    for (final e in app.listSync()) {
      if (e is File) e.setLastModifiedSync(old);
    }

    final state = AppState();
    state.updateOptions(
      (o) => o.copyWith(roots: [root], excludes: [], includeCaches: false),
    );
    await tester.pumpWidget(NKCleanerApp(state: state));
    await tester.pumpAndSettle();

    await tapScan(tester);
    await pumpUntil(tester, () => state.summary != null);

    final buildPath = '${app.path}${sep}build';
    expect(state.candidates.keys, contains(buildPath));
    expect(
      state.selected,
      contains(buildPath),
      reason: 'safe items are pre-selected',
    );
    expect(state.recoverable(RiskLevel.safe), greaterThanOrEqualTo(3000000));

    state.go(AppPage.projects);
    await tester.pump(const Duration(milliseconds: 300));
    expect(find.text('demo_app'), findsOneWidget);

    state.setMethod(CleanMethod.delete);
    state.clean();
    await pumpUntil(tester, () => state.lastFreed != null);

    expect(Directory(buildPath).existsSync(), isFalse);
    expect(File('${app.path}/pubspec.yaml').existsSync(), isTrue);
    expect(state.lastFreed, greaterThanOrEqualTo(3000000));
    expect(state.candidates.containsKey(buildPath), isFalse);
    expect(state.history.first.path, buildPath);

    Directory(root).deleteSync(recursive: true);
  });

  testWidgets('AI tools page lists the tools a cache scan measured', (
    tester,
  ) async {
    // Measures the real home folder's caches; nothing is cleaned.
    final state = AppState();
    state.updateOptions((o) => o.copyWith(includeProjects: false));
    await tester.pumpWidget(NKCleanerApp(state: state));
    await tester.pumpAndSettle();

    await tapScan(tester);
    await pumpUntil(
      tester,
      () => state.summary != null,
      timeout: const Duration(minutes: 3),
    );

    expect(state.caches.where((c) => c.tool != null), isEmpty);
    for (final c in state.aiCaches) {
      expect(state.tools.containsKey(c.tool), isTrue, reason: c.path);
      if (state.selected.contains(c.path)) {
        expect(c.risk, RiskLevel.safe, reason: 'only safe items preselected');
      }
    }

    await tester.tap(find.text('AI tools').first);
    await tester.pump(const Duration(milliseconds: 400));
    if (state.tools.isEmpty) {
      expect(find.text('No AI tools found'), findsOneWidget);
    } else {
      expect(find.text(state.aiTools.first.name), findsWidgets);
    }
  });
}
