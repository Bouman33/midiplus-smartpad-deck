# smartpad-deck

The Tauri application itself. See the [repository README](../README.md) for what this project
is, how to build it, and the reverse-engineered SmartPAD protocol notes.

```
index.html          UI structure (deck, editor, monitor)
src/main.ts         all frontend logic
src/styles.css      dark theme, SmartPAD-style deck
src-tauri/src/
  lib.rs            Tauri setup, commands, app state, tray, autostart
  midi.rs           MIDI input listener (midir)
  engine.rs         mapping engine: matches channel + type + note/CC
  config.rs         serde model and JSON persistence
  actions.rs        action executor (keyboard, launch, open, volume, media)
  led.rs            LED feedback over MIDI OUT
  volume.rs         system and microphone volume (Core Audio / WASAPI)
  audio.rs          per-application volume (audio sessions)
  jog.rs            continuous "jog" scrolling
```

```bash
npm install
npm run tauri dev     # development window with hot reload
npm run tauri build   # release build + NSIS installer
```

## Recommended IDE setup

[VS Code](https://code.visualstudio.com/) +
[Tauri](https://marketplace.visualstudio.com/items?itemName=tauri-apps.tauri-vscode) +
[rust-analyzer](https://marketplace.visualstudio.com/items?itemName=rust-lang.rust-analyzer)
