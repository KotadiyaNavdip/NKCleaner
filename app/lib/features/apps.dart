import 'package:material_ui/material_ui.dart';

import '../src/rust/api/engine.dart';
import '../state/app_state.dart';
import '../theme/onyx.dart';
import '../util/format.dart';
import '../util/platform.dart';
import '../widgets/common.dart';

/// Removes an app with the data it left in the user's Library. macOS only.
class AppsPage extends StatefulWidget {
  const AppsPage({super.key});

  @override
  State<AppsPage> createState() => _AppsPageState();
}

class _AppsPageState extends State<AppsPage> {
  List<AppItem>? _apps;
  String? _error;
  String _query = '';

  /// The app being looked up or removed.
  String? _busy;

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    try {
      final apps = await installedApps();
      if (!mounted) return;
      setState(() {
        _apps = apps;
        _error = null;
      });
    } catch (e) {
      if (mounted) setState(() => _error = errorText(e));
    }
  }

  Future<void> _remove(AppItem app) async {
    final state = AppScope.of(context);
    final messenger = ScaffoldMessenger.of(context);
    void say(String text) => messenger.showSnackBar(
      SnackBar(duration: const Duration(seconds: 10), content: Text(text)),
    );
    setState(() => _busy = app.path);
    try {
      final plan = await appPlan(path: app.path);
      if (!mounted) return;
      final chosen = await showDialog<List<String>>(
        context: context,
        builder: (context) =>
            _RemoveDialog(app: app, plan: plan, home: state.home),
      );
      if (chosen == null) return;
      final results = await uninstallApp(path: app.path, leftovers: chosen);
      state.refreshHistory();
      state.refreshVolumes();
      final kept = results
          .where((r) => r.status != CleanStatus.trashed)
          .toList();
      if (results.first.status != CleanStatus.trashed) {
        say('${app.name} was not removed. ${results.first.detail}');
      } else if (kept.isNotEmpty) {
        say(
          '${app.name} is in the $trashName. Not moved: '
          '${kept.map((r) => '${shortPath(r.path, state.home)} (${r.detail})').join(', ')}',
        );
      } else {
        say('${app.name} is in the $trashName.');
      }
      await _load();
    } catch (e) {
      say('${app.name} was not removed. ${errorText(e)}');
    } finally {
      if (mounted) setState(() => _busy = null);
    }
  }

  @override
  Widget build(BuildContext context) {
    final apps = _apps;
    final query = _query.toLowerCase();
    final shown = [
      for (final a in apps ?? const <AppItem>[])
        if (a.name.toLowerCase().contains(query)) a,
    ];
    return Column(
      children: [
        PageHeader(
          title: 'Apps',
          subtitle: apps == null
              ? 'Remove an app with the data it leaves behind'
              : '${apps.length} apps · '
                    '${formatBytes(apps.fold(0, (a, b) => a + b.bytes))}',
          actions: [
            if (apps != null)
              SizedBox(
                width: 220,
                child: TextField(
                  onChanged: (v) => setState(() => _query = v),
                  decoration: const InputDecoration(
                    hintText: 'Find an app',
                    prefixIcon: Icon(Icons.search, size: 18),
                    isDense: true,
                  ),
                ),
              ),
            IconButton(
              tooltip: 'Refresh',
              onPressed: _busy == null ? _load : null,
              icon: const Icon(Icons.refresh),
            ),
          ],
        ),
        Expanded(
          child: apps == null || shown.isEmpty
              ? EmptyState(
                  icon: Icons.apps_outlined,
                  message:
                      _error ??
                      (apps == null ? 'Looking for apps…' : 'No apps found'),
                )
              : Padding(
                  padding: const EdgeInsets.fromLTRB(32, 0, 32, 24),
                  child: OnyxCard(
                    padding: EdgeInsets.zero,
                    child: ListView.separated(
                      padding: const EdgeInsets.symmetric(vertical: 6),
                      itemCount: shown.length,
                      separatorBuilder: (_, _) =>
                          const Divider(indent: 16, endIndent: 16),
                      itemBuilder: (context, i) => _row(shown[i]),
                    ),
                  ),
                ),
        ),
      ],
    );
  }

  Widget _row(AppItem a) {
    final details = [
      if (a.version case final v?) 'Version $v',
      if (a.locked case final why?) "Can't be removed here: $why",
    ].join(' · ');
    return ListTile(
      leading: const IconSquare(Icons.apps_outlined, size: 38),
      title: Text(a.name, overflow: TextOverflow.ellipsis),
      subtitle: details.isEmpty
          ? null
          : Text(
              details,
              overflow: TextOverflow.ellipsis,
              style: const TextStyle(fontSize: 12, color: Onyx.textMuted),
            ),
      trailing: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Text(
            formatBytes(a.bytes),
            style: const TextStyle(
              fontSize: 14,
              color: Onyx.text,
              fontFeatures: Onyx.tabular,
            ),
          ),
          const SizedBox(width: 10),
          IconButton(
            tooltip: revealLabel,
            onPressed: () => revealPath(path: a.path),
            icon: const Icon(Icons.open_in_new, size: 17),
            color: Onyx.textMuted,
          ),
          const SizedBox(width: 4),
          SizedBox(
            width: 104,
            child: a.locked != null
                ? const Icon(
                    Icons.lock_outline,
                    size: 17,
                    color: Onyx.textFaint,
                  )
                : OutlinedButton(
                    onPressed: _busy == null ? () => _remove(a) : null,
                    child: Text(_busy == a.path ? 'Wait…' : 'Remove'),
                  ),
          ),
        ],
      ),
    );
  }
}

/// Shows exactly what would go, and returns the leftovers to remove too.
class _RemoveDialog extends StatefulWidget {
  const _RemoveDialog({
    required this.app,
    required this.plan,
    required this.home,
  });
  final AppItem app;
  final AppPlan plan;
  final String home;

  @override
  State<_RemoveDialog> createState() => _RemoveDialogState();
}

class _RemoveDialogState extends State<_RemoveDialog> {
  late final Set<String> _chosen = {
    for (final l in widget.plan.leftovers)
      if (l.certain && l.locked == null) l.path,
  };

  static const _muted = TextStyle(
    fontSize: 13,
    color: Onyx.textMuted,
    height: 1.4,
  );

  @override
  Widget build(BuildContext context) {
    final AppPlan(:leftovers, :leftInPlace, :otherCopy, :brewCommand) =
        widget.plan;
    final certain = leftovers.where((l) => l.certain).toList();
    final byName = leftovers.where((l) => !l.certain).toList();
    final total = leftovers
        .where((l) => _chosen.contains(l.path))
        .fold(widget.app.bytes, (a, l) => a + (l.bytes ?? 0));
    return AlertDialog(
      scrollable: true,
      icon: const IconSquare(Icons.delete_outline, size: 52, circle: true),
      title: Text('Move ${widget.app.name} to the $trashName?'),
      content: SizedBox(
        width: 520,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(
              '${shortPath(widget.app.path, widget.home)} · '
              '${formatBytes(widget.app.bytes)}',
              style: const TextStyle(color: Onyx.text),
            ),
            if (certain.isNotEmpty) ...[
              _title('Its data and settings'),
              for (final l in certain) _leftover(l),
            ],
            if (byName.isNotEmpty) ...[
              _title('Has the same name'),
              const Text(
                'Another program could use these too, so look before you tick '
                'them.',
                style: _muted,
              ),
              for (final l in byName) _leftover(l),
            ],
            if (otherCopy != null) ...[
              _title('Its data stays'),
              Text(
                'Another copy of the app uses it: '
                '${shortPath(otherCopy, widget.home)}',
                style: _muted,
              ),
            ],
            if (leftInPlace.isNotEmpty) ...[
              _title('Stays, needs an administrator'),
              for (final p in leftInPlace) Text(p, style: _muted),
            ],
            if (brewCommand != null) ...[
              _title('Installed with Homebrew'),
              const Text(
                'Run this in Terminal afterwards, so Homebrew forgets the app:',
                style: _muted,
              ),
              const SizedBox(height: 4),
              SelectableText(
                brewCommand,
                style: TextStyle(
                  fontFamily: monospaceFont,
                  fontSize: 12.5,
                  color: Onyx.goldBright,
                ),
              ),
            ],
            const SizedBox(height: 16),
            Text(
              'You can restore everything from the $trashName until you empty '
              'it.',
              style: _muted,
            ),
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: const Text('Cancel'),
        ),
        FilledButton(
          onPressed: () => Navigator.pop(context, _chosen.toList()),
          child: Text('$moveToTrash · ${formatBytes(total)}'),
        ),
      ],
    );
  }

  Widget _title(String text) => Padding(
    padding: const EdgeInsets.only(top: 18, bottom: 4),
    child: Text(text.toUpperCase(), style: Onyx.eyebrow),
  );

  Widget _leftover(AppLeftover l) => CheckboxListTile(
    dense: true,
    contentPadding: EdgeInsets.zero,
    controlAffinity: ListTileControlAffinity.leading,
    value: _chosen.contains(l.path),
    onChanged: l.locked != null
        ? null
        : (v) =>
              setState(() => v! ? _chosen.add(l.path) : _chosen.remove(l.path)),
    title: Text(
      shortPath(l.path, widget.home),
      style: const TextStyle(fontSize: 13, color: Onyx.text),
    ),
    subtitle: l.locked == null
        ? null
        : Text('Kept: ${l.locked}', style: _muted),
    secondary: Text(
      l.bytes == null ? 'Not measured' : formatBytes(l.bytes!),
      style: const TextStyle(fontSize: 12.5, color: Onyx.textMuted),
    ),
  );
}
