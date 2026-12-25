#!/usr/bin/env bash
# Extract only the implementation of three first-party packages. The remaining
# dependencies are normal `.Blood` releases pinned by package.lock.
set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/download.sh
rev=2d107f137191b2c89b36998034017627a48fbf34
sha=aac3f00958fc688548b9e7a66cdfa21f4eee339b04891795dd5c960d8e649b3d
mkdir -p .deps
archive=.deps/blood-$rev.tar.gz
fetch_archive "https://codeload.github.com/anomalyco/blood/tar.gz/$rev" "$archive" "$sha"
stage=$(mktemp -d .deps/stage.XXXXXXXX)
trap 'rm -rf "$stage"' EXIT
tar -xzf "$archive" --strip-components=2 -C "$stage" \
  "blood-$rev/pkg/pg" "blood-$rev/pkg/ui"
mv "$stage/ui/app" "$stage/ui-app"
patch -F 0 -f -d "$stage/ui-app" -p1 < scripts/ui-app-update.patch
# Some changes build on earlier ones. Require full context on GNU and Apple patch.
for change in pointer glyphs activation accessibility ime identity clipboard vulkan instance pipelines font-startup text-metrics text-storage frame-storage glyph-storage glyph-atlas occlusion glyph-upload scene-storage input-layout titlebar; do
  patch -F 0 -f -d "$stage/ui" -p1 < "scripts/ui-$change.patch"
done
if [[ $(uname -s) == Linux ]]; then
  # A separate Wayland connection per window requires an activation token
  # from the window that received the actual keyboard or pointer event.
  xml=$(pkg-config --variable=pkgdatadir wayland-protocols)/staging/xdg-activation/xdg-activation-v1.xml
  protocol="$stage/ui/linux/third_party/xdg-activation-v1"
  wayland-scanner client-header "$xml" "$protocol-client-protocol.h"
  wayland-scanner private-code "$xml" "$protocol-protocol.c"
  # Blood already implements text-input-v3, gated on the generated header.
  xml=$(pkg-config --variable=pkgdatadir wayland-protocols)/unstable/text-input/text-input-unstable-v3.xml
  protocol="$stage/ui/linux/third_party/text-input-unstable-v3"
  wayland-scanner client-header "$xml" "$protocol-client-protocol.h"
  wayland-scanner private-code "$xml" "$protocol-protocol.c"
fi
for name in authority doc handoff render_plan tokens; do
  # The release's optional batch selectors are relative to its monorepo.
  manifest="$stage/ui/$name/package.blood"
  sed '/^    batches: \[/,/^    \]/d' "$manifest" > "$manifest.tmp"
  mv "$manifest.tmp" "$manifest"
done
for pkg in ui ui-app pg; do
  for sub in "$stage/$pkg"/*/package.blood; do
    case "$sub" in */authority/*|*/doc/*|*/handoff/*|*/render_plan/*|*/tokens/*) continue ;; esac
    if [[ -f "$sub" ]]; then rm -rf "${sub%/*}"; fi
  done
  rm "$stage/$pkg/package.blood"
  find "$stage/$pkg" \( -name '*_tests.blood' -o -name AGENTS.md \) -delete
  rm -rf "pkg/$pkg/upstream"
  mv "$stage/$pkg" "pkg/$pkg/upstream"
done
touch .deps/upstream
