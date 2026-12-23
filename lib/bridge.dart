/// Script added to every page. It reads playback state and holds background
/// pages silent. It does not read credentials, page text or cookies.
const bridgeScript = r'''
(function () {
  if (window.__ds) return;
  // Not on sign-in providers such as accounts.google.com.
  if (!/(^|\.)(tiktok|instagram|youtube)\.com$/.test(location.hostname)) return;
  var active = false, muted = false, liked = false;
  var key = '', watched = 0, lastTime = 0, unmutedKey = '';
  var touch = null, lastTap = 0;

  function current() {
    var best = null, area = 0, w = innerWidth, h = innerHeight;
    document.querySelectorAll('video').forEach(function (v) {
      var r = v.getBoundingClientRect();
      var a = Math.max(0, Math.min(r.right, w) - Math.max(r.left, 0)) *
              Math.max(0, Math.min(r.bottom, h) - Math.max(r.top, 0));
      if (a > area) { area = a; best = v; }
    });
    if (area > w * h * 0.2) return best;
    // Shorts keeps its player off screen until the first play.
    return onFeed() ? document.querySelector('video') : null;
  }

  function onFeed() {
    var p = location.pathname, h = location.hostname;
    if (h.endsWith('tiktok.com')) return /^\/(foryou|[a-z-]+\/foryou|@[^/]+\/video\/.*)?$/.test(p);
    if (h.endsWith('instagram.com')) return /^\/reels?\//.test(p);
    if (h.endsWith('youtube.com')) return /^\/shorts/.test(p);
    return false;
  }

  function scroller(el) {
    for (; el && el !== document.body; el = el.parentElement) {
      var o = getComputedStyle(el).overflowY;
      if ((o === 'auto' || o === 'scroll') && el.scrollHeight > el.clientHeight + 4) return el;
    }
    return null;
  }

  // Presses the close button of "open in our app" pop-ups. Sign-in, cookie and
  // age dialogs stay for the user.
  function closePromo() {
    var button = document.querySelector('button[data-e2e$="-cta-cancel-btn"]');
    if (!button) {
      var d = [].find.call(document.querySelectorAll('[role=dialog]'), function (x) {
        return x.querySelector('a[href^="intent:"], a[href^="instagram:"]') &&
               !x.querySelector('input');
      });
      // The close icon sits beside the dialog. Stop before the feed itself, so
      // that no like or follow button is ever pressed.
      for (; d && !button && !d.querySelector('video'); d = d.parentElement) {
        button = [].find.call(d.querySelectorAll('[role=button], button'), function (b) {
          var icon = b.querySelector('svg');
          return icon && b.textContent.trim() === icon.textContent.trim();
        });
      }
    }
    if (button) button.click();
  }

  // A dialog over the middle of the page hides the video.
  function blocked() {
    var e = document.elementFromPoint(innerWidth / 2, innerHeight / 2);
    var d = e && e.closest('[role=dialog], [role=presentation]');
    return !!d && !d.querySelector('video');
  }

  function keyOf(v) { return location.pathname + '|' + (v ? v.currentSrc : ''); }

  function snapshot() {
    var v = current();
    return { key: keyOf(v), feed: onFeed() && !!v, blocked: blocked(), active: active, watched: watched, liked: liked,
             duration: v && isFinite(v.duration) ? v.duration : 0 };
  }

  addEventListener('touchstart', function (e) {
    var v = current(), s = scroller(e.target);
    touch = snapshot();
    // A list that does not hold the video is a panel, such as comments.
    touch.feed = touch.feed && e.touches.length === 1 && (!s || s.contains(v));
    if (e.timeStamp - lastTap < 300) liked = true;
    lastTap = e.timeStamp;
  }, { capture: true, passive: true });

  // Flutter keeps the native focus, but Instagram plays only in a focused page.
  document.hasFocus = function () { return active; };

  // While a page is in the background its play requests wait here. The site
  // never sees a pause, so it does not think that the user stopped the video.
  var media = HTMLMediaElement.prototype;
  var nativePlay = media.play, nativePause = media.pause;
  var held = new Map(), hidden = new WeakSet();

  function hold(v) {
    if (!held.has(v)) {
      var entry = {};
      entry.promise = new Promise(function (ok, fail) { entry.ok = ok; entry.fail = fail; });
      entry.promise.catch(function () {});
      held.set(v, entry);
    }
    return held.get(v).promise;
  }

  function freeze(v) {
    if (v.paused) return;
    hold(v);
    hidden.add(v);
    nativePause.call(v);
  }

  media.play = function () { return active ? nativePlay.call(this) : hold(this); };
  media.pause = function () {
    var entry = held.get(this);
    if (entry) {
      held.delete(this);
      entry.fail(new DOMException('Interrupted by pause()', 'AbortError'));
    }
    return nativePause.call(this);
  };

  addEventListener('pause', function (e) {
    if (hidden.has(e.target)) { hidden.delete(e.target); e.stopImmediatePropagation(); }
  }, true);

  setInterval(function () {
    closePromo();
    if (!active) {
      // Catches videos started by the autoplay attribute.
      document.querySelectorAll('video').forEach(freeze);
      return;
    }
    var v = current();
    if (!v) return;
    var k = keyOf(v);
    if (k !== key) { key = k; watched = 0; liked = false; lastTime = v.currentTime; }
    var d = v.currentTime - lastTime;
    if (d > 0 && d < 2) watched += d;
    lastTime = v.currentTime;
    if (muted) v.muted = true;
    // Sites mute again while a video starts; later the user's choice wins.
    else if (unmutedKey !== k) { v.muted = false; if (watched > 1.5) unmutedKey = k; }
  }, 250);

  window.__ds = {
    setActive: function (on) {
      if (on === active) return;
      active = on;
      window.dispatchEvent(new Event(on ? 'focus' : 'blur'));
      if (!on) { document.querySelectorAll('video').forEach(freeze); return; }
      unmutedKey = '';
      var waiting = Array.from(held);
      held.clear();
      waiting.forEach(function (pair) {
        if (pair[0].isConnected) nativePlay.call(pair[0]).then(pair[1].ok, pair[1].fail);
      });
    },
    setMuted: function (on) { muted = on; unmutedKey = ''; },
    touch: function () { return JSON.stringify(touch || { feed: false }); },
    state: function () { return JSON.stringify(snapshot()); }
  };
})();
''';
