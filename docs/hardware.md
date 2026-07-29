# Midiplus SmartPAD — MIDI protocol notes

Everything below was confirmed against real hardware (a Midiplus SmartPAD, firmware as
shipped in 2026) by capturing its output with [`midi-probe`](../midi-probe) and by driving its
LEDs with [`led-probe`](../led-probe). The raw capture that backs these notes is committed as
[`midi-probe/capture.log`](../midi-probe/capture.log).

The official manual documents the note ranges but says nothing about LED addressing, so most
of this had to be reverse-engineered. If you own a SmartPAD — or a similar Midiplus grid
controller — this is the part of the repository you are probably looking for.

## Pads → MIDI input

Pads send **Note On (`9n`)** when pressed and **Note Off (`8n`)** when released. The MIDI
channel depends on which *mode* is selected with the buttons along the bottom edge:

| Mode | Status byte | Channel | Note range | Notes |
|---|---|---|---|---|
| **Clip** | `90` | 1 | `0x00`–`0x77` | **The mode this app uses.** Full 8×8 grid. |
| **Mode 1** | `91` | 2 | `0x14`–`0x53` | Drum-rack style layout |
| **Mode 2** | `92` | 3 | `0x20`–`0x47` | Sequencer layout (MUTE/SOLO/RECORD) |
| **Set** | — | — | — | Volume-controller mode; see the caveats below |

In **Clip** mode the note number is laid out on a 16-column stride, even though the grid is
only 8 columns wide:

```
note = row * 16 + column        // row and column both 0-based, top-left = 0
```

So the top row is `0x00`–`0x07`, the second row starts at `0x10`, the third at `0x20`, and so
on down to `0x70`–`0x77`. Velocity is always `0x7F` on press.

## Knobs → MIDI input

The eight knobs send **Control Change on channel 1**. The CC number depends on the currently
selected *bank* (the eight buttons down the left-hand side):

```
cc = bank_index * 16 + knob_index
```

| Bank | `bank_index` | CC range |
|---|---|---|
| Volume | 0 | 0–7 |
| Send A | 1 | 16–23 |
| Send B | 2 | 32–39 |
| Pan | 3 | 48–55 |
| Control 1 | 4 | 64–71 |
| Control 2 | 5 | 80–87 |
| Control 3 | 6 | 96–103 |
| Control 4 | 7 | 112–119 |

That gives 8 banks × 8 knobs = **64 addressable CCs**.

> ⚠️ **The knobs are absolute, finite-travel potentiometers — not endless encoders.**
> They sweep 0→127 and then stop. There is no detent and no wrap-around, which makes them
> *feel* endless until you hit the end of the travel. Worse, the device sends nothing until you
> actually turn a knob, so a host has no way to know where a knob is sitting at startup.
> This has real consequences for relative-mode mappings — see
> [`knobs-mode-relatif.md`](knobs-mode-relatif.md) (in French) for the full analysis.

## LEDs → MIDI output

Each pad has an RGB LED addressed by **the same number as its note** in Clip mode
(`row * 16 + column`). You drive it by sending a Note On/Off *to* the device:

```
Turn on :  90 <padID> <color>
Turn off:  80 <padID> 00
```

The velocity byte carries the colour:

| Velocity | Colour |
|---|---|
| `0x7F` | Red |
| `0x60` | Green |
| `0x50` | Blue |
| `0x40` | Purple |
| `0x30` | Cyan |
| `0x20` | Yellow |
| `0x10` | White |
| `0x00` | Off |

> ⚠️ **You must turn a pad off before giving it a new colour.** Sending a second Note On with a
> different velocity to an already-lit pad does not change the colour. Send `80 <padID> 00`
> first, then the new `90 <padID> <color>`.

![The 8×8 grid lit with every available colour](images/smartpad-hardware.jpg)

## Things the device does *not* do

These are the constraints that shape the design of any host application:

- **The bank buttons emit no MIDI at all.** There is no way to be notified that the user
  switched from *Volume* to *Send A*. The only way to know the active bank is to infer it from
  the CC number of the next knob the user turns.
- **The Clip / Mode 1 / Mode 2 / Set buttons emit no MIDI either.** You cannot detect a mode
  change, which matters because of the next point.
- **Switching to Set mode clears the whole grid, and returning to Clip does not restore it.**
  Since the mode change is invisible over MIDI, the only workaround is to periodically re-send
  the LED state. SmartPad Deck does this every 3 seconds (`spawn_led_refresh` in
  `smartpad-deck/src-tauri/src/lib.rs`), sending only the "on" messages for configured pads —
  which is a no-op when the display is already correct.
- **In Set mode the device ignores incoming MIDI**, so the periodic refresh has no side effect
  there. This was verified on the hardware.
- **The device is completely silent at rest** — no MIDI Clock, no Active Sensing, nothing (see
  `capture.log`). That makes "no message received for N minutes" a safe idle signal, which is
  how SmartPad Deck decides to put the LEDs to sleep.

## Windows caveat: the MIDI input port is exclusive

Windows grants exclusive access to a MIDI input port. If another application already holds the
**SmartPAD** port — Bome MIDI Translator, a DAW, or a second copy of this app — `midir` will
fail to open it. Close the other application first.

## Reproducing these findings

```bash
cd midi-probe && cargo run -- 60   # log every MIDI message for 60 seconds
cd led-probe  && cargo run -- 8    # light the whole grid for 8 seconds, then clear it
```

`midi-probe` prints a timestamped hex dump plus a decoded summary per message type; that is
exactly how `capture.log` was produced. `led-probe` is the quickest way to confirm your device
uses the same LED addressing scheme.
