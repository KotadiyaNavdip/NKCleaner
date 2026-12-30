import 'dart:math';
import 'dart:ui';

import 'package:flutter_test/flutter_test.dart';
import 'package:nkcleaner/util/treemap.dart';

void main() {
  const size = Size(600, 400);

  test('areas follow the weights and fill the space without overlap', () {
    final weights = [60.0, 60.0, 40.0, 30.0, 20.0, 20.0, 9.0, 1.0];
    final areas = treemap(weights, size);
    expect(areas, hasLength(weights.length));
    final perUnit = 600 * 400 / 240;
    for (final (i, r) in areas.indexed) {
      expect(r.width * r.height, closeTo(weights[i] * perUnit, 0.01));
      expect(r.left >= 0 && r.top >= 0, isTrue);
      expect(r.right <= 600.001 && r.bottom <= 400.001, isTrue);
      for (final other in areas.skip(i + 1)) {
        expect(r.deflate(0.001).overlaps(other), isFalse);
      }
    }
    final longest = areas.map((r) => r.longestSide / r.shortestSide);
    expect(longest.reduce(max), lessThan(4));
  });

  test('one item takes everything, and nothing takes nothing', () {
    expect(treemap([5], size), [Offset.zero & size]);
    expect(treemap([], size), isEmpty);
    expect(treemap([1, 2], Size.zero), [Rect.zero, Rect.zero]);
  });

  test('copes with one huge and many tiny items', () {
    final areas = treemap([1e12, for (var i = 0; i < 500; i++) 1], size);
    expect(areas, hasLength(501));
    expect(areas.every((r) => r.isFinite), isTrue);
  });
}
