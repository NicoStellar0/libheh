# Manual

How to set up a Hall-effect keyboard with the [HEH web driver](https://heh87.vercel.app), from an
empty circuit board to the last light. The page shows this text too, under Manual.

It is written for the HEH87. Another keyboard with this firmware works the same way, and the page
leaves out whatever it does not have. Nothing here has run on a real keyboard yet: the page, the
firmware and the flashing are tested with simulated hardware only.

## Start

1. Use Chrome, Edge, Opera or another Chromium browser on a computer. Firefox and Safari cannot
   reach a keyboard, and only show the demo.
2. A keyboard that you have just built has no firmware yet. [Flash it](#first-flash) first.
3. Plug the keyboard in with its USB cable and choose **Connect keyboard**. The browser shows a list.
   Choose the keyboard in it. The next time, the page finds it by itself.
4. Set your [layout](#layout), then [calibrate](#calibration), then choose **Save to keyboard**.

After that you can type. Everything else is up to you.

No keyboard yet? **Open the demo** has all pages. It simulates an HEH87, and your own keyboard
presses its keys. Nothing that you change there is kept.

### Saving

A change works at once, so you can feel it. It is only kept when you choose **Save to keyboard** at
the top. **Discard** goes back to what was saved, and so does unplugging. Settings are stored in the
keyboard, not in the browser. They work on every computer, without this page.

### Linux

Linux hides keyboards and debug probes from the browser at first. Put this into
`/etc/udev/rules.d/70-heh.rules`, then plug the device in again. The first line is for the
keyboard, the second for a Raspberry Pi Debug Probe, the third for an ST-Link:

```
KERNEL=="hidraw*", ATTRS{idVendor}=="1209", TAG+="uaccess"
SUBSYSTEM=="usb", ATTRS{idVendor}=="2e8a", TAG+="uaccess"
SUBSYSTEM=="usb", ATTRS{idVendor}=="0483", TAG+="uaccess"
```

If your keyboard has another vendor id, `lsusb` shows it.

## Keys

What every key does.

![The page Keys, with the key A chosen](images/manual/keys.webp)

1. Click a key on the board.
2. Click what it should do, in the keyboard below. You can also search, for example "copy" or
   "volume". Point at a choice to read what it does.

**Type to assign** is faster for many keys: press the wanted key on any keyboard, and the next key on
the board is chosen for you.

The tabs above the choices hold everything that is not on a normal keyboard: F13 to F24, keys of
other languages, media, mouse buttons, wheel and pointer, shortcuts such as Ctrl+C, Mac functions, layer keys,
macros, lights, profiles.

### Layers

A layer is a second set of functions for the same keys. The HEH87 has four, numbered 0 to 3. Layer 0
is always on. A key with "As the layer below" (▽) does on this layer what it does one layer further down.

| Layer key | What it does |
| --- | --- |
| Fn 1 | Layer 1 while you hold it |
| Toggle L 1 | Layer 1 on, and off with the next press |
| Go to L 1 | Goes to layer 1 and stays there |
| Next key L 1 | Layer 1 for the next key only |
| Default L 1 | Makes layer 1 the one that is always on |

A new HEH87 has **Fn 1** on the second to last key of the bottom row. With it held:

| Key | Function |
| --- | --- |
| F1, F2 | Screen darker, brighter |
| F5, F6, F7 | Previous track, play, next track |
| F8, F9, F10 | Mute, quieter, louder |
| 1, 2, 3, 4 | Profile 1 to 4 |
| Left Win | Win lock |
| Ins, Home, End | Key lights on and off, next effect, next hue |
| Del | Underglow on and off |
| PgUp, PgDn | Effect faster, slower |
| Up, Down | Lights brighter, dimmer |
| Esc | [Recovery mode](#recovery-mode). The keyboard types nothing until you plug it in again |

### One key for two things

Below the choices you can give a key a second function while it is held: a modifier such as Ctrl, or
a layer. Tapped, it is still the normal key.

### Many keys at once

Dvorak, Colemak, Colemak DH and back to QWERTY, Alt and Win changed as on a Mac, and arrows at the
bottom right.

## Actuation

How far a key has to go down before it counts.

![The page Actuation, with W A S D chosen](images/manual/actuation.webp)

Choose keys on the board first: click them, drag across them, or take one of the groups above the
board. Every key can have its own values.

**Actuation point** is the depth at which the key counts as pressed. 1.5 mm is a good start. Less
is quicker, but a resting finger may press the key by accident. More forgives.

| When it counts | What it means |
| --- | --- |
| Fixed point | Down past the point is pressed, up past it is released. Good for typing |
| Rapid trigger | Below the point, every change of direction counts. Lift a little and the key is released, push a little and it is pressed again |
| Continuous | The same up to the top, once the point was reached |

With rapid trigger you also set how far the finger has to move: **Press after moving down** and
**Release after moving up**. 0.3 mm each is a calm start for games. If the page warns that a value is
finer than the sensor can hold steady, use the value that it names. Otherwise the key may press itself.

## Key behaviour

Keys that limit each other, or do more than one job. Start with one that is ready-made: click it, see on a
timeline what your fingers do and what the computer gets, and choose **Set it up**.

![The page Key behaviour, with a ready-made set and its timeline](images/manual/behaviour.webp)

Some games forbid help with strafing and stopping, and Counter-Strike 2 servers can kick for it. Keep
a [profile](#profiles) without it.

### Opposing keys

Two keys that never count together, such as A and D. Also known as SOCD or Snap Tap. While both are held:

| Choice | Result |
| --- | --- |
| Last press wins | The newer key counts. The older one comes back when you release the newer. Known as Snap Tap |
| Deeper press wins | The key that is further down counts. Known as Rappy Snappy |
| Neither | Both cancel out |
| First press wins | The second key has to wait |
| First or second key always wins | Whatever the order |

**Allow both past** makes an exception when both keys are pressed deeper than that.

### Key group

The same for two to six keys. It has two more choices: at most two of them at a time, and **Take
turns**, which presses the held keys one after the other.

### Dynamic keystroke

One stroke that sends up to four keys at four points: at the actuation point on the way down, at the
bottom, when leaving the bottom, and at the actuation point on the way up. For example, W walks, and
pressed to the bottom it also holds Shift. Known as DKS.

### Tap or hold

One key for a tap and another one while it is held, such as Esc and Ctrl on Caps Lock. **Counts as hold
after** is the limit between them. **Hold as soon as another key is pressed** makes it quicker for
shortcuts, but fast typists may then trigger it by accident.

### Toggle

A tap keeps the key down until the next tap. Holding it works as usual.

### Key on release

Releasing the key presses another one for a moment.

## Macros

Sequences of keys that a single key plays.

![The page Macros with a few steps](images/manual/macros.webp)

1. Choose one of the macros and then **Record**. Type. Pauses are recorded too. Or build it with **Add step**.
2. Choose whether it plays once, several times, while the key is held, or until the key is pressed again.
3. Assign it: on the page Keys, in the tab Macros.

Do not put passwords into a macro. Anybody with your keyboard, or with a link to your profile, can
read them. Some games forbid macros that repeat.

## Controller

The keyboard as an Xbox 360 controller. The sticks follow how deep a key is pressed, so you can walk slowly.

![The page Controller, with W A S D as the left stick](images/manual/controller.webp)

1. Start with one of the **Ready-made** sets, or click a part of the controller and then the keys for it.
2. Drag the points of the curve to set how the travel becomes stick movement.
3. **Act as a controller** switches it on for this profile. Save. The keyboard restarts once, so that the
   computer notices.

**Still type** decides whether the keys of the controller also go on typing. To switch the controller while playing,
put **Controller on/off** on a key.

It works on Windows and Linux. macOS has no driver for this controller.

## Lighting

Per-key LEDs and underglow have their own settings. Switch between them at the top.

![The page Lighting with its effects](images/manual/lighting.webp)

- **Effects**: point at one to see it move, click it to use it. Brightness, speed and colours are beside it.
- **Paint**: choose a colour and drag across the keys.
- **Write your own**: one line that says which colour a light has. The board shows it while you type.
  [Write a light effect](EFFECTS.md) explains the language.
- **Games**: Snake and Minesweeper on the keys. They need the page to be open.

The HEH87 limits its own current. A bright white may therefore be a little darker than you expect.

## Indicators

Keys that light up while something is on: Caps Lock, Num Lock, Scroll Lock, the Win lock, a running macro.

![The page Indicators](images/manual/indicators.webp)

Choose one, then click up to four keys for it on the board. They shine on top of every effect, and also when
the lights are off. **Show what a layer offers** lights only the keys that do something while you hold a layer key.

## Switches

Which switches are on your keyboard. Every model has another magnet and another travel, and the keyboard needs both
to turn the signal into millimetres.

![The page Switches with a few of the drawings](images/manual/switches.webp)

1. Find your switch. **Maker**, **Colour** (of the stem), **Travel** and **Curve** each offer a row of choices, and you can search by name.
2. Click it. It is now set for all keys.
3. Save, and [calibrate](#calibration).

**Different switches on one board:** click the keys on the board first, or drag across them, then the switch. Only those
keys change. The HEH87 can keep four kinds apart. The dot on each key has the colour of the stem, and **On your keyboard** lists
what is there.

**Curve** tells you how exact it can be. *Published by the maker* means that we know the strength of the magnet. For the
others the keyboard uses a typical one: actuation works just as reliably, but 1.00 mm may be a little more or less.

If your switch is missing, **My switch is not listed** prepares a request.

## Calibration

Every sensor and magnet is a little different. Calibration teaches the keyboard where each key rests
and where it ends, so that 1.00 mm is 1.00 mm on all of them.

![The page Calibration](images/manual/calibration.webp)

1. Choose your switch on the page [Switches](#switches).
2. Choose **Start calibration** and take your hands off the keyboard.
3. Press every key to the bottom once, and let it come back up. Finished keys change their colour. Nothing is typed meanwhile.
4. Save.

Do it once after building the keyboard, and again after changing switches or moving to a much warmer or
colder place.

Keys that look wrong are listed under **Needs attention**:

| Message | What to do |
| --- | --- |
| Hardly any signal | Push the switch in until it sits flat. Check that it is a magnetic one |
| Past its range near the bottom | The magnet is too strong for this board. Use an actuation point further up |
| Far noisier than the other keys | Check the solder joints of the sensor and its capacitor |

**Influence between keys** measures how much a magnet disturbs the sensors beside it, and tells you whether
the dead zone at the top is large enough.

## Test

![The page Test with some presses](images/manual/test.webp)

A list of what arrives at the computer, with how long each key was down and how long the pause before it was. A key that
came back within a few milliseconds is marked. That is usually rapid trigger with distances that are too short.

Press a key to see its signal live. **Record this key** writes it into a table, which is useful for a bug report.

## Layout

![The page Layout](images/manual/layout.webp)

Choose the keys that you have mounted: split Backspace, ISO Enter, split Shifts, one spacebar or three, and with
(WK) or without (WKL) the 1u keys of the bottom row. All other positions stay silent, and disappear from the
other pages.

If no key opens the other layers any more, the page tells you. The Fn key of the HEH87 is one of those that WKL leaves out.
Split the right Shift, which has a layer key of its own, or put one on another key.

## Settings

![The page Settings](images/manual/settings.webp)

| Setting | What it does |
| --- | --- |
| Polling rate | How often the computer hears about key changes. 8 kHz is the quickest, but costs processor time in games. If a game stutters, use 1 or 2 kHz |
| N-key rollover | Any number of keys at once. Turn it off if a BIOS menu or a console does not understand the keyboard |
| Lock the Windows key | So that it cannot throw you out of a game. The key **Win lock** does the same |
| Noise filter | Steadies a key that is held still. Low is right for most |
| Ignore the first, Ignore the last | Dead zones at the top and the bottom. 0.1 mm each is a good value |
| Follow temperature | Corrects the slow drift of magnets and sensors. Leave it on |
| Keep learning the bottom | If a key goes deeper than during calibration, that becomes its bottom |
| Lights off after | Minutes without a key press. 0 is never |

### Profiles

A profile holds keys, actuation, key behaviour, macros and the controller. The HEH87 has four. Switch between them at the top of the page, with
Fn and 1 to 4, or with a key that you choose. Polling, dead zones, lights and calibration are the same for all of them.

- **Export** and **Import** keep a profile as a file. Do this before a factory reset.
- **Share it as a link** puts all of it into a link. Nothing is uploaded: the link itself holds the settings.

### Factory reset

Restores every setting of all profiles. The calibration is kept.

## Firmware

The firmware is the program inside the keyboard. The page Firmware has two parts: **Update** for a keyboard that
works, and **New or broken keyboard** for one that does not.

### Update

1. Connect the keyboard and open the page Firmware.
2. Choose **Install version …** if there is a newer one, or **Choose a file** for one with the ending `.heh`.
3. Choose **Install**, and leave the keyboard plugged in. It checks the file, restarts and installs it. That
   takes up to a minute. Then it connects again.

Settings and calibration stay. Losing power in the middle does no harm: the keyboard starts over. If the new version
fails to start five times in a row, the old one comes back.

The keyboard checks that a file is complete and made for it, but not who made it. Only use files from a maker that
you trust.

### Recovery mode

For a keyboard without firmware, or with one that does not work. A small part of the controller, the boot loader, is
never replaced by an update. It takes new firmware through the normal USB cable. You need no other tool, and settings
and calibration stay.

![The page Firmware with the three steps](images/manual/firmware.webp)

1. Unplug the keyboard.
2. Press Esc right down and hold it, plug the keyboard in, and let go after two seconds. The keyboard stays dark and types nothing.
3. Open the page Firmware, **New or broken keyboard**, and choose **Choose the keyboard**. In the list it is called
   *HEH87 recovery*.
4. Choose **Install version …**, and leave the keyboard plugged in. After a minute at most it is a keyboard again. Then
   choose **Connect keyboard**.

There are other ways into it:

- A keyboard whose boot loader finds no firmware at all goes there by itself.
- Press the button RESET on the back twice, within half a second. This works without any switches.
- Press Fn and Esc while the keyboard works.

To leave it, unplug the keyboard and plug it in again, or choose **Start without installing**. If Esc seems to stay down
for ten seconds, the keyboard starts normally: then the sensor is probably broken, or something lies on the key.

### First flash

A controller that is completely empty has no boot loader either, and USB cannot reach it. That should only happen if
you had the board made yourself. The boot loader and the first firmware go in through the pins on the back of the board, with a debug
probe. You need it once.

![The wiring on the page Firmware](images/manual/probe.webp)

**You need** three jumper wires, a USB cable for the keyboard and one of these probes:

- A [Raspberry Pi Debug Probe](https://www.raspberrypi.com/products/debug-probe/), or a Raspberry Pi Pico with its
  [debugprobe firmware](https://github.com/raspberrypi/debugprobe).
- An ST-Link V2, V2-1 or V3 from ST, also the part of a Nucleo or Discovery board, or one of the small USB sticks
  with that name. On Windows it needs the
  [driver from ST](https://www.st.com/en/development-tools/stsw-link009.html).
- Any other probe that speaks CMSIS-DAP version 2.

**Do this:**

1. Unplug the keyboard.
2. Find the header J2 on the back of the board, a row of six holes. Pin 1 has the square pad.
3. Connect three wires. If you do not want to solder a header in, tilt the pins in the holes so that they touch.

   | J2 | Name | Debug Probe, socket D | ST-Link |
   | --- | --- | --- | --- |
   | 1 | 3V3 | leave free | see below |
   | 2 | SWDIO | SD, yellow | SWDIO |
   | 3 | GND | GND, black | GND |
   | 4 | SWCLK | SC, orange | SWCLK |
   | 5 | NRST | leave free | leave free |
   | 6 | SWO | leave free | leave free |

4. Plug in the keyboard, then the probe. The keyboard gets its power from its own cable.
5. Open the page Firmware, **New or broken keyboard**, then **It is not in the list**, and choose **Choose the probe and flash**. Choose the probe in the
   list. The page erases, writes and then reads everything back to compare it.
6. Unplug both cables, take the wires off, and plug the keyboard in again. Go on with [Start](#start).

**Pin 1 and the ST-Link:** a genuine ST-Link measures the voltage of the board and needs a fourth wire for it, from pin 1
to its pin VCC, VAPP or T_VCC. The small USB sticks have a 3.3 V *output* instead. Leave that one free, because the keyboard
has its own supply, and two of them must not work against each other.

### A keyboard that does nothing

Try the [recovery mode](#recovery-mode) first. If the keyboard does not show up in the list then either, flash it
again with a probe, just like a new one. Settings and calibration are in another chip and stay. If the page finds no
controller although the wires are right, hold the button BOOT0 on the back of the board while you plug the keyboard in,
then let go and flash. The old firmware does not start that way, and cannot be in the way.

### Without the page

`firmware/pack.sh out` in the source code builds both files. [probe-rs](https://probe.rs) and STM32CubeProgrammer can write
them too. The boot loader `heh87-loader.bin` belongs at `0x08000000`, and the firmware at `0x08010000`. The file
`heh87.heh` is for the page: it has 36 bytes in front that must not go into the controller. [The firmware's own
guide](../firmware/README.md) has the commands.

## Problems

| What happens | What to do |
| --- | --- |
| The list of the browser is empty | Try another cable, some only charge. Close other tabs with this page. On Linux you need [a rule](#linux) |
| "This browser has no WebHID" | Use Chrome, Edge or another Chromium browser |
| Connected, but no key types | Calibrate, and check the [layout](#layout). The test page shows whether a signal arrives |
| A key presses itself | Give it a deeper actuation point or longer rapid trigger distances. Then calibrate again |
| A key does not come back up | The same, and look under **Needs attention** on the page Calibration |
| Keys feel different after a while | Calibrate again, and leave **Follow temperature** on |
| The keyboard is dead in the BIOS | Turn off N-key rollover |
| Arrow keys or letters do something else | You may be on another layer or profile. Hold Fn and press 1, or plug it in again |
| The controller does not show up | Save after switching it on. macOS has no driver for it |
| The probe is not in the list | On Windows an ST-Link needs its driver. On Linux you need [a rule](#linux). Some old probes only speak CMSIS-DAP version 1, which does not work here |
| "No controller answers" | Check that pin 1 is where you think it is, and that the keyboard has power. Then hold [BOOT0](#a-keyboard-that-does-nothing) |
| Holding Esc does not start the recovery mode | Press it all the way down before the plug goes in. Or press RESET twice |
| "The controller stopped answering" | Shorter wires that sit firmly. Then again: nothing is lost |
| Nothing helps | Factory reset, or [install the firmware again](#recovery-mode). Then [tell us](https://github.com/NicoStellar0/libheh/issues), with the numbers from the page Settings |

## Words

| Word | Meaning |
| --- | --- |
| Hall effect | A sensor that feels a magnet. The switch has the magnet, the board has the sensor, and nothing touches |
| Travel | How far a key goes down, about 3.5 to 4 mm |
| Actuation point | Depth at which a key counts as pressed |
| Rapid trigger | The key follows changes of direction instead of a fixed depth |
| Dead zone | A bit of travel at the top or bottom that is ignored |
| SOCD | Two opposite directions at once, such as left and right |
| Layer | A second set of functions for the same keys |
| Polling rate | How often the computer asks the keyboard |
| Boot loader | A small program that starts first, installs updates and has the recovery mode |
| Debug probe | A USB adapter that reaches the controller directly, without its firmware |
| WebHID, WebUSB | What lets a page in the browser talk to a keyboard or a probe, after you allowed it |
