"""Knobs, footswitch, lamps, slide switch, screws, sockets: what moves or lights on top of a body.
All are seen straight from above with a shadow that is alpha only, so they lie on any colour."""

import math
import os

import bpy
import numpy as np

from studio import *

FRAMES = 91  # 270 degrees in steps of three
KNOB = 128


def knob_scene(style):
    """The body takes 70 % of the frame, like the drawn knobs it replaces."""
    reset()
    look("AgX", "AgX - Medium High Contrast", 0.35)
    camera_flat(KNOB, KNOB)
    rig_top(1.28, 0.95)
    catcher(8)
    r = KNOB / 100 * 0.35
    pivot = bpy.data.objects.new("pivot", None)
    bpy.context.collection.objects.link(pivot)
    white = Mat("line", (0.86, 0.84, 0.78), 0.45)
    ink = Mat("ink", (0.008, 0.007, 0.006), 0.5)
    parts = []
    if style == "black":
        skirt = Mat("bakelite", (0.014, 0.013, 0.013), 0.24, Coat_Weight=0.5, Coat_Roughness=0.08)
        prof = [(0, 0.40), (r * 0.40, 0.397), (r * 0.62, 0.385), (r * 0.74, 0.355), (r * 0.80, 0.30), (r * 0.86, 0.16),
                (r * 0.94, 0.07), (r * 0.985, 0.045), (r, 0.02), (r, 0.004)]
        parts.append(lathe("k", prof, skirt, n=480, flute=(16, 0.028, r * 0.70), smooth=30))
        # white index line, set in from the crown to the skirt
        parts.append(box("line", (0.040, r * 0.50, 0.02), white, (0, r * 0.44, 0.3905), edge=0.006))
        parts.append(ribbon("line2", prof[3:8], 0.040, white))
    else:
        cream = style == "cream"
        body = (Mat("cream", (0.70, 0.56, 0.36), 0.30, Coat_Weight=0.4, Coat_Roughness=0.1, Subsurface_Weight=0.15)
                if cream else Mat("bakelite", (0.016, 0.015, 0.015), 0.26, Coat_Weight=0.4, Coat_Roughness=0.1))
        prof = [(r * 0.70, 0.330), (r * 0.735, 0.345), (r * 0.775, 0.345), (r * 0.81, 0.325), (r * 0.86, 0.17),
                (r * 0.93, 0.085), (r * 0.985, 0.055), (r, 0.03), (r, 0.004)]
        parts.append(lathe("k", prof, body, n=480, flute=(24, 0.022, r * 0.79), smooth=30))
        metal = spun((0.93, 0.70, 0.36), 0.24) if cream or style == "gold" else spun((0.83, 0.82, 0.80), 0.26)
        parts.append(lathe("cap", [(0, 0.338), (r * 0.60, 0.338), (r * 0.66, 0.335), (r * 0.70, 0.325), (r * 0.705, 0.30)], metal, n=160))
        parts.append(box("line", (0.036, r * 0.44, 0.012), ink, (0, r * 0.42, 0.3375), edge=0.004))
        parts.append(ribbon("line2", prof[2:7], 0.036, ink if cream else white))
    for p in parts:
        p.parent = pivot
    return pivot


def knobs(out, tmp, style):
    pivot = knob_scene(style)
    frames = []
    for i in range(FRAMES):
        pivot.rotation_euler.z = -math.radians(-135 + 270 * i / (FRAMES - 1))
        p = render(os.path.join(tmp, f"k-{style}-{i:03}.png"), 96, alpha=True)
        frames.append(settle(load(p), 0.71, 0.75))
    pack(os.path.join(out, f"knob-{style}.pak"), frames, tmp)


def hexagon(r, depth, mat, loc, edge=0.03, turn=0.0):
    pts = [(r * math.cos(math.radians(60 * i) + turn), r * math.sin(math.radians(60 * i) + turn)) for i in range(6)]
    me = bpy.data.meshes.new("hex")
    top = [(x, y, 0) for x, y in pts]
    bot = [(x, y, -depth) for x, y in pts]
    me.from_pydata(top + bot, [], [tuple(range(6)), tuple(range(11, 5, -1))] + [(i, i + 6, (i + 1) % 6 + 6, (i + 1) % 6) for i in range(6)])
    me.update()
    ob = put("hex", me, mat, loc)
    bevel(ob, edge, 4)
    return ob


def footswitch(out, tmp):
    for state in ("up", "down"):
        reset()
        look("AgX", "AgX - Medium High Contrast", 0.25)
        camera_flat(168, 168)
        rig_top(1.68, 0.9)
        catcher(8)
        steel = chrome(0.10)
        z = 0.0 if state == "up" else -0.10
        # washer, hex nut, threaded collar, plunger
        lathe("washer", [(0.30, 0.035), (0.575, 0.035), (0.595, 0.022), (0.595, 0)], Mat("w", (0.55, 0.55, 0.54), 0.3, 1.0), n=96)
        hexagon(0.555, 0.18, steel, (0, 0, 0.20), 0.045, 0.26)
        prof = []
        for i in range(7):
            prof += [(0.405, 0.40 - i * 0.03), (0.425, 0.385 - i * 0.03)]
        lathe("collar", [(0.335, 0.375), (0.35, 0.40)] + prof, Mat("t", (0.5, 0.49, 0.47), 0.25, 1.0), n=96)
        lathe("dark", [(0, 0.30), (0.345, 0.30)], Mat("d", (0.01, 0.01, 0.01), 0.6))
        dome = [(0, 0.66), (0.08, 0.658), (0.16, 0.648), (0.23, 0.624), (0.285, 0.585), (0.318, 0.53), (0.324, 0.47), (0.324, 0.25)]
        lathe("plunger", [(r, h + z) for r, h in dome], steel, n=128)
        p = render(os.path.join(tmp, f"foot-{state}.png"), 256, alpha=True)
        save(os.path.join(out, f"foot-{state}.png"), settle(load(p), 0.72, 0.76))


LAMPS = {"off": None, "red": (1.0, 0.035, 0.02), "green": (0.05, 1.0, 0.16), "yellow": (1.0, 0.42, 0.03), "blue": (0.06, 0.32, 1.0)}


def lamps(out, tmp):
    """Panel lamp: bezel, faceted glass, and the light it throws on its surroundings (`glow`)."""
    for name, c in LAMPS.items():
        reset()
        look("Standard")
        camera_flat(96, 96)
        rig_top(0.96, 0.5)
        catcher(6)
        lathe("bezel", [(0.255, 0.10), (0.275, 0.135), (0.31, 0.135), (0.345, 0.10), (0.36, 0.05), (0.375, 0.0)], chrome(0.12), n=96)
        tint = c or (0.30, 0.018, 0.012)
        g = Mat("glass", tint, 0.06, 0.0, Transmission_Weight=0.0, Coat_Weight=1.0, Coat_Roughness=0.03)
        if c:
            g.set("Emission Color", (*c, 1))
            facing = g.node("LayerWeight", ins={0: 0.35})
            g.set("Emission Strength", g.range(facing.outputs[1], 0.0, 0.8, 1.9, 0.45))
        else:
            g.set("Base Color", (0.10, 0.012, 0.010, 1))
        lathe("lens", [(0, 0.27), (0.07, 0.262), (0.14, 0.235), (0.20, 0.185), (0.24, 0.12), (0.26, 0.06)], g, n=96)
        p = render(os.path.join(tmp, f"lamp-{name}.png"), 256, alpha=True)
        a = settle(load(p), 0.79, 0.8)
        if c:
            # light added around the glass: a halo with alpha, stronger towards the lamp
            h, w, _ = a.shape
            y, x = np.mgrid[0:h, 0:w]
            d = np.hypot(x - w / 2 + 0.5, y - h / 2 + 0.5) / (w / 2)
            glow = np.clip(1 - d, 0, 1) ** 2.2 * 0.75
            rgb = np.array([min(1.0, v ** (1 / 2.2) * 0.8 + 0.2) for v in c], np.float32)
            al = a[..., 3:4]
            na = al + glow[..., None] * (1 - al)
            a[..., :3] = (a[..., :3] * al + rgb * glow[..., None] * (1 - al)) / np.maximum(na, 1e-4)
            a[..., 3:4] = na
        save(os.path.join(out, f"lamp-{name}.png"), a)


def slide(out, tmp):
    for state in ("off", "on"):
        reset()
        look("AgX", "AgX - Medium High Contrast", 0.3)
        camera_flat(128, 72)
        rig_top(1.28, 0.95)
        catcher(6)
        plate = Mat("plate", (0.55, 0.54, 0.52), 0.3, 1.0)
        slab("plate", 1.12, 0.56, 0.05, 0.07, plate, (0, 0, 0.05), 0.012, holes=[(0, 0, 0.90, 0.34, 0.04)])
        box("well", (0.94, 0.38, 0.01), Mat("well", (0.012, 0.012, 0.012), 0.6), (0, 0, 0.004))
        # a red stripe shows beside the lever when it is on
        if state == "on":
            box("mark", (0.36, 0.26, 0.012), Mat("mark", (0.62, 0.02, 0.015), 0.5, Emission_Color=(1, 0.03, 0.02, 1), Emission_Strength=0.5), (-0.24, 0, 0.012))
        x = 0.22 if state == "on" else -0.22
        lever = Mat("lever", (0.035, 0.034, 0.033), 0.32, Coat_Weight=0.3)
        box("lever", (0.42, 0.32, 0.17), lever, (x, 0, 0.095), edge=0.03)
        for i in range(5):
            box("rib", (0.024, 0.27, 0.03), lever, (x - 0.12 + i * 0.06, 0, 0.185), edge=0.008)
        p = render(os.path.join(tmp, f"slide-{state}.png"), 256, alpha=True)
        save(os.path.join(out, f"slide-{state}.png"), load(p))


def small(out, tmp):
    reset()
    look("AgX", "AgX - Medium High Contrast", 0.2)
    camera_flat(36, 36)
    rig_top(0.36, 0.9)
    catcher(4)
    screw((0, 0, 0.012), 0.125, 0.45)
    save(os.path.join(out, "screw.png"), settle(load(render(os.path.join(tmp, "screw.png"), 256, alpha=True)), 0.72))

    # socket in its plate, for both ends of the signal strip
    reset()
    look("AgX", "AgX - Medium High Contrast", 0.1)
    camera_flat(148, 180)
    rig_top(1.8, 0.8)
    catcher(8)
    slab("plate", 1.26, 1.62, 0.10, 0.14, paint((0.030, 0.029, 0.028), 0.0, 0.42, 0.2), (0, 0, 0.10), 0.03)
    steel = chrome(0.14)
    c = (0, 0.30)
    lathe("w", [(0.2, 0.03), (0.43, 0.03), (0.45, 0.0)], Mat("w", (0.5, 0.5, 0.49), 0.3, 1.0), (*c, 0.10))
    ob = hexagon(0.40, 0.12, steel, (*c, 0.24), 0.035, 0.1)
    lathe("ring", [(0.20, 0.26), (0.215, 0.30), (0.27, 0.30), (0.29, 0.27), (0.29, 0.1)], steel, (*c, 0.02))
    lathe("hole", [(0, 0.255), (0.215, 0.27)], Mat("d", (0.002, 0.002, 0.002), 0.9), (*c, 0.02))
    for x in (-0.50, 0.50):
        screw((x, -0.66, 0.10), 0.05, x)
    save(os.path.join(out, "socket.png"), load(render(os.path.join(tmp, "socket.png"), 256, alpha=True)))
