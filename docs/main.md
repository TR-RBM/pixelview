## refid: 64

```text
// The X11 input method and xkbcommon each parse the compose file of the locale at startup.
    // That takes about 4 ms of the 10 ms to the first window. The viewer takes no composed text,
    // so both get an empty file. Setting the variable is safe because no other thread runs yet.
```

