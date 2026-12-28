import 'package:material_ui/material_ui.dart';

import '../theme/onyx.dart';
import '../util/format.dart';
import '../util/platform.dart';
import '../widgets/common.dart';

class CachesPage extends StatelessWidget {
  const CachesPage({super.key});

  @override
  Widget build(BuildContext context) {
    final state = AppScope.of(context);
    final items = state.caches;
    final measured = items.where((c) => c.command == null && !c.reportOnly);
    final total = measured.fold<int>(0, (a, c) => a + c.reclaimableBytes);
    final selectedHere = items.where((c) => state.selected.contains(c.path));
    final cleanable = items.where((c) => c.blocked == null).toList();
    final allSelected =
        cleanable.isNotEmpty && selectedHere.length == cleanable.length;

    return Column(
      children: [
        PageHeader(
          title: 'Developer caches',
          subtitle: items.isEmpty
              ? cacheExamples
              : '${items.length} caches · ${formatBytes(total)}',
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
          child: items.isEmpty
              ? EmptyState(
                  icon: Icons.layers_outlined,
                  message: state.scanning ? 'Scanning…' : 'No caches measured',
                  detail: state.scanning ? null : 'A scan measures Xcode DerivedData, Gradle, pub, npm, Cargo and other caches that tools rebuild when needed.',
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
                    if (total > 0) ...[
                      OnyxCard(
                        gradient: Onyx.heroGradient,
                        borderColor: Onyx.gold.withValues(alpha: 0.14),
                        child: Row(
                          children: [
                            Expanded(
                              child: Column(
                                crossAxisAlignment: CrossAxisAlignment.start,
                                children: [
                                  const Text(
                                    'CACHE SPACE',
                                    style: Onyx.eyebrow,
                                  ),
                                  const SizedBox(height: 8),
                                  BigBytes(total, size: 44),
                                  const SizedBox(height: 6),
                                  const Text(
                                    'Tools download or rebuild these when they need them again.',
                                    style: TextStyle(
                                      fontSize: 13,
                                      color: Onyx.textMuted,
                                    ),
                                  ),
                                ],
                              ),
                            ),
                            const IconSquare(Icons.layers_outlined, size: 56),
                          ],
                        ),
                      ),
                      const SizedBox(height: 16),
                    ],
                    CardList(
                      children: [
                        for (final c in items)
                          CandidateTile(item: c, title: titleAmong(c, items)),
                      ],
                    ),
                  ],
                ),
        ),
      ],
    );
  }
}
