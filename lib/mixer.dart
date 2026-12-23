import 'dart:math';

import 'platforms.dart';

/// Decides which site shows the next video.
///
/// Each site keeps its own recommendation engine; the mixer only learns how
/// much the user enjoys each site and turns that into a share of the feed.
class Mixer {
  Mixer({Random? random}) : _random = random ?? Random();

  /// Weight of the newest video in the running score.
  static const learningRate = 0.12;

  /// No enabled site falls below this share, so it can win the user back.
  static const minShare = 0.12;

  /// The same site never shows more than this many videos in a row.
  static const maxStreak = 3;

  static const _startScore = 0.5;

  final Random _random;
  final Map<Source, double> score = {
    for (final s in Source.values) s: _startScore,
  };

  /// User preference from settings: 0 (off) to 2 (double).
  final Map<Source, double> boost = {for (final s in Source.values) s: 1.0};

  Source? _last;
  int _streak = 0;

  /// Enjoyment of one video, 0 to 1.
  static double rate({
    required double watched,
    required double duration,
    bool liked = false,
  }) {
    if (liked) return 1;
    if (watched < 2) return 0;
    // Long videos are not punished: 30 s of attention counts as a full watch.
    final target = duration.isFinite && duration > 0 ? min(duration, 30) : 15;
    return (watched / target).clamp(0.0, 1.0);
  }

  void learn(Source source, double rating) {
    score[source] = score[source]! + learningRate * (rating - score[source]!);
  }

  void resetLearning() {
    for (final s in Source.values) {
      score[s] = _startScore;
    }
  }

  /// Share of the feed per site, summing to 1 over [available].
  Map<Source, double> shares(Iterable<Source> available) {
    final raw = {
      for (final s in available)
        if (boost[s]! > 0) s: boost[s]! * (0.05 + score[s]! * score[s]!),
    };
    if (raw.isEmpty) return {};
    final total = raw.values.reduce((a, b) => a + b);
    final free = 1 - minShare * raw.length;
    return raw.map((s, v) => MapEntry(s, minShare + free * v / total));
  }

  /// Picks the next site, or null when none is available.
  Source? next(Iterable<Source> available) {
    var share = shares(available);
    if (share.isEmpty) return null;
    if (_streak >= maxStreak && share.length > 1) {
      share = {...share}..remove(_last);
    }
    var roll = _random.nextDouble() * share.values.reduce((a, b) => a + b);
    var pick = share.keys.last;
    for (final entry in share.entries) {
      roll -= entry.value;
      if (roll < 0) {
        pick = entry.key;
        break;
      }
    }
    shown(pick);
    return pick;
  }

  /// Records that [source] is on screen, for the streak limit.
  void shown(Source source) {
    _streak = source == _last ? _streak + 1 : 1;
    _last = source;
  }
}
