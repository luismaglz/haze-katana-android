"""The pedals of AMP mode: Haze's own series, made like its combo. A black cast box, a control
deck of brushed bronze and a pane of smoked glass, both in a gold bead. Box, deck and pane are
separate pictures, src/photo.rs puts a pedal of any size together from them and lights the graphic
behind the glass. `floor-lamps` is the light such a pedal lies in."""

import os

import bpy
import numpy as np

from amps import VOICES, piping
from bodies import MARGIN
from rooms import planks
from studio import *

RIM = 12  # px of the box around an inset, faded out when it is laid on


def _coat():
    """Black powder coat with a fine wrinkle."""
    m = Mat("coat", (0.010, 0.0097, 0.010), 0.46, Coat_Weight=0.18, Coat_Roughness=0.28)
    m.set("Normal", m.bump(m.noise(46, 3, 0.6), 0.42, 0.014))
    m.set("Roughness", m.range(m.noise(2.1, 5, 0.6), 0.3, 0.7, 0.38, 0.56))
    return m


def _lights(w, h, soft=1.0):
    """Warm key from the upper left, a long softbox whose edge lies across the box, a cool rim
    from the right."""
    s = max(w, h) / 100
    area((-0.55 * s, 0.95 * s, 1.0 * s), (0, 0, 0), 0.9 * s, 26 * s * s, (1, 0.92, 0.82), 0.5 * s)
    o = area((-0.30 * s, 0.30 * s, 1.25 * s), (-0.30 * s, 0.30 * s, 0), 0.55 * s, 4.2 * s * s * soft, (1, 0.95, 0.9), 0.16 * s)
    o.rotation_euler = (0, 0, math.radians(24))
    area((1.1 * s, -0.1 * s, 0.35 * s), (0, 0, 0), 0.2 * s, 5.0 * s * s, (0.75, 0.86, 1.0), 0.9 * s)
    world((0.07, 0.07, 0.075), 1.0)


def _box(out, tmp):
    reset()
    look("AgX", "AgX - Medium High Contrast", 0.35)
    w, h = 1240, 700
    camera_flat(w + 2 * MARGIN, h + 2 * MARGIN)
    _lights(w, h)
    floor = catcher(80)
    slab("body", w / 100, h / 100, 0.6, 0.30, _coat(), (0, 0, 0.6), 0.13, seg=10, corner=18)
    a = load(render(os.path.join(tmp, "haze-box.png"), 512, alpha=True))
    floor.hide_render = True
    cover = load(render(os.path.join(tmp, "haze-cover.png"), 64, alpha=True))[..., 3]
    save(os.path.join(out, "haze-box.jpg"), spill(a[..., :3], cover), 88)
    # silhouette above the shadow, as bodies.py has it
    shade = np.where(cover > 0.98, 0, np.clip((a[..., 3] - cover) / np.maximum(1 - cover, 0.02), 0, 1))
    hh, ww = cover.shape
    yy, xx = np.mgrid[0:hh, 0:ww]
    b = np.clip(np.minimum(np.minimum(xx, ww - 1 - xx), np.minimum(yy, hh - 1 - yy)) / MARGIN * 1.25, 0, 1)
    shade = spill(shade[..., None], (cover < 0.02).astype(np.float32), 6)[..., 0] * (cover < 0.98)
    save(os.path.join(out, "haze-box-a.png"), np.concatenate([cover, shade * b * b * (3 - 2 * b)], 0)[..., None])


def _inset(name, w, h, deep, fill):
    """An opening of `w` x `h` px in the box with a gold bead around it."""

    def job(out, tmp):
        reset()
        look("AgX", "AgX - Medium High Contrast", 0.35)
        camera_flat(w + 2 * RIM, h + 2 * RIM)
        _lights(w, max(h, 700), 0.06 if fill is _pane else 1.0)
        iw, ih = w / 100, h / 100
        slab("top", iw + 4, ih + 4, 0.6, 0.1, _coat(), (0, 0, 0), 0.02, holes=[(0, 0, iw, ih, 0.10)])
        fill(iw, ih, deep)
        gold = Mat("bead", srgb(VOICES["haze"][3]), 0.30, 1.0)
        gold.set("Roughness", gold.range(gold.noise(9, 3), 0.3, 0.7, 0.22, 0.42))
        piping(iw - 0.05, ih - 0.05, 0, 0, -0.012, gold, 0.026)
        a = load(render(os.path.join(tmp, f"{name}.png"), 512))
        save(os.path.join(out, f"{name}.jpg"), a[..., :3], 90)

    return job


def _bronze(w, h, z):
    m = brushed(srgb(VOICES["haze"][4]), 0.38, 0.9)
    slab("deck", w - 0.03, h - 0.03, 0.05, 0.05, m, (0, 0, -z), 0.012)


def _pane(w, h, z):
    """Smoked glass over black: only what it mirrors shows."""
    m = Mat("glass", (0.0035, 0.0035, 0.004), 0.06, Coat_Weight=1.0, Coat_Roughness=0.03)
    box("pane", (w, h, 0.02), m, (0, 0, -z))


def lamps(out, tmp):
    """Two low lamps rake over the boards of rooms.stage_floor: their light alone, grey."""
    reset()
    look("AgX", "AgX - Medium High Contrast", 0.35)
    camera_flat(1920, 1200)
    boards = wood(srgb(0x8A7768), srgb(0x4A3B30), 0.55, "X", 0.36, 0.45, ring=1.6)
    planks(-11, 11, -7, 7, 1.32, boards, 0, 11, gap=0.035, length=(7, 13), thick=0.2)
    for x, y, tx, ty, e in ((-12, 8.5, -3.6, 0.4, 9500), (12, 8.5, 3.6, 0.4, 9500)):
        li = bpy.data.lights.new("spot", "SPOT")
        li.energy, li.spot_size, li.spot_blend, li.shadow_soft_size = e, math.radians(62), 1.0, 0.5
        ob = bpy.data.objects.new("spot", li)
        ob.location = (x, y, 5.5)
        aim(ob, (tx, ty, 0))
        bpy.context.collection.objects.link(ob)
    world((0, 0, 0), 0.0)
    a = load(render(os.path.join(tmp, "floor-lamps.png"), 500))[..., :3].mean(-1, keepdims=True)
    save(os.path.join(out, "floor-lamps.jpg"), a, 82)


JOBS = {
    "haze-box": _box,
    "haze-deck": _inset("haze-deck", 1160, 420, 0.055, _bronze),
    "haze-glass": _inset("haze-glass", 1160, 420, 0.12, _pane),
    "floor-lamps": lamps,
}
