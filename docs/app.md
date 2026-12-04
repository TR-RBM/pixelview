## refid: 11

```text
/// One gigabyte as the SI defines it.
```

## refid: 12

```text
/// Three steps double the size.
```

## refid: 13

```text
/// Carries messages from worker threads to the event loop and wakes it.
```

## refid: 14

```text
/// An image that is decoded ahead of its turn in the slideshow.
```

## refid: 15

```text
/// Starts decoding `path`. The image shown now stays until the first frame arrives.
```

## refid: 16

```text
/// Fits the image to the window, or keeps the zoom level if the user has zoomed.
```

## refid: 17

```text
/// The image `offset` places after the current one, in slideshow order while a slideshow runs.
```

## refid: 18

```text
/// Does what is due at `now` and returns when to wake up next.
```

## refid: 65

```text
/// The most memory the images beside the shown one may hold: the image shown before and the one
/// loaded ahead. Chosen so that one photo of 50 megapixels (150 MB at 3 bytes per pixel) or the
/// two neighbours of a 12 megapixel photo fit; images above it are decoded when they are opened.
```

## refid: 66

```text
/// The work that waits until the image is drawn: listing the folder and loading the next image.
```

## refid: 67

```text
/// Asks to stay above the other windows only in window mode: some window managers (awesome)
    /// take a window out of fullscreen mode when it asks for that, and a fullscreen window covers
    /// the other windows anyway.
```

