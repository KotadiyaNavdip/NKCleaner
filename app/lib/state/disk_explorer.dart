import 'dart:async';

import 'package:flutter/foundation.dart';

import '../src/rust/api/engine.dart' as rust;
import '../src/rust/api/engine.dart'
    show
        CleanResultItem,
        CleanStatus,
        DiskFolder,
        DiskItem,
        DiskProgress,
        DuplicateFile,
        DuplicateGroup,
        DuplicateProgress;
import 'app_state.dart' show errorText;

enum DiskView { folders, largest, duplicates }

/// What the Disk page shows. The measured tree itself stays in the engine.
class DiskExplorer extends ChangeNotifier {
  DiskExplorer({required this.onRemoved});

  /// Called after something was moved to the Trash.
  final VoidCallback onRemoved;

  /// The measured folder. Null before the first result.
  String? root;
  bool measuring = false;
  int files = 0;
  int bytes = 0;

  /// The open folder.
  DiskFolder? folder;

  DiskView view = DiskView.folders;

  /// Shows [folder] as areas instead of a list.
  bool asMap = false;

  /// The largest files of [root], not changed for [olderThanDays] (0: all).
  List<DiskItem> largest = [];
  int olderThanDays = 0;

  /// Files of [root] with the same contents. Null before the first search.
  List<DuplicateGroup>? duplicates;
  bool comparing = false;
  int compared = 0;
  int compareTotal = 0;

  /// Paths selected in the open [view].
  final Set<String> selected = {};

  /// Being moved to the Trash.
  bool removing = false;
  String? error;

  StreamSubscription<DiskProgress>? _sub;
  StreamSubscription<DuplicateProgress>? _compareSub;
  bool _disposed = false;

  List<DiskItem> get items => switch (view) {
    DiskView.folders => folder?.items ?? const [],
    DiskView.largest => largest,
    DiskView.duplicates => const [],
  };

  /// What is selected, with the space it frees.
  List<({String path, int bytes})> get selectedItems => [
    for (final i in items)
      if (selected.contains(i.path)) (path: i.path, bytes: i.bytes),
    if (view == DiskView.duplicates)
      for (final g in duplicates ?? const <DuplicateGroup>[])
        for (final c in g.copies)
          if (selected.contains(c.path)) (path: c.path, bytes: c.frees),
  ];

  void measure(String path) {
    _sub?.cancel();
    error = null;
    files = bytes = 0;
    measuring = true;
    _changed();
    _sub = rust
        .measureDisk(root: path)
        .listen(
          (p) {
            files = p.files;
            bytes = p.bytes;
            if (p.root case final done?) {
              root = done;
              duplicates = null;
              open(done);
            }
            _changed();
          },
          onError: (Object e) {
            error = errorText(e);
            measuring = false;
            _changed();
          },
          onDone: () {
            measuring = false;
            _changed();
          },
        );
  }

  void cancel() => rust.cancelMeasure();

  Future<void> open(String path) => _guarded(() async {
    folder = await rust.diskFolder(path: path) ?? folder;
    view = DiskView.folders;
    // Selecting in one place and removing in another is easy to get wrong.
    selected.clear();
  });

  Future<void> openLargest({int? olderThan}) => _guarded(() async {
    final days = olderThan ?? olderThanDays;
    largest = await rust.largestFiles(
      limit: 100,
      olderThanDays: days == 0 ? null : days,
    );
    olderThanDays = days;
    view = DiskView.largest;
    selected.clear();
  });

  Future<void> openDuplicates() => _guarded(() async {
    // Some may have been removed in another view.
    if (duplicates != null) duplicates = await rust.duplicateGroups();
    view = DiskView.duplicates;
    selected.clear();
  });

  void showMap(bool map) {
    asMap = map;
    _changed();
  }

  void findDuplicates() {
    _compareSub?.cancel();
    error = null;
    compared = compareTotal = 0;
    comparing = true;
    _changed();
    _compareSub = rust.findDuplicates().listen(
      (p) async {
        if (!p.finished) {
          compared = p.done;
          compareTotal = p.total;
          _changed();
          return;
        }
        await _guarded(() async => duplicates = await rust.duplicateGroups());
      },
      onError: (Object e) {
        error = errorText(e);
        comparing = false;
        _changed();
      },
      onDone: () {
        comparing = false;
        _changed();
      },
    );
  }

  void cancelCompare() => rust.cancelDuplicates();

  void toggle(DiskItem item) {
    if (item.locked != null || removing) return;
    if (!selected.remove(item.path)) selected.add(item.path);
    _changed();
  }

  /// Is [copy] the only one of [group] that is not selected?
  bool mustStay(DuplicateGroup group, DuplicateFile copy) =>
      !selected.contains(copy.path) &&
      group.copies.every(
        (c) => c.path == copy.path || selected.contains(c.path),
      );

  void toggleCopy(DuplicateGroup group, DuplicateFile copy) {
    if (copy.locked != null || removing || mustStay(group, copy)) return;
    if (!selected.remove(copy.path)) selected.add(copy.path);
    _changed();
  }

  /// Move the selected items to the Trash. Returns those that stayed.
  Future<List<CleanResultItem>> trashSelected() async {
    if (removing || selected.isEmpty) return const [];
    removing = true;
    _changed();
    var kept = const <CleanResultItem>[];
    await _guarded(() async {
      final from = view;
      final paths = selected.toList();
      final results = from == DiskView.duplicates
          ? await rust.trashDuplicates(paths: paths)
          : await rust.trashDiskItems(paths: paths);
      kept = results.where((r) => r.status != CleanStatus.trashed).toList();
      onRemoved();
      if (folder case final f?) await open(f.path);
      if (from == DiskView.largest) await openLargest();
      if (from == DiskView.duplicates) await openDuplicates();
    });
    removing = false;
    _changed();
    return kept;
  }

  Future<void> _guarded(Future<void> Function() run) async {
    try {
      await run();
    } catch (e) {
      error = errorText(e);
    }
    _changed();
  }

  void dismissError() {
    error = null;
    _changed();
  }

  void _changed() {
    if (!_disposed) notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    if (measuring) cancel();
    if (comparing) cancelCompare();
    _sub?.cancel();
    _compareSub?.cancel();
    super.dispose();
  }
}
