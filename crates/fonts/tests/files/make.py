"""Makes the fonts for the tests, with fontTools: `python make.py`. They are ours, and nobody would read a book in them.

"Test Block" has blocks for letters, and "Test Stair" has steps. So it's seen from afar which font a text has, and how bold it is.
"""
import os
from fontTools.designspaceLib import AxisDescriptor, DesignSpaceDocument, SourceDescriptor
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.t2CharStringPen import T2CharStringPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.varLib import build

HERE = os.path.dirname(os.path.abspath(__file__))
LETTERS = [chr(c) for c in range(0x20, 0x7F)] + list("æøåÆØÅéüß–—‘’“”…©")
EXTRA = list("ĀāĂăĄąĆćĈĉ")


def draw(pen, letter, weight, shape):
    if letter == " ":
        return
    # Bolder letters are taller in their stem and wider.
    stem = 60 + weight // 4
    top = 700 if letter.isupper() or letter in "bdfhklt0123456789" else 480
    low = -180 if letter in "gjpqy" else 0
    def box(x0, y0, x1, y1):
        pen.moveTo((x0, y0)); pen.lineTo((x0, y1)); pen.lineTo((x1, y1)); pen.lineTo((x1, y0)); pen.closePath()
    box(50, low, 50 + stem, top)
    if shape == "stair":
        box(50, 0, 480, 40 + weight // 10)
    else:
        box(330, 0, 330 + stem // 2, top)


def make(family, weight, italic=False, shape="block", letters=LETTERS, cff=False, wide=560, axis=None):
    names = [".notdef"] + [f"u{ord(c):04X}" for c in letters]
    fb = FontBuilder(1000, isTTF=not cff)
    fb.setupGlyphOrder(names)
    fb.setupCharacterMap({ord(c): f"u{ord(c):04X}" for c in letters})
    glyphs, metrics = {}, {}
    for name, letter in zip(names, [None] + letters):
        width = 280 if letter == " " else wide
        pen = T2CharStringPen(width, None) if cff else TTGlyphPen(None)
        draw(pen, letter or "x", weight, shape)
        glyphs[name] = pen.getCharString() if cff else pen.glyph()
        metrics[name] = (width, 50)
    style = {300: "Light", 400: "Regular", 500: "Medium", 700: "Bold"}[weight] + (" Italic" if italic else "")
    plain = style in ("Regular", "Bold", "Bold Italic")
    if cff:
        fb.setupCFF(family.replace(" ", "") + "-" + style.replace(" ", ""), {}, glyphs, {})
    else:
        fb.setupGlyf(glyphs)
    fb.setupHorizontalMetrics(metrics)
    fb.setupHorizontalHeader(ascent=960, descent=-240)
    names = {"familyName": family if plain else f"{family} {style}", "styleName": style if plain else "Regular",
             "psName": family.replace(" ", "") + "-" + style.replace(" ", "")}
    if not plain:
        names.update(typographicFamily=family, typographicSubfamily=style)
    fb.setupNameTable(names, mac=False)
    fb.setupOS2(usWeightClass=weight, sTypoAscender=960, sTypoDescender=-240, usWinAscent=960, usWinDescent=240,
                fsSelection=1 if italic else 64)
    if italic:
        fb.font["head"].macStyle = 2
    fb.setupPost()
    return fb.font


def save(font, name, flavor=None):
    font.flavor = flavor
    # The same bytes each time.
    font["head"].created = font["head"].modified = 3_800_000_000
    font.recalcTimestamp = False
    font.save(os.path.join(HERE, name))


save(make("Test Stair", 400, shape="stair", wide=520), "stair-400.ttf")
save(make("Test Stair", 500, shape="stair", wide=520), "stair-500.woff", "woff")
save(make("Test Block", 300), "block-300.ttf")
save(make("Test Block", 400), "block-400.woff2", "woff2")
save(make("Test Block", 400, italic=True), "block-400-italic.woff2", "woff2")
save(make("Test Block", 700), "block-700.woff2", "woff2")
save(make("Test Block", 400, letters=EXTRA + ["a"]), "block-400-more.woff2", "woff2")
save(make("Test Block", 700, cff=True), "block-700.otf")

space = DesignSpaceDocument()
space.addAxis(AxisDescriptor(tag="wght", name="Weight", minimum=300, default=400, maximum=700))
for weight in (300, 400, 700):
    source = SourceDescriptor()
    source.font = make("Test Vary", weight)
    source.familyName, source.styleName, source.location = "Test Vary", str(weight), {"Weight": weight}
    space.addSource(source)
font, _, _ = build(space)
for record in font["name"].names:
    if record.nameID in (1, 16):
        record.string = "Test Vary"
save(font, "vary.woff2", "woff2")
font.flavor = None
save(font, "vary.ttf")
