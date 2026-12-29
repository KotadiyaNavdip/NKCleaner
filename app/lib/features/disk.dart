import 'package:file_selector/file_selector.dart';
import 'package:material_ui/material_ui.dart';

import '../src/rust/api/engine.dart';
import '../state/app_state.dart';
import '../state/disk_explorer.dart';
import '../theme/onyx.dart';
import '../util/format.dart';
import '../util/platform.dart';
import '../widgets/common.dart';
import 'disk_map.dart';
import 'duplicates.dart';

/// What takes up space in any folder. These are the user's own files, so
/// nothing is suggested, and they only ever go to the Trash.
class DiskPage extends StatelessWidget {
  const DiskPage({super.key});

  @override
  Widget build(BuildContext context) {
    final state = AppScope.of(context);
    return ListenableBuilder(
      listenable: state.disk,
      builder: (context, _) => _build(context, state, state.disk),
    );
  }

  Widget _build(BuildContext context, AppState state, DiskExplorer disk) {
    final folder = disk.folder;
    return Column(
      children: [
        PageHeader(
          title: 'Disk',
          subtitle: disk.measuring || folder == null
              ? 'See what takes up space, and move it to the $trashName'
              : '${formatBytes(folder.bytes)} · '
                    '${formatCount(folder.files)} files in '
                    '${shortPath(folder.path, state.home)}',
          actions: [
            if (folder != null && !disk.measuring) ...[
              OutlinedButton.icon(
                onPressed: () => _choose(disk),
                icon: const Icon(Icons.folder_open, size: 18),
                label: const Text('Another folder'),
              ),
              OutlinedButton.icon(
                onPressed: disk.removing
                    ? null
                    : () => disk.measure(disk.root!),
                icon: const Icon(Icons.refresh, size: 18),
                label: const Text('Measure again'),
              ),
            ],
          ],
        ),
        if (disk.error case final e?)
          _Notice(e, onClose: disk.dismissError, color: Onyx.coral),
        Expanded(
          child: disk.measuring
              ? EmptyState(
                  icon: Icons.donut_large_outlined,
                  message: 'Measuring…',
                  detail:
                      '${formatCount(disk.files)} files · '
                      '${formatBytes(disk.bytes)}',
                  action: OutlinedButton(
                    onPressed: disk.cancel,
                    child: const Text('Stop'),
                  ),
                )
              : folder == null
              ? _start(state, disk)
              : _browse(context, state, disk, folder),
        ),
        if (disk.selected.isNotEmpty) _selection(context, state, disk),
      ],
    );
  }

  Widget _start(AppState state, DiskExplorer disk) => EmptyState(
    icon: Icons.donut_large_outlined,
    message: 'Choose what to measure',
    detail: 'Measuring changes nothing. A large folder can take a few minutes.',
    action: Wrap(
      spacing: 10,
      runSpacing: 10,
      alignment: WrapAlignment.center,
      children: [
        GoldButton(
          label: 'Home folder',
          icon: Icons.home_outlined,
          onPressed: () => disk.measure(state.home),
        ),
        for (final v in state.volumes)
          OutlinedButton.icon(
            onPressed: () => disk.measure(v.mountPoint),
            icon: const Icon(Icons.storage_outlined, size: 18),
            label: Text(volumeLabel(v.name, v.mountPoint)),
          ),
        OutlinedButton.icon(
          onPressed: () => _choose(disk),
          icon: const Icon(Icons.folder_open, size: 18),
          label: const Text('Another folder'),
        ),
      ],
    ),
  );

  Future<void> _choose(DiskExplorer disk) async {
    final path = await getDirectoryPath();
    if (path != null) disk.measure(path);
  }

  Widget _browse(
    BuildContext context,
    AppState state,
    DiskExplorer disk,
    DiskFolder folder,
  ) {
    final items = disk.items;
    // Bars compare the items with each other, so the largest fills its bar.
    final most = items.fold(1, (a, i) => i.bytes > a ? i.bytes : a);
    final inFolder = disk.view == DiskView.folders;
    final small = inFolder ? folder.smallCount : 0;
    return Column(
      children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(32, 0, 32, 12),
          child: Row(
            children: [
              Expanded(
                child: switch (disk.view) {
                  DiskView.folders => _Breadcrumbs(
                    disk: disk,
                    home: state.home,
                  ),
                  DiskView.largest => const Text(
                    'The 100 largest files, in every folder',
                    style: TextStyle(color: Onyx.textMuted),
                  ),
                  DiskView.duplicates => Text(
                    disk.duplicates == null || disk.comparing
                        ? 'Files with the same contents'
                        : 'Up to ${formatBytes(disk.duplicates!.fold(0, (a, g) => a + g.gain))} to free',
                    style: const TextStyle(color: Onyx.textMuted),
                  ),
                },
              ),
              const SizedBox(width: 12),
              if (inFolder) ...[
                IconButton(
                  tooltip: disk.asMap ? 'Show as list' : 'Show as map',
                  onPressed: () => disk.showMap(!disk.asMap),
                  icon: Icon(
                    disk.asMap ? Icons.view_list_outlined : Icons.grid_view,
                    size: 20,
                  ),
                ),
                const SizedBox(width: 8),
              ],
              SegmentedButton<DiskView>(
                showSelectedIcon: false,
                segments: const [
                  ButtonSegment(
                    value: DiskView.folders,
                    label: Text('Folders'),
                  ),
                  ButtonSegment(
                    value: DiskView.largest,
                    label: Text('Largest files'),
                  ),
                  ButtonSegment(
                    value: DiskView.duplicates,
                    label: Text('Duplicates'),
                  ),
                ],
                selected: {disk.view},
                onSelectionChanged: disk.removing
                    ? null
                    : (v) => switch (v.first) {
                        DiskView.folders => disk.open(folder.path),
                        DiskView.largest => disk.openLargest(),
                        DiskView.duplicates => disk.openDuplicates(),
                      },
              ),
            ],
          ),
        ),
        if (disk.view == DiskView.largest)
          Padding(
            padding: const EdgeInsets.fromLTRB(32, 0, 32, 12),
            child: Row(
              children: [
                for (final (days, label) in const [
                  (0, 'All'),
                  (180, 'Not changed for 6 months'),
                  (365, '1 year'),
                  (730, '2 years'),
                ]) ...[
                  Pill(
                    label: label,
                    selected: disk.olderThanDays == days,
                    onTap: () => disk.openLargest(olderThan: days),
                  ),
                  const SizedBox(width: 6),
                ],
              ],
            ),
          ),
        if (folder.partial && inFolder)
          _Notice(
            'Some folders here could not be measured, so they take up more '
            'than shown.'
            '${isMacOS && !state.fullDiskAccess ? ' Full Disk Access lets NKCleaner measure them.' : ''}',
          ),
        if (disk.view == DiskView.duplicates)
          Expanded(
            child: DuplicatesView(disk: disk, home: state.home),
          )
        else if (inFolder && disk.asMap)
          Expanded(
            child: Padding(
              padding: const EdgeInsets.fromLTRB(32, 0, 32, 24),
              child: DiskMap(disk: disk, folder: folder),
            ),
          )
        else
          Expanded(
            child: Padding(
              padding: const EdgeInsets.fromLTRB(32, 0, 32, 24),
              child: OnyxCard(
                padding: EdgeInsets.zero,
                child: ListView.separated(
                  padding: const EdgeInsets.symmetric(vertical: 6),
                  itemCount:
                      items.length + (small > 0 || items.isEmpty ? 1 : 0),
                  separatorBuilder: (_, _) =>
                      const Divider(indent: 16, endIndent: 16),
                  itemBuilder: (context, i) => i < items.length
                      ? _ItemRow(
                          item: items[i],
                          fraction: items[i].bytes / most,
                          disk: disk,
                          home: state.home,
                        )
                      : Padding(
                          padding: const EdgeInsets.symmetric(
                            horizontal: 20,
                            vertical: 12,
                          ),
                          child: Text(
                            small > 0
                                ? '${formatCount(small)} smaller items · '
                                      '${formatBytes(folder.smallBytes)}'
                                : inFolder || disk.olderThanDays == 0
                                ? 'Nothing here'
                                : 'Nothing that old',
                            style: const TextStyle(color: Onyx.textMuted),
                          ),
                        ),
                ),
              ),
            ),
          ),
      ],
    );
  }

  Widget _selection(BuildContext context, AppState state, DiskExplorer disk) {
    final items = disk.selectedItems;
    final bytes = items.fold<int>(0, (a, i) => a + i.bytes);
    return Container(
      padding: const EdgeInsets.fromLTRB(32, 14, 32, 14),
      decoration: const BoxDecoration(
        color: Onyx.raised,
        border: Border(top: BorderSide(color: Onyx.border)),
      ),
      child: Row(
        children: [
          Expanded(
            child: Text(
              '${_count(items.length)} selected · ${formatBytes(bytes)}',
              style: const TextStyle(
                color: Onyx.text,
                fontFeatures: Onyx.tabular,
              ),
            ),
          ),
          GoldButton(
            label: disk.removing ? 'Moving…' : moveToTrash,
            icon: Icons.delete_outline,
            onPressed: disk.removing
                ? null
                : () => _confirm(context, state, disk, items, bytes),
          ),
        ],
      ),
    );
  }

  Future<void> _confirm(
    BuildContext context,
    AppState state,
    DiskExplorer disk,
    List<({String path, int bytes})> items,
    int bytes,
  ) async {
    final messenger = ScaffoldMessenger.of(context);
    final ok = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        scrollable: true,
        icon: const IconSquare(Icons.delete_outline, size: 52, circle: true),
        title: Text('$moveToTrash?'),
        content: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 440),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(
                '${_count(items.length)} · ${formatBytes(bytes)}',
                style: const TextStyle(fontSize: 15, color: Onyx.gold),
              ),
              const SizedBox(height: 8),
              for (final i in items.take(6))
                Text(
                  shortPath(i.path, state.home),
                  overflow: TextOverflow.ellipsis,
                  style: const TextStyle(color: Onyx.text, height: 1.5),
                ),
              if (items.length > 6)
                Text(
                  'and ${items.length - 6} more',
                  style: const TextStyle(color: Onyx.textMuted),
                ),
              const SizedBox(height: 10),
              Text(
                '${disk.view == DiskView.duplicates ? 'Another copy of each of these files stays. ' : 'These are your own files, and no tool will make them again. '}'
                'You can restore them from the $trashName until you empty it.',
                style: const TextStyle(color: Onyx.textMuted, height: 1.4),
              ),
            ],
          ),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context, false),
            child: const Text('Cancel'),
          ),
          FilledButton(
            onPressed: () => Navigator.pop(context, true),
            child: Text(moveToTrash),
          ),
        ],
      ),
    );
    if (ok != true) return;
    final kept = await disk.trashSelected();
    if (kept.isEmpty) return;
    messenger.showSnackBar(
      SnackBar(
        duration: const Duration(seconds: 8),
        content: Text(
          '${_count(kept.length)} not moved. '
          '${shortPath(kept.first.path, state.home)}: ${kept.first.detail}',
        ),
      ),
    );
  }

  static String _count(int n) => n == 1 ? '1 item' : '${formatCount(n)} items';
}

class _Notice extends StatelessWidget {
  const _Notice(this.text, {this.color = Onyx.amber, this.onClose});
  final String text;
  final Color color;
  final VoidCallback? onClose;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.fromLTRB(32, 0, 32, 12),
    child: Row(
      children: [
        Icon(Icons.info_outline, size: 18, color: color),
        const SizedBox(width: 10),
        Expanded(
          child: Text(
            text,
            style: const TextStyle(fontSize: 13, color: Onyx.text),
          ),
        ),
        if (onClose != null)
          IconButton(
            tooltip: 'Dismiss',
            onPressed: onClose,
            icon: const Icon(Icons.close, size: 18),
          ),
      ],
    ),
  );
}

/// The folders from the measured one down to the open one.
class _Breadcrumbs extends StatelessWidget {
  const _Breadcrumbs({required this.disk, required this.home});
  final DiskExplorer disk;
  final String home;

  @override
  Widget build(BuildContext context) {
    final crumbs = breadcrumbs(disk.root!, disk.folder!.path);
    return Align(
      alignment: Alignment.centerLeft,
      child: SingleChildScrollView(
        scrollDirection: Axis.horizontal,
        // Keep the open folder in view.
        reverse: true,
        child: Row(
          children: [
            for (final (i, path) in crumbs.indexed) ...[
              if (i > 0)
                const Icon(
                  Icons.chevron_right,
                  size: 16,
                  color: Onyx.textFaint,
                ),
              TextButton(
                onPressed: i == crumbs.length - 1
                    ? null
                    : () => disk.open(path),
                child: Text(
                  path == home
                      ? 'Home folder'
                      : i == 0
                      ? path
                      : baseName(path),
                  style: TextStyle(
                    color: i == crumbs.length - 1 ? Onyx.text : Onyx.textMuted,
                  ),
                ),
              ),
            ],
          ],
        ),
      ),
    );
  }
}

class _ItemRow extends StatelessWidget {
  const _ItemRow({
    required this.item,
    required this.fraction,
    required this.disk,
    required this.home,
  });
  final DiskItem item;
  final double fraction;
  final DiskExplorer disk;
  final String home;

  @override
  Widget build(BuildContext context) {
    final opens = item.kind == DiskKind.folder && item.measured;
    final note = [
      if (disk.view == DiskView.largest) shortPath(parentPath(item.path), home),
      if (!item.measured)
        'Not measured'
      else if (item.kind != DiskKind.file)
        '${formatCount(item.files)} files'
            '${item.partial ? ', some not measured' : ''}'
      else if (item.modified case final m?)
        'Changed ${formatAge(m)}',
    ].join(' · ');
    return InkWell(
      onTap: opens ? () => disk.open(item.path) : () => disk.toggle(item),
      child: Padding(
        padding: const EdgeInsets.fromLTRB(10, 8, 10, 8),
        child: Row(
          children: [
            SizedBox(
              width: 40,
              child: item.locked == null
                  ? Checkbox(
                      value: disk.selected.contains(item.path),
                      onChanged: (_) => disk.toggle(item),
                    )
                  : Tooltip(
                      message: 'Can only be viewed: ${item.locked}',
                      child: const Icon(
                        Icons.lock_outline,
                        size: 17,
                        color: Onyx.textFaint,
                      ),
                    ),
            ),
            const SizedBox(width: 6),
            Icon(
              switch (item.kind) {
                DiskKind.folder => Icons.folder_outlined,
                DiskKind.package => Icons.widgets_outlined,
                DiskKind.file => Icons.insert_drive_file_outlined,
              },
              size: 20,
              color: Onyx.textMuted,
            ),
            const SizedBox(width: 12),
            Expanded(
              flex: 3,
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    baseName(item.path),
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(color: Onyx.text),
                  ),
                  const SizedBox(height: 2),
                  Text(
                    note,
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(fontSize: 12, color: Onyx.textMuted),
                  ),
                ],
              ),
            ),
            const SizedBox(width: 16),
            Expanded(flex: 2, child: UsageBar(fraction: fraction)),
            SizedBox(
              width: 92,
              child: Text(
                item.measured ? formatBytes(item.bytes) : '?',
                textAlign: TextAlign.right,
                style: const TextStyle(
                  color: Onyx.text,
                  fontFeatures: Onyx.tabular,
                ),
              ),
            ),
            const SizedBox(width: 6),
            IconButton(
              tooltip: revealLabel,
              onPressed: () => revealPath(path: item.path),
              icon: const Icon(Icons.open_in_new, size: 17),
              color: Onyx.textMuted,
            ),
            SizedBox(
              width: 20,
              child: opens
                  ? const Icon(
                      Icons.chevron_right,
                      size: 20,
                      color: Onyx.textFaint,
                    )
                  : null,
            ),
          ],
        ),
      ),
    );
  }
}
