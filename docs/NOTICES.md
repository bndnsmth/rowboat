# Third-party notices

Rowboat is distributed under the [MIT license](../LICENSE), copyright
2026 Brandon Smith. Rowboat uses the following software and data.

- [Blood](https://github.com/anomalyco/blood) 0.0.19, standard library,
  first-party packages, UI and PostgreSQL sources: copyright 2026 Anomaly,
  [MIT](licenses/blood/LICENSE). See the bundled
  [Blood notices](licenses/blood/THIRD-PARTY-NOTICES.md), including Unicode,
  Wayland xdg-shell and xdg-decoration.
- Additional generated [Wayland client protocols](licenses/wayland-protocols.txt):
  xdg-activation-v1 and text-input-unstable-v3.
- [wgpu-native](https://github.com/gfx-rs/wgpu-native) v29.0.1.1 on Linux:
  [MIT](licenses/wgpu-native.MIT), copyright 2021 The gfx-rs developers.
- The default SQL formatter follows the behavior and rules of
  [sqlformat](https://crates.io/crates/sqlformat/0.3.5) by Josh Holmer,
  [MIT](licenses/sqlformat.MIT).
- Unicode 17 IDNA, normalization and derived property data:
  [Unicode License v3](UNICODE-LICENSE.txt). The generator records input
  digests in `scripts/idna-data.py`.
- [Omarchy palettes](OMARCHY-NOTICE.txt), MIT, copyright David Heinemeier Hansson.
- The private Rowboat Sans and Rowboat Mono faces are static instances of
  Inter 4.1 and JetBrains Mono 2.304 with new family names. Their SIL Open
  Font Licenses accompany the font files (`Inter-OFL.txt` and
  `JetBrainsMono-OFL.txt`) and are copied into the distribution documentation.
- The unmodified [Noto Emoji outline font](https://github.com/google/fonts/tree/8b0a1d0f5983c89bc2b93f1b5fb55f9e252744b5/ofl/notoemoji)
  is distributed with its SIL Open Font License (`NotoEmoji-OFL.txt`).
  `scripts/prepare-fonts.py` records hashes for the font and notice.
- Bundled editions include [SQLite](https://sqlite.org/copyright.html)
  3.55.0 (public domain), [PostgreSQL](https://www.postgresql.org/about/licence/)
  libpq 18.7 (PostgreSQL License) and
  [OpenSSL](https://openssl-library.org/) 3.5.10 (Apache License 2.0).
  The distribution includes the upstream license texts in
  `docs/licenses/PostgreSQL.txt` and `docs/licenses/OpenSSL.txt`.

The desktop libraries listed by the release's `rowboat-libraries.txt` are
provided by the host. OpenSSH, Secret Service utilities, PostgreSQL command
line tools, container images and optional AI agents are installed separately.
