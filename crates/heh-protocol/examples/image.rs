//! Turn a firmware binary into a file that the page can install:
//!
//!   cargo run -p heh-protocol --example image -- HEH87 1.2.0 firmware.bin firmware.heh

use heh_protocol::{update::crc32, ImageHeader, Name, Wire, Writer};
use std::{env, error::Error, fs};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    let [board, version, from, to] = args.as_slice() else {
        return Err("usage: image <board name> <1.2.3> <in.bin> <out.heh>".into());
    };
    let numbers = version.split('.').map(str::parse).collect::<Result<Vec<u8>, _>>()?;
    let version = numbers.try_into().map_err(|_| "a version has three numbers")?;
    let image = fs::read(from)?;
    let header = ImageHeader { board: Name::new(board), version, len: image.len().try_into()?, crc: crc32(&image) };
    let mut file = vec![0; ImageHeader::SIZE];
    header.write(&mut Writer::new(&mut file));
    file.extend(&image);
    fs::write(to, file)?;
    Ok(())
}
