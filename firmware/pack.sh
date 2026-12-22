#!/bin/sh
# Builds the firmware and puts it where the page looks for it:
#
#   firmware/pack.sh crates/heh-web/dist/firmware
set -eu
out=$1
mkdir -p "$out"
out=$(cd "$out" && pwd)
cd "$(dirname "$0")"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml)
built=target/thumbv7em-none-eabihf/release
cargo build --release --locked
objcopy=$(find "$(rustc --print sysroot)" -name llvm-objcopy | head -n 1)
[ -n "$objcopy" ] || { echo "run: rustup component add llvm-tools" >&2; exit 1; }
"$objcopy" -O binary "$built/heh87-loader" "$out/heh87-loader.bin"
"$objcopy" -O binary "$built/heh87-firmware" "$built/firmware.bin"
cd ..
cargo run --quiet --locked -p heh-protocol --example image -- HEH87 "$version" "firmware/$built/firmware.bin" "$out/heh87.heh"
ls -l "$out"
