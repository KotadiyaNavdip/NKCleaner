import 'dart:async';
import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../src/rust/api/engine.dart';
import '../state/app_state.dart' show errorText;
import '../theme/onyx.dart';
import '../util/format.dart';
import '../util/platform.dart';
import '../widgets/common.dart';

/// Readings kept for the small charts: two minutes, one every two seconds.
const _kept = 60;
const _secondsApart = 2;

/// What the computer is doing now. It is read only while this page is open.
class StatusPage extends StatefulWidget {
  const StatusPage({super.key});

  @override
  State<StatusPage> createState() => _StatusPageState();
}

class _StatusPageState extends State<StatusPage> {
  final List<SystemStatus> _readings = [];
  StreamSubscription<SystemStatus>? _sub;
  String? _error;
  bool _byMemory = false;

  @override
  void initState() {
    super.initState();
    _sub = watchStatus().listen(
      (s) => setState(() {
        _readings.add(s);
        if (_readings.length > _kept) _readings.removeAt(0);
      }),
      onError: (Object e) => setState(() => _error = errorText(e)),
    );
  }

  @override
  void dispose() {
    stopStatus();
    _sub?.cancel();
    super.dispose();
  }

  List<double> _series(num Function(SystemStatus s) f) => [
    for (final s in _readings) f(s).toDouble(),
  ];

  @override
  Widget build(BuildContext context) {
    final s = _readings.lastOrNull;
    return Column(
      children: [
        PageHeader(
          title: 'System status',
          subtitle: s == null
              ? 'Health, processor, memory, network and disk'
              : 'On for ${formatUptime(s.uptimeSecs)} · '
                    '${formatCount(s.processCount)} processes',
        ),
        Expanded(
          child: s == null
              ? EmptyState(
                  icon: Icons.monitor_heart_outlined,
                  message: _error ?? 'Reading…',
                )
              : ListView(
                  padding: const EdgeInsets.fromLTRB(32, 0, 32, 28),
                  children: [
                    _health(s),
                    const SizedBox(height: 16),
                    _pair(_cpu(s), _memory(s)),
                    const SizedBox(height: 16),
                    _pair(
                      _rate(
                        'DOWNLOAD',
                        Icons.arrow_downward,
                        s.received,
                        _series((s) => s.received),
                      ),
                      _rate(
                        'UPLOAD',
                        Icons.arrow_upward,
                        s.sent,
                        _series((s) => s.sent),
                      ),
                    ),
                    const SizedBox(height: 16),
                    _disk(s),
                    const SizedBox(height: 16),
                    _processes(s),
                  ],
                ),
        ),
      ],
    );
  }

  Widget _pair(Widget a, Widget b) => IntrinsicHeight(
    child: Row(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Expanded(child: a),
        const SizedBox(width: 16),
        Expanded(child: b),
      ],
    ),
  );

  Widget _health(SystemStatus s) {
    final (icon, color, word) = switch (s.health) {
      >= 85 => (Icons.check_circle_outline, Onyx.green, 'Good'),
      >= 60 => (Icons.error_outline, Onyx.amber, 'Fair'),
      _ => (Icons.warning_amber, Onyx.coral, 'Needs attention'),
    };
    final facts = [
      for (final b in s.batteries) _battery(b),
      if (s.processorTemp case final t?)
        ('Processor heat', '${t.round()} °C', null),
      for (final g in s.graphics)
        if (g.usage case final u?)
          (
            'Graphics',
            '${u.round()}%',
            [
              g.name,
              if ((g.memoryUsed, g.memoryTotal) case (
                final used?,
                final total?,
              ))
                '${formatBytes(used)} of ${formatBytes(total)}',
            ].join(' · '),
          ),
    ];
    return OnyxCard(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          const Text('HEALTH', style: Onyx.eyebrow),
          const SizedBox(height: 8),
          Row(
            children: [
              Icon(icon, color: color, size: 26),
              const SizedBox(width: 12),
              Expanded(child: _Value(word, '${s.health} of 100')),
            ],
          ),
          const SizedBox(height: 10),
          if (s.findings.isEmpty)
            const Text(
              'Nothing to look at',
              style: TextStyle(color: Onyx.textMuted),
            ),
          for (final f in s.findings)
            Padding(
              padding: const EdgeInsets.symmetric(vertical: 3),
              child: Row(
                children: [
                  SizedBox(
                    width: 38,
                    child: Text(
                      '−${f.points}',
                      style: const TextStyle(
                        color: Onyx.textMuted,
                        fontFeatures: Onyx.tabular,
                      ),
                    ),
                  ),
                  Expanded(
                    child: Text(
                      f.text,
                      style: const TextStyle(color: Onyx.text),
                    ),
                  ),
                ],
              ),
            ),
          if (facts.isNotEmpty) ...[
            const Padding(
              padding: EdgeInsets.symmetric(vertical: 14),
              child: Divider(),
            ),
            Wrap(
              spacing: 48,
              runSpacing: 14,
              children: [
                for (final (label, value, note) in facts)
                  _Fact(label, value, note),
              ],
            ),
          ],
        ],
      ),
    );
  }

  static (String, String, String?) _battery(BatteryStatus b) => (
    'Battery',
    '${b.percent.round()}%',
    [
      if (b.charging)
        'charging'
      else if (b.secondsLeft case final s?)
        '${formatUptime(s)} left',
      if (b.health case final h?) 'holds ${h.round()}% of new',
      if (b.cycles case final c?) '${formatCount(c)} cycles',
    ].join(' · '),
  );

  Widget _cpu(SystemStatus s) => OnyxCard(
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        const Text('PROCESSOR', style: Onyx.eyebrow),
        const SizedBox(height: 8),
        _Value('${s.cpu.round()}%', 'of ${s.cores.length} cores'),
        const SizedBox(height: 14),
        _Sparkline(
          values: _series((s) => s.cpu),
          max: 100,
          format: (v) => '${v.round()}%',
        ),
        const SizedBox(height: 14),
        const Text(
          'Each core',
          style: TextStyle(fontSize: 11.5, color: Onyx.textFaint),
        ),
        const SizedBox(height: 4),
        Row(
          crossAxisAlignment: CrossAxisAlignment.end,
          children: [
            for (final (i, c) in s.cores.indexed)
              Expanded(
                child: Tooltip(
                  message: 'Core ${i + 1}: ${c.round()}%',
                  child: _CoreBar(c / 100),
                ),
              ),
          ],
        ),
      ],
    ),
  );

  Widget _memory(SystemStatus s) => OnyxCard(
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        const Text('MEMORY', style: Onyx.eyebrow),
        const SizedBox(height: 8),
        _Value(
          formatBytes(s.memoryUsed),
          'of ${formatBytes(s.memoryTotal)} used',
        ),
        const SizedBox(height: 14),
        _Sparkline(
          values: _series((s) => s.memoryUsed),
          max: s.memoryTotal.toDouble(),
          format: (v) => formatBytes(v.round()),
        ),
        const SizedBox(height: 14),
        Text(
          s.swapTotal == 0
              ? 'No swap in use'
              : 'Swap: ${formatBytes(s.swapUsed)} of '
                    '${formatBytes(s.swapTotal)} used',
          style: const TextStyle(fontSize: 12.5, color: Onyx.textMuted),
        ),
      ],
    ),
  );

  Widget _rate(String label, IconData icon, int now, List<double> values) =>
      OnyxCard(
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Row(
              children: [
                Icon(icon, size: 14, color: Onyx.textMuted),
                const SizedBox(width: 6),
                Text(label, style: Onyx.eyebrow),
              ],
            ),
            const SizedBox(height: 8),
            _Value(
              formatRate(now),
              'highest ${formatRate(values.fold<double>(0, math.max).round())}',
            ),
            const SizedBox(height: 14),
            _Sparkline(values: values, format: (v) => formatRate(v.round())),
          ],
        ),
      );

  Widget _disk(SystemStatus s) => OnyxCard(
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Row(
          children: [
            const Expanded(child: Text('DISK', style: Onyx.eyebrow)),
            Text(
              'Reading ${formatRate(s.diskRead)} · '
              'Writing ${formatRate(s.diskWritten)}',
              style: const TextStyle(
                fontSize: 12.5,
                color: Onyx.textMuted,
                fontFeatures: Onyx.tabular,
              ),
            ),
          ],
        ),
        for (final v in s.volumes) ...[
          const SizedBox(height: 14),
          Row(
            children: [
              Expanded(
                child: Text(
                  volumeLabel(v.name, v.mountPoint),
                  overflow: TextOverflow.ellipsis,
                  style: const TextStyle(color: Onyx.text),
                ),
              ),
              Text(
                '${formatBytes(v.availableBytes)} free of '
                '${formatBytes(v.totalBytes)}',
                style: const TextStyle(
                  fontSize: 12.5,
                  color: Onyx.textMuted,
                  fontFeatures: Onyx.tabular,
                ),
              ),
            ],
          ),
          const SizedBox(height: 8),
          UsageBar(fraction: 1 - v.availableBytes / v.totalBytes),
        ],
      ],
    ),
  );

  Widget _processes(SystemStatus s) => OnyxCard(
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Row(
          children: [
            const Expanded(
              child: Text('BUSIEST PROCESSES', style: Onyx.eyebrow),
            ),
            SegmentedButton<bool>(
              showSelectedIcon: false,
              segments: const [
                ButtonSegment(value: false, label: Text('Processor')),
                ButtonSegment(value: true, label: Text('Memory')),
              ],
              selected: {_byMemory},
              onSelectionChanged: (v) => setState(() => _byMemory = v.first),
            ),
          ],
        ),
        const SizedBox(height: 10),
        const _ProcessRow('Name', 'Processor', 'Memory', header: true),
        for (final p in _byMemory ? s.topMemory : s.topCpu)
          _ProcessRow(
            p.name,
            '${p.cpu.toStringAsFixed(1)}%',
            formatBytes(p.memoryBytes),
            tooltip: 'Process ${p.pid}',
          ),
        const SizedBox(height: 8),
        const Text(
          '100% is one processor core in full use.',
          style: TextStyle(fontSize: 12, color: Onyx.textFaint),
        ),
      ],
    ),
  );
}

class _Value extends StatelessWidget {
  const _Value(this.value, this.note);
  final String value;
  final String note;

  @override
  Widget build(BuildContext context) => Text.rich(
    TextSpan(
      children: [
        TextSpan(
          text: value,
          style: const TextStyle(
            fontSize: 30,
            fontWeight: FontWeight.w300,
            color: Onyx.text,
          ),
        ),
        TextSpan(
          text: '  $note',
          style: const TextStyle(fontSize: 12.5, color: Onyx.textMuted),
        ),
      ],
    ),
    maxLines: 1,
    overflow: TextOverflow.ellipsis,
  );
}

class _Fact extends StatelessWidget {
  const _Fact(this.label, this.value, this.note);
  final String label;
  final String value;
  final String? note;

  @override
  Widget build(BuildContext context) => Column(
    crossAxisAlignment: CrossAxisAlignment.start,
    children: [
      Text(label, style: const TextStyle(fontSize: 12, color: Onyx.textMuted)),
      const SizedBox(height: 3),
      Text(
        value,
        style: const TextStyle(
          fontSize: 18,
          color: Onyx.text,
          fontFeatures: Onyx.tabular,
        ),
      ),
      if (note case final n? when n.isNotEmpty)
        Text(n, style: const TextStyle(fontSize: 12, color: Onyx.textMuted)),
    ],
  );
}

class _CoreBar extends StatelessWidget {
  const _CoreBar(this.fraction);
  final double fraction;

  @override
  Widget build(BuildContext context) => Container(
    height: 28,
    margin: const EdgeInsets.symmetric(horizontal: 1.5),
    alignment: Alignment.bottomCenter,
    decoration: BoxDecoration(
      color: Colors.white.withValues(alpha: 0.05),
      borderRadius: BorderRadius.circular(3),
    ),
    child: FractionallySizedBox(
      heightFactor: fraction.clamp(0.04, 1.0),
      widthFactor: 1,
      child: DecoratedBox(
        decoration: BoxDecoration(
          color: Onyx.gold,
          borderRadius: BorderRadius.circular(3),
        ),
      ),
    ),
  );
}

class _ProcessRow extends StatelessWidget {
  const _ProcessRow(
    this.name,
    this.cpu,
    this.memory, {
    this.header = false,
    this.tooltip,
  });
  final String name;
  final String cpu;
  final String memory;
  final bool header;
  final String? tooltip;

  @override
  Widget build(BuildContext context) {
    final style = TextStyle(
      fontSize: header ? 12 : 13.5,
      color: header ? Onyx.textFaint : Onyx.text,
      fontFeatures: Onyx.tabular,
    );
    final label = Text(name, style: style, overflow: TextOverflow.ellipsis);
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 6),
      child: Row(
        children: [
          Expanded(
            child: tooltip == null
                ? label
                : Align(
                    alignment: Alignment.centerLeft,
                    child: Tooltip(message: tooltip, child: label),
                  ),
          ),
          SizedBox(
            width: 100,
            child: Text(cpu, style: style, textAlign: TextAlign.right),
          ),
          SizedBox(
            width: 110,
            child: Text(memory, style: style, textAlign: TextAlign.right),
          ),
        ],
      ),
    );
  }
}

/// One measure over the last two minutes, newest at the right. Pointing at it
/// shows the value at that moment.
class _Sparkline extends StatefulWidget {
  const _Sparkline({required this.values, required this.format, this.max});
  final List<double> values;
  final String Function(double v) format;

  /// Top of the scale. The highest value shown if not given.
  final double? max;

  @override
  State<_Sparkline> createState() => _SparklineState();
}

class _SparklineState extends State<_Sparkline> {
  /// Readings back from the newest one.
  int? _back;

  @override
  Widget build(BuildContext context) {
    final values = widget.values;
    final back = _back == null || _back! >= values.length ? null : _back;
    final max = widget.max ?? values.fold<double>(0, math.max);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        MouseRegion(
          onExit: (_) => setState(() => _back = null),
          onHover: (e) {
            // The chart is as wide as this widget.
            final width = context.size!.width;
            final step = width / (_kept - 1);
            final b = ((width - e.localPosition.dx) / step).round();
            setState(() => _back = b < 0 || b >= values.length ? null : b);
          },
          child: SizedBox(
            height: 48,
            child: CustomPaint(
              painter: _SparkPainter(values, max <= 0 ? 1 : max, back),
            ),
          ),
        ),
        const SizedBox(height: 4),
        Text(
          back == null
              ? 'Last 2 minutes'
              : '${back == 0 ? 'Now' : '${back * _secondsApart} s ago'}: '
                    '${widget.format(values[values.length - 1 - back])}',
          style: TextStyle(
            fontSize: 11.5,
            color: back == null ? Onyx.textFaint : Onyx.text,
            fontFeatures: Onyx.tabular,
          ),
        ),
      ],
    );
  }
}

class _SparkPainter extends CustomPainter {
  _SparkPainter(this.values, this.max, this.back);
  final List<double> values;
  final double max;
  final int? back;

  @override
  void paint(Canvas canvas, Size size) {
    final step = size.width / (_kept - 1);
    Offset at(int i) => Offset(
      size.width - (values.length - 1 - i) * step,
      // Leave room for the line's own width.
      size.height - 1 - (values[i] / max).clamp(0.0, 1.0) * (size.height - 3),
    );
    canvas.drawLine(
      Offset(0, size.height),
      Offset(size.width, size.height),
      Paint()..color = Onyx.border,
    );
    if (values.isEmpty) return;
    final line = Path()..moveTo(at(0).dx, at(0).dy);
    for (var i = 1; i < values.length; i++) {
      line.lineTo(at(i).dx, at(i).dy);
    }
    final area = Path.from(line)
      ..lineTo(size.width, size.height)
      ..lineTo(at(0).dx, size.height)
      ..close();
    canvas.drawPath(area, Paint()..color = Onyx.gold.withValues(alpha: 0.10));
    canvas.drawPath(
      line,
      Paint()
        ..color = Onyx.gold
        ..style = PaintingStyle.stroke
        ..strokeJoin = StrokeJoin.round
        ..strokeWidth = 2,
    );
    if (back case final b?) {
      final p = at(values.length - 1 - b);
      canvas.drawLine(
        Offset(p.dx, 0),
        Offset(p.dx, size.height),
        Paint()..color = Onyx.textFaint,
      );
      canvas.drawCircle(p, 6, Paint()..color = Onyx.card);
      canvas.drawCircle(p, 4, Paint()..color = Onyx.gold);
    }
  }

  @override
  bool shouldRepaint(_SparkPainter old) =>
      old.values.length != values.length ||
      old.back != back ||
      old.max != max ||
      (values.isNotEmpty && old.values.last != values.last);
}
