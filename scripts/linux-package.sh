#!/usr/bin/env bash
# Build against Ubuntu 22.04 in a new source tree. Never mount the user home,
# an existing compiler database or application state inside the build.
set -euo pipefail
cd "$(dirname "$0")/.."
[[ $(uname -s) == Linux ]] || { echo 'Run this on Linux.' >&2; exit 1; }
engine=${ROWBOAT_CONTAINER_ENGINE:-podman}
image=${ROWBOAT_BUILDER_IMAGE:-localhost/rowboat-blood-jammy:2}
mode=${ROWBOAT_OFFLINE:-0}
case "$engine" in
  podman) identity=(--userns keep-id) ;;
  docker) identity=(--user "$(id -u):$(id -g)") ;;
  *) echo 'Expected podman or docker.' >&2; exit 2 ;;
esac
platform=()
if [[ -n ${ROWBOAT_LINUX_PLATFORM:-} ]]; then
  case "$ROWBOAT_LINUX_PLATFORM" in
    linux/arm64|linux/amd64) platform=(--platform="$ROWBOAT_LINUX_PLATFORM") ;;
    *) echo 'Expected linux/arm64 or linux/amd64.' >&2; exit 2 ;;
  esac
  : "${ROWBOAT_BLOOD:?Set ROWBOAT_BLOOD to the compiler executable for this platform}"
  : "${ROWBOAT_BUILDER_IMAGE:?Set ROWBOAT_BUILDER_IMAGE to a matching image}"
fi
compiler=${ROWBOAT_BLOOD:-}
if [[ -z $compiler ]]; then
  if command -v mise >/dev/null; then compiler=$(mise which blood); else compiler=$(command -v blood); fi
fi
test -x "$compiler"
compiler=$(dirname "$(realpath "$compiler")")
test -d "$compiler/std-store"
network=()
if [[ $mode == 1 ]]; then
  network=(--network none --pull=never)
  "$engine" image inspect "$image" >/dev/null
else
  "$engine" build "${platform[@]}" -t "$image" -f packaging/linux.Containerfile packaging
fi
stage=$(mktemp -d "${TMPDIR:-/tmp}/rowboat-release.XXXXXXXX")
trap 'rm -rf -- "$stage"' EXIT
mkdir -p "$stage/.deps" dist
# Use the same allowlist as the source archive. NUL delimiters keep path names
# literal, and compiler caches and materialized dependencies stay outside it.
python3 scripts/package-source.py --files0 | tar -cf - --null -T - |
  tar -C "$stage" -xf -
if [[ -d .deps/pkg-cache ]]; then cp -R .deps/pkg-cache "$stage/.deps/"; fi
for input in .deps/{blood-*.tar.gz,postgresql-*.tar.bz2,openssl-*.tar.gz,sqlite-amalgamation-*.zip,wgpu-*.zip}; do
  if [[ -f $input ]]; then cp "$input" "$stage/.deps/"; fi
done
# ROWBOAT_INTEL_OBJECTS is read by the shell in the build container.
# shellcheck disable=SC2016
"$engine" run --rm "${platform[@]}" "${identity[@]}" "${network[@]}" \
  -v "$compiler:/opt/blood:ro" -v "$stage:/work:rw" \
  -e HOME=/tmp -e ROWBOAT_PORTABLE_LINUX=1 -e ROWBOAT_GLIBC_MAX=2.35 -e ROWBOAT_OFFLINE="$mode" \
  -e BLOOD_JOBS="${BLOOD_JOBS:-${ROWBOAT_BUILD_JOBS:-}}" \
  -e SOURCE_DATE_EPOCH="${SOURCE_DATE_EPOCH:-0}" -e ROWBOAT_RELEASE_TAG="${ROWBOAT_RELEASE_TAG:-}" \
  -e ROWBOAT_BUILD_JOBS="${ROWBOAT_BUILD_JOBS:-8}" -e ROWBOAT_INTEL_OBJECTS="${ROWBOAT_INTEL_OBJECTS:-0}" "$image" \
  bash -ec 'bash scripts/package.sh
    bash scripts/test-package.sh dist/*.tar.gz
    if [[ $ROWBOAT_INTEL_OBJECTS == 1 ]]; then
      python3 scripts/apple-objects.py
      python3 scripts/apple-objects.py --verify
    fi'
cp "$stage"/dist/*.tar.gz{,.sha256} dist/
if [[ ${ROWBOAT_INTEL_OBJECTS:-0} == 1 ]]; then
  mkdir -p .deps/macos-x64
  cp "$stage"/.deps/macos-x64/{rowboat.o,rowboatctl.o,objects.json} .deps/macos-x64/
  python3 scripts/apple-objects.py --verify
fi
if [[ $mode != 1 ]]; then
  # Keep verified downloads local so a repeat build can run with no network.
  mkdir -p .deps
  cp -n "$stage"/.deps/*.{tar.gz,tar.bz2,zip} .deps/
  if [[ ! -e .deps/pkg-cache ]]; then cp -R "$stage/.deps/pkg-cache" .deps/; fi
fi
printf 'Released files in %s/dist:\n' "$PWD"
cat "$stage"/dist/*.sha256
