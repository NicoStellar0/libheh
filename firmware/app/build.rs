use std::{env, fs, path::Path};

/// The core reaches DTCM without the cache and without waiting, and so does the
/// DMA. Nothing there is initialised at startup, so it has to come after the
/// sections that are. The last 16 bytes are for `heh87_board::note`.
const MEMORY: &str = "MEMORY {
  FLASH : ORIGIN = 0x08010000, LENGTH = 448K
  RAM : ORIGIN = 0x20010000, LENGTH = 192K
  DTCM : ORIGIN = 0x20000000, LENGTH = 64K - 16
}
SECTIONS {
  .dtcm (NOLOAD) : ALIGN(8) { *(.dtcm .dtcm.*) } > DTCM
} INSERT AFTER .uninit;";

fn main() {
    let out = env::var("OUT_DIR").unwrap();
    fs::write(Path::new(&out).join("memory.x"), MEMORY).unwrap();
    println!("cargo:rustc-link-search={out}");
    println!("cargo:rerun-if-changed=build.rs");
}
