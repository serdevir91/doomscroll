import 'dart:math';

import 'package:doomscroll/mixer.dart';
import 'package:doomscroll/platforms.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('rate: skip is 0, like is 1, long videos are not punished', () {
    expect(Mixer.rate(watched: 1, duration: 10), 0);
    expect(Mixer.rate(watched: 1, duration: 10, liked: true), 1);
    expect(Mixer.rate(watched: 30, duration: 180), 1);
    expect(Mixer.rate(watched: 5, duration: 10), 0.5);
    expect(Mixer.rate(watched: 5, duration: 0), closeTo(1 / 3, 1e-9));
  });

  test('shares sum to 1 and keep the minimum', () {
    final m = Mixer();
    for (var i = 0; i < 100; i++) {
      m.learn(Source.tiktok, 1);
      m.learn(Source.shorts, 0);
    }
    final s = m.shares(Source.values);
    expect(s.values.reduce((a, b) => a + b), closeTo(1, 1e-9));
    expect(s[Source.tiktok]!, greaterThan(s[Source.reels]!));
    expect(s[Source.shorts]!, greaterThanOrEqualTo(Mixer.minShare));
  });

  test('disabled and unavailable sites are never picked', () {
    final m = Mixer(random: Random(1))..boost[Source.reels] = 0;
    for (var i = 0; i < 300; i++) {
      expect(m.next(Source.values), isNot(Source.reels));
    }
    expect(m.next([Source.shorts]), Source.shorts);
    expect(m.next([]), isNull);
  });

  test('streak limit holds', () {
    final m = Mixer(random: Random(2))..boost[Source.tiktok] = 2;
    var streak = 0;
    Source? last;
    for (var i = 0; i < 2000; i++) {
      final p = m.next(Source.values);
      streak = p == last ? streak + 1 : 1;
      last = p;
      expect(streak, lessThanOrEqualTo(Mixer.maxStreak));
    }
  });
}
