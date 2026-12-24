#!/usr/bin/env bash
# Compile and exercise the exact AppKit/Metal host used by this build.
set -euo pipefail
cd "$(dirname "$0")/.."
[[ $(uname -s) == Darwin ]] || { echo 'Requires macOS and Metal.' >&2; exit 2; }
host=pkg/ui/upstream/mac
tmp=$(mktemp -d "${TMPDIR:-/tmp}/rowboat-metal.XXXXXXXX")
trap 'rm -rf -- "$tmp"' EXIT
sources=("$host"/{smoke,shell,metal,a11y}_mac.m)
cc=(xcrun clang -std=c23 -fobjc-arc -Wall -Wextra -Werror)
# Opt in on a Mac with a WindowServer. Keep normal headless CI display-free.
if [[ ${1:-} == --appkit-wake ]]; then
  # One translation unit gives the test access to the real static callbacks.
  cat "$host/shell_mac.m" scripts/appkit-wake.m > "$tmp/wake.m"
  "${cc[@]}" -DUI_METAL_TEST -I"$host" "$tmp/wake.m" "$host"/{metal,a11y}_mac.m -o "$tmp/wake" \
    -framework Cocoa -framework Metal -framework QuartzCore -framework CoreText \
    -framework ImageIO -framework UniformTypeIdentifiers -framework Carbon \
    -framework CoreVideo -framework IOSurface
  "$tmp/wake"
  exit 0
fi
"${cc[@]}" -fsyntax-only "${sources[@]}"
"${cc[@]}" -DUI_METAL_TEST "${sources[@]}" -o "$tmp/smoke" \
  -framework Cocoa -framework Metal -framework QuartzCore -framework CoreText \
  -framework ImageIO -framework UniformTypeIdentifiers -framework Carbon \
  -framework CoreVideo -framework IOSurface
"$tmp/smoke" --glyph-atlas
"$tmp/smoke" --metal-startup
"$tmp/smoke" --headless-render "$tmp/smoke.png" --frames 180
"$tmp/smoke" --headless-render "$tmp/large.png" --large-glyphs
