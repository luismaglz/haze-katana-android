"""The practice room's gear, in the series of the AMP mode pedals (pedals.py): rubber pads that light
up from within, the large footswitch of the looper with a channel for its ring of light, fader
caps and the cassette of the DI player.

What glows is a picture of its own, grey, and gets its colour in src/photo.rs."""

import os

import bpy
import numpy as np

from amps import VOICES
from studio import *

PAD_W, PAD_H, PAD_M = 480, 160, 10  # one pad, and the shadow around it
STOMP = 480


def _scale(k):
    bpy.context.scene.render.resolution_percentage = int(100 * k)


def _gold():
    g = Mat("bead", srgb(VOICES["haze"][3]), 0.30, 1.0)
    g.set("Roughness", g.range(g.noise(9, 3), 0.3, 0.7, 0.22, 0.42))
    return g


def pads(out, tmp):
    w, h = PAD_W / 100, PAD_H / 100
    reset()
    look("AgX", "AgX - Medium High Contrast", 0.35)
    camera_flat(PAD_W + 2 * PAD_M, PAD_H + 2 * PAD_M)
    area((-1.2, 3.4, 3.2), (0, 0, 0), 5.0, 330, (1, 0.94, 0.86), 1.2)
    area((3.8, -0.4, 1.4), (0, 0, 0), 0.5, 50, (0.75, 0.86, 1.0), 2.2)
    world((0.10, 0.10, 0.105), 1.0)
    floor = catcher(30)
    m = Mat("silicone", (0.040, 0.038, 0.036), 0.50, Coat_Weight=0.12, Coat_Roughness=0.35)
    m.set("Normal", m.bump(m.noise(70, 2, 0.5), 0.10, 0.006))
    slab("pad", w, h, 0.22, 0.13, m, (0, 0, 0.22), 0.055, seg=8, corner=14)
    save(os.path.join(out, "pad.png"), fade(load(render(os.path.join(tmp, "pad.png"), 512, alpha=True)), 8))

    # the light: strongest over the lamp in the middle, spent at the rounded edge, and what
    # falls on the panel around it
    H, W = PAD_H + 2 * PAD_M, PAD_W + 2 * PAD_M
    floor.hide_render = True
    cover = load(render(os.path.join(tmp, "pad-c.png"), 64, alpha=True))[..., 3]
    y, x = np.mgrid[0:H, 0:W]
    dx, dy = np.abs(x - W / 2 + 0.5) - PAD_W / 2 + 26, np.abs(y - H / 2 + 0.5) - PAD_H / 2 + 26
    d = np.hypot(np.maximum(dx, 0), np.maximum(dy, 0)) + np.minimum(np.maximum(dx, dy), 0) - 26
    core = np.clip(-d / 60, 0, 1) ** 0.7
    face = (0.56 + 0.44 * core) * np.clip(-d / 5, 0, 1) ** 0.5
    halo = np.clip(1 - d / PAD_M, 0, 1) ** 2 * 0.42
    save(os.path.join(out, "pad-light.png"), np.where(cover > 0.5, np.maximum(face, 0.30 * cover), halo).astype(np.float32)[..., None])


def stomp(out, tmp):
    for state in ("up", "down"):
        reset()
        look("AgX", "AgX - Medium High Contrast", 0.30)
        camera_flat(STOMP, STOMP)
        rig_top(4.6, 0.85)
        catcher(20)
        z = 0.0 if state == "up" else -0.16
        coat = Mat("coat", (0.012, 0.0115, 0.012), 0.42, Coat_Weight=0.2, Coat_Roughness=0.25)
        coat.set("Normal", coat.bump(coat.noise(46, 3, 0.6), 0.35, 0.014))
        # base ring, gold bead, channel of the light, inner wall
        lathe("base", [(2.02, 0.20), (2.10, 0.22), (2.16, 0.20), (2.20, 0.13), (2.22, 0.0)], coat, n=200)
        lathe("bead", [(1.955, 0.17), (1.965, 0.215), (1.99, 0.235), (2.02, 0.215), (2.03, 0.17)], _gold(), n=200)
        lathe("channel", [(1.66, 0.06), (1.955, 0.06), (1.957, 0.20)], Mat("lens", (0.012, 0.012, 0.013), 0.16, Coat_Weight=0.6), n=200)
        lathe("wall", [(1.52, 0.20), (1.56, 0.25), (1.63, 0.25), (1.665, 0.21), (1.665, 0.05)], chrome(0.16), n=200)
        lathe("gap", [(0, 0.02), (1.53, 0.02)], Mat("gap", (0.003, 0.003, 0.003), 0.8), n=100)
        # the cap: turned metal, dished for a shoe, a knurled flank
        steel = spun((0.42, 0.40, 0.38), 0.30)
        top = [(0, 0.56), (0.5, 0.565), (0.9, 0.585), (1.15, 0.612), (1.27, 0.625), (1.33, 0.61), (1.37, 0.57)]
        lathe("cap", [(r, h + z) for r, h in top], steel, n=240)
        lathe("flank", [(1.37, 0.57 + z), (1.44, 0.45 + z), (1.475, 0.1 + z)], Mat("flank", (0.30, 0.29, 0.28), 0.30, 1.0), n=720, flute=(90, 0.035, 1.38), smooth=50)
        a = load(render(os.path.join(tmp, f"stomp-{state}.png"), 400, alpha=True))
        save(os.path.join(out, f"stomp-{state}.png"), settle(a, 0.925, 0.93))


def faders(out, tmp):
    """Caps for a slot that runs up and down (`fader`) and one that runs across (`fader-h`)."""
    for name, w, h in (("fader", 44, 76), ("fader-h", 30, 44)):
        reset()
        look("AgX", "AgX - Medium High Contrast", 0.35)
        camera_flat(w + 20, h + 20)
        _scale(2)
        rig_top(max(w, h) / 60, 1.0)
        catcher(6)
        body = Mat("abs", (0.035, 0.034, 0.033), 0.34, Coat_Weight=0.25, Coat_Roughness=0.2)
        W, H = w / 100, h / 100
        line = Mat("line", (0.86, 0.80, 0.68), 0.45)
        box("skirt", (W, H, 0.14), body, (0, 0, 0.07), edge=0.03, seg=5)
        if name == "fader":
            box("grip", (W * 0.90, H * 0.60, 0.20), body, (0, 0, 0.20), edge=0.045, seg=6)
            for i in (-3, -2, 2, 3):
                box("rib", (W * 0.82, 0.018, 0.03), body, (0, i * 0.062, 0.300), edge=0.008)
            box("line", (W * 0.88, 0.032, 0.012), line, (0, 0, 0.298), edge=0.004)
        else:
            box("grip", (W * 0.66, H * 0.86, 0.18), body, (0, 0, 0.18), edge=0.04, seg=6)
            box("line", (0.028, H * 0.80, 0.012), line, (0, 0, 0.268), edge=0.004)
        save(os.path.join(out, f"{name}.png"), fade(load(render(os.path.join(tmp, f"{name}.png"), 400, alpha=True)), 14))


def cassette(out, tmp):
    """Straight from above, the label blank: the interface writes the name of the recording on it."""
    reset()
    look("AgX", "AgX - Medium High Contrast", 0.35)
    camera_flat(560, 370)
    rig_top(5.2, 0.95)
    catcher(30)
    shell = Mat("shell", (0.020, 0.019, 0.019), 0.36, Coat_Weight=0.25, Coat_Roughness=0.2)
    shell.set("Normal", shell.bump(shell.noise(60, 2), 0.12, 0.008))
    dark = Mat("dark", (0.004, 0.004, 0.004), 0.7)
    paper = Mat("paper", srgb(0xE9DDC4), 0.75)
    paper.set("Base Color", paper.mix(paper.range(paper.noise(2.0, 6, 0.65), 0.35, 0.7, 0.0, 0.35), srgb(0xE9DDC4), srgb(0xBFA87E)))
    band = Mat("band", srgb(0xD9732C), 0.7)
    hub = Mat("hub", (0.80, 0.77, 0.70), 0.35)
    win = [(0, -0.12, 1.50, 0.46, 0.08)]
    reels = [(-1.0, -0.12, 0.62, 0.62, 0.309), (1.0, -0.12, 0.62, 0.62, 0.309)]
    slab("shell", 5.0, 3.12, 0.40, 0.14, shell, (0, 0, 0.40), 0.04, holes=win + reels, corner=16)
    slab("under", 4.8, 3.0, 0.05, 0.1, dark, (0, 0, 0.06))
    slab("label", 4.44, 2.06, 0.02, 0.10, paper, (0, 0.26, 0.412), 0.004, holes=[(0, -0.38, 3.0, 0.92, 0.2)])
    slab("band", 4.44, 0.13, 0.02, 0.02, band, (0, 0.50, 0.418), 0.003)
    # reel plate of the window: tape on both hubs, seen through it
    tape = Mat("tape", (0.045, 0.022, 0.012), 0.28, Coat_Weight=0.3)
    for x, r in ((-1.0, 0.78), (1.0, 0.45)):
        lathe("tape", [(0.36, 0.20), (r, 0.20), (r, 0.10)], tape, (x, -0.12, 0), n=120)
        lathe("hub", [(0.16, 0.30), (0.19, 0.33), (0.29, 0.33), (0.30, 0.31), (0.30, 0.1)], hub, (x, -0.12, 0), n=120)
        for i in range(6):
            a = i * math.pi / 3 + x * 0.3
            box("tooth", (0.10, 0.045, 0.12), hub, (x + 0.135 * math.cos(a), -0.12 + 0.135 * math.sin(a), 0.26), (0, 0, a), edge=0.008)
    # the thick part at the foot, with its holes
    slab("foot", 3.5, 0.62, 0.10, 0.06, shell, (0, -1.24, 0.47), 0.03, holes=[(x, -0.02, 0.17, 0.17, 0.084) for x in (-1.25, -0.72, 0.72, 1.25)])
    for x, y in ((-2.3, 1.38), (2.3, 1.38), (-2.3, -1.38), (2.3, -1.38), (0, -1.0)):
        screw((x, y, 0.40 if y != -1.0 else 0.47), 0.062, x + 0.4)
    a = load(render(os.path.join(tmp, "cassette.png"), 512, alpha=True))
    save(os.path.join(out, "cassette.png"), fade(a, 22))


JOBS = {"pad": pads, "stomp": stomp, "fader": faders, "cassette": cassette}
