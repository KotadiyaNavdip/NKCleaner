import 'package:material_ui/material_ui.dart';

import '../theme/onyx.dart';
import '../util/format.dart';
import '../widgets/common.dart';

class HistoryPage extends StatelessWidget {
  const HistoryPage({super.key});

  @override
  Widget build(BuildContext context) {
    final state = AppScope.of(context);
    final freed = state.freedTotal;
    final cleanups = state.history
        .where(
          (h) => const ['trashed', 'deleted', 'command_ran'].contains(h.status),
        )
        .length;
    return Column(
      children: [
        PageHeader(
          title: 'History',
          subtitle: 'Every cleanup, newest first',
          actions: [
            IconButton(
              tooltip: 'Refresh',
              onPressed: state.refreshHistory,
              icon: const Icon(Icons.refresh),
            ),
          ],
        ),
        Expanded(
          child: state.history.isEmpty
              ? const EmptyState(
                  icon: Icons.history,
                  message: 'No cleanups yet',
                  detail: 'Each item you clean is recorded here with its size and what happened to it.',
                )
              : ListView(
                  padding: const EdgeInsets.fromLTRB(32, 0, 32, 28),
                  children: [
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
                                  'FREED IN TOTAL',
                                  style: Onyx.eyebrow,
                                ),
                                const SizedBox(height: 8),
                                BigBytes(freed, size: 44),
                              ],
                            ),
                          ),
                          SizedBox(
                            width: 150,
                            child: StatTile(
                              value: formatCount(cleanups),
                              label: 'Items cleaned',
                            ),
                          ),
                        ],
                      ),
                    ),
                    const SizedBox(height: 16),
                    CardList(
                      children: [
                        for (final h in state.history)
                          Builder(
                            builder: (context) {
                              final (icon, color, verb) = historyStyle(
                                h.status,
                              );
                              final bad = h.status == 'failed';
                              return ListTile(
                                leading: IconSquare(
                                  icon,
                                  size: 38,
                                  circle: true,
                                  color: color,
                                ),
                                title: Text(
                                  shortPath(h.path, state.home),
                                  overflow: TextOverflow.ellipsis,
                                  style: const TextStyle(
                                    fontWeight: FontWeight.w500,
                                    fontSize: 14,
                                  ),
                                ),
                                subtitle: Text(
                                  '${formatDateTime(h.timestamp)} · $verb'
                                  '${h.detail != null ? ' · ${h.detail}' : ''}',
                                  style: TextStyle(
                                    fontSize: 12,
                                    color: bad ? Onyx.coral : Onyx.textMuted,
                                  ),
                                ),
                                trailing: Text(
                                  formatBytes(h.bytes),
                                  style: TextStyle(
                                    fontWeight: FontWeight.w500,
                                    color: bad ? Onyx.textFaint : Onyx.gold,
                                    fontFeatures: Onyx.tabular,
                                  ),
                                ),
                              );
                            },
                          ),
                      ],
                    ),
                  ],
                ),
        ),
      ],
    );
  }
}
