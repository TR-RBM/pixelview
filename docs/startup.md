## refid: 139

```text
/// The first frame waits this long for a window manager that lists fullscreen as supported and then
/// does not apply it. awesome 4.3 needed 12 to 134 ms from the creation of the window to the
/// fullscreen state (Xvfb at 1920x1080, floating and tiling layout, load average about 4). If a
/// window manager needs longer, the frame in the first window size is visible again.
```

## refid: 140

```text
/// A window that starts in fullscreen mode is first shown by the window manager like any other
/// window (in a tile, with a title bar) and only then made fullscreen. A frame drawn in between is
/// visible in the wrong size at the wrong place. The gate stays closed until the window manager has
/// set the fullscreen state on the window. EWMH allows setting the state before the window is
/// shown. The gate does not use that, because awesome 4.3 then keeps its bar above the window.
```

## refid: 141

```text
/// Returns None outside X11. `wake` is called from another thread when the gate opens.
```

## refid: 142

```text
/// Returns when the window is fullscreen, or at once when no window manager offers fullscreen.
```

