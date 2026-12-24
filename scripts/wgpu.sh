#!/usr/bin/env bash
# Pinned release used by Blood's Linux ui.WindowHost. Nothing leaves the checkout.
set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/download.sh
case "$(uname -m)" in
  x86_64) hash=95a4d90c071005a98d03eab348beaa6b07e16eb00d1dcdb9f8348f75eb97ec5a ;;
  aarch64) hash=015fcdf1dbae82e614a783cc38017e5399ae0927a889fe9b69c9b664bc61b47a ;;
  *) echo "This Blood UI build needs x86_64 or aarch64." >&2; exit 1 ;;
esac
mkdir -p .deps
zip=.deps/wgpu-v29.0.1.1-linux-$(uname -m).zip
fetch_archive "https://github.com/gfx-rs/wgpu-native/releases/download/v29.0.1.1/wgpu-linux-$(uname -m)-release.zip" "$zip" "$hash"
stage=$(mktemp -d .deps/wgpu.XXXXXXXX)
trap 'rm -rf "$stage"' EXIT
unzip -oq "$zip" 'include/*' 'lib/*.a' -d "$stage"
test -s "$stage/lib/libwgpu_native.a"
rm -rf pkg/ui/wgpu
mv "$stage" pkg/ui/wgpu
touch pkg/ui/wgpu/lib/libwgpu_native.a
