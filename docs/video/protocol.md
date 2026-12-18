## refid: 181

```text
//! The messages between pixelview and its video helper pixelview-video.
//!
//! Both directions are lines of text on a pipe: commands on the helper's standard input, events on
//! its standard output. The pixels travel through shared memory with a fixed number of slots; a line
//! only names the slot. A slot belongs either to the helper, which may render into it, or to the
//! viewer, which may read it. A frame event hands a slot to the viewer, a release command hands it
//! back. So the helper never writes a slot the viewer may be reading, and no frame can be torn.
```

## refid: 182

```text
/// Slots start on page boundaries, so every frame starts aligned for the renderer.
```

## refid: 183

```text
/// Bytes per pixel: B, G, R and an unused byte, which is pixelview's 0x00RRGGBB in memory.
```

## refid: 184

```text
/// Sent when playback starts and after each seek. The first frame of the new position can
    /// come before or after it.
```

## refid: 185

```text
/// Sent once mpv has shown its last frame before the pause, so that no frame follows.
```

## refid: 186

```text
/// The helper ends after sending this.
```

## refid: 187

```text
/// Bytes per row of a frame of this width; a multiple of 64 bytes for the renderer.
```

## refid: 188

```text
/// Bytes one slot takes for frames up to this size, rounded up to whole pages.
```

## refid: 245

```text
/// The longest line either side sends. An error text is cut to fit; anything longer is a fault.
```

## refid: 246

```text
/// The largest width or height of a video, far above real videos (8K is 7680 x 4320); it keeps
/// sizes from the helper safe to multiply. Wrong for a video wider or taller than this.
```

## refid: 247

```text
/// A time in seconds from the helper: finite, and below zero counted as zero, which mpv reports
/// for files whose first timestamp is negative.
```

## refid: 344

```text
/// Degrees clockwise the stored picture is turned to be shown: 0, 90, 180 or 270.
```

## refid: 356

```text
/// An absolute seek that lands on a keyframe near the time: fast, since nothing after the
    /// keyframe has to be decoded, but up to one keyframe distance away from the time.
```

