#!/usr/bin/env bash
# Exercise extracted AND installed artifacts without reading any user profiles.
set -euo pipefail
[[ $# == 1 && "$1" == *.tar.gz ]] || { echo 'Usage: bash scripts/test-package.sh ARCHIVE.tar.gz' >&2; exit 2; }
archive="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
scripts=$(cd "$(dirname "$0")" && pwd)
(
  cd "$(dirname "$archive")"
  name=$(basename "$archive")
  if [[ $(uname -s) == Darwin ]]; then
    shasum -a 256 "$name" | cmp - "$name.sha256"
  else
    sha256sum "$name" | cmp - "$name.sha256"
  fi
)
temporary="$(mktemp -d "${TMPDIR:-/tmp}/rowboat-package-test-XXXXXXXX")"
trap 'rm -rf -- "$temporary"' EXIT
mkdir "$temporary/home"
cd "$temporary"
tar -xzf "$archive" -C "$temporary"
package="$temporary/$(basename "$archive" .tar.gz)"
version=$(basename "$package" | sed -E 's/^rowboat-(.*)-(x86_64|aarch64)-(unknown-linux-gnu|apple-darwin)$/\1/')
clean() {
  env -i PATH="$PATH" HOME="$temporary/home" TMPDIR="$temporary" \
    ROWBOAT_DATA_DIR="$temporary/state" LANG="${LANG:-C}" "$@"
}
mcp_smoke() {
  # Exercise the distributed binary itself, without profiles, credentials or a
  # model/client account. EOF must drain these small protocol responses and exit.
  clean "$1" mcp > "$temporary/mcp-output.jsonl" <<'JSONL'
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"rowboat-package-smoke","version":"1"}}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"list_connections","arguments":{}}}
JSONL
  grep -q '"name":"list_connections"' "$temporary/mcp-output.jsonl"
  grep -q '"connection_id"' "$temporary/mcp-output.jsonl"
  grep -q '"total_visible":0' "$temporary/mcp-output.jsonl"
}
[[ $(clean "$package/bin/rowboat" --version) == "Rowboat $version" ]]
[[ $(clean "$package/bin/rowboatctl" --version) == "rowboatctl $version" ]]
mcp_smoke "$package/bin/rowboatctl"
clean "$package/bin/rowboatctl" --database-file "$temporary/test.sqlite" --create query \
  --sql "CREATE TABLE portable(value TEXT); INSERT INTO portable VALUES ('portable-ok')" >/dev/null
clean "$package/bin/rowboatctl" --database-file "$temporary/test.sqlite" --read-only query \
  --sql 'SELECT value FROM portable' --format json-envelope | grep -q 'portable-ok'
# Spaces and desktop Exec metacharacters exercise the actual installer escaping.
prefix="$temporary/install space % dollar\$"
if [[ $(uname -s) == Linux ]]; then prefix+=' \ " `'; fi
if clean bash "$package/install.sh" --prefix relative 2>/dev/null; then exit 1; fi
if clean bash "$package/install.sh" --prefix "$prefix"$'\n'bad 2>/dev/null; then exit 1; fi
clean bash "$package/install.sh" --prefix "$prefix"
clean bash "$package/install.sh" --prefix "$prefix"
test ! -e "$prefix/share/rowboat"
test ! -e "$temporary/home/.local"
test ! -e "$temporary/home/Applications"
for license in PostgreSQL.txt OpenSSL.txt blood/LICENSE sqlformat.MIT wgpu-native.MIT wayland-protocols.txt; do
  cmp "$package/docs/licenses/$license" "$prefix/share/licenses/rowboat/$license"
done
for file in README.md CONTRIBUTING.md SECURITY.md LICENSE packaging/dev.bndnsmth.rowboat.svg \
  packaging/mise.example.toml "docs/releases/v$version.md" docs/MCP.md docs/examples/shop.sql \
  docs/captures/query.png docs/captures/changes.png; do
  cmp "$package/$file" "$prefix/share/doc/rowboat/$file"
done
for file in "$package"/docs/captures/*.png; do
  cmp "$file" "$prefix/share/doc/rowboat/${file#"$package"/}"
done
for notice in Inter-OFL.txt JetBrainsMono-OFL.txt NotoEmoji-OFL.txt; do
  cmp "$package/docs/$notice" "$prefix/share/licenses/rowboat/$notice"
  if [[ "$(uname -s)" == Darwin ]]; then
    cmp "$package/docs/$notice" "$prefix/Applications/Rowboat.app/Contents/Resources/fonts/$notice"
  fi
done
for font in RowboatSans-Regular RowboatSans-Medium RowboatSans-SemiBold RowboatMono-Regular RowboatMono-Italic NotoEmoji; do
  test -s "$prefix/lib/rowboat/fonts/$font.ttf"
done
[[ $(clean "$prefix/bin/rowboat" --version) == "Rowboat $version" ]]
[[ $(clean "$prefix/bin/rowboatctl" --version) == "rowboatctl $version" ]]
mcp_smoke "$prefix/bin/rowboatctl"
clean "$prefix/bin/rowboatctl" --database-file "$temporary/test.sqlite" --read-only query \
  --sql 'SELECT value FROM portable' --format json-envelope | grep -q 'portable-ok'
clean "$prefix/bin/rowboatctl" profiles add-file "$temporary/test.sqlite" --name Fixture >/dev/null
clean python3 "$scripts/test-package-client.py" "$prefix/bin/rowboatctl" "$version"
clean "$prefix/bin/rowboatctl" --connection Fixture --read-only query-stream \
  --sql 'SELECT value FROM portable' > "$temporary/rows.jsonl"
grep -q 'portable-ok' "$temporary/rows.jsonl"
if [[ "$(uname -s)" == Darwin ]]; then
  codesign --verify --strict "$prefix/Applications/Rowboat.app"
  xcrun clang -std=c23 -Os -Wall -Wextra -Werror "$scripts/test-keychain.c" -o "$temporary/keychain"
  "$temporary/keychain"
  clean "$prefix/Applications/Rowboat.app/Contents/MacOS/rowboat" --version
  gui="$prefix/Applications/Rowboat.app/Contents/MacOS/rowboat"
  # Reject malformed private helper arguments before touching the Keychain.
  for binary in "$prefix/bin/rowboatctl" "$gui"; do
    for args in missing empty extra; do
      case $args in
        missing) set -- ;;
        empty) set -- '' ;;
        extra) set -- '' extra ;;
      esac
      status=0
      clean "$binary" --rowboat-keychain-lookup "$@" > helper.out 2> helper.err || status=$?
      [[ $status == 1 && ! -s helper.out ]]
      grep -q 'Keychain lookup failed' helper.err
    done
  done
else
  gui="$prefix/bin/rowboat"
  if command -v desktop-file-validate >/dev/null; then
    desktop-file-validate "$prefix/share/applications/dev.bndnsmth.rowboat.desktop"
  fi
  if [[ ${ROWBOAT_TEST_LAUNCHER:-0} == 1 ]]; then
    clean python3 "$scripts/test-launcher.py" "$prefix"
  fi
fi
if [[ ${ROWBOAT_TEST_STARTUP:-0} == 1 ]]; then
  # A dedicated display is supplied by the invoking test runner.
  clean env DISPLAY="${DISPLAY:-}" XAUTHORITY="${XAUTHORITY:-}" \
    WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-}" XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-$temporary/home}" \
    python3 "$scripts/test-gui-startup.py" "$gui"
fi
echo 'Extracted and installed package smoke tests passed.'
