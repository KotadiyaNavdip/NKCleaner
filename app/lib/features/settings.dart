import 'package:file_selector/file_selector.dart';
import 'package:material_ui/material_ui.dart';

import '../src/rust/api/engine.dart' show ScanEvery;
import '../state/app_state.dart';
import '../state/background.dart';
import '../theme/onyx.dart';
import '../util/format.dart';
import '../util/platform.dart';
import '../widgets/common.dart';

class SettingsPage extends StatelessWidget {
  const SettingsPage({super.key});

  @override
  Widget build(BuildContext context) {
    final state = AppScope.of(context);
    final o = state.options;
    return ListView(
      padding: const EdgeInsets.only(bottom: 28),
      children: [
        const PageHeader(
          title: 'Settings',
          subtitle: 'Saved for next time. Scan again to apply changes.',
        ),
        _Section(
          title: 'Scan folders',
          icon: Icons.folder_special_outlined,
          description: 'Where to look for projects',
          child: _PathList(
            paths: o.roots,
            hint: 'Add a folder, e.g. ~/Projects',
            onChanged: (l) => state.updateOptions((o) => o.copyWith(roots: l)),
          ),
        ),
        _Section(
          title: 'Protected folders',
          icon: Icons.lock_outline,
          description:
              'Nothing in these folders is ever cleaned, caches included',
          child: _PathList(
            paths: o.protectedFolders,
            hint: 'Add a folder to protect',
            onChanged: (l) =>
                state.updateOptions((o) => o.copyWith(protectedFolders: l)),
          ),
        ),
        _Section(
          title: 'Not searched for projects',
          icon: Icons.block_outlined,
          description: 'Caches in these folders can still be listed',
          child: _PathList(
            paths: o.excludes,
            hint: 'Add a folder to skip',
            onChanged: (l) =>
                state.updateOptions((o) => o.copyWith(excludes: l)),
          ),
        ),
        _Section(
          title: 'Safety',
          icon: Icons.shield_outlined,
          description: 'Checks that keep your work safe',
          child: Column(
            children: [
              ListTile(
                title: const Text('Do not select projects edited in the last'),
                subtitle: Slider(
                  value: o.minAgeDays.toDouble(),
                  min: 0,
                  max: 90,
                  divisions: 18,
                  label: '${o.minAgeDays} days',
                  onChanged: (v) => state.updateOptions(
                    (o) => o.copyWith(minAgeDays: v.round()),
                  ),
                ),
                trailing: Tag('${o.minAgeDays} days'),
              ),
              SwitchListTile(
                title: const Text(
                  'Skip folders that contain git-tracked files',
                ),
                subtitle: const Text(
                  'Strongly recommended. A committed build/ folder is not build output.',
                ),
                value: o.checkGit,
                onChanged: (v) =>
                    state.updateOptions((o) => o.copyWith(checkGit: v)),
              ),
            ],
          ),
        ),
        _Section(
          title: 'What to scan',
          icon: Icons.tune,
          description: 'Projects, caches, system junk and installers',
          child: Column(
            children: [
              SwitchListTile(
                title: const Text('Project build artifacts'),
                value: o.includeProjects,
                onChanged: (v) =>
                    state.updateOptions((o) => o.copyWith(includeProjects: v)),
              ),
              SwitchListTile(
                title: const Text('Developer caches'),
                subtitle: Text(cacheExamples),
                value: o.includeCaches,
                onChanged: (v) =>
                    state.updateOptions((o) => o.copyWith(includeCaches: v)),
              ),
              SwitchListTile(
                title: const Text('System junk'),
                subtitle: const Text(
                  'Browser and app caches, old logs and temporary files',
                ),
                value: o.includeSystem,
                onChanged: (v) =>
                    state.updateOptions((o) => o.copyWith(includeSystem: v)),
              ),
              SwitchListTile(
                title: const Text('Installers and unfinished downloads'),
                subtitle: const Text(
                  'In Downloads, Documents, your home folder and on the Desktop',
                ),
                value: o.includeInstallers,
                onChanged: (v) => state.updateOptions(
                  (o) => o.copyWith(includeInstallers: v),
                ),
              ),
            ],
          ),
        ),
        _Section(
          title: 'In the background',
          icon: Icons.schedule,
          description: 'Look for things to clean, even without a window',
          child: Column(
            children: [
              SwitchListTile(
                title: const Text('Keep running when the window is closed'),
                subtitle: Text(
                  'NKCleaner stays in the $iconPlace. To end it, choose Quit there.',
                ),
                value: o.keepRunning,
                onChanged: state.keepRunning,
              ),
              SwitchListTile(
                title: const Text('Start when you sign in'),
                subtitle: const Text('Without opening the window'),
                value: o.keepRunning && (state.startsAtSignIn ?? false),
                onChanged: o.keepRunning && state.startsAtSignIn != null
                    ? state.startAtSignIn
                    : null,
              ),
              ListTile(
                enabled: o.keepRunning,
                title: const Text('Scan by itself'),
                subtitle: const Text(
                  'Only looks and never cleans. You get a message if there is '
                  '1 GB or more to clean. Starts after your first own scan.',
                ),
                trailing: SegmentedButton<ScanEvery>(
                  showSelectedIcon: false,
                  segments: [
                    for (final e in ScanEvery.values)
                      ButtonSegment(value: e, label: Text(e.label)),
                  ],
                  selected: {o.scanEvery},
                  onSelectionChanged: o.keepRunning
                      ? (s) {
                          state.updateOptions(
                            (o) => o.copyWith(scanEvery: s.single),
                          );
                          if (s.single != ScanEvery.never) {
                            Background.askToNotify();
                          }
                        }
                      : null,
                ),
              ),
            ],
          ),
        ),
        _Section(
          title: 'Custom rules',
          icon: Icons.rule,
          description: 'Teach NKCleaner new build folders',
          child: ListTile(
            leading: const Icon(Icons.rule),
            title: const Text('Add your own rules as TOML files'),
            subtitle: Text(
              '${shortPath('${state.home}/.config/nkcleaner/rules', state.home)}  ·  same format as the built-in rules',
            ),
          ),
        ),
      ],
    );
  }
}

class _Section extends StatelessWidget {
  const _Section({
    required this.title,
    required this.icon,
    required this.description,
    required this.child,
  });
  final String title;
  final IconData icon;
  final String description;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(32, 0, 32, 16),
      child: OnyxCard(
        padding: const EdgeInsets.only(top: 16, bottom: 8),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Padding(
              padding: const EdgeInsets.fromLTRB(18, 0, 18, 10),
              child: Row(
                children: [
                  IconSquare(icon, size: 38),
                  const SizedBox(width: 14),
                  Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        title,
                        style: const TextStyle(
                          fontWeight: FontWeight.w600,
                          fontSize: 15,
                          color: Onyx.text,
                        ),
                      ),
                      Text(
                        description,
                        style: const TextStyle(
                          fontSize: 12,
                          color: Onyx.textMuted,
                        ),
                      ),
                    ],
                  ),
                ],
              ),
            ),
            const Divider(indent: 18, endIndent: 18),
            const SizedBox(height: 4),
            child,
          ],
        ),
      ),
    );
  }
}

class _PathList extends StatefulWidget {
  const _PathList({
    required this.paths,
    required this.hint,
    required this.onChanged,
  });
  final List<String> paths;
  final String hint;
  final ValueChanged<List<String>> onChanged;

  @override
  State<_PathList> createState() => _PathListState();
}

class _PathListState extends State<_PathList> {
  final _controller = TextEditingController();

  void _addTyped(String home) {
    var p = _controller.text.trim();
    if (p.isEmpty) return;
    if (p.startsWith('~')) p = home + p.substring(1);
    if (isWindows) p = p.replaceAll('/', '\\');
    _add(p);
    _controller.clear();
  }

  void _add(String p) {
    if (!widget.paths.contains(p)) widget.onChanged([...widget.paths, p]);
  }

  Future<void> _choose(String home) async {
    final p = await getDirectoryPath(
      initialDirectory: home,
      confirmButtonText: 'Choose',
    );
    if (p != null && mounted) _add(p);
  }

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final home = AppScope.of(context).home;
    return Column(
      children: [
        for (final p in widget.paths)
          ListTile(
            dense: true,
            leading: const Icon(Icons.folder_outlined, color: Onyx.gold),
            title: Text(shortPath(p, home)),
            trailing: IconButton(
              icon: const Icon(Icons.close),
              onPressed: () =>
                  widget.onChanged(widget.paths.where((x) => x != p).toList()),
            ),
          ),
        Padding(
          padding: const EdgeInsets.fromLTRB(16, 4, 8, 8),
          child: Row(
            children: [
              Expanded(
                child: TextField(
                  controller: _controller,
                  decoration: InputDecoration(
                    hintText: widget.hint,
                    isDense: true,
                  ),
                  onSubmitted: (_) => _addTyped(home),
                ),
              ),
              IconButton(
                tooltip: 'Add',
                icon: const Icon(Icons.add),
                onPressed: () => _addTyped(home),
              ),
              IconButton(
                tooltip: 'Choose a folder',
                icon: const Icon(Icons.folder_open_outlined),
                onPressed: () => _choose(home),
              ),
            ],
          ),
        ),
      ],
    );
  }
}
