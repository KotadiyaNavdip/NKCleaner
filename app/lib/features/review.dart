import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../src/rust/api/engine.dart';
import '../state/app_state.dart';
import '../theme/onyx.dart';
import '../util/format.dart';
import '../util/platform.dart';
import '../widgets/common.dart';

class ReviewPage extends StatefulWidget {
  const ReviewPage({super.key});

  @override
  State<ReviewPage> createState() => _ReviewPageState();
}

class _ReviewPageState extends State<ReviewPage> {
  final _scroll = ScrollController();

  @override
  void dispose() {
    _scroll.dispose();
    super.dispose();
  }

  Future<void> _confirm(BuildContext context, AppState state) async {
    final permanent = state.method == CleanMethod.delete;
    final commands = state.selectedItems
        .where((c) => c.command != null)
        .toList();
    // Chat history, archives and the like: nothing brings these back.
    final lost = state.selectedItems
        .where((c) => c.risk == RiskLevel.review && c.command == null)
        .toList();
    final recent = {
      for (final c in state.selectedItems)
        if (c.recent) c.projectRoot,
    }.length;
    final quit = await state.appsToQuit();
    if (!context.mounted) return;
    final ok = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        scrollable: true,
        icon: IconSquare(
          permanent ? Icons.delete_forever_outlined : Icons.delete_outline,
          size: 52,
          circle: true,
          color: permanent ? Onyx.coral : Onyx.gold,
        ),
        title: Text(permanent ? 'Delete permanently?' : '$moveToTrash?'),
        content: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 420),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text.rich(
                TextSpan(
                  children: [
                    TextSpan(text: '${state.selected.length} items · '),
                    TextSpan(
                      text: formatBytes(state.selectedBytes),
                      style: const TextStyle(
                        color: Onyx.gold,
                        fontWeight: FontWeight.w600,
                      ),
                    ),
                  ],
                ),
                style: const TextStyle(fontSize: 15, color: Onyx.text),
              ),
              const SizedBox(height: 8),
              Text(
                permanent
                    ? 'Deleted items cannot be recovered.${lost.isEmpty ? ' Your tools rebuild or download them again.' : ''}'
                    : 'Items stay in the $trashName until you empty it, so you can restore them.',
                style: const TextStyle(color: Onyx.textMuted, height: 1.4),
              ),
              if (permanent && lost.isNotEmpty) ...[
                const SizedBox(height: 10),
                const Text(
                  'These may not come back:',
                  style: TextStyle(color: Onyx.coral),
                ),
                for (final c in lost.take(6))
                  Text(
                    '${c.label} · ${formatBytes(c.reclaimableBytes)}',
                    style: const TextStyle(color: Onyx.text, height: 1.4),
                  ),
                if (lost.length > 6)
                  Text(
                    'and ${lost.length - 6} more',
                    style: const TextStyle(color: Onyx.textMuted),
                  ),
              ],
              if (recent > 0) ...[
                const SizedBox(height: 10),
                Text(
                  recent == 1
                      ? 'You changed one of these projects lately. Its next '
                            'build takes longer.'
                      : 'You changed $recent of these projects lately. Their '
                            'next builds take longer.',
                  style: const TextStyle(color: Onyx.amber, height: 1.4),
                ),
              ],
              if (quit.isNotEmpty) ...[
                const SizedBox(height: 10),
                Text(
                  'Quit ${quit.join(', ')} first. '
                  'Items of an app that is still running are skipped.',
                  style: const TextStyle(color: Onyx.coral, height: 1.4),
                ),
              ],
              for (final c in commands) ...[
                const SizedBox(height: 10),
                Container(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 10,
                    vertical: 6,
                  ),
                  decoration: BoxDecoration(
                    color: Colors.black.withValues(alpha: 0.3),
                    borderRadius: BorderRadius.circular(8),
                    border: Border.all(color: Onyx.border),
                  ),
                  child: Text(
                    'Will run: ${c.command}',
                    style: TextStyle(
                      fontFamily: monospaceFont,
                      fontSize: 12,
                      color: Onyx.goldBright,
                    ),
                  ),
                ),
              ],
            ],
          ),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context, false),
            child: const Text('Cancel'),
          ),
          FilledButton(
            style: permanent
                ? FilledButton.styleFrom(
                    backgroundColor: Onyx.coral,
                    foregroundColor: Colors.white,
                  )
                : null,
            onPressed: () => Navigator.pop(context, true),
            child: Text(permanent ? 'Delete' : moveToTrash),
          ),
        ],
      ),
    );
    if (ok != true) return;
    // The progress and the result are at the top of the list.
    if (_scroll.hasClients) _scroll.jumpTo(0);
    state.clean();
  }

  @override
  Widget build(BuildContext context) {
    final state = AppScope.of(context);
    final items = state.selectedItems;
    final done = state.cleanResults.length;
    final problems = state.cleanResults
        .where(
          (r) =>
              r.status == CleanStatus.failed || r.status == CleanStatus.skipped,
        )
        .toList();

    return Column(
      children: [
        PageHeader(
          title: 'Review',
          subtitle:
              '${items.length} selected · ${formatBytes(state.selectedBytes)}',
          actions: [
            PopupMenuButton<RiskLevel>(
              tooltip: 'Quick select',
              onSelected: state.selectUpTo,
              position: PopupMenuPosition.under,
              itemBuilder: (_) => const [
                PopupMenuItem(
                  value: RiskLevel.safe,
                  child: Text('Select all safe items'),
                ),
                PopupMenuItem(
                  value: RiskLevel.caution,
                  child: Text('Select safe + caution items'),
                ),
              ],
              child: Container(
                padding: const EdgeInsets.symmetric(
                  horizontal: 16,
                  vertical: 12,
                ),
                decoration: BoxDecoration(
                  borderRadius: BorderRadius.circular(Onyx.radiusSmall),
                  border: Border.all(color: Onyx.border),
                ),
                child: const Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Icon(Icons.done_all, size: 18, color: Onyx.gold),
                    SizedBox(width: 8),
                    Text('Quick select', style: TextStyle(color: Onyx.text)),
                    SizedBox(width: 4),
                    Icon(Icons.expand_more, size: 18),
                  ],
                ),
              ),
            ),
          ],
        ),
        Padding(
          padding: const EdgeInsets.fromLTRB(32, 0, 32, 0),
          child: OnyxCard(
            gradient: Onyx.heroGradient,
            borderColor: Onyx.gold.withValues(alpha: 0.14),
            padding: const EdgeInsets.fromLTRB(24, 20, 20, 20),
            child: Row(
              children: [
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      const Text('READY TO FREE', style: Onyx.eyebrow),
                      const SizedBox(height: 6),
                      BigBytes(state.selectedBytes, size: 44),
                      const SizedBox(height: 12),
                      SegmentedButton<CleanMethod>(
                        showSelectedIcon: false,
                        segments: [
                          ButtonSegment(
                            value: CleanMethod.trash,
                            icon: const Icon(Icons.delete_outline, size: 18),
                            label: Text(moveToTrash),
                          ),
                          const ButtonSegment(
                            value: CleanMethod.delete,
                            icon: Icon(Icons.delete_forever_outlined, size: 18),
                            label: Text('Delete permanently'),
                          ),
                        ],
                        selected: {state.method},
                        onSelectionChanged: state.cleaning
                            ? null
                            : (s) => state.setMethod(s.first),
                      ),
                    ],
                  ),
                ),
                const SizedBox(width: 16),
                if (state.cleaning)
                  OutlinedButton.icon(
                    onPressed: state.cancelClean,
                    icon: const Icon(Icons.stop_circle_outlined, size: 18),
                    label: const Text('Stop'),
                  )
                else
                  GoldButton(
                    label: 'Clean ${formatBytes(state.selectedBytes)}',
                    icon: Icons.auto_awesome,
                    onPressed: items.isEmpty || state.configProblem != null
                        ? null
                        : () => _confirm(context, state),
                  ),
              ],
            ),
          ),
        ),
        const SizedBox(height: 16),
        Expanded(
          // One list for the result and the items: a clean can skip more items
          // than the window has room for.
          child: CustomScrollView(
            controller: _scroll,
            slivers: [
              if (state.cleaning || state.lastFreed != null)
                SliverToBoxAdapter(
                  child: Padding(
                    padding: const EdgeInsets.fromLTRB(32, 0, 32, 16),
                    child: OnyxCard(
                      color: state.cleaning
                          ? Onyx.card
                          : Onyx.green.withValues(alpha: 0.06),
                      borderColor: state.cleaning
                          ? Onyx.border
                          : Onyx.green.withValues(alpha: 0.25),
                      padding: const EdgeInsets.all(18),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          if (state.cleaning) ...[
                            Text(
                              'Cleaning $done of ${state.cleanTotal}…',
                              style: const TextStyle(color: Onyx.text),
                            ),
                            const SizedBox(height: 10),
                            UsageBar(
                              fraction: state.cleanTotal == 0
                                  ? 0
                                  : done / state.cleanTotal,
                            ),
                          ] else
                            Row(
                              children: [
                                const IconSquare(
                                  Icons.check,
                                  size: 38,
                                  circle: true,
                                  color: Onyx.green,
                                ),
                                const SizedBox(width: 14),
                                Text.rich(
                                  TextSpan(
                                    children: [
                                      const TextSpan(text: 'Freed '),
                                      TextSpan(
                                        text: formatBytes(state.lastFreed ?? 0),
                                        style: const TextStyle(
                                          color: Onyx.green,
                                          fontWeight: FontWeight.w600,
                                        ),
                                      ),
                                    ],
                                  ),
                                  style: const TextStyle(
                                    fontSize: 18,
                                    color: Onyx.text,
                                  ),
                                ),
                              ],
                            ),
                          for (final r in problems)
                            Padding(
                              padding: const EdgeInsets.only(top: 8),
                              child: Text(
                                '${r.status == CleanStatus.failed ? 'Failed' : 'Skipped'}: ${shortPath(r.path, state.home)} — ${r.detail ?? ''}',
                                style: const TextStyle(
                                  fontSize: 12.5,
                                  color: Onyx.coral,
                                ),
                              ),
                            ),
                        ],
                      ),
                    ),
                  ),
                ),
              if (items.isEmpty)
                // Centred in the room that is left, or as tall as it needs to be.
                SliverLayoutBuilder(
                  builder: (_, room) => SliverToBoxAdapter(
                    child: ConstrainedBox(
                      constraints: BoxConstraints(
                        minHeight: math.max(
                          0,
                          room.viewportMainAxisExtent -
                              room.precedingScrollExtent,
                        ),
                      ),
                      child: EmptyState(
                        icon: Icons.fact_check_outlined,
                        message: state.hasResults
                            ? 'Nothing selected'
                            : 'Run a scan first',
                        detail: state.hasResults
                            ? 'Pick items on the other pages, or use Quick select.'
                            : 'The scan finds build output and caches. Safe items are selected for you.',
                        action: state.hasResults || state.scanning
                            ? null
                            : GoldButton(
                                label: 'Scan',
                                icon: Icons.search,
                                onPressed: state.startScan,
                              ),
                      ),
                    ),
                  ),
                )
              else
                SliverPadding(
                  padding: const EdgeInsets.fromLTRB(32, 0, 32, 28),
                  sliver: SliverToBoxAdapter(
                    child: CardList(
                      children: [
                        for (final c in items)
                          CandidateTile(item: c, dense: true),
                      ],
                    ),
                  ),
                ),
            ],
          ),
        ),
      ],
    );
  }
}
