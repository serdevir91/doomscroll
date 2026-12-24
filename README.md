![Doomscroll](docs/images/banner.png)

# Doomscroll

One vertical feed that mixes TikTok, Instagram Reels and YouTube Shorts, with one look for every video, your own profile, and a mix that learns your taste.

**[Download the latest APK](https://github.com/serdevir91/doomscroll/releases/latest)** · Android 8.0 or newer · MIT

> Early version. It was tested on an Android emulator without signing in. Real sign-in and real phones are not tested yet.

![The feed, the search and the profile](docs/images/screens.png)

## What it does

- **One swipe, three sites.** Each swipe brings the next video from TikTok, Reels or Shorts. Up to five videos have loaded in the background, so the next one starts at once.
- **One look.** The same buttons, captions and progress line on every video. The sites' own controls are hidden.
- **Your profile.** Name, picture, watch statistics, and a library with your liked, saved and watched videos from all three sites.
- **Search on all three sites.** One search shows videos from TikTok, Instagram and YouTube together. A result plays in the feed.
- **Learns your taste.** Watch time, skips, likes and "Show less like this" change which sites, hashtags and creators come next.
- **You stay in control.** Push a site up, turn it off, or reset what the app has learned.
- **Your own feeds.** Connect your accounts on the sites' own sign-in pages. A like in Doomscroll then also likes the video on its site.
- **Several accounts per site.** Add a second account under **Accounts** and switch without signing in again. This needs a recent Android System WebView.
- **Updates itself.** The app looks for a new release here on GitHub and installs it when you agree.

## Install

Pick the file for your phone from the [releases page](https://github.com/serdevir91/doomscroll/releases/latest):

| File ending | Phones |
|---|---|
| `arm64-v8a.apk` | Almost every phone since 2017. Start with this one |
| `armeabi-v7a.apk` | Older 32-bit phones |
| `x86_64.apk` | Emulators and some Chromebooks |

1. Open the APK on the phone and allow installs from your browser or file manager.
2. Open Doomscroll, choose a name and tap **Connect** for each site you use.

### Sign in

| Site | Ways to sign in |
|---|---|
| YouTube | Google account. Start here: TikTok's Google button can use the same session |
| TikTok | **Continue with Google**, the TikTok app on the same phone, or a password |
| Instagram | Name and password. Its mobile site offers nothing else |

Doomscroll cannot take over a sign-in from your browser. Android keeps the cookies of a browser and of other apps apart.

`SHA256SUMS.txt` in each release holds the checksums. A new version installs over an older one. 0.1.0 has no updater, so install the next version by hand once.

## How it works

The app keeps the three official mobile sites open in up to six WebViews, so that several videos wait while you watch one. Phones with less memory get fewer: four below 6 GB, three below 4 GB. Signed out, TikTok and Instagram get one each, because they end a guest's feed after a few videos. A small script hides their controls, reads what is on screen (creator, caption, counts) and presses the site's own buttons when you press ours. The page in front is drawn, and the one that comes next is ready behind it. Only when nothing else is ready does your finger scroll the site itself.

Everything the app decides happens in a Rust core on the phone:

- Each video gets a score from 0 to 1. A skip within 2 seconds is 0 and a like is 1. Otherwise it is the part you watched, where 30 seconds counts as a full watch.
- The score teaches the app about the site, the hashtags and the creator.
- The next video is drawn from the ones that wait, weighted by your slider, the site's score and how much you like their hashtags and creators.
- Every enabled site keeps at least 12 % of the draw, and one site plays at most 2 videos in a row while another one waits. The site on screen is drawn less often, so the sites mix well.

Which videos a site offers is still up to that site.

### How fast is the next video?

Time from the end of the swipe to the first moving picture, on a connection held at 2.5 Mbit/s with 120 ms delay, signed out, two runs of each version:

| | 0.3.0 | 0.4.0 |
|---|---|---|
| 20 swipes, one every 3 seconds | 3 took more than a second, 2 had not started before the next swipe | all within 0.3 s |
| 24 swipes as fast as possible | 3 within 0.3 s | 14 within 0.3 s |

The page process uses about 80 MB more memory for this. A very slow connection still sets the limit when you skip many videos in a row.

### Compared with 0.1.0

Version 0.1.0 was a Flutter app. arm64 release builds on the same emulator:

| | 0.1.0 | 0.2.0 |
|---|---|---|
| APK size | 16.9 MB | 0.7 MB |
| CPU while swiping | 54–95 % | 35–50 % |
| Late frames while swiping | 50–64 % | 6–17 % |
| App memory | 163–171 MB | 127–131 MB |

12 swipes in 30 seconds, several runs, signed out. CPU is in percent of one core, for the app, its page process and the video decoder. The numbers move with the videos that the sites send.

## Privacy

- Doomscroll has no server, no analytics and no ads of its own. The profile exists only on your phone and is not synced to another one.
- Passwords are typed on the sites' own pages. The app's script does not run on separate sign-in providers such as `accounts.google.com`, and it never reads form fields.
- To show whether an account is connected, the app checks that the site's session cookie exists. It does not keep the cookie or send it anywhere.
- The app itself contacts only GitHub, to look for updates, and the sites' picture servers. The sites still track you as they do in any browser.
- Ads stay in the feed, are marked, and keep an **Open ad** button.

## Known limits

- Google may refuse sign-in inside a WebView. Shorts then works signed out.
- Signed out, Instagram and TikTok search only their public pages, which hold fewer videos.
- Signed out, TikTok and Instagram end their feeds after a few videos. They leave the mix until you connect them.
- YouTube and TikTok show comments in the site's own view, Instagram's open over the video. TikTok and Instagram need a sign-in for them.
- A redesign of one of the sites can break it here until the app is updated.
- Android only.

## Build

Needs Rust with the Android targets, the Android SDK with an NDK, JDK 17 and zsh.

```sh
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
cargo test
scripts/build_android.sh release      # one APK per ABI in dist/
```

Without `android/key.properties` the build is signed with the debug key.

| Path | Content |
|---|---|
| `core/src/app.rs` | The state machine: events in, commands and screen content out |
| `core/src/mixer.rs` | Taste and the choice of the next video |
| `core/src/site.rs` | Addresses, search pages and names of the three sites |
| `core/src/profile.rs` | Profile, accounts, library and statistics |
| `core/src/page.js` | Script for the pages of the three sites |
| `android/rust` | JNI bridge to the core |
| `android/app` | Kotlin shell: WebViews, gestures and drawing. Android offers WebView only to Java and Kotlin |

[AGENTS.md](AGENTS.md) collects the lessons learned about each site.

## Legal

Doomscroll is an independent project. It is not affiliated with, endorsed by or sponsored by TikTok, Instagram, Meta, YouTube or Google. Their names and trademarks belong to their owners. The app hosts and downloads no videos. Your use of each site is subject to that site's terms, and it is up to you to check that using it this way is allowed.

Icons: [Material Symbols](https://fonts.google.com/icons), Apache License 2.0. Released under the [MIT License](LICENSE).
