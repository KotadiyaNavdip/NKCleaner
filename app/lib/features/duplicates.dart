import 'package:material_ui/material_ui.dart';

import '../src/rust/api/engine.dart';
import '../state/disk_explorer.dart';
import '../theme/onyx.dart';
import '../util/format.dart';
import '../util/platform.dart';
import '../widgets/common.dart';

/// Files with the same contents in the measured folder. Nothing is selected
/// for the user, and one copy of each file always stays.
class DuplicatesView extends StatelessWidget {
  const DuplicatesView({super.key, required this.disk, required this.home});
  final DiskExplorer disk;
  final String home;

  static const _leftOut =
      'Files in projects, hidden folders and app data are left out, and so are '
      'files under 1\u00a0MB.';

  @override
  Widget build(BuildContext context) {
    if (disk.comparing) {
      final known = disk.compareTotal > 0;
      return EmptyState(
        icon: Icons.file_copy_outlined,
        message: 'Comparing files…',
        detail: known
            ? '${formatBytes(disk.compared)} of '
                  '${formatBytes(disk.compareTotal)}'
            : 'Looking for files of the same size',
        action: Column(
          children: [
            SizedBox(
              width: 260,
              child: LinearProgressIndicator(
                value: known ? disk.compared / disk.compareTotal : null,
              ),
            ),
            const SizedBox(height: 18),
            OutlinedButton(
              onPressed: disk.cancelCompare,
              child: const Text('Stop'),
            ),
          ],
        ),
      );
    }
    final groups = disk.duplicates;
    if (groups == null) {
      return EmptyState(
        icon: Icons.file_copy_outlined,
        message: 'Find files you have more than once',
        detail:
            'Reads files of the same size to compare them, which can take a few '
            'minutes. Nothing is changed. $_leftOut',
        action: GoldButton(
          label: 'Find duplicates',
          icon: Icons.search,
          onPressed: disk.findDuplicates,
        ),
      );
    }
    if (groups.isEmpty) {
      return const EmptyState(
        icon: Icons.check_circle_outline,
        message: 'No duplicates found',
        detail: _leftOut,
      );
    }
    return ListView.builder(
      padding: const EdgeInsets.fromLTRB(32, 0, 32, 24),
      itemCount: groups.length + 1,
      itemBuilder: (context, i) => i == 0
          ? const Padding(
              padding: EdgeInsets.only(bottom: 14),
              child: Text(
                'Select the copies you do not need. One copy of each file always '
                'stays. $_leftOut',
                style: TextStyle(fontSize: 13, color: Onyx.textMuted),
              ),
            )
          : Padding(
              padding: const EdgeInsets.only(bottom: 14),
              child: _group(groups[i - 1]),
            ),
    );
  }

  Widget _group(DuplicateGroup group) => OnyxCard(
    padding: const EdgeInsets.fromLTRB(10, 14, 10, 8),
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(8, 0, 8, 6),
          child: Row(
            children: [
              Expanded(
                child: Text(
                  '${group.copies.length} copies · '
                  '${formatBytes(group.size)} each',
                  style: const TextStyle(
                    color: Onyx.text,
                    fontWeight: FontWeight.w600,
                    fontFeatures: Onyx.tabular,
                  ),
                ),
              ),
              Text(
                'Up to ${formatBytes(group.gain)} to free',
                style: const TextStyle(
                  color: Onyx.gold,
                  fontFeatures: Onyx.tabular,
                ),
              ),
            ],
          ),
        ),
        for (final c in group.copies) _copy(group, c),
      ],
    ),
  );

  Widget _copy(DuplicateGroup group, DuplicateFile copy) {
    final why = copy.locked != null
        ? 'Can only be viewed: ${copy.locked}'
        : disk.mustStay(group, copy)
        ? 'One copy always stays'
        : null;
    return InkWell(
      onTap: why == null ? () => disk.toggleCopy(group, copy) : null,
      borderRadius: BorderRadius.circular(8),
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: 4),
        child: Row(
          children: [
            SizedBox(
              width: 40,
              child: why == null
                  ? Checkbox(
                      value: disk.selected.contains(copy.path),
                      onChanged: (_) => disk.toggleCopy(group, copy),
                    )
                  : Tooltip(
                      message: why,
                      child: const Padding(
                        padding: EdgeInsets.symmetric(vertical: 7),
                        child: Icon(
                          Icons.lock_outline,
                          size: 17,
                          color: Onyx.textFaint,
                        ),
                      ),
                    ),
            ),
            const SizedBox(width: 6),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    baseName(copy.path),
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(color: Onyx.text),
                  ),
                  const SizedBox(height: 2),
                  Text(
                    [
                      shortPath(parentPath(copy.path), home),
                      if (copy.modified case final m?)
                        'Changed ${formatAge(m)}',
                      if (copy.frees < group.size ~/ 2)
                        'Frees only ${formatBytes(copy.frees)}',
                    ].join(' · '),
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(fontSize: 12, color: Onyx.textMuted),
                  ),
                ],
              ),
            ),
            IconButton(
              tooltip: revealLabel,
              onPressed: () => revealPath(path: copy.path),
              icon: const Icon(Icons.open_in_new, size: 17),
              color: Onyx.textMuted,
            ),
          ],
        ),
      ),
    );
  }
}
