use heh_protocol::{Receiver, Status};

/// Holds what arrives over USB until the flash has taken it.
const RING: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum Stage {
    #[default]
    None,
    Receiving,
    /// Everything has arrived. Waiting for the image to be read back.
    Checking,
    Ready,
    Failed(Status),
}

/// A new firmware image on its way into flash.
#[derive(Default)]
pub(crate) struct Update {
    pub stage: Stage,
    receiver: Option<Receiver>,
    ring: Ring,
    /// Bytes received and bytes already in flash.
    received: u32,
    pub stored: u32,
    /// Tells a transfer from the one before it.
    pub number: u32,
}

struct Ring([u8; RING]);
impl Default for Ring {
    fn default() -> Self {
        Self([0; RING])
    }
}

impl Update {
    pub fn begin(&mut self, receiver: Receiver) {
        let repeated = self.receiver.as_ref().is_some_and(|r| r.image() == receiver.image());
        if repeated && self.received == 0 && self.stage == Stage::Receiving {
            return;
        }
        let number = self.number.wrapping_add(1);
        (self.stage, self.receiver, self.number) = (Stage::Receiving, Some(receiver), number);
        (self.received, self.stored) = (0, 0);
    }

    pub fn receiver(&self) -> Option<&Receiver> {
        self.receiver.as_ref()
    }

    pub fn write(&mut self, offset: u32, data: &[u8]) -> Result<(), Status> {
        let receiver = self.receiver.as_mut().filter(|_| self.stage == Stage::Receiving).ok_or(match self.stage {
            Stage::Failed(why) => why,
            _ => Status::Invalid,
        })?;
        if !receiver.accept(offset, data)? {
            return Ok(());
        }
        if (self.received - self.stored) as usize + data.len() > RING {
            return Err(Status::Busy);
        }
        for (i, b) in data.iter().enumerate() {
            self.ring.0[(self.received as usize + i) % RING] = *b;
        }
        receiver.written(data);
        self.received += data.len() as u32;
        Ok(())
    }

    /// The next bytes for the flash: a whole page, or the rest at the very end.
    pub fn next(&self, page: &mut [u8]) -> usize {
        let Some(receiver) = self.receiver.as_ref().filter(|_| self.stage != Stage::None) else { return 0 };
        let waiting = (self.received - self.stored) as usize;
        let last = self.received == receiver.image().len;
        if waiting == 0 || (waiting < page.len() && !last) {
            return 0;
        }
        let n = waiting.min(page.len());
        for (i, b) in page[..n].iter_mut().enumerate() {
            *b = self.ring.0[(self.stored as usize + i) % RING];
        }
        n
    }

    pub fn finish(&mut self) -> Result<(), Status> {
        match self.stage {
            Stage::Ready => Ok(()),
            Stage::Failed(why) => Err(why),
            Stage::None => Err(Status::Invalid),
            Stage::Checking => Err(Status::Busy),
            Stage::Receiving => {
                self.receiver.as_ref().ok_or(Status::Invalid)?.complete()?;
                self.stage = Stage::Checking;
                Err(Status::Busy)
            }
        }
    }

    /// Everything is in flash and waits to be compared.
    pub fn to_check(&self) -> bool {
        self.stage == Stage::Checking && self.stored == self.received
    }
}
