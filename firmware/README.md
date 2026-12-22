# HEH87 firmware

Firmware and boot loader for the HEH87 with its STM32F723VET6. Everything a
keyboard does comes from the libraries in [`crates/`](../crates), which the demo
page runs too. This folder adds what is special about the board: its clocks, pins,
sensors, LEDs, flash chip and USB.

**No real board has run this yet**, because there is none. It passes its tests
in an emulator, which cannot know about analog behaviour, exact timing or errors
of the chip. See [the first board](#the-first-board).

## What it does

- Scans all 97 keys 8000 times per second. Timer, ADCs and DMA do that alone, so the
  timing does not depend on the software.
- Reports over high-speed USB, up to 8000 times per second. In the emulator a key
  press reaches the computer after at most two scans, 250 µs, not counting the time
  that the sensor and the USB cable take.
- Is a mouse and, once a profile uses it, an Xbox 360 controller as well. Windows and
  Linux have a driver for that, macOS does not. Real hardware has not confirmed it yet.
- Works in a BIOS, wakes the computer up, and turns the lights off while it sleeps.
- Draws 60 light pictures per second for the 97 LEDs below the keys and the 20 of the
  underglow, and never more than about 600 mA. It dims them from 70 °C on and
  turns them off at 85 °C.
- Has a recovery mode in the boot loader: without working firmware the page can still send a new
  one over the normal cable. See [below](#recovery-mode).
- Installs updates that the page sends. An update that does not work five times in
  a row is replaced by the firmware before it. Losing power on the way is harmless.
- Types without its flash chip too, but then forgets its settings.

## Build it

```bash
rustup target add thumbv7em-none-eabihf
```
```bash
cd firmware && cargo build --release
```

## Flash it

The easy way is the page: <https://heh87.vercel.app/#flash>. The [manual](../docs/MANUAL.md#first-flash)
shows the wiring. While you develop, [probe-rs](https://probe.rs) is quicker, with the same debug
probe. The boot loader goes first:

```bash
probe-rs download --chip STM32F723VETx target/thumbv7em-none-eabihf/release/heh87-loader
```
```bash
probe-rs download --chip STM32F723VETx target/thumbv7em-none-eabihf/release/heh87-firmware
```
```bash
probe-rs reset --chip STM32F723VETx
```

After that the page can do it over the normal cable. This makes the file `out/heh87.heh` for it,
with the version from `Cargo.toml`, and also the boot loader as `out/heh87-loader.bin`:

```bash
rustup component add llvm-tools
```
```bash
./pack.sh out
```

The keyboard installs it after a restart. That takes up to a minute. The boot
loader is never replaced this way.

## Recovery mode

The boot loader is a USB device of its own, *HEH87 recovery*, that understands just enough of
[the protocol](../docs/PROTOCOL.md) to take an image. It uses HID like the firmware, so it needs no driver and
the page works with it. It waits there instead of starting the firmware if

- there is no firmware,
- Esc is held down when the power comes on. The boot loader looks at the raw value of all sensors: Esc has to
  see more than about 300 Gs, and most other keys less. It needs no calibration, and the
  firmware may be as broken as it likes. If the key is not let go within ten seconds, the sensor is
  probably broken and the firmware starts,
- RESET is pressed twice within half a second, which also works without switches. If the firmware
  crashes before that time is over, pressing it once is enough, or
- the firmware asks for it, because of Fn and Esc or the command `14`.

ST's own USB loader, which BOOT0 would start, most likely cannot help: by all we know it uses the pins PA11 and PA12, and
those are not connected on this board. So a completely empty controller needs a debug probe once. If somebody assembles
the boards for you, let them program `heh87-loader.bin` at least.

## Test it

```bash
cargo test -p heh87-board --target x86_64-unknown-linux-gnu
```
```bash
python3 -m venv venv && venv/bin/pip install -r emulator/requirements.txt
```
```bash
cargo build --release && venv/bin/python emulator/test.py
```

The emulator runs the two finished binaries on a Cortex-M7 and imitates the parts
around it. It takes the wiring of the sensors from
[the table of the PCB](hall_mux_map.csv) and stops at anything that would not work on a
real chip, such as a clock out of its range or a write to flash that is not erased.

## What is where

| Folder | Content |
| --- | --- |
| `app` | The firmware: `scan`, `usb`, `lights`, and `main` for flash and watchdog |
| `loader` | The boot loader with its recovery mode, first 64 KB of flash |
| `usb` | The USB core and its PHY, for both of them |
| `board` | What both need, and tables that can be tested on a computer |
| `emulator` | The board in software, and the tests |
| `*.csv`, `*.json` | Sensor wiring and key positions from the PCB, which the tests compare with |

## The first board

Check these in this order. Names in capitals are variables to read with the
debugger.

1. **Supplies** before the controller is flashed: 3.3 V, and the two LED supplies off.
2. **Clock**: the crystal has to start. If not, the firmware restarts every
   8 seconds.
3. **Scan**: `SCANS` counts up by 8000 per second, `SCAN_RESTARTS` stays at 0,
   and `SCAN_CYCLES_MAX` stays below 21600 with ten fingers down.
   `SCANS_SKIPPED` may only grow if far more keys are pressed.
4. **Sensors**: on the calibration page, noise and rest values of all keys. Then press
   them one by one: the multiplexers get 2 µs to settle, and if that is too short, a
   key moves a little along with another one.
5. **USB**: it has to show up at high speed (480 Mbit/s). We have not been able to
   confirm what ST's list of chip errors says about this controller, and somebody
   reports damaged USB data on it, so let it run for hours with the lights on.
6. **DMA**: some relatives of this chip corrupt data when DMA2 serves the ADCs and other
   parts at once. Compare what arrives in `SAMPLED` with a voltmeter.
7. **LEDs**: one zone at a time, at low brightness first, with a look at the 5 V supply.
8. **Update** from the page, once with the plug pulled halfway.
9. **Recovery**: hold Esc with several kinds of switches, and compare the raw values of Esc with the limit in
   `heh_keyboard::recovery`. Also check that the keyboard never goes there by itself.

Before selling any, ask [pid.codes](https://pid.codes) for a USB id. The one in here is
only for testing.
