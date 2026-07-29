# SmartPad Deck

**Turn a [Midiplus SmartPAD](https://www.midiplus.com/) MIDI controller into a Stream Deck on Windows.**

Map the 8×8 pad grid and the 8 knobs to real Windows actions — keyboard shortcuts, launching
apps, opening URLs and folders, per-application volume, media keys, microphone toggle — with
colour LED feedback on the pads themselves.

![The SmartPad Deck window: a virtual deck mirroring the hardware, with the pad editor open](docs/images/screenshot-deck.png)

![A Midiplus SmartPAD with its 8×8 grid lit in several colours](docs/images/smartpad-hardware.jpg)

*The app mirrors your hardware: 8 knobs on top, 8 banks down the left, the 8×8 grid in the
middle — and the colour you pick for a pad is the colour its LED actually lights up.*

I built this because I went looking for exactly this project and could not find it. If you own
a SmartPAD (or a similar Midiplus grid controller) and want a DIY stream deck instead of a
generic MIDI translator, this is for you. Even if you own different hardware, the
[reverse-engineered protocol notes](docs/hardware.md) may save you a weekend.

> **Windows only.** The action engine talks to Core Audio (WASAPI) and `ShellExecuteW`
> directly, and ships as an NSIS installer. There is no Linux or macOS build.

---

## Features

### Pad actions

| Action | What it does |
|---|---|
| Keyboard shortcut | Sends any combination — `Ctrl+Shift+M`, `Meta+D`, F-keys, arrows… |
| Launch application | Runs an `.exe`, falls back to shell-open for `.lnk` shortcuts and documents |
| Open URL | Opens a link in the default browser |
| Open folder | Opens a folder in Explorer |
| Open file | Opens a file with its default application |
| Volume up / down / mute | System output volume |
| Microphone on/off | Toggles the capture device mute via Core Audio |
| Media play/pause, next, previous | Standard media keys |

![The pad editor with the action dropdown open, listing every available pad action](docs/images/screenshot-pad-actions.png)

### Knob actions

| Action | Modes |
|---|---|
| Master volume | Relative or absolute |
| Per-application volume | Relative or absolute — pick the app from the live audio-mixer list |
| Microphone volume | Relative or absolute |
| Scroll / zoom | Relative (scrolls with rotation) or absolute *jog* (position sets a continuous scroll speed); optional Ctrl+wheel zoom |

### The rest

- **Colour LED feedback** — 8 colours per pad, with a live preview while you edit.
- **MIDI learn** — hit 🎯, then touch a pad or turn a knob to select it.
- **Drag and drop** pads to rearrange your layout; copy a pad to another slot.
- **8 knob banks** (Volume, Send A/B, Pan, Control 1-4) = 64 addressable knob mappings.
- **System tray** — the window closes to the tray, the app keeps running. Connect/disconnect
  the device and refresh the LEDs without opening the window.
- **Start with Windows**, launching minimised.
- **Auto-connect on launch**, with retries while Windows enumerates the device at boot.
- **MIDI monitor tab** — a live hex dump, which is what you will want when reporting a bug.
- **English and French interface**, picked automatically from your system language and
  switchable at any time — see [Translating](#translating).

## Requirements

**To run:**

- Windows 10 or 11
- [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/)
  (pre-installed on Windows 11)
- A Midiplus SmartPAD

**To build, additionally:**

- [Rust](https://rustup.rs/) 1.95 or later (2021 edition)
- [Node.js](https://nodejs.org/) 24 or later
- Microsoft Visual Studio C++ Build Tools and the Windows SDK

The last two are the standard Tauri v2 prerequisites on Windows — follow
[Tauri's prerequisites page](https://v2.tauri.app/start/prerequisites/) if you are setting up
from scratch.

## Build

```bash
git clone https://github.com/Bouman33/midiplus-smartpad-deck.git
cd midiplus-smartpad-deck/smartpad-deck
npm install

npm run tauri dev     # development window with hot reload
npm run tauri build   # release build
```

The release build produces:

- `src-tauri/target/release/bundle/nsis/SmartPad Deck_0.1.0_x64-setup.exe` — installer
- `src-tauri/target/release/smartpad-deck.exe` — portable executable

> If a previous build is still running, quit it from the tray first — the running `.exe` locks
> `target/` and the build will fail.

Your mappings are stored in `%APPDATA%\com.smartpaddeck.app\config.json`, created on first run
with one example binding.

## Hardware protocol

The SmartPAD manual documents the note ranges and nothing else — no LED addressing, no bank
behaviour. Everything this app relies on was captured from the device with the two probe tools
in this repository. The full write-up is in **[docs/hardware.md](docs/hardware.md)**; the short
version:

- **Pads** send Note On/Off. In **Clip** mode (channel 1) the note is `row * 16 + column`.
- **Knobs** send Control Change on channel 1, where `cc = bank * 16 + knob_index`.
- **LEDs** are driven by sending Note On *to* the device at the pad's own note number, with the
  velocity byte carrying the colour: `7F` red, `60` green, `50` blue, `40` purple, `30` cyan,
  `20` yellow, `10` white, `00` off. **A pad must be turned off before it will accept a new
  colour.**
- **The bank and mode buttons send nothing at all.** The active bank can only be inferred from
  the CC of the next knob you turn, and a mode change is undetectable — which is why the app
  re-sends the LED state every few seconds.

Two small tools let you verify all of this on your own hardware:

```bash
cd midi-probe && cargo run -- 60   # log every incoming MIDI message for 60 seconds
cd led-probe  && cargo run -- 8    # light the whole grid for 8 seconds
```

[`midi-probe/capture.log`](midi-probe/capture.log) is a real capture from the hardware, kept in
the repository as the evidence behind the notes above.

## Known limitations

- **The knobs are absolute, finite-travel potentiometers, not endless encoders**, and their
  position is unknown until you first turn one. In relative mode you can therefore only turn a
  value down by `current_position / 127` before hitting the end of the travel. This is hardware
  behaviour, not a bug — the analysis and planned fix (soft takeover) are in
  [`docs/knobs-mode-relatif.md`](docs/knobs-mode-relatif.md) *(in French)*.
- **The Windows MIDI input port is exclusive.** Close Bome MIDI Translator, your DAW, or any
  second instance of this app before connecting.
- The app uses **Clip** mode only. Mode 1, Mode 2 and Set are shown in the UI for reference.
- `tauri.conf.json` currently sets `csp: null` with `withGlobalTauri: true`. The webview only
  ever loads local content, but this is looser than it needs to be and is worth tightening.
- Releases are **not code-signed**, so Windows SmartScreen will warn on first run.

## Roadmap

- **Switch the default audio output device** from a pad (SPDIF ↔ DAC ↔ HDMI). Requires the
  undocumented `IPolicyConfig` COM interface plus friendly-name enumeration.
- **Soft takeover for knobs** — absolute mode where a knob only takes control once it crosses
  the current value, removing the finite-travel problem entirely.
- Per-application mute, screen brightness over DDC/CI, left/right balance.
- Scroll sensitivity and inversion settings, jog dead zone.
- More languages — [see above](#translating), it is one file.

## Translating

The interface ships in English and French. Your system language is used on first run, and a
selector in the control bar switches at any time — including the tray menu, without a restart.

Adding a language takes one file and no build-system changes:

1. Copy `smartpad-deck/src/locales/en.ts` to `<code>.ts` and translate the values. Keys must
   stay identical; `{name}` and `{0}` placeholders must be kept.
2. Register it in `smartpad-deck/src/i18n.ts` — add it to the `Locale` type, to `CATALOGUES`,
   and to `LOCALES` (the entry that appears in the selector).

There is a single catalogue for the whole application: the Rust backend never produces
sentences, only stable codes (see `src-tauri/src/msg.rs`), and the tray menu receives its
labels already translated from the webview. So translating that one file covers everything the
user sees.

## Contributing

Issues and pull requests are welcome — especially reports from other Midiplus grid controllers,
which would tell us how much of the protocol above generalises. When reporting a bug, please
include a `midi-probe` trace; the issue template asks for one.

Note that `CLAUDE.md` and `docs/knobs-mode-relatif.md` are written in French, as internal
development notes. Everything a user or contributor needs is in English, here and in
[docs/hardware.md](docs/hardware.md).

## License

[GPL-3.0-only](LICENSE). SmartPad Deck is free software: you may redistribute and modify it
under the terms of the GNU General Public License version 3.

Built with [Tauri](https://tauri.app/), [midir](https://github.com/Boddlnagg/midir) and
[enigo](https://github.com/enigo-rs/enigo).
