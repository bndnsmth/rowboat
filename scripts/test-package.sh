#!/usr/bin/env bash
# Exercise extracted AND installed artifacts without reading any user profiles.
set -euo pipefail
[[ $# == 1 && "$1" == *.tar.gz ]] || { echo 'Usage: bash scripts/test-package.sh ARCHIVE.tar.gz' >&2; exit 2; }
archive="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
temporary="$(mktemp -d "${TMPDIR:-/tmp}/rowboat-package-test-XXXXXXXX")"
trap 'rm -rf -- "$temporary"' EXIT
tar -xzf "$archive" -C "$temporary"
package="$temporary/$(basename "$archive" .tar.gz)"
clean() {
  env -u ROWBOAT_URL -u KEEL_URL -u ROWBOAT_PASSWORD -u KEEL_PASSWORD \
    -u ROWBOAT_SSH_KNOWN_HOSTS -u KEEL_SSH_KNOWN_HOSTS \
    -u KEEL_DATA_DIR ROWBOAT_DATA_DIR="$temporary/state" "$@"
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
clean "$package/bin/rowboat" --version
clean "$package/bin/rowboatctl" --version
mcp_smoke "$package/bin/rowboatctl"
clean "$package/bin/rowboatctl" --database-file "$temporary/test.sqlite" --create query \
  --sql "CREATE TABLE portable(value TEXT); INSERT INTO portable VALUES ('portable-ok')" >/dev/null
clean "$package/bin/rowboatctl" --database-file "$temporary/test.sqlite" --read-only query \
  --sql 'SELECT value FROM portable' --format json-envelope | grep -q 'portable-ok'
# Spaces and desktop Exec metacharacters exercise the actual installer escaping.
prefix="$temporary/install space % dollar\$"
bash "$package/install.sh" --prefix "$prefix"
for notice in Inter-OFL.txt JetBrainsMono-OFL.txt; do
  cmp "$package/docs/$notice" "$prefix/share/licenses/rowboat/$notice"
  if [[ "$(uname -s)" == Darwin ]]; then
    cmp "$package/docs/$notice" "$prefix/Applications/Rowboat.app/Contents/Resources/$notice"
  fi
done
clean "$prefix/bin/rowboat" --version
mcp_smoke "$prefix/bin/rowboatctl"
clean "$prefix/bin/rowboatctl" --database-file "$temporary/test.sqlite" --read-only query \
  --sql 'SELECT value FROM portable' --format json-envelope | grep -q 'portable-ok'
if [[ "$(uname -s)" == Darwin ]]; then
  codesign --verify --strict "$prefix/Applications/Rowboat.app"
  clean "$prefix/Applications/Rowboat.app/Contents/MacOS/rowboat" --version
else
  if command -v desktop-file-validate >/dev/null; then
    desktop-file-validate "$prefix/share/applications/dev.bndnsmth.rowboat.desktop"
  fi
fi
echo 'Extracted and installed package smoke tests passed.'
