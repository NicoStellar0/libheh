# Protocol

Version 1. The authoritative source is [`crates/heh-protocol`](../crates/heh-protocol/src).
Firmware in Rust can use that crate directly, see [FIRMWARE.md](FIRMWARE.md). This page
is for everybody else.

All integers are little endian. All distances are micrometres (µm). ADC values are
left-aligned to 16 bits: `raw << (16 - adc_bits)`.

## USB

One HID interface with 64-byte input and output reports and no report ids. The page looks
for **usage page `0xFF48`, usage `0x01`** and accepts any vendor and product id.

```
06 48 FF 09 01 A1 01 15 00 26 FF 00 75 08 95 40 09 01 81 02 09 01 91 02 C0
```

Keep it apart from the keyboard interface, so that settings never slow down typing.

## Packets

| Byte | Request | Reply |
| --- | --- | --- |
| 0 | Command | The same command |
| 1 | Sequence number | The same number |
| 2 | 0 | Status in bits 0–6. Bit 7: unsaved changes |
| 3 | Payload length, 0–59 | Payload length |
| 4–62 | Payload, rest 0 | Payload, rest 0 |
| 63 | CRC-8 of bytes 0–62 | CRC-8 of bytes 0–62 |

CRC-8: polynomial `0x07`, start 0, not reflected (`"123456789"` gives `0xF4`).
CRC-16 for whole blobs: CCITT-FALSE, polynomial `0x1021`, start `0xFFFF`
(`"123456789"` gives `0x29B1`).

Test vector: `Hello` with sequence number 42 is `01 2A 00 00`, 59 zeros, `93`.

The page sends one request at a time and waits 250 ms for the reply. It tries three times,
each with a new sequence number. A request may therefore arrive twice, and running it
twice must be harmless.

Status: 0 ok, 1 unknown command, 2 bad length, 3 bad CRC, 4 out of range, 5 unsupported,
6 invalid value, 7 busy, 8 flash error. The page repeats a request after 3, and
after 7 once every 20 ms for up to ten seconds, which leaves time to write flash. Reply
with a status even to packets you cannot read.

## Commands

| Code | Command | Request | Reply |
| --- | --- | --- | --- |
| `01` | Hello | | [Hello](#hello) |
| `02` | Capabilities | | [Capabilities](#capabilities) |
| `03` | ReadBlob | blob, index, `u16` offset, length | Up to that many bytes; fewer only at the end |
| `04` | WriteBlob | blob, index, `u16` offset, data (up to 55) | |
| `05` | BlobCrc | blob, index, `u16` length | `u16` CRC-16 of the first bytes |
| `06` `07` | GetSettings, SetSettings | – / Settings | Settings / – |
| `08` `09` | GetLighting, SetLighting | zone / zone, Lighting | Lighting / – |
| `0A` `0B` | GetLayout, SetLayout | – / group, choice | 8 bytes, one choice per group / – |
| `10` | Save | | Writes RAM to flash |
| `11` | Revert | | Reloads flash |
| `12` | FactoryReset | `"SURE"` | Keeps the calibration |
| `13` | Reboot | | Replies first |
| `14` | Bootloader | `"SURE"` | Replies first |
| `20` | CalibrationStart | phase | |
| `21` | CalibrationStatus | | phase, done, total |
| `22` | Analog | first key | Up to 14 [Analog](#analog) |
| `30` `32` | StreamBegin, StreamEnd | | |
| `31` | StreamFrame | zone, first LED, RGB bytes | |
| `33` | FxCommit | slot, `u16` length, `u16` CRC-16 | Checks and activates a program |
| `40` | UpdateBegin | [Image header](#firmware-images) | |
| `41` | UpdateWrite | `u32` offset, data (up to 55) | |
| `42` | UpdateFinish | `"SURE"` | Checks the image, replies, restarts |

Changes act on RAM at once and are lost without `Save`. Zones: 0 per-key, 1 underglow.

## Blobs

| Id | Blob | Index | Content |
| --- | --- | --- | --- |
| 0 | Descriptor (read only) | 0 | [Descriptor](#descriptor) |
| 1 | Keymap | profile × 16 + layer | `u16` [keycode](#keycodes) per key |
| 2 | Actuation | profile | Actuation per key |
| 3 | Advanced | profile | AdvancedKey per slot |
| 4 | Macro | profile × 16 + macro | 32 MacroStep |
| 5 | Calibration | 0 | Calibration per key |
| 6 | Curve | slot | Curve |
| 7 | Fx | slot | Lighting program. A read ends at its real length |
| 8 | Paint | zone | Red, green and blue per LED |
| 9 | Names | 0 | 20 bytes per profile: UTF-8, padded with zeros |
| 10 | Pad | profile | One [controller input](#controller) per key |
| 11 | PadOptions | profile | [PadOptions](#controller) |
| 12 | Indicators | 0 | [Indicator](#indicator) per state |

Writes start and end on whole records, except for curves (they arrive in three packets) and
programs. Check a curve on `Save` and before using it.

## Records

### Hello

10 bytes: `"HEH1"`, `u16` protocol version, firmware version (3 bytes), controller id.

Controller ids are only displayed: 1 STM32F4, 2 STM32F7, 3 STM32H7, 4 STM32G4, 5 AT32F405,
6 AT32F402, 7 RP2040, 8 RP2350, 9 GD32, 10 CH32, 11 nRF52, 12 ESP32-S3, 13 HPM5300, 0 other.

### Capabilities

24 bytes. The page hides everything that is missing here.

| Offset | Type | Field |
| --- | --- | --- |
| 0 | `u32` | Features, see below |
| 4 | `u8` | Polling rates: bit 0 1 kHz, bit 1 2 kHz, bit 2 4 kHz, bit 3 8 kHz |
| 5 | `u8` | Sensors, including those of other layouts |
| 6 | `u8` | Layers (up to 16) |
| 7 | `u8` | Profiles (up to 16) |
| 8 | `u8` | Advanced key slots |
| 9 | `u8` | Macros (up to 16) |
| 10 | `u8` | Curve slots |
| 11 | `u8` | Per-key LEDs, 0 = none |
| 12 | `u8` | Underglow LEDs, 0 = none |
| 13 | `u8` | Built-in effects supported, counted from id 0 |
| 14 | `u8` | Slots for own effects |
| 15 | `u16` | Largest program in bytes |
| 17 | `u8` | ADC bits |
| 18 | `u32` | Scans per second of the whole board |
| 22 | `u16` | Descriptor length |

Feature bits: 0 rapid trigger, 1 continuous rapid trigger, 2 SOCD, 3 dynamic keystrokes,
4 tap or hold, 5 toggle, 6 macros, 7 n-key rollover, 8 temperature compensation, 9 own
effects, 10 LED streaming, 11 bootloader command, 12 switch curves, 13 key on release,
14 key groups, 15 repeating macros, 16 painted lights, 17 profile names, 18 firmware updates,
19 controller, 20 indicators, 21 mouse keys, 22 the keycodes `0002`, `010C`–`011B` and `6000`,
23 recovery mode: this is the boot loader, which knows only `01` to `03`, `05`, `13` and `40` to `42`.

### Settings

12 bytes: polling (0–3 for 1–8 kHz), NKRO, profile, filter (0–3), temperature compensation,
learn bottom, Windows key lock, `u8` LED timeout in minutes (0 = never), `u16` top dead zone,
`u16` bottom dead zone.

### Actuation

8 bytes: `u16` actuation point, `u16` press distance, `u16` release distance, flags (bit 0
rapid trigger, bit 1 continuous), 0.

### AdvancedKey

24 bytes: kind, layer, key, 0, then 20 bytes by kind, padded with zeros.

| Kind | Content |
| --- | --- |
| 0 empty | |
| 1 SOCD | partner key, mode, `u16` depth past which both register (0 = off) |
| 2 dynamic keystroke | 4 × `u16` keycode, 4 × `u8` actions, `u16` bottom depth |
| 3 tap or hold | `u16` tap, `u16` hold, `u16` time in ms, hold when another key is pressed |
| 4 toggle | `u16` keycode, `u16` time in ms after which it acts as a normal key |
| 5 key on release | `u16` keycode pressed after letting go, `u16` for how many ms (up to 1000) |
| 6 group | 5 × further key (`0xFF` = none), mode, `u16` ms per key for mode 5 |

For kind 3, another key pressed before the time is up decides: hold if the flag is set, else tap.
Kinds 1 and 6 apply to all layers, the others only to the layer they name.

SOCD modes: 0 last press wins, 1 first press, 2 this key, 3 partner, 4 neither, 5 deeper key.

Group modes, while several of its keys are held: 0 only the last press counts, 1 only the first,
2 only the one listed first (starting with the key of the entry), 3 only the deepest, 4 the last
two, 5 one after the other in turns.

Actions hold two bits per stage, lowest first: pressed, reached the bottom depth, left it,
released. 0 nothing, 1 tap, 2 hold from here, 3 release here.

### MacroStep

4 bytes: kind, 0, `u16` value. Kinds: 0 end, 1 tap, 2 press, 3 release (value is a keycode),
4 wait (milliseconds), 5 repeat. Repeat ends the list like 0 does, and starts it again: value 0
while the key is held, 1 until the macro is triggered again, otherwise that many times in total.
A short press plays the list once in full. Whatever the macro still holds down is released before
each round and at the end.

### Calibration

8 bytes: `u16` value at rest, `u16` value at the bottom, `u16` noise (standard deviation at
rest × 10), curve slot, flags (bit 0 rest known, bit 1 bottom known). The bottom may be below
the rest value; that is the other magnet pole.

### Curve

134 bytes: `u16` switch id (0 = custom), `u16` total travel, 65 × `u16` signal at equal steps
of travel. 0 is the signal at rest, 65535 at the bottom. The values never fall.

### Analog

4 bytes: `u16` raw value, `u16` travel in bits 0–14 and pressed in bit 15.

### Lighting

10 bytes: on, effect, brightness, speed, two colours as hue, saturation, value. Effect ids from
`0xF0` select an own effect, `0xEF` shows the Paint blob at the set brightness.

### Controller

One byte per key: 0 nothing, 1 A, 2 B, 3 X, 4 Y, 5–8 D-pad up, down, left, right, 9 start, 10 back,
11 home, 12 left stick pressed, 13 right stick pressed, 14 left bumper, 15 right bumper, 16–19 left
stick up, down, left, right, 20–23 the same for the right one, 24 left trigger, 25 right trigger.

PadOptions, 12 bytes: on, typing (0 keys without an input, 1 all keys, 2 none), the deeper of two
opposing directions wins (0 = their difference counts), full reach on diagonals, then 4 points of
travel and output, 0–255 each. The travel of the points has to rise. Before the first point the
output is 0, after the last one it stays.

A computer looks for controllers only when a keyboard connects. One that has to add or remove its
controller interface restarts by itself after `Save`.

### Indicator

8 bytes: on, red, green, blue, 4 keys (`0xFF` = none). In this order: num lock, caps lock, scroll
lock, compose, kana, win keys locked, macro running, layer. The last one has no keys: while another
layer is open it lights those that do something there.

### Descriptor

```
u8 version = 1
string name, string vendor          (string: u8 length, UTF-8)
u8 count, count × shape
u8 count, count × underglow LED     (u16 x, u16 y)
u8 count, count × layout group      (string name, u8 count, strings)
```

A shape is 11 bytes: key, LED (`0xFF` = none), `u16` x, `u16` y, width, height, layout group
(`0xFF` = always there), choices (bit n: there when choice n is active), flags (bit 0 ISO enter,
bit 1 stepped). The unit is 1/16 of a key. One sensor may have several shapes, one per layout.

## Calibration

1. The page sends `CalibrationStart` with phase 1 (rest). The keyboard averages every key,
   stores rest value and noise, and returns to phase 0 by itself.
2. The page sends phase 2 (bottom). The keyboard clears "bottom known" on every key and keeps
   the furthest value of each. Once the key has come back up it stores the value and sets the
   flag. `done` and `total` count the keys of the current layout.
3. The page sends phase 0. Keys that were not pressed get their earlier values back.

Nothing is typed during calibration. Go back to phase 0 on your own if the page has been silent
for some seconds, and end LED streaming in the same way.

## Firmware images

A file is this header followed by the binary. `UpdateBegin` carries the header alone.

| Offset | Type | Field |
| --- | --- | --- |
| 0 | 4 bytes | `"HEHF"` |
| 4 | 20 bytes | Board name as in the descriptor, padded with zeros |
| 24 | 3 bytes | Version |
| 27 | `u8` | 0 |
| 28 | `u32` | Length of the binary |
| 32 | `u32` | CRC-32 of the binary, as in zip |

Chunks arrive in order. One that is already there is answered with 0 and ignored, a gap is
refused with 6. A new `UpdateBegin` starts over. The running firmware must stay usable until
`UpdateFinish` has found the whole image undamaged.

The header protects against accidents, not against malicious files: nothing is signed.

## Keycodes

| Range | Meaning |
| --- | --- |
| `0000` | Nothing |
| `0001` | Transparent, use the layer below |
| `0002` | Esc, or ` with shift or win |
| `0004`–`00E7` | HID keyboard usage |
| `0100`–`011B` | Media, see [`keycode.rs`](../crates/heh-protocol/src/keycode.rs) |
| `0120`–`012C` | Mouse: left, right, middle, back, forward, wheel up, down, left, right, pointer up, down, left, right |
| `0300` + op × 16 + layer | 0 while held, 1 toggle, 2 go to, 3 default, 4 next key only |
| `0400` + n | Macro |
| `0500`– | Keyboard control: bootloader, profiles, lights, `0530` controller on or off |
| `2000` + modifiers × 256 + usage | Tap for the key, hold for ctrl 1, shift 2, alt 4, win 8, right side 16 |
| `4000` + layer × 256 + usage | Tap for the key, hold for the layer |
| `6000` + modifiers × 256 + usage | Both together, such as ctrl and C |

## Compatibility

New features get new flags, commands or blobs. The version number only rises if an old page
could misread a new keyboard.
