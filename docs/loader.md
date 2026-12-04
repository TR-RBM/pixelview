## refid: 19

```text
/// Memory of the decoded image at 4 bytes per pixel.
```

## refid: 20

```text
/// Reads the file header only.
```

## refid: 21

```text
/// Drops an alpha channel that is opaque everywhere, which saves a quarter of the memory.
```

## refid: 22

```text
/// Browsers show a frame with a delay of 10 ms or less for 100 ms; files rely on it.
```

## refid: 23

```text
/// Decodes the file and hands each frame to `sink` with the orientation the file asks for.
/// A still image gives one frame. `sink` returns false to stop.
```

## refid: 24

```text
/// Orders names as file managers do: without regard to case, and digit runs by their number.
```

## refid: 25

```text
/// Lists the files of `folder` that have a supported extension. Files of other formats are left out.
```

