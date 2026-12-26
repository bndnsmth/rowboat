# Distribution and builds

## Using an archive

Choose a build from [published releases](https://github.com/bndnsmth/rowboat/releases).
The examples use **0.6.3**. To run the code in this checkout,
[build from source](#source-build).

Each `rowboat-VERSION-TARGET.tar.gz` has a single matching directory and
a `.tar.gz.sha256` sidecar. Verify the sidecar against a trusted release
before running anything. For example, on Linux x86-64:

```sh
sha256sum -c rowboat-0.6.3-x86_64-unknown-linux-gnu.tar.gz.sha256
tar -xzf rowboat-0.6.3-x86_64-unknown-linux-gnu.tar.gz
cd rowboat-0.6.3-x86_64-unknown-linux-gnu
bin/rowboatctl --version
bin/rowboat --version
```

`bash install.sh` installs both commands under `~/.local/bin`, private fonts
under `~/.local/lib/rowboat/fonts`, licenses under `share/licenses/rowboat`
and documentation under `share/doc/rowboat`. Linux also gets
`share/applications/dev.bndnsmth.rowboat.desktop` and a matching scalable icon.
The macOS installer copies the app into `~/Applications`. The installer
updates files at those locations. Use `--prefix /absolute/path` for a
separate installation, including `PREFIX/Applications` on macOS. A desktop
environment generally only discovers launchers under its XDG search paths.
The install prefix does not select a profile store.

Alternatively, `mise use -g github:bndnsmth/rowboat@latest` installs both
commands. [Explicit asset selection](../packaging/mise.example.toml)
is also available. Use the archive installer for desktop integration.

To remove an installation, remove only the two installed commands, the
Rowboat-specific font, license and documentation directories, and the icon
and desktop entry or app bundle you installed. Keep the data directory and
keyring credentials unless you intend to remove your saved work.

## Verify a macOS app

For Apple Silicon, run these commands from the folder containing the archive
and checksum. For Intel, replace `aarch64` with `x86_64`.

```sh
name=rowboat-0.6.3-aarch64-apple-darwin
shasum -a 256 -c "$name.tar.gz.sha256" &&
  tar -xzf "$name.tar.gz" &&
  cd "$name" &&
  codesign --verify --deep --strict Rowboat.app
```

The app is ad hoc signed. macOS may block a downloaded copy. To build
locally, follow the source steps below and run `make package`. Opening
`Rowboat.app` in Finder uses the default Rowboat store. To try a temporary
store, follow the [SQLite sample](../README.md#try-a-small-database) from
the extracted directory.

## Platform requirements

- **Linux:** the portable build targets glibc 2.35. The CLI carries its
  database and TLS clients. The desktop needs a supported graphics driver,
  Wayland or X11, libxcb, libxkbcommon, Fontconfig, FreeType, HarfBuzz,
  GLib and the ATK/AT-SPI bridge. Install a scalable CJK font for Chinese,
  Japanese or Korean. The app includes Noto Emoji outlines for the Linux
  editor and grid. The monochrome renderer uses these private files without
  installing fonts on your system.
  See `docs/rowboat-libraries.txt` and `docs/rowboatctl-libraries.txt` in
  each archive for the builder's library and symbol checks. A physical ARM64
  desktop still needs interactive testing.
- **macOS:** Blood 0.0.19 publishes an Apple Silicon compiler. The target is
  macOS 15+, AppKit/Metal and Security.framework. The bundle keeps both
  executables inside `Rowboat.app/Contents/MacOS` with relative links in
  `bin/`. Developer ID signing, notarization and
  [interactive Keychain testing](TESTING.md#macos-and-distribution) remain open.
  Intel uses the two-stage build below because the pinned toolchain has no
  Intel macOS compiler.
- **Optional:** use `secret-tool` and an unlocked Secret Service collection
  for Linux password storage, `zenity` for the Linux file chooser, OpenSSH
  for tunnels, and a trusted installed agent for AI. PostgreSQL CLI backups
  and restores need rootless Podman and a cached compatible client image
  (default `docker.io/library/postgres:18`). Use `--image` to select a different
  cached image. The desktop also supports installed `pg_dump` and `psql`
  on direct connections. SQLite uses its online backup API.

## Source build

Use `mise install` in this directory for Blood **0.0.19**. The native UI,
app runner and PostgreSQL package sources come from the pinned Blood
revision `2d107f137191b2c89b36998034017627a48fbf34`. Run the commands
below with mise active. The build also uses Python 3, Bash, Make, Git, curl, patch,
tar, unzip, a C23-capable Clang and a native linker. The Linux
builder in `packaging/linux.Containerfile` lists the development packages
and uses Clang 23. Linux source builds need `pkg-config`, `wayland-scanner` and the
Wayland protocol XML files even if you normally run X11. For the development
drivers use libpq 17+ and SQLite 3.38+ with column metadata enabled.
On macOS install the command-line developer tools; `PG_CONFIG` can identify
a keg-only libpq `pg_config` executable.

```sh
make deps
make check test
make cli gui             # bin/rowboatctl and development bin/rowboat
make gui-release         # optimized bin/rowboat-release
```

`make deps` checks downloaded archives, materializes the pinned first-party
packages and fetches the lockfile into `.deps/pkg-cache`. The generated
native host lives under `pkg/*/upstream` and `pkg/ui/wgpu`. Do not edit
generated copies. Repeating `ROWBOAT_OFFLINE=1 make deps` uses local inputs.
The standard Blood store and compiled output live in `.blood` and `bin`.
Run one compiler/test invocation at a time per workspace.
For reproducible packaging, use a fresh source directory. Cached `.blood`
stores can affect trace identifiers. `make package-linux` creates a fresh tree.
The portable Linux package uses full LTO with `--release --opt s` on
the CLI and `--release --opt z` on the desktop. Native Apple Silicon uses
the same size levels, with full LTO on the desktop. Cross-compiled Apple
objects use `-Os` for the CLI and `-Oz` for the desktop after combining
the IR. Ordinary Linux development uses `--opt s` for both executables.

## Packaging

`make package-source` writes `rowboat-0.6.3-source.tar.gz` and a SHA-256 sidecar under
`dist/source/`. It includes the Blood packages, native host changes, tests,
fonts and guides. It excludes compiled binaries, local state, download
caches and extracted dependencies. After unpacking, use the source build
commands above.

```sh
make package-linux
ROWBOAT_OFFLINE=1 make package-linux
ROWBOAT_TEST_LAUNCHER=1 bash scripts/test-package.sh dist/rowboat-0.6.3-x86_64-unknown-linux-gnu.tar.gz
```

`make package-linux` uses rootless Podman by default. Select Docker through
`ROWBOAT_CONTAINER_ENGINE=docker` if needed. A clean Ubuntu 22.04 source
tree receives the pinned compiler and cached archives; it has no access to
the user's profile store. The first invocation can fetch missing inputs.
Offline mode requires the cached builder, packages and source archives and
disables the container network. `ROWBOAT_BUILD_JOBS` controls driver build
parallelism. The optional launcher test needs the private Sway dependencies
from [testing](TESTING.md).

`make package` builds on the current host. Use it for Apple Silicon or
host-specific Linux packages. It inherits the host's libc requirements.
`make BUNDLED=1 deps` builds static SQLite 3.55.0, libpq 18.7 and OpenSSL
3.5.10 clients; the script checks
archive digests before extracting. This needs bison, flex, Perl, bzip2 and
GNU Make 3.81+. On macOS the driver build prefers `gmake` and accepts Xcode's
GNU `make`.
`scripts/package.sh` runs checks and tests, strips both executables before
ad hoc signing on macOS, validates versions and linked libraries, and stages the
archive and digest under `dist/`. Set `ROWBOAT_RELEASE_TAG=v0.6.3` to check
the tag before packaging. Archive timestamps use `SOURCE_DATE_EPOCH`
(default zero). Normalizing tar metadata does not guarantee binary identity
across compiler versions, paths or signing environments.

Use the package's own `bin/rowboatctl` and `bin/rowboat` when validating
a release. A development CLI may use different versions of both drivers.

## Cross-architecture checks and CI

The portable Linux build selects `BLOOD_CPU=generic` and disables packed
relative relocations with `BLOOD_NO_RELR=1`. To run it under registered
binfmt/QEMU emulation, supply `ROWBOAT_LINUX_PLATFORM=linux/arm64`, the
ARM64 compiler path in `ROWBOAT_BLOOD` and a matching image tag in
`ROWBOAT_BUILDER_IMAGE`. The compiler's adjacent `std-store` is required.
For interactive smoke tests, run `scripts/test-package.sh ARCHIVE` under
Xvfb with `ROWBOAT_TEST_STARTUP=1` and software Vulkan available. The
installer uses a temporary prefix. `python3 scripts/test-mise.py ARCHIVE`
checks the mise GitHub backend against a local release fixture.

For Intel macOS, set `ROWBOAT_INTEL_OBJECTS=1` on the Linux x86-64
`make package-linux` build. `scripts/apple-objects.py` combines each
program's Blood LLVM modules with LLVM 23 before assembly and verifies the
Darwin `$INODE64` filesystem imports. Transfer `.deps/macos-x64/` to the
same source revision on an Intel Mac. Run `bash scripts/macos-intel.sh`
there. It compares the object and source hashes, builds the database clients
and native host against the Apple SDK, links, signs and packages the app.
`python3 scripts/apple-objects.py --arch arm64` provides an additional
cross-compilation check; the Apple Silicon release uses the native compiler.
Mach-O objects alone establish neither a successful SDK link nor a working
macOS application.

`.github/workflows/distribution.yml` defines native Linux x86-64/ARM64
and macOS Intel/Apple Silicon jobs. It checks installation, an isolated
startup query and mise asset selection. On a matching `v` tag, a final job
checks the four binary archives and the source archive against their digests
and uses the matching `docs/releases/vVERSION.md` to create a draft. Publishing
requires a separate review. Consult the [run for the exact revision](https://github.com/bndnsmth/rowboat/actions/workflows/distribution.yml)
before relying on its platform results.
