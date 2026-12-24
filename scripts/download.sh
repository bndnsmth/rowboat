#!/usr/bin/env bash
# Verify cached inputs too. Only complete, verified files become reusable.
fetch_archive() {
  local url=$1 file=$2 expected=$3 actual temp
  temp="$file.part.$$"
  if [[ -f "$file" ]]; then
    temp=$file
  elif [[ ${ROWBOAT_OFFLINE:-0} == 1 ]]; then
    echo "Missing offline input: $file" >&2
    return 1
  else
    curl --fail --location --retry 3 --silent --show-error "$url" -o "$temp" || {
      rm -f "$temp"
      return 1
    }
  fi
  if command -v sha256sum >/dev/null; then
    actual=$(sha256sum < "$temp")
  else
    actual=$(shasum -a 256 < "$temp")
  fi
  if [[ ${actual%% *} != "$expected" ]]; then
    echo "SHA-256 mismatch for $file. Remove the damaged archive before retrying." >&2
    if [[ "$temp" != "$file" ]]; then rm -f "$temp"; fi
    return 1
  fi
  if [[ "$temp" != "$file" ]]; then mv "$temp" "$file"; fi
  echo "Verified $file"
}
