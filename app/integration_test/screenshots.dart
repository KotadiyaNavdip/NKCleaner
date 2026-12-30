// Takes the screenshots in docs/images. Run it with scripts/make-screenshots.sh.
//
// It shows the real app with a stand-in for the Rust engine, so the pictures
// contain only the sample data below and nothing from this computer. The file
// name does not end in _test.dart, so the integration tests do not run it.
import 'dart:io';
import 'dart:math' as math;
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:nkcleaner/features/settings.dart';
import 'package:nkcleaner/main.dart';
import 'package:nkcleaner/src/rust/api/engine.dart';
import 'package:nkcleaner/src/rust/frb_generated.dart';
import 'package:nkcleaner/state/app_state.dart';
import 'package:nkcleaner/util/user.dart';

const _outDir = String.fromEnvironment('OUT_DIR');
const _size = Size(1280, 800);
const _pixelRatio = 1.5; // sharp in the README without making the repo large
const _home = '/Users/alex';
const _mb = 1000000;

int _daysAgo(int days, {int hours = 0}) =>
    DateTime.now()
        .subtract(Duration(days: days, hours: hours))
        .millisecondsSinceEpoch ~/
    1000;

// ---------------------------------------------------------------- sample data

typedef _Artifact = (
  String target,
  String label,
  RiskLevel risk,
  int megabytes,
  String regen,
);

const _safe = RiskLevel.safe;
const _caution = RiskLevel.caution;
const _review = RiskLevel.review;

const _flutterBuild = 'flutter build / flutter run';
const _npm = 'npm install / yarn / pnpm install';

/// Folder, ecosystem, days since the last edit, and the build output in it.
const _projects = <(String, String, int, List<_Artifact>)>[
  (
    'Projects/recipe_app',
    'flutter',
    48,
    [
      ('build', 'Build output', _safe, 4210, _flutterBuild),
      ('ios/Pods', 'iOS CocoaPods', _caution, 812, 'cd ios && pod install'),
      ('.dart_tool', 'Dart tool cache', _safe, 236, 'flutter pub get'),
    ],
  ),
  (
    'Projects/image-resizer',
    'rust',
    95,
    [('target', 'Cargo target', _safe, 3870, 'cargo build')],
  ),
  (
    'Projects/online-store',
    'node',
    33,
    [
      ('node_modules', 'node_modules', _caution, 1240, _npm),
      ('.next', 'Next.js build', _safe, 685, 'next build'),
    ],
  ),
  (
    'Projects/fitness-tracker',
    'flutter',
    2,
    [('build', 'Build output', _safe, 1720, _flutterBuild)],
  ),
  (
    'Projects/weather-android',
    'gradle',
    120,
    [
      ('app/build', 'App module build', _safe, 1130, './gradlew assemble'),
      ('.gradle', 'Gradle project cache', _safe, 164, 'Rebuilt by Gradle'),
    ],
  ),
  (
    'Projects/NotesMac',
    'xcode',
    61,
    [('build', 'Xcode build', _safe, 940, 'Build in Xcode')],
  ),
  (
    'Learning/python-basics',
    'python',
    210,
    [
      (
        '.venv',
        'Virtualenv',
        _caution,
        385,
        'python -m venv .venv && pip install -r requirements.txt',
      ),
    ],
  ),
  (
    'Learning/portfolio-site',
    'node',
    160,
    [('node_modules', 'node_modules', _caution, 312, _npm)],
  ),
];

/// Rule id, label, folder, risk, size in MB and how it comes back.
const _caches = <(String, String, String, RiskLevel, int, String)>[
  (
    'xcode.derived_data',
    'Xcode DerivedData',
    'Library/Developer/Xcode/DerivedData',
    _safe,
    12400,
    'Rebuilt by Xcode on next build',
  ),
  (
    'gradle.caches',
    'Gradle caches',
    '.gradle/caches',
    _caution,
    6850,
    'Dependencies re-downloaded on next build',
  ),
  (
    'xcode.archives',
    'Xcode Archives',
    'Library/Developer/Xcode/Archives',
    _review,
    3120,
    'Not regenerable: archived builds (needed for crash symbolication)',
  ),
  (
    'pub.cache',
    'Dart / Flutter pub cache',
    '.pub-cache/hosted',
    _caution,
    2140,
    'flutter pub get (re-downloads packages)',
  ),
  (
    'npm.cache',
    'npm cache',
    '.npm/_cacache',
    _caution,
    1760,
    'Re-downloaded on next npm install',
  ),
  (
    'homebrew.cache',
    'Homebrew downloads',
    'Library/Caches/Homebrew',
    _safe,
    1380,
    'Re-downloaded only if a formula is reinstalled',
  ),
  (
    'vscode.cache',
    'VS Code caches',
    'Library/Application Support/Code/CachedData',
    _safe,
    540,
    'Recreated by VS Code',
  ),
];

/// The same for system junk.
const _systemJunk = <(String, String, String, RiskLevel, int, String)>[
  (
    'browser.chrome',
    'Chrome cache',
    'Library/Caches/Google/Chrome',
    _safe,
    3240,
    'Pages load from the internet again; quit Chrome first',
  ),
  (
    'browser.firefox',
    'Firefox cache',
    'Library/Caches/Firefox',
    _safe,
    870,
    'Pages load from the internet again; quit Firefox first',
  ),
  (
    'app.slack',
    'Slack cache',
    'Library/Application Support/Slack/Cache',
    _safe,
    640,
    'Slack downloads it again; quit Slack first',
  ),
  (
    'system.logs',
    'App logs older than 30 days',
    'Library/Logs',
    _review,
    310,
    'Not regenerable: only useful to look into an old problem',
  ),
  (
    'storage.ios_backups',
    'iPhone and iPad backups',
    'Library/Application Support/MobileSync/Backup',
    _review,
    18600,
    'Remove old ones in Finder: select the device, then Manage Backups',
  ),
];

/// Name, folder, days since it was downloaded, size in MB.
const _installers = <(String, String, int, int)>[
  ('ubuntu-24.04-desktop-arm64.iso', 'Downloads', 214, 2870),
  ('PhotoEditor-5.2.dmg', 'Downloads', 96, 1240),
  ('CodeEditor-arm64.dmg', 'Downloads', 41, 236),
  ('DatabaseTools-3.1.pkg', 'Desktop', 130, 188),
];

/// Tool id, name, folder, size in MB, files, and its caches.
const _tools =
    <
      (
        String,
        String,
        String,
        int,
        int,
        List<(String, String, RiskLevel, int, String)>,
      )
    >[
      (
        'claude_code',
        'Claude Code',
        '.claude',
        1840,
        9260,
        [
          (
            'Claude Code session history',
            '.claude/projects',
            _review,
            1130,
            'Not regenerable: past sessions are lost and /resume cannot open them',
          ),
          (
            'Claude Code debug logs',
            '.claude/debug',
            _safe,
            420,
            'Recreated by Claude Code',
          ),
        ],
      ),
      (
        'claude_desktop',
        'Claude',
        'Library/Application Support/Claude',
        1260,
        4180,
        [
          (
            'Claude app cache',
            'Library/Application Support/Claude/Cache',
            _safe,
            690,
            'Recreated by Claude; quit Claude first',
          ),
        ],
      ),
    ];

/// Days ago, folder, size in MB.
const _history = <(int, String, int)>[
  (6, 'Projects/budget-planner/build', 2980),
  (6, 'Projects/chat-server/target', 5120),
  (6, 'Library/Developer/Xcode/DerivedData', 9640),
  (34, 'Projects/recipe_app/build', 3310),
  (34, 'Projects/quiz-game/node_modules', 870),
  (71, 'Library/Caches/Homebrew', 1450),
  (71, 'Projects/photo-gallery/build', 2260),
];

/// Answers in place of the Rust engine.
class _SampleEngine implements RustLibApi {
  @override
  String crateApiEngineHomeDir() => _home;

  @override
  bool crateApiEngineHasFullDiskAccess() => true;

  @override
  ScanOptions crateApiEngineDefaultScanOptions() => const ScanOptions(
    roots: [_home],
    excludes: ['$_home/Library', '$_home/.Trash', '$_home/Applications'],
    protectedFolders: ['$_home/Work/client-app'],
    minAgeDays: 7,
    includeProjects: true,
    includeCaches: true,
    includeSystem: true,
    includeInstallers: true,
    checkGit: true,
    keepRunning: true,
    scanEvery: ScanEvery.week,
  );

  @override
  ScanOptions crateApiEngineLoadSettings({String? file}) =>
      crateApiEngineDefaultScanOptions();

  @override
  void crateApiEngineSaveSettings({required ScanOptions options}) {}

  @override
  LastScan? crateApiEngineLastScan() => null;

  @override
  void crateApiEngineSaveLastScan({required LastScan scan}) {}

  @override
  Future<bool> crateApiEngineStartsAtSignIn() async => true;

  @override
  String? crateApiEngineConfigProblem() => null;

  @override
  Future<List<String>> crateApiEngineAppsToQuit({
    required List<String> paths,
  }) async => const [];

  @override
  Future<List<Volume>> crateApiEngineVolumes() async => const [
    Volume(
      name: 'Macintosh HD',
      mountPoint: '/',
      fileSystem: 'apfs',
      totalBytes: 494000 * _mb,
      availableBytes: 86400 * _mb,
      removable: false,
    ),
  ];

  @override
  Stream<SystemStatus> crateApiEngineWatchStatus() async* {
    final volumes = await crateApiEngineVolumes();
    for (var i = 0; i < 60; i++) {
      double wave(double speed, double phase) =>
          0.5 + 0.5 * math.sin(i * speed + phase) * math.cos(i * 0.21 + phase);
      yield SystemStatus(
        cpu: 18 + 34 * wave(0.5, 0),
        cores: Float64List.fromList([
          for (var c = 0; c < 10; c++) 12 + 70 * wave(0.4 + c / 9, c * 1.3),
        ]),
        memoryUsed: ((10.4 + 1.6 * wave(0.12, 1)) * 1000 * _mb).round(),
        memoryTotal: 17180 * _mb,
        swapUsed: 612 * _mb,
        swapTotal: 2048 * _mb,
        received: (4.8 * _mb * wave(0.7, 2)).round(),
        sent: (0.6 * _mb * wave(0.9, 4)).round(),
        diskRead: 2 * _mb,
        diskWritten: 18 * _mb,
        volumes: volumes,
        uptimeSecs: 34 * 86400 + 4 * 3600,
        processCount: 512,
        topCpu: _processes,
        topMemory: _processes,
        health: 85,
        findings: const [
          HealthFinding(text: 'Memory is getting tight', points: 10),
          HealthFinding(text: 'Not restarted for 34 days', points: 5),
        ],
        batteries: const [
          BatteryStatus(
            percent: 76,
            charging: false,
            health: 91,
            cycles: 212,
            secondsLeft: 5 * 3600 + 40 * 60,
          ),
        ],
        processorTemp: 54,
        graphics: const [GraphicsStatus(name: 'Built-in graphics', usage: 14)],
      );
    }
  }

  @override
  Future<List<StartupItem>> crateApiEngineStartupItems() async => const [
    StartupItem(
      id: '1',
      name: 'Cloud Notes (com.example.notes.helper)',
      program: '/Applications/Cloud Notes.app/Contents/MacOS/Helper',
      when: StartsWhen.signIn,
      enabled: true,
      missing: false,
    ),
    StartupItem(
      id: '2',
      name: 'Music Player (com.example.player.updater)',
      program: '/Applications/Music Player.app/Contents/MacOS/Updater',
      when: StartsWhen.schedule,
      enabled: false,
      missing: false,
    ),
    StartupItem(
      id: '3',
      name: 'com.example.old-sync',
      program: '/usr/local/bin/old-sync',
      when: StartsWhen.signIn,
      enabled: true,
      missing: true,
    ),
    StartupItem(
      id: '4',
      name: 'VPN Client (com.example.vpn.service)',
      program: '/Applications/VPN Client.app/Contents/MacOS/service',
      when: StartsWhen.signIn,
      enabled: true,
      missing: false,
      locked: 'it is for all users of this computer',
    ),
  ];

  @override
  Stream<DiskProgress> crateApiEngineMeasureDisk({required String root}) =>
      Stream.value(
        DiskProgress(files: 1204518, bytes: 312400 * _mb, root: root),
      );

  @override
  void crateApiEngineCancelMeasure() {}

  @override
  Future<DiskFolder?> crateApiEngineDiskFolder({required String path}) async {
    DiskItem item(
      String name,
      int megabytes,
      int files, {
      DiskKind kind = DiskKind.folder,
      bool measured = true,
      String? locked,
    }) => DiskItem(
      path: '$path/$name',
      kind: kind,
      bytes: megabytes * _mb,
      files: files,
      modified: kind == DiskKind.file
          ? DateTime.now().millisecondsSinceEpoch ~/ 1000 - 40 * 86400
          : null,
      measured: measured,
      partial: false,
      locked: locked,
    );
    const protected = 'path is a protected folder';
    return DiskFolder(
      path: path,
      bytes: 312400 * _mb,
      files: 1204518,
      partial: false,
      items: [
        item('Library', 118200, 402118, locked: protected),
        item('Developer', 86400, 611004, locked: protected),
        item('Movies', 48900, 212, locked: protected),
        item('Virtual Machines', 34100, 46),
        item('Downloads', 14800, 873, locked: protected),
        item('old-backup.tar.gz', 6200, 1, kind: DiskKind.file),
        item('Documents', 2900, 4122, locked: protected),
      ],
      smallCount: 38,
      smallBytes: 900 * _mb,
    );
  }

  @override
  Future<List<DiskItem>> crateApiEngineLargestFiles({
    required int limit,
    int? olderThanDays,
  }) async => const [];

  @override
  Stream<DuplicateProgress> crateApiEngineFindDuplicates() =>
      Stream.value(const DuplicateProgress(done: 0, total: 0, finished: true));

  @override
  void crateApiEngineCancelDuplicates() {}

  @override
  Future<List<DuplicateGroup>> crateApiEngineDuplicateGroups() async {
    final now = DateTime.now().millisecondsSinceEpoch ~/ 1000;
    DuplicateGroup group(int megabytes, List<(String, int)> copies) =>
        DuplicateGroup(
          size: megabytes * _mb,
          gain: megabytes * _mb * (copies.length - 1),
          copies: [
            for (final (path, days) in copies)
              DuplicateFile(
                path: '$_home/$path',
                modified: now - days * 86400,
                frees: megabytes * _mb,
              ),
          ],
        );
    return [
      group(2140, [
        ('Documents/Travel/beach-trip.mov', 410),
        ('Downloads/beach-trip (1).mov', 398),
        ('Movies/beach-trip.mov', 410),
      ]),
      group(860, [
        ('Desktop/old laptop/photos-2023.zip', 720),
        ('Downloads/photos-2023.zip', 731),
      ]),
      group(94, [
        ('Documents/Manuals/camera.pdf', 212),
        ('Downloads/camera.pdf', 212),
      ]),
    ];
  }

  @override
  Future<List<CleanResultItem>> crateApiEngineTrashDiskItems({
    required List<String> paths,
  }) async => const [];

  @override
  Future<List<AppItem>> crateApiEngineInstalledApps() async => [
    for (final (name, version, megabytes, locked) in const [
      ('Photo Studio', '25.1', 4310, null),
      ('Video Editor', '11.2', 3870, 'it is running; quit it first'),
      (
        'Office Suite',
        '16.92',
        2140,
        'it needs an administrator; remove it in Finder',
      ),
      ('Chat', '5.40.1', 612, null),
      ('Music Player', '1.2.50', 402, null),
      ('Database Browser', '3.0', 188, null),
    ])
      AppItem(
        id: name,
        path: '/Applications/$name.app',
        name: name,
        version: version,
        bytes: megabytes * _mb,
        locked: locked,
      ),
  ];

  @override
  Future<AppPlan> crateApiEngineAppPlan({required String id}) async {
    AppLeftover item(String name, int megabytes, {bool certain = true}) =>
        AppLeftover(
          path: '$_home/Library/$name',
          bytes: megabytes * _mb,
          certain: certain,
          data: !name.startsWith('Caches/'),
        );
    return AppPlan(
      toTrash: true,
      alsoRemoved: const [],
      leftovers: [
        item('Application Support/com.example.chat', 240),
        item('Caches/com.example.chat', 1310),
        item('Preferences/com.example.chat.plist', 1),
        item('Application Support/Chat', 86, certain: false),
      ],
      leftInPlace: const [],
      brewCommand: 'brew uninstall --cask --force chat',
    );
  }

  @override
  Future<List<CleanResultItem>> crateApiEngineUninstallApp({
    required String id,
    required List<String> leftovers,
    required List<String> alsoRemoved,
  }) async => const [];

  @override
  void crateApiEngineStopWaitingForUninstaller() {}

  @override
  void crateApiEngineStopStatus() {}

  static final _processes = [
    for (final (i, (name, cpu, megabytes)) in const [
      ('Xcode', 88.4, 2210),
      ('qemu-system-aarch64', 41.7, 1930),
      ('dart', 23.1, 940),
      ('WindowServer', 9.6, 720),
      ('node', 6.2, 385),
      ('Code Helper', 3.8, 512),
    ].indexed)
      ProcessItem(
        pid: 400 + i * 97,
        name: name,
        cpu: cpu,
        memoryBytes: megabytes * _mb,
      ),
  ];

  @override
  Future<TrashState> crateApiEngineTrashState() async =>
      const TrashState(items: 14, bytes: 5230 * _mb);

  @override
  Future<List<HistoryEntry>> crateApiEngineHistory({
    required int limit,
  }) async => [
    for (final (i, h) in _history.indexed)
      HistoryEntry(
        timestamp: _daysAgo(h.$1) - i * 2,
        path: '$_home/${h.$2}',
        ruleId: '',
        bytes: h.$3 * _mb,
        mode: 'trash',
        status: 'trashed',
      ),
  ];

  @override
  Stream<ScanUpdate> crateApiEngineStartScan({
    required ScanOptions options,
  }) async* {
    for (final (folder, ecosystem, days, artifacts) in _projects) {
      final root = '$_home/$folder';
      final recent = days < options.minAgeDays;
      yield ScanUpdate.project(
        ProjectItem(
          root: root,
          name: folder.split('/').last,
          ecosystems: [ecosystem],
          modified: _daysAgo(days),
          inGit: true,
          dirty: recent,
        ),
      );
      for (final (target, label, risk, megabytes, regen) in artifacts) {
        yield ScanUpdate.candidate(
          CandidateItem(
            path: '$root/$target',
            kind: ItemKind.projectArtifact,
            ruleId: ecosystem,
            ecosystem: ecosystem,
            label: label,
            risk: risk,
            physicalBytes: megabytes * _mb,
            reclaimableBytes: megabytes * _mb,
            files: megabytes * 3,
            projectRoot: root,
            projectModified: _daysAgo(days),
            projectDirty: recent,
            regen: regen,
            recent: recent,
            reportOnly: false,
          ),
        );
      }
    }
    for (final (id, label, path, risk, megabytes, regen) in _caches) {
      yield ScanUpdate.candidate(
        _cache(id, label, path, risk, megabytes, regen),
      );
    }
    for (final (id, label, path, risk, megabytes, regen) in _systemJunk) {
      yield ScanUpdate.candidate(
        _cache(
          id,
          label,
          path,
          risk,
          megabytes,
          regen,
          kind: ItemKind.systemJunk,
        ),
      );
    }
    for (final (name, folder, days, megabytes) in _installers) {
      yield ScanUpdate.candidate(
        CandidateItem(
          path: '$_home/$folder/$name',
          kind: ItemKind.installer,
          ruleId: 'installer',
          ecosystem: 'installer',
          label: name,
          risk: _review,
          physicalBytes: megabytes * _mb,
          reclaimableBytes: megabytes * _mb,
          files: 1,
          projectDirty: false,
          recent: false,
          reportOnly: false,
          modified: _daysAgo(days),
        ),
      );
    }
    for (final (id, name, folder, megabytes, files, caches) in _tools) {
      yield ScanUpdate.tool(
        ToolUsageItem(
          id: id,
          name: name,
          paths: ['$_home/$folder'],
          physicalBytes: megabytes * _mb,
          files: files,
        ),
      );
      for (final (label, path, risk, size, regen) in caches) {
        yield ScanUpdate.candidate(
          _cache(id, label, path, risk, size, regen, tool: id),
        );
      }
    }
    yield const ScanUpdate.done(
      ScanSummary(
        projects: 8,
        candidates: 27,
        dirsScanned: 48210,
        unreadableDirs: 0,
        unreadableDownloads: [],
        durationMs: 6400,
        cancelled: false,
        recoverableSafe: 0,
        recoverableCaution: 0,
      ),
    );
  }

  static CandidateItem _cache(
    String id,
    String label,
    String path,
    RiskLevel risk,
    int megabytes,
    String regen, {
    String? tool,
    ItemKind kind = ItemKind.globalCache,
  }) => CandidateItem(
    path: '$_home/$path',
    kind: kind,
    ruleId: id,
    ecosystem: id.split('.').first,
    label: label,
    risk: risk,
    physicalBytes: megabytes * _mb,
    reclaimableBytes: megabytes * _mb,
    files: megabytes * 2,
    projectDirty: false,
    recent: false,
    reportOnly: id.startsWith('storage.'),
    blocked: id.startsWith('storage.') ? 'shown for information only' : null,
    regen: regen,
    tool: tool,
  );

  // The pictures never clean, reveal or open anything.
  @override
  dynamic noSuchMethod(Invocation invocation) =>
      throw UnsupportedError('${invocation.memberName}');
}

// ---------------------------------------------------------------- pictures

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();

  testWidgets('take the screenshots', (tester) async {
    expect(_outDir, isNotEmpty, reason: 'pass --dart-define=OUT_DIR=<folder>');
    RustLib.initMock(api: _SampleEngine());
    userFullName = 'Alex Morgan';
    await tester.binding.setSurfaceSize(_size);

    final boundary = GlobalKey();
    final state = AppState();
    await tester.pumpWidget(
      MediaQuery(
        data: const MediaQueryData(size: _size, devicePixelRatio: _pixelRatio),
        child: RepaintBoundary(
          key: boundary,
          child: NKCleanerApp(state: state),
        ),
      ),
    );

    Future<void> save(String name) async {
      await tester.pumpAndSettle();
      await tester.runAsync(() async {
        final render =
            boundary.currentContext!.findRenderObject()!
                as RenderRepaintBoundary;
        expect(render.size, _size);
        final image = await render.toImage(pixelRatio: _pixelRatio);
        final png = await image.toByteData(format: ui.ImageByteFormat.png);
        File('$_outDir/$name.png')
            .writeAsBytesSync(png!.buffer.asUint8List(), flush: true);
      });
    }

    await save('start');

    await tester.tap(find.text('Scan'));
    await tester.pumpAndSettle();
    expect(state.summary, isNotNull);
    await save('dashboard');

    state.go(AppPage.projects);
    await tester.pumpAndSettle();
    await tester.tap(find.text('recipe_app'));
    await save('projects');

    state.go(AppPage.caches);
    await save('caches');
    state.go(AppPage.aiTools);
    await save('ai-tools');
    state.go(AppPage.systemJunk);
    await save('system-junk');
    state.go(AppPage.installers);
    await save('installers');

    state.go(AppPage.review);
    await save('review');
    await tester.tap(find.textContaining('Clean '));
    await save('confirm');
    await tester.tap(find.text('Cancel'));
    await tester.pumpAndSettle();

    state.go(AppPage.history);
    await save('history');
    state.go(AppPage.disk);
    state.disk.measure(state.home);
    await tester.pumpAndSettle();
    state.disk.toggle(state.disk.items[3]);
    await save('disk');
    state.disk.showMap(true);
    await save('disk-map');
    await state.disk.openDuplicates();
    state.disk.findDuplicates();
    await tester.pumpAndSettle();
    state.disk.toggleCopy(
      state.disk.duplicates![0],
      state.disk.duplicates![0].copies[1],
    );
    await save('duplicates');
    state.go(AppPage.apps);
    await save('apps');
    await tester.tap(find.text('Remove').at(1));
    await tester.pumpAndSettle();
    await save('remove-app');
    await tester.tap(find.text('Cancel'));
    await tester.pumpAndSettle();
    state.go(AppPage.startup);
    await save('startup');
    state.go(AppPage.status);
    await save('status');
    state.go(AppPage.settings);
    await save('settings');
    state.setSelected(state.candidates.values, false);
    await tester.scrollUntilVisible(
      find.text('Custom rules'),
      300,
      scrollable: find
          .descendant(
            of: find.byType(SettingsPage),
            matching: find.byType(Scrollable),
          )
          .first,
    );
    await save('background');
  });
}
