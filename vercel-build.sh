#!/bin/sh
# Builds the page on Vercel. The versions match .github/workflows/publish.yml.
set -eu
root=$(cd "$(dirname "$0")" && pwd)
tools=$root/target/tools
PATH=$tools:${CARGO_HOME:-$HOME/.cargo}/bin:$PATH
export PATH

case $1 in
install)
  command -v rustup >/dev/null || curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain none
  rustup toolchain install stable --profile minimal -t wasm32-unknown-unknown -t thumbv7em-none-eabihf -c llvm-tools
  mkdir -p "$tools"
  curl -sSfL https://github.com/trunk-rs/trunk/releases/download/v0.22.3/trunk-x86_64-unknown-linux-musl.tar.gz | tar -xz -C "$tools"
  ;;
build)
  cd "$root/crates/heh-web"
  export RUSTUP_TOOLCHAIN=stable
  trunk build --release
  # The page can write this onto a keyboard.
  "$root/firmware/pack.sh" dist/firmware
  ;;
esac
