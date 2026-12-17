## refid: 189

```text
//! Shared memory for video frames: an anonymous memory file (memfd) mapped by viewer and helper.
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

