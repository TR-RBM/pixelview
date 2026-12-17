## refid: 208

```text
//! Plays one video in the helper process pixelview-video and receives its frames through shared
//! memory. The helper loads libmpv; pixelview itself never does, so a broken video or a crash in a
//! decoder ends only the helper.
```

## refid: 210

```text
/// Three slots let the viewer hold the frame it shows and the next one while the helper renders
/// the one after; with two the helper would wait for every release. Too few if the viewer holds
/// two frames for longer than a frame lasts: mpv then delays or drops frames.
```

## refid: 211

```text
/// How long the reaping thread lets the helper end by itself after quit before it kills it. The
/// helper ended about 250 ms after quit in a trial; a slower end only costs a kill.
```

## refid: 212

```text
/// How long the reading thread waits for the exit status once the helper's output has ended, never
/// the viewer's thread. After a kill the status was there within 10 ms; only a helper that closes
/// its output and runs on waits longer.
```

## refid: 213

```text
/// The largest frame size `set_size` will accept; it fixes the size of the shared memory.
```

## refid: 214

```text
/// The helper program; by default pixelview-video in the folder of the running program.
```

## refid: 215

```text
/// mpv's audio output, for example "null" in tests.
```

## refid: 216

```text
/// The file name of libmpv to load instead of libmpv.so.2.
```

## refid: 217

```text
/// Whether mpv waits in each render until the frame is due (the default) or renders at once.
```

## refid: 218

```text
/// Called from the reading thread after each message of the helper, to wake an event loop.
```

## refid: 219

```text
/// A rendered frame the viewer holds until it gives it back with `Video::release` or drops it;
/// either frees its slot for the helper.
```

## refid: 220

```text
/// Pixels per row in `Video::pixels`, at least `width`.
```

## refid: 221

```text
/// The playback position when the frame was rendered, in seconds.
```

## refid: 222

```text
/// The helper's own error text, sent before it ended.
```

## refid: 223

```text
/// Starts the helper on `path`. Returns at once; the first frame and any error of the helper
    /// (libmpv missing, file unplayable) arrive through `next_event`.
```

## refid: 224

```text
// An absolute path, so that mpv cannot read a file name such as "av://x" as a protocol.
```

## refid: 225

```text
/// The next event of the helper, or `Ok(None)` if none came within `timeout`. After an error
    /// every later call returns the same error.
```

## refid: 226

```text
/// The pixels of a held frame, 0x00RRGGBB, `frame.stride` pixels per row.
```

## refid: 227

```text
/// Gives the frame's slot back to the helper, which may then render into it.
```

## refid: 228

```text
/// Seeks exactly to the frame at `seconds` (or `seconds` from the present position).
```

## refid: 229

```text
/// Shows the next frame and pauses.
```

## refid: 230

```text
/// Shows the previous frame and pauses.
```

## refid: 231

```text
/// Asks for an `Event::Stats`.
```

## refid: 232

```text
/// Asks the helper to quit, closes the command pipe and leaves waiting for it to a thread, so
    /// that dropping a video never holds up the viewer. A helper that does not end in time is killed.
```

## refid: 273

```text
/// Events read ahead of the viewer. When the viewer takes none, the reading thread waits and the
/// helper then waits on its full output pipe, so the viewer's memory stays bounded.
```

## refid: 274

```text
/// Sizes asked for whose frames may still be on their way. Wrong if the viewer asks for more
/// sizes than this before a single frame comes; the oldest frames are then refused.
```

## refid: 275

```text
/// What a video and its frames share: the command pipe and the slots the viewer holds.
```

## refid: 276

```text
/// Set when the helper stopped reading commands and the pipe ran full.
```

## refid: 277

```text
/// Writes one command without waiting. A line is shorter than PIPE_BUF, so it is written
    /// whole or not at all. Returns false if the helper is gone or reads no more.
```

## refid: 278

```text
/// A value the helper cannot take; the video plays on.
```

## refid: 279

```text
/// The helper's output ended; its exit status if it had ended by then.
```

## refid: 280

```text
/// The exit status of a helper that has ended, read without reaping it, so that its Child can
/// still be waited for. Waits up to EXIT_WAIT on the reading thread, never on the viewer's.
```

## refid: 281

```text
/// Reads one line into `line`, without its newline, refusing lines longer than MAX_LINE.
```

## refid: 282

```text
/// Kills the helper (if it still runs) and reaps it on a thread of its own after `grace`.
```

## refid: 283

```text
// A path without a slash would make spawn search PATH for another program than the one checked.
```

## refid: 284

```text
// mpv would read a directory as a playlist and a device or pipe as a stream.
```

## refid: 285

```text
/// Whether a frame event names a free slot and a size the viewer asked for; if so, the slot
    /// is marked as held.
```

## refid: 286

```text
/// The stored failure, or NotResponding if the command pipe ran full.
```

## refid: 287

```text
/// Stores the error, so that every later call returns it, and kills the helper.
```

## refid: 325

```text
// The viewer leaves parts of the client to the tests: releasing a frame by hand, the statistics,
// the parsing of commands.
```

