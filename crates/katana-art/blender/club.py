"""What AMP mode adds to the gear of PC mode: a small club behind the amplifier, the raised Haze
script and the luminous lines on its cloth. The lights of the club and the lines come as grey
pictures; src/photo.rs gives them the colour of the amp type."""

import json
import os

import bpy
import numpy as np

from amps import W as AMP_W, front_light
from rooms import cabinet, persp, planks
from studio import *

# where the lamps hang, and the spot on the floor each one points at
LAMPS = [(-6.3, -2.6), (-4.2, -4.6), (-2.1, -1.2), (0.0, 0.0), (2.1, 1.2), (4.2, 4.6), (6.3, 2.6)]


def _lamp(x, to, y=2.6, z=4.35):
    """Stage lamp: black can, bright lens, a narrow cone of light."""
    at = Vector((to, -3.2, 0.0))
    way = (at - Vector((x, y, z))).normalized()
    rot = way.to_track_quat("Z", "Y").to_euler()
    can = Mat("can", (0.012, 0.012, 0.013), 0.4, 0.5)
    lathe("can", [(0.0, -0.62), (0.16, -0.60), (0.24, -0.45), (0.25, 0.0), (0.27, 0.02), (0.27, 0.10), (0.235, 0.10), (0.235, -0.02)], can, (x, y, z), 48).rotation_euler = rot
    tube("yoke", [(x - 0.3, y, z), (x - 0.3, y, z + 0.42), (x + 0.3, y, z + 0.42), (x + 0.3, y, z)], 0.025, can)
    li = bpy.data.lights.new("beam", "SPOT")
    li.energy = 4200
    li.spot_size, li.spot_blend = math.radians(16), 0.25
    li.shadow_soft_size = 0.10
    ob = bpy.data.objects.new("beam", li)
    ob.location = Vector((x, y, z)) + way * 0.16
    ob.rotation_euler = way.to_track_quat("-Z", "Y").to_euler()
    bpy.context.collection.objects.link(ob)
    lens = bpy.data.materials.new("lens")
    lens.use_nodes = True
    n = lens.node_tree.nodes
    n.clear()
    em, out = n.new("ShaderNodeEmission"), n.new("ShaderNodeOutputMaterial")
    em.inputs[1].default_value = 34
    lens.node_tree.links.new(em.outputs[0], out.inputs[0])
    me = bpy.data.meshes.new("lens")
    me.from_pydata([(0.23 * math.cos(a), 0.23 * math.sin(a), 0) for a in np.linspace(0, 2 * math.pi, 40, False)], [], [tuple(range(40))])
    me.materials.append(lens)
    disc = bpy.data.objects.new("lens", me)
    disc.location, disc.rotation_euler = Vector((x, y, z)) + way * 0.05, rot
    bpy.context.collection.objects.link(disc)


def _haze(density):
    """Thin smoke in the whole room, thicker in drifts."""
    m = bpy.data.materials.new("haze")
    m.use_nodes = True
    n, l = m.node_tree.nodes, m.node_tree.links
    n.clear()
    out, vol = n.new("ShaderNodeOutputMaterial"), n.new("ShaderNodeVolumePrincipled")
    noise, ramp, geo = n.new("ShaderNodeTexNoise"), n.new("ShaderNodeMapRange"), n.new("ShaderNodeNewGeometry")
    noise.inputs["Scale"].default_value = 0.42
    noise.inputs["Detail"].default_value = 4
    l.new(geo.outputs["Position"], noise.inputs["Vector"])
    for i, v in enumerate((0.35, 0.68, density * 0.35, density * 1.7)):
        ramp.inputs[i + 1].default_value = v
    l.new(noise.outputs[0], ramp.inputs[0])
    l.new(ramp.outputs[0], vol.inputs["Density"])
    vol.inputs["Anisotropy"].default_value = 0.35
    l.new(vol.outputs[0], out.inputs["Volume"])
    me = bpy.data.meshes.new("haze")
    x, y0, y1, z = 11, -10.5, 3.95, 9
    me.from_pydata([(sx * x, y, h) for h in (0.01, z) for y in (y0, y1) for sx in (-1, 1)], [],
                   [(0, 2, 3, 1), (4, 5, 7, 6), (0, 1, 5, 4), (2, 6, 7, 3), (0, 4, 6, 2), (1, 3, 7, 5)])
    me.materials.append(m)
    bpy.context.collection.objects.link(bpy.data.objects.new("haze", me))


def _curtain():
    """Heavy velvet in folds along the back wall."""
    m = Mat("velvet", (0.030, 0.024, 0.024), 0.85, Sheen_Weight=0.9, Sheen_Roughness=0.35)
    n = 900
    xs = np.linspace(-12, 12, n)
    ys = 4.2 + 0.17 * np.sin(xs * 7.5 + 1.3 * np.sin(xs * 0.9)) + 0.07 * np.sin(xs * 17 + 2 * np.sin(xs * 1.7))
    me = bpy.data.meshes.new("curtain")
    me.from_pydata([(x, y, 0) for x, y in zip(xs, ys)] + [(x, y, 9) for x, y in zip(xs, ys)], [], [(i, i + 1, n + i + 1, n + i) for i in range(n - 1)])
    put("curtain", me, m)


def _truss(y, z):
    steel = Mat("truss", (0.16, 0.16, 0.17), 0.35, 1.0)
    for dy, dz in ((-0.18, 0), (0.18, 0), (0, 0.32)):
        tube("rail", [(-11, y + dy, z + dz), (0, y + dy, z + dz), (11, y + dy, z + dz)], 0.04, steel)
    for i in range(-27, 27):
        x = i * 0.4
        tube("web", [(x, y - 0.18, z), (x + 0.2, y, z + 0.32), (x + 0.4, y - 0.18, z)], 0.016, steel, 2)


def _drums():
    """Kit on a riser, left of the middle and far back: shells and cymbals that catch the light."""
    dark = Mat("riser", (0.012, 0.011, 0.011), 0.6)
    box("riser", (5.0, 2.4, 0.55), dark, (4.7, 2.3, 0.275), edge=0.03)
    shell = Mat("shell", srgb(0x4A2114), 0.22, Coat_Weight=0.8, Coat_Roughness=0.08)
    skin = Mat("skin", (0.30, 0.28, 0.25), 0.6)
    hoop = chrome(0.12)
    metal = Mat("cymbal", (0.72, 0.49, 0.20), 0.24, 1.0)

    def drum(loc, r, d, rot, skin=skin):
        for name, prof, mat in (("shell", [(r, -d / 2), (r, d / 2)], shell), ("skin", [(0, d / 2 + 0.01), (r, d / 2 + 0.01)], skin),
                                ("hoop", [(r, d / 2 - 0.05), (r + 0.035, d / 2 - 0.05), (r + 0.035, d / 2 + 0.03), (r, d / 2 + 0.03)], hoop)):
            lathe(name, prof, mat, loc, 72, rot)

    drum((4.7, 1.9, 1.33), 0.78, 0.9, (math.pi / 2, 0, 0), Mat("black skin", (0.02, 0.018, 0.017), 0.35))
    for x, r, tilt in ((4.25, 0.36, 0.35), (5.15, 0.38, 0.35)):
        drum((x, 1.9, 2.45), r, 0.5, (tilt, 0, 0))
    drum((6.05, 1.9, 1.40), 0.52, 0.8, (0.05, 0, 0))
    for x, z, r, tilt in ((3.35, 3.05, 0.62, 0.30), (6.15, 3.25, 0.66, -0.26), (3.1, 2.05, 0.42, 0.05)):
        lathe("cymbal", [(0, 0.09), (0.08, 0.08), (0.12, 0.03), (r, -0.03), (r, -0.04), (0.1, 0.02)], metal, (x, 1.9, z), 96, (0.12, tilt, 0))
        tube("stand", [(x, 1.9, 0.55), (x, 1.9, (z + 0.55) / 2), (x, 1.9, z)], 0.025, hoop)


def club(out, tmp):
    """The stage of a small club at eye level, in the units of rooms.studio_room. Rendered twice:
    by the white light of the house, and by the lamps alone, which are coloured later."""
    lit = {}
    for which in ("house", "lamps"):
        reset()
        sc = bpy.context.scene
        look("AgX", "AgX - Medium High Contrast", 1.25 if which == "house" else 0.35)
        sc.cycles.volume_bounces = 1
        sc.cycles.sample_clamp_indirect = 3
        persp((0, -13.5, 3.7), (0, 0, 1.75), 46, 11.0, 0.45, 1920, 1080)
        boards = wood(srgb(0x46362B), srgb(0x1A120D), 1.0, "Y", 0.24, 0.55)
        planks(-10, 10, -11, 4.0, 0.42, boards, 0, 3, along="Y", length=(3, 7))
        _curtain()
        _truss(2.6, 4.85)
        _drums()
        cabinet(-5.7, 0.9, 0.0, 2.7, 2.65, 1.2, 0x17171A, 0x4A4236, 0.30)
        cabinet(-5.7, 0.9, 2.66, 2.6, 1.05, 1.0, 0x17171A, 0x4A4236, 0.30)
        cabinet(-7.9, 1.6, 0.0, 2.2, 3.6, 1.3, 0x101112, 0x1C1B1A, 0.42)
        metal = Mat("stand", (0.10, 0.10, 0.10), 0.3, 1.0)
        tube("pole", [(-3.5, 0.2, 0.05), (-3.5, 0.2, 2.0), (-3.5, 0.2, 3.9)], 0.035, metal)
        tube("boom", [(-4.3, 0.2, 3.5), (-3.5, 0.2, 3.9), (-2.5, 0.1, 4.4)], 0.025, metal)
        lathe("base", [(0, 0.08), (0.42, 0.06), (0.45, 0.0)], metal, (-3.5, 0.2, 0.0), 48)
        wedge = tolex(srgb(0x141416), 1.0, 1.0)
        for sx in (-1, 1):
            box("wedge", (1.7, 1.0, 0.8), wedge, (sx * 6.1, -3.6, 0.28), (0.55, 0, sx * 0.5), edge=0.05)
        _haze(0.030 if which == "lamps" else 0.010)
        for x, to in LAMPS:
            _lamp(x, to)
        world((0.010, 0.010, 0.012), 0.5)
        if which == "house":
            for ob in bpy.data.objects:
                if ob.name.startswith("beam") or ob.name.startswith("lens"):
                    ob.hide_render = True
            area((-4, -7, 8.0), (-1, 0, 1), 4.0, 250, (1, 0.88, 0.76), 2.5)
            area((8.5, -4, 5.0), (3, 1, 1), 1.6, 110, (0.70, 0.80, 1.0), 3.5)
        lit[which] = load(render(os.path.join(tmp, f"club-{which}.png"), 900 if which == "lamps" else 500))[..., :3]
    h, w, _ = lit["house"].shape
    y, x = np.mgrid[0:h, 0:w]
    d = np.hypot((x - w / 2) / (w * 0.60), (y - h * 0.52) / (h * 0.72))
    shade = (1 - 0.45 * np.clip(d, 0, 1.15) ** 2)[..., None]
    save(os.path.join(out, "club.jpg"), lit["house"] * shade, 84)
    save(os.path.join(out, "club-lamps.jpg"), np.clip((lit["lamps"] * shade).mean(-1, keepdims=True) - 0.05, 0, 1) ** 1.35 * 1.25, 84)


def script(out, tmp):
    """The Haze script (logo.json: outlines, 1 wide), cast and polished, with its shadow on the
    cloth. 660 x 300, shown at half the size and less."""
    reset()
    look("AgX", "AgX - Medium High Contrast", 0.45)
    w, h = 660, 300
    camera_flat(w, h)
    front_light(w, 0.9)
    with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "logo.json")) as f:
        rings = json.load(f)
    cu = bpy.data.curves.new("script", "CURVE")
    cu.dimensions, cu.fill_mode = "2D", "BOTH"
    cu.extrude, cu.bevel_depth, cu.bevel_resolution = 0.07, 0.030, 5
    cu.offset = -0.012
    for ring in rings:
        sp = cu.splines.new("POLY")
        sp.points.add(len(ring) - 1)
        for p, (a, b) in zip(sp.points, ring):
            p.co = (a * 5.9, b * 5.9, 0, 1)
        sp.use_cyclic_u = True
    ob = bpy.data.objects.new("script", cu)
    ob.location = (0, 0, 0.14)
    bpy.context.collection.objects.link(ob)
    cream = Mat("cream", srgb(0xE9D3AE), 0.30, 0.35, Coat_Weight=0.5, Coat_Roughness=0.12)
    cu.materials.append(cream.m)
    catcher(30)
    a = fade(load(render(os.path.join(tmp, "script.png"), 384, alpha=True)), 14)
    save(os.path.join(out, "script.png"), a)


def waves(out, tmp):
    """Luminous lines that run through the cloth from the lower middle to the right: how bright
    each point is. Drawn, not rendered: 1208 x 340, the grille of a combo. A lower grille shows the middle of it."""
    k = 2
    w, h = 1208 * k, 340 * k
    lines = np.zeros((h, w), np.float32)
    x = np.arange(w) / w
    ys = np.arange(h)[:, None]
    for bundle, (n, base, spread, amp, phase, power) in enumerate(((24, 0.42, 0.62, 0.15, 3.4, 1.0), (14, 0.22, 0.34, 0.12, 1.2, 0.60))):
        for i in range(n):
            t = i / (n - 1)
            begin = 0.30 + 0.16 * bundle + 0.05 * math.sin(i * 1.7)
            grow = np.clip((x - begin) / 0.34, 0, 1)
            grow = grow * grow * (3 - 2 * grow)
            swell = np.sin(x * 12.5 + phase + t * 0.9) + 0.35 * np.sin(x * 23.0 + phase * 1.7 - t * 0.6)
            # the lines of a bundle draw together and part again
            pinch = 0.38 + 0.62 * (0.5 + 0.5 * np.sin(x * 9.0 + phase + 0.8))
            y = (base + 0.42 * (1 - grow) + spread * t * pinch - amp * swell * grow * (1 - 0.55 * t)) * h
            bright = power * grow * (1.0 - 0.78 * t ** 0.7) * np.clip((1.0 - x) / 0.03, 0, 1)
            width = 1.15 * k * (0.55 + 0.6 * (1 - t))
            lines = np.maximum(lines, np.exp(-((ys - y) / width) ** 2) * bright)
    glow = np.zeros_like(lines)
    f = np.fft.rfft2(lines)
    fy, fx = np.fft.fftfreq(h)[:, None], np.fft.rfftfreq(w)[None, :]
    for r, g in ((5 * k, 0.9), (22 * k, 0.9)):
        glow += g * np.fft.irfft2(f * np.exp(-2 * (math.pi * r) ** 2 * (fx ** 2 + fy ** 2)), (h, w))
    # the threads of the cloth cover part of every line
    yy, xx = np.mgrid[0:h, 0:w]
    thread = 0.80 + 0.20 * np.sin(xx * 2 * math.pi / (2.5 * k)) * np.sin(yy * 2 * math.pi / (2.5 * k))
    a = np.clip(lines * thread + glow * 0.75, 0, 1)
    edge = np.clip(np.minimum(np.minimum(yy, h - 1 - yy), np.minimum(xx, w - 1 - xx)) / (10 * k), 0, 1)
    a = (a * edge).reshape(h // k, k, w // k, k).mean((1, 3))
    save(os.path.join(out, "waves.jpg"), a[..., None], 88)


JOBS = {"club": club, "script": script, "waves": waves}
