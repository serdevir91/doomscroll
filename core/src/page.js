// Added to the pages of the three video sites only, never to sign-in providers.
// It hides the site's own controls, reports what plays, and presses the site's
// buttons when the user presses ours. It does not read cookies or passwords.
(function () {
  if (window.__ds) return;
  var host = location.hostname;
  var TT = /(^|\.)tiktok\.com$/.test(host);
  var IG = /(^|\.)instagram\.com$/.test(host);
  var YT = /(^|\.)youtube\.com$/.test(host);
  if (!TT && !IG && !YT) return;

  var active = false, muted = false, clean = true;
  var key = '', watched = 0, lastTime = 0, unmutedKey = '';
  var posters = {};

  function $(sel, root) { return (root || document).querySelector(sel); }
  function all(sel, root) { return [].slice.call((root || document).querySelectorAll(sel)); }
  function text(el) { return el ? el.textContent.replace(/\s+/g, ' ').trim() : ''; }

  // ---------------------------------------------------------------- playback

  // Our own controls hold the focus, but Instagram plays only in a focused and
  // visible page.
  document.hasFocus = function () { return active; };
  Object.defineProperty(document, 'hidden', { get: function () { return false; } });
  Object.defineProperty(document, 'visibilityState', { get: function () { return 'visible'; } });
  addEventListener('visibilitychange', function (e) { e.stopImmediatePropagation(); }, true);

  // While a page is in the background its play requests wait here. The site
  // never sees a pause, so it does not think that the user stopped the video.
  var media = HTMLMediaElement.prototype;
  var nativePlay = media.play, nativePause = media.pause;
  var held = new Map(), hiddenPause = new WeakSet();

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
    hiddenPause.add(v);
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
    if (hiddenPause.has(e.target)) { hiddenPause.delete(e.target); e.stopImmediatePropagation(); }
  }, true);

  // -------------------------------------------------------------------- feed

  function onFeed() {
    var p = location.pathname;
    if (TT) return /^\/(foryou|[a-z-]+\/foryou|@[^/]+\/video\/.*)?$/.test(p);
    if (IG) return /^\/reels?\//.test(p);
    return /^\/shorts/.test(p);
  }

  function current() {
    var best = null, area = 0, w = innerWidth, h = innerHeight;
    all('video').forEach(function (v) {
      var r = v.getBoundingClientRect();
      var a = Math.max(0, Math.min(r.right, w) - Math.max(r.left, 0)) *
              Math.max(0, Math.min(r.bottom, h) - Math.max(r.top, 0));
      if (a > area) { area = a; best = v; }
    });
    if (area > w * h * 0.2) return best;
    // Shorts keeps its player off screen until the first play.
    return onFeed() ? $('video') : null;
  }

  /** The part of the page that belongs to one video. */
  function card(v) {
    if (TT) return $('[data-e2e=video-slide-active]') || (v && v.closest('[data-e2e^=video-slide]'));
    if (YT) return $('#shorts-video') || document;
    for (var c = v; c && c.parentElement; c = c.parentElement) {
      if (c.parentElement.querySelectorAll('video').length > 1) return c;
    }
    return document;
  }

  function buttons(v) {
    var c = card(v);
    if (!c) return {};
    if (TT) return { like: $('[data-e2e=like-icon]', c), comment: $('[data-e2e=comment-icon]', c) };
    if (YT) {
      // An ad has no like button, so the places in the bar count, not the buttons.
      var bar = all('reel-action-bar-view-model > *', c);
      return { like: $('like-button-view-model button', c), comment: bar[1] && $('button', bar[1]) };
    }
    // Instagram: the labels are translated, so the order of the column counts.
    var column = all('[role=button]', c).filter(function (e) {
      var s = $('svg[aria-label]', e), r = e.getBoundingClientRect();
      return s && !$('[role=button]', e) && r.width > 0 && r.left > innerWidth * 0.7;
    });
    return { like: column[0], comment: column[1] };
  }

  function isRed(color) {
    var m = /rgba?\((\d+), (\d+), (\d+)/.exec(color || '');
    return !!m && +m[1] > 200 && +m[2] < 90 && +m[3] < 130;
  }

  function isLiked(b) {
    if (!b) return false;
    if (YT) return b.getAttribute('aria-pressed') === 'true';
    if (TT && b.hasAttribute('data-liked')) return b.getAttribute('data-liked') !== '0';
    return all('svg, svg path', b).some(function (e) {
      var s = getComputedStyle(e);
      return isRed(s.fill) || isRed(s.color);
    });
  }

  /**
   * The code in the address of one reel. Instagram changes the address late or not
   * at all, but its player knows the number, and the code is that number in base 64.
   */
  function reelCode(v) {
    var name = v && Object.keys(v).filter(function (k) { return k.indexOf('__reactFiber') === 0; })[0];
    for (var f = name && v[name], i = 0; f && i < 40; f = f.return, i++) {
      var p = f.memoizedProps || {};
      var id = /^(?:POLARIS_)?(\d{15,})$/.exec(p.videoFBID || p.mediaId || '');
      if (!id) continue;
      var out = '';
      for (var n = BigInt(id[1]); n > 0n; n /= 64n) {
        out = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_'[Number(n % 64n)] + out;
      }
      return out;
    }
    return '';
  }

  function videoId() {
    if (YT) return (/^\/shorts\/([\w-]+)/.exec(location.pathname) || [])[1] || '';
    if (IG) return reelCode(current()) || (active && (/^\/reels?\/([\w-]+)/.exec(location.pathname) || [])[1]) || '';
    // TikTok writes the number of a feed video nowhere in the page, only in the
    // properties of its own component.
    var c = $('[data-e2e=video-slide-active]');
    var name = c && Object.keys(c).filter(function (k) { return k.indexOf('__reactFiber') === 0; })[0];
    for (var f = name && c[name], i = 0; f && i < 8; f = f.return, i++) {
      var id = f.memoizedProps && f.memoizedProps.id;
      if (/^\d{15,}$/.test(id)) return String(id);
    }
    return (/\d{15,}/.exec(location.pathname) || [])[0] || '';
  }

  // Instagram updates the address late, so its key is the media file.
  function keyOf(v) {
    if (IG) return v ? (v.currentSrc || v.src).split('?')[0] : '';
    return videoId() || (v ? v.currentSrc : '');
  }

  var LABELS = /^(ad|sponsored|sponsorlu|promoted|reklam|paid partnership|ücretli ortaklık|promotional content|contains paid promotion|ai content|creator labeled as ai-generated)$/i;

  function describe(v) {
    var c = card(v), b = buttons(v), id = videoId();
    var o = { author: '', name: '', avatar: '', caption: '', poster: '', url: '', label: '',
              likes: '', comments: '', liked: isLiked(b.like) };
    if (!c) return o;
    var img, link;
    if (TT) {
      link = $('a[href^="/@"]', c);
      o.author = link ? link.getAttribute('href').slice(2).split(/[/?]/)[0] : '';
      o.name = text($('[data-e2e=video-username]', c));
      var face = $('[data-e2e=video-author-avatar]', c);
      o.avatar = face ? (/url\("?([^")]+)/.exec(getComputedStyle(face).backgroundImage) || [])[1] || '' : '';
      var still = $('img[alt][class*=Poster]', c);
      o.poster = still ? still.src : '';
      o.caption = text($('[class*=OverflowContainer]', c)) || (still ? still.alt : '');
      o.likes = text($('[data-e2e=like-count]', c));
      o.comments = text($('[data-e2e=comment-count]', c));
      if (o.author && id) o.url = 'https://www.tiktok.com/@' + o.author + '/video/' + id;
    } else if (IG) {
      link = $('a[href$="/reels/"]', c);
      o.author = link ? link.getAttribute('href').split('/')[1] : '';
      img = $('a[href$="/reels/"] img', c) || $('a img', c);
      var cap = all('[role=presentation] [role=button] span', c).filter(function (e) { return text(e); })[0];
      o.caption = text(cap);
      o.likes = text(b.like);
      o.comments = text(b.comment);
      // Icons carry their label as text ("Like71.4K").
      [['likes', b.like], ['comments', b.comment]].forEach(function (p) {
        var t = p[1] && $('svg title', p[1]);
        if (t && o[p[0]].indexOf(text(t)) === 0) o[p[0]] = o[p[0]].slice(text(t).length).trim();
      });
      var photo = all('img', c).filter(function (e) { return e.getBoundingClientRect().width > innerWidth * 0.6; })[0];
      // Instagram removes the still picture when the video starts.
      if (photo) posters[keyOf(v)] = photo.src;
      o.poster = posters[keyOf(v)] || '';
      if (id) o.url = 'https://www.instagram.com/reel/' + id + '/';
    } else {
      link = $('.ytReelChannelBarViewModelHost a[href^="/@"]', c) || $('a[href^="/@"]', c);
      o.author = link ? decodeURIComponent(link.getAttribute('href').slice(2).split('/')[0]) : '';
      img = $('.ytReelChannelBarViewModelHost img', c);
      o.caption = text($('.ytShortsVideoTitleViewModelHost', c));
      // A video by several creators has their names, but no link.
      o.name = o.author ? '' : text($('.ytReelChannelBarViewModelChannelName', c));
      var bar = all('reel-action-bar-view-model > *', c);
      o.likes = text(bar[0] && $('[role=text]', bar[0]));
      o.comments = text(bar[1] && $('[role=text]', bar[1]));
      if (id) {
        o.url = 'https://www.youtube.com/shorts/' + id;
        o.poster = 'https://i.ytimg.com/vi/' + id + '/hqdefault.jpg';
      }
    }
    if (img) o.avatar = img.src;
    var labels = all('span, div, a', c).filter(function (e) {
      return !e.firstElementChild && LABELS.test(e.textContent.trim());
    });
    o.label = labels.length ? text(labels[0]) : '';
    o.ad = /^(ad|sponsored|sponsorlu|promoted|reklam)$/i.test(o.label);
    return o;
  }

  // ----------------------------------------------------------------- dialogs

  // Presses the close button of "open in our app" pop-ups. Sign-in, cookie and
  // age dialogs stay for the user.
  function closePromo() {
    var button = $('button[data-e2e$="-cta-cancel-btn"]');
    if (!button) {
      var d = all('[role=dialog]').filter(function (x) {
        return $('a[href^="intent:"], a[href^="instagram:"]', x) && !$('input', x);
      })[0];
      // The close icon sits beside the dialog. Stop before the feed itself, so
      // that no like or follow button is ever pressed.
      for (; d && !button && !$('video', d); d = d.parentElement) {
        button = all('[role=button], button', d).filter(function (b) {
          var icon = $('svg', b);
          return icon && b.textContent.trim() === icon.textContent.trim();
        })[0];
      }
    }
    if (button) button.click();
  }

  /** A dialog that waits for the user's answer. */
  function blocked() {
    return all('[role=dialog], [aria-modal=true], [class*=DivModalContainer], tiktok-cookie-banner').some(function (d) {
      if ($('video', d)) return false;
      var r = d.getBoundingClientRect();
      var s = getComputedStyle(d);
      // The banner element stays in the page after the answer; its buttons go.
      if (d.shadowRoot) return all('button', d.shadowRoot).some(function (b) { return b.getBoundingClientRect().height > 0; });
      if (s.display === 'none' || s.opacity === '0' || !(d.innerText || d.textContent).trim()) return false;
      return r.width > innerWidth * 0.5 && r.height > 120 &&
             r.top < innerHeight * 0.75 && r.bottom > innerHeight * 0.4;
    });
  }

  // ------------------------------------------------------------------- looks

  // Only the video stays visible. Hidden elements still get our clicks, and
  // hidden layers cost no drawing time.
  var sheet = new CSSStyleSheet();
  sheet.replaceSync(
    'html.ds-clean, html.ds-clean body { background: #000 !important; }' +
    'html.ds-clean body, html.ds-clean body *, html.ds-clean body *::before, html.ds-clean body *::after {' +
    ' visibility: hidden !important; backdrop-filter: none !important; }' +
    'html.ds-clean video { visibility: visible !important; }' +
    'html.ds-clean video[data-ds] { left: 0 !important; top: 0 !important; width: 100% !important; }' +
    'html.ds-clean img[data-ds] { visibility: visible !important; width: 100% !important; }' +
    'html.ds-clean video[data-ds=cover], html.ds-clean img[data-ds=cover] { object-fit: cover !important; }' +
    'html.ds-clean video[data-ds=contain], html.ds-clean img[data-ds=contain] { object-fit: contain !important; }' +
    // The next Short waits with its first picture in the background of its place.
    (YT ? 'html.ds-clean video[data-ds] { height: calc(100vh - 48px) !important; }' +
          'html.ds-clean .carousel-item { visibility: visible !important; }' : ''));
  document.adoptedStyleSheets = document.adoptedStyleSheets.concat(sheet);

  function dress(v) {
    document.documentElement.classList.toggle('ds-clean', clean && onFeed() && !blocked());
    if (!onFeed()) return;
    if (YT) { if (v) fit(v, v.videoWidth, v.videoHeight); return; }
    var videos = all('video');
    videos.forEach(function (x) { fit(x, x.videoWidth, x.videoHeight); });
    // The still picture fills the time until a video has its first frame.
    all('img').forEach(function (i) {
      var r = i.getBoundingClientRect();
      if (r.height < innerHeight * 0.6 || r.width < innerWidth * 0.8 || Math.abs(r.top) > innerHeight * 1.5) return;
      var plays = videos.some(function (x) {
        return x.readyState > 1 && x.currentTime > 0 && Math.abs(x.getBoundingClientRect().top - r.top) < 90;
      });
      if (plays) i.removeAttribute('data-ds');
      // TikTok's pictures are small squares at times, but it fits them to the video.
      else if (TT) i.setAttribute('data-ds', 'own');
      else fit(i, i.naturalWidth, i.naturalHeight);
    });
  }

  function fit(e, width, height) {
    if (!width) return;
    var how = height / width > 1.5 ? 'cover' : 'contain';
    if (e.getAttribute('data-ds') !== how) e.setAttribute('data-ds', how);
  }

  /** Instagram loads a video only when it plays; the next two have to be ready before. */
  function preload(v) {
    var top = v.getBoundingClientRect().top, h = innerHeight;
    all('video').forEach(function (x) {
      var d = x.getBoundingClientRect().top - top;
      if (d > h * 0.5 && d < h * 2.5 && x.preload === 'none' && !x.readyState) x.preload = 'auto';
    });
  }

  // Instagram keeps every passed video open. After about five, the next ones do
  // not load any more, so videos that are far behind give their data back.
  var closed = new WeakSet();
  function release(now) {
    all('video').forEach(function (v) {
      var far = v.getBoundingClientRect().top < -1.5 * innerHeight;
      if (far && v !== now && v.readyState && !closed.has(v)) {
        closed.add(v);
        held.delete(v);
        v.preload = 'none';
        v.load();
      } else if (!far && closed.has(v)) {
        closed.delete(v);
        v.preload = 'auto';
      }
    });
  }

  // -------------------------------------------------------------------- loop

  function tick() {
    var v = current();
    closePromo();
    dress(v);
    if (IG) { release(v); settle(v); }
    if (!active) {
      // Catches videos started by the autoplay attribute.
      all('video').forEach(freeze);
      // Instagram loads a video only when it plays. This one is up next.
      if (v && !v.readyState && v.preload === 'none' && !closed.has(v)) v.preload = 'auto';
      // The one after it loads while this one waits, so the page is ready again at once.
      if (IG && v && v.readyState > 2) preload(v);
      return;
    }
    if (!v) return;
    var k = keyOf(v);
    if (k !== key) { key = k; watched = 0; lastTime = v.currentTime; }
    var d = v.currentTime - lastTime;
    if (d > 0 && d < 2) watched += d;
    lastTime = v.currentTime;
    if (IG && watched > 0.7) preload(v);
    if (muted) v.muted = true;
    // Sites mute again while a video starts; later the user's choice wins.
    else if (unmutedKey !== k) { v.muted = false; if (watched > 1.5) unmutedKey = k; }
  }
  setInterval(tick, 250);

  // --------------------------------------------------------------- movement

  function swipe(up) {
    var c = $('[data-e2e=video-slide-active]') || $('[data-e2e=video-card]');
    if (!c) return;
    var h = innerHeight, from = h * (up ? 0.75 : 0.25), to = h * (up ? 0.2 : 0.8);
    function touch(type, y) {
      var t = new Touch({ identifier: 1, target: c, clientX: 180, clientY: y, pageX: 180, pageY: y });
      var on = type === 'touchend' ? [] : [t];
      c.dispatchEvent(new TouchEvent(type, { bubbles: true, cancelable: true, touches: on, targetTouches: on, changedTouches: [t] }));
    }
    var step = 0;
    touch('touchstart', from);
    var timer = setInterval(function () {
      step++;
      touch('touchmove', from + (to - from) * step / 8);
      if (step === 8) { clearInterval(timer); touch('touchend', to); }
    }, 12);
  }

  function scroller(e) {
    while (e && !/scroll|auto/.test(getComputedStyle(e).overflowY)) e = e.parentElement;
    return e;
  }

  // Instagram's reels get a new height with the page, but the list keeps its old
  // place and often the old distance between the reels, so two half videos would
  // be on screen. This is the reel to go back to.
  var anchor = null, restTop = -1, touched = false;

  /** How far a reel is from its place at the top of the list. */
  function offset(v) {
    var e = v && v.isConnected && scroller(v);
    return e ? card(v).getBoundingClientRect().top - e.getBoundingClientRect().top : 0;
  }

  /** Puts the reels one page height apart, as the site does after its next change. */
  function space(v) {
    var c = v && v.isConnected && card(v);
    if (!c || c === document) return;
    var rows = [].slice.call(c.parentElement.children).map(function (x) {
      var at = /^translate3d\(0px, ([\d.]+)px, 0px\)$/.exec(x.style.transform);
      return x.style.transform === 'none' ? { e: x, top: 0 } : at && { e: x, top: +at[1] };
    }).filter(Boolean).sort(function (a, b) { return a.top - b.top; });
    if (rows.length < 2) return;
    var old = rows[1].top - rows[0].top, height = c.getBoundingClientRect().height;
    if (old < 100 || height < 100 || Math.abs(old - height) < 1) return;
    var first = Math.round(rows[0].top / old);
    rows.forEach(function (x, i) {
      x.e.style.transform = first + i ? 'translate3d(0px, ' + (first + i) * height + 'px, 0px)' : 'none';
    });
  }

  function align() {
    if (!onFeed()) return;
    space(anchor);
    var d = offset(anchor);
    if (Math.abs(d) > 1) scroller(anchor).scrollTop += d;
  }

  /** Keeps one whole reel on screen when nothing moves. */
  function settle(v) {
    var e = v && scroller(v);
    if (!e || !onFeed()) return;
    var still = !touched && e.scrollTop === restTop;
    restTop = e.scrollTop;
    if (Math.abs(offset(v)) <= 2) anchor = v;
    if (still) { anchor = v; align(); restTop = e.scrollTop; }
  }

  if (IG) {
    addEventListener('resize', function () {
      align();
      // The site changes the heights a moment later.
      [60, 250, 600].forEach(function (t) { setTimeout(align, t); });
    });
    addEventListener('touchstart', function () { touched = true; }, true);
    ['touchend', 'touchcancel'].forEach(function (t) {
      addEventListener(t, function (e) { touched = e.touches.length > 0; restTop = -1; }, true);
    });
  }

  function scrollReels(direction, seen) {
    var v = current(), e = scroller(v);
    if (!e) return;
    var height = card(v).getBoundingClientRect().height || e.clientHeight;
    e.scrollTo({ top: (Math.round(e.scrollTop / height) + direction) * height, behavior: seen ? 'smooth' : 'auto' });
  }

  /** Goes to the next or last video; `seen` when the user watches it happen. */
  function move(direction, seen) {
    if (TT) return swipe(direction > 0);
    if (IG) return scrollReels(direction, seen);
    var b = $('.ytShortsCarouselShortsA11yNavButton' + (direction > 0 ? ':last-of-type' : ''));
    if (b && !b.disabled) b.click();
  }

  // ----------------------------------------------------------------- account

  // The user's name on the site, so that several accounts can be told apart.
  var myName = '', nextLook = 0;
  function me() {
    if (myName || Date.now() < nextLook) return myName;
    nextLook = Date.now() + 5000;
    try {
      if (TT) {
        var data = JSON.parse($('#__UNIVERSAL_DATA_FOR_REHYDRATION__').textContent);
        myName = data.__DEFAULT_SCOPE__['webapp.app-context'].user.uniqueId || '';
      } else if (IG) {
        // The last link of the bar at the bottom is the user's own page.
        var mine = all('a[href^="/"]').filter(function (a) {
          var r = a.getBoundingClientRect();
          return /^\/[\w.]+\/$/.test(a.getAttribute('href')) && $('img', a) &&
                 r.left > innerWidth * 0.75 && r.bottom > innerHeight - 90 && r.bottom < innerHeight + 10;
        })[0];
        myName = mine ? mine.getAttribute('href').split('/')[1] : '';
      }
    } catch (e) {}
    return myName;
  }

  // ------------------------------------------------------------------ search

  /** Videos on a search page of the site. */
  function results() {
    var out = [];
    function add(url, author, caption, img) {
      var poster = img ? img.currentSrc || img.src : '';
      if (url) out.push({ url: url, author: author || '', caption: caption || '', poster: poster.indexOf('https:') === 0 ? poster : '' });
    }
    if (YT) {
      all('a[href^="/shorts/"]').forEach(function (a) {
        var title = $('h3', a);
        var id = a.getAttribute('href').split(/[/?&]/)[2];
        // Pictures further down load only on scrolling; this address always has one.
        if (title) add('https://www.youtube.com/shorts/' + id, '', text(title), { src: 'https://i.ytimg.com/vi/' + id + '/hqdefault.jpg' });
      });
    } else if (IG) {
      all('a[href*="/reel/"]').forEach(function (a) {
        var id = (/\/reel\/([\w-]+)/.exec(a.getAttribute('href')) || [])[1], img = $('img', a);
        var author = (/^\/([\w.]+)\/reel\//.exec(a.getAttribute('href')) || [])[1];
        if (id && img) add('https://www.instagram.com/reel/' + id + '/', author, img.alt, img);
      });
    } else {
      all('[data-e2e=video] img').forEach(function (img) {
        var link = img.closest('[data-key-interaction], [data-e2e=video-item]');
        link = link && $('a[href*="/video/"]', link);
        var m = link && /\/@([^/]+)\/video\/(\d+)/.exec(link.getAttribute('href'));
        // On some pages only the component behind the picture knows the number.
        var author = m ? m[1] : (/\(@([\w.]+)\)/.exec(img.alt) || [])[1];
        var id = m ? m[2] : itemId(img);
        var caption = (/: "(.*)"$/.exec(img.alt) || [])[1] || (link && link.title.replace(/\s*\| TikTok$/, '')) || img.alt;
        if (author && id) add('https://www.tiktok.com/@' + author + '/video/' + id, author, caption, img);
      });
    }
    return JSON.stringify(out);
  }

  function itemId(el) {
    for (var up = 0; el && up < 4; up++, el = el.parentElement) {
      var name = Object.keys(el).filter(function (k) { return k.indexOf('__reactFiber') === 0; })[0];
      for (var f = name && el[name], i = 0; f && i < 14; f = f.return, i++) {
        var p = f.memoizedProps || {};
        var id = [p.itemId, p.video_id, p.etVideoShowParams && p.etVideoShowParams.itemId, p.schemeParams && p.schemeParams.id]
          .filter(function (x) { return /^\d{15,}$/.test(x); })[0];
        if (id) return String(id);
      }
    }
    return '';
  }

  window.__ds = {
    results: results,
    more: function () { scrollTo(0, document.documentElement.scrollHeight); },
    active: function (on) {
      if (on === active) return;
      active = on;
      window.dispatchEvent(new Event(on ? 'focus' : 'blur'));
      if (!on) { all('video').forEach(freeze); return; }
      unmutedKey = '';
      var waiting = Array.from(held);
      held.clear();
      waiting.forEach(function (pair) {
        if (pair[0].isConnected) nativePlay.call(pair[0]).then(pair[1].ok, pair[1].fail);
      });
      // A site that never asked to play still has to start.
      setTimeout(function () {
        var v = current();
        if (active && v && v.paused && !waiting.length) v.play().catch(function () {});
      }, 400);
    },
    mute: function (on) { muted = on; unmutedKey = ''; },
    clean: function (on) {
      clean = on;
      // Closes the comments that our button opened.
      var close = on && YT && $('.ytWebScrimHiddenButton');
      if (close) close.click();
      dress(current());
    },
    move: function (n) { move(n, false); },
    roll: function (n) { move(n, true); },
    toggle: function () {
      var v = current();
      if (v) v.paused ? v.play().catch(function () {}) : v.pause();
    },
    seek: function (part) { var v = current(); if (v && isFinite(v.duration)) v.currentTime = v.duration * part; },
    like: function (on) {
      var b = buttons(current()).like;
      if (b && isLiked(b) !== on) b.click();
    },
    comments: function () { var b = buttons(current()).comment; if (b) b.click(); },
    state: function () {
      var v = current(), o = describe(v);
      o.key = keyOf(v);
      o.feed = onFeed() && !!v;
      o.blocked = blocked();
      var talk = buttons(v).comment;
      o.no_comments = !!talk && (talk.disabled || talk.getAttribute('aria-disabled') === 'true');
      o.active = active;
      o.loaded = !!v && v.readyState >= 2;
      o.paused = !v || v.paused;
      o.time = v ? v.currentTime : 0;
      o.duration = v && isFinite(v.duration) ? v.duration : 0;
      o.watched = watched;
      o.me = me();
      return JSON.stringify(o);
    }
  };
  tick();
})();
