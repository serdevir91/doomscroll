# Doomscroll

Flutter app (Android first, iOS untested) that mixes TikTok, Instagram Reels and YouTube Shorts in one vertical feed. Shared as APKs on GitHub, not on a store. The app baseline (update, review, IAP) is left out on purpose.

## How it works
- `lib/main.dart`: three live WebViews on the official mobile sites. A swipe reaches the site itself, which moves to its own next video, while the mixer slides the chosen site in on top. No video or feed data is extracted.
- `lib/mixer.dart`: share per site from watch time, skips and double-taps, times the user's slider. Minimum share 12 %, at most 3 videos in a row from one site.
- `lib/bridge.dart`: script added to the three sites only, never to sign-in providers.
- Users sign in on the sites' own pages; cookies stay in the WebView.

## Lessons
- Never pause a background page's video in a way the site can see: Instagram takes it as a user pause and never resumes. `play()` calls are held until the page is in front.
- Instagram plays only when `document.hasFocus()` is true.
- Shorts keeps its `<video>` one screen above the viewport until the first play.
- Signed out, TikTok stops after about 2 videos and redirects to its app (custom schemes, `*.onelink.me`, Play Store). Those are blocked and the site leaves the mix until it shows a new video. Do not work around the limit; sign in.
- Only "open in app" pop-ups are closed automatically. Sign-in, cookie and age dialogs stay for the user.
- Selectors break when a site changes; check `closePromo`, `onFeed` and `current` first.

## Commands
`flutter analyze && flutter test`, then `flutter build apk --release --split-per-abi`.
Release key: `~/SigningBackup/doomscroll`, copied to `android/key.properties` (ignored by git). Never make a new key: phones would refuse the update.
Icons and banner: `python3 assets/icon/make_icon.py`.
Release: raise `version` in `pubspec.yaml`, build, name the files `doomscroll-<version>-<abi>.apk`, add `SHA256SUMS.txt`, `gh release create v<version>`.
Debug builds expose the pages: `adb forward tcp:9333 localabstract:webview_devtools_remote_<pid>`.
