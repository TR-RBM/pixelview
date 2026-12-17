## refid: 193

```text
//! Measures the video client and its helper on the videos of tests/make_videos.sh.
//!
//! The tests are ignored by default: they need the videos, the helper built next to the test
//! binary and about a minute. Run them one at a time, so that the CPU times are their own:
//!
//!     tests/make_videos.sh
//!     nice -n 19 cargo build --release -j 32
//!     nice -n 19 cargo test --release -j 32 video::tests -- --ignored --nocapture --test-threads=1
//!
//! PIXELVIEW_VIDEO_THREADS and PIXELVIEW_VIDEO_BLOCK (yes or no) change the helper's decoder threads
//! and its render timing for a comparison.
```

## refid: 194

```text
/// Horizontal bands of a thumbnail compared one by one; 27 bands of 10 rows are 40 rows of a
/// 1080p frame. A torn frame holds rows of two frames, so some band is nearer to another reference
/// than to the one the whole frame is nearest to.
```

## refid: 195

```text
/// A frame matches no reference when one of its bands is nearer to another reference by more
/// than this mean difference per byte. Measured on 2026-12-17: received frames scored at most
/// 0.04, frames torn from two received neighbours at least 0.75; 0.2 lies between them by a factor
/// of about 4 on either side. Both figures are printed on each run.
```

## refid: 196

```text
/// The reference named by a frame's time must be at least this many times nearer than its
/// neighbours. Received frames reached 2.6 at the least on 2026-12-17; a video whose neighbouring
/// frames hardly differ would fail it without any fault.
```

## refid: 197

```text
/// Averages blocks of 4x4 pixels of a 1920x1080 frame into RGB bytes, as tests/make_videos.sh
/// reduces the reference frames.
```

## refid: 198

```text
/// How a thumbnail compares with every reference.
```

## refid: 199

```text
/// The mean difference to each reference, whole frame.
```

## refid: 200

```text
/// The largest amount by which one band is nearer to another reference than to `nearest`.
```

## refid: 201

```text
/// The top half of one thumbnail and the bottom half of another, as a torn frame would look.
```

## refid: 202

```text
/// Runs `work` for each item on all cores.
```

## refid: 203

```text
// The last frame can arrive after the end-of-file event, so frames are taken for a while longer.
```

## refid: 204

```text
// Frames torn between two received neighbours, with the conversion noise of real frames, must
    // all score above the margin.
```

## refid: 205

```text
/// The helper's threads with the most CPU time.
```

## refid: 206

```text
/// Waits up to `limit` and returns what arrived: the frames as thumbnails and the other events.
```

## refid: 207

```text
/// Seeks while paused and returns the position reported, the frames that came within 500 ms after
/// it, and the time to the position. The first frame of the new position may come before the
/// position event, since the helper sends them from two threads.
```

