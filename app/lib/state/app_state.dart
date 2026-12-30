import 'dart:async';

import 'package:flutter_rust_bridge/flutter_rust_bridge.dart'
    show AnyhowException;
import 'package:material_ui/material_ui.dart';

import '../src/rust/api/engine.dart' as rust;
import '../src/rust/api/engine.dart'
    show
        CandidateItem,
        CleanMethod,
        CleanResultItem,
        CleanStatus,
        CleanUpdate_Done,
        CleanUpdate_Item,
        CleanUpdate_Started,
        HistoryEntry,
        ItemKind,
        LastScan,
        ProjectItem,
        RiskLevel,
        ScanEvery,
        ScanOptions,
        ScanSummary,
        ScanUpdate,
        ScanUpdate_Candidate,
        ScanUpdate_Done,
        ScanUpdate_Progress,
        ScanUpdate_Project,
        ScanUpdate_Tool,
        ToolUsageItem,
        TrashState,
        Volume;
import '../util/format.dart';
import 'disk_explorer.dart';

enum AppPage {
  dashboard,
  projects,
  caches,
  aiTools,
  systemJunk,
  installers,
  review,
  disk,
  apps,
  startup,
  status,
  history,
  settings,
}

/// All app state. Listeners are notified at most every 100 ms while a scan
/// or clean is streaming, so large scans do not flood the UI.
class AppState extends ChangeNotifier {
  /// [settingsFile] replaces the user's own settings file, for tests.
  AppState({this.settingsFile})
    : options = rust.loadSettings(file: settingsFile) {
    configProblem = rust.configProblem();
    lastScan = rust.lastScan();
    refreshVolumes();
    refreshHistory();
  }

  final String? settingsFile;
  final String home = rust.homeDir();
  ScanOptions options;

  /// A broken settings or rules file. Nothing is cleaned until it is fixed.
  String? configProblem;
  AppPage page = AppPage.dashboard;

  // Scan
  bool scanning = false;
  int dirsScanned = 0;
  String currentPath = '';
  ScanSummary? summary;

  /// The last scan that ran to its end, also of an earlier run of the app.
  LastScan? lastScan;
  String? error;
  final Map<String, ProjectItem> projects = {};
  final Map<String, CandidateItem> candidates = {};
  final Map<String, ToolUsageItem> tools = {};
  final Set<String> selected = {};
  StreamSubscription<ScanUpdate>? _scanSub;

  // Clean
  bool cleaning = false;
  int cleanTotal = 0;
  final List<CleanResultItem> cleanResults = [];
  int? lastFreed;
  CleanMethod method = CleanMethod.trash;

  // System
  List<Volume> volumes = [];
  List<HistoryEntry> history = [];
  bool fullDiskAccess = rust.hasFullDiskAccess();

  /// What is in the Trash, once it was measured.
  TrashState? trash;
  bool emptyingTrash = false;

  /// Whether the app starts when the user signs in, once that is known.
  bool? startsAtSignIn;

  /// What emptying it did, until the Trash is measured for another reason.
  String? trashNote;

  /// The Disk page. Kept here so its result survives a change of page.
  late final DiskExplorer disk = DiskExplorer(
    onRemoved: () {
      refreshVolumes();
      refreshHistory();
    },
  );

  Timer? _notifyTimer;

  void _notifySoon() {
    _notifyTimer ??= Timer(const Duration(milliseconds: 100), () {
      _notifyTimer = null;
      notifyListeners();
    });
  }

  void go(AppPage p) {
    page = p;
    if (p == AppPage.settings) refreshSignIn();
    if (p == AppPage.systemJunk && !emptyingTrash) {
      trashNote = null;
      refreshTrash();
    }
    notifyListeners();
  }

  // ---------- derived ----------

  bool get busy => scanning || cleaning || emptyingTrash;

  bool get hasResults => summary != null || candidates.isNotEmpty;

  static bool preselect(CandidateItem c) =>
      suggested(c) && c.risk == RiskLevel.safe && c.command == null;

  /// Whether to count an item and offer it in bulk. Projects changed lately
  /// are left out: they can only be picked one by one.
  static bool suggested(CandidateItem c) => c.blocked == null && !c.recent;

  Iterable<CandidateItem> get _suggested => candidates.values.where(suggested);

  int recoverable(RiskLevel max) => _suggested
      .where((c) => c.risk.index <= max.index && c.command == null)
      .fold(0, (a, c) => a + c.reclaimableBytes);

  int get selectedBytes => selected
      .map((p) => candidates[p])
      .whereType<CandidateItem>()
      .fold(0, (a, c) => a + c.reclaimableBytes);

  List<CandidateItem> get selectedItems {
    final l = selected
        .map((p) => candidates[p])
        .whereType<CandidateItem>()
        .toList();
    l.sort((a, b) => b.reclaimableBytes.compareTo(a.reclaimableBytes));
    return l;
  }

  /// Developer caches, without the AI tool caches.
  List<CandidateItem> get caches {
    final l = candidates.values
        .where((c) => c.kind == ItemKind.globalCache && c.tool == null)
        .toList();
    l.sort((a, b) => b.reclaimableBytes.compareTo(a.reclaimableBytes));
    return l;
  }

  /// Installer files, largest first.
  List<CandidateItem> get installers =>
      candidates.values.where((c) => c.kind == ItemKind.installer).toList()
        ..sort((a, b) => b.reclaimableBytes.compareTo(a.reclaimableBytes));

  /// What browsers, other apps and the system leave behind, largest first.
  List<CandidateItem> get systemJunk =>
      candidates.values.where((c) => c.kind == ItemKind.systemJunk).toList()
        ..sort((a, b) => b.reclaimableBytes.compareTo(a.reclaimableBytes));

  /// Every AI tool cache, largest first.
  List<CandidateItem> get aiCaches {
    final l = candidates.values.where((c) => c.tool != null).toList();
    l.sort((a, b) => b.reclaimableBytes.compareTo(a.reclaimableBytes));
    return l;
  }

  /// Caches of one AI tool, largest first.
  List<CandidateItem> aiCachesOf(String toolId) =>
      aiCaches.where((c) => c.tool == toolId).toList();

  /// AI tools found by the last scan, by disk used, largest first.
  List<ToolUsageItem> get aiTools =>
      tools.values.toList()
        ..sort((a, b) => b.physicalBytes.compareTo(a.physicalBytes));

  /// The breakdown bucket an item counts in.
  static String _bucket(CandidateItem c) => c.kind == ItemKind.installer
      ? 'Installers'
      : c.kind == ItemKind.systemJunk
      ? 'System junk'
      : c.tool != null
      ? 'AI tools'
      : c.kind == ItemKind.globalCache
      ? 'Developer caches'
      : c.ecosystem;

  /// Artifacts grouped by project root, projects sorted by total size.
  List<MapEntry<String, List<CandidateItem>>> get artifactsByProject {
    final m = <String, List<CandidateItem>>{};
    for (final c in candidates.values) {
      if (c.kind != ItemKind.projectArtifact || c.projectRoot == null) continue;
      m.putIfAbsent(c.projectRoot!, () => []).add(c);
    }
    for (final l in m.values) {
      l.sort((a, b) => b.reclaimableBytes.compareTo(a.reclaimableBytes));
    }
    int total(List<CandidateItem> l) => totalBytes(l);
    return m.entries.toList()
      ..sort((a, b) => total(b.value).compareTo(total(a.value)));
  }

  /// The size of [items]. What is only shown does not count next to others, as
  /// it can hold some of them.
  static int totalBytes(List<CandidateItem> items) {
    final own = items.where((c) => !c.reportOnly).toList();
    return (own.isEmpty ? items : own).fold(
      0,
      (a, c) => a + c.reclaimableBytes,
    );
  }

  /// Suggested bytes per ecosystem (artifacts) plus one "caches" bucket.
  Map<String, int> get breakdown {
    final m = <String, int>{};
    for (final c in _suggested) {
      if (c.command != null) continue;
      final key = _bucket(c);
      m[key] = (m[key] ?? 0) + c.reclaimableBytes;
    }
    return Map.fromEntries(
      m.entries.toList()..sort((a, b) => b.value.compareTo(a.value)),
    );
  }

  /// Suggested bytes at exactly [risk] (tool-command items excluded).
  int bytesAt(RiskLevel risk) => _suggested
      .where((c) => c.risk == risk && c.command == null)
      .fold(0, (a, c) => a + c.reclaimableBytes);

  /// Bytes in projects changed lately, which the user can still pick.
  int get recentBytes => candidates.values
      .where((c) => c.recent && c.blocked == null)
      .fold(0, (a, c) => a + c.reclaimableBytes);

  /// Bytes the safety checks kept (git-tracked, in use, guarded).
  int get keptBytes => candidates.values
      .where((c) => c.blocked != null && !c.reportOnly)
      .fold(0, (a, c) => a + c.reclaimableBytes);

  /// Item count per [breakdown] key.
  Map<String, int> get breakdownCounts {
    final m = <String, int>{};
    for (final c in _suggested) {
      if (c.command != null) continue;
      final key = _bucket(c);
      m[key] = (m[key] ?? 0) + 1;
    }
    return m;
  }

  /// Bytes freed by every cleanup in [history].
  int get freedTotal => history
      .where(
        (h) => const ['trashed', 'deleted', 'command_ran'].contains(h.status),
      )
      .fold(0, (a, h) => a + h.bytes);

  // ---------- selection ----------

  void toggle(String path) {
    final c = candidates[path];
    if (c == null || c.blocked != null) return;
    selected.contains(path) ? selected.remove(path) : selected.add(path);
    notifyListeners();
  }

  void setSelected(Iterable<CandidateItem> items, bool value) {
    for (final c in items) {
      if (c.blocked != null) continue;
      value ? selected.add(c.path) : selected.remove(c.path);
    }
    notifyListeners();
  }

  void selectUpTo(RiskLevel max) {
    selected
      ..clear()
      ..addAll(
        _suggested
            .where((c) => c.risk.index <= max.index && c.command == null)
            .map((c) => c.path),
      );
    notifyListeners();
  }

  // ---------- scan ----------

  void startScan() {
    _scanSub?.cancel();
    projects.clear();
    candidates.clear();
    tools.clear();
    selected.clear();
    cleanResults.clear();
    lastFreed = null;
    summary = null;
    error = null;
    dirsScanned = 0;
    currentPath = '';
    scanning = true;
    configProblem = rust.configProblem();
    fullDiskAccess = rust.hasFullDiskAccess();
    notifyListeners();

    _scanSub = rust
        .startScan(options: options)
        .listen(
          (u) {
            switch (u) {
              case ScanUpdate_Progress(:final dirsScanned, :final current):
                this.dirsScanned = dirsScanned;
                currentPath = current;
              case ScanUpdate_Project(:final field0):
                projects[field0.root] = field0;
              case ScanUpdate_Candidate(:final field0):
                candidates[field0.path] = field0;
                if (preselect(field0)) selected.add(field0.path);
              case ScanUpdate_Tool(:final field0):
                tools[field0.id] = field0;
              case ScanUpdate_Done(:final field0):
                summary = field0;
                dirsScanned = field0.dirsScanned;
                scanning = false;
                if (!field0.cancelled) {
                  _noteScan(DateTime.now().millisecondsSinceEpoch ~/ 1000);
                }
                refreshVolumes();
            }
            _notifySoon();
          },
          onError: (Object e) {
            error = errorText(e);
            scanning = false;
            notifyListeners();
          },
          onDone: () {
            scanning = false;
            notifyListeners();
          },
        );
  }

  void _noteScan(int at) {
    final scan = LastScan(at: at, bytes: recoverable(RiskLevel.safe));
    lastScan = scan;
    try {
      rust.saveLastScan(scan: scan);
    } catch (_) {
      // Only the icon's text and the next scan by itself depend on it.
    }
  }

  void cancelScan() => rust.cancelScan();

  // ---------- clean ----------

  void setMethod(CleanMethod m) {
    method = m;
    notifyListeners();
  }

  void clean() {
    if (cleaning || selected.isEmpty) return;
    cleaning = true;
    cleanResults.clear();
    lastFreed = null;
    cleanTotal = selected.length;
    notifyListeners();

    // Selecting an item that runs a tool command is the consent to run it.
    rust
        .clean(paths: selected.toList(), method: method, allowCommands: true)
        .listen(
          (u) {
            switch (u) {
              case CleanUpdate_Started(:final total):
                cleanTotal = total;
              case CleanUpdate_Item(:final item):
                cleanResults.add(item);
                if (const [
                  CleanStatus.trashed,
                  CleanStatus.deleted,
                  CleanStatus.commandRan,
                ].contains(item.status)) {
                  candidates.remove(item.path);
                  selected.remove(item.path);
                }
              case CleanUpdate_Done(:final freedBytes):
                lastFreed = freedBytes;
                cleaning = false;
                // What was cleaned is not there to be cleaned any more.
                if (lastScan case final l?) _noteScan(l.at);
                refreshVolumes();
                refreshHistory();
            }
            _notifySoon();
          },
          onError: (Object e) {
            error = errorText(e);
            cleaning = false;
            notifyListeners();
          },
          onDone: () {
            cleaning = false;
            notifyListeners();
          },
        );
  }

  /// Running apps to close before the selected items can be cleaned.
  Future<List<String>> appsToQuit() =>
      rust.appsToQuit(paths: selected.toList());

  void cancelClean() => rust.cancelClean();

  // ---------- system ----------

  Future<void> refreshVolumes() async {
    volumes = await rust.volumes();
    notifyListeners();
  }

  Future<void> refreshHistory() async {
    history = await rust.history(limit: 500);
    notifyListeners();
  }

  Future<void> refreshTrash() async {
    trash = await rust.trashState();
    notifyListeners();
  }

  /// Remove everything in the Trash for good. Ask the user first.
  Future<void> emptyTrash() async {
    if (emptyingTrash || cleaning) return;
    emptyingTrash = true;
    trashNote = null;
    notifyListeners();
    try {
      final done = await rust.emptyTrash();
      trashNote = done.problem == null
          ? 'Freed ${formatBytes(done.bytes)}.'
          : 'Freed ${formatBytes(done.bytes)}. ${formatCount(done.left)} '
                'items are still there: ${done.problem}';
    } catch (e) {
      error = errorText(e);
    }
    emptyingTrash = false;
    await refreshTrash();
    refreshVolumes();
    refreshHistory();
  }

  void dismissError() {
    error = null;
    notifyListeners();
  }

  Future<void> refreshSignIn() async {
    try {
      startsAtSignIn = await rust.startsAtSignIn();
    } catch (_) {
      startsAtSignIn = null;
    }
    notifyListeners();
  }

  Future<void> startAtSignIn(bool on) async {
    try {
      await rust.startAtSignIn(enabled: on);
    } catch (e) {
      error = errorText(e);
    }
    await refreshSignIn();
  }

  /// Without this the app has no reason to start at sign-in either.
  Future<void> keepRunning(bool on) async {
    updateOptions((o) => o.copyWith(keepRunning: on));
    if (!on && startsAtSignIn == true) await startAtSignIn(false);
  }

  void recheckFullDiskAccess() {
    fullDiskAccess = rust.hasFullDiskAccess();
    notifyListeners();
  }

  /// Change the settings and save them.
  void updateOptions(ScanOptions Function(ScanOptions o) f) {
    options = f(options);
    try {
      rust.saveSettings(options: options);
    } catch (e) {
      error = 'Your change was not saved. ${errorText(e)}';
    }
    notifyListeners();
  }

  /// Look at the settings and rules files again after the user fixed them.
  void recheckConfig() {
    final broken = configProblem != null;
    configProblem = rust.configProblem();
    if (broken && configProblem == null) {
      options = rust.loadSettings(file: settingsFile);
      error = null;
    }
    notifyListeners();
  }

  @override
  void dispose() {
    _scanSub?.cancel();
    _notifyTimer?.cancel();
    disk.dispose();
    super.dispose();
  }
}

/// The message of an error from the engine, without its type and backtrace.
String errorText(Object e) =>
    (e is AnyhowException ? e.message : e.toString()).split('\n').first;

extension ScanOptionsCopy on ScanOptions {
  ScanOptions copyWith({
    List<String>? roots,
    List<String>? excludes,
    List<String>? protectedFolders,
    int? minAgeDays,
    bool? includeProjects,
    bool? includeCaches,
    bool? includeSystem,
    bool? includeInstallers,
    bool? checkGit,
    bool? keepRunning,
    ScanEvery? scanEvery,
  }) => ScanOptions(
    roots: roots ?? this.roots,
    excludes: excludes ?? this.excludes,
    protectedFolders: protectedFolders ?? this.protectedFolders,
    minAgeDays: minAgeDays ?? this.minAgeDays,
    includeProjects: includeProjects ?? this.includeProjects,
    includeCaches: includeCaches ?? this.includeCaches,
    includeSystem: includeSystem ?? this.includeSystem,
    includeInstallers: includeInstallers ?? this.includeInstallers,
    checkGit: checkGit ?? this.checkGit,
    keepRunning: keepRunning ?? this.keepRunning,
    scanEvery: scanEvery ?? this.scanEvery,
  );
}
