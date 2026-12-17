## refid: 177

```text
//! The part of libmpv's client and render API the helper uses, loaded at run time with dlopen.
//! Numbers and layouts are those of mpv/client.h and mpv/render.h (client API 2.x).
```

## refid: 178

```text
/// Loads `file` (a file name like libmpv.so.2 or a path). The library stays loaded until the end.
```

## refid: 179

```text
/// One mpv core. The client functions it calls are thread-safe; it is never used on the render
/// thread, which libmpv forbids for functions that may wait for the core.
```

## refid: 180

```text
/// Runs a command and waits until mpv has taken it, so that a later stats request sees its
    /// effect. Commands that take time (seek, loadfile) continue in mpv after this returns.
```

