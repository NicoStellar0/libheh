//! The pretend probe on stdin/stdout, for the browser tests. Every message is a
//! kind, a length of four bytes, and that many bytes:
//!
//! - `o` sends to the probe. No answer.
//! - `i` asks for at most as many bytes as the length says. Answer: length, bytes.
//! - `f` asks for the flash of the chip. Answer: length, bytes.
//!
//! The argument is `dap`, `stlink`, or `loose` for one without a chip.

use heh_flash::sim::{FakeProbe, Kind};
use std::io::{stdin, stdout, Read, Write};

fn main() -> std::io::Result<()> {
    let kind = std::env::args().nth(1).unwrap_or_default();
    let mut probe = FakeProbe::new(if kind == "stlink" { Kind::StLink(2, 37) } else { Kind::Dap(64) });
    probe.connected = kind != "loose";
    let (mut input, mut output) = (stdin().lock(), stdout().lock());
    let mut head = [0; 5];
    while input.read_exact(&mut head).is_ok() {
        let len = u32::from_le_bytes([head[1], head[2], head[3], head[4]]) as usize;
        let answer = match head[0] {
            b'o' => {
                let mut data = vec![0; len];
                input.read_exact(&mut data)?;
                probe.send(&data);
                continue;
            }
            b'i' => probe.receive(len).unwrap_or_default(),
            _ => probe.chip.flash.clone(),
        };
        output.write_all(&(answer.len() as u32).to_le_bytes())?;
        output.write_all(&answer)?;
        output.flush()?;
    }
    Ok(())
}
