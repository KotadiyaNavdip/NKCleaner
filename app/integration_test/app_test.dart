import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';
import 'package:material_ui/material_ui.dart'
    show Checkbox, CheckboxListTile, FilledButton, TextField;
import 'package:nkcleaner/main.dart';
import 'package:nkcleaner/src/rust/api/engine.dart';
import 'package:nkcleaner/src/rust/frb_generated.dart';
import 'package:nkcleaner/state/app_state.dart';
import 'package:nkcleaner/state/background.dart';
import 'package:nkcleaner/util/platform.dart';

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

  // The user's own settings are neither used nor changed.
  late Directory config;
  late String settingsFile;
  setUp(() {
    config = Directory.systemTemp.createTempSync('nkc_settings_');
    settingsFile = '${config.path}${Platform.pathSeparator}settings.json';
  });
  tearDown(() => config.deleteSync(recursive: true));

  testWidgets('dashboard loads and the bridge answers', (tester) async {
    expect(homeDir(), isNotEmpty);
    expect(defaultScanOptions().roots, isNotEmpty);
    expect(await volumes(), isNotEmpty);

    await tester.pumpWidget(
      NKCleanerApp(state: AppState(settingsFile: settingsFile)),
    );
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

    final state = AppState(settingsFile: settingsFile);
    state.updateOptions(
      (o) => o.copyWith(
        roots: [root],
        excludes: [],
        includeCaches: false,
        includeSystem: false,
        includeInstallers: false,
      ),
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

    // This really deletes: never anything but the fixture.
    expect(state.selected.where((p) => !p.startsWith(root)), isEmpty);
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

  testWidgets('settings are kept, and a broken file stops cleaning', (
    tester,
  ) async {
    final keep = '${config.path}${Platform.pathSeparator}keep';
    AppState(settingsFile: settingsFile)
      ..updateOptions(
        (o) => o.copyWith(protectedFolders: [keep], minAgeDays: 30),
      )
      ..setMethod(CleanMethod.delete);

    var state = AppState(settingsFile: settingsFile);
    expect(state.options.protectedFolders, [keep]);
    expect(state.options.minAgeDays, 30);
    expect(state.method, CleanMethod.trash, reason: 'never remembered');
    expect(state.configProblem, isNull);

    File(settingsFile).writeAsStringSync('{ broken');
    state = AppState(settingsFile: settingsFile);
    expect(state.configProblem, contains('settings'));
    state.updateOptions((o) => o.copyWith(minAgeDays: 1));
    expect(state.error, contains('not saved'));
    expect(File(settingsFile).readAsStringSync(), '{ broken');
    await tester.pumpWidget(NKCleanerApp(state: state));
    await tester.pumpAndSettle();
    expect(find.textContaining('Cleaning is off'), findsOneWidget);

    File(settingsFile).writeAsStringSync('{"min_age_days": 12}');
    await tester.tap(find.text('Try again'));
    await tester.pumpAndSettle();
    expect(state.configProblem, isNull);
    expect(state.options.minAgeDays, 12);
  });

  testWidgets('disk page measures a folder and moves one item to the Trash', (
    tester,
  ) async {
    final dir = await Directory.systemTemp.createTemp('nkc_disk_');
    addTearDown(() => dir.delete(recursive: true));
    final root = await dir.resolveSymbolicLinks();
    final old = File('$root/sub/nkc-test-old.bin');
    await old.create(recursive: true);
    await old.writeAsBytes(List.filled(3000000, 7));
    await File('$root/keep.bin').writeAsBytes(List.filled(2000000, 7));

    final state = AppState(settingsFile: settingsFile);
    await tester.pumpWidget(NKCleanerApp(state: state));
    state.go(AppPage.disk);
    await tester.pumpAndSettle();
    expect(find.text('Choose what to measure'), findsOneWidget);
    state.disk.measure(root);
    await pumpUntil(tester, () => find.text('sub').evaluate().isNotEmpty);
    expect(find.text('keep.bin'), findsOneWidget);

    await tester.tap(find.text('sub'));
    await pumpUntil(
      tester,
      () => find.text('nkc-test-old.bin').evaluate().isNotEmpty,
    );
    await tester.tap(find.byType(Checkbox));
    await tester.pumpAndSettle();
    await tester.tap(find.text(moveToTrash));
    await tester.pumpAndSettle();
    expect(old.existsSync(), isTrue, reason: 'nothing moves before the answer');
    await tester.tap(find.widgetWithText(FilledButton, moveToTrash));
    await pumpUntil(
      tester,
      () => find.text('Nothing here').evaluate().isNotEmpty,
    );
    expect(old.existsSync(), isFalse);
    expect(File('$root/keep.bin').existsSync(), isTrue);

    // Only what was measured is accepted.
    final other = File('${Directory.systemTemp.path}/nkc_disk_other.bin');
    await other.writeAsBytes(const [1]);
    addTearDown(other.delete);
    final refused = await trashDiskItems(paths: [other.path, root]);
    expect(refused.map((r) => r.status), everyElement(CleanStatus.skipped));
    expect(other.existsSync(), isTrue);
  });

  testWidgets('disk page finds duplicates and always keeps one copy', (
    tester,
  ) async {
    final state = AppState(settingsFile: settingsFile);
    // Not in the folder for temporary files: on Windows that is app data.
    final dir = await Directory(state.home).createTemp('nkc_disk_test_');
    addTearDown(() => dir.delete(recursive: true));
    final root = await dir.resolveSymbolicLinks();
    final a = File('$root/one/nkc-test-a.bin');
    final b = File('$root/two/nkc-test-b.bin');
    for (final f in [a, b]) {
      await f.create(recursive: true);
      await f.writeAsBytes(List.filled(3000000, 7));
    }
    await File('$root/other.bin').writeAsBytes(List.filled(3000000, 8));

    await tester.pumpWidget(NKCleanerApp(state: state));
    state.go(AppPage.disk);
    state.disk.measure(root);
    await pumpUntil(tester, () => find.text('one').evaluate().isNotEmpty);
    await tester.tap(find.byTooltip('Show as map'));
    await tester.pumpAndSettle();
    expect(find.text('other.bin'), findsOneWidget);

    await tester.tap(find.text('Duplicates'));
    await pumpUntil(
      tester,
      () => find.text('Find duplicates').evaluate().isNotEmpty,
    );
    await tester.tap(find.text('Find duplicates'));
    await pumpUntil(
      tester,
      () => find.text('nkc-test-b.bin').evaluate().isNotEmpty,
    );
    expect(find.text('nkc-test-a.bin'), findsOneWidget);
    expect(find.text('other.bin'), findsNothing);
    expect(state.disk.selected, isEmpty);

    // The engine refuses to remove every copy, whatever the page allows.
    final refused = await trashDuplicates(paths: [a.path, b.path]);
    expect(refused.map((r) => r.status), everyElement(CleanStatus.skipped));

    await tester.tap(find.text('nkc-test-b.bin'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('nkc-test-a.bin'));
    await tester.pumpAndSettle();
    expect(state.disk.selected, {b.path}, reason: 'one copy stays');
    await tester.tap(find.text(moveToTrash));
    await tester.pumpAndSettle();
    await tester.tap(find.widgetWithText(FilledButton, moveToTrash));
    await pumpUntil(
      tester,
      () => find.text('No duplicates found').evaluate().isNotEmpty,
    );
    expect(b.existsSync(), isFalse);
    expect(a.existsSync(), isTrue);
  });

  testWidgets('apps page removes a test app and only its own data', (
    tester,
  ) async {
    final id = 'test.nkcleaner.dummy${DateTime.now().millisecondsSinceEpoch}';
    final app = Directory('${homeDir()}/Applications/NKC Dummy $pid.app');
    final cache = Directory('${homeDir()}/Library/Caches/$id');
    final other = Directory('${homeDir()}/Library/Caches/${id}2');
    final data = Directory('${homeDir()}/Library/Application Support/$id');
    addTearDown(() {
      for (final d in [app, cache, other, data]) {
        if (d.existsSync()) d.deleteSync(recursive: true);
      }
    });
    File('${app.path}/Contents/Info.plist')
      ..createSync(recursive: true)
      ..writeAsStringSync(
        '<?xml version="1.0"?><plist version="1.0"><dict>'
        '<key>CFBundleIdentifier</key><string>$id</string></dict></plist>',
      );
    for (final d in [cache, other, data]) {
      File('${d.path}/data')
        ..createSync(recursive: true)
        ..writeAsStringSync('x');
    }

    final state = AppState(settingsFile: settingsFile);
    await tester.pumpWidget(NKCleanerApp(state: state));
    state.go(AppPage.apps);
    await pumpUntil(tester, () => find.byType(TextField).evaluate().isNotEmpty);
    await tester.enterText(find.byType(TextField), 'NKC Dummy $pid');
    await tester.pumpAndSettle();
    await tester.tap(find.text('Remove'));
    await pumpUntil(
      tester,
      () => find.byType(CheckboxListTile).evaluate().isNotEmpty,
    );
    expect(find.text('~/Library/Caches/$id'), findsOneWidget);
    expect(find.text('~/Library/Caches/${id}2'), findsNothing);
    expect(find.text('~/Library/Application Support/$id'), findsOneWidget);
    expect(app.existsSync(), isTrue, reason: 'nothing moves before the answer');
    await tester.tap(find.textContaining('$moveToTrash ·'));
    await pumpUntil(
      tester,
      () => find.text('No apps found').evaluate().isNotEmpty,
    );
    expect(app.existsSync(), isFalse);
    expect(cache.existsSync(), isFalse);
    expect(other.existsSync(), isTrue);
    expect(data.existsSync(), isTrue, reason: 'settings are not ticked');
  }, skip: !Platform.isMacOS);

  // Only looks: here an app would be removed by its own uninstaller.
  testWidgets('apps page lists apps, and says what removing one means', (
    tester,
  ) async {
    final state = AppState(settingsFile: settingsFile);
    await tester.pumpWidget(NKCleanerApp(state: state));
    state.go(AppPage.apps);
    await pumpUntil(
      tester,
      () => find.byTooltip('Refresh').evaluate().isNotEmpty,
    );
    final apps = await tester.runAsync(installedApps);
    expect(apps!.map((a) => a.id).toSet(), hasLength(apps.length));
    final free = apps.where((a) => a.locked == null);
    if (free.isEmpty) return;
    final plan = await tester.runAsync(() => appPlan(id: free.first.id));
    expect(plan!.toTrash || plan.note != null, isTrue);
  });

  testWidgets('startup page lists items and refuses unknown ones', (
    tester,
  ) async {
    final items = await startupItems();
    final state = AppState(settingsFile: settingsFile);
    await tester.pumpWidget(NKCleanerApp(state: state));
    state.go(AppPage.startup);
    await pumpUntil(tester, () => find.text('YOURS').evaluate().isNotEmpty);
    final own = items.where((i) => i.locked == null).length;
    if (own == 0) expect(find.text('None found'), findsOneWidget);

    // Nothing on this computer is switched here.
    await expectLater(
      switchStartupItem(id: 'nkc-no-such-item', enabled: false),
      throwsA(anything),
    );
    for (final i in items.where((i) => i.locked != null).take(1)) {
      await expectLater(
        switchStartupItem(id: i.id, enabled: !i.enabled),
        throwsA(anything),
      );
    }
    expect((await startupItems()).map((i) => (i.id, i.enabled)), [
      for (final i in items) (i.id, i.enabled),
    ]);
  });

  testWidgets('status shows readings only while its page is open', (
    tester,
  ) async {
    final state = AppState(settingsFile: settingsFile);
    await tester.pumpWidget(NKCleanerApp(state: state));
    state.go(AppPage.status);
    await pumpUntil(
      tester,
      () => find.text('PROCESSOR').evaluate().isNotEmpty,
      timeout: const Duration(seconds: 10),
    );
    expect(find.text('HEALTH'), findsOneWidget);
    expect(find.textContaining('of 100'), findsOneWidget);
    expect(find.text('MEMORY'), findsOneWidget);
    expect(find.textContaining('processes'), findsWidgets);
    state.go(AppPage.dashboard);
    await tester.pumpAndSettle();
    expect(find.text('PROCESSOR'), findsNothing);

    // Leaving the page ends the stream, and a new one can start.
    final first = watchStatus().length;
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 500)),
    );
    stopStatus();
    final readings = await tester.runAsync(
      () => first.timeout(const Duration(seconds: 2)),
    );
    expect(readings, 1);
  });

  testWidgets('scans by itself when it is time, and never cleans', (
    tester,
  ) async {
    // A project that was not touched for long, so its build folder is safe.
    final project = Directory('${config.path}/projects/app')
      ..createSync(recursive: true);
    File('${project.path}/pubspec.yaml').writeAsStringSync('name: app');
    final built = File('${project.path}/build/out.bin')
      ..createSync(recursive: true)
      ..writeAsBytesSync(List.filled(200000, 1));

    final last = File('${config.path}/last-scan.json');
    int now() => DateTime.now().millisecondsSinceEpoch ~/ 1000;
    last.writeAsStringSync('{"at": ${now() - 2 * 86400}, "bytes": 0}');
    final state = AppState(settingsFile: settingsFile)
      ..updateOptions(
        (o) => o.copyWith(
          roots: ['${config.path}/projects'],
          includeCaches: false,
          includeSystem: false,
          includeInstallers: false,
          scanEvery: ScanEvery.day,
        ),
      );
    await tester.pumpWidget(NKCleanerApp(state: state));
    final background = Background(state);
    addTearDown(background.dispose);
    await background.start();

    await background.scanIfDue();
    expect(state.scanning, isFalse, reason: 'it does not keep running');

    await state.keepRunning(true);
    await background.scanIfDue();
    expect(state.scanning, isTrue);
    await pumpUntil(tester, () => !state.scanning);
    expect(state.candidates, isNotEmpty);
    expect(built.existsSync(), isTrue);
    expect(state.lastScan!.at, closeTo(now(), 60));
    expect(
      AppState(settingsFile: settingsFile).lastScan!.at,
      state.lastScan!.at,
    );

    await background.scanIfDue();
    expect(state.scanning, isFalse, reason: 'it has just scanned');

    // The user looks at the results, so they stay.
    last.writeAsStringSync('{"at": ${now() - 2 * 86400}, "bytes": 0}');
    await background.scanIfDue();
    expect(state.scanning, isFalse);
    await state.keepRunning(false);
  });

  testWidgets('AI tools page lists the tools a cache scan measured', (
    tester,
  ) async {
    // Measures the real home folder's caches; nothing is cleaned.
    final state = AppState(settingsFile: settingsFile);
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

    // Nothing is emptied or cleaned here either.
    state.go(AppPage.systemJunk);
    await pumpUntil(tester, () => state.trash != null);
    expect(find.textContaining(trashName), findsWidgets);
    for (final c in state.systemJunk) {
      expect(c.tool, isNull);
      if (c.reportOnly) expect(state.selected, isNot(contains(c.path)));
    }
  });
}
