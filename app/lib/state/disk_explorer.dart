import 'dart:async';

import 'package:flutter/foundation.dart';

import '../src/rust/api/engine.dart' as rust;
import '../src/rust/api/engine.dart'
    show CleanResultItem, CleanStatus, DiskFolder, DiskItem, DiskProgress;
import 'app_state.dart' show errorText;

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

  /// Shows the largest files of [root] instead of [folder].
  bool showLargest = false;
  List<DiskItem> largest = [];
  final Set<String> selected = {};

  /// Being moved to the Trash.
  bool removing = false;
  String? error;

  StreamSubscription<DiskProgress>? _sub;
  bool _disposed = false;

  List<DiskItem> get items => showLargest ? largest : folder?.items ?? const [];

  List<DiskItem> get selectedItems =>
      items.where((i) => selected.contains(i.path)).toList();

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
              showLargest = false;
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
    showLargest = false;
    // Selecting in one place and removing in another is easy to get wrong.
    selected.clear();
  });

  Future<void> openLargest() => _guarded(() async {
    largest = await rust.largestFiles(limit: 100);
    showLargest = true;
    selected.clear();
  });

  void toggle(DiskItem item) {
    if (item.locked != null || removing) return;
    if (!selected.remove(item.path)) selected.add(item.path);
    _changed();
  }

  /// Move the selected items to the Trash. Returns those that stayed.
  Future<List<CleanResultItem>> trashSelected() async {
    if (removing || selected.isEmpty) return const [];
    removing = true;
    _changed();
    var kept = const <CleanResultItem>[];
    await _guarded(() async {
      final results = await rust.trashDiskItems(paths: selected.toList());
      kept = results.where((r) => r.status != CleanStatus.trashed).toList();
      onRemoved();
      final largestShown = showLargest;
      if (folder case final f?) await open(f.path);
      if (largestShown) await openLargest();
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
    _sub?.cancel();
    super.dispose();
  }
}
