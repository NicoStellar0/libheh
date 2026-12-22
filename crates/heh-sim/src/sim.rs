use heh_core::{Event, Magnet};
use heh_keyboard::storage::{self, Fault, Flash};
use heh_keyboard::{heh87, Keyboard};
use heh_protocol::*;
use std::cell::RefCell;

pub const SIM_MAGNET: Magnet = heh87::MAGNET;
const SWITCH_TRAVEL_UM: u16 = 4000;

const KEYS: usize = heh87::KEYS;
/// How much of its swing a magnet adds to the sensor 1u away. A made-up but
/// plausible value; it falls with the cube of the distance.
const CROSSTALK: f64 = 0.0012;
/// Unread events are dropped beyond this many.
const EVENTS_MAX: usize = 256;

/// How one simulated sensor differs from the ideal one.
#[derive(Clone, Copy)]
struct Sensor {
    rest: f64,
    span: f64,
    noise: f64,
}

/// A flash chip in memory. Like the real one it can only clear bits.
struct Chip(Vec<u8>);

impl Flash for Chip {
    fn read(&mut self, at: u32, out: &mut [u8]) -> Result<(), Fault> {
        out.copy_from_slice(&self.0[at as usize..][..out.len()]);
        Ok(())
    }
    fn erase(&mut self, at: u32) -> Result<(), Fault> {
        self.0[at as usize..][..storage::SECTOR as usize].fill(0xFF);
        Ok(())
    }
    fn program(&mut self, at: u32, data: &[u8]) -> Result<(), Fault> {
        self.0[at as usize..].iter_mut().zip(data).for_each(|(old, new)| *old &= new);
        Ok(())
    }
}

/// The logic of the real firmware, fed by simulated magnets, noise and heat.
pub struct VirtualBoard {
    keyboard: Box<RefCell<Keyboard<KEYS, { heh87::GLOW }>>>,
    chip: Chip,
    sensors: Vec<Sensor>,
    raw: [u16; KEYS],
    /// Finger target and actual position, in um.
    target: Vec<f64>,
    position: Vec<f64>,
    /// Sensors close enough to feel a key's magnet, with their share of it.
    neighbours: Vec<Vec<(usize, f64)>>,
    clock_ms: u32,
    events: Vec<(u32, Event)>,
    firmware: [u8; 3],
    image: Option<ImageHeader>,
    /// What the board claims to have. Tests take things away from it.
    pub capabilities: Capabilities,
    /// Signal offset caused by heat, in 16-bit counts.
    pub heat_drift: f64,
    rng: u32,
}

impl Default for VirtualBoard {
    fn default() -> Self {
        Self::new()
    }
}

impl VirtualBoard {
    pub fn new() -> Self {
        let mut rng = 0x2545_F491;
        let sensors: Vec<Sensor> = (0..KEYS)
            .map(|_| Sensor {
                rest: 32768.0 + (random(&mut rng) - 0.5) * 1600.0,
                // Half a 12-bit range, +-8 % between keys.
                span: 26000.0 * (0.92 + random(&mut rng) * 0.16),
                noise: 6.0 + random(&mut rng) * 4.0,
            })
            .collect();
        let firmware = [0, 1, 0];
        // One scan per millisecond instead of eight keeps the page light.
        let board = heh87::board(Mcu::Simulated, firmware, 1, heh_keyboard::install::IMAGE_ROOM);
        let mut keyboard = Box::new(RefCell::new(Keyboard::new(board)));
        let k = keyboard.get_mut();
        for (i, s) in sensors.iter().enumerate() {
            let calibration = Calibration {
                rest: s.rest as u16,
                bottom: (s.rest + s.span) as u16,
                noise_x10: (s.noise * 10.0) as u16,
                curve: 0,
                rest_ok: true,
                bottom_ok: true,
            };
            let mut record = [0; Calibration::SIZE];
            calibration.write(&mut Writer::new(&mut record));
            k.write_blob(Blob::Calibration, 0, i * Calibration::SIZE, &record).expect("a key of this board");
        }
        k.start();
        Self {
            capabilities: Capabilities { scan_hz: 8000, ..k.capabilities },
            keyboard,
            chip: Chip(vec![0xFF; storage::USED as usize]),
            raw: std::array::from_fn(|k| sensors[k].rest as u16),
            sensors,
            target: vec![0.0; KEYS],
            position: vec![0.0; KEYS],
            neighbours: neighbours(),
            clock_ms: 0,
            events: Vec::new(),
            firmware,
            image: None,
            heat_drift: 0.0,
            rng,
        }
    }

    fn board(&self) -> std::cell::Ref<'_, Keyboard<KEYS, { heh87::GLOW }>> {
        self.keyboard.borrow()
    }

    /// Move a finger: 0.0 releases, 1.0 bottoms out.
    pub fn press(&mut self, key: u8, depth: f32) {
        if let Some(t) = self.target.get_mut(key as usize) {
            *t = depth.clamp(0.0, 1.0) as f64 * SWITCH_TRAVEL_UM as f64;
        }
    }

    pub fn release_all(&mut self) {
        self.target.fill(0.0);
    }

    /// What the keyboard has sent to the computer since the last call, with the
    /// board's own clock in milliseconds.
    pub fn take_events(&mut self) -> Vec<(u32, Event)> {
        std::mem::take(&mut self.events)
    }

    /// Whether the computer sees this keycode as held.
    pub fn is_down(&self, code: u16) -> bool {
        self.board().is_down(code)
    }

    pub fn active_layer(&self) -> u8 {
        self.board().active_layer()
    }

    pub fn streaming(&self) -> bool {
        self.board().streaming()
    }

    /// Advance by whole milliseconds, scanning the matrix once per millisecond.
    pub fn tick(&mut self, ms: u32) {
        for _ in 0..ms.min(250) {
            self.scan();
        }
        self.store();
    }

    fn scan(&mut self) {
        const SPEED_UM_PER_MS: f64 = 45.0;
        self.clock_ms = self.clock_ms.wrapping_add(1);
        let mut near = [0.0; KEYS];
        for k in 0..KEYS {
            let step = (self.target[k] - self.position[k]).clamp(-SPEED_UM_PER_MS, SPEED_UM_PER_MS);
            self.position[k] += step;
            if self.position[k] > 0.0 {
                let down = self.position[k] / SWITCH_TRAVEL_UM as f64;
                self.neighbours[k].iter().for_each(|(other, share)| near[*other] += down * share);
            }
        }
        let travel = SWITCH_TRAVEL_UM as f64 / 1000.0;
        let at = |z: f64| SIM_MAGNET.field(SIM_MAGNET.gap_mm + travel - z);
        let (top, bottom) = (at(0.0), at(travel));
        for k in 0..KEYS {
            let s = &self.sensors[k];
            // Most keys rest, and the field takes long to compute.
            let own = if self.position[k] > 0.0 { (at(self.position[k] / 1000.0) - top) / (bottom - top) } else { 0.0 };
            let n = own + near[k];
            let noise = (0..6).map(|_| random(&mut self.rng)).sum::<f64>() - 3.0;
            let v = s.rest + self.heat_drift + n * s.span + noise * s.noise * std::f64::consts::SQRT_2;
            self.raw[k] = v.clamp(0.0, 65535.0) as u16;
        }
        let (now, events) = (self.clock_ms, &mut self.events);
        self.keyboard.get_mut().frame(&self.raw, |e| {
            if events.len() < EVENTS_MAX {
                events.push((now, e));
            }
        });
    }

    /// The chip is never busy, so everything is stored at once.
    fn store(&mut self) {
        while storage::work(&mut self.chip, &*self.keyboard) {}
    }

    /// Repeat a request that has to wait for the flash.
    fn stored(&mut self, ask: fn(&mut Keyboard<KEYS, { heh87::GLOW }>) -> Result<(), Status>) -> Result<(), Status> {
        match ask(self.keyboard.get_mut()) {
            Err(Status::Busy) => {
                self.store();
                ask(self.keyboard.get_mut())
            }
            result => result,
        }
    }
}

fn neighbours() -> Vec<Vec<(usize, f64)>> {
    let centre = |k: usize| {
        let s = heh87::SHAPES.iter().find(|s| s.key as usize == k)?;
        Some(((s.x as f64 + s.w as f64 / 2.0) / 16.0, (s.y as f64 + s.h as f64 / 2.0) / 16.0))
    };
    let at: Vec<_> = (0..KEYS).map(centre).collect();
    let share = |a: usize, b: usize| {
        let ((ax, ay), (bx, by)) = (at[a]?, at[b]?);
        let d = (ax - bx).hypot(ay - by);
        // Closer than that are alternatives of one another, never both there.
        (a != b && (0.7..2.0).contains(&d)).then(|| (b, CROSSTALK / d.powi(3)))
    };
    (0..KEYS).map(|a| (0..KEYS).filter_map(|b| share(a, b)).collect()).collect()
}

fn random(state: &mut u32) -> f64 {
    *state ^= *state << 13;
    *state ^= *state >> 17;
    *state ^= *state << 5;
    *state as f64 / u32::MAX as f64
}

impl Device for VirtualBoard {
    fn hello(&self) -> Hello {
        Hello { firmware: self.firmware, ..self.board().hello() }
    }
    fn capabilities(&self) -> Capabilities {
        self.capabilities
    }
    fn settings(&self) -> Settings {
        self.board().settings()
    }
    fn set_settings(&mut self, s: Settings) -> Result<(), Status> {
        self.keyboard.get_mut().set_settings(s)
    }
    fn lighting(&self, zone: Zone) -> Result<Lighting, Status> {
        self.board().lighting(zone)
    }
    fn set_lighting(&mut self, zone: Zone, l: Lighting) -> Result<(), Status> {
        self.keyboard.get_mut().set_lighting(zone, l)
    }
    fn layout(&self) -> [u8; MAX_LAYOUT_GROUPS] {
        self.board().layout()
    }
    fn set_layout(&mut self, group: u8, choice: u8) -> Result<(), Status> {
        self.keyboard.get_mut().set_layout(group, choice)
    }
    fn read_blob(&self, blob: Blob, index: u8, offset: usize, out: &mut [u8]) -> Result<usize, Status> {
        self.board().read_blob(blob, index, offset, out)
    }
    fn write_blob(&mut self, blob: Blob, index: u8, offset: usize, data: &[u8]) -> Result<(), Status> {
        self.keyboard.get_mut().write_blob(blob, index, offset, data)
    }
    fn commit_fx(&mut self, slot: u8, len: u16, crc: u16) -> Result<(), Status> {
        self.keyboard.get_mut().commit_fx(slot, len, crc)
    }
    fn update_begin(&mut self, image: ImageHeader) -> Result<(), Status> {
        self.image = Some(image);
        self.keyboard.get_mut().update_begin(image)
    }
    fn update_write(&mut self, offset: u32, data: &[u8]) -> Result<(), Status> {
        let result = self.keyboard.get_mut().update_write(offset, data);
        self.store();
        result
    }
    fn update_finish(&mut self) -> Result<(), Status> {
        self.stored(|k| k.update_finish())?;
        // The real one restarts now. This one only pretends to be newer.
        self.firmware = self.image.map_or(self.firmware, |i| i.version);
        Ok(())
    }
    fn start_calibration(&mut self, phase: CalibrationPhase) -> Result<(), Status> {
        self.keyboard.get_mut().start_calibration(phase)
    }
    fn calibration_status(&self) -> CalibrationStatus {
        self.board().calibration_status()
    }
    fn analog(&self, key: u8) -> Option<Analog> {
        self.board().analog(key)
    }
    fn stream(&mut self, on: bool) -> Result<(), Status> {
        self.keyboard.get_mut().stream(on)
    }
    fn stream_frame(&mut self, zone: Zone, first: u8, rgb: &[u8]) -> Result<(), Status> {
        self.keyboard.get_mut().stream_frame(zone, first, rgb)
    }
    fn dirty(&self) -> bool {
        self.board().dirty()
    }
    fn save(&mut self) -> Result<(), Status> {
        self.stored(|k| k.save())
    }
    fn revert(&mut self) -> Result<(), Status> {
        self.keyboard.get_mut().revert()
    }
    fn factory_reset(&mut self) -> Result<(), Status> {
        self.keyboard.get_mut().factory_reset()?;
        self.store();
        Ok(())
    }
}
