# GPU video on Linux

In **Settings > Player**, turn on **GPU video rendering** and restart Stream Tube
on Wayland. The setting is off by default. Turn it off and restart to return
to software rendering.

**Hardware decoding** is a separate choice. For direct decoding, select
**Auto (direct)** before restarting. Press **Shift+I** during playback to
check **Video renderer** and **Hardware decoding**. Look for **OpenGL (GPU)**
when the new renderer is active. On Intel, `vaapi` means the decoded
picture can stay on the GPU. With `vaapi-copy`, the decoder copies each
picture to system memory even when GPU rendering is active.

The libraries bundled in the v1.2.5 AppImage support OpenGL rendering
but lack direct VA-API interop. On the Intel laptop below, the playback
check with those libraries reported **OpenGL (GPU)** and software decoding.
The same check with the distribution's libmpv and VA-API libraries reported
`vaapi`. Check both lines in the player stats.

The setting makes GPUI prefer hardware OpenGL for the whole application on
Wayland unless a device override is set. X11 and hover previews keep using
software video. If GPUI can't get a compatible device or libmpv can't create
a shared OpenGL context, the player falls back to software rendering.

With **Display server** on **Auto**, a failed Wayland start can restart
Stream Tube on X11 and save that choice. To retry GPU video, choose **Auto**
under **Settings > Backend & network > Display server** and restart.

If a driver problem still prevents the window from opening, quit Stream Tube and
start it with `STREAMTUBE_BACKEND=x11` where XWayland is available. You can
then turn the setting off. Alternatively, with the app closed, change
`"gpu_video"` to `false` in your profile's `settings.json`.

## What changes

The render thread gives libmpv a private EGL context sharing GPUI's textures. It renders to an RGBA8 framebuffer and waits for GL to finish before handing each texture to wgpu. GPUI draws it with its existing clipping, scaling and control overlays. This still allocates a texture per picture and composites it into the window. It does not implement direct scanout or HDR.

OpenGL scales the picture down before the CPU samples it. Ambient mode
alone reads 16 × 12 pixels. Once the player accepts a sample it waits at
least 900 ms before requesting another. It can retry the first picture
on redraw if the UI missed it. Automatic cropping reads 256 × 256 pixels
on the first picture and every tenth picture after that. Ambient mode
can use the same sample. The player skips both reads when both features are off.

Rotation temporarily switches direct decoding to copy mode so the CPU filters can read the picture. Restart the app after GPU device loss if video stops updating.

## Reproduce the playback check

Use an eight-second or longer local SDR clip with square pixels and a moving picture. Keep the window visible during the check. Run each command separately from the project root. The ignored test uses a temporary profile and requests native frame size up to 4K. It pauses, seeks to three seconds, verifies a PNG screenshot, rotates a non-square video and restores it, then resumes. With direct VA-API, the test repeats the rotation during playback and checks that the decoder returns to `vaapi` before closing the player.

Only the test reads `STREAMTUBE_GPU_VIDEO`. With `0`, it expects software rendering. With `1`, it requests GPU rendering and expects OpenGL on Wayland and software on X11.

```sh
export STREAMTUBE_BENCH_FILE=/absolute/path/to/clip.mp4
STREAMTUBE_GPU_VIDEO=0 cargo test --release --locked playback_bench::local_playback -- --ignored --exact --nocapture
STREAMTUBE_GPU_VIDEO=1 cargo test --release --locked playback_bench::local_playback -- --ignored --exact --nocapture
```

Use `STREAMTUBE_GPU_VIDEO=fallback` to verify that GPUI selects hardware OpenGL and the player falls back to software. On a Wayland session with Mesa, this command presents OpenGL 3.3 without the texture storage extension used by GPU video rendering.

```sh
MESA_GL_VERSION_OVERRIDE=3.3 MESA_EXTENSION_OVERRIDE=-GL_ARB_texture_storage \
  STREAMTUBE_GPU_VIDEO=fallback cargo test --release --locked playback_bench::local_playback -- --ignored --exact --nocapture
```

Set `STREAMTUBE_PERF=1` for seven seconds of continuous playback instead. Compare the same file and window size. The test turns off ambient lighting and automatic cropping by default. Set `STREAMTUBE_BENCH_SAMPLING=1` to time both features together. The software run selects `auto-copy` and the GPU run selects `auto`. Set `STREAMTUBE_BENCH_HWDEC=auto` for both runs to compare renderers with Auto (direct) selected. Timed runs require a hardware decoder. Check the actual decoder in the output. The logged copy time covers the CPU pass that sets the alpha byte. Render time includes the GPU completion wait on GL. Neither number includes the final GPUI draw. The picture count tracks new mpv pictures, not compositor presentations.

## Check ambient color and automatic cropping

This clip starts with a red picture and black bars covering 12.5% of the
height at the top and another 12.5% at the bottom. The test checks the red
glow on the paused first GPU picture, resumes, turns on automatic cropping
and checks the trim. After three seconds
the picture fills the frame. The glow should turn blue and the trim should
return to zero.

```sh
clip="$(mktemp --suffix=.mp4)"
ffmpeg -y -f lavfi -i color=c=red:s=640x360:r=60:d=3 \
  -f lavfi -i color=c=blue:s=640x480:r=60:d=5 \
  -filter_complex '[0:v]pad=640:480:0:60[red];[red][1:v]concat=n=2:v=1:a=0[v]' \
  -map '[v]' -c:v libx264 -pix_fmt yuv420p "$clip"
env -u STREAMTUBE_PERF STREAMTUBE_BENCH_FILE="$clip" STREAMTUBE_BENCH_SAMPLING=1 \
  STREAMTUBE_GPU_VIDEO=1 cargo test --release --locked playback_bench::local_playback -- --ignored --exact --nocapture
rm "$clip"
```

## Local measurements

This Intel Lunar Lake laptop ran on AC in balanced mode with libmpv 0.41.0.
The test used local 60 fps H.264 SDR clips, a 960 × 540 player and a private
1920 × 1080 Mutter Wayland display at 60 Hz. The player rendered each source
at native resolution. The release build used opt-level 2, 32 codegen units
and no LTO. Each cell below shows the median process CPU seconds across
three seven-second runs in rotating order, including startup and shutdown.

To measure CPU time, set `STREAMTUBE_PERF=1` and use the test executable
printed by `cargo test --release --locked --no-run`. Keep the clip and mode
variables above. Run `/usr/bin/time -f 'user=%U system=%S' "$test_binary" --exact playback_bench::local_playback --ignored --nocapture`
and add the user and system seconds for each run.

| Renderer | Decoder | 1080p60 | 4K60 | 4K mpv drops by run |
| --- | --- | ---: | ---: | --- |
| Software | vaapi-copy | 4.96 | 11.95 | 58, 3, 3 |
| GPUI OpenGL | vaapi-copy | 2.94 | 5.27 | 2, 0, 1 |
| GPUI OpenGL | vaapi | 1.78 | 1.84 | 0, 0, 0 |
| Standalone mpv OpenGL | vaapi | 1.13 | 1.16 | Unavailable |

The test counted 416, 417 and 417 distinct GPUI paints in the direct 4K runs.
Wayland can skip a presentation after GPUI draws. The test did not measure
physical display refreshes, compositor CPU time, battery drain or HDR.
An idle Android emulator was open during these runs.

A separate test on battery power used **Auto (direct)** for both renderers
on the prototype before the settings switch was added. Across three runs
per clip, software rendering selected `vaapi-copy` every time. OpenGL used
`vaapi`. Median process CPU time fell from 8.51 to 2.56 seconds at 1080p60
and from 12.77 to 2.65 seconds at 4K60. These figures compare the two paths
on battery power only. They do not measure energy use.
