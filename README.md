![Doomscroll](docs/images/banner.png)

# Doomscroll

One vertical feed that mixes TikTok, Instagram Reels and YouTube Shorts, and learns how much of each you like.

**[Download the latest APK](https://github.com/serdevir91/doomscroll/releases/latest)** · Android 7.0 or newer · MIT

> Early prototype. It was tested on an Android emulator without signing in. Real sign-in, real phones and iOS are not tested yet.

## What it does

- **One swipe, three sites.** Each swipe brings the next video from TikTok, Reels or Shorts.
- **Learns your mix.** Watch time, quick skips and double-taps change how often each site appears.
- **You stay in control.** Push a site up, turn it off, or reset what the app has learned.
- **Your own feeds.** Sign in on the sites' own pages, and each site keeps recommending videos for your account.
- **Stays in the feed.** "Open in our app" pop-ups are closed and jumps to app stores are blocked.

<img src="docs/images/mix-settings.png" width="360" alt="Mix settings with a slider, a sign-in button and an open-feed button for each site">

## Install

Pick the file for your phone from the [releases page](https://github.com/serdevir91/doomscroll/releases/latest):

| File ending | Phones |
|---|---|
| `arm64-v8a.apk` | Almost every phone since 2017. Start with this one |
| `armeabi-v7a.apk` | Older 32-bit phones |
| `x86_64.apk` | Emulators and some Chromebooks |

1. Open the APK on the phone and allow installs from your browser or file manager.
2. Open Doomscroll, tap **TikTok** at the top and answer its cookie question.
3. Tap the settings icon at the top right and use **Sign in** for each site.

`SHA256SUMS.txt` in each release holds the checksums.

## How it works

The app keeps the three official mobile sites open in three WebViews. Your swipe goes to the site on screen, which moves to its own next video. At the same moment the mixer picks a site and slides it in, so every site always has a fresh video ready.

Which site comes next is decided on the phone:

- Each video gets a score from 0 to 1. A skip within 2 seconds is 0 and a double-tap is 1. Otherwise it is the part you watched, where 30 seconds counts as a full watch.
- A site's share follows its running score, multiplied by your slider.
- Every enabled site keeps at least 12 % of the feed.
- One site shows at most 3 videos in a row while another is available.

Which video a site shows is still up to that site.

## Privacy

- Doomscroll has no server, no analytics and no ads of its own.
- Passwords are typed on the sites' own pages. The app's script does not run on separate sign-in providers such as `accounts.google.com`, and it never reads form fields or cookies.
- Scores and slider positions stay on the phone. **Sign out everywhere** clears the cookies.
- The sites themselves still track you and show ads as they do in any browser.

## Known limits

- Google may refuse sign-in inside a WebView. Shorts then works signed out.
- Signed out, TikTok stops after a few videos. It leaves the mix until you sign in.
- A redesign of one of the sites can break it here until the app is updated.

## Build

Needs Flutter 3.47 or newer.

```sh
flutter pub get
flutter analyze && flutter test
flutter build apk --release --split-per-abi
```

Without `android/key.properties` the build is signed with the debug key.

| Path | Content |
|---|---|
| `lib/mixer.dart` | Scores and the choice of the next site |
| `lib/bridge.dart` | Script that reads playback state in the three sites |
| `lib/main.dart` | WebViews, swipes and transitions |
| `lib/settings_sheet.dart` | Mix settings and sign-in |

[AGENTS.md](AGENTS.md) collects the lessons learned about each site.

## Legal

Doomscroll is an independent project. It is not affiliated with, endorsed by or sponsored by TikTok, Instagram, Meta, YouTube or Google. Their names and trademarks belong to their owners. The app hosts and downloads no videos. Your use of each site is subject to that site's terms, and it is up to you to check that using it this way is allowed.

Released under the [MIT License](LICENSE).
