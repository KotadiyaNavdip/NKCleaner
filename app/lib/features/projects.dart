import 'package:material_ui/material_ui.dart';

import '../src/rust/api/engine.dart';
import '../state/app_state.dart';
import '../theme/onyx.dart';
import '../util/format.dart';
import '../widgets/common.dart';

class ProjectsPage extends StatefulWidget {
  const ProjectsPage({super.key});

  @override
  State<ProjectsPage> createState() => _ProjectsPageState();
}

class _ProjectsPageState extends State<ProjectsPage> {
  String _query = '';
  bool _hideKept = false;
  int _minMb = 1;

  @override
  Widget build(BuildContext context) {
    final state = AppScope.of(context);
    final q = _query.toLowerCase();
    final groups = state.artifactsByProject.where((g) {
      final total = AppState.totalBytes(g.value);
      if (total < _minMb * 1000000) return false;
      if (_hideKept && g.value.every((c) => c.blocked != null)) return false;
      return q.isEmpty || g.key.toLowerCase().contains(q);
    }).toList();
    final shownBytes = groups.fold<int>(
      0,
      (a, g) => g.value.every((c) => c.reportOnly)
          ? a
          : a + AppState.totalBytes(g.value),
    );

    return Column(
      children: [
        PageHeader(
          title: 'Projects',
          subtitle: state.hasResults
              ? '${formatCount(state.projects.length)} projects found · '
                    '${formatCount(groups.length)} shown · ${formatBytes(shownBytes)}'
              : 'Build output inside your development projects',
        ),
        Padding(
          padding: const EdgeInsets.fromLTRB(32, 0, 32, 16),
          child: Row(
            children: [
              Expanded(
                child: TextField(
                  decoration: const InputDecoration(
                    prefixIcon: Icon(Icons.search, size: 20),
                    hintText: 'Search projects by path',
                    isDense: true,
                  ),
                  onChanged: (v) => setState(() => _query = v),
                ),
              ),
              const SizedBox(width: 12),
              _Pill(
                label: 'Hide kept',
                icon: _hideKept ? Icons.check : Icons.visibility_off_outlined,
                selected: _hideKept,
                onTap: () => setState(() => _hideKept = !_hideKept),
              ),
              const SizedBox(width: 8),
              for (final (mb, label) in const [
                (0, 'All'),
                (1, '≥ 1 MB'),
                (100, '≥ 100 MB'),
                (1000, '≥ 1 GB'),
              ]) ...[
                _Pill(
                  label: label,
                  selected: _minMb == mb,
                  onTap: () => setState(() => _minMb = mb),
                ),
                const SizedBox(width: 6),
              ],
            ],
          ),
        ),
        Expanded(
          child: !state.hasResults
              ? EmptyState(
                  icon: Icons.folder_copy_outlined,
                  message: state.scanning ? 'Scanning…' : 'No projects yet',
                  detail: state.scanning ? null : 'Run a scan to find Flutter, Node, Rust, Gradle, Xcode and other projects with build output you can remove.',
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
              : groups.isEmpty
              ? const EmptyState(
                  icon: Icons.filter_alt_off_outlined,
                  message: 'No projects match',
                  detail: 'Try a different search or a smaller size filter.',
                )
              : ListView.separated(
                  padding: const EdgeInsets.fromLTRB(32, 0, 32, 28),
                  itemCount: groups.length,
                  separatorBuilder: (_, _) => const SizedBox(height: 10),
                  itemBuilder: (context, i) => _ProjectCard(
                    root: groups[i].key,
                    items: groups[i].value,
                    project: state.projects[groups[i].key],
                  ),
                ),
        ),
      ],
    );
  }
}

class _Pill extends StatelessWidget {
  const _Pill({
    required this.label,
    required this.selected,
    required this.onTap,
    this.icon,
  });
  final String label;
  final bool selected;
  final VoidCallback onTap;
  final IconData? icon;

  @override
  Widget build(BuildContext context) {
    return Material(
      color: selected ? Onyx.gold.withValues(alpha: 0.14) : Onyx.card,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(12),
        side: BorderSide(
          color: selected ? Onyx.gold.withValues(alpha: 0.35) : Onyx.border,
        ),
      ),
      clipBehavior: Clip.antiAlias,
      child: InkWell(
        onTap: onTap,
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 11),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              if (icon != null) ...[
                Icon(
                  icon,
                  size: 15,
                  color: selected ? Onyx.gold : Onyx.textMuted,
                ),
                const SizedBox(width: 6),
              ],
              Text(
                label,
                style: TextStyle(
                  fontSize: 12.5,
                  fontWeight: FontWeight.w500,
                  color: selected ? Onyx.gold : Onyx.textMuted,
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _ProjectCard extends StatelessWidget {
  const _ProjectCard({
    required this.root,
    required this.items,
    required this.project,
  });
  final String root;
  final List<CandidateItem> items;
  final ProjectItem? project;

  @override
  Widget build(BuildContext context) {
    final state = AppScope.of(context);
    final cleanable = items.where((c) => c.blocked == null).toList();
    final selectedCount = cleanable
        .where((c) => state.selected.contains(c.path))
        .length;
    final total = AppState.totalBytes(items);
    final recent = cleanable.any((c) => c.recent);
    final ecosystems = project?.ecosystems ?? [items.first.ecosystem];
    final modified = project?.modified ?? items.first.projectModified;
    final allKept = cleanable.isEmpty;
    final kept = items.where((c) => c.blocked != null && !c.reportOnly);
    final keptText = kept.isEmpty
        ? 'only shown, not cleaned'
        : 'kept: ${kept.first.blocked}';
    final anySelected = selectedCount > 0;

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
      child: Material(
        type: MaterialType.transparency,
        child: ExpansionTile(
          leading: Checkbox(
            tristate: true,
            value: selectedCount == 0
                ? false
                : (selectedCount == cleanable.length ? true : null),
            onChanged: allKept
                ? null
                : (_) => state.setSelected(
                    cleanable,
                    selectedCount != cleanable.length,
                  ),
          ),
          title: Row(
            children: [
              Flexible(
                child: Text(
                  project?.name ?? baseName(root),
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontWeight: FontWeight.w600,
                    fontSize: 15,
                    color: allKept ? Onyx.textMuted : Onyx.text,
                  ),
                ),
              ),
              const SizedBox(width: 10),
              for (final e in ecosystems.take(3)) ...[
                Tag(ecosystemName(e), color: Onyx.gold),
                const SizedBox(width: 6),
              ],
              if (recent) ...[const RecentTag(), const SizedBox(width: 6)],
              if (project?.dirty ?? false)
                const Tooltip(
                  message: 'Uncommitted changes in this project',
                  child: Tag(
                    'Uncommitted',
                    color: Onyx.amber,
                    icon: Icons.edit_note,
                  ),
                ),
            ],
          ),
          subtitle: Padding(
            padding: const EdgeInsets.only(top: 3),
            child: Text(
              '${shortPath(root, state.home)} · edited ${formatAge(modified)}'
              '${allKept ? ' · $keptText' : ''}',
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: const TextStyle(fontSize: 12, color: Onyx.textMuted),
            ),
          ),
          trailing: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.end,
                children: [
                  Text(
                    formatBytes(total),
                    style: TextStyle(
                      fontSize: 16,
                      fontWeight: FontWeight.w500,
                      color: allKept ? Onyx.textFaint : Onyx.gold,
                      fontFeatures: Onyx.tabular,
                    ),
                  ),
                  Text(
                    '${items.length} ${items.length == 1 ? 'item' : 'items'}',
                    style: const TextStyle(fontSize: 11, color: Onyx.textFaint),
                  ),
                ],
              ),
              const SizedBox(width: 10),
              const Icon(Icons.expand_more, size: 20),
            ],
          ),
          children: [
            const Divider(indent: 16, endIndent: 16),
            for (final c in items)
              CandidateTile(
                item: c,
                title: relativeTo(c.path, root),
                dense: true,
              ),
            const SizedBox(height: 6),
          ],
        ),
      ),
    );
  }
}
