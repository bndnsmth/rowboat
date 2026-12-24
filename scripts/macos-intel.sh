#!/usr/bin/env bash
# Link Blood-generated Intel objects on an Intel Mac with the Apple SDK.
set -euo pipefail
cd "$(dirname "$0")/.."
[[ $(uname -s) == Darwin && $(uname -m) == x86_64 ]] || {
  echo 'The native link requires an Intel Mac with the Apple SDK.' >&2; exit 1;
}
export MACOSX_DEPLOYMENT_TARGET=15.0
export SDKROOT=${SDKROOT:-$(xcrun --sdk macosx --show-sdk-path)}
export CC=${CC:-clang}
python3 scripts/apple-objects.py --verify
bash scripts/upstream.sh
bash scripts/bundled-drivers.sh
mkdir -p bin
objects=.deps/macos-x64
host=pkg/ui/upstream/mac
common=(-target x86_64-apple-macosx15.0 -Os -std=c23 -I.deps/drivers/include "-Wl,-dead_strip")
drivers=(native/bridge.c native/keychain.c .deps/drivers/lib/libsqlite3.a .deps/drivers/lib/libpq.a -liconv)
"$CC" "${common[@]}" "$objects/rowboatctl.o" "${drivers[@]}" -o bin/rowboatctl
"$CC" "${common[@]}" "$objects/rowboat.o" "${drivers[@]}" desktop/font_families.c \
  -I"$host" -Ipkg/ui/upstream -fobjc-arc desktop/appearance_mac.m "$host"/{shell_mac,metal_mac,a11y_mac}.m \
  -framework AppKit -framework Metal -framework QuartzCore -framework CoreGraphics \
  -framework CoreText -framework ImageIO -framework UniformTypeIdentifiers -framework Carbon \
  -framework CoreVideo -framework IOSurface -framework Foundation -framework CoreFoundation -o bin/rowboat-release
bash scripts/package.sh --no-build
