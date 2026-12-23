# Doomscroll

Android app that mixes TikTok, Instagram Reels and YouTube Shorts in one vertical feed with its own controls and a local profile. Rust core plus a thin Kotlin shell. Shared as APKs on GitHub, not on a store: it hides the sites' controls. IAP and store review are left out on purpose; the updater reads GitHub releases.

## How it works
- `core/`: all logic, no Android code. `App::handle_json(event)` returns `{cmds, ui, view}`. `app.rs` has the state machine and a simulated phone (`Phone`) for tests, `mixer.rs` the taste, `profile.rs` the one JSON file, `update.rs` the release lookup.
- `core/src/page.js`: added to the three sites only, never to sign-in providers. Hides the site's controls with `visibility: hidden`, reports `state()`, presses the site's buttons.
- `android/rust`: JNI (`open`, `send`, `update`, `mayOpen`). `android/app`: `Pages.kt` WebViews and slides, `Feed.kt` controls and gestures, `Screens.kt` the other screens. Kotlin runs commands and draws; decisions belong in Rust.
- A page moves to its next video right after it leaves the screen, loads it, then becomes INVISIBLE until its turn. The curtain hides a page that has to move while it is in front.

## Lessons
- Never pause a background page's video in a way the site can see: Instagram takes it as a user pause and never resumes. `play()` calls are held until the page is in front.
- Instagram plays only when `document.hasFocus()` is true, loads the next video only on play (`preload` is set to `auto` for the waiting one), and stops loading after about 5 open videos (`release` gives far ones back).
- Shorts keeps its `<video>` one screen above the viewport until the first play. Videos by several creators have a name but no link.
- TikTok writes the video id only in React props. Its cookie banner element stays after the answer; look at its buttons.
- Signed out, TikTok ends after about 2 videos and Instagram after about 7 ("Sign up", "Open app"). The site leaves the mix and the user is told once. Do not work around the limit; sign in. A connected site that stops reloads its feed.
- Only "open in app" pop-ups are closed automatically. Sign-in, cookie and age dialogs stay for the user.
- `isFrameRatePowerSavingsBalanced = false`: otherwise the display jumps between 30 and 60 Hz and scrolling stutters.
- Target 36 calls `onBackPressed` only with `enableOnBackInvokedCallback="false"` in the manifest.
- A dead WebView renderer kills the app unless `onRenderProcessGone` replaces the view.
- Emulators decode 4K HEVC in software; a stuck 4K video there is not a bug.
- Selectors break when a site changes; check `closePromo`, `onFeed`, `current` and `describe` first.

## Commands
- `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
- `scripts/build_android.sh [release|debug] [abi ...]` puts APKs in `dist/`. Debug builds expose the pages: `adb forward tcp:9333 localabstract:webview_devtools_remote_<pid>`.
- Test updates: `GRADLE_ARGS="-PtestVersionCode=4999 -PtestVersionName=0.0.1"`.
- Icons and banner: `python3 assets/icon/make_icon.py`.

## Release
Raise `versionCode` and `versionName` in `android/app/build.gradle.kts` and `version` in both `Cargo.toml` files, build release, check with `apksigner verify --print-certs` (CN=Erdevir Labs), add `SHA256SUMS.txt`, then `gh release create v<version>`. The updater needs the names `doomscroll-<version>-<abi>.apk`.
Release key: `~/SigningBackup/doomscroll`, copied to `android/key.properties` (ignored by git). Never make a new key: phones would refuse the update.
