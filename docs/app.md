## refid: 1

```text
/// One gigabyte as the SI defines it.
```

## refid: 2

```text
/// The most memory the images beside the shown one may hold: the image shown before and the one
/// loaded ahead. Chosen so that one photo of 50 megapixels (150 MB at 3 bytes per pixel) or the
/// two neighbours of a 12 megapixel photo fit; images above it are decoded when they are opened.
```

## refid: 3

```text
/// Three steps double the size.
```

## refid: 4

```text
/// The size of the window in window mode while none is stored: the default size of winit.
```

## refid: 5

```text
/// Carries messages from worker threads to the event loop and wakes it.
```

## refid: 6

```text
/// An image that is decoded ahead of its turn in the slideshow.
```

## refid: 7

```text
/// Starts decoding `path`. The image shown now stays until the first frame arrives.
```

## refid: 8

```text
/// The work that waits until the image is drawn: listing the folder and loading the next image.
```

## refid: 9

```text
/// Fits the image to the window, or keeps the zoom level if the user has zoomed.
```

## refid: 10

```text
/// The image `offset` places after the current one, in slideshow order while a slideshow runs.
```

## refid: 11

```text
/// Asks to stay above the other windows only in window mode: some window managers (awesome)
    /// take a window out of fullscreen mode when it asks for that, and a fullscreen window covers
    /// the other windows anyway.
```

## refid: 12

```text
/// Does what is due at `now` and returns when to wake up next.
```

## refid: 13

```text
// The window starts with the size of the monitor, so that the buffer of the first
            // frame is allocated once and at its final size.
```

## refid: 184

```text
/// Only an image that is on the screen is moved, never one that is still loading.
```

## refid: 185

```text
// A listing read before a file was moved to the trash still names that file.
```

## refid: 189

```text
/// How long the settings panel stays after the last movement of the pointer. The user set 2 seconds.
```

## refid: 190

```text
// The first position after the pointer has entered the window is not a movement, and moving
        // the image does not call the panel.
```

