"""Builds crates/winui/assets/web/winui-icons.ttf, the web build's stand-in for
Segoe Fluent Icons (which can't be redistributed).

Each glyph is a Fluent UI System Icon (MIT) placed at the codepoint of the Segoe
glyph it replaces, so controls keep their "\\u{e70d}"-style strings. Run it
after adding a glyph to the library or gallery: python scripts/web_icons.py
(needs fontTools: pip install fonttools).

Each glyph is fitted to the bounding box of the Segoe glyph it replaces, read
from the installed Segoe Fluent Icons (only the box, never the outline), so the
script runs on Windows 11.
"""

import os
import re
import sys
import urllib.request

from fontTools.fontBuilder import FontBuilder
from fontTools.pens.boundsPen import BoundsPen
from fontTools.pens.cu2quPen import Cu2QuPen
from fontTools.pens.recordingPen import RecordingPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.svgLib.path import SVGPath
from fontTools.ttLib import TTFont

# pinned so the font only changes when this script does
COMMIT = "acc9fdaa5aa29883ff9acf9b5c944c18d2eb7331"
RAW = f"https://raw.githubusercontent.com/microsoft/fluentui-system-icons/{COMMIT}/assets"
FAMILY = "gpui-kit-winui Icons"
UPM = 2048

# segoe codepoint -> (fluent icon folder, style)
GLYPHS = {
    0xE113: ("Star", "regular"),
    0xE121: ("Clock", "regular"),
    0xE15F: ("Chat", "regular"),
    0xE171: ("Important", "regular"),
    0xE173: ("Video Clip", "regular"),
    0xE174: ("Arrow Sort", "regular"),
    0xE19F: ("Thumb Like", "regular"),
    0xE1E4: ("Window", "regular"),
    0xE2B1: ("Color", "regular"),
    0xE700: ("Navigation", "regular"),
    0xE707: ("Location", "regular"),
    0xE70D: ("Chevron Down", "regular"),
    0xE70E: ("Chevron Up", "regular"),
    0xE70F: ("Edit", "regular"),
    0xE711: ("Dismiss", "regular"),
    0xE712: ("More Horizontal", "regular"),
    0xE713: ("Settings", "regular"),
    0xE715: ("Mail", "regular"),
    0xE716: ("People", "regular"),
    0xE719: ("Shopping Bag", "regular"),
    0xE71B: ("Link", "regular"),
    0xE71D: ("Apps List", "regular"),
    0xE721: ("Search", "regular"),
    0xE725: ("Send", "filled"),
    0xE72B: ("Arrow Left", "regular"),
    0xE72C: ("Arrow Clockwise", "regular"),
    0xE72D: ("Share", "regular"),
    0xE734: ("Star", "regular"),
    0xE735: ("Star", "filled"),
    0xE73A: ("Checkbox Checked", "regular"),
    0xE73E: ("Checkmark", "regular"),
    0xE743: ("Resize Small", "regular"),
    0xE74D: ("Delete", "regular"),
    0xE74E: ("Save", "regular"),
    0xE768: ("Play", "regular"),
    0xE76C: ("Chevron Right", "regular"),
    0xE770: ("Desktop", "regular"),
    0xE776: ("Accessibility", "regular"),
    0xE77B: ("Person", "regular"),
    0xE787: ("Calendar", "regular"),
    0xE790: ("Color", "regular"),
    0xE793: ("Weather Sunny", "regular"),
    0xE7B8: ("Box", "regular"),
    0xE7BE: ("Hat Graduation", "regular"),
    0xE7C3: ("Document", "regular"),
    0xE7C4: ("Window Multiple", "regular"),
    0xE80A: ("Table", "regular"),
    0xE80F: ("Home", "regular"),
    0xE822: ("Wrench", "regular"),
    0xE823: ("History", "regular"),
    0xE895: ("Arrow Sync", "regular"),
    0xE896: ("Arrow Download", "regular"),
    0xE897: ("Question", "regular"),
    0xE8A1: ("Board", "regular"),
    0xE8A2: ("Camera Add", "regular"),
    0xE8A5: ("Document", "regular"),
    0xE8A7: ("Open", "regular"),
    0xE8A9: ("Grid", "regular"),
    0xE8B1: ("Arrow Shuffle", "regular"),
    0xE8B3: ("Select All On", "regular"),
    0xE8B4: ("Arrow Rotate Clockwise", "regular"),
    0xE8BB: ("Dismiss", "regular"),
    0xE8C2: ("Arrow Reply All", "regular"),
    0xE8C8: ("Copy", "regular"),
    0xE8CA: ("Arrow Reply", "regular"),
    0xE8D2: ("Text Font", "regular"),
    0xE8DA: ("Folder Open", "regular"),
    0xE8E0: ("Thumb Dislike", "regular"),
    0xE8E1: ("Thumb Like", "regular"),
    0xE8EC: ("Tag", "regular"),
    0xE8F1: ("Library", "regular"),
    0xE8F4: ("Folder Add", "regular"),
    0xE8FB: ("Checkmark", "regular"),
    0xE8FD: ("Text Bullet List LTR", "regular"),
    0xE921: ("Subtract", "regular"),
    0xE922: ("Maximize", "regular"),
    0xE923: ("Square Multiple", "regular"),
    0xE943: ("Code", "regular"),
    0xE945: ("Flash", "regular"),
    0xE946: ("Info", "regular"),
    0xE96E: ("Chevron Down", "regular"),
    0xE972: ("Chevron Down", "regular"),
    0xE973: ("Chevron Left", "regular"),
    0xE974: ("Chevron Right", "regular"),
    0xE9AE: ("Subtract", "regular"),
    0xEA37: ("List", "regular"),
    0xEA38: ("Important", "regular"),
    0xEA3B: ("Circle", "filled"),
    0xEB3C: ("Design Ideas", "regular"),
    0xEC8F: ("Arrow Sort", "regular"),
    0xEC92: ("Calendar Clock", "regular"),
    0xED58: ("Emoji", "regular"),
    0xEDD9: ("Caret Left", "filled"),
    0xEDDA: ("Caret Right", "filled"),
    0xEDDB: ("Caret Up", "filled"),
    0xEDDC: ("Caret Down", "filled"),
    0xEC4F: ("Music Note 1", "regular"),
    0xF136: ("Circle", "filled"),
    0xEDAB: ("Arrow Sync", "regular"),
    0xEDAC: ("Alert", "regular"),
    0xEDAD: ("Text Asterisk", "regular"),
    0xEDAE: ("Dismiss", "regular"),
    0xEDB1: ("Important", "filled"),
    0xEDB3: ("Mail", "regular"),
    0xEDB4: ("Pause", "regular"),
    0xEDB5: ("Play", "regular"),
    0xF13C: ("Info", "regular"),
    0xF13D: ("Dismiss", "regular"),
    0xF13E: ("Checkmark", "regular"),
    0xF13F: ("Info", "regular"),
    0xE10F: ("Home", "regular"),
    0xE130: ("Document", "regular"),
    0xE142: ("Music Note 1", "regular"),
    0xE18A: ("Diamond", "regular"),
    0xE710: ("Add", "regular"),
    0xE894: ("Dismiss", "regular"),
    0xE8CB: ("Arrow Sort", "regular"),
    0xE8E7: ("Font Decrease", "regular"),
    0xE8E8: ("Font Increase", "regular"),
    0xE915: ("Circle", "filled"),
    0xF78D: ("Eye", "regular"),
    0xEA80: ("Lightbulb", "regular"),
    0xF0E2: ("Grid", "regular"),
    0xE10B: ("Checkmark", "regular"),
    0xE10C: ("More Horizontal", "regular"),
    0xE119: ("Mail", "regular"),
    0xE125: ("People", "regular"),
    0xE129: ("Flag", "regular"),
    0xE12B: ("Globe", "regular"),
    0xE72E: ("Lock Closed", "regular"),
    0xE76B: ("Chevron Left", "regular"),
    0xE7C1: ("Flag", "regular"),
    0xE892: ("Previous", "regular"),
    0xE893: ("Next", "regular"),
    0xE8C3: ("Mail Read", "regular"),
    0xEB4B: ("Flag Off", "regular"),
    0xE77F: ("Clipboard Paste", "regular"),
    0xE7A6: ("Arrow Redo", "regular"),
    0xE7A7: ("Arrow Undo", "regular"),
    0xE8C6: ("Cut", "regular"),
    0xE8D3: ("Text Color", "regular"),
    0xE8DB: ("Text Italic", "regular"),
    0xE8DC: ("Text Underline", "regular"),
    0xE8DD: ("Text Bold", "regular"),
    0xE8E5: ("Document Arrow Right", "regular"),
    0xE96D: ("Chevron Up", "regular"),
    0xE9D9: ("Pulse", "regular"),
    0xE0B8: ("Subtract", "regular"),
    0xE7BA: ("Warning", "regular"),
    0xF89A: ("Folder Open", "regular"),
}


def fetch_svg(folder, style):
    slug = folder.lower().replace(" ", "_")
    # the 16px set is drawn closest to Segoe's proportions; not every icon has one
    for size in (16, 20):
        url = f"{RAW}/{urllib.request.quote(folder)}/SVG/ic_fluent_{slug}_{size}_{style}.svg"
        try:
            with urllib.request.urlopen(url) as r:
                return r.read().decode(), size
        except urllib.error.HTTPError:
            continue
    sys.exit(f"no 16 or 20px {style} svg for {folder}")


# the control draws its own circle under these
BARE = {0xF13C, 0xF13F}
# an i upside down is a !
FLIPPED = {0xF13C}


def without_ring(ops):
    """The contours that aren't the icon's ring, which spans all of it."""
    contours = []
    for op in ops:
        if op[0] == "moveTo":
            contours.append([])
        contours[-1].append(op)
    widths = []
    for contour in contours:
        pen = BoundsPen(None)
        for name, args in contour:
            getattr(pen, name)(*args)
        widths.append(pen.bounds[2] - pen.bounds[0])
    return [op for contour, width in zip(contours, widths) if width < max(widths) / 2 for op in contour]


def used_codepoints(root):
    found, names = set(), set()
    for base in ("crates/winui/src", "crates/gallery/src"):
        for d, _, files in os.walk(os.path.join(root, base)):
            for f in files:
                if f.endswith(".rs"):
                    text = open(os.path.join(d, f), encoding="utf-8").read()
                    # Symbol lists every name WinUI has, drawn or not
                    if f == "icon_element.rs":
                        symbols = dict(re.findall(r"^    (\w+) = '\\u\{([0-9a-f]{4})\}'", text, re.M))
                        continue
                    names.update(re.findall(r"\bSymbol::(\w+)", text))
                    for m in re.findall(r"\\u\{([0-9a-fA-F]{4})\}", text):
                        if 0xE000 <= int(m, 16) <= 0xF8FF:
                            found.add(int(m, 16))
    return found | {int(symbols[n], 16) for n in names if n in symbols}


def main():
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    missing = sorted(used_codepoints(root) - GLYPHS.keys())
    if missing:
        sys.exit("add these to GLYPHS: " + ", ".join(f"{c:04X}" for c in missing))

    segoe = TTFont(os.path.join(os.environ.get("WINDIR", r"C:\Windows"), "Fonts", "SegoeIcons.ttf"))
    segoe_cmap, segoe_glyphs = segoe.getBestCmap(), segoe.getGlyphSet()

    def segoe_box(cp):
        pen = BoundsPen(segoe_glyphs)
        segoe_glyphs[segoe_cmap[cp]].draw(pen)
        return pen.bounds

    names, cmap, glyphs, metrics, cache = [".notdef"], {}, {}, {".notdef": (UPM, 0)}, {}
    glyphs[".notdef"] = TTGlyphPen(None).glyph()
    for cp, (folder, style) in sorted(GLYPHS.items()):
        box = segoe_box(cp)
        flipped = cp in FLIPPED
        key = (folder, style, box, flipped)
        if key not in cache:
            svg, _ = fetch_svg(folder, style)
            # svg is y-down; flip it, then fit its bounds into the segoe glyph's box, centred
            rec = RecordingPen()
            SVGPath.fromstring(svg.encode()).draw(TransformPen(rec, (-1, 0, 0, 1, 0, 0) if flipped else (1, 0, 0, -1, 0, 0)))
            if cp in BARE:
                rec.value = without_ring(rec.value)
            bp = BoundsPen(None)
            rec.replay(bp)
            x0, y0, x1, y1 = bp.bounds
            sx0, sy0, sx1, sy1 = box
            scale = min((sx1 - sx0) / (x1 - x0), (sy1 - sy0) / (y1 - y0))
            dx = (sx0 + sx1) / 2 - (x0 + x1) / 2 * scale
            dy = (sy0 + sy1) / 2 - (y0 + y1) / 2 * scale
            pen = TTGlyphPen(None)
            rec.replay(TransformPen(Cu2QuPen(pen, max_err=1.0, reverse_direction=True), (scale, 0, 0, scale, dx, dy)))
            name = f"g{len(cache)}"
            cache[key] = name
            names.append(name)
            glyphs[name] = pen.glyph()
            metrics[name] = (UPM, 0)
        cmap[cp] = cache[key]

    # gpui's web text system only takes a primary font that maps 'm'; give it an empty one
    names.append("m")
    glyphs["m"] = TTGlyphPen(None).glyph()
    metrics["m"] = (UPM, 0)
    cmap[ord("m")] = "m"

    fb = FontBuilder(UPM, isTTF=True)
    fb.setupGlyphOrder(names)
    fb.setupCharacterMap(cmap)
    fb.setupGlyf(glyphs)
    for name in names:
        g = fb.font["glyf"][name]
        g.recalcBounds(fb.font["glyf"])
        metrics[name] = (UPM, getattr(g, "xMin", 0))
    fb.setupHorizontalMetrics(metrics)
    fb.setupHorizontalHeader(ascent=UPM, descent=0)
    fb.setupNameTable({
        "familyName": FAMILY,
        "styleName": "Regular",
        # fontdb (gpui on the web) skips a face without one
        "psName": "gpui-kit-winui-Icons",
        "copyright": "Glyphs from Fluent UI System Icons, Copyright (c) 2020 Microsoft Corporation, MIT License",
    })
    fb.setupOS2(sTypoAscender=UPM, sTypoDescender=0, sTypoLineGap=0, usWinAscent=UPM, usWinDescent=0)
    fb.setupPost()
    out = os.path.join(root, "crates/winui/assets/web/winui-icons.ttf")
    os.makedirs(os.path.dirname(out), exist_ok=True)
    fb.save(out)
    print(f"{len(cmap)} codepoints, {len(cache)} glyphs -> {out}")


if __name__ == "__main__":
    main()
