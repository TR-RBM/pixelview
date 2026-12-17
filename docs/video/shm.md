## refid: 189

```text
//! Shared memory for video frames: an anonymous memory file (memfd) mapped by viewer and helper,
//! and the pipe that carries the viewer's commands to the helper.
```

## refid: 190

```text
/// Creates a memory file of `length` bytes whose size can no longer change. A helper that shrank
/// it would make the viewer's next read of a slot end the viewer with SIGBUS. The file descriptor
/// is kept above 2, so that setting up the child's standard streams cannot replace it.
```

## refid: 191

```text
/// Lets a child process keep `fd` across exec. Only async-signal-safe calls, for use after fork.
```

## refid: 192

```text
// The mapping is plain memory; who may touch which slot is ruled by the protocol, not by the type.
```

## refid: 248

```text
/// Moves a descriptor above 2, so that setting up a child's standard streams cannot replace it.
```

## refid: 249

```text
/// A pipe for the viewer's commands: the end to read for the helper, and the end to write, which
/// never blocks. A full pipe means the helper has stopped reading.
```

