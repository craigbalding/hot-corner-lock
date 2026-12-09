#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."
target=x86_64-pc-windows-gnullvm
compiler=x86_64-w64-mingw32-clang
windres=x86_64-w64-mingw32-windres

mkdir -p target
resource="$PWD/target/app-res.o"
(cd tools && "$windres" -O coff app.rc "$resource")

export CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER
CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER="$(command -v "$compiler")"
# Cargo's unit separator encoding preserves paths with spaces.
export CARGO_ENCODED_RUSTFLAGS
printf -v CARGO_ENCODED_RUSTFLAGS '%s\x1f' \
  -C target-feature=+crt-static -C link-arg=-Wl,--no-insert-timestamp \
  -C "link-arg=$resource"
CARGO_ENCODED_RUSTFLAGS=${CARGO_ENCODED_RUSTFLAGS%$'\x1f'}
cargo build --release --locked --target "$target" --target-dir target
