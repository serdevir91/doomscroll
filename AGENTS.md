# Doomscroll

Android app that mixes TikTok, Instagram Reels and YouTube Shorts in one vertical feed with its own controls and a local profile. Rust core plus a thin Kotlin shell. Two builds: `github` (APKs that update themselves from GitHub releases) and `play` (Play updates, review card, the optional Supporter purchase, no install permission). Only `Updater.kt` and `Shop.kt` differ.

## How it works
- `core/`: all logic, no Android code. `App::handle_json(event)` returns `{cmds, ui, view}`. `app.rs` has the state machine and a simulated phone (`Phone`) for tests, `mixer.rs` the taste, `profile.rs` the one JSON file, `update.rs` the release lookup.
- `core/src/page.js`: added to the three sites only, never to sign-in providers. Hides the site's controls with `visibility: hidden`, reports `state()`, presses the site's buttons.
- `android/rust`: JNI (`open`, `send`, `update`, `mayOpen`). `android/app`: `Pages.kt` WebViews and slides, `Feed.kt` controls and gestures, `Screens.kt` the other screens. Kotlin runs commands and draws; decisions belong in Rust.
- A site can have up to 3 pages (`Tab`: `shorts`, `shorts:1`), 6 in total by phone memory (`memory()`); `grow` opens them one at a time after the first video plays and `known` skips videos that another page has or the user has seen. Signed-out TikTok and Instagram get one page. Sign-in, accounts and visits use page 0; `use_account` closes the others.
- A page moves to its next video right after it leaves the screen, loads it, then becomes INVISIBLE until its turn. The next page is chosen early (`choose_early`) and parked one line above the bottom edge (`park`), so it is ready without being drawn in full.
- The page in front goes on by itself only when nothing else is ready; after `TAKE_OVER` a page that became ready replaces it. `Pages.Finger` hands the finger's touches to that WebView ("roll"); the core sends `roll(n)` after `NUDGE` if the site did not follow. The curtain only covers a page that has to load an address.
- Accounts: one WebView store per account (`<site>-<id>`, id 0 is the default store) through `androidx.webkit` profiles. `trial` holds a new account until its sign-in ends.
- Search: one extra WebView per site opens `site.search_urls()`, `page.js` `results()` reads the videos, the core mixes them.

## Lessons
- A browser's sign-in cannot be shared with a WebView. "Continue with Google" opens a window (`onCreateWindow`), which must stay a second view: the page behind waits for its answer. TikTok's "Use TikTok app" link goes to the app through `sign_in_app`; the page polls for the result. The user agent is not faked.
- YouTube has another video before the first one of a session. Going back checks the id and opens the wanted address if it is wrong.
- YouTube's next Short waits as a background picture of `.carousel-item`; TikTok's still pictures keep the site's own fit.
- Never pause a background page's video in a way the site can see: Instagram takes it as a user pause and never resumes. `play()` calls are held until the page is in front.
- Instagram plays only when `document.hasFocus()` is true, loads the next video only on play (`preload` is set to `auto` for the waiting one), and stops loading after about 5 open videos (`release` gives far ones back).
- Instagram's reels are absolute rows that keep their old distance (`translate3d`) when the page changes size; `space`, `align` and `settle` put one whole reel back on screen. Its address stays at the first reel when signed out; `reelCode` makes the code from the player's number.
- Instagram's comment button does nothing in our pages. Comments are the page `/p/<code>/comments/` in a sheet (`Cmd::Sheet`), which needs a sign-in. Signed out, TikTok's own comment button only shows an endless spinner, so the app asks for a sign-in there too.
- Shorts keeps its `<video>` one screen above the viewport until the first play. Videos by several creators have a name but no link.
- TikTok writes the video id only in React props. Its cookie banner element stays after the answer; look at its buttons.
- Signed out, TikTok ends after about 2 videos and Instagram after about 7 ("Sign up", "Open app"). The site leaves the mix and the user is told once. Do not work around the limit; sign in. A connected site that stops reloads its feed.
- Only "open in app" pop-ups are closed automatically. Sign-in, cookie and age dialogs stay for the user.
- `isFrameRatePowerSavingsBalanced = false`: otherwise the display jumps between 30 and 60 Hz and scrolling stutters.
- Target 36 calls `onBackPressed` only with `enableOnBackInvokedCallback="false"` in the manifest.
- A dead WebView renderer kills the app unless `onRenderProcessGone` replaces the view.
- Emulators decode 4K HEVC in software; a stuck 4K video there is not a bug.
- Selectors break when a site changes; check `closePromo`, `onFeed`, `current` and `describe` first.

- The emulator's `network speed` does not slow its Wi-Fi. For a slow line use a throttling CONNECT proxy and `settings put global http_proxy 10.0.2.2:<port>` (undo with `:0`).

## Commands
- `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
- `scripts/build_android.sh [release|debug] [abi ...]` puts APKs in `dist/`; `SHOP=play` before it builds the Play version, `scripts/build_android.sh bundle` the AAB. Debug builds expose the pages: `adb forward tcp:9333 localabstract:webview_devtools_remote_<pid>`.
- Test updates: `GRADLE_ARGS="-PtestVersionCode=4999 -PtestVersionName=0.0.1"`.
- Emulator for smoothness checks: `emulator -avd <name> -gpu host -feature -Vulkan`. The default software GPU drops most frames, and results between runs of one build differ by up to 25 points; interleave runs.
- Gradle "Unresolved reference 'webkit'": its cache was cleaned; run `./gradlew --stop` and build again.
- Icons and banner: `python3 assets/icon/make_icon.py`.

## Release
Raise `versionCode` and `versionName` in `android/app/build.gradle.kts` and `version` in both `Cargo.toml` files, build release, check with `apksigner verify --print-certs` (CN=Erdevir Labs), add `SHA256SUMS.txt`, then `gh release create v<version>`. The updater needs the names `doomscroll-<version>-<abi>.apk`.
Google Play: app id 4975960891499039476, `store/` holds the listing (`store_tools/`), declarations and products; upload with `upload_to_playstore.py --app doomscroll`. Play signs with its own key, so a Play install and a GitHub APK cannot replace each other. Store pictures show only our own channel's videos. Play's "Webviews and Affiliate Spam" policy forbids webviews of sites without the owners' permission, and being free and open source is no exemption. The owner decided on 2026-12-24 not to send it for review: the app is shared through GitHub releases only, and the prepared Play changes stay unsent.
Release key: `~/SigningBackup/doomscroll`, copied to `android/key.properties` (ignored by git). Never make a new key: phones would refuse the update.
