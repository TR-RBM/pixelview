## refid: 250

```text
//! Tests for a helper that misbehaves or a viewer that misuses the client. Most use a fake helper:
//! a small shell script given as Options.helper.
```

## refid: 251

```text
/// Starts a fake helper. A script just written can be busy for a moment while another test thread
/// forks, so a start that fails with "Text file busy" is tried again.
```

## refid: 252

```text
/// Calls next_event until it returns an error or `limit` has passed.
```

## refid: 253

```text
/// Finding 1: a helper that reads no commands must not block the viewer, nor must dropping it.
```

## refid: 254

```text
/// Finding 3: a line without end must not grow the viewer's memory.
```

## refid: 255

```text
/// Finding 3: events the viewer does not take must not grow its memory.
```

## refid: 256

```text
/// Finding 7: invalid output is a protocol error, and next_event never waits on the caller.
```

## refid: 257

```text
/// Finding 7: a helper that closes its output and runs on never holds up the caller.
```

## refid: 258

```text
/// Finding 5: a frame must have the size the viewer asked for.
```

## refid: 259

```text
/// Finding 6: the helper cannot hand over a slot the viewer still holds.
```

## refid: 260

```text
/// Finding 10: numbers from the helper are checked.
```

## refid: 261

```text
/// Finding 10: the viewer cannot send numbers mpv cannot take, and such a call does not end the video.
```

## refid: 262

```text
/// Finding 15: an empty size is not "too large", and a huge maximum does not overflow.
```

## refid: 263

```text
/// Finding 16: the helper that runs is the file that was checked, not one found through PATH.
```

## refid: 264

```text
/// Finding 4: a frame dropped without release gives its slot back.
```

## refid: 265

```text
/// Finding 2: the kernel's OOM killer picks the helper first, and it reads nothing from stdin.
```

## refid: 266

```text
/// Finding 2: the helper ends when the viewer ends. The viewer here is a second copy of this test
/// binary that runs `viewer_for_a_test`, which a test kills.
```

## refid: 267

```text
/// Finding 8: a directory and a playlist are not played.
```

## refid: 268

```text
/// Finding 9: the video size changes from one whole size to the next.
```

## refid: 269

```text
/// Finding 13: a video track that never decodes gives an error while the sound plays on.
```

## refid: 270

```text
/// Finding 11: the time of a frame after a seek or a step is the time of that frame.
```

## refid: 271

```text
/// Finding 14: commands that keep mpv busy after a pause hold back its confirmation only until mpv
/// shows its last frame; mpv works through queued frame steps at the frame rate.
```

## refid: 272

```text
/// Finding 12: the helper ends cleanly when it is told to quit, or its command pipe closes, while
/// commands still come. A crash in the shutdown would show as a signal or a hang.
```

## refid: 288

```text
// One folder per test process under target/, so that two runs never rewrite a script the other
    // one runs, and cargo clean removes them.
```

