# Safari watch-history prototype

## Install the notarised 1.0.4 ZIP

Use `StreamTube-1.0.4-macos-arm64-Safari-Notarised-Playback-Fixed.zip`.
Its SHA-256 is
`37d066b6f341438f82141282c4ae9737cde495485f5bfa651760a27c41dc1149`.

1. With Homebrew installed, run `brew install mpv` for playback.
2. In Finder, open the ZIP and copy **Stream Tube Safari Test (macos-104).app**
   into **Applications**. Open it from **Applications**. If a launch from the
   extracted folder stalled the Safari connection, quit Stream Tube and reopen
   the Applications copy before retrying.
3. In the Safari profile you use for YouTube, open **Safari → Settings →
   Extensions** and enable **Stream Tube Watch History (macos-104)**. Leave
   **Allow unsigned extensions** off.
4. In Stream Tube, open **Settings → General** and select **Connect** next to
   **YouTube watch history and comment reactions**. Choose **Use Safari** if
   offered.
5. On the signed-in YouTube tab, open the matching Safari toolbar extension,
   grant access to YouTube if prompted, and choose **Connect YouTube**. Stream
   Tube should show **Connected as**.

The corrected ZIP passed Gatekeeper, Homebrew mpv playback and the Safari
connection in isolated Apple Silicon guests on **macOS 27.3 (26C5047e)** with
**Safari 27.3** and **macOS Tahoe 26.6.2 (25G83)** with **Safari 26.6.2**.
Both guests used **Homebrew mpv 0.42.0**. **Allow unsigned extensions** was off
during the successful handoffs.
The macOS 27.3 guest also passed the first connection in a clean Safari profile.

**Watch History resume.** A video can show a progress bar in YouTube Watch
History and still restart at `0:00`. Both Safari-only controls on Tahoe 26.6.2
showed progress and opened without a resume timestamp.
[Artemis test](#104-artemis-watch-history-result-on-tahoe) ·
[1.0.4 Tahoe Watch History controls](#104-tahoe-watch-history-controls)

## Build and connect a local prototype

Build the prototype from the repository root on Apple Silicon with Xcode and the
[macOS build dependencies](../../../README.md#macos-local-build). Node.js is
needed to run the extension tests.

```bash
STREAMTUBE_SAFARI_PROTOTYPE=1 RUSTUP_TOOLCHAIN=1.100.0 bash packaging/macos/build-app.sh
node --test packaging/macos/safari-history/connect.test.cjs
```

The build produces a separately identified **Stream Tube Safari Prototype.app**
with an embedded Safari extension. Its default data directory is
`~/Library/Application Support/StreamTube Safari Prototype`. Set
`STREAMTUBE_SAFARI_SIGNING_IDENTITY` to a development signing identity to use it
for both bundles. With the default local ad hoc signing, Safari requires its
documented developer approval before it will load the extension.
[Running a Safari web extension](https://developer.apple.com/documentation/safariservices/running-your-safari-web-extension)

For Developer ID builds, use the [signing step](#sign-with-developer-id) before
notarising the bundle. See the installation steps and Safari test results below.
[Notarised 1.0.3 guest verification](#notarised-103-guest-verification) ·
[Notarised 1.0.2 release](#verified-notarised-102-build-on-safari-273)

1. Open the prototype, then enable **Stream Tube Watch History** in Safari.
2. In Stream Tube, select **Connect** next to **YouTube watch history and
   comment reactions** under **Settings → General**.
   Choose **Use Safari** if the dialog also shows a Chromium browser.
3. In the YouTube tab, sign in and open **Stream Tube Watch History** from
   the Safari toolbar. Grant access to YouTube when Safari asks, then reopen the
   extension if needed and choose **Connect YouTube**.
4. Return to Stream Tube and check that Settings shows **Connected as**. Play a
   video in the native player with watch history enabled. Let it play for at
   least 30 seconds, then close the player and note the position.
5. In the same signed-in account, confirm the video appears in YouTube history.
   Open it from history and compare its starting position with where playback
   stopped.

The extension requests access to `www.youtube.com`. After you choose to connect,
it sends the YouTube session cookies from the active Safari profile to Stream
Tube over a one-time loopback connection tied to the open dialog. Stream Tube
uses one connection for playback reporting and comment reactions. It keeps the
session in memory until you disconnect or quit. Reconnect after restarting the
prototype. The device-code sign-in for recommendations and subscriptions is optional.

## If Safari does not list the extension

For the notarised ZIP, keep **Allow unsigned extensions** off and follow the
[Finder installation steps](#install-the-notarised-104-zip). Make sure the app
and the extension have the same label.

### Local ad hoc builds

In Safari on the Mac or VM running Stream Tube, check **Settings → Developer →
Allow unsigned extensions**. If the Developer tab is missing, enable
**Show features for web developers** in **Settings → Advanced**. Keep Safari
running while you troubleshoot because quitting resets the unsigned-extension
setting. [Apple’s Safari extension testing guide](https://developer.apple.com/documentation/safariservices/running-your-safari-web-extension)

If the checkbox is already selected and the extension is missing, verify the app
bundle and refresh the registration of its embedded extension. Replace the example
path with the path to the copy you opened.

```sh
app="/path/to/Stream Tube Safari Prototype.app"
extension="$app/Contents/PlugIns/Stream Tube Safari History Extension.appex"
codesign --verify --deep --strict "$app" && pluginkit -a "$extension"
```

Close and reopen Safari Settings without quitting Safari, then select
**Extensions** again. Once **Stream Tube Watch History** appears, enable it and
continue with **Connect** in Stream Tube.

## Like or dislike comments

1. Open a video’s comments in Stream Tube. If the browser account is still
   disconnected, choose **Connect to react to comments** to open the same
   connection dialog as in Settings.
2. Choose **Reload comments** and use the comment’s like or dislike button.
   Click the selected button again to clear your reaction.
3. Choose **Reload comments** again to fetch the saved reaction from YouTube.

Voting and reloading happen in Stream Tube. Use **Disconnect** in **Settings →
General** to stop sharing the session for both watch history and reactions.

In the Apple Silicon 1.0.0 foreground test, the like and dislike each survived
**Reload comments** on Blender Studio’s [Sprite Fright](https://www.youtube.com/watch?v=_cMxraX_5RE).
The test reaction was cleared and a final reload confirmed the comment was unrated.

## Build a test copy alongside older prototypes

Set `STREAMTUBE_SAFARI_TEST_ID` to a label for this copy. Use 1–32 lowercase
ASCII letters, digits or hyphens, with a letter or digit at each end. The label
also enables Safari packaging.

```bash
STREAMTUBE_SAFARI_TEST_ID=resume-check RUSTUP_TOOLCHAIN=1.100.0 \
  bash packaging/macos/build-app.sh "$HOME/Downloads/StreamTube-builds"
```

Open the printed **Stream Tube Safari Test (resume-check).app** path and enable
**Stream Tube Watch History (resume-check)** in Safari for the profile you use
for YouTube. Start **Connect** in that app, then use the extension with the
same label on the YouTube tab and approve access when Safari asks.

Each label gets its own app and extension identifiers, URL scheme and data
directory. This example uses
`~/Library/Application Support/StreamTube Safari Test (resume-check)`. Use a
different label for each copy you want to keep available side by side. If you
rebuild with the same label, replace the previous copy with that label so
Safari has one app bundle for that extension identifier.

## Sign with Developer ID

Pass the app path printed by the build script and your **Developer ID
Application** identity to the signing script.

```bash
bash packaging/macos/sign-developer-id.sh "/path/to/Stream Tube Safari Test (resume-check).app" \
  "Developer ID Application: Name (TEAMID)"
```

The script signs the embedded Safari extension and the app with the hardened
runtime and a secure timestamp. The app's signing entitlements allow it to
load Homebrew's libmpv and let its LuaJIT dependency execute code generated in
memory. The extension uses its own sandbox and network entitlements.
After signing, submit the app in a ZIP to Apple for notarisation,
staple the ticket to the app, then create the distribution ZIP from the stapled
bundle.

## Diagnose a Safari connection

Enable handoff diagnostics in a separate test build.

```bash
STREAMTUBE_SAFARI_TEST_ID=safari-handoff-check STREAMTUBE_SAFARI_HANDOFF_DIAGNOSTICS=1 \
  RUSTUP_TOOLCHAIN=1.100.0 bash packaging/macos/build-app.sh
```

Start **Connect** in the labelled app, then use the extension with the same
label in your signed-in YouTube tab. The popup adds a row of diagnostic stages.
After the attempt, read the matching app and extension events from macOS.

```bash
log show --last 5m --style compact \
  --predicate 'eventMessage BEGINSWITH "StreamTube Safari handoff:"'
```

The popup records whether Safari opened the native port, received the challenge
and acknowledged the native handoff. The macOS log records SafariServices
dispatch results, whether the native extension reached the local app, and
whether YouTube verified the session. A successful SafariServices dispatch
records acceptance by the API. `challenge-received` records receipt in the
extension, and `app-youtube-connected` records end-to-end success. Diagnostics
record fixed stage names and, for a rejected SafariServices dispatch, a
recognised error domain or `other` with its numeric code. They exclude cookies,
tokens, account and profile details, addresses, URLs and raw error messages.
Standard builds leave handoff diagnostics off.

### Verified on Safari 27.3

On 29 November 2026, the GitHub-built `1dde18b` prototype failed to connect
after Safari 27.3 launched its verified extension. Safari logged that the native
extension connection was invalidated. The cause of that invalidation remains
unresolved.

On the same Mac, both `safari-273-handoff` and `safari-273-trace` connected
using their matching extensions alongside the existing prototypes. The second
test recorded `app-dispatch-accepted`, `extension-handoff-received`,
`app-loopback-acknowledged` and `app-youtube-connected`, confirming the
native handoff and YouTube verification.

## GitHub Actions and release packaging

The [macOS workflow](../../../.github/workflows/macos.yml) builds the standard
Apple Silicon ZIP and a separate `StreamTube-<version>-macos-arm64-Safari-Test.zip`.
Before uploading the Safari ZIP, the workflow extracts it and verifies the
extension, both Apple Silicon executables, the MIT licence and the nested code
signature. The Safari ZIP is ad hoc signed and requires the Safari testing setup
described above.

The release workflow on the macOS branch collects both ZIPs for the draft. If
the maintainer tags releases from `main` while the port remains on
`community/macos-apple-silicon`, the main release workflow can call the macOS
workflow and pass the full SHA of the matching macOS source commit. Set
`expected_version` from the release's tag check so a mismatched port fails before
packaging. Add the macOS job to the draft job's dependencies so both ZIPs are
included in the release checksums and provenance.

```yaml
  macos:
    needs: check
    uses: Avaneesh-Inamdar/Stream-Tube-Desktop/.github/workflows/macos.yml@MACOS_COMMIT_SHA
    with:
      source_ref: MACOS_COMMIT_SHA
      expected_version: ${{ needs.check.outputs.version }}
```

Replace both instances of `MACOS_COMMIT_SHA` with the commit that includes this
workflow and the matching port. When the release tag contains the macOS port
itself, the relative workflow call needs neither a separate ref nor a version
override.

## Playback diagnostics

Quit the running prototype and launch it with diagnostics enabled. Replace the
app path with the path printed by the build script.

```bash
open -a "/path/to/Stream Tube Safari Prototype.app" \
  --env STREAMTUBE_WATCH_HISTORY_DIAGNOSTICS=1 --stderr /path/to/streamtube-watch.log
```

Lines beginning with `Watch history:` show the timing and state fields sent
in each playback and watch-time request, alongside the HTTP status. A report
with `final=1` marks the end of playback. `http=unavailable` means no HTTP
response was received. The diagnostic lines exclude request URLs, headers,
session identifiers and video IDs. HTTP success confirms receipt of the request.

To check shutdown reporting, repeat the playback test once using **Quit Stream
Tube** from the app menu and once by closing the main window. Compare the final
report's `cmt` field with the saved playback position. On normal exit, Stream
Tube gives queued reports up to three seconds to finish. Check the video directly
in YouTube History to verify the resume position there.

## Verified quit and resume

On Apple Silicon, the Safari prototype at [commit `1302fee`](https://github.com/wwessex/Stream-Tube-Desktop/commit/1302fee903c4aecc07076b6bf55645344118c709)
played [CHARGE](https://www.youtube.com/watch?v=UXqq0ZvbOnk) from the beginning.
**Quit Stream Tube** saved the position and sent the final watch-time report.

| Check | Observed result |
| --- | --- |
| Saved position on quit | 57.208 seconds |
| Final watch-time report | `cmt=57.208`, `final=1`, HTTP `204` |
| Opened directly from YouTube Watch History in Safari | YouTube opened the video with `t=57s`, and playback advanced from `0:57` to `0:59`. |

The preceding periodic report was at `0:40`. The History entry resumed at the
final quit position to the whole second.

## Verified main-window close and resume

On Apple Silicon, the Safari prototype built from the fork’s `main` at
[commit `6b88ee4`](https://github.com/wwessex/Stream-Tube-Desktop/commit/6b88ee46e9e6b84a2e575d18795cbb8bc9e8b3fd)
played [Coffee Run](https://www.youtube.com/watch?v=PVGeM40dABA) from the beginning.
Selecting **Close Window** from the main window’s native controls saved the
position, sent the final watch-time report and exited Stream Tube.

| Check | Observed result |
| --- | --- |
| Saved position when the main window closed | 35.041 seconds |
| Final watch-time report | `cmt=35.041`, `final=1`, HTTP `204` |
| Opened directly from YouTube Watch History in Safari | YouTube opened the video with `t=35s`, and playback advanced from `0:35` to `0:37`. |

The preceding periodic report was at `0:25`. The History entry resumed at the
final position to the whole second.

## Verified last-window close with `resume-check`

On Apple Silicon, the 0.7.5-alpha build packaged with
`STREAMTUBE_SAFARI_TEST_ID=resume-check` connected through **Stream Tube Watch
History (resume-check)** alongside the older Safari prototypes. The test played
*Sintel* from the beginning and closed the last window during playback.
[Sintel – Open Movie by Blender Foundation](https://www.youtube.com/watch?v=eRsGyueVLvQ)

| Check | Observed result |
| --- | --- |
| Position saved when the last window closed | 42.042 seconds |
| Final watch-time report | `cmt=42.042`, `final=1`, HTTP `204` |
| Opened directly from YouTube Watch History in Safari | Safari opened the video with `t=42s`. Playback resumed at `0:42` and advanced to `0:44`. |

## Verified last-window close from PR #243

On Apple Silicon, the opt-in build from
[PR #243](https://github.com/Avaneesh-Inamdar/Stream-Tube-Desktop/pull/243) at
commit `9975d9a` connected through **Stream Tube Watch History (pr243-resume-check)**.
The test played [Sprite Fright](https://www.youtube.com/watch?v=_cMxraX_5RE) from
the beginning and used **⌘W** to close the last Stream Tube window during playback.

| Check | Observed result |
| --- | --- |
| Position saved when the last window closed | 43.208 seconds, confirmed in Stream Tube’s local history |
| Final watch-time report | `cmt=43.208`, `final=1`, HTTP `204` |
| Opened directly from YouTube Watch History in Safari | Safari opened the video with `t=43s`. Playback resumed at `0:43` and advanced to `0:46`. |

The preceding periodic report was at `0:40`. Safari resumed at the final close position to the whole second.

## Verified 1.0.2 first launch on macOS Tahoe

The locally built `StreamTube-1.0.2-macos-arm64-Safari-Test.zip` was extracted
in a clean Apple Silicon Tart guest running macOS Tahoe 26.6.2 and Safari 26.6.2.
The tested archive had SHA-256
`c73c26808798a05498ebaa9886d8dd52e398fc3abd3e5a615d1aa7e7dadcd4ec`.

| Check | Observed result |
| --- | --- |
| First launch | The extracted app and extension passed strict signature verification. Stream Tube opened to its Home feed from a fresh profile. |
| Homebrew mpv playback | Stream Tube loaded `libmpv` from Homebrew’s `mpv 0.42.0` installation. *Big Buck Bunny* rendered at 1080p, mpv reported stereo CoreAudio output, and Stream Tube saved `1:20` in its local history. |
| Live Safari connection | Safari initially omitted the registered extension with **Allow unsigned extensions** selected. After refreshing registration for the existing bundle and reopening Safari Settings, the extension appeared. The signed-in Safari session connected and Stream Tube showed **Connected as** under **YouTube watch history and comment reactions**. |

## Verified 1.0.2 last-window close on macOS Tahoe

In the same Tahoe guest, the extracted 1.0.2 app was relaunched with watch-history
diagnostics and reconnected to the signed-in Safari session. The test played a
video from the beginning, then used **⌘W** to close the last Stream Tube window
during playback. [Cosmos Laundromat – First Cycle](https://www.youtube.com/watch?v=wgcfwWw7Mj4)

| Check | Observed result |
| --- | --- |
| Position saved when the last window closed | 51.042 seconds in Stream Tube’s local history. The app exited after the close. |
| Final watch-time report | `cmt=50.875`, `final=1`, HTTP `204`. |
| Opened directly from YouTube Watch History in Safari | The History link specified `t=50s`. The first readable clock on the original open was `0:58`. On reload of that same link, the first readable clock was `0:51` and playback advanced to `0:52`. |

The preceding periodic report was at `0:45`. The History link requested the
whole-second position of the final report.

## Verified GitHub-built Safari extension on macOS Tahoe

The Safari test ZIP for commit `e8c51cf` was tested in an Apple Silicon Tart
guest running macOS Tahoe 26.6.2 and Safari 26.6.2. The downloaded archive had
SHA-256 `b16ec84c43755390ff98abe1ea12a5bc9da6423cc5795395296a106eb6dda99c`.
[PR #323 macOS workflow run](https://github.com/Avaneesh-Inamdar/Stream-Tube-Desktop/actions/runs/46209430177)

Safari’s Extensions list was empty after **Allow unsigned extensions** was
enabled. After [refreshing registration](#if-safari-does-not-list-the-extension)
with `pluginkit -a` for the installed bundle and reopening Safari Settings,
Safari listed **Stream Tube Watch History** as enabled.

On the signed-in YouTube tab, **Connect YouTube** reported **Session sent**.
Stream Tube showed **Connected as** under **YouTube watch history and comment
reactions**, and the running extension’s executable matched the one in the
downloaded ZIP.

## Verified notarised 1.0.2 build on Safari 27.3

The fork’s Apple Silicon release includes a **Developer ID Application**-signed
app and Safari extension. The app has a stapled Apple notarisation ticket, and
the ZIP includes the MIT licence. The ZIP is the build used for the tests below.
[Download and installation instructions](https://github.com/wwessex/Stream-Tube-Desktop/releases/tag/macos-safari-1.0.2)

On 1 December 2026, the notarised `StreamTube-1.0.2-macos-arm64-Safari-Notarised.zip`
was tested in an isolated Apple Silicon guest running macOS 27.3 (`26C5047e`)
and Safari 27.3. The same extracted **Stream Tube Safari Test (macos-102)**
bundle was moved to `/Applications` using Finder and reopened there. Gatekeeper
accepted it with `source=Notarized Developer ID`, both signatures verified, and
both signing hashes matched the originals from the ZIP. Playback used Homebrew
`mpv` 0.42.0. The extension’s macOS 12.0 deployment target describes its binary
metadata. The notarised app’s playback and Safari connection were verified on
the guest configuration above.

The app and the extension Safari launched during the retry ran from these
paths in the installed bundle.

```text
/Applications/Stream Tube Safari Test (macos-102).app/Contents/MacOS/streamtube
/Applications/Stream Tube Safari Test (macos-102).app/Contents/PlugIns/Stream Tube Safari History Extension.appex/Contents/MacOS/Stream Tube Safari History Extension
```

With **Allow unsigned extensions** off, **Connect YouTube** in **Stream Tube
Watch History (macos-102)** completed the handoff from the signed-in YouTube
tab. Stream Tube showed **Connected as** under **YouTube watch history and
comment reactions**.

### Verified Safari restart and reconnection

In the same guest, **Stream Tube Watch History (macos-102)** stayed enabled
after a full Safari quit and relaunch. **Allow unsigned extensions** was off
before and after the restart. The process log confirmed that the relaunched
Safari started a new extension process from the same notarised bundle in
`/Applications`.

The test disconnected the previous browser session in Stream Tube, started a
fresh **Connect**, and selected **Connect YouTube** in the relaunched Safari.
Stream Tube showed **Connected as** again under **YouTube watch history and
comment reactions**.

### Verified last-window close and resume

With the Safari connection active and **Allow unsigned extensions** off, the
notarised build played Blender Studio’s *Agent 327: Operation Barbershop* in the
same guest. Closing the last Stream Tube window during playback saved the
position and exited the app.

| Check | Observed result |
| --- | --- |
| Position saved on close | 73.000 seconds (`1:13`) in Stream Tube’s local history after the app exited. |
| First open from YouTube Watch History | The link specified [`t=72s`](https://www.youtube.com/watch?v=mN0zPOpADL4&t=72s), one second before the locally saved position. |
| Player reading after reloading that link | Playback had advanced to `1:16` when paused. |

An accidental seek while revealing the controls on the first open prompted the
reload.

### Verified final report with watch-history diagnostics

In the same macOS 27.3 guest, the notarised build was launched with
`STREAMTUBE_WATCH_HISTORY_DIAGNOSTICS=1` and played Blender Studio’s *WING IT!*
with no prior local history entry for that video. Closing the last Stream Tube
window during playback saved the position at **50.167 seconds**. The final
watch-time report (`final=1`) carried the same position, and YouTube returned
**HTTP 204**.

Opening the video directly from YouTube Watch History in Safari used
[`t=50s`](https://www.youtube.com/watch?v=u9lj-c29dxI&t=50s). The player resumed
at **0:50**, within 0.167 seconds of the saved position.

## Notarised 1.0.3 guest verification

On 1 December 2026, the Developer ID-signed
`StreamTube-1.0.3-macos-arm64-Safari-Notarised.zip` was tested in an isolated
Apple Silicon guest running macOS 27.3 (`26C5047e`) and Safari 27.3. Both
bundles passed strict signature verification after extraction, and the app’s
stapled Apple notarisation ticket validated. Gatekeeper accepted the installed
app as `Notarized Developer ID`. The tested ZIP had SHA-256
`290db845dbc13d4cdf571b59e75930144591fdfbe3739d5cae8ad5bb51d9f92a`.

In Finder, extract the ZIP, drag **Stream Tube Safari Test (macos-103).app**
into **Applications**, and open it from there. The initial Safari handoff
stalled while the app and extension were running from a temporary App
Translocation path. After the Finder move and relaunch, the guest log confirmed
that both processes ran from the bundle in `/Applications`.

With **Allow unsigned extensions** off, **Connect YouTube** in **Stream Tube
Watch History (macos-103)** handed off the signed-in Safari session. Stream Tube
showed **Connected as** under **YouTube watch history and comment reactions**
on two successive launches.

### First-time Safari connection and comment reactions

A separate test in the same guest used the same notarised ZIP, a new
`stream tube qa 103` Safari profile and a fresh Stream Tube data directory.
YouTube initially opened signed out. After sign-in and granting the matching
extension access to YouTube, the first **Connect YouTube** handoff succeeded.
Safari ran the extension from the app in **Applications** with **Allow
unsigned extensions** off, and Stream Tube showed **Connected as**.

The test used one previously unrated comment on the Blender Studio upload of
[*Elephants Dream [2006]*](https://www.youtube.com/watch?v=ePVe9FzuFfQ).
All three checks used Stream Tube’s **Reload comments**.

| Check | Result after reload |
| --- | --- |
| Like | Like remained selected, with 108 likes compared with 107 before the test. |
| Dislike | Dislike remained selected and the like count returned to 107. The comment moved out of the initial Top results and was found under **Newest**. |
| Clear the reaction | Both buttons were unselected, with 107 likes. |

### YouTube History after closing the last window

With watch-history diagnostics enabled, each test closed the last Stream Tube
window during playback and then opened the video directly from YouTube Watch
History in Safari.

| Video | Saved locally | Final watch-time report | Safari result |
| --- | ---: | --- | --- |
| [Caminandes 3 – Llamigos](https://www.youtube.com/watch?v=L6mLFxGRFI4) | 37.250 seconds | `cmt=37.208`, `final=1`, HTTP `204` | The History link had no timestamp. Playback started at `0:00`. |
| [Glass Half](https://www.youtube.com/watch?v=trRTiB6WTu4) | 61.833 seconds | `cmt=61.792`, `final=1`, HTTP `204` | The History link contained `t=61s`. Playback resumed at `1:01`. |

Before the repeat, a YouTube Watch History search for *Glass Half* returned no
videos. After closing Stream Tube, the test waited about a minute before opening
the new entry. Safari resumed at the whole-second position of the final report.
The cause of the first video starting at `0:00` remains undetermined.

### Matched Elephants Dream comparison

In the same guest and signed-in Safari profile, both official uploads of
*Elephants Dream* were absent from YouTube Watch History before testing. The
test played the Blender upload in Safari and the Blender Studio upload in
notarised Stream Tube 1.0.3. The delays below start at the Safari pause click
and the Stream Tube last-window close click, respectively.

| Upload and initial player | Stop position | Delay to History refresh | Delay to opening the History entry | History timestamp | Safari start |
| --- | ---: | ---: | ---: | --- | ---: |
| [Blender](https://www.youtube.com/watch?v=TLkA0RELQ1g), Safari | `0:46` | 60.000 seconds | 76.001 seconds | Absent | `0:00` |
| [Blender Studio](https://www.youtube.com/watch?v=ePVe9FzuFfQ), Stream Tube | 47.167 seconds saved locally | 60.001 seconds | 76.001 seconds | `t=47s` | `0:47` |

Both History thumbnails showed a short red progress bar covering about a tenth
of the width before the entry was opened. The last periodic Stream Tube report
had `cmt=45.000`. The final report had `cmt=47.083`, `st=45.000`, `et=47.083`,
`state=paused` and `final=1`. YouTube returned **HTTP 204** before the app
exited. The History timestamp matched the final report to the displayed second.
The uploads have distinct video IDs, and YouTube’s rule for assigning a resume
timestamp remains unknown.

### Verified on macOS Tahoe 26.6.2

On 2 December 2026, the same notarised 1.0.3 ZIP was tested in an isolated
Apple Silicon guest running macOS Tahoe 26.6.2 (`25G83`) and Safari 26.6.2
(`21624.5.1.11.3`). The app was extracted in Finder, dragged into
**Applications**, and launched from there. The installed app and extension
passed strict signature verification. Gatekeeper accepted the app as
`Notarized Developer ID`.

Blender’s *Big Buck Bunny* played through Homebrew mpv 0.42.0. The player
advanced to `0:11` before it was paused, and the running app had loaded
Homebrew’s `libmpv.2.dylib`.

Safari listed **Stream Tube Watch History (macos-103)** without a manual
registration refresh and ran it from the app bundle in **Applications**. The
first attempt returned “Start a Safari connection in the matching Stream Tube
build and try again.” On the second attempt, a fresh **Connect** in Stream Tube
reloaded the signed-in YouTube tab. **Connect YouTube** then reported that the
session was sent, and Stream Tube showed **Connected as**. Safari’s **Allow
unsigned extensions** stayed off. The cause of the first failure remains
undetermined.

#### Safari extension re-enable comparison

On 2 December 2026, the notarised `tahoe-103-handoff` diagnostic build was
tested in the same Tahoe guest and signed-in Safari profile. After disabling
and re-enabling the extension, the test clicked **Connect** in Stream Tube
about 1.5 seconds later. For the retry, the test disconnected in Stream Tube
and clicked **Connect** again while Safari stayed open with the extension
enabled. **Allow unsigned extensions** stayed off.

| Check | First attempt after re-enabling | Fresh retry |
| --- | --- | --- |
| Time from `app-listener-ready` to `app-dispatch-accepted` | 2.185 seconds | 0.762 seconds |
| Safari popup | `challenge-received` and `native-handoff-acknowledged` | `challenge-received` and `native-handoff-acknowledged` |
| YouTube verification | `app-youtube-connected` | `app-youtube-connected` |

Both handoffs completed. The popup was used after YouTube loaded, so the
immediate step in this test was **Connect** in Stream Tube. The first dispatch
took 1.423 seconds longer in this pair of trials. The cause of that difference
remains undetermined.

An earlier diagnostic attempt logged `extension-bootstrap-received` and the
popup reported `challenge-timed-out`. That trace contained no corresponding
`app-listener-ready` or SafariServices dispatch event. The comparison shows
the re-enabled extension can complete the handoff when Stream Tube opens its
listener and Safari accepts the dispatch. The earlier timeout did not recur,
and its cause remains undetermined. The original notarised ZIP had handoff
diagnostics off during its first failed connection.

## 1.0.4 Artemis Watch History result on Tahoe

The Artemis I video was absent from YouTube Watch History and the fresh
Stream Tube profile before playback. Closing the last Stream Tube window
saved **54.471 seconds**. The final watch-time report sent **54.387 seconds**
and received **HTTP 204**.

Watch History showed a full-width red progress bar after a refresh about
**59 seconds** after closing. Opening the entry about **70 seconds** after
closing produced a URL with no `t` parameter. Safari started at `0:00` and
advanced to `0:09` before it was paused.
[NASA’s Artemis I test video](https://www.youtube.com/watch?v=jrDv0OdMt5s)

## 1.0.4 Tahoe Watch History controls

The two comparisons used the same signed-in Safari 26.6.2 profile on macOS
Tahoe 26.6.2. Each used two previously unwatched uploads of the same film.
The tests refreshed Watch History about 60 seconds after stopping playback
and opened the new entry about 76 seconds after stopping. All four entries
showed a red progress bar.

- **Sintel, Stream Tube first.** The Safari-only upload paused at `0:57` and
  reopened at `0:00` with no `t` parameter. Closing the last window in the
  corrected Stream Tube 1.0.4 build saved 56.875 seconds and sent a final report
  at 56.792 seconds. YouTube returned HTTP `204`, and Safari resumed from
  the History link’s `t=56s` position.
  [Safari upload](https://www.youtube.com/watch?v=YiRPZbGrduQ) ·
  [Stream Tube upload](https://www.youtube.com/watch?v=eRsGyueVLvQ)
- **Tears of Steel, Safari first.** The Safari-only upload paused at `0:56` and
  reopened at `0:00` with no `t` parameter. Stream Tube saved 57.709 seconds
  and sent a final report at 57.542 seconds when its last window closed.
  YouTube returned HTTP `204`, and Safari was playing at `0:57` on the first
  capture after opening the History link with `t=57s`.
  [Safari upload](https://www.youtube.com/watch?v=R6MlUcmOul8) ·
  [Stream Tube upload](https://www.youtube.com/watch?v=41hv2tW5Lc4)

YouTube’s rule for adding a resume timestamp remains undetermined.
