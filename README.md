# libheh

Everything a Hall-effect keyboard needs, in Rust:

- **Libraries** for the firmware: sensor signal to key press, rapid trigger, opposing keys,
  layers, macros, controller, lights, settings, updates. They are `no_std` and need no allocator
  and no operating system.
- **A complete firmware** built from them, for the HEH87 with its STM32F723.
- **A page** that sets it all up over WebHID, with nothing to install. The firmware describes the
  board, and the page shows what is there and nothing else.

![Key behaviour: every option with a picture of what it does](docs/images/behaviour.png)

Try the page without a keyboard: the demo on <https://heh87.vercel.app> runs the firmware
libraries against a simulated HEH87.

## What it does

- Actuation point per key in 0.01 mm steps, rapid trigger with separate press and
  release distances, continuous rapid trigger.
- Guided calibration that finds weak, clipped and noisy sensors, and shows the
  real precision of each key.
- A [switch list](switches/switches.json) with a magnet curve and a drawing per model. One board can
  mix up to four kinds.
- Opposing keys (Snap Tap, Rappy Snappy and four other SOCD modes), groups of up to
  six keys, dynamic keystrokes, tap or hold, toggles, a key on release, macros that
  can repeat. Ready-made sets for the common ones, each with a timeline of what the
  computer will see.
- Keys as an Xbox controller: sticks and triggers follow the depth of a key along a
  curve that you draw.
- Keys that light up for caps lock, a locked Win key, a running macro or the layer
  you hold.
- A test page that shows what arrives at the computer and records single keys, and
  a check of how much neighbouring magnets disturb each other.
- Remapping on every layer, by clicking, searching or typing: media, mouse, shortcuts
  and other alphabets included. Named profiles, import,
  export, and links that carry a whole profile without any server.
- 39 effects for per-key LEDs and underglow, colours painted key by key, [a small language](docs/EFFECTS.md)
  for your own, and Snake and Minesweeper on the keys.
- Firmware updates from the page, on any controller. Hold Esc while you plug the keyboard in, and the page can
  even repair one without working firmware. An empty controller gets its first one through a debug probe. No tool to install.
- 1, 2, 4 and 8 kHz polling, n-key rollover, layouts: all as far as the firmware
  offers them.

![Lighting effects, drawn by the code that runs in the keyboard](docs/images/lighting.png)

## Set up a keyboard

The [manual](docs/MANUAL.md) explains everything, from the first flash to the last light. The page
shows it too.

## Use it for your keyboard

[Add it to your firmware](docs/FIRMWARE.md) explains it step by step. CI builds the libraries for
Cortex-M0+ (RP2040), M4F and M7 (STM32, AT32, GD32), M33 (RP2350) and RISC-V. You write the
drivers for sensors, flash, USB and LEDs, or implement [the protocol](docs/PROTOCOL.md) in another
language. The [firmware of the HEH87](firmware) is the worked example.

## State of the project

- The page and the libraries work and are tested against the simulator. They
  have **not been tried on a physical keyboard yet**, and flashing not on a real debug probe.
- The [firmware of the HEH87](firmware) is written and passes its tests in an
  emulated STM32F723. The board itself does not exist yet.
- 82 of the 137 listed switches use published flux values, from the maker or from a
  shop that repeats the maker's specifications. 26 of them were measured on a 1.2 mm
  PCB, 24 on a 1.6 mm PCB, and 32 do not say. The others use a typical curve until
  somebody measures them.

WebHID exists in Chromium browsers (Chrome, Edge, Opera). In Firefox and Safari
only the demo works.

## Run the page

```bash
rustup target add wasm32-unknown-unknown
```
```bash
cargo install trunk --locked
```
```bash
cd crates/heh-web && trunk serve --open
```

The page offers to flash the firmware that lies next to it. To add it to a build:

```bash
rustup target add thumbv7em-none-eabihf && rustup component add llvm-tools
```
```bash
(cd crates/heh-web && trunk build --release) && firmware/pack.sh crates/heh-web/dist/firmware
```

Linux hides HID devices from the browser at first. To allow yours, put this in
`/etc/udev/rules.d/70-heh.rules` with your keyboard's vendor id, then plug it in
again:

```
KERNEL=="hidraw*", ATTRS{idVendor}=="1234", TAG+="uaccess"
```

## What is where

| Folder | Content | Runs on |
| --- | --- | --- |
| `crates/heh-protocol` | Packets, records and the firmware's dispatcher | keyboard and browser |
| `crates/heh-core` | Sensor signal to key press to keycode | keyboard and demo |
| `crates/heh-fx` | Lighting language and effects | keyboard and browser |
| `crates/heh-keyboard` | The three above as one complete keyboard, without drivers | keyboard and demo |
| `crates/heh-sim` | Simulated HEH87 | demo and tests |
| `crates/heh-client` | Host side of the protocol | browser |
| `crates/heh-flash` | First flash of an STM32F72x/F73x through an ST-Link or CMSIS-DAP probe | browser |
| `crates/heh-web` | The page | browser |
| `firmware` | Firmware, boot loader and emulator of the HEH87, a workspace of its own | keyboard |
| `switches` | The switch list | browser |
| `e2e` | Browser tests, with a fake USB keyboard and fake debug probes | CI |

- [Manual](docs/MANUAL.md)
- [Add it to your firmware](docs/FIRMWARE.md)
- [Protocol](docs/PROTOCOL.md)
- [Write a light effect](docs/EFFECTS.md)
- [Contribute](CONTRIBUTING.md)

## Licence

[MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), as you prefer. The bundled
typeface Instrument Sans is under the [SIL Open Font License](crates/heh-web/assets/instrument-sans-OFL.txt).
