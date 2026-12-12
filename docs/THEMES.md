# Rowboat themes

## Choosing a theme

Open **Preferences → Appearance** and choose **System** (follow desktop
light/dark), **Light** or **Dark**. The menu also offers **Follow Omarchy
palette** and bundled palettes. The swatches and SQL/result sample preview
your draft. **Save changes** applies the choice immediately
across all Rowboat windows and persists it for the next launch. Selecting a draft
alone does not change the app; **Cancel** leaves the saved choice intact.

- The default (`system`) uses Rowboat Light or Dark according to the native
  desktop's reported appearance. A fixed choice (`light` or `dark`) ignores
  later desktop changes. Existing `system` preferences use the new default.
- **Follow Omarchy palette** (`omarchy`) checks the current palette
  off the UI thread approximately once per second, including replaced theme
  symlinks. The legacy Omarchy current directory is used only when the modern
  current directory is absent.
- Without a valid Omarchy palette this falls back to the default.
  Exact support depends on the desktop exposing appearance notifications; Rowboat
  follows the platform's reported/default appearance when none is configured.
- An explicit bundled selection stays selected through desktop/Omarchy changes.
  Choose a following mode again to resume live changes.
- The **Currently** line identifies the resolved palette and its source.
  Changing the draft replaces it with a preview hint.
- Preferences from earlier releases default to System. A well-formed unknown
  saved palette ID is preserved and visibly falls back to System, so opening old
  or newer settings does not discard other preferences.

This changes Rowboat only; it never writes desktop theme settings. Palette choices
are stored in Rowboat's existing private app-data preferences, not in connection
profiles. Bundled choices work without an Omarchy installation or network access.

## Typography

Open **Preferences → Appearance → Typography**. The two searchable menus choose
the interface family and the fixed-width family for SQL and grid values. Try a
different size or family in the preview, then **Save changes** to apply it.
Use **Reset** beside Typography to restore just these defaults in the draft; **Cancel**
discards the draft.

| Setting | Default |
| --- | --- |
| Interface | Inter, 13 px base size |
| SQL editor | JetBrains Mono, 15 px |
| Grid values | JetBrains Mono, 13 px |
| Minimum grid row height | 27 px |

Headings, hints and column labels have their own type scale. Rows grow when
the text needs more space. If a selected local font is missing, Rowboat keeps
its name and falls back to the bundled face. Switching palettes keeps the font
choices. The fonts are private to Rowboat; nothing is installed on the desktop.

The GUI embeds static faces derived from [Inter 4.1](https://github.com/rsms/inter/releases/tag/v4.1)
and [JetBrains Mono 2.304](https://github.com/JetBrains/JetBrainsMono/tree/v2.304).
They use app-specific family names (`Rowboat Sans`, `Rowboat Mono`) and
weights tuned for small sizes with GPUI's grayscale rendering. See
[`prepare-fonts.py`](../scripts/prepare-fonts.py) for the pinned inputs and
generation steps. The [Inter](../crates/rowboat/assets/fonts/Inter-OFL.txt)
and [JetBrains Mono](../crates/rowboat/assets/fonts/JetBrainsMono-OFL.txt)
SIL Open Font License notices ship with release packages.

## Palette inventory

Pass 21 bundles the 22 stock Omarchy color palettes captured on 2026-10-26 from
`/usr/share/omarchy/themes`. Local custom themes are excluded by user request.
`crates/rowboat/assets/themes/*.toml` contains exact copies of the color files,
13,404 bytes total. This snapshot includes only color data, without Omarchy
wallpapers, fonts, desktop configuration or executable theme hooks. Additional keys
unrelated to Rowboat rendering are ignored by the palette parser.

| Bundled ID | Source |
| --- | --- |
| `catppuccin` | Omarchy |
| `catppuccin-latte` | Omarchy |
| `ethereal` | Omarchy |
| `everforest` | Omarchy |
| `flexoki-light` | Omarchy |
| `gruvbox` | Omarchy |
| `hackerman` | Omarchy |
| `kanagawa` | Omarchy |
| `last-horizon` | Omarchy |
| `lumon` | Omarchy |
| `lupine` | Omarchy |
| `matte-black` | Omarchy |
| `miasma` | Omarchy |
| `nord` | Omarchy |
| `osaka-jade` | Omarchy |
| `retro-82` | Omarchy |
| `ristretto` | Omarchy |
| `rose-pine` | Omarchy (light palette) |
| `solitude` | Omarchy |
| `tokyo-night` | Omarchy |
| `vantablack` | Omarchy |
| `white` | Omarchy |

## Attribution

Omarchy palette source: <https://github.com/basecamp/omarchy>, MIT license,
Copyright (c) David Heinemeier Hansson. The original notice is retained in
`crates/rowboat/assets/themes/NOTICE.txt` and included in release packages.

## Verification

All 22 bundled palettes are embedded and parsed as TOML. Theme-selection
regressions live in the headless GUI suite; native light/dark and theme-change
acceptance is described in [TESTING.md](TESTING.md).
