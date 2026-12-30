import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../src/rust/api/engine.dart';
import '../state/app_state.dart';
import '../theme/onyx.dart';
import '../util/format.dart';
import '../util/platform.dart';
import '../util/user.dart';
import '../widgets/common.dart';

class DashboardPage extends StatelessWidget {
  const DashboardPage({super.key});

  @override
  Widget build(BuildContext context) {
    final state = AppScope.of(context);
    return LayoutBuilder(
      builder: (context, box) {
        final wide = box.maxWidth >= 1080;
        const gap = SizedBox(width: 20, height: 20);

        final leftLower = <Widget>[
          if (state.hasResults) ...[
            const _RiskTiles(),
            gap,
            const _Breakdown(),
          ] else
            const _HowItWorks(),
        ];
        final rightLower = <Widget>[const _Storage(), gap, const _Activity()];

        return ListView(
          padding: const EdgeInsets.fromLTRB(32, 28, 32, 32),
          children: [
            Center(
              child: ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: 1240),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    const _Greeting(),
                    const SizedBox(height: 24),
                    if (!state.fullDiskAccess) ...[
                      const _FullDiskAccessBanner(),
                      gap,
                    ],
                    const _Hero(),
                    gap,
                    const _QuickActions(),
                    const SizedBox(height: 12),
                    if (wide)
                      Row(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Expanded(
                            flex: 7,
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.stretch,
                              children: leftLower,
                            ),
                          ),
                          gap,
                          Expanded(
                            flex: 5,
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.stretch,
                              children: rightLower,
                            ),
                          ),
                        ],
                      )
                    else ...[
                      ...leftLower,
                      gap,
                      ...rightLower,
                    ],
                  ],
                ),
              ),
            ),
          ],
        );
      },
    );
  }
}

// ---------------------------------------------------------------- header

class _Greeting extends StatelessWidget {
  const _Greeting();

  @override
  Widget build(BuildContext context) {
    final state = AppScope.of(context);
    final main = _mainVolume(state);
    return Row(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Expanded(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(
                '${greeting()},',
                style: const TextStyle(fontSize: 15, color: Onyx.textMuted),
              ),
              const SizedBox(height: 2),
              Text(
                userFirstName,
                style: const TextStyle(
                  fontSize: 36,
                  fontWeight: FontWeight.w400,
                  letterSpacing: -0.8,
                  color: Onyx.text,
                  height: 1.15,
                ),
              ),
              const SizedBox(height: 6),
              Row(
                children: [
                  Icon(
                    isWindows
                        ? Icons.laptop_windows_outlined
                        : Icons.laptop_mac_outlined,
                    size: 15,
                    color: Onyx.textFaint,
                  ),
                  const SizedBox(width: 6),
                  Text(
                    main == null
                        ? 'Developer cleanup'
                        : '${_volumeName(main)} · ${formatBytes(main.availableBytes)} free',
                    style: const TextStyle(
                      fontSize: 13,
                      color: Onyx.textMuted,
                      fontFeatures: Onyx.tabular,
                    ),
                  ),
                ],
              ),
            ],
          ),
        ),
        _RoundIcon(
          icon: Icons.history,
          tooltip: 'History',
          dot: state.lastFreed != null,
          onTap: () => state.go(AppPage.history),
        ),
        const SizedBox(width: 10),
        _RoundIcon(
          icon: Icons.tune,
          tooltip: 'Settings',
          onTap: () => state.go(AppPage.settings),
        ),
        const SizedBox(width: 12),
        Container(
          width: 46,
          height: 46,
          padding: const EdgeInsets.all(1.5),
          decoration: const BoxDecoration(
            shape: BoxShape.circle,
            gradient: Onyx.goldGradient,
          ),
          child: Container(
            alignment: Alignment.center,
            decoration: const BoxDecoration(
              shape: BoxShape.circle,
              color: Onyx.raised,
            ),
            child: Text(
              userInitials,
              style: const TextStyle(
                color: Onyx.gold,
                fontWeight: FontWeight.w600,
                fontSize: 14,
              ),
            ),
          ),
        ),
      ],
    );
  }
}

class _RoundIcon extends StatelessWidget {
  const _RoundIcon({
    required this.icon,
    required this.tooltip,
    required this.onTap,
    this.dot = false,
  });
  final IconData icon;
  final String tooltip;
  final VoidCallback onTap;
  final bool dot;

  @override
  Widget build(BuildContext context) {
    return Tooltip(
      message: tooltip,
      child: Stack(
        children: [
          Material(
            color: Onyx.card,
            shape: const CircleBorder(side: BorderSide(color: Onyx.border)),
            clipBehavior: Clip.antiAlias,
            child: InkWell(
              onTap: onTap,
              child: SizedBox(
                width: 44,
                height: 44,
                child: Icon(icon, size: 20, color: Onyx.text),
              ),
            ),
          ),
          if (dot)
            const Positioned(
              right: 10,
              top: 10,
              child: StatusDot(Onyx.coral, size: 7),
            ),
        ],
      ),
    );
  }
}

class _FullDiskAccessBanner extends StatelessWidget {
  const _FullDiskAccessBanner();

  @override
  Widget build(BuildContext context) {
    final state = AppScope.of(context);
    return OnyxCard(
      color: Onyx.amber.withValues(alpha: 0.06),
      borderColor: Onyx.amber.withValues(alpha: 0.25),
      padding: const EdgeInsets.fromLTRB(18, 14, 14, 14),
      child: Row(
        children: [
          const IconSquare(Icons.lock_outline, color: Onyx.amber, size: 38),
          const SizedBox(width: 14),
          const Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  'Full Disk Access is off',
                  style: TextStyle(
                    fontWeight: FontWeight.w600,
                    color: Onyx.text,
                  ),
                ),
                SizedBox(height: 2),
                Text(
                  'Without it, macOS hides some folders and the scan may miss caches. NKCleaner measures files, and compares what is in them only when you look for duplicates.',
                  style: TextStyle(fontSize: 12.5, color: Onyx.textMuted),
                ),
              ],
            ),
          ),
          const SizedBox(width: 12),
          TextButton(
            onPressed: state.recheckFullDiskAccess,
            child: const Text('Check again'),
          ),
          const SizedBox(width: 6),
          OutlinedButton(
            onPressed: openFullDiskAccessSettings,
            child: const Text('Open Settings'),
          ),
        ],
      ),
    );
  }
}

// ---------------------------------------------------------------- hero

class _Hero extends StatefulWidget {
  const _Hero();

  @override
  State<_Hero> createState() => _HeroState();
}

class _HeroState extends State<_Hero> {
  RiskLevel _scope = RiskLevel.safe;

  @override
  Widget build(BuildContext context) {
    final state = AppScope.of(context);
    final main = _mainVolume(state);
    final used = main == null ? 0 : main.totalBytes - main.availableBytes;
    final usedFraction = main == null || main.totalBytes == 0
        ? 0.0
        : used / main.totalBytes;
    final freeing = state.hasResults && !state.scanning
        ? state.selectedBytes
        : 0;

    final (String eyebrow, Widget headline, Widget caption) = _top(state);

    return OnyxCard(
      gradient: Onyx.heroGradient,
      borderColor: Onyx.gold.withValues(alpha: 0.14),
      radius: 26,
      padding: const EdgeInsets.fromLTRB(28, 24, 28, 20),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              if (state.scanning) ...[
                const _Pulse(),
                const SizedBox(width: 10),
              ],
              Text(eyebrow, style: Onyx.eyebrow),
              const Spacer(),
              if (state.hasResults && !state.scanning)
                _ScopePills(
                  value: _scope,
                  onChanged: (v) => setState(() => _scope = v),
                ),
            ],
          ),
          const SizedBox(height: 14),
          Row(
            crossAxisAlignment: CrossAxisAlignment.center,
            children: [
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [headline, const SizedBox(height: 10), caption],
                ),
              ),
              if (main != null) ...[
                const SizedBox(width: 24),
                _DiskRing(
                  used: usedFraction,
                  freeing: main.totalBytes == 0
                      ? 0
                      : math.min(freeing, used) / main.totalBytes,
                  label: _volumeName(main),
                ),
              ],
            ],
          ),
          const SizedBox(height: 20),
          Row(children: _stats(state)),
          const SizedBox(height: 18),
          const Divider(color: Onyx.border),
          const SizedBox(height: 14),
          _footer(state),
        ],
      ),
    );
  }

  (String, Widget, Widget) _top(AppState state) {
    if (state.scanning) {
      return (
        'SCANNING',
        BigBytes(state.recoverable(RiskLevel.safe), suffix: ' found so far'),
        const SizedBox(width: 360, child: LinearProgressIndicator()),
      );
    }
    if (!state.hasResults) {
      return (
        'READY WHEN YOU ARE',
        ShaderMask(
          shaderCallback: Onyx.goldGradient.createShader,
          child: const Text(
            'Find what’s taking space',
            style: TextStyle(
              fontSize: 44,
              fontWeight: FontWeight.w200,
              letterSpacing: -1.2,
              color: Colors.white,
              height: 1.1,
            ),
          ),
        ),
        Text(
          'Build output and developer caches in '
          '${state.options.roots.map((r) => shortPath(r, state.home)).join(', ')}. '
          'Nothing is removed until you review it.',
          style: const TextStyle(color: Onyx.textMuted, height: 1.45),
        ),
      );
    }
    final amount = state.recoverable(_scope);
    final more =
        state.recoverable(RiskLevel.caution) -
        state.recoverable(RiskLevel.safe);
    return (
      'RECOVERABLE NOW',
      BigBytes(amount),
      Wrap(
        spacing: 10,
        runSpacing: 6,
        crossAxisAlignment: WrapCrossAlignment.center,
        children: [
          Tag(
            '${formatBytes(state.selectedBytes)} selected',
            color: Onyx.green,
            icon: Icons.check,
          ),
          Text(
            _scope == RiskLevel.safe && more > 0
                ? '+${formatBytes(more)} with caution items'
                : _scope == RiskLevel.safe
                ? 'safe to remove, rebuilt on demand'
                : 'includes items that need a re-download',
            style: const TextStyle(fontSize: 13, color: Onyx.textMuted),
          ),
        ],
      ),
    );
  }

  List<Widget> _stats(AppState state) {
    final s = state.summary;
    final List<(String, String, AppPage?)> stats;
    if (state.scanning) {
      stats = [
        (formatCount(state.dirsScanned), 'Folders scanned', null),
        (formatCount(state.projects.length), 'Projects found', null),
        (formatCount(state.candidates.length), 'Items found', null),
      ];
    } else if (!state.hasResults) {
      stats = [
        (
          state.volumes.isEmpty
              ? '—'
              : formatBytes(_mainVolume(state)!.availableBytes),
          'Free on disk',
          null,
        ),
        ('${state.options.roots.length}', 'Scan folders', AppPage.settings),
        (formatBytes(state.freedTotal), 'Freed so far', AppPage.history),
      ];
    } else {
      stats = [
        (
          formatCount(s?.projects ?? state.projects.length),
          'Projects',
          AppPage.projects,
        ),
        (formatCount(state.caches.length), 'Caches', AppPage.caches),
        (formatCount(state.selected.length), 'Selected', AppPage.review),
      ];
    }
    return [
      for (var i = 0; i < stats.length; i++) ...[
        if (i > 0) const SizedBox(width: 12),
        Expanded(
          child: StatTile(
            value: stats[i].$1,
            label: stats[i].$2,
            onTap: stats[i].$3 == null ? null : () => state.go(stats[i].$3!),
          ),
        ),
      ],
    ];
  }

  Widget _footer(AppState state) {
    final s = state.summary;
    final Color dot;
    final Widget text;
    final List<Widget> actions;
    if (state.scanning) {
      dot = Onyx.gold;
      text = Text(
        shortPath(state.currentPath, state.home),
        maxLines: 1,
        overflow: TextOverflow.ellipsis,
        style: const TextStyle(fontSize: 13, color: Onyx.textMuted),
      );
      actions = [
        OutlinedButton(
          onPressed: state.cancelScan,
          child: const Text('Cancel'),
        ),
      ];
    } else if (!state.hasResults) {
      dot = Onyx.green;
      text = Text(
        'Items go to the $trashName by default, so you can put them back.',
        style: const TextStyle(fontSize: 13, color: Onyx.textMuted),
      );
      actions = [
        GoldButton(
          label: 'Scan',
          icon: Icons.search,
          onPressed: state.startScan,
        ),
      ];
    } else {
      dot = Onyx.green;
      text = Text.rich(
        TextSpan(
          children: [
            TextSpan(
              text: s == null
                  ? 'Scan results'
                  : 'Scanned ${formatCount(s.dirsScanned)} folders',
              style: const TextStyle(
                color: Onyx.text,
                fontWeight: FontWeight.w600,
              ),
            ),
            if (s != null)
              TextSpan(
                text:
                    ' in ${(s.durationMs / 1000).toStringAsFixed(1)} s'
                    '${s.cancelled ? ' · cancelled' : ''}'
                    '${s.unreadableDirs > 0 ? ' · ${s.unreadableDirs} unreadable' : ''}',
              ),
          ],
        ),
        maxLines: 1,
        overflow: TextOverflow.ellipsis,
        style: const TextStyle(
          fontSize: 13,
          color: Onyx.textMuted,
          fontFeatures: Onyx.tabular,
        ),
      );
      actions = [
        TextButton.icon(
          onPressed: state.startScan,
          icon: const Icon(Icons.refresh, size: 18),
          label: const Text('Scan again'),
        ),
        const SizedBox(width: 8),
        GoldButton(
          label: 'Review ${formatBytes(state.selectedBytes)}',
          icon: Icons.auto_awesome,
          onPressed: state.selected.isEmpty
              ? null
              : () => state.go(AppPage.review),
        ),
      ];
    }
    return Row(
      children: [
        StatusDot(dot, glow: true),
        const SizedBox(width: 10),
        Expanded(child: text),
        const SizedBox(width: 12),
        ...actions,
      ],
    );
  }
}

/// Safe / + Caution / All, like the Week / Month / Year toggle.
class _ScopePills extends StatelessWidget {
  const _ScopePills({required this.value, required this.onChanged});
  final RiskLevel value;
  final ValueChanged<RiskLevel> onChanged;

  @override
  Widget build(BuildContext context) {
    const options = [
      (RiskLevel.safe, 'Safe'),
      (RiskLevel.caution, '+ Caution'),
      (RiskLevel.review, 'All'),
    ];
    return Container(
      padding: const EdgeInsets.all(3),
      decoration: BoxDecoration(
        color: Colors.black.withValues(alpha: 0.3),
        borderRadius: BorderRadius.circular(20),
        border: Border.all(color: Onyx.border),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          for (final o in options)
            GestureDetector(
              onTap: () => onChanged(o.$1),
              child: MouseRegion(
                cursor: SystemMouseCursors.click,
                child: AnimatedContainer(
                  duration: const Duration(milliseconds: 180),
                  padding: const EdgeInsets.symmetric(
                    horizontal: 14,
                    vertical: 6,
                  ),
                  decoration: BoxDecoration(
                    color: o.$1 == value
                        ? Onyx.gold.withValues(alpha: 0.16)
                        : Colors.transparent,
                    borderRadius: BorderRadius.circular(16),
                  ),
                  child: Text(
                    o.$2,
                    style: TextStyle(
                      fontSize: 12.5,
                      fontWeight: FontWeight.w500,
                      color: o.$1 == value ? Onyx.gold : Onyx.textMuted,
                    ),
                  ),
                ),
              ),
            ),
        ],
      ),
    );
  }
}

/// Disk usage ring; the selected bytes show as a lighter segment at the end.
class _DiskRing extends StatelessWidget {
  const _DiskRing({
    required this.used,
    required this.freeing,
    required this.label,
  });
  final double used;
  final double freeing;
  final String label;

  @override
  Widget build(BuildContext context) {
    final after = (used - freeing).clamp(0.0, 1.0);
    // Only promise a new percentage when it would visibly change.
    final changes = (after * 100).round() != (used * 100).round();
    return TweenAnimationBuilder<double>(
      tween: Tween(end: after),
      duration: const Duration(milliseconds: 700),
      curve: Curves.easeOutCubic,
      builder: (context, a, _) => SizedBox(
        width: 150,
        height: 150,
        child: CustomPaint(
          painter: _RingPainter(used: used, after: a),
          child: Center(
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                Text(
                  '${(used * 100).round()}%',
                  style: const TextStyle(
                    fontSize: 28,
                    fontWeight: FontWeight.w300,
                    color: Onyx.text,
                    fontFeatures: Onyx.tabular,
                  ),
                ),
                Text(
                  changes ? '→ ${(after * 100).round()}% after' : 'used',
                  style: TextStyle(
                    fontSize: 11.5,
                    color: changes ? Onyx.green : Onyx.textMuted,
                    fontFeatures: Onyx.tabular,
                  ),
                ),
                const SizedBox(height: 2),
                SizedBox(
                  width: 96,
                  child: Text(
                    label,
                    textAlign: TextAlign.center,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(
                      fontSize: 10.5,
                      color: Onyx.textFaint,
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

class _RingPainter extends CustomPainter {
  _RingPainter({required this.used, required this.after});
  final double used;
  final double after;

  @override
  void paint(Canvas canvas, Size size) {
    const stroke = 10.0;
    final rect = Offset.zero & size;
    final arc = rect.deflate(stroke / 2);
    const start = -math.pi / 2;
    final track = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = stroke
      ..color = Colors.white.withValues(alpha: 0.06);
    canvas.drawArc(arc, 0, math.pi * 2, false, track);

    // Space that a cleanup would free.
    if (used > after) {
      canvas.drawArc(
        arc,
        start,
        math.pi * 2 * used,
        false,
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = stroke
          ..strokeCap = StrokeCap.round
          ..color = Onyx.green.withValues(alpha: 0.55),
      );
    }
    if (after > 0) {
      canvas.drawArc(
        arc,
        start,
        math.pi * 2 * after,
        false,
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = stroke
          ..strokeCap = StrokeCap.round
          ..shader = const SweepGradient(
            startAngle: 0,
            endAngle: math.pi * 2,
            transform: GradientRotation(-math.pi / 2),
            colors: [Onyx.goldDeep, Onyx.gold, Onyx.goldBright],
          ).createShader(rect),
      );
    }
  }

  @override
  bool shouldRepaint(_RingPainter old) =>
      old.used != used || old.after != after;
}

class _Pulse extends StatefulWidget {
  const _Pulse();

  @override
  State<_Pulse> createState() => _PulseState();
}

class _PulseState extends State<_Pulse> with SingleTickerProviderStateMixin {
  late final _c = AnimationController(
    vsync: this,
    duration: const Duration(milliseconds: 1100),
  )..repeat(reverse: true);

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => FadeTransition(
    opacity: Tween(begin: 0.35, end: 1.0).animate(_c),
    child: const StatusDot(Onyx.gold, glow: true),
  );
}

// ---------------------------------------------------------------- actions

class _QuickActions extends StatelessWidget {
  const _QuickActions();

  @override
  Widget build(BuildContext context) {
    final state = AppScope.of(context);
    final ready = state.hasResults && !state.scanning;
    final actions = [
      (
        Icons.radar,
        'Scan now',
        state.scanning ? 'Scan in progress' : 'Find build output',
        state.scanning ? null : state.startScan,
        true,
      ),
      (
        Icons.verified_outlined,
        'Select safe',
        'Pick every safe item',
        ready ? () => state.selectUpTo(RiskLevel.safe) : null,
        false,
      ),
      (
        Icons.layers_outlined,
        'Caches',
        isMacOS ? 'Xcode, Gradle, npm…' : 'Gradle, npm, Cargo…',
        () => state.go(AppPage.caches),
        false,
      ),
      (
        Icons.create_new_folder_outlined,
        'Scan folders',
        state.options.roots.length == 1
            ? '1 folder'
            : '${state.options.roots.length} folders',
        () => state.go(AppPage.settings),
        false,
      ),
    ];
    return LayoutBuilder(
      builder: (context, box) {
        final perRow = box.maxWidth >= 760 ? 4 : 2;
        final w = (box.maxWidth - 14 * (perRow - 1)) / perRow;
        return Wrap(
          spacing: 14,
          runSpacing: 14,
          children: [
            for (final a in actions)
              SizedBox(
                width: w,
                child: _QuickAction(
                  icon: a.$1,
                  label: a.$2,
                  caption: a.$3,
                  onTap: a.$4,
                  primary: a.$5,
                ),
              ),
          ],
        );
      },
    );
  }
}

class _QuickAction extends StatelessWidget {
  const _QuickAction({
    required this.icon,
    required this.label,
    required this.caption,
    required this.onTap,
    required this.primary,
  });
  final IconData icon;
  final String label;
  final String caption;
  final VoidCallback? onTap;
  final bool primary;

  @override
  Widget build(BuildContext context) {
    final enabled = onTap != null;
    return Opacity(
      opacity: enabled ? 1 : 0.45,
      child: OnyxCard(
        onTap: onTap,
        padding: const EdgeInsets.all(14),
        radius: 18,
        child: Row(
          children: [
            Container(
              width: 46,
              height: 46,
              decoration: BoxDecoration(
                gradient: primary ? Onyx.goldGradient : null,
                color: primary ? null : Onyx.raised,
                borderRadius: BorderRadius.circular(14),
                border: primary ? null : Border.all(color: Onyx.border),
                boxShadow: primary
                    ? [
                        BoxShadow(
                          color: Onyx.gold.withValues(alpha: 0.25),
                          blurRadius: 16,
                          offset: const Offset(0, 4),
                        ),
                      ]
                    : null,
              ),
              child: Icon(
                icon,
                size: 21,
                color: primary ? Onyx.onGold : Onyx.gold,
              ),
            ),
            const SizedBox(width: 14),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    label,
                    style: const TextStyle(
                      fontWeight: FontWeight.w600,
                      color: Onyx.text,
                    ),
                  ),
                  const SizedBox(height: 2),
                  Text(
                    caption,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(fontSize: 12, color: Onyx.textMuted),
                  ),
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }
}

// ---------------------------------------------------------------- lower

class _RiskTiles extends StatelessWidget {
  const _RiskTiles();

  @override
  Widget build(BuildContext context) {
    final state = AppScope.of(context);
    final tiles = [
      (
        Onyx.green,
        'Safe',
        state.bytesAt(RiskLevel.safe),
        'Selected for you',
        Onyx.green,
      ),
      (
        Onyx.amber,
        'Caution',
        state.bytesAt(RiskLevel.caution),
        'Needs a re-download',
        Onyx.amber,
      ),
      (
        Onyx.violet,
        'Review',
        state.bytesAt(RiskLevel.review),
        'Check before removing',
        Onyx.textMuted,
      ),
      (
        Onyx.coral,
        'Recent or kept',
        state.recentBytes + state.keptBytes,
        '${formatBytes(state.recentBytes)} in recent projects, yours to pick',
        Onyx.textMuted,
      ),
    ];
    Widget tile(int i) {
      final t = tiles[i];
      return OnyxCard(
        onTap: () => state.go(AppPage.projects),
        padding: const EdgeInsets.fromLTRB(18, 16, 18, 16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Row(
              children: [
                StatusDot(t.$1),
                const SizedBox(width: 8),
                Text(
                  t.$2,
                  style: const TextStyle(fontSize: 13, color: Onyx.text),
                ),
              ],
            ),
            const SizedBox(height: 10),
            BigBytes(t.$3, size: 32),
            const SizedBox(height: 4),
            Text(t.$4, style: TextStyle(fontSize: 12, color: t.$5)),
          ],
        ),
      );
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        SectionHeader(
          'Space by risk',
          action: 'View projects',
          onAction: () => state.go(AppPage.projects),
        ),
        Row(
          children: [
            Expanded(child: tile(0)),
            const SizedBox(width: 14),
            Expanded(child: tile(1)),
          ],
        ),
        const SizedBox(height: 14),
        Row(
          children: [
            Expanded(child: tile(2)),
            const SizedBox(width: 14),
            Expanded(child: tile(3)),
          ],
        ),
      ],
    );
  }
}

class _Breakdown extends StatelessWidget {
  const _Breakdown();

  static IconData _icon(String key) => switch (key) {
    'Developer caches' => Icons.layers_outlined,
    'AI tools' => Icons.smart_toy_outlined,
    'Installers' => Icons.archive_outlined,
    'System junk' => Icons.cleaning_services_outlined,
    'flutter' || 'pub' => Icons.flutter_dash,
    'node' || 'npm' || 'yarn' || 'pnpm' => Icons.javascript,
    'xcode' || 'swiftpm' || 'cocoapods' => Icons.apple,
    'gradle' || 'maven' => Icons.android,
    'rust' || 'cargo' => Icons.settings_suggest_outlined,
    'python' || 'pip' => Icons.terminal,
    _ => Icons.folder_outlined,
  };

  @override
  Widget build(BuildContext context) {
    final state = AppScope.of(context);
    final data = state.breakdown.entries.take(6).toList();
    final counts = state.breakdownCounts;
    if (data.isEmpty) return const SizedBox.shrink();
    final total = state.breakdown.values.fold<int>(0, (a, b) => a + b);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        SectionHeader(
          'Where the space is',
          action: 'Projects',
          onAction: () => state.go(AppPage.projects),
        ),
        CardList(
          children: [
            for (final e in data)
              Padding(
                padding: const EdgeInsets.fromLTRB(16, 14, 18, 16),
                child: Column(
                  children: [
                    Row(
                      children: [
                        IconSquare(_icon(e.key), size: 40),
                        const SizedBox(width: 14),
                        Expanded(
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              Text(
                                ecosystemName(e.key),
                                style: const TextStyle(
                                  fontWeight: FontWeight.w600,
                                  color: Onyx.text,
                                ),
                              ),
                              Text(
                                '${counts[e.key] ?? 0} items · ${formatBytes(e.value)}',
                                style: const TextStyle(
                                  fontSize: 12,
                                  color: Onyx.textMuted,
                                  fontFeatures: Onyx.tabular,
                                ),
                              ),
                            ],
                          ),
                        ),
                        Column(
                          crossAxisAlignment: CrossAxisAlignment.end,
                          children: [
                            Text(
                              '${total == 0 ? 0 : (e.value * 100 / total).round()}%',
                              style: const TextStyle(
                                fontSize: 17,
                                fontWeight: FontWeight.w500,
                                color: Onyx.text,
                                fontFeatures: Onyx.tabular,
                              ),
                            ),
                            const Text(
                              'of total',
                              style: TextStyle(
                                fontSize: 11,
                                color: Onyx.textFaint,
                              ),
                            ),
                          ],
                        ),
                      ],
                    ),
                    const SizedBox(height: 12),
                    UsageBar(fraction: total == 0 ? 0 : e.value / total),
                  ],
                ),
              ),
          ],
        ),
      ],
    );
  }
}

class _HowItWorks extends StatelessWidget {
  const _HowItWorks();

  @override
  Widget build(BuildContext context) {
    final steps = [
      (
        Icons.travel_explore,
        'Discover',
        'Finds projects by their marker files: pubspec.yaml, Cargo.toml, package.json and more.',
      ),
      (
        Icons.shield_outlined,
        'Check',
        'Keeps anything git-tracked or in use. Recent projects wait for you to pick them.',
      ),
      (
        Icons.fact_check_outlined,
        'Review',
        'Safe items are picked for you. Caution and review items wait for you.',
      ),
      (
        Icons.auto_delete_outlined,
        'Clean',
        'Moves items to the $trashName and records every action in the history.',
      ),
    ];
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const SectionHeader('How it works'),
        CardList(
          children: [
            for (var i = 0; i < steps.length; i++)
              Padding(
                padding: const EdgeInsets.fromLTRB(16, 14, 18, 14),
                child: Row(
                  children: [
                    IconSquare(steps[i].$1, size: 40),
                    const SizedBox(width: 14),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text(
                            '${i + 1}.  ${steps[i].$2}',
                            style: const TextStyle(
                              fontWeight: FontWeight.w600,
                              color: Onyx.text,
                            ),
                          ),
                          const SizedBox(height: 2),
                          Text(
                            steps[i].$3,
                            style: const TextStyle(
                              fontSize: 12.5,
                              color: Onyx.textMuted,
                              height: 1.35,
                            ),
                          ),
                        ],
                      ),
                    ),
                  ],
                ),
              ),
          ],
        ),
      ],
    );
  }
}

class _Storage extends StatelessWidget {
  const _Storage();

  @override
  Widget build(BuildContext context) {
    final state = AppScope.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        SectionHeader('Storage', count: state.volumes.length),
        if (state.volumes.isEmpty)
          const OnyxCard(
            child: Text(
              'No volumes found.',
              style: TextStyle(color: Onyx.textMuted),
            ),
          )
        else
          CardList(
            children: [
              for (final v in state.volumes)
                Padding(
                  padding: const EdgeInsets.fromLTRB(16, 14, 18, 16),
                  child: Builder(
                    builder: (context) {
                      final usedFraction = v.totalBytes == 0
                          ? 0.0
                          : 1 - v.availableBytes / v.totalBytes;
                      final low =
                          v.totalBytes > 0 &&
                          v.availableBytes / v.totalBytes < 0.1;
                      return Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Row(
                            children: [
                              IconSquare(
                                v.removable
                                    ? Icons.usb
                                    : Icons.storage_outlined,
                                size: 40,
                                color: low ? Onyx.coral : Onyx.gold,
                              ),
                              const SizedBox(width: 14),
                              Expanded(
                                child: Column(
                                  crossAxisAlignment: CrossAxisAlignment.start,
                                  children: [
                                    Text(
                                      _volumeName(v),
                                      overflow: TextOverflow.ellipsis,
                                      style: const TextStyle(
                                        fontWeight: FontWeight.w600,
                                        color: Onyx.text,
                                      ),
                                    ),
                                    Text(
                                      '${formatBytes(v.availableBytes)} free of ${formatBytes(v.totalBytes)}',
                                      style: const TextStyle(
                                        fontSize: 12,
                                        color: Onyx.textMuted,
                                        fontFeatures: Onyx.tabular,
                                      ),
                                    ),
                                  ],
                                ),
                              ),
                              Tag(
                                low ? 'Low space' : v.fileSystem,
                                color: low ? Onyx.coral : Onyx.textMuted,
                              ),
                            ],
                          ),
                          const SizedBox(height: 12),
                          UsageBar(
                            fraction: usedFraction,
                            color: low ? Onyx.coral : null,
                          ),
                        ],
                      );
                    },
                  ),
                ),
            ],
          ),
      ],
    );
  }
}

class _Activity extends StatelessWidget {
  const _Activity();

  @override
  Widget build(BuildContext context) {
    final state = AppScope.of(context);
    final items = state.history.take(5).toList();
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        SectionHeader(
          'Recent activity',
          action: items.isEmpty ? null : 'View all',
          onAction: () => state.go(AppPage.history),
        ),
        OnyxCard(
          padding: const EdgeInsets.fromLTRB(18, 18, 18, 6),
          child: items.isEmpty
              ? const Padding(
                  padding: EdgeInsets.only(bottom: 12),
                  child: Row(
                    children: [
                      IconSquare(Icons.history, size: 38, circle: true),
                      SizedBox(width: 14),
                      Expanded(
                        child: Text(
                          'No cleanups yet. Space you free shows up here.',
                          style: TextStyle(color: Onyx.textMuted),
                        ),
                      ),
                    ],
                  ),
                )
              : Column(
                  children: [
                    for (var i = 0; i < items.length; i++)
                      _ActivityRow(
                        entry: items[i],
                        last: i == items.length - 1,
                      ),
                  ],
                ),
        ),
      ],
    );
  }
}

class _ActivityRow extends StatelessWidget {
  const _ActivityRow({required this.entry, required this.last});
  final HistoryEntry entry;
  final bool last;

  @override
  Widget build(BuildContext context) {
    final (icon, color, verb) = historyStyle(entry.status);
    final name = pathParts(entry.path);
    final parent = name.length >= 2 ? name.elementAt(name.length - 2) : '';
    return IntrinsicHeight(
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Column(
            children: [
              IconSquare(icon, size: 34, circle: true, color: color),
              if (!last)
                Expanded(
                  child: Container(
                    width: 1,
                    margin: const EdgeInsets.symmetric(vertical: 4),
                    color: Onyx.border,
                  ),
                ),
            ],
          ),
          const SizedBox(width: 14),
          Expanded(
            child: Padding(
              padding: const EdgeInsets.only(top: 2, bottom: 16),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text.rich(
                    TextSpan(
                      children: [
                        TextSpan(
                          text: verb,
                          style: const TextStyle(fontWeight: FontWeight.w600),
                        ),
                        TextSpan(
                          text:
                              ' ${name.isEmpty ? entry.path : name.last}'
                              '${parent.isEmpty ? '' : ' in $parent'}',
                          style: const TextStyle(color: Onyx.textMuted),
                        ),
                      ],
                    ),
                    maxLines: 2,
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(color: Onyx.text, fontSize: 13.5),
                  ),
                  const SizedBox(height: 3),
                  Text(
                    '${formatAge(entry.timestamp)} · ${formatBytes(entry.bytes)}',
                    style: const TextStyle(
                      fontSize: 12,
                      color: Onyx.textFaint,
                      fontFeatures: Onyx.tabular,
                    ),
                  ),
                ],
              ),
            ),
          ),
        ],
      ),
    );
  }
}

// ---------------------------------------------------------------- helpers

Volume? _mainVolume(AppState state) {
  final i = mainVolumeIndex([
    for (final v in state.volumes) v.mountPoint,
  ], state.home);
  return i < 0 ? null : state.volumes[i];
}

String _volumeName(Volume v) => volumeLabel(v.name, v.mountPoint);
