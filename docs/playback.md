## refid: 300

```text
//! The video the viewer shows: its shown frame, size, length and position, whether it plays, and
//! the size in which the helper renders its frames. Hides the video client from the app.
```

## refid: 301

```text
/// The largest side of a frame the helper renders. The shared memory is sized for it, but only the
/// pages of the frames rendered are used: 4096 x 4096 reserves 192 MiB of address space, a 1080p
/// frame uses 8 MiB of it. A video larger than this is drawn enlarged from a frame of this size.
```

## refid: 302

```text
/// The first frame is asked for at this size, before the size of the video is known, and never
/// shown: a frame of a guessed size would show the video stretched or with bars.
```

## refid: 303

```text
/// Sizes asked for whose frames are still shown; older sizes are refused and only cost a frame.
```

## refid: 304

```text
/// Environment variable naming mpv's audio output, for example "null" in tests.
```

## refid: 305

```text
/// How large the video is shown: fitted into a window of this size, or at a scale of its own size.
```

## refid: 306

```text
/// The frame size for `native` shown at `scale`: never larger than the video, so that the helper
/// only reduces and the viewer enlarges as it does images, and never larger than MAX_FRAME_SIDE.
```

## refid: 307

```text
/// Starts the helper; the first frame arrives through `poll`.
```

## refid: 308

```text
/// Takes every event that has arrived. An error is returned once; the last frame stays.
```

## refid: 309

```text
/// Asks for frames of the size at which the video is shown.
```

## refid: 310

```text
/// The display size of the video, known before its first frame is shown.
```

## refid: 311

```text
/// The shown frame and how many video pixels one frame pixel stands for.
```

## refid: 312

```text
/// A copy of the shown frame as an image frame, to show once the helper is gone.
```

## refid: 313

```text
/// The time of the shown frame in seconds.
```

## refid: 314

```text
/// At the end of the video, or stopped by an error.
```

## refid: 315

```text
/// Plays on; at the end it plays from the start.
```

## refid: 316

```text
/// A seek to the length or past it ends at the last frame. mpv reports the end only while it
    /// plays; after a seek there while paused it sends nothing, and playing on does nothing.
```

## refid: 338

```text
/// How close a frame or a position must come to a seek's target to show that the seek is done. The
/// seeks of the viewer are exact and their steps are 5 s, so any frame within this belongs to the
/// last seek.
```

## refid: 339

```text
/// The position the last seek asked for, until a frame of it comes; the next seek starts from
    /// there, not from the frame shown.
```

## refid: 340

```text
/// Where to go once the first frame comes, and whether to stay paused there.
```

## refid: 341

```text
/// Holds the video paused from its start, before any sound, and goes to `time` when the first
    /// frame comes; it plays from there unless `paused`.
```

## refid: 342

```text
/// Degrees clockwise the stored picture is to be turned for showing.
```

## refid: 343

```text
/// Seeks from the target of a seek still on its way, so that several presses before a frame
    /// comes add up, as they do in mpv.
```

## refid: 348

```text
/// The time a seek is on its way to, while it waits for its frame (at most SEEK_PATIENCE), else
    /// the time of the shown frame, so that the time bar does not jump back between a seek and its
    /// first frame.
```
## refid: 362

```text
/// How long a seek's target counts as the time shown and as the start of the next relative seek
/// when no frame near it arrives. Longer than the slowest exact seek measured (4K, about 0.5 s), so
/// that a seek is not given up while mpv still decodes towards it; it ends the wait for videos whose
/// frames lie further apart than TARGET_REACHED, which never send a frame near the target.
```

## refid: 363

```text
/// Whether a seek still waits for its first frame.
```

## refid: 364

```text
/// When the wait for the frame of the last seek ends at the latest.
```

