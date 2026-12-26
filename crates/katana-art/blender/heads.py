"""One front for every amp of the engine behind the first eight (crates/haze-dsp/src/amps.rs), which
amps.py draws: covering, cloth, piping and control panel of its own. They are Haze's own designs;
what a name hints at is the mood of an amp, not the looks of a product.

A picture is named after its amp, `head-tweed-five.jpg`. A head has a `stack-` next to it, the
cabinet it stands on. Sizes and silhouettes are those of amps.py, and here too every pattern has
to repeat within 40 px, because src/photo.rs takes strips out of the middle."""

import os
import re

from amps import COMBO, CROWN, DEPTH, FRAME, GRILLE, PANEL, W, camera_flat, camera_over, corners, front_light, piping, speaker
from cabs import cloth, cones, cover
from studio import *

# combo or head, covering, cloth, piping, control panel
HEADS = {
    "Tweed Five": (True, ("tweed", 0xC79E5C, 0x7E5524), ("fine", 0x5B3A26, 0xA8825A), None, 0xB4A48A),
    "Tweed Fifteen": (True, ("tweed", 0xBE9250, 0x72491C), ("stripes", 0x4A2118, 0x7A3B26, 0xA9743C, 0.1333), 0x7A4A20, 0xC8BCA4),
    "Tweed Forty": (True, ("tweed", 0xB98E4C, 0x6E4519), ("stripes", 0x3A231A, 0x5E3A28, 0x8E623A, 0.2), None, 0xD8D0BC),
    "Tweed Eighty": (True, ("tweed", 0xC29652, 0x74501F), ("basket", 0x4E2A1E, 0xA0744A), None, 0xBDB094),
    "Blonde Forty": (False, ("tolex", 0xD6C496), ("basket", 0x7A3A30, 0xB87462), 0xF0E6CC, 0x5A3A26),
    "Brown Panel Eighteen": (True, ("tolex", 0x6B5238), ("fine", 0xA08A62, 0xD6C49A), 0xE6DCC0, 0x4A3320),
    "Brown Panel Forty": (True, ("tolex", 0x5E4630), ("fine", 0xAA946A, 0xDCCAA0), 0xE6DCC0, 0x3E2A1A),
    "Black Panel Twelve": (True, ("tolex", 0x1C1D1F), ("stripes", 0x767E84, 0xAEB8BE, 0xD4DBDF, 0.08), 0xD8DBDE, 0x0C0D0F),
    "Black Panel Twenty-Two": (True, ("tolex", 0x1A1B1D), ("fine", 0x8C9092, 0xE4E8EA), 0xC9CCD0, 0x14161A),
    "Black Panel Forty": (True, ("tolex", 0x1C1D20), ("checks", 0x7D8488, 0xB4BBBF, 0.0667), 0xD8DBDE, 0x101216),
    "Black Panel Eighty-Five": (True, ("tolex", 0x17181A), ("fine", 0x868C90, 0xDCE2E6), 0xD8DBDE, 0x1A1C20),
    "Silver Panel Hundred": (True, ("tolex", 0x232427), ("stripes", 0x74899A, 0xAEC4D2, 0xE2ECF2, 0.0667), 0xD8DBDE, 0xC0C4C8),
    "Steel Hundred": (True, ("tolex", 0x2A2C30), ("fine", 0x747C84, 0xC4CCD2), 0xD8DBDE, 0xB4B8BC),
    "Surf Tower": (False, ("tolex", 0xD8CCA8), ("fine", 0x8A3A30, 0xC27A66), 0xF6F2E6, 0x6E5138),
    "Student Reverb": (True, ("tolex", 0x2B3440), ("fine", 0x4A5562, 0x9AA7B5), 0xC9CCD0, 0x9AA2A8),
    "Delta Catalogue": (True, ("tolex", 0x4A6E86), ("basket", 0xC9C2AE, 0xF0EADB), 0xEDE6D2, 0xC4BCA8),
    "Swamp Tremor": (True, ("tolex", 0x6A3430), ("basket", 0xBEB6A0, 0xE8E0CC), 0xEDE6D2, 0x2A1614),
    "Filter Sixty": (True, ("tolex", 0x2E4A3A), ("fine", 0xB4A47C, 0xE4D6AC), 0xE6DCC0, 0x1C2A22),
    "Octal Jazz": (True, ("tolex", 0x8B7B62), ("stripes", 0x5D1F1C, 0x74302A, 0x9A6B4A, 0.1333), 0xE6DCC0, 0x3A2A1C),
    "Jazz Transistor": (True, ("felt", 0x33363B), ("fine", 0x1D1E21, 0x3E4147), None, 0x26282C),
    "Chorus Transistor": (True, ("rough", 0x2D3033), ("fine", 0x33373B, 0x6C7276), 0xB9BDC1, 0xA8ACB0),
    "Boutique Clean": (False, ("wood", 0xA5673A, 0x4A230F), ("fine", 0xB9A57C, 0xE8DAB4), 0xE8DCC0, 0xD9C9A0),
    "Boutique Singing Lead": (False, ("wood", 0xB57A42, 0x5C3216), ("fine", 0xD2BE92, 0xF2E6C6), 0xE8DCC0, 0x2A1A10),
    "Boutique Rocket": (False, ("tolex", 0x7C2A3E), ("basket", 0x403D36, 0x969080), 0xEDE6D2, 0xE0D4B4),
    "Boutique Harbour": (False, ("tolex", 0x1F4A5A), ("diamonds", 0x46301E, 0xC09256, 0.4), 0xC9A050, 0xE6DCC0),
    "Boutique Class A": (True, ("wood", 0x8E5A2C, 0x3A1C0C), ("fine", 0xC8AC6A, 0xF0DEA8), 0xC9A050, 0xEFE4C8),
    "Boutique Thirty-Eight": (True, ("wood", 0x7A3A22, 0x32140A), ("fine", 0x2A2320, 0x7A6A58), 0xD9BD84, 0xB48A4A),
    "Chime Ten": (True, ("tolex", 0x6E3A22), ("diamonds", 0x2C1A12, 0xA87E46, 0.2), 0xC9A050, 0x6A2A22),
    "Chime Fifteen": (True, ("tolex", 0x3A3A22), ("diamonds", 0x3B1D12, 0xB88C4E, 0.4), 0xC9A050, 0x5A1E1A),
    "Chime Thirty": (True, ("tolex", 0x141315), ("diamonds", 0x3B1D12, 0xB88C4E, 0.4), 0xC9A050, 0x7A2420),
    "Chime Thirty Treble": (False, ("tolex", 0x1A1A1C), ("diamonds", 0x46281A, 0xC49A5A, 0.4), 0xC9A050, 0x8A2A22),
    "Chime Fifty": (False, ("tolex", 0x22262A), ("diamonds", 0x3A2A1C, 0xAE8448, 0.4), 0xC9A050, 0x3A3E42),
    "Chime Hundred": (False, ("tolex", 0x141618), ("diamonds", 0x6A4A2E, 0xCCA468, 0.4), 0xC9A050, 0x4A1614),
    "British Eighteen": (True, ("tolex", 0x1A1A1D), ("checks", 0x94845E, 0xBCAC82, 0.0667), 0xE6DCC0, 0xC9A85A),
    "British Twenty": (False, ("tolex", 0x5A1E1C), ("checks", 0xA89468, 0xCDB98A, 0.1), 0xE6DCC0, 0xD8BE86),
    "British Blues Combo": (True, ("tolex", 0x17171A), ("stripes", 0x2A2A2C, 0x8C8C88, 0xC8C6BE, 0.1333), 0xE6DCC0, 0xCDB070),
    "British Forty-Five": (False, ("tolex", 0x1C1A1A), ("basket", 0xC2BCA8, 0xE8E2D0), 0xE6DCC0, 0xD2B47A),
    "British Fifty": (False, ("tolex", 0x17171A), ("checks", 0x8E7F5C, 0xB7A67C, 0.0667), 0xE6DCC0, 0xDDC79A),
    "British Hundred": (False, ("tolex", 0x19191C), ("checks", 0x9A8A64, 0xC2B188, 0.0667), 0xE6DCC0, 0xE6D2A2),
    "British Hundred Treble": (False, ("tolex", 0x5E1518), ("fine", 0x191817, 0x524D45), 0xE6DCC0, 0xE2CC96),
    "British Hundred Linked": (False, ("tolex", 0x2B3E66), ("basket", 0x3A3833, 0x8D8676), 0xEDE6D2, 0xD8C08C),
    "British Master Fifty": (False, ("tolex", 0x16171A), ("fine", 0x191817, 0x524D45), 0xE6DCC0, 0xC8A44E),
    "British Master Hundred": (False, ("tolex", 0xD9D6CE), ("fine", 0x17171A, 0x4B4B50), 0xF6F4EE, 0xBE9A44),
    "British Eighties Channel": (False, ("tolex", 0x131316), ("fine", 0x1B1B1E, 0x56565C), 0xC9CCD0, 0x2E3034),
    "British Silver Anniversary": (False, ("tolex", 0xC2C4C6), ("basket", 0x6E6A55, 0xB0AA8C), 0xC9A050, 0xD8D8D6),
    "British Nineties": (False, ("tolex", 0x18191C), ("fine", 0x1A1A1D, 0x505056), 0xF6F4EE, 0xB48C3C),
    "British Triple Channel": (False, ("tolex", 0x202225), ("fine", 0x1B1B1E, 0x56565C), 0xC9CCD0, 0xC8A050),
    "British Valve State": (True, ("tolex", 0x1B1C1F), ("fine", 0x1A1A1D, 0x505056), 0xF6F4EE, 0x1E2024),
    "Modded British": (False, ("tolex", 0x1C1C1F), ("fine", 0x201F1E, 0x5E584E), 0xE6DCC0, 0xA8863C),
    "Modded British Hot": (False, ("smooth", 0x8E1A1A), ("checks", 0x8E7F5C, 0xB7A67C, 0.0667), 0xE6DCC0, 0x17181A),
    "Modded British Cascade": (False, ("smooth", 0xE4DFD2), ("checks", 0x1A1A1C, 0x3C3A38, 0.1), 0xD8261C, 0x1C1D20),
    "Clear Stage Fifty": (False, ("tolex", 0x15161A), ("fine", 0x26262A, 0x626268), 0xF6F4EE, 0x1B1C1F),
    "Clear Stage Hundred": (False, ("tolex", 0x101113), ("basket", 0x3A3833, 0x8D8676), 0xEDE6D2, 0x26282C),
    "Festival Hundred Twenty": (False, ("tolex", 0x4E2E74), ("basket", 0x8E805E, 0xCABA90), 0xE6DCC0, 0xB8B8B4),
    "Purple Two Hundred": (False, ("tolex", 0x5A3486), ("checks", 0x8E7F5C, 0xB7A67C, 0.0667), 0xE6DCC0, 0xCDB478),
    "Citrus Tiny": (False, ("tolex", 0xF0EDE4), ("basket", 0x6A4E2C, 0xB89662), 0xF6EEDC, 0xF2EFE8),
    "Citrus Thirty": (False, ("tolex", 0xE0871A), ("basket", 0x4E3A22, 0x9C7E4E), 0xF6EEDC, 0xF4EFE2),
    "Citrus Eighty": (False, ("tolex", 0xD2560F), ("basket", 0x8A7450, 0xD8C594), 0xF1EADA, 0xEFE8D8),
    "Citrus Hundred Twenty": (False, ("tolex", 0xE27A12), ("fine", 0x3A2E22, 0x8E7A5A), 0xF1EADA, 0xF6F1E4),
    "Citrus Cascade": (False, ("tolex", 0xD9661A), ("basket", 0x6E6A55, 0xB0AA8C), 0xF1EADA, 0x1C1C1E),
    "Midlands Hundred": (False, ("tolex", 0x141416), ("fine", 0x2A2622, 0x6E6454), 0xE6DCC0, 0xA09A8C),
    "Tar Valve": (False, ("tolex", 0x3A4A2C), ("basket", 0x2E2A20, 0x74694E), 0xD2560F, 0x1A1C16),
    "California One Lead": (True, ("wood", 0xC79A5E, 0x7E4E22), ("fine", 0x23201D, 0x57504A), None, 0x141416),
    "California Two Lead": (False, ("rough", 0x16181B), ("fine", 0x141416, 0x3E3E42), None, 0x101114),
    "California Four Lead": (False, ("rough", 0x121316), ("fine", 0x121213, 0x36363A), 0xC9CCD0, 0x0E0F12),
    "California Clean": (True, ("rough", 0x1A1C20), ("fine", 0x2A2C30, 0x6A6E74), 0xC9CCD0, 0x16181C),
    "California Crooner": (True, ("tolex", 0x24395A), ("fine", 0xB7A680, 0xEADFC0), 0xEFE7D2, 0xC4C8CC),
    "California Twenty-Five": (False, ("rough", 0x131417), ("punched", 0x5A6068, 0.1333, .42), None, 0x1A1C20),
    "Rectified Orange": (False, ("rough", 0x101113), ("fine", 0x121213, 0x36363A), None, 0x8A8E94),
    "Rectified Red": (False, ("rough", 0x0E0F11), ("fine", 0x1A0E0E, 0x4A2222), None, 0x5E6268),
    "Rectified Stage": (False, ("rough", 0x16171A), ("punched", 0x4A4E54, 0.1333, 0.4), None, 0x9CA0A6),
    "Snake Hundred": (False, ("tolex", 0x4A2A6E), ("fine", 0x2A2320, 0x7A6A58), 0xD9BD84, 0x17181A),
    "Snake Fifty": (False, ("rough", 0x1A1B1E), ("punched", 0x30343A, 0.1333, 0.4), None, 0x8C2A2A),
    "Block Letter Rhythm": (False, ("smooth", 0x16171A), ("punched", 0x26282C, 0.1333, .42), None, 0x2A2C30),
    "Block Letter Lead": (False, ("smooth", 0x0F1012), ("punched", 0x34383E, 0.1333, 0.4), None, 0x3A3D42),
    "Block Letter Third": (False, ("rough", 0x1C1D20), ("punched", 0x46494F, 0.1333, 0.4), None, 0x8E1A1C),
    "Red Stripe Lead": (False, ("rough", 0x0D0E10), ("fine", 0x1C1C1F, 0x4C4C50), 0xB5121B, 0x141518),
    "German Blue": (False, ("smooth", 0x1D2024), ("punched", 0x9AA0A7, 0.1, .36), 0xB5121B, 0x3A3E46),
    "German Red": (False, ("smooth", 0x15171B), ("punched", 0x7C8289, 0.1, .36), 0xB5121B, 0x1E2126),
    "German Inferno": (False, ("rough", 0x141518), ("punched", 0x565B62, 0.1, .36), 0xC2521A, 0x22252A),
    "German Wild": (False, ("smooth", 0x22262C), ("punched", 0xB0B4BA, 0.1333, .40), None, 0xC4C8CE),
    "Velvet Clean": (False, ("tolex", 0x1A1C22), ("basket", 0x33322E, 0x7E7868), 0xD9BD84, 0x24262C),
    "Velvet Blue": (False, ("tolex", 0x1C2E52), ("basket", 0x33322E, 0x7E7868), 0xD9BD84, 0x2A4A86),
    "Velvet Red": (False, ("tolex", 0x4E1420), ("basket", 0x33322E, 0x7E7868), 0xD9BD84, 0x7E1E22),
    "Velvet Crusher": (False, ("rough", 0x17181B), ("basket", 0x26251F, 0x6A6456), 0xD9BD84, 0x101114),
    "Transistor Texas": (False, ("rough", 0x3A3E44), ("punched", 0xA2A8AE, 0.1333, .40), None, 0xB8BCC2),
    "Transistor Groove": (False, ("rough", 0x141518), ("punched", 0x24272B, 0.1333, 0.4), None, 0x6A1A1C),
    "Transistor Stack": (False, ("tolex", 0x2A2C2F), ("stripes", 0x7C8E9A, 0xB0C4D0, 0xDDE8EE, 0.1), 0xD8DBDE, 0xC8CCD0),
    "Transistor Cube": (True, ("rough", 0xC2521A), ("punched", 0x26282C, 0.1333, 0.4), None, 0x17181B),
    "Pocket Transistor": (True, ("rough", 0x7E2A24), ("punched", 0x1C1D20, 0.1333, 0.4), None, 0x26282C),
    "Germanium Combo": (True, ("smooth", 0x3E5A52), ("checks", 0x2A2620, 0x6E644E, 0.1), 0xD8B25A, 0xB8B094),
    "Nordic Saw": (False, ("rough", 0x15171A), ("fine", 0x0F1012, 0x2C2E33), 0xE2B21C, 0x1A1B1E),
    "Precision Chug": (False, ("smooth", 0x23272E), ("punched", 0x4E565F, 0.1, .38), 0x36C2B4, 0x14171C),
    "Precision Lead": (False, ("smooth", 0xE2E4E6), ("punched", 0x3E444B, 0.1333, 0.4), 0x36C2B4, 0x2A2E34),
    "Eastern Valve": (False, ("tolex", 0x3C4A3E), ("basket", 0x4A463A, 0x9A917A), 0xC9CCD0, 0x8E8A78),
    "Fusion Hundred": (False, ("tolex", 0x2A3034), ("fine", 0x4A4438, 0x968C74), 0xD9BD84, 0xC8CCD0),
    "Liquid Lead": (False, ("wood", 0x5A3420, 0x24100A), ("fine", 0x23201D, 0x57504A), 0xD9BD84, 0x2A1A10),
    "Fuzzed Stack": (False, ("tolex", 0x26221E), ("basket", 0xC2BCA8, 0xE8E2D0), 0xE6DCC0, 0x7A6A4E),
    "Radio Valve": (True, ("smooth", 0x6FA79A), ("basket", 0xC9B98F, 0xEFE3C0), 0xF1EADA, 0xE6DCC0),
    "Village Hall PA": (False, ("smooth", 0x5A6068), ("stripes", 0x39424A, 0x59656E, 0x8C99A2, 0.1333), 0xE2E5E8, 0x9AA49A),
    "Tape Preamp": (False, ("wood", 0xD0A264, 0x8A5A2A), ("fine", 0x5E4A34, 0x9A8260), None, 0xC4C0B4),
    "Bass Flip Top": (False, ("tolex", 0x27455E), ("basket", 0x6C7A84, 0xC4CED4), 0xDCE2E6, 0xC8CED2),
    "Bass Fridge Hundreds": (False, ("tolex", 0x15171A), ("fine", 0x5E6B72, 0xB9C6CC), 0xDCE2E6, 0x9AA0A4),
    "Bass Fridge Blue": (False, ("tolex", 0x1C2A3A), ("fine", 0x5E6B72, 0xB9C6CC), 0xDCE2E6, 0x6E8EA6),
    "Bass Tweed": (False, ("tweed", 0xBE9450, 0x744A1C), ("fine", 0x3A2A1E, 0x8A6A48), None, 0xBDB094),
    "Bass Black Panel": (False, ("tolex", 0x1C2024), ("fine", 0x646E74, 0xB6C0C6), 0xD8DBDE, 0x0E0F12),
    "Bass British Hundred": (False, ("tolex", 0x17171A), ("fine", 0x26262A, 0x626268), 0xF6F4EE, 0xDDC79A),
    "Bass Citrus": (False, ("tolex", 0xD9661A), ("basket", 0x2A261E, 0x6E644C), 0xF1EADA, 0xF2EDE0),
    "Bass Clear Stage": (False, ("tolex", 0x1A1D1E), ("checks", 0x3A4644, 0x6E7D79, 0.1), 0xC9CCD0, 0x26282C),
    "Bass Slap Transistor": (False, ("felt", 0x23262A), ("punched", 0x4A4F55, 0.1333, .42), None, 0x5A6068),
    "Bass Grind Transistor": (False, ("rough", 0x101113), ("punched", 0x6F757C, 0.1, .40), None, 0x1A1C1F),
    "Bass Featherweight": (False, ("smooth", 0x22252A), ("punched", 0x202226, 0.1333, .40), None, 0x2E7A9A),
    "Bass California": (False, ("rough", 0x15171A), ("punched", 0x2A2D31, 0.1333, 0.4), 0xC9CCD0, 0x121316),
    "Bass Studio Valve": (False, ("smooth", 0x3A3E44), ("fine", 0x8E7E5E, 0xC8B890), 0xC9A050, 0x8A8E92),
    "Acoustic Stage": (True, ("wood", 0xC79A5E, 0x7E4E22), ("fine", 0x5E4A34, 0x9A8260), None, 0x3A2A1C),
    "Acoustic Valve": (True, ("wood", 0x8A4A28, 0x3A1A0C), ("fine", 0xB9A57C, 0xE8DAB4), 0xE8DCC0, 0xC8A870),
    "Acoustic Piezo Cure": (True, ("wood", 0x5A3A22, 0x26140A), ("fine", 0x4A4438, 0x968C74), 0xD9BD84, 0x2E3234),
}


def slug(name):
    return re.sub(r"[^a-z0-9]+", "-", name.lower()).strip("-")


def strip(front):
    """The cloth with a lattice that closes after 40 px in both directions."""
    m = cloth(front)
    if front[0] == "diamonds":
        for n in m.t.nodes:
            if n.type == "MATH" and n.operation == "MULTIPLY":
                v = n.inputs[1].default_value
                if abs(abs(v) - 0.72) < 1e-3:
                    n.inputs[1].default_value = math.copysign(0.5 if front[3] < 0.3 else 1.0, v)
    if front[0] == "punched":
        for n in m.t.nodes:
            if n.type == "MAPPING":
                s = n.inputs["Scale"].default_value
                s[1] = 1 / (front[2] * 0.75)
    return m


def light(hexa):
    r, g, b = hexa >> 16, hexa >> 8 & 255, hexa & 255
    return 0.3 * r + 0.59 * g + 0.11 * b


def head(name):
    def job(out, tmp):
        combo, skin, front, cord, panel = HEADS[name]
        reset()
        look("AgX", "AgX - Medium High Contrast", 0.25)
        grille_px = COMBO if combo else GRILLE
        w, h = W / 100, (PANEL + grille_px + 2.5 * FRAME) / 100
        camera_over(W, h * 100 + CROWN, h / 2, CROWN / 200)
        front_light(W, 0.72)
        # the top catches the light of the room behind
        area((-2.5, h / 2 + 5, -4.5), (0, h / 2, -1.2), 9.0, 420, (1, 0.90, 0.78), 1.5)
        f, ph, gh = FRAME / 100, PANEL / 100, grille_px / 100
        iw = w - 2 * f
        top = h / 2 - f
        py = top - ph / 2 if combo else -h / 2 + f + ph / 2
        gy = -h / 2 + f + gh / 2 if combo else top - gh / 2
        slab("frame", w, h, DEPTH, 0.14, cover(skin), edge=0.05, holes=[(0, py, iw, ph, 0.05), (0, gy, iw, gh, 0.05)])
        steel = front[0] == "punched"
        box("inside", (w - 0.1, h - 0.1, 0.05), Mat("i", (0.01, 0.01, 0.01), 0.9), (0, 0, -2.2 if combo else -1.25))
        box("cloth", (iw + 0.1, gh + 0.1, 0.004), strip(front), (0, gy, -0.24))
        if combo:
            for sx in (-1, 1):
                if steel:
                    cones(0x3A3A3C, sx * (iw / 2 - 3.05), gy + 0.05, -0.5, 1.56)
                else:
                    speaker(sx * (iw / 2 - 3.05), gy + 0.05, -0.46, 1.56)
            # light behind the cloth, or the speakers would drown
            area((0, gy, -0.28), (0, gy, -2), iw, 4.0 * w * gh, (1, 0.97, 0.93), gh).rotation_euler = (0, 0, 0)
        if cord is not None:
            metal = skin[0] in ("rough", "smooth", "felt")
            piping(iw - 0.03, gh - 0.03, 0, gy, -0.05, Mat("pipe", srgb(cord), 0.35 if metal else 0.5, 0.85 if metal else 0.25))
        # a dark sheet of bare metal would mirror nothing but the dark room
        pm = brushed(srgb(panel), 0.40, 0.45, coat=0.3)
        slab("panel", iw - 0.03, ph - 0.03, 0.05, 0.05, pm, (0, py, -0.10), 0.012)
        for sx in (-1, 1):
            for sy in (-1, 1):
                screw((sx * (iw / 2 - 0.15), py + sy * (ph / 2 - 0.15), -0.10), 0.062, sx + sy * 0.6)
        if skin[0] in ("tolex", "rough", "felt"):
            if skin[0] == "tolex" and light(skin[1]) > 95:
                m = Mat("brass", (0.62, 0.43, 0.18), 0.32, 1.0)
            else:
                m = Mat("steel", (0.34, 0.34, 0.35), 0.36, 1.0)
            corners(w, h, 0.14, 0.17, 0.50, m, 0.035)
        lamp = area((-1.0, py + 1.0, 5.0), (-0.6, py, 0), 7.0, 135, (1, 0.96, 0.9), 0.5)
        lamp.visible_glossy = True
        a = load(render(os.path.join(tmp, slug(name) + ".png"), 256, alpha=True))
        save(os.path.join(out, f"head-{slug(name)}.jpg"), spill(a[..., :3], a[..., 3]), 72)

    return job


def stack(name):
    """Upper part of the cabinet under a head, as `amps.stack`."""

    def job(out, tmp):
        _, skin, front, cord, _ = HEADS[name]
        reset()
        look("AgX", "AgX - Medium High Contrast", 0.1)
        w, vis, h = 12.2, 6.0, 8.0
        camera_flat(1220, vis * 100, lens_distance=70)
        front_light(1240, 0.62)
        y = vis / 2 - h / 2
        slab("frame", w, h, 1.2, 0.14, cover(skin), (0, y, 0), 0.05, holes=[(0, 0, w - 0.36, h - 0.36, 0.05)])
        box("dark", (w, h, 0.02), Mat("dark", (0.006, 0.006, 0.006), 0.9), (0, y, -0.9))
        box("cloth", (w - 0.3, h - 0.3, 0.004), strip(front), (0, y, -0.24))
        if cord is not None:
            piping(w - 0.39, h - 0.39, 0, y, -0.05, Mat("pipe", srgb(cord), 0.45, 0.4))
        a = load(render(os.path.join(tmp, slug(name) + "-s.png"), 192))
        a[..., 3] = 1
        # shade of the head on top of it
        fall = np.clip(np.arange(a.shape[0]) / 26, 0, 1)[:, None, None]
        a[..., :3] *= 0.30 + 0.70 * fall ** 0.7
        save(os.path.join(out, f"stack-{slug(name)}.jpg"), a[..., :3], 56)

    return job


JOBS = {f"head-{slug(n)}": head(n) for n in HEADS}
JOBS |= {f"stack-{slug(n)}": stack(n) for n, spec in HEADS.items() if not spec[0]}
