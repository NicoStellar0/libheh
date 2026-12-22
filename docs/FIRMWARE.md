# Add it to your firmware

Four crates run on the keyboard. They are `no_std`, need no allocator and no operating
system, and know nothing about your controller:

| Crate | Job |
| --- | --- |
| `heh-protocol` | Answers the page |
| `heh-core` | Turns samples into key presses, and those into keycodes |
| `heh-fx` | Runs light effects. Turn off its default features |
| `heh-keyboard` | All of the above as one finished keyboard: settings, calibration, reports, lights, flash, updates |

**Building a new keyboard?** Use `heh-keyboard`. It needs samples and time, and hands back reports
and colours; you write the drivers. It takes about 60 KB of RAM and settings live in a serial flash
chip. The [firmware of the HEH87](../firmware) is one, on an STM32F723.

**Adding the page to firmware you already have**, or short of RAM? Take the smaller crates and
follow the steps below, with `heh-keyboard` as the worked example.

CI builds them for Cortex-M0+ (RP2040), M4F and M7 (STM32, AT32, GD32), M33 (RP2350) and
RISC-V. You write the drivers for ADC, multiplexers, flash, USB and LEDs. Firmware in C can
implement [PROTOCOL.md](PROTOCOL.md) instead.

None of this has run on a physical keyboard yet. Reports are welcome.

```toml
[dependencies]
heh-protocol = { git = "https://github.com/NicoStellar0/libheh" }
heh-core = { git = "https://github.com/NicoStellar0/libheh" }
heh-fx = { git = "https://github.com/NicoStellar0/libheh", default-features = false }
```

## 1. Answer the page

Add a HID interface with `REPORT_DESCRIPTOR`, separate from the keyboard interface, and
implement `Device` for your keyboard state. The complete example is
[`Keyboard`](../crates/heh-keyboard/src/keyboard.rs), which the HEH87 and the demo share.

```rust
use heh_protocol::{handle, Action, Device, PACKET};

/// Call this for every report on the configuration interface.
fn on_report(keyboard: &mut impl Device, report: &[u8; PACKET], send: impl FnOnce(&[u8; PACKET])) {
    let reply = handle(keyboard, report);
    send(&reply.packet.0);
    match reply.action {
        Action::None => {}
        Action::Reboot => { /* wait until the reply is out, then reset */ }
        Action::Bootloader => { /* the same, into the bootloader */ }
        Action::Install => { /* the same, let the boot loader copy the new image, see part 7 */ }
    }
}
```

`handle` checks the packet and never panics. Your part:

- Check every index and offset, they come straight from USB.
- Setters change RAM. Only `save` writes flash.
- Announce in `capabilities` only what works. The page hides the rest, so you can start
  with actuation alone and add features later.
- Answer below the priority of the scan.

## 2. Scan

Per key, on every scan:

```rust
use heh_core::{Group, KeyEngine, Socd};
use heh_protocol::{Actuation, AdvancedKey, AdvancedKind, Calibration, Curve, Settings, GROUP_KEYS, NONE};

const ADC_BITS: u32 = 12;

struct Keys<const N: usize, const SLOTS: usize> {
    engines: [KeyEngine; N],
    socd: [Socd; SLOTS],
    groups: [Group; SLOTS],
}

impl<const N: usize, const SLOTS: usize> Keys<N, SLOTS> {
    fn scan(
        &mut self,
        now_ms: u32,
        adc: &[u16; N],
        mounted: &[bool; N],
        calibration: &[Calibration; N],
        curves: &[Curve],
        actuation: &[Actuation; N],
        advanced: &[AdvancedKey; SLOTS],
        settings: &Settings,
    ) -> [bool; N] {
        let mut pressed = [false; N];
        for k in 0..N {
            // Samples are left-aligned, whatever the converter.
            let sample = adc[k] << (16 - ADC_BITS);
            let curve = &curves[calibration[k].curve as usize];
            pressed[k] = self.engines[k].update(sample, &calibration[k], curve, &actuation[k], settings);
        }
        for (slot, state) in advanced.iter().zip(&mut self.socd) {
            if let AdvancedKind::Socd { partner, mode, both_um } = slot.kind {
                let pair = [slot.key as usize, partner as usize];
                let held = pair.map(|k| self.engines[k].pressed());
                let depth = pair.map(|k| self.engines[k].travel_um());
                let out = state.update(held, depth, mode, both_um);
                (pressed[pair[0]], pressed[pair[1]]) = (out[0], out[1]);
            }
        }
        for (slot, state) in advanced.iter().zip(&mut self.groups) {
            if let AdvancedKind::Group { others, mode, turn_ms } = slot.kind {
                let mut keys = [slot.key; GROUP_KEYS];
                keys[1..].copy_from_slice(&others);
                let engine = |k: u8| self.engines.get(k as usize).filter(|_| k != NONE);
                let held = keys.map(|k| engine(k).is_some_and(|e| e.pressed()));
                let depth = keys.map(|k| engine(k).map_or(0, |e| e.travel_um()));
                let allowed = state.update(now_ms, held, depth, mode, turn_ms);
                for (k, on) in keys.into_iter().zip(allowed).filter(|(k, _)| *k != NONE) {
                    pressed[k as usize] &= on;
                }
            }
        }
        // Positions without a switch in the chosen layout never type.
        core::array::from_fn(|k| pressed[k] && mounted[k])
    }
}
```

What it does to a sample: smooth it while the key is still, place it between rest and bottom,
look up the depth on the switch's curve, apply the dead zones, then the actuation point or rapid
trigger. It also follows slow temperature drift and learns a deeper bottom, both in RAM.

For steady values:

- Let a multiplexer settle before you sample. A sample taken too early contains the last key.
- If there is time, average several samples after shifting them left. That adds real precision.
- Scan at least as often as you report: 8 kHz polling needs 8000 scans of the whole board per second.
- Size sensor and magnet so that the bottom stays clear of the converter's limits. The
  calibration page reports clipped keys, but cannot repair them.

## 3. Type

`Output` turns pressed keys into keycodes: layers, tap or hold, dynamic keystrokes, toggles, release
keys and macros. Tell it where your tables are, then call it after every scan, or once per USB
report if the controller is slow:

```rust
use heh_core::{Bindings, Event, Output};
use heh_protocol::keycode::media;
use heh_protocol::{AdvancedKey, MacroStep, MACRO_STEPS};

struct Profile<const N: usize> {
    keymap: [[u16; N]; 4],
    advanced: [AdvancedKey; 32],
    macros: [[MacroStep; MACRO_STEPS]; 16],
}

impl<const N: usize> Bindings for Profile<N> {
    fn layers(&self) -> u8 {
        4
    }
    fn keycode(&self, layer: u8, key: u8) -> u16 {
        self.keymap[layer as usize][key as usize]
    }
    fn advanced(&self) -> &[AdvancedKey] {
        &self.advanced
    }
    fn macro_step(&self, number: u8, step: usize) -> MacroStep {
        self.macros.get(number as usize).map_or(MacroStep::End, |m| m[step])
    }
}

/// `travel` is `KeyEngine::travel_um` of every key. Returns the 29 bytes of an
/// n-key rollover report: one bit per usage.
fn type_out<const N: usize>(
    output: &mut Output<N>,
    now_ms: u32,
    pressed: &[bool; N],
    travel: &[u16; N],
    profile: &Profile<N>,
) -> [u8; 29] {
    output.update(now_ms, pressed, |k| travel[k], profile, &mut |event| match event {
        // Media keys go into a consumer report.
        Event::Down(code) if media::usage(code).is_some() => {}
        // Next profile, brighter, boot loader and so on.
        Event::System(_code) => {}
        _ => {}
    });
    let mut report = [0; 29];
    for usage in 0x04..=0xE7u16 {
        report[usage as usize / 8] |= (output.is_down(usage) as u8) << (usage % 8);
    }
    report
}
```

- Send a report whenever it differs from the last one. The USB descriptor and the six-key report
  for BIOS menus are yours.
- Set `output.win_lock` from the settings, and call `release_all` when the profile or the
  connection changes.
- Macros play one at a time, repeating ones included. A key pressed on one layer releases what it pressed, even if the
  layer has changed since.

### Mouse and controller

[`mouse.rs`](../crates/heh-core/src/mouse.rs) and [`controller.rs`](../crates/heh-core/src/controller.rs) work the
same way: `Mouse` takes the mouse keycodes and gives back 5-byte reports for `MOUSE_REPORT_DESCRIPTOR`,
`Pad` takes the depth of every key and gives back the 20 bytes that drivers for Xbox 360 controllers
expect. That interface is not HID: class `FF`, subclass `5D`, protocol `01`. Offer it only while a
profile uses it, because games change their hints as soon as a controller is there.
[`usb.rs`](../firmware/app/src/usb.rs) shows both.

## 4. Calibrate

[PROTOCOL.md](PROTOCOL.md#calibration) describes the steps, and
[`calibrate.rs`](../crates/heh-keyboard/src/calibrate.rs) is an example. Go back to normal on your own if the page
goes silent, or the keyboard stays mute.

## 5. Light

Effects are stored as source text, and the keyboard runs bytecode. Generate the built-in ones on
your computer:

```bash
cargo run -q -p heh-fx --example bytecode > effects.rs
```

Then, per frame:

```rust
use heh_fx::{limit_current, to_rgb8, Frame, Led, Program};

fn draw(code: &[u8], frame: &Frame, leds: &[Led], brightness: u8, out: &mut [u8]) {
    // Also reject uploads that do not load, in `commit_fx`.
    let Ok(program) = Program::load(code) else { return };
    for (led, rgb) in leds.iter().zip(out.chunks_exact_mut(3)) {
        rgb.copy_from_slice(&to_rgb8(program.eval(frame, led), brightness));
    }
    // 12 mA per colour at full brightness, 1 A for all LEDs together.
    limit_current(out, 12, 1000);
}
```

- **Keep `limit_current`.** The 117 LEDs of an HEH87 would draw about 4.2 A on full white, more than
  USB and the board's 1.5 A fuse allow. Set the budget below what your board can take.
- Effects use `f32`. Without a floating-point unit (RP2040) they are slow: measure, lower the frame
  rate, and run them on the second core.
- The effect `PAINTED` needs no program: scale the stored colours by the brightness.
- Advance `Frame::t` by `dt * speed_scale(speed)`, so that the speed slider never causes a jump.

## 6. Describe the board

Encode a `Descriptor` with your keys, LEDs and layouts once and keep it in flash.
[`heh87.rs`](../crates/heh-keyboard/src/heh87.rs) shows a board with seven layout options.

## 7. Take updates

With `Features::UPDATE` the page installs new firmware over the same connection. It needs no driver
and works on every controller, but you need room for a second image and a boot loader:

1. `update_begin`: create a `Receiver` with the header, your board name and the room you have.
2. `update_write`: ask `accept` whether the chunk is new, store it in the spare half of flash or in
   an external chip, then call `written`. Erase as you go, and answer within 250 ms: the page asks
   three times and then gives up. A question may arrive twice.
3. `update_finish`: ask `complete`, then read the image back and compare its CRC-32 too. Mark it as
   ready. Keep answering for a moment after the reply, in case it got lost, then restart.
4. The boot loader finds the mark, checks the CRC-32 again, copies the image and removes the mark
   last. If the power fails, it starts over at the next boot.

Keep the boot loader small and never replace it this way. Make a file for the page with:

```bash
cargo run -p heh-protocol --example image -- HEH87 1.2.0 firmware.bin firmware.heh
```

For firmware that does not work, give the boot loader a way to take an image itself. `heh_keyboard::recovery` is a
`Device` for that: it reports `Features::RECOVERY`, and the page then offers to install firmware and nothing
else. Go there if there is no firmware, or if the first key is held down when the power comes on: `recovery::held`
decides that from the raw samples. [`firmware/loader`](../firmware/loader) shows all of it.

Images are not signed. Anything on the computer that may talk to the keyboard can replace its
firmware, so check a signature in step 3 if your users need that protection.

On the HEH87, the W25Q128 flash chip has plenty of room for the second image. The first firmware has
to go in through the SWD header, which the page can do with `crates/heh-flash`. For another board with
an STM32F72x or F73x, change `FIRST_FLASH` in `crates/heh-web/src/config.rs` and put your files next to the
page. The board uses the USB pins PB14 and PB15, and we found no sign that
the boot loader inside the STM32F723 listens there. After that, the board's own boot loader takes firmware over USB.
