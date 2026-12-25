#!/usr/bin/env bash
# Release binaries carry their database clients. No PostgreSQL server build,
# install step, target-machine package manager or global library changes.
set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/download.sh
mkdir -p .deps
pg=postgresql-18.7
tls=openssl-3.5.10
sqlite="sqlite-amalgamation-3550000"
fetch_archive "https://ftp.postgresql.org/pub/source/v18.7/$pg.tar.bz2" ".deps/$pg.tar.bz2" \
  441dfae4280cae3e0425e5f876f80559fb0731c140f1aae22b3e5a54d0411bfd
fetch_archive "https://github.com/openssl/openssl/releases/download/$tls/$tls.tar.gz" ".deps/$tls.tar.gz" \
  809c73022dfbda5dc7c6c6908cb838d59cbbace61c02f4e6b5cbf0b3c456ca03
fetch_archive "https://www.sqlite.org/2026/$sqlite.zip" ".deps/$sqlite.zip" \
  c3408626159420e3096ff78825648787eb92e3e1250ecbae1ea096cfeb1fd782
if [[ ${1:-} == --fetch ]]; then exit 0; fi

if [[ ${ROWBOAT_PORTABLE_LINUX:-0} == 1 ]]; then
  for tool in clang ld.lld llvm-ar llvm-ranlib; do
    if ! command -v "$tool" >/dev/null; then
      echo "Missing $tool. Rebuild the Linux package image with packaging/linux.Containerfile." >&2
      exit 1
    fi
  done
fi

jobs=${ROWBOAT_BUILD_JOBS:-8}
[[ $jobs =~ ^[1-9][0-9]*$ ]] || { echo "Expected a positive ROWBOAT_BUILD_JOBS" >&2; exit 2; }
work=$(mktemp -d "${TMPDIR:-/tmp}/rowboat-drivers.XXXXXXXX")
out=$(mktemp -d "$PWD/.deps/bundled.XXXXXXXX")
trap 'rm -rf "$work" "$out"' EXIT
mkdir "$out"/{include,lib,licenses}
tar -xjf ".deps/$pg.tar.bz2" -C "$work"
# Keep fresh-session authentication in the bundled OpenSSL provider.
patch -F 0 -f -d "$work/$pg" -p1 < scripts/libpq-openssl.patch
# Never let a libpq chunk wait for the next row on a slow network, or
# discard its already received prefix on a later server error.
patch -F 0 -f -d "$work/$pg" -p1 < scripts/libpq-rows.patch
tar -xzf ".deps/$tls.tar.gz" -C "$work"
unzip -q ".deps/$sqlite.zip" -d "$work"
install -m644 "$work/$pg/COPYRIGHT" "$out/licenses/PostgreSQL.txt"
install -m644 "$work/$tls/LICENSE.txt" "$out/licenses/OpenSSL.txt"
export CC=${CC:-clang}
export CFLAGS="-Os -fPIC -ffunction-sections -fdata-sections"
# Only the clean Linux builder guarantees a matching LLVM toolchain.
# Use Blood's target triple for the libpq and OpenSSL bitcode. SQLite
# already builds as one translation unit; keep its native archive.
if [[ ${ROWBOAT_PORTABLE_LINUX:-0} == 1 ]]; then
  CFLAGS+=" --target=$(uname -m)-unknown-linux-gnu -flto=full -fvisibility=hidden"
  export AR=llvm-ar RANLIB=llvm-ranlib LDFLAGS=-fuse-ld=lld
fi
make="make"
if [[ $(uname -s) == Darwin ]]; then
  export MACOSX_DEPLOYMENT_TARGET=15.0
  # Xcode ships GNU Make as make. Prefer a separately installed gmake
  # where available; PostgreSQL checks the minimum supported version.
  if command -v gmake >/dev/null; then make=gmake; fi
  if [[ $("$make" --version) != "GNU Make "* ]]; then
    echo 'PostgreSQL requires GNU Make 3.81 or newer.' >&2
    exit 1
  fi
fi
(
  cd "$work/$tls"
  # Default and base providers are built in. Use the platform CA directory;
  # never depend on a build-machine configuration file or module search path.
  ./Configure --prefix=/usr/local --libdir=lib --openssldir=/etc/ssl \
    no-shared no-module no-engine no-legacy no-autoload-config no-tests no-apps no-docs
  "$make" -s -j "$jobs" build_libs
)
(
  cd "$work/$pg"
  ./configure --quiet --disable-rpath --without-icu --without-readline --without-zlib \
    --with-ssl=openssl --with-includes="$work/$tls/include" --with-libraries="$work/$tls"
  "$make" -s -j "$jobs" -C src/backend generated-headers
  # libpq and libpgport can both generate this header line by line. Finish
  # it before either parallel submake can read a partially written file.
  "$make" -s -C src/port pg_config_paths.h
  "$make" -s -j "$jobs" -C src/interfaces/libpq all-static-lib
  install -m644 src/interfaces/libpq/libpq-fe.h src/include/postgres_ext.h "$out/include/"
)
(
  # PostgreSQL's *_shlib.a variants export libpq's public encoding symbols
  # and omit command-line logging and exit-on-allocation-failure helpers.
  # One archive avoids cyclic static-link ordering in the two executables.
  cd "$work"
  inputs=("$pg/src/interfaces/libpq/libpq.a" "$pg/src/common/libpgcommon_shlib.a"
    "$pg/src/port/libpgport_shlib.a" "$tls/libssl.a" "$tls/libcrypto.a")
  if [[ $(uname -s) == Darwin ]]; then
    /usr/bin/libtool -static -o libpq.a "${inputs[@]}"
  else
    {
      echo "CREATE libpq.a"
      printf 'ADDLIB %s\n' "${inputs[@]}"
      echo SAVE
      echo END
    } | "${AR:-ar}" -M
  fi
  mv libpq.a "$out/lib/"
)
(
  cd "$work/$sqlite"
  "$CC" -Os -fPIC -ffunction-sections -fdata-sections -DSQLITE_THREADSAFE=1 \
    -DSQLITE_DEFAULT_FOREIGN_KEYS=1 -DSQLITE_ENABLE_API_ARMOR -DSQLITE_ENABLE_COLUMN_METADATA \
    -DSQLITE_ENABLE_DBSTAT_VTAB -DSQLITE_ENABLE_FTS3 -DSQLITE_ENABLE_FTS3_PARENTHESIS \
    -DSQLITE_ENABLE_FTS5 -DSQLITE_ENABLE_MEMORY_MANAGEMENT -DSQLITE_ENABLE_RTREE \
    -DSQLITE_ENABLE_STAT4 -c sqlite3.c -o sqlite3.o
  ar rcs "$out/lib/libsqlite3.a" sqlite3.o
  install -m644 sqlite3.h "$out/include/"
)
printf '%s\n' "$pg" "$tls" "$sqlite" > "$out/bundled"
rm -rf .deps/drivers
mv "$out" .deps/drivers
