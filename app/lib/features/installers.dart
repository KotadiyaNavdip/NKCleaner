import 'package:material_ui/material_ui.dart';

import '../theme/onyx.dart';
import '../util/format.dart';
import '../util/platform.dart';
import '../widgets/common.dart';

/// Installer files the user downloaded. Nothing here is selected by a scan.
class InstallersPage extends StatefulWidget {
  const InstallersPage({super.key});

  @override
  State<InstallersPage> createState() => _InstallersPageState();
}

class _InstallersPageState extends State<InstallersPage> {
  int _minDays = 0;

  @override
  Widget build(BuildContext context) {
    final state = AppScope.of(context);
    final all = state.installers;
    final items = _minDays == 0
        ? all
        : all.where((c) => isOlderThan(c.modified, _minDays)).toList();
    final unread = state.summary?.unreadableDownloads ?? const [];
    final total = items.fold<int>(0, (a, c) => a + c.reclaimableBytes);
    final cleanable = items.where((c) => c.blocked == null).toList();
    final allSelected =
        cleanable.isNotEmpty &&
        cleanable.every((c) => state.selected.contains(c.path));

    return Column(
      children: [
        PageHeader(
          title: 'Installers',
          subtitle: items.isEmpty
              ? 'Setup files and unfinished downloads'
              : '${items.length} files · ${formatBytes(total)}',
          actions: [
            if (cleanable.isNotEmpty)
              OutlinedButton.icon(
                onPressed: () => state.setSelected(cleanable, !allSelected),
                icon: Icon(
                  allSelected ? Icons.remove_done : Icons.done_all,
                  size: 18,
                ),
                label: Text(allSelected ? 'Clear all' : 'Select all'),
              ),
          ],
        ),
        if (unread.isNotEmpty)
          Padding(
            padding: const EdgeInsets.fromLTRB(32, 0, 32, 16),
            child: OnyxCard(
              color: Onyx.coral.withValues(alpha: 0.08),
              borderColor: Onyx.coral.withValues(alpha: 0.3),
              padding: const EdgeInsets.all(16),
              child: Row(
                children: [
                  const Icon(Icons.lock_outline, color: Onyx.coral),
                  const SizedBox(width: 12),
                  Expanded(
                    child: Text(
                      'NKCleaner is not allowed to open '
                      '${unread.map((p) => shortPath(p, state.home)).join(' and ')}, '
                      'so installers there are not listed.'
                      '${isMacOS ? ' Allow it in System Settings > Privacy & Security > Files & Folders, then scan again.' : ''}',
                      style: const TextStyle(color: Onyx.text, height: 1.4),
                    ),
                  ),
                ],
              ),
            ),
          ),
        if (all.isNotEmpty)
          Padding(
            padding: const EdgeInsets.fromLTRB(32, 0, 32, 16),
            child: Row(
              children: [
                for (final (days, label) in const [
                  (0, 'All'),
                  (30, 'Older than 30 days'),
                  (180, 'Older than 6 months'),
                ]) ...[
                  Pill(
                    label: label,
                    selected: _minDays == days,
                    onTap: () => setState(() => _minDays = days),
                  ),
                  const SizedBox(width: 6),
                ],
              ],
            ),
          ),
        Expanded(
          child: all.isNotEmpty && items.isEmpty
              ? const EmptyState(
                  icon: Icons.filter_alt_off_outlined,
                  message: 'Nothing that old',
                )
              : items.isEmpty
              ? EmptyState(
                  icon: Icons.archive_outlined,
                  message: state.scanning
                      ? 'Scanning…'
                      : state.hasResults && unread.isEmpty
                      ? 'No installers found'
                      : state.hasResults
                      ? 'No other installers found'
                      : 'Run a scan first',
                  detail: state.scanning
                      ? null
                      : 'A scan lists files such as .dmg, .pkg, .msi and .deb that '
                            'are left over after you installed an app, and '
                            'downloads that were never finished.',
                  action: state.scanning
                      ? const SizedBox(
                          width: 220,
                          child: LinearProgressIndicator(),
                        )
                      : GoldButton(
                          label: 'Scan',
                          icon: Icons.search,
                          onPressed: state.startScan,
                        ),
                )
              : ListView(
                  padding: const EdgeInsets.fromLTRB(32, 0, 32, 28),
                  children: [
                    const Padding(
                      padding: EdgeInsets.only(bottom: 14),
                      child: Text(
                        'These are your own downloads, so none are selected for '
                        'you. Installed apps keep working without them.',
                        style: TextStyle(fontSize: 13, color: Onyx.textMuted),
                      ),
                    ),
                    CardList(
                      children: [for (final c in items) CandidateTile(item: c)],
                    ),
                  ],
                ),
        ),
      ],
    );
  }
}
