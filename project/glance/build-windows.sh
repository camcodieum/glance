#!/usr/bin/env bash
# Cross-build glance.exe and the .msi installer from Linux (Ubuntu 24.04).
#   one-time:  rustup target add x86_64-pc-windows-gnu
#              sudo apt-get install gcc-mingw-w64-x86-64 wixl
# outputs:     dist/glance.exe (portable) and dist/Glance-<version>-x64.msi
set -euo pipefail
cd "$(dirname "$0")"

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
WXS_VERSION=$(sed -n 's/.*Version="\([0-9.]*\)".*/\1/p' wix/glance.wxs | head -1)
if [[ "$VERSION" != "$WXS_VERSION" ]]; then
  echo "Version mismatch: Cargo.toml=$VERSION wix/glance.wxs=$WXS_VERSION" >&2
  exit 1
fi

cargo build --release --target x86_64-pc-windows-gnu
mkdir -p dist
cp target/x86_64-pc-windows-gnu/release/glance.exe dist/glance.exe
wixl -a x64 -o "dist/Glance-${VERSION}-x64.msi" wix/glance.wxs
(cd dist && sha256sum glance.exe "Glance-${VERSION}-x64.msi" > SHA256SUMS.txt)
ls -la dist
