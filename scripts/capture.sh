#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
dir=$(mktemp -d "${TMPDIR:-/tmp}/rowboat-capture.XXXXXXXXXX")
trap 'rm -rf -- "$dir"' EXIT
export ROWBOAT_DATA_DIR=$dir/state
unset KEEL_DATA_DIR ROWBOAT_URL KEEL_URL ROWBOAT_SSH_KNOWN_HOSTS KEEL_SSH_KNOWN_HOSTS
out=${ROWBOAT_TEST_OUT:-.deps/captures}
gui=${ROWBOAT_TEST_GUI:-bin/rowboat}
mkdir -p "$out"
"${ROWBOAT_TEST_CTL:-bin/rowboatctl}" --database-file "$dir/Shop.sqlite" --create query --file docs/examples/shop.sql --timeout 10s >/dev/null
"$gui" --headless-render "$out/query.png" --frames 16 --database-file "$dir/Shop.sqlite" --preview-sql docs/examples/orders.sql
export ROWBOAT_DATA_DIR=$dir/offline
python3 scripts/recovery-demo.py "$ROWBOAT_DATA_DIR"
"$gui" --headless-render "$out/offline.png" --frames 4 --preview-session
panels=(split parameters queries history settings light connections postgres tls ssh)
for name in "${panels[@]}"; do
    "$gui" --headless-render "$out/$name.png" --frames 4 --preview-session --preview-panel "$name"
done
for name in query offline "${panels[@]}"; do
    magick "$out/$name.png" -resize 1280x800 "$out/$name-inline.png"
done
