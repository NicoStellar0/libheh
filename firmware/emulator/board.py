"""An HEH87 in software: the STM32F723 parts that the firmware uses, the flash
chip, the sensors, the LEDs and the USB core. It runs the real binaries.

What it checks comes from the reference manual and from docs/, not from the
firmware's source. It counts instructions instead of cycles and knows nothing
about analog behaviour, so it does not replace trying a board.
"""

import csv
import pathlib
import struct

from unicorn import UC_ARCH_ARM, UC_HOOK_MEM_WRITE, UC_MODE_MCLASS, UC_MODE_THUMB, Uc, UcError
from unicorn.arm_const import (UC_ARM_REG_LR, UC_ARM_REG_MSP, UC_ARM_REG_PC, UC_ARM_REG_PRIMASK, UC_ARM_REG_SP,
                               UC_CPU_ARM_CORTEX_M7)

ROOT = pathlib.Path(__file__).parents[2]
FLASH, FLASH_SIZE = 0x08000000, 512 * 1024
SECTORS = [16] * 4 + [64] + [128] * 3
RETURN = 0x1FFE0000
HSE, HSI = 25_000_000, 16_000_000

RCC, PWR, FLASHC, GPIOA, GPIOE = 0x40023800, 0x40007000, 0x40023C00, 0x40020000, 0x40021000
TIM1, TIM8, DMA2, OTG, QSPI, PHYC = 0x40010000, 0x40010400, 0x40026400, 0x40040000, 0xA0001000, 0x40017C00
ADCS, ADC_COMMON, IWDG = (0x40012000, 0x40012100, 0x40012200), 0x40012300, 0x40003000
NVIC, SCB, SYST = 0xE000E100, 0xE000ED00, 0xE000E010
DMA2_IRQ = [56, 57, 58, 59, 60, 68, 69, 70]
OTG_HS_IRQ = 77
# Exceptions come before the interrupts.
SYSTICK = -1

# ADC channel to pin.
CHANNEL_PINS = ['PA0', 'PA1', 'PA2', 'PA3', 'PA4', 'PA5', 'PA6', 'PA7', 'PB0', 'PB1', 'PC0', 'PC1', 'PC2', 'PC3',
                'PC4', 'PC5']


class Broken(Exception):
    """The firmware did something that would not work on the real board."""


def need(condition, why):
    if not condition:
        raise Broken(why)


class Chip:
    """W25Q128. Keeps its content when the board restarts."""

    def __init__(self):
        self.data = bytearray(b'\xff' * (16 << 20))
        self.present = True
        self.erases = 0
        self.power_up()

    def power_up(self):
        self.writable, self.busy = False, 0

    def command(self, code, address, count, out):
        """`out` is what is written, `None` for a command that reads."""
        if not self.present:
            return b'\xff' * count
        if code == 0x05:
            status = (self.busy > 0) | self.writable << 1
            self.busy = max(0, self.busy - 1)
            return bytes([status] * count)
        need(not self.busy, f'command {code:#x} while the chip is busy')
        if code == 0x06:
            self.writable = True
        elif code == 0x3B:
            return bytes(self.data[address:address + count])
        elif code in (0x02, 0x20):
            need(self.writable, 'write without a write enable')
            self.writable, self.busy = False, 2
            if code == 0x20:
                need(address % 4096 == 0, 'erase address')
                self.data[address:address + 4096] = b'\xff' * 4096
                self.erases += 1
            else:
                need(address % 256 + len(out) <= 256, 'write across the end of a page')
                for i, b in enumerate(out):
                    self.data[address + i] &= b
        else:
            need(code in (0xAB, 0x66, 0x99), f'unknown command {code:#x}')
        return b''


class Board:
    # Whatever decides what the scan does, apart from flags and counters.
    scan_registers = {RCC + 4, RCC + 8, TIM8, TIM8 + 4, TIM8 + 0x0C, TIM8 + 0x2C, ADC_COMMON + 4}
    scan_registers |= {adc + n for adc in ADCS for n in (4, 8, 0x0C, 0x10, 0x2C, 0x30, 0x34)}
    scan_registers |= {DMA2 + 0x10 + stream * 0x18 + n for stream in (0, 1, 2, 4) for n in (0, 8, 12)}
    scan_registers |= {GPIOA + port * 0x400 for port in range(5)}

    def __init__(self, flash, chip):
        """`flash` is a bytearray with the content of the controller's flash."""
        self.flash, self.chip = flash, chip
        # Every sensor by multiplexer output and address, as the PCB has it.
        self.sensors, self.level = {}, {}
        with open(ROOT / 'firmware/hall_mux_map.csv', newline='') as f:
            for row in csv.DictReader(f):
                pin, key = row['adc_pin'][:3], int(row['sensor'][1:]) - 1
                address = int(row['address_A2A1A0']) if row['address_A2A1A0'].isdigit() else None
                self.sensors[pin, address] = key
                self.level[key] = 2048
        self.ntc = {'PA0': 2048, 'PA1': 2048}
        # Whether the cycle counter has to count the scan, which takes longer.
        self.exact = False
        self.uc = None
        self.reset()

    # Processor

    def reset(self, cause=None):
        """`cause` is 'power', 'button', 'software' or 'watchdog'."""
        cause = cause or ('software' if self.uc and self.restarted else 'power')
        # Memory wakes up with anything in it, but keeps it through a restart.
        memory = b'\xA5' * 0x40000 if cause == 'power' else bytes(self.uc.mem_read(0x20000000, 0x40000))
        # The flags add up until the program clears them.
        flags = 0 if cause == 'power' else self.get(RCC + 0x74) & 0xFE000000
        flags |= {'power': 0x0E000000, 'button': 0x04000000, 'software': 0x14000000, 'watchdog': 0x24000000}[cause]
        self.uc = uc = Uc(UC_ARCH_ARM, UC_MODE_THUMB | UC_MODE_MCLASS)
        uc.ctl_set_cpu_model(UC_CPU_ARM_CORTEX_M7)
        uc.mem_map(FLASH, FLASH_SIZE)
        uc.mem_write(FLASH, bytes(self.flash))
        uc.mem_map(0x20000000, 0x40000)
        uc.mem_write(0x20000000, memory)
        uc.mem_map(0x1FFE0000, 0x20000)
        uc.mem_map(0x1FF07000, 0x1000)
        uc.mem_write(0x1FF07A10, bytes(range(12)))
        for base, size in ((0x40000000, 0x80000), (0xA0000000, 0x2000), (0xE0000000, 0x100000)):
            uc.mmio_map(base, size, self._read, base, self._write, base)
        uc.hook_add(UC_HOOK_MEM_WRITE, self._program, begin=FLASH, end=FLASH + FLASH_SIZE - 1)
        self.regs, self.error, self.instructions = {}, None, 0
        self.pending, self.priority, self.handlers = set(), 256, 0
        self.restarted, self.frame, self.fed = False, 0, 0
        self.unlock, self.flash_locked = [], True
        self.qspi_in, self.qspi_job, self.qspi_out = b'', None, None
        self.cleaned = set()
        self.pictures = []
        self.known, self.carried = None, None
        self.usb = Usb(self)
        self.chip.power_up()
        self.regs[SCB + 8] = FLASH
        self.regs[RCC], self.regs[RCC + 0x74] = 0x83, flags
        self.regs[OTG + 0x0C] = 0x1440
        sp, pc = struct.unpack('<II', self.flash[:8])
        uc.reg_write(UC_ARM_REG_MSP, sp)
        self.pc = pc

    def run(self, count, until=0):
        """Run what has the highest priority for up to `count` instructions."""
        while count > 0 and self.pc & ~1 != RETURN and not self.restarted:
            self._interrupts()
            step = min(count, 200 if any(self.get(NVIC + n) for n in (0, 4, 8)) else 20_000)
            self._go(step)
            self.instructions += step
            count -= step
            if until and self.pc & ~1 == until & ~1:
                return

    def _go(self, count):
        try:
            self.uc.emu_start(self.pc | 1, RETURN, count=count)
        except UcError as e:
            raise self.error or Broken(f'{e} at {self.uc.reg_read(UC_ARM_REG_PC):#x}') from e
        if self.error:
            raise self.error
        self.pc = self.uc.reg_read(UC_ARM_REG_PC)

    def _interrupts(self):
        while not self.restarted and not self.uc.reg_read(UC_ARM_REG_PRIMASK):
            if self.usb.interrupt():
                self.pending.add(OTG_HS_IRQ)
            on = [i for i in self.pending if i == SYSTICK or self.get(NVIC + i // 32 * 4) >> i % 32 & 1]
            level = lambda i: self.get(SCB + 0x20 if i == SYSTICK else NVIC + 0x300 + i // 4 * 4) >> i % 4 * 8 & 0xFF
            irq = min(on, key=lambda i: (level(i), i), default=None)
            if irq is None or level(irq) >= self.priority:
                return
            self.pending.discard(irq)
            before, saved, pc = self.priority, self.uc.context_save(), self.pc
            self.priority = level(irq)
            self.handlers += 1
            need(self.handlers < 20, 'interrupts without end')
            vector = self.uc.mem_read(self.get(SCB + 8) + 64 + irq * 4, 4)
            self.pc = struct.unpack('<I', vector)[0]
            self.uc.reg_write(UC_ARM_REG_SP, (self.uc.reg_read(UC_ARM_REG_SP) & ~7) - 0x68)
            self.uc.reg_write(UC_ARM_REG_LR, RETURN | 1)
            if self.priority == 0x10 and not self.exact:
                self._go(1_000_000)  # nothing can interrupt it
            while self.pc & ~1 != RETURN and not self.restarted:
                self.run(200)
            self.handlers -= 1
            self.uc.context_restore(saved)
            self.priority, self.pc = before, pc

    # Registers. Those without a meaning here just keep what is written.

    def get(self, at):
        return self.regs.get(at, 0)

    def _read(self, uc, offset, size, base):
        at = base + offset
        try:
            word = self._load(at & ~3 if at != QSPI + 0x20 else at, size)
            return word >> (at & 3) * 8 & (1 << size * 8) - 1
        except Broken as e:
            self.error = e
            uc.emu_stop()
            return 0

    def _write(self, uc, offset, size, value, base):
        at = base + offset
        try:
            if size < 4 and at != QSPI + 0x20:
                shift, mask = (at & 3) * 8, (1 << size * 8) - 1
                at &= ~3
                value = self.get(at) & ~(mask << shift) | value << shift
            self._store(at, value, size)
        except Broken as e:
            self.error = e
            uc.emu_stop()

    def _load(self, at, size):
        value = self.get(at)
        if OTG <= at < OTG + 0x40000:
            return self.usb.load(at - OTG)
        if at == RCC:
            return value | (value & 0x01010001) << 1
        if at == RCC + 8:
            return value & ~0xC | (value & 3) << 2
        if at == PWR + 4:
            return 3 << 16 if self.get(PWR) >> 16 & 3 == 3 else (self.get(PWR) >> 16 & 1) << 16
        if at == FLASHC + 0x10:
            return value & 0x7FFFFFFF | self.flash_locked << 31
        if at == PHYC + 0x18:
            return value | (value >> 2 & 1) << 1
        if at == QSPI + 8:
            return bool(self.qspi_in or self.qspi_out is not None) << 2 | min(len(self.qspi_in), 32) << 8 | value & 2
        if at == QSPI + 0x20:
            need(size == 1 and self.qspi_in, 'nothing to read from the flash chip')
            first, self.qspi_in = self.qspi_in[0], self.qspi_in[1:]
            return first
        if at == 0xE0001004:
            self.instructions += 1
            return self.instructions & 0xFFFFFFFF
        if at == SCB + 0x80:
            return 0x7003E019  # 4 KB, 4 ways, 32 bytes per line are close enough
        return value

    def _store(self, at, value, size):
        old = self.get(at)
        self.regs[at] = value
        if at in self.scan_registers and value != old:
            self.known = None
        if OTG <= at < OTG + 0x40000:
            self.usb.store(at - OTG, value, old)
        elif RCC <= at < RCC + 0x100 and at != RCC + 0x74 or PWR <= at < PWR + 0x10:
            self._clocks(at)
        elif GPIOA <= at < GPIOA + 0x2000 and at & 0x3FF == 0x18:
            self._bsrr(at & ~0x3FF, value)
        elif at == RCC + 0x74:
            self.regs[at] = value & 1 if value >> 24 & 1 else old & 0xFE000000 | value & 1
        elif at == ADCS[0] + 8 and value >> 30 & 1:
            self._convert_once(value)
        elif at == FLASHC + 4:
            self.unlock = self.unlock[-1:] + [value]
            if self.unlock == [0x45670123, 0xCDEF89AB]:
                self.flash_locked = False
        elif at == FLASHC + 0x0C:
            self.regs[at] = 0
        elif at == FLASHC + 0x10:
            self._flash_control(value)
        elif DMA2 <= at < DMA2 + 0x100:
            self._dma(at - DMA2, value, old)
        elif at == QSPI + 0x0C:
            self.regs[QSPI + 8] = self.get(QSPI + 8) & ~(value & 2)
        elif at == QSPI + 0x14:
            self._qspi_command(value)
        elif at == QSPI + 0x18:
            self._qspi_address(value)
        elif at == QSPI + 0x20:
            need(size == 1 and self.qspi_job and self.qspi_out is not None, 'nothing to write to the flash chip')
            self.qspi_out.append(value)
            self._qspi_done()
        elif at == IWDG and value & 0xFFFF == 0xAAAA:
            self.fed = self.frame
        elif NVIC <= at < NVIC + 0x20:
            self.regs[at] = old | value
        elif NVIC + 0x80 <= at < NVIC + 0xA0:
            self.regs[at - 0x80] = self.get(at - 0x80) & ~value
        elif NVIC + 0x100 <= at < NVIC + 0x120:
            self.pending |= {(at - NVIC - 0x100) * 8 + n for n in range(32) if value >> n & 1}
        elif NVIC + 0x180 <= at < NVIC + 0x1A0:
            self.pending -= {(at - NVIC - 0x180) * 8 + n for n in range(32) if value >> n & 1}
        elif at == 0xE000EF00:
            self.pending.add(value & 0x1FF)
        elif at == SCB + 0x0C and value & 0xFFFF0004 == 0x05FA0004:
            self.restarted = True
            self.uc.emu_stop()
        elif at == 0xE000EF68:
            self.cleaned.add(value & ~31)

    # Clocks

    def core_hz(self):
        if self.get(RCC + 8) & 3 != 2:
            return HSI
        pll = self.get(RCC + 4)
        vco = (HSE if pll >> 22 & 1 else HSI) / (pll & 63)
        need(1e6 <= vco <= 2e6, 'PLL input outside 1 to 2 MHz')
        vco *= pll >> 6 & 0x1FF
        need(100e6 <= vco <= 432e6, 'PLL outside its range')
        return round(vco / ((pll >> 16 & 3) * 2 + 2))

    def apb2_hz(self):
        return self.core_hz() // {4: 2, 5: 4, 6: 8, 7: 16}.get(self.get(RCC + 8) >> 13 & 7, 1)

    def _clocks(self, at):
        if at == RCC + 0x74 or self.get(RCC + 8) & 3 != 2:
            return
        core, cfgr = self.core_hz(), self.get(RCC + 8)
        need(core <= 216e6, 'core too fast')
        need(core <= 180e6 or self.get(PWR) >> 16 & 3 == 3, 'too fast without overdrive')
        need(self.get(FLASHC) & 15 >= (core - 1) // 30_000_000, 'flash needs more wait states')
        need(core // {4: 2, 5: 4, 6: 8, 7: 16}.get(cfgr >> 10 & 7, 1) <= 54e6, 'APB1 too fast')
        need(self.apb2_hz() <= 108e6, 'APB2 too fast')

    def _bsrr(self, port, value):
        self.regs[port + 0x14] = self.get(port + 0x14) & ~(value >> 16) | value & 0xFFFF

    def pin(self, name, register=0x14, width=1):
        port = GPIOA + (ord(name[1]) - 65) * 0x400
        return self.get(port + register) >> int(name[2:]) * width & (1 << width) - 1

    def function(self, name):
        """Alternate function of a pin, or `None`."""
        n = int(name[2:])
        if self.pin(name, 0, 2) != 2:
            return None
        return self.get(GPIOA + (ord(name[1]) - 65) * 0x400 + 0x20 + n // 8 * 4) >> n % 8 * 4 & 15

    # Flash inside the controller

    def _flash_control(self, value):
        if value >> 31:
            self.flash_locked = True
        if value >> 16 & 1:
            need(not self.flash_locked and value & 2, 'erase of locked flash')
            sector = value >> 3 & 15
            need(sector >= 4, 'erase of the boot loader')
            at = sum(SECTORS[:sector]) * 1024
            self.flash[at:at + SECTORS[sector] * 1024] = b'\xff' * SECTORS[sector] * 1024
            self.uc.mem_write(FLASH + at, bytes(self.flash[at:at + SECTORS[sector] * 1024]))
            self.regs[FLASHC + 0x10] = value & ~(1 << 16)

    def _program(self, uc, _, at, size, value, __):
        control, at = self.get(FLASHC + 0x10), at - FLASH
        if self.flash_locked or not control & 1 or control >> 8 & 3 != 2 or size != 4 or at % 4 or at < 65536:
            self.error = Broken(f'write to flash at {at:#x}')
        elif self.flash[at:at + 4] != b'\xff' * 4:
            self.error = Broken(f'flash at {at:#x} is written twice')
        self.flash[at:at + 4] = struct.pack('<I', value & 0xFFFFFFFF)
        if self.error:
            uc.emu_stop()

    # QUADSPI, in indirect mode

    def _qspi_command(self, ccr):
        pins = {'PB2': 9, 'PB6': 10, 'PD11': 9, 'PD12': 9, 'PE2': 9, 'PD13': 9}
        need(all(self.function(p) == f for p, f in pins.items()), 'pins of the flash chip')
        need(self.core_hz() / ((self.get(QSPI) >> 24) + 1) <= 104e6, 'flash chip clock')
        need(ccr >> 8 & 3 == 1, 'commands go over one line')
        code, reads, data = ccr & 0xFF, ccr >> 26 & 3 == 1, ccr >> 24 & 3
        if code == 0x3B:
            need((ccr >> 18 & 31, data) == (8, 2), 'dual read needs 8 clocks and two lines')
        self.qspi_job = code, reads, self.get(QSPI + 0x10) + 1 if data else 0
        self.qspi_out = None if reads or not data else bytearray()
        if ccr >> 10 & 3:
            need(ccr >> 10 & 15 == 1 | 2 << 2, 'addresses have 24 bits on one line')
        else:
            self._qspi_address(None)

    def _qspi_address(self, address):
        code, reads, count = self.qspi_job
        self.qspi_job = code, reads, count, address
        if reads:
            self.qspi_in = self.chip.command(code, address, count, None)
        self._qspi_done()

    def _qspi_done(self):
        code, reads, count, address = self.qspi_job
        if not reads and len(self.qspi_out or b'') == count:
            self.chip.command(code, address, 0, bytes(self.qspi_out or b''))
            self.qspi_out = None
        if self.qspi_out is None:
            self.regs[QSPI + 8] = self.get(QSPI + 8) | 2

    # DMA2

    def _dma(self, at, value, old):
        if at in (8, 12):
            self.regs[DMA2 + at - 8] = self.get(DMA2 + at - 8) & ~value
        elif at >= 0x10 and (at - 0x10) % 0x18 == 0 and value & 1 and not old & 1:
            stream = (at - 0x10) // 0x18
            flags = self.get(DMA2 + stream // 4 * 4) >> [0, 6, 16, 22][stream % 4] & 0x3D
            need(not flags, f'stream {stream} started with old flags')
            self.regs[DMA2 + at + 0x1000] = self.get(DMA2 + at + 4)  # what it reloads
            if stream == 5:
                self._leds(DMA2 + at)

    def _transfer(self, stream, channel, value=None):
        """One request to a stream. Returns what it carried."""
        st = DMA2 + 0x10 + stream * 0x18
        cr, count, size = self.get(st), self.get(st + 4), 0
        if not cr & 1:
            return None
        need(cr >> 25 & 7 == channel, f'stream {stream} listens to another channel')
        size, total = 1 << (cr >> 13 & 3), self.get(st + 0x1000)
        at = self.get(st + 12) + (total - count) * size
        if cr >> 6 & 3 == 1:
            value = int.from_bytes(self.uc.mem_read(at, size), 'little')
        else:
            need(0x20000000 <= at < 0x20010000, 'samples have to go where there is no cache')
            self.uc.mem_write(at, value.to_bytes(size, 'little'))
            if self.carried is not None:
                self.carried[stream] += value.to_bytes(size, 'little')
        count -= 1
        flag, enable = (0x20, 0x10) if count == 0 else (0x10, 0x08) if count == total // 2 else (0, 0)
        self.regs[DMA2 + stream // 4 * 4] = self.get(DMA2 + stream // 4 * 4) | flag << [0, 6, 16, 22][stream % 4]
        if cr & enable:
            self.pending.add(DMA2_IRQ[stream])
        need(count or cr >> 8 & 1, 'the DMA of the scan has stopped')
        self.regs[st + 4] = count or total
        return value

    # Sensors

    def _convert(self, channel, address):
        pin = CHANNEL_PINS[channel]
        need(self.pin(pin, 0, 2) == 3, f'{pin} is not analog')
        if pin in self.ntc:
            return self.ntc[pin]
        if (pin, None) in self.sensors:
            return self.level[self.sensors[pin, None]]
        if address is None:
            return 0  # still settling
        return self.level[self.sensors[pin, address]]

    def _convert_once(self, control):
        """What the boot loader does, without a timer or the DMA."""
        adc = ADCS[0]
        self.regs[adc + 8] = control & ~(1 << 30)
        need(control & 1 and not control >> 28 & 3 and not self.get(adc + 0x2C) >> 20 & 15, 'one conversion at a time')
        need(self.apb2_hz() / (2 * (self.get(ADC_COMMON + 4) >> 16 & 3) + 2) <= 36e6, 'ADC clock')
        need(self.pin('PE10') and all(self.pin(f'PE{n}', 0, 2) == 1 for n in range(7, 11)), 'multiplexers are off')
        channel, address = self.get(adc + 0x34) & 31, self.get(GPIOE + 0x14) >> 7 & 7
        self.regs[adc + 0x4C] = self._convert(channel, address)
        self.regs[adc] = 2

    def scan_step(self):
        """One update event of TIM8, with everything that hangs on it."""
        cr1, cr2 = self.get(TIM8), self.get(TIM8 + 4)
        if not cr1 & 1:
            return False
        need(cr2 >> 4 & 7 == 2, 'TIM8 gives no trigger')
        step_s = (self.get(TIM8 + 0x2C) + 1) / self.core_hz()
        need(abs(step_s * 64000 - 1) < 1e-9, 'the scan does not run at 64 kHz')
        if self.get(TIM8 + 0x0C) >> 8 & 1:
            value = self._transfer(1, 7)
            need(self.get(DMA2 + 0x10 + 0x18 + 8) == GPIOE + 0x18, 'addresses go to port E')
            self._bsrr(GPIOE, value)
        need(self.pin('PE10') and all(self.pin(f'PE{n}', 0, 2) == 1 for n in range(7, 11)), 'multiplexers are off')
        address = self.get(GPIOE + 0x14) >> 7 & 7
        for n, adc in enumerate(ADCS):
            control = self.get(adc + 8)
            need(control & 1 and control >> 28 & 3 == 1 and control >> 24 & 15 == 7, 'ADC does not follow TIM8')
            need(control >> 8 & 3 == 3 and self.get(adc + 4) >> 8 & 1, 'ADC without DMA or scan')
            ranks = (self.get(adc + 0x2C) >> 20 & 15) + 1
            adc_hz = self.apb2_hz() / (2 * (self.get(ADC_COMMON + 4) >> 16 & 3) + 2)
            need(adc_hz <= 36e6, 'ADC clock')
            elapsed, stream = 0.0, (4, 2, 0)[n]
            need(self.get(DMA2 + 0x10 + stream * 0x18 + 8) == adc + 0x4C, 'samples come from the ADC')
            for rank in range(ranks):
                channel = self.get(adc + 0x34 - rank // 6 * 4) >> rank % 6 * 5 & 31
                smpr = self.get(adc + (0x10 if channel < 10 else 0x0C)) >> channel % 10 * 3 & 7
                # The multiplexer needs a moment to show the next sensor.
                value = self._convert(channel, address if elapsed > 1.5e-6 else None)
                elapsed += ([3, 15, 28, 56, 84, 112, 144, 480][smpr] + 12) / adc_hz
                if not self.get(adc) >> 5 & 1:
                    self._transfer(stream, n, value)
            need(elapsed < step_s, 'the ADCs are too slow')
        return True

    def set(self, key, level):
        """What the sensor of a key gives, 0 to 4095."""
        self.level[key], self.known = level, None

    def heat(self, adc):
        """What both thermistors give."""
        self.ntc, self.known = {'PA0': adc, 'PA1': adc}, None

    def overrun(self):
        """The ADC has lost a sample and stops asking the DMA, as it does then."""
        self.regs[ADCS[1]] = self.get(ADCS[1]) | 1 << 5
        self.known = None

    def _scan_frame(self):
        if self.get(SYST) & 3 == 3:
            # The boot loader has no scan, but counts the same time.
            need((self.get(SYST + 4) + 1) * 8000 == self.core_hz(), 'time does not pass at 8 kHz')
            self.pending.add(SYSTICK)
            self.fed = self.frame
            return
        if self.known is None:
            # Every step with all its checks.
            self.carried = {0: b'', 2: b'', 4: b''}
            running = [self.scan_step() for _ in range(8)]
            self.known, self.carried = self.carried if all(running) else None, None
            return
        # The same again: only what has to be different.
        for stream, samples in self.known.items():
            st, size = DMA2 + 0x10 + stream * 0x18, len(samples)
            first = self.get(st + 4) == self.get(st + 0x1000)
            self.uc.mem_write(self.get(st + 12) + (0 if first else size), samples)
            self.regs[st + 4] = size // 2 if first else size
            flags = (0x10 if first else 0x20) << [0, 6, 16, 22][stream % 4]
            self.regs[DMA2 + stream // 4 * 4] = self.get(DMA2 + stream // 4 * 4) | flags
        self.pending.add(DMA2_IRQ[4])

    def frames(self, count, idle=600):
        """`count` complete scans, with `idle` instructions left for the main loop."""
        for _ in range(count):
            self._scan_frame()
            self.frame += 1
            self.run(idle)
            need(self.frame - self.fed < 8 * 8000, 'the watchdog bites')
            if self.restarted:
                return

    # LEDs

    def _leds(self, st):
        cr, count, at = self.get(st), self.get(st + 4), self.get(st + 12)
        need(cr >> 25 & 7 == 6 and self.get(st + 8) == TIM1 + 0x4C, 'LED data goes to TIM1')
        need(self.get(TIM1 + 0x48) == 2 << 8 | 13, 'three registers from CCR1 on')
        need(self.get(TIM1) & 1 and self.get(TIM1 + 0x44) >> 15 & 1, 'TIM1 has no output')
        need(all(self.function(p) == 1 for p in ('PA8', 'PA9', 'PA10')), 'LED pins')
        need(self.get(TIM1 + 0x18) & 0x7878 == 0x6868 and self.get(TIM1 + 0x1C) & 0x78 == 0x68, 'PWM with preload')
        tick = 1e9 / self.core_hz()
        need(abs((self.get(TIM1 + 0x2C) + 1) * tick - 1250) < 1, '800 kHz')
        lines = set(range(at & ~31, at + count * 2, 32))
        need(lines <= self.cleaned, 'LED data is still in the cache')
        self.cleaned.clear()
        slots = struct.unpack(f'<{count}H', self.uc.mem_read(at, count * 2))
        chains = []
        for chain in range(3):
            pulses = slots[chain::3]
            bits = []
            for n, width in enumerate(pulses):
                if width == 0:
                    need(not any(pulses[n:]) and (len(pulses) - n) * 1.25 >= 80, 'no pause after the LED data')
                    break
                ns = width * tick
                need(150 <= ns <= 450 or 450 < ns <= 750, 'pulse width')
                bits.append(ns > 450)
            need(len(bits) % 24 == 0, 'half an LED')
            value = [sum(b << 7 - i for i, b in enumerate(bits[k:k + 8])) for k in range(0, len(bits), 8)]
            chains.append([(value[k + 1], value[k], value[k + 2]) for k in range(0, len(value), 3)])
        for chain, supply in zip(chains, ('PE0', 'PE0', 'PE1')):
            need(not chain or self.pin(supply), 'data for LEDs without power')
        self.pictures.append(chains)
        # Done at once, as far as the firmware can tell.
        self.regs[st] = cr & ~1
        self.regs[DMA2 + 4] = self.get(DMA2 + 4) | 0x20 << 6


class Usb:
    """The Synopsys core as a device, with the computer at the other end."""

    SETUP, SETUP_DONE, OUT, OUT_DONE = 6, 4, 2, 3

    def __init__(self, board):
        self.board = board
        self.r = {}
        self.received, self.words = [], []
        self.sent = {}
        self.events = 0
        self.wakeups = 0

    def _phy(self):
        b = self.board
        fine = b.get(RCC + 0x30) >> 29 & 3 == 3 and b.get(RCC + 0x44) >> 31 & 1
        fine = fine and b.get(PHYC) == 0b1011 and b.get(PHYC + 0x18) >> 2 & 1 and b.get(PHYC + 0x0C) & 0xF13 == 0xF13
        return fine and not self.board.get(OTG + 0x0C) & 0x50 and self.board.get(OTG + 0x38) >> 23 & 1

    def load(self, at):
        value = self.board.get(OTG + at)
        if at == 0x10:
            return (1 << 31 if self._phy() else 0) | value & ~0x31
        if at == 0x14:
            return self.events | bool(self.received) << 4 | self._ins() << 18 | self._outs() << 19
        if at == 0x20:
            kind, ep, data = self.received.pop(0)
            self.words = [data[i:i + 4].ljust(4, b'\0') for i in range(0, len(data), 4)]
            if kind == self.SETUP_DONE:
                self.r[0xB08 + ep * 32] = self.r.get(0xB08 + ep * 32, 0) | 8
            if kind == self.OUT_DONE:
                self.r[0xB08 + ep * 32] = self.r.get(0xB08 + ep * 32, 0) | 1
            return ep | len(data) << 4 | kind << 17
        if 0x1000 <= at < 0x2000:
            need(self.words, 'empty receive FIFO')
            return int.from_bytes(self.words.pop(0), 'little')
        if at == 0x818:
            return self._mask(0x908, 0x810) | self._mask(0xB08, 0x814) << 16
        if at == 0x808:
            return 0  # high speed
        if 0x900 <= at < 0xD00 and at % 32 == 8:
            return self.r.get(at, 0)
        if 0x900 <= at < 0xB00 and at % 32 == 0x18:
            return 512
        return value

    def _mask(self, first, mask):
        on = self.board.get(OTG + mask)
        return sum(1 << n for n in range(9) if self.r.get(first + n * 32, 0) & on)

    def _ins(self):
        return self._mask(0x908, 0x810) & self.board.get(OTG + 0x81C) != 0

    def _outs(self):
        return self._mask(0xB08, 0x814) & self.board.get(OTG + 0x81C) >> 16 != 0

    def store(self, at, value, old):
        regs = self.board.regs
        if at == 0x14:
            self.events &= ~value
        elif at == 0x10 and value & 1:
            need(self._phy(), 'the core is reset without a clock from the PHY')
        elif 0x900 <= at < 0xD00 and at % 32 == 8:
            self.r[at] = self.r.get(at, 0) & ~value
        elif 0x900 <= at < 0xD00 and at % 32 == 0:
            if value >> 30 & 1:
                self.r[at + 8] = self.r.get(at + 8, 0) | 2
                value &= ~(1 << 31)
                self.sent.pop((at - 0x900) // 32, None)
            if old >> 31 & 1 and not value >> 30 & 1:
                value |= old & 1 << 31  # only the core ends a transfer
            regs[OTG + at] = value & ~(0x7C << 24) if value >> 30 & 1 == 0 else value & ~(3 << 30)
            if at < 0xB00 and value >> 31 and (at - 0x900) // 32 not in self.sent:
                self.sent[(at - 0x900) // 32] = b''
        elif 0x1000 <= at < 0xA000 + 0x1000:
            ep = at // 0x1000 - 1
            self.sent[ep] = self.sent.get(ep, b'') + struct.pack('<I', value)
        elif at == 0x804 and value & 1:
            self.wakeups += not old & 1

    def interrupt(self):
        status, b = self.load(0x14), self.board
        return b.get(OTG + 8) & 1 and status & b.get(OTG + 0x18)

    def connected(self):
        return not self.board.get(OTG + 0x804) & 2 and self.board.get(OTG + 0x18)

    # The computer

    def event(self, bit):
        self.events |= 1 << bit
        self.board.frames(3)

    def bus_reset(self):
        self.event(12)
        self.event(13)

    def _in(self, ep):
        """One IN token: a packet, or `None` for NAK."""
        control = self.board.get(OTG + 0x900 + ep * 32)
        size = self.board.get(OTG + 0x910 + ep * 32)
        want, data = size & 0x7FFFF, self.sent.get(ep)
        if not control >> 31 & 1 or data is None or len(data) < want:
            return None
        packet = control & 0x7FF if ep else 64
        first, rest = data[:min(want, packet)], data[min(want, packet):]
        self.board.regs[OTG + 0x910 + ep * 32] = size - len(first)
        if want > packet:
            self.sent[ep] = rest
        else:
            del self.sent[ep]
            self.board.regs[OTG + 0x900 + ep * 32] = control & ~(1 << 31)
            self.r[0x908 + ep * 32] = self.r.get(0x908 + ep * 32, 0) | 1
        return first

    def read(self, ep, patience=80):
        """Poll an endpoint every microframe until something comes."""
        for _ in range(patience):
            packet = self._in(ep)
            self.board.frames(1)
            if packet is not None:
                return packet
        return None

    def write(self, ep, data, patience=80):
        for _ in range(patience):
            at = OTG + 0xB00 + ep * 32
            if self.board.get(at) >> 31 & 1:
                self.board.regs[at] = self.board.get(at) & ~(1 << 31)
                self.received += [(self.OUT, ep, bytes(data)), (self.OUT_DONE, ep, b'')]
                self.board.frames(1)
                return True
            self.board.frames(1)
        raise Broken(f'endpoint {ep} takes nothing')

    def control(self, kind, request, value=0, index=0, data=0):
        """A control transfer. `data` is a length to read or bytes to write.
        Returns `None` if the keyboard refuses."""
        length = data if isinstance(data, int) else len(data)
        self.board.regs[OTG + 0x900] = self.board.get(OTG + 0x900) & ~(1 << 21)
        self.board.regs[OTG + 0xB00] = self.board.get(OTG + 0xB00) & ~(1 << 21)
        packet = struct.pack('<BBHHH', kind, request, value, index, length)
        self.received += [(self.SETUP, 0, packet), (self.SETUP_DONE, 0, b'')]
        answer = b''
        for _ in range(200):
            self.board.frames(1)
            if self.board.get(OTG + 0x900) >> 21 & 1:
                return None
            if self.board.restarted:
                return None
            if not isinstance(data, int) and data:
                self.write(0, data[:64])
                data = data[64:]
                continue
            packet = self._in(0)
            if packet is None:
                continue
            answer += packet
            if kind & 0x80 and (len(packet) < 64 or len(answer) == length):
                self.write(0, b'')
                return answer
            if not kind & 0x80:
                self.board.frames(1)
                return answer
        raise Broken('no answer on the control endpoint')

    def enumerate(self):
        """What a computer does with a new device. Returns the descriptors."""
        for _ in range(1000):
            self.board.frames(1)
            if self.connected():
                break
        else:
            raise Broken('the keyboard does not show up')
        self.bus_reset()
        device = self.control(0x80, 6, 0x100, 0, 18)
        need(self.control(0, 5, 9) is not None, 'no address')
        need(self.board.get(OTG + 0x800) >> 4 & 0x7F == 9, 'address is not used')
        total = struct.unpack('<H', self.control(0x80, 6, 0x200, 0, 9)[2:4])[0]
        config = self.control(0x80, 6, 0x200, 0, total)
        need(self.control(0, 9, config[5]) is not None, 'no configuration')
        return device, config
