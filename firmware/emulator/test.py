#!/usr/bin/env python3
"""Runs the boot loader and the firmware on the emulated board:

    cargo build --release && emulator/test.py [name of a test ...]
"""

import concurrent.futures
import inspect
import re
import struct
import sys
import time
import traceback
import zlib

from elftools.elf.elffile import ELFFile
from unicorn.arm_const import *

from board import FLASH, FLASH_SIZE, ROOT, SYST, TIM8, Board, Broken, Chip, need

BUILT = ROOT / 'firmware/target/thumbv7em-none-eabihf/release'
APP = 0x10000
KEYBOARD, MEDIA, PAGE, MOUSE, PAD, PAGE_OUT, PAD_OUT = 1, 2, 3, 4, 5, 1, 2
REST, PRESSED = 2048, 3400
CALIBRATED = 12_500
SAVE, REVERT = 0x10, 0x11
KEYS, PER_KEY, GLOW = 97, 97, 20


def binary(name):
    """Content of the flash from an ELF file, and its symbols."""
    data, symbols = bytearray(), {}
    with open(BUILT / name, 'rb') as f:
        elf = ELFFile(f)
        for segment in elf.iter_segments():
            if segment['p_type'] == 'PT_LOAD' and segment['p_filesz']:
                at = segment['p_paddr'] - FLASH
                data.extend(b'\xff' * (at + segment['p_filesz'] - len(data)))
                data[at:at + segment['p_filesz']] = segment.data()
        for symbol in elf.get_section_by_name('.symtab').iter_symbols():
            symbols[symbol.name] = symbol['st_value']
    return data, symbols


LOADER, _ = binary('heh87-loader')
FIRMWARE, SYMBOLS = binary('heh87-firmware')
need(len(LOADER) <= APP and FIRMWARE[:APP] == b'\xff' * APP, 'loader and firmware overlap')
FIRMWARE = bytes(FIRMWARE[APP:])


def crc8(data):
    crc = 0
    for b in data:
        crc ^= b
        for _ in range(8):
            crc = crc << 1 ^ (0x107 if crc & 0x80 else 0)
    return crc


class Computer:
    """A board that is plugged in, seen from the computer."""

    def __init__(self, chip=None, connect=True, firmware=FIRMWARE):
        flash = bytearray(b'\xff' * FLASH_SIZE)
        flash[:len(LOADER)] = LOADER
        flash[APP:APP + len(firmware)] = firmware
        self.board, self.sequence = Board(flash, chip or Chip()), 0
        if firmware is not FIRMWARE:
            return
        self.boot()
        if connect:
            self.connect()

    @property
    def usb(self):
        return self.board.usb

    def boot(self, millions=400):
        """Run until keys are scanned. `False` if it starts again before that."""
        for _ in range(millions):
            self.board.run(1_000_000)
            if self.board.restarted:
                return False
            if self.board.get(TIM8) & 1:
                return True
            need(not self.waits(), 'it waits for firmware instead of starting')
        raise Broken('the firmware does not start')

    def waits(self):
        """Whether the boot loader has stayed, to get new firmware."""
        return self.board.get(SYST) & 1

    def recovery(self, cause=None):
        """Restart, into the recovery mode."""
        self.board.reset(cause)
        for _ in range(400):
            self.board.run(1_000_000)
            need(not self.board.restarted, 'it starts again instead of waiting')
            need(not self.board.get(TIM8) & 1, 'the firmware starts')
            if self.waits():
                break
        else:
            raise Broken('there is no recovery mode')
        self.connect()
        need(self.device[8:12] == b'\x09\x12\x02\x00', 'not the id of the recovery mode')

    def restart(self, **more):
        self.board.reset()
        need(self.boot(**more), 'restarts at once')
        self.connect()

    def connect(self):
        self.device, self.config = self.usb.enumerate()

    def value(self, name):
        return struct.unpack('<I', self.board.uc.mem_read(SYMBOLS[name], 4))[0]

    def calibrate(self):
        """Wait until a new keyboard knows its sensors at rest."""
        self.board.frames(CALIBRATED, 100)

    # Keys

    def report(self, patience=80):
        return self.usb.read(KEYBOARD, patience)

    def down(self, patience=80):
        """Usages in the next report."""
        r = self.report(patience)
        if r is None:
            return None
        need(len(r) == 36, 'length of a report')
        # Bytes 2 to 7 are for a BIOS that ignores the report descriptor.
        return {0xE0 + n for n in range(8) if r[0] >> n & 1} | {n * 8 + bit for n, b in enumerate(r[8:]) for bit in range(8) if b >> bit & 1}

    # Configuration

    def ask(self, command, payload=b'', refused=0):
        """Request to the configuration interface. Waits as the page does."""
        for _ in range(500):
            self.sequence = (self.sequence + 1) & 0xFF
            packet = (bytes([command, self.sequence, 0, len(payload)]) + bytes(payload)).ljust(63, b'\0')
            self.usb.write(PAGE_OUT, packet + bytes([crc8(packet)]))
            reply = self.usb.read(1 if self.waits() else PAGE)
            need(reply is not None, f'no reply to {command:#x}')
            need(len(reply) == 64 and crc8(reply[:63]) == reply[63], 'damaged reply')
            need(reply[:2] == bytes([command, self.sequence]), 'reply to something else')
            if reply[2] & 0x7F != 7:
                need(reply[2] & 0x7F == refused, f'command {command:#x} gives status {reply[2] & 0x7F}')
                return reply[4:4 + reply[3]]
            self.board.frames(160, 5000)
        raise Broken('busy forever')

    def blob(self, blob, index, length):
        out = b''
        while len(out) < length:
            out += self.ask(3, struct.pack('<BBHB', blob, index, len(out), min(48, length - len(out))))
        return out

    def variants(self):
        """Keys that only exist in some layouts, with one that has them."""
        length = struct.unpack('<H', self.ask(2)[22:24])[0]
        d, at, found, always = self.blob(0, 0, length), 1, {}, set()
        for _ in range(2):
            at += 1 + d[at]
        for n in range(d[at]):
            shape = d[at + 1 + n * 11:][:11]
            if shape[8] == 0xFF:
                always.add(shape[0])
            else:
                found[shape[0]] = shape[8], (shape[9] & -shape[9]).bit_length() - 1
        return {key: layout for key, layout in found.items() if key not in always}

    def update(self, image, version=(9, 9, 9)):
        header = b'HEHF' + b'HEH87'.ljust(20, b'\0') + bytes(version) + b'\0'
        self.ask(0x40, header + struct.pack('<II', len(image), zlib.crc32(image)))
        for at in range(0, len(image), 55):
            self.ask(0x41, struct.pack('<I', at) + image[at:at + 55])
        self.ask(0x42, b'SURE')

    def until_restart(self, frames):
        self.board.frames(frames)
        need(self.board.restarted, 'it does not restart')

    def installed(self):
        return bytes(self.board.flash[APP:])


# Tests


def interfaces_of(config):
    """Interface classes, and packet size and interval of every endpoint."""
    interfaces, endpoints, at = [], {}, 0
    while at < len(config):
        size, kind = config[at], config[at + 1]
        if kind == 4:
            interfaces.append(config[at + 5:at + 8])
        elif kind == 5:
            endpoints[config[at + 2]] = (config[at + 4] | config[at + 5] << 8, config[at + 6])
        at += size
    need(config[4] == len(interfaces), 'number of interfaces')
    return interfaces, endpoints


HID = [b'\x03\x01\x01', b'\x03\x00\x00', b'\x03\x00\x00', b'\x03\x00\x00']


def test_descriptors():
    c = Computer()
    d = c.device
    need(d[2:4] >= b'\x00\x02' and d[7] == 64 and d[4] == 0, 'device descriptor')
    config = c.config
    interfaces, endpoints = interfaces_of(config)
    need(config[7] & 0x20 and config[8] * 2 == 500, 'configuration')
    need(interfaces == HID, 'four HID interfaces, one for BIOSes')
    need(endpoints[0x81] == (64, 1), 'keys are not polled every 125 us')
    need(set(endpoints) == {0x80 | KEYBOARD, 0x80 | MEDIA, 0x80 | PAGE, 0x80 | MOUSE, PAGE_OUT}, 'other endpoints than expected')
    for text in range(1, 4):
        s = c.usb.control(0x80, 6, 0x300 | text, 0x409, 255)
        need(s and len(s) == s[0] > 4, 'text')
    need(s[2:].decode('utf-16le') == struct.pack('>3I', *struct.unpack('<3I', bytes(range(12)))).hex().upper(), 'serial')
    page = c.usb.control(0x81, 6, 0x2200, 2, 255)
    need(page.hex() == '0648ff0901a101150026ff00750895400901810209019102c0', 'what the page looks for')
    need(len(c.usb.control(0x81, 6, 0x2200, 0, 255)) == 49, 'keyboard report descriptor')


def test_every_key():
    """Each sensor of the PCB types what the keymap says."""
    c = Computer()
    keymap = struct.unpack('<97H', c.blob(1, 0, 2 * KEYS))
    variants = c.variants()
    need(12 <= len(variants) <= 30, 'layouts')
    c.calibrate()
    need(c.report(1) is None, 'something is typed by itself')
    slowest = 0
    for key in range(KEYS):
        if key in variants:
            c.ask(0x0B, bytes(variants[key]))
        c.board.set(key, PRESSED)
        usage = keymap[key]
        plain = 4 <= usage <= 0xE7
        before = c.board.frame
        got = c.down(80 if plain else 10)
        need(got == ({usage} if plain else None), f'key {key + 1} gives {got} instead of {usage:#x}')
        slowest = max(slowest, c.board.frame - before) if plain else slowest
        c.board.set(key, REST)
        need(c.down(80 if plain else 10) == (set() if plain else None), f'key {key + 1} stays down')
        c.board.frames(20)
    need(keymap[0] == 0x29, 'the first key is Esc')
    need(slowest <= 8, f'it takes {slowest} frames')
    return f'at most {slowest * 125} us from the sensor to the computer'


def test_wkl():
    """The sensors under the blockers do nothing, also after a restart."""
    c = Computer()
    need(c.ask(0x0A) == bytes(8), 'the default is not ANSI with Win keys')
    c.ask(0x0B, bytes([6, 1]))
    c.ask(SAVE)
    c.ask(0x13)
    c.until_restart(8000)
    c.restart()
    c.calibrate()
    for key in (22, 65):
        c.board.set(key, PRESSED)
        need(c.report(40) is None, f'key {key + 1} types')
    # Right Win was Fn: with it, Esc would do something else.
    c.board.set(0, PRESSED)
    need(c.down() == {0x29}, 'no Esc')


def test_many_keys():
    c = Computer()
    keymap = struct.unpack('<97H', c.blob(1, 0, 2 * KEYS))
    variants = c.variants()
    c.calibrate()
    c.board.exact = True
    plain = [key for key in range(KEYS) if 4 <= keymap[key] <= 0xE7 and key not in variants]
    most = []
    # Slow presses, so that all of the keys have something to do. No finger is
    # as slow as this, and nobody has 60, but things fall on keyboards.
    for keys in (plain[:10], plain):
        c.board.frames(20)
        c.board.uc.mem_write(SYMBOLS['SCAN_CYCLES_MAX'], bytes(4))
        down = set()
        for step in range(41):
            for key in keys:
                c.board.set(key, REST + (PRESSED - REST) * step // 40)
            down = c.down(1) or down
        while (more := c.down(20)) is not None:
            down = more
        need(down == {keymap[key] for key in keys}, 'not every key arrives')
        most.append(c.value('SCAN_CYCLES_MAX'))
        need((c.value('SCANS_SKIPPED') > 0) == (keys == plain),
             f'{c.value("SCANS_SKIPPED")} pauses with {len(keys)} keys and {most[-1]} instructions')
        for key in keys:
            c.board.set(key, REST)
        while (more := c.down(20)) is not None:
            down = more
        need(down == set(), 'a key hangs')
    need(c.value('SCAN_RESTARTS') == 0, 'the scan was interrupted')
    need(most[0] < 24_000, f'{most[0]} instructions with ten keys')
    return f'{most[0]} instructions per scan with 10 keys, {most[1]} with {len(plain)}, for 27000 cycles'


def test_boot_protocol():
    c = Computer()
    c.calibrate()
    need(c.usb.control(0xA1, 3, 0, 0, 1) == b'\x01', 'starts with the report protocol')
    need(c.usb.control(0x21, 0x0B, 0, 0) is not None, 'boot protocol')
    c.board.set(0, PRESSED)
    need(c.report() == bytes([0, 0, 0x29, 0, 0, 0, 0, 0]), 'report for a BIOS')
    need(c.usb.control(0x21, 9, 0x200, 0, b'\x02') is not None, 'Caps Lock light')
    need(c.usb.control(0x21, 0x0A, 0, 0) is not None, 'idle')
    c.usb.enumerate()
    need(c.usb.control(0xA1, 3, 0, 0, 1) == b'\x01', 'a reset brings back the report protocol')


def test_mouse():
    c = Computer()
    c.ask(4, struct.pack('<BBHHH', 1, 0, 0, 0x12C, 0x121))  # right, and the right button
    c.calibrate()
    c.board.set(0, PRESSED)
    first = c.usb.read(MOUSE)
    need(first and len(first) == 5 and first[0] == 0 and 0 < first[1] < 5, 'the pointer does not move')
    way = 0
    for _ in range(100):
        way += (c.usb.read(MOUSE) or bytes(5))[1]
    need(way >= 100, 'it stops')
    c.board.set(0, REST)
    while c.usb.read(MOUSE) is not None:
        pass
    c.board.set(1, PRESSED)
    need(c.usb.read(MOUSE) == bytes([2, 0, 0, 0, 0]), 'no button')
    c.board.set(1, REST)
    need(c.usb.read(MOUSE) == bytes(5), 'the button hangs')
    need(c.report(10) is None, 'it types as well')


def test_controller():
    """It appears after saving, and with what Windows and Linux look for."""
    c = Computer()
    c.ask(4, struct.pack('<BBH', 10, 0, 0) + bytes([1, 18, 24]))  # A, left stick to the left, left trigger
    c.ask(4, struct.pack('<BBH', 11, 0, 0) + bytes([1, 0, 1, 0, 10, 30, 90, 100, 170, 180, 240, 255]))
    c.ask(SAVE)
    c.ask(1)  # the page still gets its answer
    c.until_restart(20_000)
    c.restart()
    interfaces, endpoints = interfaces_of(c.config)
    need(interfaces == HID + [b'\xff\x5d\x01'], 'no Xbox interface')
    need(endpoints[0x80 | PAD] == (32, 1) and endpoints[PAD_OUT][0] == 32, 'its endpoints')
    extra = c.config[c.config.index(b'\xff\x5d\x01') + 4:]
    need(extra[:2] == b'\x10\x21' and extra[6:8] == bytes([0x80 | PAD, 20]) and extra[12] == PAD_OUT, 'its descriptor')
    # Windows finds the request for its own descriptor in the BOS.
    bos = c.usb.control(0x80, 6, 0x0F00, 0, 255)
    at = bos.index(bytes.fromhex('df60ddd88945c74c9cd2659d9e648a9f'))
    length, ask = struct.unpack('<HB', bos[at + 20:at + 23])
    windows = c.usb.control(0xC0, ask, 0, 7, length)
    need(len(windows) == length and b'XUSB20\0\0' in windows, 'Windows will not know it')
    need(struct.unpack('<HHBB', windows[18:24]) == (8, 2, 4, 0), 'for another interface')

    c.calibrate()
    while c.usb.read(PAD, 40):
        pass
    c.usb.write(PAD_OUT, bytes([0, 8, 0, 255, 255, 0, 0, 0]))  # rumble
    c.board.set(0, PRESSED)
    c.board.set(1, PRESSED)
    c.board.set(2, PRESSED)
    last = None
    while packet := c.usb.read(PAD, 40):
        last = packet
    need(last and len(last) == 20 and last[:2] == bytes([0, 20]), 'length of a report')
    buttons, left, right, x, y = struct.unpack('<HBBhh', last[2:10])
    need((buttons, left, right, x, y) == (0x1000, 255, 0, -32767, 0), f'report {last.hex()}')
    need(c.report(10) is None, 'its keys type as well')
    c.board.set(3, PRESSED)
    need(c.down(), 'the other keys do not')
    # And away again.
    c.ask(4, struct.pack('<BBH', 11, 0, 0) + bytes([0, 0, 1, 0, 10, 30, 90, 100, 170, 180, 240, 255]))
    c.ask(SAVE)
    c.until_restart(20_000)
    c.restart()
    need(interfaces_of(c.config)[0] == HID, 'it stays')


def test_lock_lights():
    c = Computer()
    b = c.board
    for zone in (0, 1):
        c.ask(9, bytes([zone, 0, 0, 255, 128, 0, 0, 255, 0, 0, 255]))
    b.frames(400)
    need(not b.pin('PE0'), 'the LEDs are off')
    need(c.usb.control(0x21, 9, 0x200, 0, b'\x02') is not None, 'Caps Lock light')
    b.frames(400)
    lit = [n for n, led in enumerate(b.pictures[-1][0] + b.pictures[-1][1]) if any(led)]
    need(b.pin('PE0') and lit == [80], f'LEDs {lit} instead of Caps Lock')
    c.usb.control(0x21, 9, 0x200, 0, b'\0')
    b.frames(400)
    need(not b.pin('PE0'), 'it stays on')


def test_settings_survive():
    c = Computer()
    hello = c.ask(1)
    need(hello[:6] == b'HEH1\x01\x00' and hello[9] == 2, 'Hello')
    settings = bytearray(c.ask(6))
    settings[7] = 23
    c.ask(7, settings)
    c.ask(4, struct.pack('<BBHH', 1, 0, 0, 0x1E))  # Esc becomes 1
    c.ask(SAVE)
    c.ask(0x13)
    c.until_restart(8000)
    c.restart()
    need(c.ask(6)[7] == 23, 'the setting is lost')
    c.calibrate()
    c.board.set(0, PRESSED)
    need(c.down() == {0x1E}, 'the keymap is lost')
    need(c.installed()[:len(FIRMWARE)] == FIRMWARE, 'the firmware has changed')


def test_without_flash_chip():
    chip = Chip()
    chip.present = False
    c = Computer(chip)
    started = c.board.instructions
    c.calibrate()
    c.board.set(0, PRESSED)
    need(c.down() == {0x29}, 'no key')
    c.ask(7, c.ask(6))
    c.ask(1)
    # Mostly waiting for the chip, two instructions per cycle: 0.6 s in the
    # loader at 108 MHz, and as long in the firmware at 216 MHz.
    need(started < 400e6, 'it takes too long to start')


def current(chains):
    return sum(sum(led) for chain in chains for led in chain) / 255 * 12


def test_lights():
    c = Computer()
    b = c.board
    b.frames(2000)
    need(b.pictures and [len(x) for x in b.pictures[-1]] == [49, 48, 20], 'one colour for every LED')
    need(55 <= len(b.pictures) * 8000 / b.frame <= 61, 'not 60 pictures per second')
    # Everything as bright as it gets, in white.
    for zone in (0, 1):
        c.ask(9, bytes([zone, 1, 0, 255, 128, 0, 0, 255, 0, 0, 255]))
    b.frames(1000)
    most = current(b.pictures[-1])
    need(500 < most <= 600, f'{most} mA')
    red = b''.join(bytes([255, 0, 0]) for _ in range(10))
    c.ask(0x30)
    for zone, count in ((0, PER_KEY), (1, GLOW)):
        for first in range(0, count, 10):
            c.ask(0x31, bytes([zone, first]) + red[:3 * min(10, count - first)])
    c.ask(0x31, bytes([0, 49, 0, 255, 0]))
    b.frames(300)
    chains = b.pictures[-1]
    need(all(r and not g and not bl for r, g, bl in chains[0] + chains[2]), 'red on both chains')
    need(chains[1][0][1] and not chains[1][0][0] and chains[1][1][0], 'LED 50 is the first one of the second chain')
    c.ask(0x32)
    # Too hot.
    b.heat(300)
    b.frames(300)
    need(not b.pin('PE0') and not b.pin('PE1'), 'the LEDs stay on in the heat')
    b.heat(2048)
    b.frames(300)
    need(b.pin('PE0') and b.pin('PE1') and current(b.pictures[-1]) > 500, 'they come back')
    # One zone off.
    c.ask(9, bytes([1, 0, 0, 255, 128, 0, 0, 255, 0, 0, 255]))
    b.frames(300)
    need(b.pin('PE0') and not b.pin('PE1') and not b.pictures[-1][2], 'underglow off')
    return f'at most {most:.0f} mA'


def test_sleep():
    c = Computer()
    b = c.board
    c.calibrate()
    c.usb.event(11)
    b.frames(300)
    need(not b.pin('PE0') and not b.pin('PE1'), 'the LEDs stay on in standby')
    b.set(0, PRESSED)
    b.frames(100)
    need(not c.usb.wakeups, 'wakes a computer that has not allowed it')
    b.set(0, REST)
    b.frames(100)
    c.usb.event(31)
    b.frames(300)
    need(b.pin('PE0'), 'the LEDs stay off')
    while c.report(20) is not None:
        pass
    need(c.usb.control(0, 3, 1) is not None, 'waking cannot be allowed')
    c.usb.event(11)
    b.frames(100)
    b.set(0, PRESSED)
    b.frames(200)
    need(c.usb.wakeups == 1, 'a key does not wake the computer')
    c.usb.event(31)
    b.set(0, REST)
    b.frames(100)
    last = None
    while (more := c.down(40)) is not None:
        last = more
    need(last in (None, set()), 'the key hangs')
    b.set(1, PRESSED)
    need(c.down() == {0x3A}, 'no keys after waking up')


def test_scan_recovers():
    c = Computer()
    c.calibrate()
    for n in range(1, 4):
        c.board.overrun()
        c.board.frames(5)
        need(c.value('SCAN_RESTARTS') == n, 'nobody notices the lost sample')
        c.board.set(5, PRESSED)
        need(c.down(), 'no keys afterwards')
        c.board.set(5, REST)
        need(c.down() == set(), 'the key hangs')


def test_cable():
    """Bus resets and a second computer."""
    c = Computer()
    c.calibrate()
    c.board.set(0, PRESSED)
    need(c.down() == {0x29}, 'no key')
    for _ in range(3):
        c.usb.enumerate()
        c.ask(1)
        need(c.down() in (None, {0x29}), 'the held key')
    c.board.set(0, REST)
    need(c.down() == set(), 'the key hangs')


def test_update():
    c = Computer()
    settings = bytearray(c.ask(6))
    settings[7] = 23
    c.ask(7, settings)
    c.ask(SAVE)
    image = FIRMWARE + bytes(range(256)) * 9 + b'end'
    c.update(image)
    c.until_restart(8000)
    need(c.installed()[:len(FIRMWARE)] == FIRMWARE, 'changed too early')
    c.restart()
    need(c.installed()[:len(image)] == image, 'the update is not installed')
    need(c.ask(6)[7] == 23, 'the update has lost the settings')
    c.board.frames(6 * 8000, 100)
    for _ in range(7):
        c.restart()
    need(c.installed()[:len(image)] == image, 'the update has not stayed')
    return f'{c.board.chip.erases} sectors erased'


def test_first_flash():
    """The routine that heh-flash puts into the RAM to write the flash."""
    source = (ROOT / 'crates/heh-flash/src/chip.rs').read_text()
    listed = source.split('pub const COPY')[1].split('=')[1].split(';')[0]
    routine = b''.join(int(w.replace('_', ''), 16).to_bytes(4, 'little') for w in re.findall(r'0x\w+', listed))
    need(len(routine) == 32, 'the routine is not found')
    code, buffer, control = 0x20010000, 0x20011000, 0x40023C10
    b = Board(bytearray(LOADER.ljust(FLASH_SIZE, b'\0')), Chip())
    b.uc.reg_write(UC_ARM_REG_PRIMASK, 1)
    for key in (0x45670123, 0xCDEF89AB):
        b._store(control - 0x0C, key, 4)
    for value in (0x222, 0x10222, 0x201):  # erase sector 4, then allow writing
        b._store(control, value, 4)
    data = FIRMWARE[:16384]
    b.uc.mem_write(code, routine)
    b.uc.mem_write(buffer, data)
    registers = (UC_ARM_REG_R0, UC_ARM_REG_R1, UC_ARM_REG_R2, UC_ARM_REG_R3)
    for register, value in zip(registers, (buffer, FLASH + APP, len(data) // 4, control - 4)):
        b.uc.reg_write(register, value)
    b.pc, end = code, code + 28
    need(routine[28:30] == b'\x00\xbe', 'it does not end with a breakpoint')
    b.uc.emu_start(code | 1, end, count=1_000_000)
    need(not b.error, b.error)
    need(b.uc.reg_read(UC_ARM_REG_PC) & ~1 == end, 'it does not end')
    need(b.flash[APP:APP + len(data)] == data, 'something else was written')
    need(b.flash[APP + len(data):APP + 0x10000] == b'\xff' * (0x10000 - len(data)), 'too much was written')


def restarting():
    """An image that starts, and does nothing but start again."""
    # ldr r0, =AIRCR; ldr r1, =SYSRESETREQ; str r1, [r0]; b .
    code = bytes.fromhex('0148 0249 0160 fee7') + struct.pack('<II', 0xE000ED0C, 0x05FA0004)
    return struct.pack('<II', 0x20040000, FLASH + APP + 9) + code


def test_broken_update():
    """It gives way to the old firmware."""
    c = Computer()
    old, image = c.installed(), restarting()
    c.update(image)
    c.until_restart(8000)
    starts = 1
    c.board.reset()
    while not c.boot():
        need(c.installed()[:len(image)] == image, 'the update is not installed')
        starts += 1
        need(starts < 10, 'the old firmware never comes back')
        c.board.reset()
    need(c.installed() == old, 'the old firmware is damaged')
    c.connect()
    c.ask(1)
    return f'back at start {starts}'


def test_recovery_of_an_empty_board():
    """Only the boot loader is there. The page puts the firmware in."""
    c = Computer(firmware=b'')
    c.recovery('power')
    interfaces, endpoints = interfaces_of(c.config)
    need(interfaces == [b'\x03\x00\x00'] and set(endpoints) == {0x81, 1}, 'one HID interface')
    page = c.usb.control(0x81, 6, 0x2200, 0, 255)
    need(page.hex() == '0648ff0901a101150026ff00750895400901810209019102c0', 'what the page looks for')
    hello, abilities = c.ask(1), c.ask(2)
    need(hello[:4] == b'HEH1' and hello[9] == 2, 'Hello')
    need(struct.unpack('<I', abilities[:4])[0] == 1 << 18 | 1 << 23, 'abilities')
    length = struct.unpack('<H', abilities[22:24])[0]
    need(c.blob(0, 0, length)[1:7] == b'\x05HEH87', 'its name')
    c.ask(8, b'\0', refused=5)
    c.ask(0x14, b'SURE', refused=5)
    c.ask(0x13)
    c.until_restart(8000)
    c.recovery()  # still nothing there
    c.update(FIRMWARE)
    c.until_restart(8000)
    c.restart()
    need(c.installed()[:len(FIRMWARE)] == FIRMWARE, 'the firmware is not installed')
    c.board.frames(6 * 8000, 100)
    c.restart()
    c.calibrate()
    c.board.set(0, PRESSED)
    need(c.down() == {0x29}, 'no key')


def test_recovery_with_esc():
    """Esc is held down while the keyboard is plugged in."""
    c = Computer(firmware=restarting())  # and what is there is of no use
    for level in (PRESSED, 4095, 600):
        c.board.set(0, level)
        c.recovery('power')
    c.board.set(0, REST)
    c.board.frames(100)
    c.update(FIRMWARE)
    c.until_restart(8000)
    c.restart()
    c.ask(1)


def test_no_recovery_by_accident():
    c = Computer()
    # Something heavy on all the keys, or another key.
    for keys in (range(KEYS), [1]):
        for key in keys:
            c.board.set(key, PRESSED)
        c.board.reset('power')
        need(c.boot(), 'it does not start')
        for key in keys:
            c.board.set(key, REST)
    # Esc is held while the keyboard restarts for a reason of its own.
    c.connect()
    c.board.frames(6 * 8000, 100)
    c.board.set(0, PRESSED)
    c.ask(0x13)
    c.until_restart(8000)
    c.restart()


def test_recovery_ends():
    """A broken sensor looks like a held key. The keyboard has to work anyway."""
    c = Computer()
    c.board.set(0, 4095)
    c.recovery('power')
    before = c.board.frame
    while not c.board.restarted:
        c.board.frames(800, 100)
        need(c.board.frame - before < 12 * 8000, 'it waits forever')
    seconds = (c.board.frame - before) / 8000
    need(seconds > 9, f'it gives up after {seconds} s')
    c.restart()
    # And with a finger that is gone by then it stays.
    c.board.set(0, PRESSED)
    c.recovery('power')
    c.board.set(0, REST)
    c.board.frames(11 * 8000, 100)
    need(not c.board.restarted, 'it does not wait')
    c.ask(0x13)  # start what is there
    c.until_restart(8000)
    c.restart()
    c.ask(6)


def test_recovery_with_the_button():
    c = Computer()
    c.recovery('button')  # soon after the start
    c.board.reset('button')
    need(c.boot(), 'the button does not end it')
    c.board.frames(6000)
    c.board.reset('button')
    need(c.boot(), 'pressing it once is enough')
    c.board.reset('watchdog')
    need(c.boot(), 'the watchdog counts as a button')
    c.board.reset('power')
    need(c.boot(), 'power counts as a button')


def test_recovery_on_request():
    """The page asks for it, or Fn and Esc."""
    c = Computer()
    need(struct.unpack('<I', c.ask(2)[:4])[0] >> 11 & 1, 'the page does not know')
    c.ask(0x14, b'SURE')
    c.until_restart(8000)
    c.recovery()
    c.restart()  # plugged in again
    c.calibrate()
    fn = struct.unpack('<97H', c.blob(1, 0, 2 * KEYS)).index(struct.unpack('<97H', c.blob(1, 0, 2 * KEYS))[93])
    c.board.set(fn, PRESSED)
    c.board.frames(40)
    c.board.set(0, PRESSED)
    c.until_restart(2000)
    c.board.set(0, REST)
    c.recovery()


def test_power_cut():
    """Power fails in the worst moments while the loader copies."""
    c = Computer()
    b, old, image = c.board, c.installed(), restarting() + bytes(20_000)

    def cut(when, step=20_000):
        b.reset()
        for _ in range(100_000):
            b.run(step)
            need(not b.restarted, 'the moment has passed')
            if when():
                return
        raise Broken('the moment never comes')

    c.update(image)
    c.until_restart(8000)
    before = b.chip.erases
    cut(lambda: b.chip.erases == before + 50)  # in the middle of the backup
    need(c.installed() == old, 'no backup, but already something new')
    cut(lambda: c.installed()[:8] == b'\xff' * 8, 1000)  # erased, and nothing else is there yet
    cut(lambda: c.installed()[:10_000] == image[:10_000], 1000)
    need(c.installed()[:len(image)] != image, 'that was too late')
    b.reset()
    need(not c.boot(), 'the update is not started')
    need(c.installed()[:len(image)] == image, 'the update is not installed')
    for _ in range(4):
        b.reset()
        need(not c.boot(), 'given up too early')
    half = len(FIRMWARE) // 2
    for _ in range(2):  # on the way back to the old one
        cut(lambda: c.installed()[:half] == old[:half])
        need(c.installed() != old, 'that was too late')
    b.reset()
    need(c.boot() and c.installed() == old, 'the old firmware is damaged')


def run(name):
    began = time.time()
    try:
        return True, name, globals()[name](), time.time() - began
    except Exception:
        return False, name, traceback.format_exc(), time.time() - began


def main():
    tests = [n for n, f in globals().items() if n.startswith('test_') and inspect.isfunction(f)]
    wanted = sys.argv[1:]
    tests = [n for n in tests if not wanted or n.removeprefix('test_') in wanted]
    tests.sort(key=lambda n: 'update' not in n and 'recovery' not in n)  # the longest ones
    failed = 0
    with concurrent.futures.ProcessPoolExecutor() as pool:
        for done in concurrent.futures.as_completed([pool.submit(run, n) for n in tests]):
            fine, name, text, seconds = done.result()
            failed += not fine
            print('ok    ' if fine else 'FAILED', name, f'{seconds:.1f} s', text or '', flush=True)
    sys.exit(failed or not tests)


if __name__ == '__main__':
    main()
