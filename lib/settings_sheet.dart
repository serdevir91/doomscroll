import 'package:flutter/material.dart';

import 'mixer.dart';
import 'platforms.dart';

class SettingsSheet extends StatefulWidget {
  const SettingsSheet({
    super.key,
    required this.mixer,
    required this.ready,
    required this.onBoost,
    required this.onSignIn,
    required this.onOpenFeed,
    required this.onReset,
    required this.onSignOutAll,
  });

  final Mixer mixer;
  final Set<Source> ready;
  final void Function(Source, double) onBoost;
  final void Function(Source) onSignIn;
  final void Function(Source) onOpenFeed;
  final VoidCallback onReset;
  final VoidCallback onSignOutAll;

  @override
  State<SettingsSheet> createState() => _SettingsSheetState();
}

class _SettingsSheetState extends State<SettingsSheet> {
  @override
  Widget build(BuildContext context) {
    final shares = widget.mixer.shares(Source.values);
    return SafeArea(
      child: SingleChildScrollView(
        padding: const EdgeInsets.fromLTRB(20, 20, 20, 12),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text('Your mix', style: Theme.of(context).textTheme.titleLarge),
            const SizedBox(height: 4),
            const Text(
              'The share follows what you watch, skip and double-tap. '
              'Move a slider to push a site up, or to 0 to turn it off.',
              style: TextStyle(color: Colors.white60, fontSize: 13),
            ),
            const SizedBox(height: 12),
            for (final s in Source.values) ..._row(s, shares[s] ?? 0),
            const Divider(),
            Wrap(
              spacing: 8,
              children: [
                TextButton(
                  onPressed: () => setState(widget.onReset),
                  child: const Text('Reset learning'),
                ),
                TextButton(
                  onPressed: () {
                    Navigator.pop(context);
                    widget.onSignOutAll();
                  },
                  child: const Text('Sign out everywhere'),
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }

  List<Widget> _row(Source s, double share) => [
    Row(
      children: [
        Icon(Icons.circle, size: 10, color: s.color),
        const SizedBox(width: 8),
        Expanded(
          child: Text(
            '${s.label}  ${(share * 100).round()}%',
            style: const TextStyle(fontWeight: FontWeight.w600),
          ),
        ),
        TextButton(
          onPressed: () {
            Navigator.pop(context);
            widget.onSignIn(s);
          },
          child: const Text('Sign in'),
        ),
        TextButton(
          onPressed: () {
            Navigator.pop(context);
            widget.onOpenFeed(s);
          },
          child: const Text('Open feed'),
        ),
      ],
    ),
    Slider(
      value: widget.mixer.boost[s]!,
      max: 2,
      divisions: 8,
      activeColor: s.color,
      label: '${widget.mixer.boost[s]}x',
      onChanged: (v) {
        // At least one site stays on.
        final others = Source.values.where((o) => o != s);
        if (v == 0 && others.every((o) => widget.mixer.boost[o] == 0)) return;
        setState(() => widget.mixer.boost[s] = v);
        widget.onBoost(s, v);
      },
    ),
  ];
}
