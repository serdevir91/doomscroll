import 'dart:async';
import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:shared_preferences/shared_preferences.dart';
import 'package:webview_flutter/webview_flutter.dart';
import 'package:webview_flutter_android/webview_flutter_android.dart';
import 'package:webview_flutter_wkwebview/webview_flutter_wkwebview.dart';

import 'bridge.dart';
import 'mixer.dart';
import 'platforms.dart';
import 'settings_sheet.dart';

void main() async {
  WidgetsFlutterBinding.ensureInitialized();
  final prefs = await SharedPreferences.getInstance();
  runApp(DoomscrollApp(prefs: prefs));
}

class DoomscrollApp extends StatelessWidget {
  const DoomscrollApp({super.key, required this.prefs});

  final SharedPreferences prefs;

  @override
  Widget build(BuildContext context) => MaterialApp(
    title: 'Doomscroll',
    debugShowCheckedModeBanner: false,
    theme: ThemeData.dark(useMaterial3: true)
        .copyWith(scaffoldBackgroundColor: Colors.black),
    home: FeedPage(prefs: prefs),
  );
}

class FeedPage extends StatefulWidget {
  const FeedPage({super.key, required this.prefs});

  final SharedPreferences prefs;

  @override
  State<FeedPage> createState() => _FeedPageState();
}

class _FeedPageState extends State<FeedPage>
    with SingleTickerProviderStateMixin, WidgetsBindingObserver {
  static const _swipeDistance = 60.0;

  final _mixer = Mixer();
  final _web = <Source, WebViewController>{};
  final _ready = <Source>{};

  /// Video on which a site refused to move on, for example because it wants a
  /// sign-in. The site rejoins the mix as soon as it shows another video.
  final _stuckOn = <Source, String>{};
  late final AnimationController _slide = AnimationController(
    vsync: this,
    duration: const Duration(milliseconds: 260),
    value: 1,
  );

  /// Sites with an open sign-in page.
  final _signingIn = <Source>{};

  Source _front = Source.shorts;
  Source? _behind;
  bool _muted = false;
  Offset? _down;
  Timer? _poll;

  /// False until a feed was shown; then the app stops choosing the first page.
  bool _started = false;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    for (final s in Source.values) {
      _mixer.score[s] = widget.prefs.getDouble('score.${s.name}') ?? 0.5;
      _mixer.boost[s] = widget.prefs.getDouble('boost.${s.name}') ?? 1;
      _web[s] = _createWeb(s);
    }
    _poll = Timer.periodic(const Duration(seconds: 1), (_) => _refreshReady());
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    _poll?.cancel();
    _slide.dispose();
    super.dispose();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    _run(_front, '__ds.setActive(${state == AppLifecycleState.resumed})');
  }

  WebViewController _createWeb(Source s) {
    final params = WebViewPlatform.instance is WebKitWebViewPlatform
        ? WebKitWebViewControllerCreationParams(
            allowsInlineMediaPlayback: true,
            mediaTypesRequiringUserAction: const {},
          )
        : const PlatformWebViewControllerCreationParams();
    final web = WebViewController.fromPlatformCreationParams(params)
      ..setJavaScriptMode(JavaScriptMode.unrestricted)
      ..setBackgroundColor(Colors.black)
      ..setNavigationDelegate(
        NavigationDelegate(
          onNavigationRequest: (r) {
            // Sites try to open their own apps with custom schemes,
            // or their store page, which would end the feed.
            final uri = Uri.tryParse(r.url);
            const schemes = {'http', 'https', 'about', 'blob'};
            const stores = {
              'play.google.com',
              'apps.apple.com',
              'itunes.apple.com',
            };
            final host = uri?.host ?? '';
            final allowed =
                schemes.contains(uri?.scheme) &&
                !stores.contains(host) &&
                !host.endsWith('.onelink.me');
            return allowed
                ? NavigationDecision.navigate
                : NavigationDecision.prevent;
          },
          onPageStarted: (_) => _inject(s),
          onPageFinished: (_) => _inject(s),
          onUrlChange: (change) {
            // After sign-in a site opens its home page, not its video feed.
            final uri = Uri.tryParse(change.url ?? '');
            final home = Uri.parse(s.feedUrl).host == uri?.host;
            if (home && uri!.path == '/' && _signingIn.remove(s)) {
              _web[s]!.loadRequest(Uri.parse(s.feedUrl));
            }
          },
        ),
      )
      ..loadRequest(Uri.parse(s.feedUrl));
    final platform = web.platform;
    if (platform is AndroidWebViewController) {
      platform.setMediaPlaybackRequiresUserGesture(false);
    }
    return web;
  }

  Future<void> _run(Source s, String js) async {
    try {
      await _web[s]!.runJavaScript('window.__ds && $js');
    } on PlatformException {
      // The page is navigating; _inject restores the state after it loads.
    }
  }

  Future<void> _inject(Source s) async {
    try {
      await _web[s]!.runJavaScript(bridgeScript);
    } on PlatformException {
      return;
    }
    await _run(s, '__ds.setMuted($_muted)');
    await _run(s, '__ds.setActive(${s == _front})');
  }

  Future<Map<String, dynamic>?> _ask(Source s, String method) async {
    try {
      final raw = await _web[s]!.runJavaScriptReturningResult(
        'window.__ds ? __ds.$method() : "null"',
      );
      // Android returns a JSON-encoded string, iOS returns the string itself.
      var value = jsonDecode('$raw');
      if (value is String) value = jsonDecode(value);
      return value as Map<String, dynamic>?;
    } on Exception {
      return null;
    }
  }

  Future<void> _refreshReady() async {
    for (final s in Source.values) {
      final state = await _ask(s, 'state');
      if (!mounted) return;
      if (state != null && state['key'] != _stuckOn[s]) _stuckOn.remove(s);
      final feed =
          state?['feed'] == true &&
          state?['blocked'] != true &&
          !_stuckOn.containsKey(s);
      if (feed != _ready.contains(s)) {
        setState(() => feed ? _ready.add(s) : _ready.remove(s));
      }
    }
    if (!_started && _ready.isNotEmpty) {
      _started = true;
      if (!_ready.contains(_front)) _show(_ready.first);
      _mixer.shown(_front);
    }
  }

  void _show(Source s) {
    if (s == _front) return;
    final old = _front;
    setState(() {
      _behind = old;
      _front = s;
    });
    _run(s, '__ds.setActive(true)');
    _run(old, '__ds.setActive(false)');
    _slide.forward(from: 0).whenComplete(() {
      if (mounted && _behind == old) setState(() => _behind = null);
    });
  }

  /// The site receives the same swipe and moves to its own next video, so it
  /// has fresh content when the mixer returns to it.
  Future<void> _onSwipeUp() async {
    final from = _front;
    final touch = await _ask(from, 'touch');
    if (!mounted || from != _front || touch?['feed'] != true) return;
    // A video hidden by a dialog says nothing about the user's taste.
    if (touch!['blocked'] != true) {
      final rating = Mixer.rate(
        watched: (touch['watched'] as num).toDouble(),
        duration: (touch['duration'] as num).toDouble(),
        liked: touch['liked'] == true,
      );
      _mixer.learn(from, rating);
      widget.prefs.setDouble('score.${from.name}', _mixer.score[from]!);
    }
    final next = _mixer.next(_ready);
    if (next != null) _show(next);
    await Future<void>.delayed(const Duration(milliseconds: 1500));
    final now = await _ask(from, 'state');
    if (now == null || now['key'] != touch['key']) return;
    _stuckOn[from] = '${now['key']}';
    if (mounted) setState(() => _ready.remove(from));
    // Do not leave the user on a page that ignored the swipe.
    if (mounted && _front == from) {
      final other = _mixer.next(_ready);
      if (other != null) _show(other);
    }
  }

  Future<void> _onBack() async {
    if (await _web[_front]!.canGoBack()) {
      await _web[_front]!.goBack();
    } else {
      await SystemNavigator.pop();
    }
  }

  void _openSettings() {
    showModalBottomSheet<void>(
      context: context,
      isScrollControlled: true,
      backgroundColor: const Color(0xFF111111),
      builder: (_) => SettingsSheet(
        mixer: _mixer,
        ready: _ready,
        onBoost: (s, v) => widget.prefs.setDouble('boost.${s.name}', v),
        onSignIn: (s) {
          _signingIn.add(s);
          _web[s]!.loadRequest(Uri.parse(s.loginUrl));
          _started = true;
          _show(s);
        },
        onOpenFeed: (s) {
          _web[s]!.loadRequest(Uri.parse(s.feedUrl));
          _show(s);
        },
        onReset: () {
          _mixer.resetLearning();
          for (final s in Source.values) {
            widget.prefs.remove('score.${s.name}');
          }
        },
        onSignOutAll: () async {
          await WebViewCookieManager().clearCookies();
          for (final s in Source.values) {
            await _web[s]!.clearLocalStorage();
            await _web[s]!.loadRequest(Uri.parse(s.feedUrl));
          }
        },
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    return PopScope(
      canPop: false,
      onPopInvokedWithResult: (didPop, _) {
        if (!didPop) _onBack();
      },
      child: Scaffold(
        body: SafeArea(
          child: Column(
            children: [
              _bar(),
              Expanded(
                child: LayoutBuilder(
                  builder: (_, box) => ClipRect(
                    child: Listener(
                      onPointerDown: (e) => _down = e.position,
                      onPointerUp: (e) {
                        final d = e.position - (_down ?? e.position);
                        _down = null;
                        if (d.dy < -_swipeDistance &&
                            d.dy.abs() > d.dx.abs() * 1.5) {
                          _onSwipeUp();
                        }
                      },
                      child: AnimatedBuilder(
                        animation: _slide,
                        builder: (_, _) => Stack(
                          fit: StackFit.expand,
                          children: [
                            // Fixed child order keeps every WebView alive.
                            for (final s in _paintOrder())
                              Transform.translate(
                                key: ValueKey(s),
                                offset: Offset(0, _offset(s) * box.maxHeight),
                                child: WebViewWidget(controller: _web[s]!),
                              ),
                          ],
                        ),
                      ),
                    ),
                  ),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }

  /// Front page last, so that it slides in over the page it replaces.
  List<Source> _paintOrder() => [
    for (final s in Source.values)
      if (s != _front && s != _behind) s,
    ?_behind,
    _front,
  ];

  double _offset(Source s) {
    if (s == _front) return 1 - Curves.easeOutCubic.transform(_slide.value);
    return s == _behind ? 0 : 1;
  }

  Widget _bar() => SizedBox(
    height: 40,
    child: Row(
      children: [
        const SizedBox(width: 8),
        for (final s in Source.values)
          if (_mixer.boost[s]! > 0) _chip(s),
        const Spacer(),
        IconButton(
          tooltip: _muted ? 'Unmute' : 'Mute',
          iconSize: 20,
          onPressed: () {
            setState(() => _muted = !_muted);
            for (final s in Source.values) {
              _run(s, '__ds.setMuted($_muted)');
            }
          },
          icon: Icon(_muted ? Icons.volume_off : Icons.volume_up),
        ),
        IconButton(
          tooltip: 'Settings',
          iconSize: 20,
          onPressed: _openSettings,
          icon: const Icon(Icons.tune),
        ),
      ],
    ),
  );

  Widget _chip(Source s) {
    final on = s == _front;
    final ready = _ready.contains(s);
    return Semantics(
      button: true,
      selected: on,
      label: ready ? s.label : '${s.label}, not ready',
      excludeSemantics: true,
      child: InkWell(
        borderRadius: BorderRadius.circular(20),
        onTap: () => _show(s),
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 9, vertical: 9),
          child: Row(
            children: [
              Icon(
                ready ? Icons.circle : Icons.error_outline,
                size: ready ? 8 : 13,
                color: ready ? s.color : Colors.white38,
              ),
              const SizedBox(width: 5),
              Text(
                s.label,
                style: TextStyle(
                  fontSize: 13,
                  fontWeight: on ? FontWeight.w700 : FontWeight.w400,
                  color: on ? Colors.white : Colors.white54,
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
