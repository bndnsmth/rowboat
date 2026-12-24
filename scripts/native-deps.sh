#!/usr/bin/env bash
# Check dependencies before invoking the compiler. All staging is local.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p .deps
mode=${1:-system}
case "$mode" in system|bundled) ;; *) exit 2 ;; esac
case "$(blood --version)" in
  'blood 0.0.19 '*) ;;
  *) echo 'This checkout requires Blood 0.0.19 (see mise.toml).' >&2; exit 1 ;;
esac
case "$(uname -s)" in
  Linux)
    pkg-config --print-errors --exists xcb xkbcommon wayland-client wayland-protocols freetype2 fontconfig harfbuzz \
      atk-bridge-2.0 atk gobject-2.0 glib-2.0
    command -v wayland-scanner >/dev/null
    if [[ $mode == bundled ]]; then exec bash scripts/bundled-drivers.sh; fi
    pkg-config --print-errors --exists 'libpq >= 17' 'sqlite3 >= 3.38'
    rm -rf .deps/drivers
    mkdir -p .deps/drivers/{include,lib}
    ;;
  Darwin)
    if [[ $mode == bundled ]]; then exec bash scripts/bundled-drivers.sh; fi
    # Keg-only libpq isn't on Apple's default search path. The compiler
    # confines include_dirs and lib_dirs to the package and scrubs CPATH.
    pg=${PG_CONFIG:-}
    if [[ -z "$pg" && -x /opt/homebrew/opt/libpq/bin/pg_config ]]; then
      pg=/opt/homebrew/opt/libpq/bin/pg_config
    fi
    pg=${pg:-pg_config}
    version=$("$pg" --version)
    major=${version#PostgreSQL }
    major=${major%%.*}
    [[ "$major" =~ ^[0-9]+$ && "$major" -ge 17 ]] || {
      echo 'Install PostgreSQL libpq 17+ and set PG_CONFIG to its pg_config executable.' >&2
      exit 1
    }
    src=$("$pg" --includedir)
    lib=$("$pg" --libdir)
    rm -rf .deps/drivers
    mkdir -p .deps/drivers/{include,lib}
    cp -L "$src"/{libpq-fe,postgres_ext}.h .deps/drivers/include/
    if [[ -f "$src/pg_config_ext.h" ]]; then cp -L "$src/pg_config_ext.h" .deps/drivers/include/; fi
    cp -L "$lib/libpq.dylib" .deps/drivers/lib/
    ;;
  *) echo 'Build on Linux or macOS.' >&2; exit 1 ;;
esac
touch .deps/drivers/system
