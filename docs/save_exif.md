## refid: 103

```text
/// Changes the entry in place. If IFD0 has none, appends a copy of IFD0 with the entry and points the
/// header to the copy. That way no other offset in the block moves, and maker notes keep working.
```

## refid: 104

```text
/// Fits a block that moves to newly written pixels: sets the orientation to normal, unlinks the
/// thumbnail IFD because it shows the old pixels, and updates the pixel dimensions.
```

