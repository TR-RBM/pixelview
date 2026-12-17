## refid: 167

```text
//! pixelview-video: plays one video with libmpv and hands each frame to pixelview through shared
//! memory. pixelview starts it; the messages are described in src/video/protocol.rs.
//!
//! Three threads of its own: the main thread waits for mpv's events, the render thread is the only
//! one that calls mpv's render functions (libmpv forbids other mpv calls there), and a third reads
//! the commands of the viewer.
```

## refid: 168

```text
// The helper uses only part of the shared modules; the viewer uses the rest.
```

## refid: 169

```text
/// vd-lavc-threads. Four played the 2160p H.264 test video at 30 frames/s without a dropped frame
/// and kept the helper at 314 MiB, against 577 MiB with one thread per core (32 here).
```

## refid: 170

```text
/// Writes one event line. If the viewer is gone there is nobody to play for, so the helper ends.
```

## refid: 171

```text
/// The last time-pos of mpv, as the bits of an f64.
```

## refid: 172

```text
/// Whether mpv's next frame only repeats the current one (after a pause, for example).
```

## refid: 173

```text
/// Lets mpv count the frame as shown without drawing it.
```

## refid: 174

```text
/// After mpv reports a pause it still shows the frame it had queued and redraws the current one,
/// 3 to 7 ms later in the runs of 2026-12-17. The pause is confirmed only when no update came for
/// this long, so that no frame follows the confirmation. Wrong if mpv takes longer than this
/// between two updates after a pause, which a heavily loaded machine could cause.
```

## refid: 175

```text
// One scaler thread: with one per core (32 here) the helper spent 32 ms of CPU per 1080p
        // frame instead of 9, while one thread still renders 2160p to 1080p in about 7 ms.
```

## refid: 176

```text
// mpv hands each frame over when it is due and the render call returns at once, so the render
    // thread never waits and the frame's time-pos is its own. With mpv's default (render 50 ms
    // early, then block until due) time-pos was one frame ahead for 110 of 300 frames.
```

