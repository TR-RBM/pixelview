## refid: 1

```text
/// The limit is one gigabyte as the SI defines it.
```

## refid: 2

```text
/// The image shown before and the image loaded ahead may hold this much memory together. One photo
/// of 50 megapixels fits (150 MB at 3 bytes per pixel), and so do the two neighbours of a
/// 12 megapixel photo. A larger image is decoded when it is opened.
```

## refid: 3

```text
/// Three steps double the size.
```

## refid: 4

```text
/// The window has this size in window mode until the config file holds one. winit uses the same
/// size by default.
```

## refid: 5

```text
/// The settings panel hides this long after the last movement of the pointer. The user chose the
/// value.
```

## refid: 6

```text
/// The shown image stays until the first frame of `path` arrives.
```

## refid: 7

```text
/// Lists the folder and loads the next image. This work waits until the image is drawn.
```

## refid: 8

```text
/// The window asks to stay above the other windows only in window mode. Some window managers
    /// (awesome) take a window out of fullscreen mode when it asks for that, and a fullscreen
    /// window covers the other windows anyway.
```

## refid: 9

```text
/// An image that is still loading is not moved, so that no image goes to the trash before the
    /// user has seen it.
```

## refid: 10

```text
// The first position after the pointer enters the window is not a movement. Moving the image
        // does not show the panel.
```

## refid: 11

```text
// A folder listing read before a file went to the trash still names that file.
```

## refid: 12

```text
// The window starts with the size of the monitor, so that the buffer of the first
            // frame is allocated once and at its final size.
```

## refid: 289

```text
/// How long a video may take from its start to its first frame before it counts as failed. The
/// helper itself reports a file it cannot play; this only catches a helper that hangs.
```

## refid: 290

```text
/// The size of the image, or the display size of the video, before rotation.
```

## refid: 291

```text
/// A video whose first frame has not come yet; the file shown before stays until it does.
```

## refid: 292

```text
/// Shows the file name and the reason in place of a file that could not be opened.
```

## refid: 293

```text
/// Runs a command on the shown video; an error of the video player becomes a notice.
    /// Returns whether a video is shown.
```

## refid: 294

```text
// The helper has the file open; it ends first and its last frame stays as a still.
```

## refid: 295

```text
/// The keys of a shown video; false if no video is shown or the key is not one of them.
```

## refid: 296

```text
/// Takes the events of the starting and of the shown video.
```

## refid: 297

```text
/// Asks the shown video for frames of the size it is shown at.
```

## refid: 298

```text
/// The view of a video frame that stands for `factor` video pixels per frame pixel. A scale that
/// shows the frame less than one pixel larger or smaller than its own size is snapped to 1, so that
/// the frame is copied, not averaged. The frame's size is rounded to whole pixels, so the scale of a
/// fitted frame is near 1 but rarely exactly 1 (0.99918 for a 1080x1920 video in 1920x1080).
```

## refid: 299

```text
/// Waits until the process `pid` has ended and was reaped, at most a little longer than the video
/// client gives a helper before it kills it.
```

## refid: 326

```text
/// The view to take back once the video shows, for a video that comes back after a failed trash.
```

## refid: 327

```text
/// Where a video stood when it was stopped to be moved to the trash, to go on from there if the trash fails.
```

## refid: 328

```text
// A slideshow of one video with Repeat on plays it again.
```

## refid: 329

```text
// The still shown while a video goes to the trash has no video, but its file is one.
```

## refid: 330

```text
// The still has the size the frame had, not the video's, so it gets the frame's view.
```

## refid: 331

```text
/// The button Play: goes on with a paused slideshow, and plays the video also where Space would
    /// leave it, at its end or paused within a running slideshow.
```

## refid: 332

```text
/// The button Pause: pauses a running slideshow with its video, as Space does, or else the video.
```

## refid: 333

```text
/// The orientation that shows a video's stored picture turned `degrees` clockwise; R and Shift+R
/// turn on from it as from an image's EXIF orientation.
```

## refid: 334

```text
/// A fitted video, also one whose height binds or that is turned, is drawn from a frame of its
    /// shown size at scale 1, so that the frame is copied, not averaged.
```
## refid: 356

```text
/// A drag on the time bar. The video pauses while it lasts and plays again on release if it
/// played before. One exact seek is on its way at a time; the target of the pointer waits until
/// the frame of that seek has arrived, so that each seek ends with a frame instead of being
/// overtaken by the next.
```

## refid: 357

```text
/// The drag on the time bar, if it belongs to the video shown now; a drag that outlived its
    /// video is dropped.
```

## refid: 358

```text
/// Sends the waiting target of the drag once the last seek has its frame; returns when its wait
    /// ends at the latest otherwise.
```

## refid: 359

```text
/// Ends a drag on the time bar: the last target is sent if it waits, and the video plays again
    /// if it played before the drag and has not reached its end.
```

## refid: 360

```text
/// The window lost the focus, for example to another tag or a minimise while the button was
    /// held, so no release may come: the drag ends here as a release would end it, without a click.
```

## refid: 361

```text
// A drag on the time bar holds the slideshow, also at the end of the video.
```

