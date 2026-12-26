"""One cabinet for every stock cabinet of the engine (crates/haze-dsp/src/stock.rs): each has its
own size, speakers, covering, cloth and hardware. They are Haze's own designs; what a name hints at
is the size and the mood of a cabinet, not the looks of a product.

A picture is named after its cabinet, `cab-4x12-british-25.jpg`, with its silhouette next to it.
As in amps.py there are 24 px around the front and 40 px of the top above it."""

import os
import re

import bpy

from amps import DEPTH, LID, camera_over, corners, diamonds, front_light, piping, slant, speaker, tweed
from studio import *

MARGIN = 24
STEEL, BLACK = "steel", "black"


def stripes(colors, pitch):
    """Woven cloth with upright bands of colour."""
    m = weave(srgb(colors[0]), tuple(v * 0.15 for v in srgb(colors[0])), 0.03)
    sep = m.node("SeparateXYZ")
    m.t.links.new(m.coord((1 / pitch, 1, 1)), sep.inputs[0])
    at = m.math("MULTIPLY", m.math("FRACT", sep.outputs[0]), float(len(colors)))
    old = m.p.inputs["Base Color"].links[0].from_socket
    for i, c in enumerate(colors[1:], 1):
        band = m.math("COMPARE", at, i + 0.5, 0.5)
        old = m.mix(m.math("MULTIPLY", band, 0.8), old, (*srgb(c), 1))
    m.set("Base Color", old)
    return m


def checks(a, b, pitch):
    """Basket cloth in two colours."""
    m = weave(srgb(a), tuple(v * 0.12 for v in srgb(a)), 0.035)
    sep = m.node("SeparateXYZ")
    m.t.links.new(m.coord((1 / pitch, 1 / pitch, 1)), sep.inputs[0])
    odd = m.math("MODULO", m.math("ABSOLUTE", m.math("ADD", m.math("FLOOR", sep.outputs[0]), m.math("FLOOR", sep.outputs[1]))), 2.0)
    old = m.p.inputs["Base Color"].links[0].from_socket
    m.set("Base Color", m.mix(m.math("MULTIPLY", odd, 0.75), old, (*srgb(b), 1)))
    return m


def punched(color, pitch=0.13, hole=0.40):
    """Steel sheet with staggered round holes, one can see the speakers through it."""
    m = Mat("punched", srgb(color), 0.42, 0.55)
    sep = m.node("SeparateXYZ")
    m.t.links.new(m.coord((1 / pitch, 1 / (pitch * 0.866), 1)), sep.inputs[0])
    row = m.math("FLOOR", sep.outputs[1])
    shift = m.math("MULTIPLY", m.math("MODULO", m.math("ABSOLUTE", row), 2.0), 0.5)
    x = m.math("SUBTRACT", m.math("FRACT", m.math("ADD", sep.outputs[0], shift)), 0.5)
    y = m.math("MULTIPLY", m.math("SUBTRACT", m.math("FRACT", sep.outputs[1]), 0.5), 0.866)
    d = m.math("SQRT", m.math("ADD", m.math("MULTIPLY", x, x), m.math("MULTIPLY", y, y)))
    m.set("Alpha", m.math("GREATER_THAN", d, hole))
    return m


def felt(color):
    """The hard-wearing carpet of touring gear."""
    m = Mat("felt", srgb(color), 0.95, Sheen_Weight=0.4)
    n = m.noise(55, 5, 0.75)
    m.set("Base Color", m.mix(1.0, (*srgb(color), 1), m.range(n, 0.3, 0.7, 0.45, 1.35), "MULTIPLY"))
    m.set("Normal", m.bump(n, 0.9, 0.05))
    return m


def cover(spec):
    kind, *c = spec
    if kind == "tolex":
        return tolex(srgb(c[0]), 0.9, 1.25)
    if kind == "rough":
        return tolex(srgb(c[0]), 1.3, 0.75)
    if kind == "smooth":
        return paint(srgb(c[0]), 0.0, 0.38, 0.5, 0.25)
    if kind == "tweed":
        return tweed(srgb(c[0]), srgb(c[1]))
    if kind == "felt":
        return felt(c[0])
    return wood(srgb(c[0]), srgb(c[1]), 1.0, "X", 0.34, 0.45, 3.0)


def cloth(spec):
    kind, *c = spec
    dark = lambda v: tuple(x * 0.12 for x in srgb(v))
    if kind == "fine":
        return weave(srgb(c[0]), dark(c[0]), 0.025, srgb(c[1]), 0.34)
    if kind == "basket":
        return weave(srgb(c[0]), dark(c[0]), 0.055, srgb(c[1]), 0.24)
    if kind == "diamonds":
        return diamonds(c[0], c[1], c[2])
    if kind == "stripes":
        return stripes(c[:-1], c[-1])
    if kind == "checks":
        return checks(*c)
    return punched(*c)


# px of the front, speakers across and down, radius, covering, cloth, cord (colour, metal, radius),
# corners, and what makes it special:
#   slant    the upper half leans back
#   bar      a cord across the cloth, this far below its upper edge
#   split    a cord down the middle
#   ports    a panel of the covering under the cloth with this many slots
#   band     covering of a panel above the cloth
#   rim      width of the frame around the cloth
#   rails    steel bars in front of the grille
#   horn     a tweeter in the middle
#   paper    colour of the cones behind punched steel
CABS = {
    "1x6 Lo-Fi": (460, 380, 1, 1, 1.05, ("smooth", 0x6FA79A), ("basket", 0xC9B98F, 0xEFE3C0), (0xF1EADA, 0, 0.05), None, dict(rim=0.42)),
    "1x8 Practice": (500, 460, 1, 1, 1.30, ("tolex", 0x2B3440), ("fine", 0x4A5562, 0x9AA7B5), (0xC9CCD0, 1, 0.028), BLACK, dict(band=("smooth", 0x14171B))),
    "1x10 Tweed": (560, 500, 1, 1, 1.45, ("tweed", 0xB48A4A, 0x6A4318), ("basket", 0x5B2F22, 0xB98A52), None, None, dict(rim=0.50)),
    "1x12 Tweed": (640, 560, 1, 1, 1.70, ("tweed", 0xC49A58, 0x7A5222), ("stripes", 0x4A2118, 0x7A3B26, 0xA9743C, 0.12), (0x7A4A20, 0, 0.03), None, dict(rim=0.46)),
    "1x12 Black Panel": (660, 540, 1, 1, 1.66, ("tolex", 0x1A1B1D), ("fine", 0x8C9092, 0xE4E8EA), (0xC9CCD0, 1, 0.038), STEEL, dict(band=("smooth", 0x0C0D0F))),
    "1x12 British Combo": (640, 560, 1, 1, 1.66, ("tolex", 0x17171A), ("checks", 0x2A2620, 0x6E644E, 0.10), (0xD8B25A, 1, 0.036), BLACK, dict(band=("smooth", 0xB08A3C))),
    "1x12 Closed Modern": (580, 580, 1, 1, 1.72, ("rough", 0x141518), ("punched", 0x24262A), None, STEEL, dict(rim=0.30, paper=0x2B2B2D)),
    "1x12 Boutique": (620, 560, 1, 1, 1.70, ("wood", 0xA5673A, 0x4A230F), ("fine", 0xB9A57C, 0xE8DAB4), (0xE8DCC0, 0, 0.032), None, dict(rim=0.40)),
    "1x12 Ported Fusion": (600, 640, 1, 1, 1.68, ("wood", 0xC79A5E, 0x7E4E22), ("fine", 0x23201D, 0x57504A), (0x2A2623, 0, 0.03), None, dict(ports=1, rim=0.34)),
    "1x15 Vintage": (680, 660, 1, 1, 2.05, ("tolex", 0x8B7B62), ("stripes", 0x5D1F1C, 0x74302A, 0x9A6B4A, 0.16), (0xE6DCC0, 0, 0.034), None, dict(rim=0.40)),
    "2x10 Tweed": (740, 480, 2, 1, 1.38, ("tweed", 0xBE9450, 0x744A1C), ("checks", 0x6B4A2C, 0xA8824E, 0.12), None, None, dict(rim=0.52)),
    "2x10 Black Panel": (740, 470, 2, 1, 1.34, ("tolex", 0x202225), ("stripes", 0x6E7478, 0x9BA2A6, 0xC8CED2, 0.10), (0xD8DBDE, 1, 0.034), STEEL, dict(band=("smooth", 0x101113))),
    "2x12 Open Chime": (780, 520, 2, 1, 1.56, ("tolex", 0x141315), ("diamonds", 0x3B1D12, 0xB88C4E, 0.30), (0xC9A050, 1, 0.028), None, dict(bar=0.62)),
    "2x12 Silver Panel": (780, 510, 2, 1, 1.56, ("tolex", 0x232427), ("stripes", 0x7E8C96, 0xAFC0CA, 0xDDE6EA, 0.08), (0xE2E5E8, 1, 0.044), STEEL, dict(band=("brushed", 0xB9BDC1))),
    "2x12 Jazz Clean": (780, 480, 2, 1, 1.52, ("rough", 0x2D3033), ("fine", 0x33373B, 0x6C7276), (0xB9BDC1, 1, 0.03), BLACK, dict(split=True)),
    "2x12 British 25 Open": (780, 500, 2, 1, 1.54, ("tolex", 0x5A1E1C), ("checks", 0xA89468, 0xCDB98A, 0.09), (0xE6DCC0, 0, 0.036), None, dict()),
    "2x12 Closed British": (780, 530, 2, 1, 1.58, ("tolex", 0x17171A), ("fine", 0x232220, 0x6A655A), (0xE6DCC0, 0, 0.036), BLACK, dict(split=True)),
    "2x12 Citrus Closed": (790, 530, 2, 1, 1.56, ("tolex", 0xE0871A), ("basket", 0x4E3A22, 0x9C7E4E), (0xF6EEDC, 0, 0.05), BLACK, dict(rim=0.32)),
    "2x12 Slanted Boutique": (780, 560, 2, 1, 1.58, ("tolex", 0x24395A), ("fine", 0xB7A680, 0xEADFC0), (0xEFE7D2, 0, 0.034), None, dict(slant=0.20)),
    "4x10 Tweed": (660, 640, 2, 2, 1.26, ("tweed", 0xB98E4C, 0x6E4519), ("stripes", 0x3A231A, 0x5E3A28, 0x8E623A, 0.18), None, None, dict(rim=0.44)),
    "4x10 Black Panel": (680, 620, 2, 2, 1.24, ("tolex", 0x1C1D20), ("checks", 0x7D8488, 0xB4BBBF, 0.07), (0xD8DBDE, 1, 0.034), STEEL, dict(band=("smooth", 0x0C0D0F))),
    "4x10 Closed British": (640, 640, 2, 2, 1.26, ("tolex", 0x3B2A5A), ("fine", 0x2A2730, 0x6D6878), (0xE9E2F0, 0, 0.034), BLACK, dict()),
    "4x12 Chime Closed": (690, 660, 2, 2, 1.34, ("tolex", 0x1B3A3A), ("diamonds", 0x4A3420, 0xC79A5A, 0.36), (0xC9A050, 1, 0.034), None, dict(bar=1.0)),
    "4x12 British 25": (690, 670, 2, 2, 1.34, ("tolex", 0x17171A), ("checks", 0x8E7F5C, 0xB7A67C, 0.06), (0xE6DCC0, 0, 0.036), BLACK, dict(slant=0.20)),
    "4x12 British 30": (690, 670, 2, 2, 1.34, ("tolex", 0x17171A), ("basket", 0x3A3833, 0x8D8676), (0xEDE6D2, 0, 0.044), BLACK, dict()),
    "4x12 British 65": (690, 670, 2, 2, 1.34, ("tolex", 0x5E1518), ("fine", 0x191817, 0x524D45), (0xE6DCC0, 0, 0.036), BLACK, dict(slant=0.20)),
    "4x12 British 75": (690, 670, 2, 2, 1.34, ("tolex", 0xD9D6CE), ("fine", 0x17171A, 0x4B4B50), (0xF6F4EE, 0, 0.030), STEEL, dict(slant=0.20)),
    "4x12 Citrus": (720, 690, 2, 2, 1.36, ("tolex", 0xD2560F), ("basket", 0x8A7450, 0xD8C594), (0xF1EADA, 0, 0.05), BLACK, dict(rim=0.30)),
    "4x12 Vintage 60": (690, 670, 2, 2, 1.34, ("tolex", 0x1E2A22), ("basket", 0x6E6A55, 0xB0AA8C), (0xC9A050, 1, 0.034), BLACK, dict()),
    "4x12 Slanted Boutique": (700, 670, 2, 2, 1.34, ("wood", 0x7A2E22, 0x2E0E0A), ("fine", 0x2A2320, 0x7A6A58), (0xD9BD84, 1, 0.034), None, dict(slant=0.18, rim=0.34)),
    "4x12 Oversize Modern": (740, 720, 2, 2, 1.38, ("rough", 0x101113), ("fine", 0x121213, 0x36363A), None, STEEL, dict(rails=1)),
    "4x12 Metal Tight": (690, 670, 2, 2, 1.36, ("rough", 0x0E0F11), ("punched", 0x3A3E44), None, STEEL, dict(paper=0x7A1512)),
    "4x12 German Modern": (700, 660, 2, 2, 1.34, ("smooth", 0x1A1C20), ("punched", 0x8C9299, 0.11, 0.36), (0xB5121B, 0, 0.034), BLACK, dict(paper=0x1C1C1E)),
    "4x12 Open Back": (700, 640, 2, 2, 1.34, ("tolex", 0x9FA39A), ("stripes", 0x39424A, 0x59656E, 0x8C99A2, 0.14), (0xE2E5E8, 1, 0.034), None, dict()),
    "1x12 Bass Compact": (560, 560, 1, 1, 1.72, ("felt", 0x4C5057), ("punched", 0x17181A), None, BLACK, dict(rim=0.20, paper=0xB8BCC0)),
    "1x15 Bass": (640, 700, 1, 1, 2.08, ("tolex", 0x27455E), ("basket", 0x6C7A84, 0xC4CED4), (0xDCE2E6, 1, 0.044), None, dict(rim=0.36)),
    "2x10 Bass": (760, 480, 2, 1, 1.44, ("rough", 0x17191B), ("punched", 0x2A2D31), None, STEEL, dict(ports=2, paper=0xC2A24A)),
    "4x10 Bass": (680, 680, 2, 2, 1.32, ("tolex", 0x1A1D1E), ("checks", 0x3A4644, 0x6E7D79, 0.12), (0xC9CCD0, 1, 0.044), STEEL, dict()),
    "4x10 Bass Horn": (680, 700, 2, 2, 1.30, ("felt", 0x23262A), ("punched", 0x4A4F55, 0.12, 0.42), None, STEEL, dict(horn=True, paper=0x2A2A2C)),
    "8x10 Bass Vintage": (460, 800, 2, 4, 0.88, ("tolex", 0x15171A), ("fine", 0x5E6B72, 0xB9C6CC), (0xDCE2E6, 1, 0.040), None, dict(split=True)),
    "8x10 Bass Modern": (480, 800, 2, 4, 0.90, ("rough", 0x101113), ("punched", 0x6F757C, 0.10, 0.40), None, STEEL, dict(rails=2, paper=0x34506E)),
    "1x18 Bass": (740, 740, 1, 1, 2.45, ("felt", 0x15171A), ("punched", 0x202226, 0.16, 0.44), None, STEEL, dict(ports=2, paper=0x3A3A3C)),
    "1x6 Travel": (440, 440, 1, 1, 1.05, ("rough", 0x7E2A24), ("punched", 0x1C1D20), None, BLACK, dict(rim=0.34, paper=0x8C8C90)),
    "1x8 Tweed": (480, 450, 1, 1, 1.28, ("tweed", 0xD0AE70, 0x8C6430), ("fine", 0x3A2A1E, 0x8A6A48), None, None, dict(rim=0.44)),
    "1x8 Field Radio": (500, 400, 1, 1, 1.20, ("smooth", 0x5A6242), ("punched", 0x3E4430, 0.15, 0.40), None, STEEL, dict(rim=0.40, paper=0x1C1C1C)),
    "1x10 Black Panel": (560, 500, 1, 1, 1.44, ("tolex", 0x1C1D1F), ("stripes", 0x767E84, 0xAEB8BE, 0xD4DBDF, 0.09), (0xD8DBDE, 1, 0.036), STEEL, dict(band=("smooth", 0x0C0D0F))),
    "1x10 Closed Practice": (500, 500, 1, 1, 1.44, ("rough", 0x202327), ("fine", 0x15161A, 0x484C54), (0xB5121B, 0, 0.03), BLACK, dict()),
    "1x10 Lunchbox": (520, 440, 1, 1, 1.32, ("smooth", 0xC9CCD0), ("punched", 0x8A8F96, 0.12, 0.40), None, BLACK, dict(rim=0.28, paper=0x2A1E18)),
    "1x10 Delta": (600, 480, 1, 1, 1.42, ("tolex", 0x4A6E86), ("basket", 0xC9C2AE, 0xF0EADB), (0xEDE6D2, 0, 0.05), None, dict(rim=0.42)),
    "1x12 Blonde": (660, 550, 1, 1, 1.68, ("tolex", 0xD9C79A), ("basket", 0x6A2A24, 0xA8604E), (0xF0E6CC, 0, 0.036), None, dict(rim=0.34)),
    "1x12 Brown Panel": (660, 540, 1, 1, 1.66, ("tolex", 0x6B5238), ("fine", 0xA08A62, 0xD6C49A), (0xE6DCC0, 0, 0.034), None, dict(band=("smooth", 0x4A3320))),
    "1x12 Silver Panel": (660, 540, 1, 1, 1.66, ("tolex", 0x26272A), ("stripes", 0x6E8494, 0xA8C0CE, 0xE0EAF0, 0.07), (0xD8DBDE, 1, 0.036), STEEL, dict(band=("brushed", 0xC4C8CC))),
    "1x12 Chime": (620, 580, 1, 1, 1.66, ("tolex", 0x6E3A22), ("diamonds", 0x2C1A12, 0xA87E46, 0.26), (0xC9A050, 1, 0.034), None, dict(bar=0.58)),
    "1x12 Citrus": (600, 570, 1, 1, 1.68, ("tolex", 0xE8901E), ("basket", 0x6A4E2C, 0xB89662), (0xF6EEDC, 0, 0.05), BLACK, dict(rim=0.32)),
    "1x12 British 25": (600, 560, 1, 1, 1.68, ("tolex", 0x1A1A1D), ("checks", 0x94845E, 0xBCAC82, 0.07), (0xE6DCC0, 0, 0.036), BLACK, dict()),
    "1x12 British 30": (590, 590, 1, 1, 1.70, ("tolex", 0x2C1A1C), ("basket", 0x2E2B26, 0x7E7666), (0xEDE6D2, 0, 0.044), BLACK, dict()),
    "1x12 Vintage 60": (580, 600, 1, 1, 1.72, ("tolex", 0x1F2E26), ("basket", 0x7A745C, 0xBCB494), (0xC9A050, 1, 0.034), BLACK, dict()),
    "1x12 Alnico Warm": (640, 560, 1, 1, 1.70, ("wood", 0x8E5A2C, 0x3A1C0C), ("fine", 0xC8AC6A, 0xF0DEA8), (0xC9A050, 1, 0.034), None, dict(rim=0.40)),
    "1x12 Jazz Box": (580, 560, 1, 1, 1.70, ("felt", 0x33363B), ("fine", 0x1D1E21, 0x3E4147), None, BLACK, dict(rim=0.30)),
    "1x12 Metal Cube": (570, 570, 1, 1, 1.74, ("rough", 0x0F1012), ("punched", 0x5A6068, 0.12, 0.42), None, STEEL, dict(rim=0.26, paper=0x8E1B16)),
    "1x12 Front Port Lead": (600, 660, 1, 1, 1.66, ("rough", 0x1C2024), ("punched", 0x30353B), None, STEEL, dict(ports=2, paper=0x202022)),
    "1x12 Acoustic Wide": (560, 620, 1, 1, 1.62, ("wood", 0xD0A264, 0x8A5A2A), ("fine", 0x5E4A34, 0x9A8260), None, None, dict(rim=0.32, horn=True)),
    "1x12 Oval Back": (620, 580, 1, 1, 1.70, ("tolex", 0x2E4A3A), ("fine", 0xB4A47C, 0xE4D6AC), (0xE6DCC0, 0, 0.036), None, dict(rim=0.34)),
    "1x15 Blonde": (700, 680, 1, 1, 2.08, ("tolex", 0xDCCB9E), ("basket", 0x54231E, 0x96584A), (0xF0E6CC, 0, 0.036), None, dict(rim=0.38)),
    "1x15 Steel": (680, 680, 1, 1, 2.10, ("tolex", 0x2A2C30), ("fine", 0x747C84, 0xC4CCD2), (0xD8DBDE, 1, 0.036), STEEL, dict(band=("brushed", 0xB4B8BC))),
    "2x10 Brown Panel": (740, 480, 2, 1, 1.36, ("tolex", 0x705840), ("fine", 0x9A845E, 0xD0BE92), (0xE6DCC0, 0, 0.036), None, dict(band=("smooth", 0x4E3824))),
    "2x10 Surf": (750, 480, 2, 1, 1.36, ("tolex", 0x2F8A98), ("stripes", 0xDDD6C2, 0xF2EEE0, 0xC4BCA4, 0.10), (0xF6F2E6, 0, 0.036), STEEL, dict(rim=0.30)),
    "2x10 Closed Modern": (720, 470, 2, 1, 1.38, ("rough", 0x16181B), ("punched", 0x25282C), None, STEEL, dict(paper=0x3C3C40)),
    "2x10 Citrus": (740, 500, 2, 1, 1.36, ("tolex", 0xD9771A), ("basket", 0x7C6440, 0xCCB484), (0xF1EADA, 0, 0.05), BLACK, dict(rim=0.32)),
    "2x12 Tweed": (790, 530, 2, 1, 1.54, ("tweed", 0xC29652, 0x74501F), ("basket", 0x4E2A1E, 0xA0744A), None, None, dict(rim=0.44)),
    "2x12 Blonde": (800, 520, 2, 1, 1.56, ("tolex", 0xD6C496), ("basket", 0x7A3A30, 0xB87462), (0xF0E6CC, 0, 0.04), None, dict()),
    "2x12 Brown Panel": (790, 520, 2, 1, 1.56, ("tolex", 0x5E4630), ("fine", 0xAA946A, 0xDCCAA0), (0xE6DCC0, 0, 0.036), None, dict(band=("smooth", 0x3E2A1A))),
    "2x12 Black Panel": (790, 510, 2, 1, 1.56, ("tolex", 0x17181A), ("fine", 0x868C90, 0xDCE2E6), (0xD8DBDE, 1, 0.036), STEEL, dict(band=("smooth", 0x0A0B0C))),
    "2x12 British 30 Open": (780, 510, 2, 1, 1.56, ("tolex", 0x23262E), ("basket", 0x403D36, 0x969080), (0xEDE6D2, 0, 0.044), BLACK, dict()),
    "2x12 British 65": (780, 540, 2, 1, 1.58, ("tolex", 0x651A1C), ("fine", 0x1C1B1A, 0x5A554C), (0xE6DCC0, 0, 0.036), BLACK, dict()),
    "2x12 British 75": (780, 540, 2, 1, 1.58, ("tolex", 0xC9C6BE), ("fine", 0x1A1A1D, 0x505056), (0xF6F4EE, 0, 0.03), STEEL, dict()),
    "2x12 Vintage 60": (780, 550, 2, 1, 1.58, ("tolex", 0x19211C), ("basket", 0x66624E, 0xA8A284), (0xC9A050, 1, 0.034), BLACK, dict(split=True)),
    "2x12 Oversize Modern": (800, 590, 2, 1, 1.64, ("rough", 0x111214), ("fine", 0x131315, 0x3A3A3E), None, STEEL, dict(rails=1)),
    "2x12 German Modern": (780, 520, 2, 1, 1.56, ("smooth", 0x1D2024), ("punched", 0x9AA0A7, 0.11, 0.36), (0xB5121B, 0, 0.034), BLACK, dict(paper=0x222224)),
    "2x12 Vertical": (450, 800, 1, 2, 1.62, ("tolex", 0x1E2836), ("fine", 0xA89A78, 0xDED0A8), (0xE6DCC0, 0, 0.036), BLACK, dict()),
    "2x12 Boutique Wide": (800, 540, 2, 1, 1.58, ("wood", 0xB57A42, 0x5C3216), ("fine", 0xD2BE92, 0xF2E6C6), (0xE8DCC0, 0, 0.032), None, dict(rim=0.36)),
    "2x12 Chime Closed": (780, 540, 2, 1, 1.56, ("tolex", 0x20383E), ("diamonds", 0x46301E, 0xC09256, 0.32), (0xC9A050, 1, 0.034), None, dict(bar=0.62)),
    "2x12 Swamp": (780, 520, 2, 1, 1.52, ("tolex", 0x6A3430), ("basket", 0xBEB6A0, 0xE8E0CC), (0xEDE6D2, 0, 0.05), None, dict(rim=0.36)),
    "2x12 Metal Tight": (780, 520, 2, 1, 1.60, ("rough", 0x0E0F11), ("punched", 0x34383E), None, STEEL, dict(paper=0x9C2018)),
    "3x10 Tweed": (800, 470, 3, 1, 1.14, ("tweed", 0xBB9150, 0x70491C), ("stripes", 0x42281C, 0x6A4430, 0x9A6E44, 0.14), None, None, dict(rim=0.42)),
    "3x10 Blonde": (800, 480, 3, 1, 1.16, ("tolex", 0xDFD0A6), ("basket", 0x5E2A24, 0x9E6052), (0xF0E6CC, 0, 0.036), None, dict()),
    "2x15 Surf": (800, 480, 2, 1, 1.78, ("tolex", 0xD8CCA8), ("fine", 0x8A3A30, 0xC27A66), (0xF6F2E6, 0, 0.04), None, dict(rim=0.24)),
    "2x15 Steel": (800, 500, 2, 1, 1.80, ("tolex", 0x1E2023), ("stripes", 0x68747E, 0x9AAAB4, 0xCAD6DC, 0.12), (0xD8DBDE, 1, 0.036), STEEL, dict(rim=0.24)),
    "4x10 Blonde": (690, 640, 2, 2, 1.24, ("tolex", 0xD8C79A), ("basket", 0x6E302A, 0xAC6C5C), (0xF0E6CC, 0, 0.036), None, dict()),
    "4x10 Silver Panel": (690, 630, 2, 2, 1.24, ("tolex", 0x232427), ("stripes", 0x74899A, 0xAEC4D2, 0xE2ECF2, 0.07), (0xD8DBDE, 1, 0.036), STEEL, dict(band=("brushed", 0xC0C4C8))),
    "4x10 Vintage 60": (650, 650, 2, 2, 1.28, ("tolex", 0x24302A), ("basket", 0x746E58, 0xB6AE8E), (0xC9A050, 1, 0.034), BLACK, dict()),
    "4x12 British 20": (690, 680, 2, 2, 1.34, ("tolex", 0x1C1A1A), ("basket", 0xC2BCA8, 0xE8E2D0), (0xE6DCC0, 0, 0.036), BLACK, dict(slant=0.20)),
    "4x12 British 25 Tall": (690, 760, 2, 2, 1.34, ("tolex", 0x19191C), ("checks", 0x9A8A64, 0xC2B188, 0.08), (0xE6DCC0, 0, 0.036), BLACK, dict(slant=0.14)),
    "4x12 British 50": (690, 670, 2, 2, 1.34, ("tolex", 0x2B3E66), ("fine", 0x201F1E, 0x5E584E), (0xE6DCC0, 0, 0.036), BLACK, dict()),
    "4x12 British 100": (700, 690, 2, 2, 1.36, ("tolex", 0x101113), ("fine", 0x26262A, 0x626268), (0xF6F4EE, 0, 0.03), STEEL, dict(split=True)),
    "4x12 Purple Stage": (690, 670, 2, 2, 1.34, ("tolex", 0x4E2E74), ("basket", 0x8E805E, 0xCABA90), (0xE6DCC0, 0, 0.036), BLACK, dict(slant=0.20)),
    "4x12 Mixed 25 and 30": (690, 670, 2, 2, 1.34, ("tolex", 0x1A1C1A), ("checks", 0x4A463A, 0x9A917A, 0.09), (0xEDE6D2, 0, 0.044), BLACK, dict()),
    "4x12 Mixed 60 and 75": (690, 670, 2, 2, 1.34, ("tolex", 0x202225), ("fine", 0x1B1B1E, 0x56565C), (0xC9CCD0, 1, 0.034), STEEL, dict(slant=0.20)),
    "4x12 Brown Sound": (700, 680, 2, 2, 1.34, ("smooth", 0xE4DFD2), ("checks", 0x1A1A1C, 0x3C3A38, 0.12), (0xD8261C, 0, 0.044), BLACK, dict()),
    "4x12 Boutique Straight": (700, 690, 2, 2, 1.36, ("wood", 0x5A3420, 0x24100A), ("fine", 0xBCA880, 0xE8DABA), (0xC9A050, 1, 0.034), None, dict(rim=0.36)),
    "4x12 Swedish Buzz": (690, 670, 2, 2, 1.34, ("rough", 0x15171A), ("fine", 0x0F1012, 0x2C2E33), (0xE2B21C, 0, 0.034), STEEL, dict()),
    "4x12 Nu Metal": (740, 720, 2, 2, 1.40, ("rough", 0x17181B), ("punched", 0x24272B), None, STEEL, dict(rails=2, paper=0x6C6E72)),
    "4x12 Low Tuned": (700, 680, 2, 2, 1.36, ("smooth", 0x23272E), ("punched", 0x4E565F, 0.11, 0.38), (0x36C2B4, 0, 0.03), BLACK, dict(paper=0x14171A)),
    "4x12 Black Panel": (720, 670, 2, 2, 1.34, ("tolex", 0x18191B), ("checks", 0x808789, 0xC0C7CA, 0.07), (0xD8DBDE, 1, 0.036), STEEL, dict(band=("smooth", 0x0C0D0F))),
    "4x12 Silver Stack": (740, 720, 2, 2, 1.38, ("tolex", 0x2A2C2F), ("stripes", 0x7C8E9A, 0xB0C4D0, 0xDDE8EE, 0.10), (0xD8DBDE, 1, 0.036), STEEL, dict(split=True)),
    "4x12 Transistor": (700, 650, 2, 2, 1.32, ("rough", 0x3A3E44), ("punched", 0xA2A8AE, 0.12, 0.40), None, BLACK, dict(rails=1, paper=0x2E2E30)),
    "4x12 Doom": (740, 730, 2, 2, 1.40, ("tolex", 0x3A4A2C), ("basket", 0x2E2A20, 0x74694E), (0xD2560F, 0, 0.044), BLACK, dict(rim=0.30)),
    "4x12 Alnico": (690, 670, 2, 2, 1.34, ("tolex", 0x7E1E22), ("diamonds", 0x6A4A2E, 0xCCA468, 0.30), (0xC9A050, 1, 0.034), None, dict()),
    "4x12 Compact": (620, 610, 2, 2, 1.24, ("tolex", 0x1D1D20), ("fine", 0x2A2825, 0x726C60), (0xE6DCC0, 0, 0.036), BLACK, dict()),
    "6x10 Twang": (800, 560, 3, 2, 1.02, ("tolex", 0xE2D6B0), ("stripes", 0x7E4A30, 0xA86E48, 0xD6A878, 0.12), (0xF6F2E6, 0, 0.034), None, dict()),
    "8x12 Tall Stack": (460, 800, 2, 4, 0.92, ("tolex", 0x17171A), ("basket", 0x38362F, 0x8A8372), (0xE6DCC0, 0, 0.036), BLACK, dict(split=True)),
    "1x10 Bass Cube": (500, 500, 1, 1, 1.46, ("felt", 0x3C4046), ("punched", 0x1C1E21), None, BLACK, dict(paper=0xC8CCD0)),
    "1x12 Bass Studio": (580, 620, 1, 1, 1.70, ("tolex", 0x3A2A20), ("fine", 0x8E7E5E, 0xC8B890), (0xC9A050, 1, 0.034), None, dict(rim=0.32)),
    "1x15 Bass Horn": (660, 760, 1, 1, 2.06, ("felt", 0x20242A), ("punched", 0x4A5058, 0.14, 0.42), None, STEEL, dict(ports=2, paper=0x2C2C2E)),
    "1x15 Bass Folded": (700, 780, 1, 1, 2.10, ("wood", 0x6E4A2A, 0x2E1A0C), ("basket", 0x2A261E, 0x6E644C), None, STEEL, dict(ports=1, rim=0.34)),
    "2x12 Bass": (800, 560, 2, 1, 1.60, ("tolex", 0x1C2024), ("fine", 0x646E74, 0xB6C0C6), (0xD8DBDE, 1, 0.036), STEEL, dict(split=True)),
    "2x15 Bass": (560, 800, 1, 2, 1.90, ("tolex", 0x26282C), ("basket", 0x747C82, 0xC0C8CC), (0xD8DBDE, 1, 0.036), STEEL, dict()),
    "4x8 Bass": (560, 560, 2, 2, 1.04, ("rough", 0x1A1D21), ("punched", 0x32363B), None, STEEL, dict(paper=0x3E6A84)),
    "4x10 Bass Tube": (700, 690, 2, 2, 1.32, ("tolex", 0x2C3A4A), ("fine", 0x7C8890, 0xCCD6DC), (0xD8DBDE, 1, 0.036), None, dict(rim=0.32)),
    "6x10 Bass": (500, 800, 2, 3, 1.10, ("tolex", 0x14161A), ("checks", 0x46545C, 0x8CA0AA, 0.11), (0xD8DBDE, 1, 0.036), STEEL, dict()),
    "2x10 Bass Light": (740, 500, 2, 1, 1.42, ("felt", 0x5A2A2E), ("punched", 0x202226, 0.12, 0.40), None, BLACK, dict(horn=True, paper=0xD0D2D4)),
}


def slug(name):
    return "cab-" + re.sub(r"[^a-z0-9]+", "-", name.lower()).strip("-")


def cones(color, x, y, z, r):
    """A speaker with a coloured cone behind a punched grille."""
    before = set(bpy.data.materials)
    speaker(x, y, z, r)
    for m in set(bpy.data.materials) - before:
        if m.name.startswith("paper"):
            m.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = (*srgb(color), 1)


def cab(name):
    def job(out, tmp):
        pw, ph, across, down, r, skin, front, cord, corner, x = CABS[name]
        w, h = pw / 100, ph / 100
        reset()
        look("AgX", "AgX - Medium High Contrast", 0.38)
        camera_over(pw + 2 * MARGIN, ph + LID + 2 * MARGIN, h / 2, LID / 200)
        front_light(max(pw, ph), 0.9)
        area((-1.5, h / 2 + 5, -4.5), (0, h / 2, -1.2), 7.0, 260, (1, 0.90, 0.78), 1.5)
        f = x.get("rim", 0.25)
        above = 0.62 if "band" in x else 0.0
        below = 0.95 if "ports" in x else 0.0
        iw, ih = w - 2 * f, h - 2 * f - above - below
        cy = (below - above) / 2
        frame = cover(skin)
        holes = [(0, cy, iw, ih, 0.05)]
        n = x.get("ports", 0)
        if n:
            slot = (iw - 0.3 * (n - 1)) / n
            y = -h / 2 + f + 0.36
            holes += [((i - (n - 1) / 2) * (slot + 0.3), y, slot, 0.46, 0.22) for i in range(n)]
            box("dark", (iw + 0.1, 0.7, 0.02), Mat("dark", (0.004, 0.004, 0.004), 0.9), (0, y, -1.0))
        slab("frame", w, h, DEPTH, 0.16, frame, edge=0.06, holes=holes)
        if above:
            kind, c = x["band"]
            m = brushed(srgb(c), 0.3) if kind == "brushed" else paint(srgb(c), 0.2, 0.3, 0.6, 0.05)
            slab("band", iw, above - 0.14, 0.06, 0.05, m, (0, h / 2 - f - (above - 0.14) / 2, 0.03), 0.018)
        steel = front[0] == "punched"
        box("cloth", (iw + 0.1, ih + 0.1, 0.004), cloth(front), (0, cy, -0.20))
        if cord:
            size = cord[2]
            m = Mat("pipe", srgb(cord[0]), 0.32 if cord[1] else 0.5, 0.85 if cord[1] else 0.0)
            piping(iw - 2 * size, ih - 2 * size, 0, cy, -0.10, m, size)
            if "bar" in x:
                box("cord", (iw, 0.05, 0.05), m, (0, cy + ih / 2 - x["bar"], -0.17), edge=0.02)
            if "split" in x:
                box("cord", (0.05, ih, 0.05), m, (0, cy, -0.17), edge=0.02)
        spots = [(iw / across * (i - (across - 1) / 2), cy + ih / down * (j - (down - 1) / 2)) for i in range(across) for j in range(down)]
        board = Mat("baffle", (0.010, 0.010, 0.010), 0.8)
        # Behind cloth the board stands back, so the rims show faintly; steel shows all of it.
        if steel:
            slab("baffle", iw + 0.2, ih + 0.2, 0.08, 0.02, board, (0, cy, -0.46), 0.0, [(a, b - cy, 1.86 * r, 1.86 * r, 0.92 * r) for a, b in spots])
        box("back", (iw + 0.2, ih + 0.2, 0.05), board, (0, cy, -2.2 if steel else -1.2))
        for a, b in spots:
            if steel:
                cones(x["paper"], a, b, -0.46, r)
            else:
                speaker(a, b, -0.44, r)
        if "horn" in x:
            lathe("horn", [(0.0, -0.4), (0.12, -0.3), (0.30, 0.0), (0.38, 0.05), (0.44, 0.0)], Mat("horn", (0.05, 0.05, 0.055), 0.35), (0, cy, -0.42), 64)
        if "rails" in x:
            m = chrome(0.24)
            k = x["rails"]
            for i in range(k):
                y = cy + (0 if k == 1 else ih / 2 * (i - 0.5))
                tube("rail", [(-iw / 2, y, -0.02), (iw / 2, y, -0.02)], 0.045, m)
        if corner:
            m = Mat("steel", (0.34, 0.34, 0.35), 0.36, 1.0) if corner == STEEL else Mat("plastic", (0.012, 0.012, 0.013), 0.55)
            corners(w, h, 0.16, 0.24, 0.56, m, 0.035)
        lean = x.get("slant", 0.0)
        if lean:
            slant(0.10, lean)
        # light behind the cloth, or the speakers would drown; it follows the slant
        glow = (1, 0.97, 0.93)
        power = (3.4 if steel else 1.9) * w * h
        if lean:
            low, high = ih / 2 + 0.10, ih / 2 - 0.10
            area((0, -ih / 2 + low / 2, -0.24), (0, -ih / 2 + low / 2, -2), iw, power / 2, glow, low)
            up = area((0, 0.10 + high / 2, -0.25 - high / 2 * lean), (0, 0, -2), iw, power / 2, glow, high)
            up.rotation_euler = (-math.atan(lean), 0, 0)
        else:
            area((0, cy, -0.24), (0, cy, -2), iw, power, glow, ih).rotation_euler = (0, 0, 0)
        a = load(render(os.path.join(tmp, slug(name) + ".png"), 512, alpha=True))
        save(os.path.join(out, slug(name) + ".jpg"), spill(a[..., :3], a[..., 3]), 86)
        save(os.path.join(out, slug(name) + "-a.png"), a[..., 3:4])

    return job


JOBS = {slug(name): cab(name) for name in CABS}
