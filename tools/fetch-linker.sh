#!/usr/bin/env bash
set -euo pipefail

# Verified archive digest from the upstream GitHub release asset.
version=20261202
archive="llvm-mingw-${version}-ucrt-ubuntu-22.04-x86_64.tar.xz"
digest=a6e2251b0e80035795726afe6b8f5be7c095826ff28434188ce18c4b82f0802b
dir="$(realpath -m "${1:?pass an installation directory}")"
mkdir -p "$dir"
cd "$dir"
curl --fail --silent --show-error --location \
  "https://github.com/mstorsjo/llvm-mingw/releases/download/$version/$archive" -o "$archive"
printf '%s  %s\n' "$digest" "$archive" | sha256sum --check
tar -xf "$archive"
