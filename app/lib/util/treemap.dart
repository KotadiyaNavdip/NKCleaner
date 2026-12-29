import 'dart:math';
import 'dart:ui';

/// Divide [size] into one rectangle for each of [weights], in their order, with
/// areas in proportion to them and shapes close to squares. Weights must be
/// positive, and look best largest first.
///
/// The "squarified" layout of Bruls, Huizing and van Wijk: fill a row along the
/// shorter side for as long as that makes its rectangles squarer.
List<Rect> treemap(List<double> weights, Size size) {
  final total = weights.fold(0.0, (a, w) => a + w);
  if (total <= 0 || size.isEmpty) {
    return List.filled(weights.length, Rect.zero);
  }
  final scale = size.width * size.height / total;
  final areas = [for (final w in weights) w * scale];
  final out = <Rect>[];
  var free = Offset.zero & size;
  var start = 0;
  while (start < areas.length) {
    final side = free.shortestSide;
    var end = start + 1;
    var sum = areas[start];
    var worst = _worst(areas[start], areas[start], sum, side);
    var low = areas[start], high = areas[start];
    while (end < areas.length) {
      final a = areas[end];
      final next = _worst(min(low, a), max(high, a), sum + a, side);
      if (next > worst) break;
      worst = next;
      low = min(low, a);
      high = max(high, a);
      sum += a;
      end++;
    }
    final wide = free.width >= free.height;
    // The last row takes what is left, so rounding leaves no gap.
    final depth = end == areas.length
        ? free.longestSide
        : min(sum / side, free.longestSide);
    var at = 0.0;
    for (var i = start; i < end; i++) {
      final length = side * areas[i] / sum;
      out.add(
        wide
            ? Rect.fromLTWH(free.left, free.top + at, depth, length)
            : Rect.fromLTWH(free.left + at, free.top, length, depth),
      );
      at += length;
    }
    free = wide
        ? Rect.fromLTRB(free.left + depth, free.top, free.right, free.bottom)
        : Rect.fromLTRB(free.left, free.top + depth, free.right, free.bottom);
    start = end;
  }
  return out;
}

/// The least square shape in a row, as long side divided by short side.
double _worst(double low, double high, double sum, double side) {
  final s = side * side, t = sum * sum;
  return max(s * high / t, t / (s * low));
}
