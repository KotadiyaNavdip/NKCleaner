import 'package:material_ui/material_ui.dart';

import '../src/rust/api/engine.dart';
import '../state/app_state.dart';
import '../theme/onyx.dart';
import '../util/format.dart';
import '../util/platform.dart';

/// Gives every widget below access to [AppState] and rebuilds on change.
class AppScope extends InheritedNotifier<AppState> {
  const AppScope({super.key, required AppState state, required super.child})
    : super(notifier: state);

  static AppState of(BuildContext context) =>
      context.dependOnInheritedWidgetOfExactType<AppScope>()!.notifier!;
}

/// The base surface: onyx card with a hairline warm border.
class OnyxCard extends StatelessWidget {
  const OnyxCard({
    super.key,
    required this.child,
    this.padding = const EdgeInsets.all(20),
    this.gradient,
    this.borderColor,
    this.color,
    this.radius = Onyx.radius,
    this.onTap,
  });
  final Widget child;
  final EdgeInsetsGeometry padding;
  final Gradient? gradient;
  final Color? borderColor;
  final Color? color;
  final double radius;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final shape = RoundedRectangleBorder(
      borderRadius: BorderRadius.circular(radius),
      side: BorderSide(color: borderColor ?? Onyx.border),
    );
    return DecoratedBox(
      decoration: ShapeDecoration(
        shape: shape,
        color: gradient == null ? (color ?? Onyx.card) : null,
        gradient: gradient,
      ),
      child: Material(
        type: MaterialType.transparency,
        shape: shape,
        clipBehavior: Clip.antiAlias,
        child: InkWell(
          onTap: onTap,
          child: Padding(padding: padding, child: child),
        ),
      ),
    );
  }
}

/// "Lead status ........ View all >" style section header.
class SectionHeader extends StatelessWidget {
  const SectionHeader(
    this.title, {
    super.key,
    this.count,
    this.action,
    this.onAction,
  });
  final String title;
  final int? count;
  final String? action;
  final VoidCallback? onAction;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.only(bottom: 12, top: 8),
      child: Row(
        children: [
          Text(
            title,
            style: const TextStyle(
              fontSize: 19,
              fontWeight: FontWeight.w500,
              color: Onyx.text,
              letterSpacing: -0.2,
            ),
          ),
          if (count != null) ...[
            const SizedBox(width: 10),
            Container(
              padding: const EdgeInsets.symmetric(horizontal: 9, vertical: 2),
              decoration: BoxDecoration(
                color: Onyx.gold.withValues(alpha: 0.14),
                borderRadius: BorderRadius.circular(20),
              ),
              child: Text(
                '$count',
                style: const TextStyle(
                  color: Onyx.gold,
                  fontWeight: FontWeight.w600,
                  fontSize: 12,
                ),
              ),
            ),
          ],
          const Spacer(),
          if (action != null)
            TextButton(
              onPressed: onAction,
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Text(action!),
                  const SizedBox(width: 2),
                  const Icon(Icons.chevron_right, size: 18, color: Onyx.gold),
                ],
              ),
            ),
        ],
      ),
    );
  }
}

/// The primary call to action: a gold gradient button.
class GoldButton extends StatefulWidget {
  const GoldButton({
    super.key,
    required this.label,
    this.icon,
    this.onPressed,
    this.compact = false,
  });
  final String label;
  final IconData? icon;
  final VoidCallback? onPressed;
  final bool compact;

  @override
  State<GoldButton> createState() => _GoldButtonState();
}

class _GoldButtonState extends State<GoldButton> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final enabled = widget.onPressed != null;
    final fg = enabled ? Onyx.onGold : Onyx.textFaint;
    return MouseRegion(
      cursor: enabled ? SystemMouseCursors.click : SystemMouseCursors.basic,
      onEnter: (_) => setState(() => _hover = true),
      onExit: (_) => setState(() => _hover = false),
      child: GestureDetector(
        onTap: widget.onPressed,
        child: AnimatedContainer(
          duration: const Duration(milliseconds: 160),
          padding: EdgeInsets.symmetric(
            horizontal: widget.compact ? 16 : 22,
            vertical: widget.compact ? 11 : 15,
          ),
          decoration: BoxDecoration(
            gradient: enabled ? Onyx.goldGradient : null,
            color: enabled ? null : Onyx.raised,
            borderRadius: BorderRadius.circular(Onyx.radiusSmall),
            border: enabled ? null : Border.all(color: Onyx.border),
            boxShadow: enabled
                ? [
                    BoxShadow(
                      color: Onyx.gold.withValues(alpha: _hover ? 0.38 : 0.2),
                      blurRadius: _hover ? 26 : 18,
                      offset: const Offset(0, 6),
                    ),
                  ]
                : null,
          ),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              if (widget.icon != null) ...[
                Icon(widget.icon, size: 18, color: fg),
                const SizedBox(width: 8),
              ],
              Text(
                widget.label,
                style: TextStyle(
                  color: fg,
                  fontWeight: FontWeight.w600,
                  fontSize: 14,
                  fontFeatures: Onyx.tabular,
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

/// Small tinted pill, like "Site visit" or "Call".
class Tag extends StatelessWidget {
  const Tag(this.label, {super.key, this.color = Onyx.gold, this.icon});
  final String label;
  final Color color;
  final IconData? icon;

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 9, vertical: 3),
      decoration: BoxDecoration(
        color: color.withValues(alpha: 0.13),
        borderRadius: BorderRadius.circular(20),
        border: Border.all(color: color.withValues(alpha: 0.18)),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          if (icon != null) ...[
            Icon(icon, size: 12, color: color),
            const SizedBox(width: 4),
          ],
          Text(
            label,
            style: TextStyle(
              fontSize: 11.5,
              fontWeight: FontWeight.w600,
              color: color,
              fontFeatures: Onyx.tabular,
            ),
          ),
        ],
      ),
    );
  }
}

class StatusDot extends StatelessWidget {
  const StatusDot(this.color, {super.key, this.size = 8, this.glow = false});
  final Color color;
  final double size;
  final bool glow;

  @override
  Widget build(BuildContext context) {
    return Container(
      width: size,
      height: size,
      decoration: BoxDecoration(
        color: color,
        shape: BoxShape.circle,
        boxShadow: glow
            ? [BoxShadow(color: color.withValues(alpha: 0.6), blurRadius: 8)]
            : null,
      ),
    );
  }
}

/// Rounded-square icon holder with a hairline border.
class IconSquare extends StatelessWidget {
  const IconSquare(
    this.icon, {
    super.key,
    this.size = 40,
    this.color = Onyx.gold,
    this.circle = false,
  });
  final IconData icon;
  final double size;
  final Color color;
  final bool circle;

  @override
  Widget build(BuildContext context) {
    return Container(
      width: size,
      height: size,
      decoration: BoxDecoration(
        color: Onyx.raised,
        shape: circle ? BoxShape.circle : BoxShape.rectangle,
        borderRadius: circle ? null : BorderRadius.circular(size * 0.3),
        border: Border.all(color: Onyx.border),
      ),
      child: Icon(icon, size: size * 0.45, color: color),
    );
  }
}

/// A boxed number with a caption, like "86 / Site visits".
class StatTile extends StatelessWidget {
  const StatTile({
    super.key,
    required this.value,
    required this.label,
    this.onTap,
  });
  final String value;
  final String label;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    return OnyxCard(
      onTap: onTap,
      radius: Onyx.radiusSmall,
      color: Colors.white.withValues(alpha: 0.025),
      padding: const EdgeInsets.fromLTRB(16, 14, 16, 14),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(
            value,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: const TextStyle(
              fontSize: 24,
              fontWeight: FontWeight.w300,
              color: Onyx.gold,
              fontFeatures: Onyx.tabular,
            ),
          ),
          const SizedBox(height: 2),
          Text(
            label,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: const TextStyle(fontSize: 12, color: Onyx.textMuted),
          ),
        ],
      ),
    );
  }
}

/// "12.4 GB" set as a large light number with a smaller muted unit.
class BigBytes extends StatelessWidget {
  const BigBytes(this.bytes, {super.key, this.size = 64, this.suffix});
  final int bytes;
  final double size;
  final String? suffix;

  @override
  Widget build(BuildContext context) {
    final parts = formatBytes(bytes).split(' ');
    return Text.rich(
      TextSpan(
        children: [
          TextSpan(
            text: parts.first,
            style: TextStyle(
              fontSize: size,
              height: 1.05,
              fontWeight: FontWeight.w200,
              letterSpacing: -size * 0.03,
              foreground: Paint()
                ..shader = Onyx.goldGradient.createShader(
                  Rect.fromLTWH(0, 0, size * 3, size),
                ),
            ),
          ),
          TextSpan(
            text: ' ${parts.length > 1 ? parts[1] : ''}${suffix ?? ''}',
            style: TextStyle(
              fontSize: size * 0.28,
              fontWeight: FontWeight.w400,
              color: Onyx.textMuted,
            ),
          ),
        ],
      ),
    );
  }
}

class RiskChip extends StatelessWidget {
  const RiskChip(this.risk, {super.key});
  final RiskLevel risk;

  static Color colorOf(RiskLevel risk) => switch (risk) {
    RiskLevel.safe => Onyx.green,
    RiskLevel.caution => Onyx.amber,
    RiskLevel.review => Onyx.violet,
  };

  static String labelOf(RiskLevel risk) => switch (risk) {
    RiskLevel.safe => 'Safe',
    RiskLevel.caution => 'Caution',
    RiskLevel.review => 'Review',
  };

  @override
  Widget build(BuildContext context) =>
      Tag(labelOf(risk), color: colorOf(risk));
}

/// A rounded progress bar with a gold gradient fill.
class UsageBar extends StatelessWidget {
  const UsageBar({
    super.key,
    required this.fraction,
    this.color,
    this.height = 6,
  });
  final double fraction;
  final Color? color;
  final double height;

  @override
  Widget build(BuildContext context) {
    final f = fraction.isNaN ? 0.0 : fraction.clamp(0.0, 1.0);
    return Container(
      height: height,
      decoration: BoxDecoration(
        color: Colors.white.withValues(alpha: 0.06),
        borderRadius: BorderRadius.circular(height),
      ),
      alignment: Alignment.centerLeft,
      child: TweenAnimationBuilder<double>(
        tween: Tween(end: f),
        duration: const Duration(milliseconds: 600),
        curve: Curves.easeOutCubic,
        builder: (context, v, _) => FractionallySizedBox(
          widthFactor: v,
          child: Container(
            decoration: BoxDecoration(
              color: color,
              gradient: color == null ? Onyx.goldGradient : null,
              borderRadius: BorderRadius.circular(height),
            ),
          ),
        ),
      ),
    );
  }
}

/// One cleanable row with checkbox, label, risk, size and actions.
class CandidateTile extends StatelessWidget {
  const CandidateTile({
    super.key,
    required this.item,
    this.title,
    this.dense = false,
  });
  final CandidateItem item;
  final String? title;
  final bool dense;

  @override
  Widget build(BuildContext context) {
    final state = AppScope.of(context);
    final blocked = item.blocked != null;
    final selected = state.selected.contains(item.path);
    final notes = <String>[
      if (item.reportOnly)
        item.regen ?? 'Shown for its size only'
      else if (blocked)
        'Kept: ${item.blocked}',
      if (item.recent && !blocked)
        'Project changed ${formatAge(item.projectModified)}',
      if (item.command != null)
        'Runs `${item.command}` (size is an upper bound)',
      if (item.regen != null && !item.reportOnly) comesBack(item),
      if (item.kind == ItemKind.installer && !blocked) ...[
        shortPath(parentPath(item.path), state.home),
        'Changed ${formatAge(item.modified)}',
      ],
    ];
    return ListTile(
      dense: dense,
      enabled: !blocked,
      selected: selected,
      selectedTileColor: Onyx.gold.withValues(alpha: 0.05),
      selectedColor: Onyx.text,
      contentPadding: const EdgeInsets.symmetric(horizontal: 16, vertical: 2),
      shape: const RoundedRectangleBorder(),
      leading: Checkbox(
        value: selected,
        onChanged: blocked ? null : (_) => state.toggle(item.path),
      ),
      title: Row(
        children: [
          Flexible(
            child: Text(
              title ?? item.label,
              overflow: TextOverflow.ellipsis,
              style: TextStyle(
                fontWeight: FontWeight.w500,
                color: blocked ? Onyx.textFaint : Onyx.text,
              ),
            ),
          ),
          const SizedBox(width: 10),
          if (blocked)
            Tag(item.reportOnly ? 'Info' : 'Kept', color: Onyx.textMuted)
          else ...[
            RiskChip(item.risk),
            if (item.recent) ...[const SizedBox(width: 6), const RecentTag()],
          ],
        ],
      ),
      subtitle: Text(
        notes.isEmpty ? shortPath(item.path, state.home) : notes.join('  ·  '),
        maxLines: 2,
        overflow: TextOverflow.ellipsis,
        style: TextStyle(
          fontSize: 12,
          color: blocked && !item.reportOnly
              ? Onyx.coral.withValues(alpha: 0.8)
              : Onyx.textMuted,
        ),
      ),
      trailing: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Text(
            formatBytes(item.reclaimableBytes),
            style: TextStyle(
              fontWeight: FontWeight.w500,
              fontSize: 14,
              color: blocked
                  ? Onyx.textFaint
                  : (selected ? Onyx.gold : Onyx.text),
              fontFeatures: Onyx.tabular,
            ),
          ),
          const SizedBox(width: 4),
          // Docker's caches have no folder to show.
          if (item.path.contains(RegExp(r'[/\\]')))
            IconButton(
              tooltip: revealLabel,
              icon: const Icon(Icons.folder_open_outlined, size: 18),
              onPressed: () => revealPath(path: item.path),
            )
          else
            const SizedBox(width: 40),
        ],
      ),
      onTap: blocked ? null : () => state.toggle(item.path),
    );
  }
}

/// A small button that is on or off, for filters.
class Pill extends StatelessWidget {
  const Pill({
    super.key,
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

/// Marks a project that was changed lately.
class RecentTag extends StatelessWidget {
  const RecentTag({super.key});

  @override
  Widget build(BuildContext context) => const Tooltip(
    message:
        'You changed this project lately, so nothing in it is selected for you',
    child: Tag('Recent', color: Onyx.amber, icon: Icons.schedule),
  );
}

/// How [item] comes back, in words.
String comesBack(CandidateItem item) {
  final regen = item.regen ?? '';
  const never = 'Not regenerable: ';
  if (regen.startsWith(never)) {
    return 'Does not come back: ${regen.substring(never.length)}';
  }
  return item.kind == ItemKind.systemJunk ? regen : 'Comes back with: $regen';
}

/// The title of [item] in a list with [items]. Those that share a label get
/// their folder name added; if that is shared too (e.g. Antigravity/Cache and
/// Antigravity IDE/Cache), the parent folder as well.
String titleAmong(CandidateItem item, List<CandidateItem> items) {
  final same = items.where((x) => x.label == item.label).toList();
  if (same.length == 1) return item.label;
  final name = pathTail(item.path, 1);
  final unique = same.where((x) => pathTail(x.path, 1) == name).length == 1;
  return '${item.label} · ${unique ? name : pathTail(item.path, 2)}';
}

/// Rows separated by hairlines, inside one card.
class CardList extends StatelessWidget {
  const CardList({super.key, required this.children});
  final List<Widget> children;

  @override
  Widget build(BuildContext context) {
    return OnyxCard(
      padding: const EdgeInsets.symmetric(vertical: 6),
      child: Column(
        children: [
          for (var i = 0; i < children.length; i++) ...[
            if (i > 0) const Divider(indent: 16, endIndent: 16),
            children[i],
          ],
        ],
      ),
    );
  }
}

class EmptyState extends StatelessWidget {
  const EmptyState({
    super.key,
    required this.icon,
    required this.message,
    this.detail,
    this.action,
  });
  final IconData icon;
  final String message;
  final String? detail;
  final Widget? action;

  @override
  Widget build(BuildContext context) {
    return Center(
      child: Padding(
        padding: const EdgeInsets.all(32),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Container(
              width: 88,
              height: 88,
              decoration: BoxDecoration(
                shape: BoxShape.circle,
                gradient: RadialGradient(
                  colors: [
                    Onyx.gold.withValues(alpha: 0.16),
                    Onyx.gold.withValues(alpha: 0.02),
                  ],
                ),
                border: Border.all(color: Onyx.gold.withValues(alpha: 0.25)),
              ),
              child: Icon(icon, size: 36, color: Onyx.gold),
            ),
            const SizedBox(height: 20),
            Text(
              message,
              style: const TextStyle(
                fontSize: 17,
                fontWeight: FontWeight.w500,
                color: Onyx.text,
              ),
              textAlign: TextAlign.center,
            ),
            if (detail != null) ...[
              const SizedBox(height: 6),
              ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: 420),
                child: Text(
                  detail!,
                  style: const TextStyle(color: Onyx.textMuted, height: 1.4),
                  textAlign: TextAlign.center,
                ),
              ),
            ],
            if (action != null) ...[const SizedBox(height: 22), action!],
          ],
        ),
      ),
    );
  }
}

class PageHeader extends StatelessWidget {
  const PageHeader({
    super.key,
    required this.title,
    this.subtitle,
    this.actions = const [],
  });
  final String title;
  final String? subtitle;
  final List<Widget> actions;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(32, 28, 32, 18),
      child: Row(
        children: [
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  title,
                  style: const TextStyle(
                    fontSize: 30,
                    fontWeight: FontWeight.w400,
                    letterSpacing: -0.6,
                    color: Onyx.text,
                  ),
                ),
                if (subtitle != null) ...[
                  const SizedBox(height: 4),
                  Text(
                    subtitle!,
                    style: const TextStyle(
                      fontSize: 13.5,
                      color: Onyx.textMuted,
                      fontFeatures: Onyx.tabular,
                    ),
                  ),
                ],
              ],
            ),
          ),
          for (final a in actions) ...[const SizedBox(width: 10), a],
        ],
      ),
    );
  }
}

/// Icon, colour and verb for a history status.
(IconData, Color, String) historyStyle(String status) => switch (status) {
  'trashed' => (Icons.delete_outline, Onyx.gold, 'Moved to $trashName'),
  'deleted' => (Icons.delete_forever_outlined, Onyx.gold, 'Deleted'),
  'command_ran' => (Icons.terminal, Onyx.gold, 'Cleaned'),
  'failed' => (Icons.error_outline, Onyx.coral, 'Failed'),
  _ => (Icons.block, Onyx.textMuted, 'Skipped'),
};
