import 'package:flutter/foundation.dart' show kReleaseMode;
import 'package:material_ui/material_ui.dart';

import 'features/ai_tools.dart';
import 'features/apps.dart';
import 'features/caches.dart';
import 'features/dashboard.dart';
import 'features/disk.dart';
import 'features/history.dart';
import 'features/installers.dart';
import 'features/projects.dart';
import 'features/review.dart';
import 'features/settings.dart';
import 'features/startup.dart';
import 'features/status.dart';
import 'features/system_junk.dart';
import 'src/rust/api/engine.dart'
    show openFullDiskAccessSettings, refreshSignIn;
import 'src/rust/frb_generated.dart';
import 'state/app_state.dart';
import 'state/background.dart';
import 'theme/onyx.dart';
import 'util/format.dart';
import 'util/platform.dart';
import 'widgets/common.dart';

Future<void> main() async {
  await RustLib.init();
  final state = AppState();
  runApp(NKCleanerApp(state: state));
  await Background(state).start();
  // A build under development should not become what starts at sign-in.
  if (kReleaseMode) await refreshSignIn();
}

class NKCleanerApp extends StatelessWidget {
  const NKCleanerApp({super.key, required this.state});
  final AppState state;

  @override
  Widget build(BuildContext context) {
    final theme = Onyx.theme();
    return AppScope(
      state: state,
      child: MaterialApp(
        title: 'NKCleaner',
        debugShowCheckedModeBanner: false,
        theme: theme,
        darkTheme: theme,
        themeMode: ThemeMode.dark,
        home: const Shell(),
      ),
    );
  }
}

class Shell extends StatelessWidget {
  const Shell({super.key});

  @override
  Widget build(BuildContext context) {
    final state = AppScope.of(context);
    return Scaffold(
      body: Row(
        children: [
          const _Sidebar(),
          Expanded(
            child: Column(
              children: [
                if (state.configProblem case final problem?)
                  _ErrorBanner(
                    message: 'Cleaning is off until this is fixed: $problem',
                    action: 'Try again',
                    onAction: state.recheckConfig,
                  ),
                if (state.error case final error?)
                  _ErrorBanner(
                    message: error,
                    action: 'Dismiss',
                    onAction: state.dismissError,
                  ),
                Expanded(
                  child: AnimatedSwitcher(
                    duration: const Duration(milliseconds: 220),
                    switchInCurve: Curves.easeOutCubic,
                    transitionBuilder: (child, anim) => FadeTransition(
                      opacity: anim,
                      child: SlideTransition(
                        position: Tween(
                          begin: const Offset(0, 0.012),
                          end: Offset.zero,
                        ).animate(anim),
                        child: child,
                      ),
                    ),
                    child: KeyedSubtree(
                      key: ValueKey(state.page),
                      child: switch (state.page) {
                        AppPage.dashboard => const DashboardPage(),
                        AppPage.projects => const ProjectsPage(),
                        AppPage.caches => const CachesPage(),
                        AppPage.aiTools => const AiToolsPage(),
                        AppPage.systemJunk => const SystemJunkPage(),
                        AppPage.installers => const InstallersPage(),
                        AppPage.review => const ReviewPage(),
                        AppPage.disk => const DiskPage(),
                        AppPage.apps => const AppsPage(),
                        AppPage.startup => const StartupPage(),
                        AppPage.status => const StatusPage(),
                        AppPage.history => const HistoryPage(),
                        AppPage.settings => const SettingsPage(),
                      },
                    ),
                  ),
                ),
                if (state.selected.isNotEmpty &&
                    state.page != AppPage.disk &&
                    state.page != AppPage.apps &&
                    state.page != AppPage.startup &&
                    state.page != AppPage.status &&
                    state.page != AppPage.review &&
                    state.page != AppPage.dashboard)
                  const _SelectionBar(),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

class _Sidebar extends StatelessWidget {
  const _Sidebar();

  static const _groups =
      <(String, List<(AppPage, IconData, IconData, String)>)>[
        (
          'CLEAN',
          [
            (
              AppPage.dashboard,
              Icons.space_dashboard_outlined,
              Icons.space_dashboard,
              'Dashboard',
            ),
            (
              AppPage.projects,
              Icons.folder_copy_outlined,
              Icons.folder_copy,
              'Projects',
            ),
            (AppPage.caches, Icons.layers_outlined, Icons.layers, 'Caches'),
            (
              AppPage.aiTools,
              Icons.smart_toy_outlined,
              Icons.smart_toy,
              'AI tools',
            ),
            (
              AppPage.systemJunk,
              Icons.cleaning_services_outlined,
              Icons.cleaning_services,
              'System junk',
            ),
            (
              AppPage.installers,
              Icons.archive_outlined,
              Icons.archive,
              'Installers',
            ),
            (
              AppPage.review,
              Icons.fact_check_outlined,
              Icons.fact_check,
              'Review',
            ),
            (AppPage.history, Icons.history, Icons.history, 'History'),
          ],
        ),
        (
          'TOOLS',
          [
            (
              AppPage.disk,
              Icons.donut_large_outlined,
              Icons.donut_large,
              'Disk',
            ),
            (AppPage.apps, Icons.apps_outlined, Icons.apps, 'Apps'),
            (
              AppPage.startup,
              Icons.rocket_launch_outlined,
              Icons.rocket_launch,
              'Startup',
            ),
            (
              AppPage.status,
              Icons.monitor_heart_outlined,
              Icons.monitor_heart,
              'Status',
            ),
            (AppPage.settings, Icons.tune_outlined, Icons.tune, 'Settings'),
          ],
        ),
      ];

  @override
  Widget build(BuildContext context) {
    final state = AppScope.of(context);
    return Container(
      width: 236,
      decoration: const BoxDecoration(
        color: Onyx.sidebar,
        border: Border(right: BorderSide(color: Onyx.borderSoft)),
      ),
      padding: const EdgeInsets.fromLTRB(14, 22, 14, 16),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: 8),
            child: Row(
              children: [
                Container(
                  width: 38,
                  height: 38,
                  decoration: BoxDecoration(
                    gradient: Onyx.goldGradient,
                    borderRadius: BorderRadius.circular(11),
                    boxShadow: [
                      BoxShadow(
                        color: Onyx.gold.withValues(alpha: 0.25),
                        blurRadius: 16,
                        offset: const Offset(0, 4),
                      ),
                    ],
                  ),
                  child: const Icon(
                    Icons.auto_awesome,
                    size: 19,
                    color: Onyx.onGold,
                  ),
                ),
                const SizedBox(width: 12),
                const Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        'NKCleaner',
                        style: TextStyle(
                          fontSize: 16,
                          fontWeight: FontWeight.w600,
                          color: Onyx.text,
                          letterSpacing: -0.2,
                        ),
                      ),
                      Text(
                        'Developer cleanup',
                        style: TextStyle(fontSize: 11.5, color: Onyx.textFaint),
                      ),
                    ],
                  ),
                ),
              ],
            ),
          ),
          const SizedBox(height: 26),
          Expanded(
            child: ListView(
              padding: EdgeInsets.zero,
              children: [
                for (final (title, pages) in _groups) ...[
                  Padding(
                    padding: const EdgeInsets.only(left: 12, bottom: 8),
                    child: Text(title, style: Onyx.eyebrow),
                  ),
                  for (final p in pages)
                    _NavItem(
                      icon: p.$2,
                      selectedIcon: p.$3,
                      label: p.$4,
                      selected: state.page == p.$1,
                      badge: p.$1 == AppPage.review && state.selected.isNotEmpty
                          ? state.selected.length
                          : null,
                      onTap: () => state.go(p.$1),
                    ),
                  const SizedBox(height: 14),
                ],
              ],
            ),
          ),
          const SizedBox(height: 12),
          if (isMacOS) const _AccessCard(),
        ],
      ),
    );
  }
}

class _NavItem extends StatefulWidget {
  const _NavItem({
    required this.icon,
    required this.selectedIcon,
    required this.label,
    required this.selected,
    required this.onTap,
    this.badge,
  });
  final IconData icon;
  final IconData selectedIcon;
  final String label;
  final bool selected;
  final int? badge;
  final VoidCallback onTap;

  @override
  State<_NavItem> createState() => _NavItemState();
}

class _NavItemState extends State<_NavItem> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final sel = widget.selected;
    final fg = sel ? Onyx.gold : (_hover ? Onyx.text : Onyx.textMuted);
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 1),
      child: MouseRegion(
        cursor: SystemMouseCursors.click,
        onEnter: (_) => setState(() => _hover = true),
        onExit: (_) => setState(() => _hover = false),
        child: GestureDetector(
          onTap: widget.onTap,
          child: AnimatedContainer(
            duration: const Duration(milliseconds: 180),
            padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 9),
            decoration: BoxDecoration(
              gradient: sel
                  ? LinearGradient(
                      colors: [
                        Onyx.gold.withValues(alpha: 0.16),
                        Onyx.gold.withValues(alpha: 0.05),
                      ],
                    )
                  : null,
              color: sel
                  ? null
                  : (_hover ? Colors.white.withValues(alpha: 0.03) : null),
              borderRadius: BorderRadius.circular(Onyx.radiusSmall),
              border: Border.all(
                color: sel
                    ? Onyx.gold.withValues(alpha: 0.22)
                    : Colors.transparent,
              ),
            ),
            child: Row(
              children: [
                Icon(
                  sel ? widget.selectedIcon : widget.icon,
                  size: 19,
                  color: fg,
                ),
                const SizedBox(width: 12),
                Expanded(
                  child: Text(
                    widget.label,
                    style: TextStyle(
                      color: fg,
                      fontSize: 13.5,
                      fontWeight: sel ? FontWeight.w600 : FontWeight.w500,
                    ),
                  ),
                ),
                if (widget.badge != null)
                  Container(
                    padding: const EdgeInsets.symmetric(
                      horizontal: 7,
                      vertical: 2,
                    ),
                    decoration: BoxDecoration(
                      color: Onyx.coral,
                      borderRadius: BorderRadius.circular(10),
                    ),
                    child: Text(
                      '${widget.badge}',
                      style: const TextStyle(
                        color: Colors.white,
                        fontSize: 11,
                        fontWeight: FontWeight.w700,
                      ),
                    ),
                  ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

/// Full Disk Access status at the bottom of the sidebar.
class _AccessCard extends StatelessWidget {
  const _AccessCard();

  @override
  Widget build(BuildContext context) {
    final state = AppScope.of(context);
    final on = state.fullDiskAccess;
    return OnyxCard(
      radius: Onyx.radiusSmall,
      padding: const EdgeInsets.all(14),
      onTap: on ? null : openFullDiskAccessSettings,
      child: Row(
        children: [
          StatusDot(on ? Onyx.green : Onyx.amber, glow: true),
          const SizedBox(width: 10),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                const Text(
                  'Full Disk Access',
                  style: TextStyle(
                    fontSize: 12.5,
                    fontWeight: FontWeight.w500,
                    color: Onyx.text,
                  ),
                ),
                Text(
                  on ? 'On · full scan' : 'Off · tap to allow',
                  style: TextStyle(
                    fontSize: 11.5,
                    color: on ? Onyx.textFaint : Onyx.amber,
                  ),
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

class _ErrorBanner extends StatelessWidget {
  const _ErrorBanner({
    required this.message,
    required this.action,
    required this.onAction,
  });
  final String message;
  final String action;
  final VoidCallback onAction;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(32, 16, 32, 0),
      child: OnyxCard(
        color: Onyx.coral.withValues(alpha: 0.08),
        borderColor: Onyx.coral.withValues(alpha: 0.3),
        padding: const EdgeInsets.fromLTRB(16, 10, 8, 10),
        child: Row(
          children: [
            const Icon(Icons.error_outline, color: Onyx.coral),
            const SizedBox(width: 12),
            Expanded(
              child: Text(message, style: const TextStyle(color: Onyx.text)),
            ),
            TextButton(onPressed: onAction, child: Text(action)),
          ],
        ),
      ),
    );
  }
}

/// Floating bar that follows the user across pages while items are selected.
class _SelectionBar extends StatelessWidget {
  const _SelectionBar();

  @override
  Widget build(BuildContext context) {
    final state = AppScope.of(context);
    return Padding(
      padding: const EdgeInsets.fromLTRB(32, 0, 32, 20),
      child: Container(
        padding: const EdgeInsets.fromLTRB(20, 10, 10, 10),
        decoration: BoxDecoration(
          color: Onyx.raised,
          borderRadius: BorderRadius.circular(Onyx.radius),
          border: Border.all(color: Onyx.gold.withValues(alpha: 0.22)),
          boxShadow: const [
            BoxShadow(
              color: Colors.black54,
              blurRadius: 30,
              offset: Offset(0, 10),
            ),
          ],
        ),
        child: Row(
          children: [
            const IconSquare(Icons.checklist_rtl, size: 36),
            const SizedBox(width: 14),
            Expanded(
              child: Text.rich(
                TextSpan(
                  children: [
                    TextSpan(
                      text: '${state.selected.length} selected',
                      style: const TextStyle(
                        fontWeight: FontWeight.w600,
                        color: Onyx.text,
                      ),
                    ),
                    const TextSpan(
                      text: '  ·  ready to free  ',
                      style: TextStyle(color: Onyx.textMuted),
                    ),
                    TextSpan(
                      text: formatBytes(state.selectedBytes),
                      style: const TextStyle(
                        fontWeight: FontWeight.w600,
                        color: Onyx.gold,
                      ),
                    ),
                  ],
                ),
                style: const TextStyle(fontFeatures: Onyx.tabular),
              ),
            ),
            TextButton(
              onPressed: () => state.setSelected(state.selectedItems, false),
              child: const Text('Clear'),
            ),
            const SizedBox(width: 6),
            GoldButton(
              label: 'Review',
              icon: Icons.arrow_forward,
              compact: true,
              onPressed: () => state.go(AppPage.review),
            ),
          ],
        ),
      ),
    );
  }
}
