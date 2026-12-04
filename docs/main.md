## refid: 78

```text
// The X11 input method and xkbcommon each parse the compose file of the locale at startup,
    // which takes about 4 ms of the 10 ms to the first window. The viewer takes no composed text,
    // so both get an empty file. No other thread runs yet.
```

