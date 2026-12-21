//! The simulated keyboard on stdin/stdout, 64 bytes per report, for testing
//! other hosts against it. Time passes one millisecond per report.
//!
//! With the argument `bare` it has neither LEDs nor any optional feature.

use heh_protocol::{handle, Features, PollingRates, PACKET};
use heh_sim::VirtualBoard;
use std::io::{stdin, stdout, Read, Write};

fn main() -> std::io::Result<()> {
    let (mut input, mut output) = (stdin().lock(), stdout().lock());
    let mut board = VirtualBoard::new();
    if std::env::args().nth(1).as_deref() == Some("bare") {
        let c = &mut board.capabilities;
        (c.features, c.polling) = (Features(0), PollingRates(1));
        (c.per_key_leds, c.underglow_leds, c.effects, c.fx_slots) = (0, 0, 0, 0);
        (c.advanced_slots, c.macros, c.profiles) = (0, 0, 1);
    }
    let mut report = [0; PACKET];
    while input.read_exact(&mut report).is_ok() {
        output.write_all(&handle(&mut board, &report).packet.0)?;
        output.flush()?;
        board.tick(1);
    }
    Ok(())
}
