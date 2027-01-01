# FlipLook

A bar of flip tiles for Windows 11, with a board behind the clock.

- **Start it:** open `FlipLook.exe`. Your taskbar comes back when you quit it (right-click the bar, *Quit*).
- **The Board:** click the clock. The day, the time and the weather on top, then the week, one list, music and the timer.
- **The control panel:** click the right end of the bar. Volume, brightness, Wi-Fi, Bluetooth, and a key for every keyboard language.
- **Screenshots:** Print Screen or Win+Shift+S. Drag for a part, click for a window, Enter for the whole screen. The picture is copied
  and saved in `Pictures\Screenshots`.
- **File Explorer** gets a frame in the same colours (*Settings, Appearance*). What is inside belongs to Windows.
- **The bar** hides below the bottom edge. Move the mouse all the way down to bring it back.
- **Start and search:** the Windows key.
- **Moving the folder:** move it anywhere, then open `FlipLook.exe` once so that it starts with Windows from the new place.

Your settings and notes are in `%LOCALAPPDATA%\FlipLook`. No account, no tracking, no updater. It goes online only for
what you switch on yourself, such as the weather.

## Changing it

The code is in `source`, and `source\docs\DESIGN.md` explains it. With [Rust](https://rustup.rs) installed, run in `source`:

```
cargo build --release -p flip-shell
```

The new program is `source\target\release\fliplook.exe`.

## Licence

GPL 3.0, see `LICENSE`. FlipLook is based on [Smooth](https://github.com/fursonek/smooth) 0.6.0 by its contributors; this note has
to stay when you pass the program on.
