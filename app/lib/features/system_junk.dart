import 'package:material_ui/material_ui.dart';

import '../src/rust/api/engine.dart' show openFullDiskAccessSettings;
import '../state/app_state.dart';
import '../theme/onyx.dart';
import '../util/format.dart';
import '../util/platform.dart';
import '../widgets/common.dart';

/// What browsers, other apps and the system leave behind, and the Trash.
class SystemJunkPage extends StatelessWidget {
  const SystemJunkPage({super.key});

  /// The first part of a rule id, and the title of its section.
  static const _sections = [
    ('browser', 'Browsers'),
    ('app', 'Apps'),
    ('system', 'Logs and temporary files'),
    ('storage', 'Large items to clean up yourself'),
  ];

  @override
  Widget build(BuildContext context) {
    final state = AppScope.of(context);
    final items = state.systemJunk;
    final own = items.where((c) => !c.reportOnly).toList();
    final total = own.fold<int>(0, (a, c) => a + c.reclaimableBytes);
    final cleanable = items.where((c) => c.blocked == null).toList();
    final allSelected =
        cleanable.isNotEmpty &&
        cleanable.every((c) => state.selected.contains(c.path));
    final known = {for (final (id, _) in _sections) id};

    return Column(
      children: [
        PageHeader(
          title: 'System junk',
          subtitle: items.isEmpty
              ? 'Browser and app caches, old logs and the $trashName'
              : '${own.length} items · ${formatBytes(total)}',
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
        Expanded(
          child: ListView(
            padding: const EdgeInsets.fromLTRB(32, 0, 32, 28),
            children: [
              const _TrashCard(),
              const SizedBox(height: 16),
              if (items.isEmpty)
                SizedBox(
                  height: 320,
                  child: EmptyState(
                    icon: Icons.cleaning_services_outlined,
                    message: state.scanning
                        ? 'Scanning…'
                        : state.hasResults
                        ? 'No system junk found'
                        : 'Run a scan first',
                    detail: state.scanning
                        ? null
                        : 'A scan measures what browsers and other apps keep '
                              'to start faster. Passwords, history, cookies '
                              'and open tabs are never touched.',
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
                  ),
                )
              else ...[
                const Padding(
                  padding: EdgeInsets.only(bottom: 6),
                  child: Text(
                    'Close an app before you clean its cache. Passwords, '
                    'history, cookies and open tabs are never touched.',
                    style: TextStyle(fontSize: 13, color: Onyx.textMuted),
                  ),
                ),
                for (final (id, title) in [..._sections, ('', 'Other')])
                  if (items
                          .where(
                            (c) => id.isEmpty
                                ? !known.contains(c.ecosystem)
                                : c.ecosystem == id,
                          )
                          .toList()
                      case final group when group.isNotEmpty) ...[
                    SectionHeader(title, count: group.length),
                    CardList(
                      children: [
                        for (final c in group)
                          CandidateTile(item: c, title: titleAmong(c, group)),
                      ],
                    ),
                    const SizedBox(height: 14),
                  ],
              ],
            ],
          ),
        ),
      ],
    );
  }
}

/// The Trash itself. Emptying it is a question of its own and never part of a
/// cleanup.
class _TrashCard extends StatelessWidget {
  const _TrashCard();

  Future<void> _ask(BuildContext context, AppState state) async {
    final trash = state.trash;
    if (trash == null) return;
    final ok = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        icon: const IconSquare(
          Icons.delete_forever_outlined,
          size: 52,
          circle: true,
          color: Onyx.coral,
        ),
        title: Text('Empty the $trashName?'),
        content: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 420),
          child: Text(
            '${_items(trash.items)} · ${formatBytes(trash.bytes)}\n\n'
            'This removes everything in it for good, also what you put there '
            'yourself. You cannot restore anything after that.',
            style: const TextStyle(color: Onyx.text, height: 1.4),
          ),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context, false),
            child: const Text('Cancel'),
          ),
          FilledButton(
            style: FilledButton.styleFrom(
              backgroundColor: Onyx.coral,
              foregroundColor: Colors.white,
            ),
            onPressed: () => Navigator.pop(context, true),
            child: const Text('Remove for good'),
          ),
        ],
      ),
    );
    if (ok == true) await state.emptyTrash();
  }

  static String _items(int n) => n == 1 ? '1 item' : '${formatCount(n)} items';

  @override
  Widget build(BuildContext context) {
    final state = AppScope.of(context);
    final trash = state.trash;
    final problem = trash?.problem;
    final note = state.emptyingTrash
        ? 'Emptying…'
        : problem ??
              state.trashNote ??
              (trash == null
                  ? 'Measuring…'
                  : trash.items == 0
                  ? 'Empty'
                  : '${_items(trash.items)}. The space is free once you empty it.');
    return OnyxCard(
      child: Row(
        children: [
          const IconSquare(Icons.delete_outline, size: 46),
          const SizedBox(width: 16),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  trash == null || problem != null
                      ? trashName
                      : '$trashName · ${formatBytes(trash.bytes)}',
                  style: const TextStyle(
                    fontSize: 15.5,
                    fontWeight: FontWeight.w600,
                    color: Onyx.text,
                  ),
                ),
                const SizedBox(height: 3),
                Text(
                  note,
                  style: const TextStyle(
                    fontSize: 13,
                    color: Onyx.textMuted,
                    height: 1.35,
                  ),
                ),
              ],
            ),
          ),
          const SizedBox(width: 16),
          if (problem != null && isMacOS)
            const OutlinedButton(
              onPressed: openFullDiskAccessSettings,
              child: Text('Allow access'),
            )
          else if (trash != null && trash.items > 0)
            OutlinedButton.icon(
              onPressed: state.emptyingTrash || state.cleaning
                  ? null
                  : () => _ask(context, state),
              icon: const Icon(Icons.delete_forever_outlined, size: 18),
              label: Text('Empty $trashName'),
            ),
        ],
      ),
    );
  }
}
