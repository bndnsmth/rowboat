"""Rebuild the checked-in, app-private faces. Requires fonttools==4.69.1.

Run with a directory containing Inter-4.1.zip from
https://github.com/rsms/inter/releases/tag/v4.1 and the two variable TTFs from
https://github.com/JetBrains/JetBrainsMono/tree/v2.304/fonts/variable .
The OFL notices in assets/fonts accompany both modified families.
"""

from hashlib import sha256
from io import BytesIO
from pathlib import Path
import sys
from zipfile import ZipFile

from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont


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
    directory = Path(__file__).resolve().parents[1] / "crates/rowboat/assets/fonts"
    font.save(directory / (postscript + ".ttf"))


# Compensate for GPUI's edge contrast at small text sizes.
with ZipFile(source("Inter-4.1.zip", "9883fdd4a49d4fb66bd8177ba6625ef9a64aa45899767dde3d36aa425756b11e")) as archive:
    for style, weight in [("Regular", 365), ("Medium", 455), ("SemiBold", 555)]:
        face(BytesIO(archive.read("InterVariable.ttf")), "Rowboat Sans", style, weight)

face(source("JetBrainsMono[wght].ttf", "662a196d58f1183bf2d77428b6d5283fe3f45161ab021bea4036bc98e5cac016"),
     "Rowboat Mono", "Regular", 340)
face(source("JetBrainsMono-Italic[wght].ttf", "f115aaa12113718c02ce72864fe6823b87241bc23d3e44cf1220155f861063f2"),
     "Rowboat Mono", "Italic", 340)
