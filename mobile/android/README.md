# Stream Tube for Android

Stream Tube for Android brings the Stream Tube Desktop browsing interface to phones. The interface is built in Slint and the Android runtime uses RustFerry. The desktop project was created by Avaneesh Inamdar.

Home opens to a video feed with music, games, tech, and live categories. Swipe through the feed to load more videos. The bottom bar switches between Home, Shorts, Subscriptions, and Library. Shorts opens a portrait player. Swipe up for the next video or down to go back.

For you mixes videos related to recent watches and searches with uploads from followed channels. Imported YouTube subscriptions are included after account connection.

Search opens from the header and accepts video titles and YouTube video or playlist links. Tap a video to watch it in a queue. The watch screen has a timeline, play and pause, ten-second jumps and fullscreen. You can save or share the video, open its channel and scroll through its description.

Settings offers the same 11 interface languages as the desktop app, the device language, and a thumbnail toggle. Subscriptions, saved videos, and viewing history work locally. Sign in from Subscriptions or Settings to read your YouTube subscriptions. Settings also lets you switch accounts, refresh subscriptions and disconnect.

SponsorBlock skips sponsor, self-promotion and interaction segments. It marks other supported segments below the player. Settings also offers DeArrow titles and thumbnails and Return YouTube Dislike counts.

## Build

Install Rust 1.92 or newer, JDK 17, Android SDK Platform 36, Build Tools 36, Android NDK 29, and Gradle 8.14.3. Set `ANDROID_HOME` and `ANDROID_NDK_HOME` to the SDK and NDK directories.

```powershell
rustup target add aarch64-linux-android x86_64-linux-android
cargo install cargo-ferry --version 0.1.0 --locked
cargo ferry check
cargo test --locked --lib
./tools/build-account-apk.ps1
```

On macOS or Linux, run the shell version of the script instead:

```sh
tools/build-account-apk.sh
```

It needs `python3` and reads the same environment variables. Set `GRADLE` to point at Gradle 8.14.3 if `gradle` on your `PATH` is a different version, and `ANDROID_BUILD_TOOLS` to use a Build Tools directory other than 36.0.0 (the newest installed 36.x is used if 36.0.0 is missing).

Run the commands from `mobile/android`. The script builds the Rust libraries and Android bridge with RustFerry, packages Google Play services with the Android Gradle plugin, and signs `target/google-play/Stream-Tube-Android-0.1.0.apk` with the local RustFerry signing identity.

## Releases and updates

Each desktop release also ships `StreamTube-<version>-android.apk`, built by `.github/workflows/android.yml` from the release tag. The APK holds arm64-v8a and x86_64 libraries and installs on Android 8.0 and newer. The app takes its version from the release, so the Android build of 1.0.2 reports 1.0.2.

*Settings → Check for updates* asks GitHub for the latest release. When it is newer and has an Android APK, *Install update* downloads it and opens the system install prompt. The first time, Android asks to allow Stream Tube to install apps. Builds from a fork can follow their own releases with `STREAM_TUBE_UPDATE_REPO=owner/repo`.

Android installs an update only when it is signed with the same key as the installed app. Store the release key in the repository secrets `ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS` and optionally `ANDROID_KEY_PASSWORD`. Without them the workflow signs with a throwaway key, and every release has to be installed fresh. Locally, `tools/build-account-apk.sh` reads the same values from `ANDROID_KEYSTORE`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS` and `ANDROID_KEY_PASSWORD`.

## Google authorization

Enable YouTube Data API v3 in Google Cloud. Create an Android OAuth client for `io.github.shiroksh.streamtube` and enter the SHA-1 fingerprint printed by the build. During testing, add the Google account to the project's OAuth test audience.

Sign-in uses the Google Play services authorization dialog. Stream Tube requests `youtube.readonly` and fetches the account's channel name and subscriptions. See the [privacy notice](PRIVACY.md) for details.

## Attribution

The Android source is MIT licensed. Slint is used under the [Slint Royalty-free License](https://slint.dev/agreements/slint-royalty-free-license.pdf) and credited in Settings. The release includes dependency licenses.

[![Made with Slint](https://slint.dev/logo/MadeWithSlint-logo-light.svg)](https://slint.dev/)
