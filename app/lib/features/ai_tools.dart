import 'package:material_ui/material_ui.dart';

import '../src/rust/api/engine.dart';
import '../theme/onyx.dart';
import '../util/format.dart';
import '../widgets/common.dart';

/// Disk used by AI tools (Claude Code, Antigravity, ChatGPT, …) and the
/// caches of each one that can be cleaned.
class AiToolsPage extends StatelessWidget {
  const AiToolsPage({super.key});

  static bool _safe(CandidateItem c) =>
      c.blocked == null && c.command == null && c.risk == RiskLevel.safe;

  @override
  Widget build(BuildContext context) {
    final state = AppScope.of(context);
    final tools = state.aiTools;
    final items = state.aiCaches;
    final onDisk = tools.fold<int>(0, (a, t) => a + t.physicalBytes);
    final safe = items.where(_safe).toList();
    final safeBytes = safe.fold<int>(0, (a, c) => a + c.reclaimableBytes);
    final allSafeSelected =
        safe.isNotEmpty && safe.every((c) => state.selected.contains(c.path));

    return Column(
      children: [
        PageHeader(
          title: 'AI tools',
          subtitle: tools.isEmpty
              ? 'Claude Code, Claude, Antigravity, ChatGPT, Codex, Gemini, '
                    'Cursor and more'
              : '${tools.length} ${tools.length == 1 ? 'tool' : 'tools'} · '
                    '${formatBytes(onDisk)} on disk · '
                    '${formatBytes(safeBytes)} safe to clean',
          actions: [
            if (safe.isNotEmpty)
              OutlinedButton.icon(
                onPressed: () => state.setSelected(safe, !allSafeSelected),
                icon: Icon(
                  allSafeSelected ? Icons.remove_done : Icons.done_all,
                  size: 18,
                ),
                label: Text(allSafeSelected ? 'Clear safe' : 'Select safe'),
              ),
          ],
        ),
        Expanded(
          child: tools.isEmpty && items.isEmpty
              ? EmptyState(
                  icon: Icons.smart_toy_outlined,
                  message: state.scanning
                      ? 'Scanning…'
                      : (state.hasResults
                            ? 'No AI tools found'
                            : 'No AI tools measured'),
                  detail: state.scanning
                      ? null
                      : 'A scan measures how much disk Claude Code, Claude, '
                            'Antigravity, ChatGPT, Codex, Gemini, Cursor and '
                            'other AI tools use, and finds caches they rebuild.',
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
                                  'AI TOOLS ON DISK',
                                  style: Onyx.eyebrow,
                                ),
                                const SizedBox(height: 8),
                                BigBytes(onDisk, size: 44),
                                const SizedBox(height: 6),
                                Text(
                                  '${formatBytes(safeBytes)} of it is cache '
                                  'the tools rebuild. Chat history is listed '
                                  'but never selected for you.',
                                  style: const TextStyle(
                                    fontSize: 13,
                                    color: Onyx.textMuted,
                                  ),
                                ),
                              ],
                            ),
                          ),
                          const IconSquare(Icons.smart_toy_outlined, size: 56),
                        ],
                      ),
                    ),
                    const SizedBox(height: 16),
                    for (final t in tools) ...[
                      _ToolCard(tool: t, items: state.aiCachesOf(t.id)),
                      const SizedBox(height: 10),
                    ],
                  ],
                ),
        ),
      ],
    );
  }
}

class _ToolCard extends StatelessWidget {
  const _ToolCard({required this.tool, required this.items});
  final ToolUsageItem tool;
  final List<CandidateItem> items;

  @override
  Widget build(BuildContext context) {
    final state = AppScope.of(context);
    final safeBytes = items
        .where(AiToolsPage._safe)
        .fold<int>(0, (a, c) => a + c.reclaimableBytes);
    final otherBytes = items
        .where((c) => c.blocked == null && !AiToolsPage._safe(c))
        .fold<int>(0, (a, c) => a + c.reclaimableBytes);
    final anySelected = items.any((c) => state.selected.contains(c.path));
    // Rows that share a label get their folder name added; if that is
    // shared too (e.g. Antigravity/Cache and Antigravity IDE/Cache), the
    // parent folder as well.
    String tail(CandidateItem c, int n) {
      final parts = c.path.split('/');
      return parts.sublist(parts.length - n).join('/');
    }

    int count(String Function(CandidateItem) key, CandidateItem c) =>
        items.where((x) => key(x) == key(c)).length;
    String titleOf(CandidateItem c) {
      if (count((x) => x.label, c) == 1) return c.label;
      final one = count((x) => '${x.label}\n${tail(x, 1)}', c) == 1;
      return '${c.label} · ${tail(c, one ? 1 : 2)}';
    }

    return AnimatedContainer(
      duration: const Duration(milliseconds: 200),
      decoration: BoxDecoration(
        color: Onyx.card,
        borderRadius: BorderRadius.circular(18),
        border: Border.all(
          color: anySelected ? Onyx.gold.withValues(alpha: 0.28) : Onyx.border,
        ),
      ),
      clipBehavior: Clip.antiAlias,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(18, 16, 18, 14),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Row(
                  children: [
                    const IconSquare(Icons.smart_toy_outlined, size: 38),
                    const SizedBox(width: 14),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text(
                            tool.name,
                            style: const TextStyle(
                              fontWeight: FontWeight.w600,
                              fontSize: 15,
                              color: Onyx.text,
                            ),
                          ),
                          const SizedBox(height: 2),
                          Tooltip(
                            message: tool.paths
                                .map((p) => shortPath(p, state.home))
                                .join('\n'),
                            child: Text(
                              '${formatCount(tool.files)} files in '
                              '${tool.paths.length} '
                              '${tool.paths.length == 1 ? 'folder' : 'folders'}',
                              style: const TextStyle(
                                fontSize: 12,
                                color: Onyx.textMuted,
                              ),
                            ),
                          ),
                        ],
                      ),
                    ),
                    Column(
                      crossAxisAlignment: CrossAxisAlignment.end,
                      children: [
                        Text(
                          formatBytes(tool.physicalBytes),
                          style: const TextStyle(
                            fontSize: 18,
                            fontWeight: FontWeight.w500,
                            color: Onyx.gold,
                            fontFeatures: Onyx.tabular,
                          ),
                        ),
                        const Text(
                          'on disk',
                          style: TextStyle(fontSize: 11, color: Onyx.textFaint),
                        ),
                      ],
                    ),
                  ],
                ),
                const SizedBox(height: 12),
                UsageBar(
                  fraction: tool.physicalBytes == 0
                      ? 0
                      : safeBytes / tool.physicalBytes,
                ),
                const SizedBox(height: 6),
                Text(
                  items.isEmpty
                      ? 'Nothing to clean here; shown for its disk use only.'
                      : '${formatBytes(safeBytes)} safe to clean'
                            '${otherBytes > 0 ? ' · ${formatBytes(otherBytes)} '
                                      'more needs a look first' : ''}',
                  style: const TextStyle(
                    fontSize: 12,
                    color: Onyx.textMuted,
                    fontFeatures: Onyx.tabular,
                  ),
                ),
              ],
            ),
          ),
          if (items.isNotEmpty) ...[
            const Divider(indent: 16, endIndent: 16),
            Material(
              type: MaterialType.transparency,
              child: Column(
                children: [
                  for (final c in items)
                    CandidateTile(item: c, title: titleOf(c), dense: true),
                ],
              ),
            ),
            const SizedBox(height: 6),
          ],
        ],
      ),
    );
  }
}
