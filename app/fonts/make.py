#!/usr/bin/env python3
"""FCQ's helper fonts for inputformat.cpp (rerun to rewrite them). FCQ Blank: one zero-width empty
glyph for all of Unicode, barely a line tall, so hidden tags take no room. FCQ Square: one-em empty
squares, 60% above the baseline so text centers on a 50 px eicon; ASCII and Latin-1, and U+FAFF, 
bbcode.rs's placeholder. 800 units make 50 px exact."""
from pathlib import Path
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib.tables._c_m_a_p import CmapSubtable

UPM = 800
CHARS = [c for c in range(0x20, 0x7F)] + [c for c in range(0xA0, 0x100)] + [0xFAFF]


def build(family, advance, ascent, descent, path, everything=False):
    names = [".notdef"] + [f"u{c:04X}" for c in CHARS]
    fb = FontBuilder(UPM, isTTF=True)
    fb.setupGlyphOrder(names)
    fb.setupCharacterMap({c: f"u{c:04X}" for c in CHARS})
    empty = TTGlyphPen(None).glyph()
    fb.setupGlyf({n: empty for n in names})
    fb.setupHorizontalMetrics({n: (advance, 0) for n in names})
    fb.setupHorizontalHeader(ascent=ascent, descent=-descent)
    fb.setupNameTable({"familyName": family, "styleName": "Regular"})
    fb.setupOS2(sTypoAscender=ascent, sTypoDescender=-descent, sTypoLineGap=0,
                usWinAscent=ascent, usWinDescent=descent, fsSelection=0x80, version=4)
    fb.setupPost()
    if everything:
        # One glyph for all of Unicode (Windows full-repertoire encoding).
        table = CmapSubtable.newSubtable(13)
        table.platformID, table.platEncID, table.language = 3, 10, 0
        table.cmap = {c: names[1] for c in range(0, 0x110000) if not 0xD800 <= c <= 0xDFFF}
        fb.font["cmap"].tables = [table]
    fb.save(path)


here = Path(__file__).parent
build("FCQ Blank", 0, 1, 0, here / "fcq-blank.ttf", everything=True)
build("FCQ Square", UPM, UPM * 6 // 10, UPM * 4 // 10, here / "fcq-square.ttf")
