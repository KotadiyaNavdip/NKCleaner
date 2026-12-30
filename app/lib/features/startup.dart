import 'package:material_ui/material_ui.dart';

import '../src/rust/api/engine.dart';
import '../state/app_state.dart' show errorText;
import '../theme/onyx.dart';
import '../util/format.dart';
import '../util/platform.dart';
import '../widgets/common.dart';

/// Programs that start by themselves. The user's own can be switched off and
/// on; nothing is removed.
class StartupPage extends StatefulWidget {
  const StartupPage({super.key});

  @override
  State<StartupPage> createState() => _StartupPageState();
}

class _StartupPageState extends State<StartupPage> {
  /// Null while they are first read.
  List<StartupItem>? _items;
  String? _error;

  /// Being switched.
  String? _busy;

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    try {
      final items = await startupItems();
      if (mounted) setState(() => _items = items);
    } catch (e) {
      if (mounted) setState(() => _error = errorText(e));
    }
  }

  Future<void> _switch(StartupItem item, bool on) async {
    setState(() {
      _busy = item.id;
      _error = null;
    });
    try {
      await switchStartupItem(id: item.id, enabled: on);
    } catch (e) {
      if (mounted) setState(() => _error = '${item.name}: ${errorText(e)}');
    }
    await _load();
    if (mounted) setState(() => _busy = null);
  }

  @override
  Widget build(BuildContext context) {
    final home = AppScope.of(context).home;
    final items = _items;
    final own = items?.where((i) => i.locked == null).toList() ?? const [];
    final shown = items?.where((i) => i.locked != null).toList() ?? const [];
    return Column(
      children: [
        PageHeader(
          title: 'Startup items',
          subtitle: 'What starts by itself when you sign in',
          actions: [
            if (isMacOS || isWindows)
              OutlinedButton.icon(
                onPressed: openStartupSettings,
                icon: const Icon(Icons.settings_outlined, size: 18),
                label: const Text('System settings'),
              ),
          ],
        ),
        Expanded(
          child: items == null
              ? EmptyState(
                  icon: Icons.rocket_launch_outlined,
                  message: _error ?? 'Reading…',
                )
              : ListView(
                  padding: const EdgeInsets.fromLTRB(32, 0, 32, 28),
                  children: [
                    Text(
                      'Fewer startup items make signing in faster. A change '
                      'counts from the next time you sign in; what is running '
                      'now keeps running. ${_others()}',
                      style: const TextStyle(
                        fontSize: 13,
                        height: 1.4,
                        color: Onyx.textMuted,
                      ),
                    ),
                    if (_error case final e?)
                      Padding(
                        padding: const EdgeInsets.only(top: 12),
                        child: Text(
                          e,
                          style: const TextStyle(color: Onyx.coral),
                        ),
                      ),
                    const SizedBox(height: 18),
                    const Text('YOURS', style: Onyx.eyebrow),
                    const SizedBox(height: 10),
                    if (own.isEmpty)
                      const Text(
                        'None found',
                        style: TextStyle(color: Onyx.textMuted),
                      )
                    else
                      CardList(children: [for (final i in own) _row(i, home)]),
                    if (shown.isNotEmpty) ...[
                      const SizedBox(height: 24),
                      const Text('CAN ONLY BE VIEWED', style: Onyx.eyebrow),
                      const SizedBox(height: 10),
                      CardList(
                        children: [for (final i in shown) _row(i, home)],
                      ),
                    ],
                  ],
                ),
        ),
      ],
    );
  }

  static String _others() => isMacOS
      ? 'macOS shows some login items only in System Settings.'
      : isWindows
      ? 'Apps from the Microsoft Store are listed only in Windows Settings.'
      : 'System services are not listed.';

  Widget _row(StartupItem item, String home) => Padding(
    padding: const EdgeInsets.fromLTRB(20, 10, 14, 10),
    child: Row(
      children: [
        Expanded(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(
                children: [
                  Flexible(
                    child: Text(
                      item.name,
                      overflow: TextOverflow.ellipsis,
                      style: const TextStyle(color: Onyx.text),
                    ),
                  ),
                  if (item.missing) ...[
                    const SizedBox(width: 8),
                    const Tooltip(
                      message: 'It points to a program that is not there',
                      child: Tag('Program is gone', color: Onyx.amber),
                    ),
                  ],
                ],
              ),
              const SizedBox(height: 2),
              Text(
                [
                  switch (item.when) {
                    StartsWhen.signIn => 'When you sign in',
                    StartsWhen.schedule => 'On a schedule',
                    StartsWhen.needed => 'When needed',
                  },
                  if (item.program case final p?) shortPath(p, home),
                ].join(' · '),
                overflow: TextOverflow.ellipsis,
                style: const TextStyle(fontSize: 12, color: Onyx.textMuted),
              ),
            ],
          ),
        ),
        const SizedBox(width: 12),
        if (item.locked case final why?)
          Tooltip(
            message: 'Can only be viewed: $why',
            child: Text(
              item.enabled ? 'On' : 'Off',
              style: const TextStyle(color: Onyx.textMuted),
            ),
          )
        else
          Semantics(
            label: item.name,
            child: Switch(
              value: item.enabled,
              onChanged: _busy == null ? (on) => _switch(item, on) : null,
            ),
          ),
      ],
    ),
  );
}
