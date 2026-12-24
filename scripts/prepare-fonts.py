"""Rebuild the checked-in, app-private faces. Requires fonttools==4.69.1.

Run with a directory containing Inter-4.1.zip from
https://github.com/rsms/inter/releases/tag/v4.1, the two variable TTFs from
https://github.com/JetBrains/JetBrainsMono/tree/v2.304/fonts/variable and
NotoEmoji[wght].ttf and OFL.txt from
https://github.com/google/fonts/tree/8b0a1d0f5983c89bc2b93f1b5fb55f9e252744b5/ofl/notoemoji .
The OFL notices in share/rowboat/fonts accompany the private faces.
"""

from hashlib import sha256
from io import BytesIO
from pathlib import Path
import sys
from zipfile import ZipFile

from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

OUTPUT = Path(__file__).resolve().parents[1] / "share/rowboat/fonts"


def source(name, digest):
    data = (Path(sys.argv[1]) / name).read_bytes()
    if sha256(data).hexdigest() != digest:
        raise ValueError(f"Unexpected {name} version")
    return BytesIO(data)


def face(data, family, style, weight):
    # Static outlines keep the three UI weights distinct on backends that
    # don't select variable axes. Use private names so an installed, hinted
    # version of the same font can't win family resolution on another host.
    font = TTFont(data, recalcTimestamp=False)
    axes = {a.axisTag: a.defaultValue for a in font["fvar"].axes}
    instantiateVariableFont(font, dict(axes, wght=weight), inplace=True, static=True)
    # Map the optical adjustments to the conventional UI weight slots.
    font["OS/2"].usWeightClass = {"Medium": 500, "SemiBold": 600}.get(style, 400)
    postscript = family.replace(" ", "") + "-" + style
    names = font["name"]
    for name_id, value in {
        1: family,
        2: style,
        3: postscript + ";" + names.getDebugName(5),
        4: family + " " + style,
        6: postscript,
        16: family,
        17: style,
    }.items():
        names.removeNames(nameID=name_id)
        names.setName(value, name_id, 3, 1, 0x409)
    font.save(OUTPUT / (postscript + ".ttf"))


# Map the chosen optical weights to Rowboat's private family names.
with ZipFile(source("Inter-4.1.zip", "9883fdd4a49d4fb66bd8177ba6625ef9a64aa45899767dde3d36aa425756b11e")) as archive:
    for style, weight in [("Regular", 365), ("Medium", 455), ("SemiBold", 555)]:
        face(BytesIO(archive.read("InterVariable.ttf")), "Rowboat Sans", style, weight)

face(source("JetBrainsMono[wght].ttf", "662a196d58f1183bf2d77428b6d5283fe3f45161ab021bea4036bc98e5cac016"),
     "Rowboat Mono", "Regular", 340)
face(source("JetBrainsMono-Italic[wght].ttf", "f115aaa12113718c02ce72864fe6823b87241bc23d3e44cf1220155f861063f2"),
     "Rowboat Mono", "Italic", 340)

# Preserve the outline font and its shaping tables byte-for-byte.
(OUTPUT / "NotoEmoji.ttf").write_bytes(source(
    "NotoEmoji[wght].ttf", "de6c18832938afc99caf132b39d6a30a19bac7f2e812e28db2535b4608d27551").getvalue())
(OUTPUT / "NotoEmoji-OFL.txt").write_bytes(source(
    "OFL.txt", "500bb1ccf43df7bbb522112f9133a52b16e1c35e809632f5d8609b179152de5b").getvalue())
