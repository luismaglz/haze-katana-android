"""Enclosures that take their colours from the gear table at run time.

A body is rendered twice, painted white and painted black. The difference is what the paint
reflects (`D`, to be multiplied by a colour), the black one is the gloss on top of it (`S`). Both go
into one grey JPEG, D above S, with the silhouette and its shadow as a grey PNG next to it. The
interface cuts them to size (src/photo.rs)."""

import os

import bpy
import numpy as np

from studio import *

MARGIN = 72  # px around the body for its shadow


def lights(w, h, power=1.0):
    """Big source at the upper left; a long softbox overhead whose edge runs diagonally over the
    gloss of the paint; a cool rim from the right."""
    s = max(w, h) / 100
    area((-0.55 * s, 0.95 * s, 1.0 * s), (0, 0, 0), 0.9 * s, 24 * s * s * power, (1, 1, 1), 0.5 * s)
    o = area((-0.34 * s, 0.27 * s, 1.25 * s), (-0.34 * s, 0.27 * s, 0), 0.50 * s, 2.6 * s * s * power, (1, 1, 1), 0.16 * s)
    o.rotation_euler = (0, 0, math.radians(24))
    area((1.1 * s, -0.1 * s, 0.35 * s), (0, 0, 0), 0.2 * s, 2.6 * s * s * power, (1, 1, 1), 0.9 * s)
    world((0.10, 0.10, 0.10), 1.0)


def edge_wear(m, w, h, size, amount):
    """1 where the paint has gone from an edge: noise against the distance to the border."""
    c = m.node("TexCoord")
    sep = m.node("SeparateXYZ")
    m.t.links.new(c.outputs["Object"], sep.inputs[0])
    dx = m.math("SUBTRACT", w / 200, m.math("ABSOLUTE", sep.outputs[0]))
    dy = m.math("SUBTRACT", h / 200, m.math("ABSOLUTE", sep.outputs[1]))
    d = m.math("MINIMUM", dx, dy)
    n = m.noise(7, 6, 0.62)
    k = m.math("SUBTRACT", n, m.math("MULTIPLY", d, 1 / size))
    return m.range(k, amount, amount + 0.03, 0, 1)


def body_mat(kind, w, h, white):
    c = (1, 1, 1) if white else (0, 0, 0)
    if kind == "panel":
        m = brushed((1, 1, 1), 0.36, 1.0)
        # keep the hairlines, take the colour away for the black pass
        if not white:
            m = Mat("p0", (0, 0, 0), 0.35, 0.0, Coat_Weight=0.22, Coat_Roughness=0.2)
        else:
            m.set("Coat Weight", 0.22)
            m.set("Coat Roughness", 0.2)
        return m
    if kind == "cast":
        m = Mat("p", c, 0.34, 0.0, Coat_Weight=0.7, Coat_Roughness=0.07)
        peel, wear, size = m.noise(17, 2, 0.45), 0.50, 0.55
        nrm = m.bump(peel, 0.10, 0.010)
    else:
        # wrinkle-free powder coat: matt and grainy
        m = Mat("p", c, 0.46, 0.0, Coat_Weight=0.15, Coat_Roughness=0.3)
        peel, wear, size = m.noise(42, 3, 0.6), 0.53, 0.45
        nrm = m.bump(peel, 0.30, 0.012)
    m.set("Normal", nrm)
    if kind == "cast":
        m.set("Coat Normal", nrm)
    k = edge_wear(m, w, h, size, wear)
    metal = Mat("bare", (0.62, 0.61, 0.60), 0.35, 1.0)
    # bare metal under the chips, in the same tree
    p2 = m.node("BsdfPrincipled", ins={"Base Color": (0.55, 0.54, 0.53, 1), "Metallic": 1.0, "Roughness": 0.38})
    mix = m.node("MixShader")
    m.t.links.new(k, mix.inputs[0])
    m.t.links.new(m.p.outputs[0], mix.inputs[1])
    m.t.links.new(p2.outputs[0], mix.inputs[2])
    m.t.links.new(mix.outputs[0], m.out.inputs[0])
    # smudges and fine scratches break the gloss
    sm = m.noise(2.3, 6, 0.65)
    m.set("Coat Roughness", m.range(sm, 0.35, 0.7, 0.05 if kind == "cast" else 0.25, 0.22 if kind == "cast" else 0.4))
    return m


def grey(a):
    return a[..., :3].mean(-1)


def planes(out, name, layers, cover, total, soften=1.0):
    """`layers` (linear light, the last one gloss) one above the other in a grey JPEG, as square
    roots with 1.0 at half of full scale (the gloss at a quarter). Beside it a grey PNG: the
    silhouette above the shadow."""
    solid = cover > 0.98
    first = layers[0][solid]
    ref = np.median(first[first > 0.15 * np.percentile(first, 99)])
    print(name, 'levels', [round(float(np.percentile(v[solid], 90) / ref), 3) for v in layers])
    enc = []
    for i, v in enumerate(layers):
        v = np.clip(v, 0, None) / np.maximum(cover, 0.02) / ref
        if i < len(layers) - 1:
            v = v**soften / 2
        enc.append(spill(np.sqrt(np.clip(v, 0, 1))[..., None], cover)[..., 0])
    save(os.path.join(out, f"{name}.jpg"), np.concatenate(enc, 0)[..., None], 86)
    h, w = cover.shape
    shade = np.clip((total - cover) / np.maximum(1 - cover, 0.02), 0, 1) * (cover < 0.98)
    shade = spill(shade[..., None], (cover < 0.02).astype(np.float32), 6)[..., 0]
    yy, xx = np.mgrid[0:h, 0:w]
    b = np.minimum(np.minimum(xx, w - 1 - xx), np.minimum(yy, h - 1 - yy)) / MARGIN
    b = np.clip(b * 1.25, 0, 1)
    shade = np.where(solid, 0, shade * b * b * (3 - 2 * b))
    save(os.path.join(out, f"{name}-a.png"), np.concatenate([cover, shade], 0)[..., None])


def body(kind, w, h, r, edge, depth):
    def job(out, tmp):
        passes = []
        for white in (True, False):
            reset()
            look("Standard")
            camera_flat(w + 2 * MARGIN, h + 2 * MARGIN)
            lights(w, h)
            catcher(80)
            m = body_mat(kind, w, h, white)
            slab("body", w / 100, h / 100, depth, r / 100, m, (0, 0, depth), edge / 100, seg=8, corner=16)
            p = render(os.path.join(tmp, f"{kind}-{white}.exr"), 384, alpha=True, hdr=True)
            passes.append(load(p))
        # the silhouette alone, to tell the body from its shadow
        bpy.data.objects["floor"].hide_render = True
        cover = np.clip(load(render(os.path.join(tmp, "cover.exr"), 64, alpha=True, hdr=True))[..., 3], 0, 1)
        full, gloss = passes
        planes(out, kind, [grey(full) - grey(gloss), grey(gloss)], cover, np.clip(full[..., 3], 0, 1), 0.72 if kind == "panel" else 1.0)

    return job


JOBS = {
    "cast": body("cast", 1240, 700, 26, 10, 0.55),
    "box": body("box", 1240, 700, 9, 5, 0.50),
    "panel": body("panel", 1240, 260, 5, 3, 0.10),
}
