"""Backdrops and what stands around the gear: the studio room behind amps, cabinets and racks, the
floor that pedals lie on, the board of the signal strip, the rack case, the microphone, cables."""

import os
import random

import bpy
import numpy as np

from studio import *


def persp(loc, at, fov, focus, fstop, w, h):
    cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam"))
    bpy.context.collection.objects.link(cam)
    sc = bpy.context.scene
    sc.camera = cam
    cam.location = loc
    aim(cam, at)
    cam.data.angle = math.radians(fov)
    cam.data.dof.use_dof = True
    cam.data.dof.focus_distance = focus
    cam.data.dof.aperture_fstop = fstop
    sc.render.resolution_x, sc.render.resolution_y = w, h
    return cam


def planks(x0, x1, y0, y1, width, mat, z=0.0, seed=1, gap=0.012, along="X", length=(2.2, 4.5), thick=0.05):
    rnd = random.Random(seed)
    a0, a1, b0, b1 = (x0, x1, y0, y1) if along == "X" else (y0, y1, x0, x1)
    b = b0
    while b < b1:
        a = a0 - rnd.random() * length[1]
        while a < a1:
            ln = rnd.uniform(*length)
            c = (a + ln / 2, b + width / 2, z - thick / 2 + rnd.uniform(-0.004, 0.004))
            size = (ln - gap, width - gap, thick)
            if along == "Y":
                c, size = (c[1], c[0], c[2]), (size[1], size[0], size[2])
            box("plank", size, mat, c, (rnd.uniform(-0.002, 0.002), rnd.uniform(-0.002, 0.002), 0), edge=min(0.012, width * 0.05), seg=2)
            a += ln
        b += width


def rug(w, d, loc, rot=0.0):
    """Woven rug: border bands and a repeating medallion field in worn reds and blues."""
    m = Mat("rug", (0.2, 0.03, 0.02), 0.95, Sheen_Weight=0.4)
    c = m.coord((1, 1, 1))
    sep = m.node("SeparateXYZ")
    m.t.links.new(c, sep.inputs[0])
    ax = m.math("DIVIDE", m.math("ABSOLUTE", sep.outputs[0]), w / 2)
    ay = m.math("DIVIDE", m.math("ABSOLUTE", sep.outputs[1]), d / 2)
    # distance to the border in units
    bx = m.math("MULTIPLY", m.math("SUBTRACT", 1.0, ax), w / 2)
    by = m.math("MULTIPLY", m.math("SUBTRACT", 1.0, ay), d / 2)
    e = m.math("MINIMUM", bx, by)
    red, blue, cream, dark = srgb(0x6A211C), srgb(0x24324A), srgb(0xB59A6C), srgb(0x2A1512)
    # lozenges inside lozenges: triangle waves along both axes, stepped like knots
    step = 0.035 * max(1.0, d / 4)
    qx = m.math("MULTIPLY", m.math("FLOOR", m.math("DIVIDE", sep.outputs[0], step)), step)
    qy = m.math("MULTIPLY", m.math("FLOOR", m.math("DIVIDE", sep.outputs[1], step)), step)

    def lozenge(size, kx=1.0):
        tx = m.math("PINGPONG", m.math("MULTIPLY", qx, kx), size)
        ty = m.math("PINGPONG", qy, size)
        return m.math("DIVIDE", m.math("ADD", tx, ty), 2 * size)

    field = lozenge(0.62 * max(1.0, d / 4), 0.62)
    motif = m.ramp(field, [(0.0, cream), (0.07, cream), (0.08, blue), (0.20, blue), (0.21, dark), (0.24, dark), (0.25, cream), (0.29, cream),
                           (0.30, red), (0.62, red), (0.63, dark), (0.67, dark), (0.68, blue), (0.80, blue), (0.81, cream), (0.85, cream), (0.86, red)])
    border = m.ramp(lozenge(0.26 * max(1.0, d / 4)), [(0.0, red), (0.2, red), (0.21, cream), (0.30, cream), (0.31, dark), (0.6, dark), (0.61, blue), (0.85, blue), (0.86, cream)])
    for r in (motif, border):
        r.node.color_ramp.interpolation = "CONSTANT"
    s = max(1.0, d / 4)
    col = m.mix(m.math("LESS_THAN", e, 0.62 * s), motif, border)
    for a, b, cc in ((0.62, 0.67, cream), (0.67, 0.72, dark), (0.12, 0.16, cream), (0.0, 0.12, red)):
        inside = m.math("MULTIPLY", m.math("GREATER_THAN", e, a * s), m.math("LESS_THAN", e, b * s))
        col = m.mix(inside, col, cc)
    worn = m.range(m.noise(1.6 / s, 5, 0.65), 0.35, 0.75, 0.55, 1.1)
    col = m.mix(1.0, col, worn, "MULTIPLY")
    pile = m.noise(90 / s, 3, 0.8)
    m.set("Base Color", m.mix(1.0, col, m.range(pile, 0.3, 0.7, 0.55, 1.2), "MULTIPLY"))
    m.set("Normal", m.bump(pile, 0.8, 0.03))
    return box("rug", (w, d, 0.05), m, (loc[0], loc[1], loc[2] + 0.02), (0, 0, rot), edge=0.02)


def cabinet(x, y, z, w, h, d, skin, cloth, turn=0.0):
    """Stand-in cabinet or combo for the background, facing -Y."""
    root = bpy.data.objects.new("r", None)
    bpy.context.collection.objects.link(root)
    root.location, root.rotation_euler = (x, y, z), (0, 0, turn)
    sk = tolex(srgb(skin), 1.0, 1.0)
    parts = [box("shell", (w, d, h), sk, (0, d / 2, h / 2), edge=0.06, seg=4)]
    cl = weave(srgb(cloth), tuple(v * 0.2 for v in srgb(cloth)), 0.03, tuple(min(1, v * 2.2) for v in srgb(cloth)))
    g = box("grille", (w - 0.24, h - 0.24, 0.02), cl, (0, -0.006, h / 2), (math.pi / 2, 0, 0))
    parts.append(g)
    brass = Mat("pipe", srgb(0xC9A96A), 0.4, 0.7)
    for sx, sz, dx, dz in ((w - 0.22, 0.03, 0, (h - 0.24) / 2), (w - 0.22, 0.03, 0, -(h - 0.24) / 2), (0.03, h - 0.22, (w - 0.24) / 2, 0), (0.03, h - 0.22, -(w - 0.24) / 2, 0)):
        parts.append(box("pipe", (sx, 0.04, sz), brass, (dx, -0.015, h / 2 + dz), edge=0.012))
    for p in parts:
        p.parent = root
    return root


def studio_room(out, tmp):
    """Live room at eye level: slatted wall, felt absorbers, boards, a rug, amps at the sides. The
    middle stays quiet, that is where the gear stands. Units are metres here x 2."""
    reset()
    look("AgX", "AgX - Medium High Contrast", 0.75)
    W, H = 1920, 1080
    persp((0, -13.5, 2.5), (0, 0, 1.95), 46, 9.0, 0.30, W, H)
    floor = wood(srgb(0x5C4230), srgb(0x2A1B11), 1.0, "Y", 0.30, 0.5)
    planks(-9, 9, -10, 4.0, 0.42, floor, 0, 3, along="Y", length=(3, 7))
    # wall: battens in front of black felt, lit from above
    box("felt", (24, 0.1, 9), Mat("felt", (0.010, 0.009, 0.008), 1.0), (0, 4.3, 4.5))
    slat = _slat_wood()
    for i in range(-46, 47):
        x = i * 0.21
        if abs(abs(x) - 4.55) < 1.45:
            continue
        box("slat", (0.135, 0.12, 9), slat, (x, 4.15, 4.5), edge=0.018, seg=2)
    for sx in (-1, 1):
        fabric = Mat("fabric", srgb(0x37322E), 0.95, Sheen_Weight=0.5)
        n = fabric.noise(60, 3, 0.8)
        fabric.set("Normal", fabric.bump(n, 0.6, 0.03))
        for k in range(3):
            box("panel", (2.55, 0.28, 2.0), fabric, (sx * 4.55, 4.05, 1.5 + k * 2.1), edge=0.07, seg=4)
    box("skirt", (24, 0.10, 0.34), Mat("skirt", srgb(0x2C1C12), 0.4), (0, 3.98, 0.17), edge=0.03)
    rug(9.5, 6.0, (0, -1.6, 0.0))
    # left: a stack; right: a combo on a case, a guitar stand and a lamp
    cabinet(-5.6, 0.9, 0.0, 2.7, 2.65, 1.2, 0x33241C, 0x7D6A45, 0.32)
    cabinet(-5.6, 0.9, 2.66, 2.6, 1.05, 1.0, 0x33241C, 0x7D6A45, 0.32)
    cabinet(5.7, 0.7, 0.0, 2.4, 2.1, 1.1, 0x1D2A33, 0x7C8489, -0.36)
    cabinet(5.8, 0.9, 2.11, 2.1, 1.5, 0.9, 0x5E2A22, 0xA08A62, -0.30)
    # microphone stand in the half dark
    metal = Mat("stand", (0.10, 0.10, 0.10), 0.3, 1.0)
    tube("pole", [(-3.4, 2.6, 0.05), (-3.4, 2.6, 2.0), (-3.4, 2.6, 3.9)], 0.035, metal)
    tube("boom", [(-4.2, 2.6, 3.5), (-3.4, 2.6, 3.9), (-2.2, 2.55, 4.45)], 0.025, metal)
    lathe("base", [(0, 0.08), (0.42, 0.06), (0.45, 0.0)], metal, (-3.4, 2.6, 0.06), 48)
    # lights: a warm wash down the wall, a soft key, a cool door on the right
    for x in (-6.4, -2.2, 0, 2.2, 6.4):
        a = area((x, 3.2, 7.4), (x, 4.2, 1.5), 0.7, 62 if x else 120, (1, 0.76, 0.54), 0.3, spread=95)
        a.visible_glossy = False
    area((-4, -6, 8.5), (0, 0, 0), 4.0, 210, (1, 0.88, 0.74), 2.5)
    area((8.5, -4, 4.5), (3, 1, 1), 1.6, 160, (0.55, 0.72, 1.0), 3.5)
    world((0.02, 0.018, 0.016), 0.6)
    a = load(render(os.path.join(tmp, "room.png"), 700))
    # paler and darker towards the sides: the gear in the middle has to be the brightest thing
    h, w, _ = a.shape
    y, x = np.mgrid[0:h, 0:w]
    d = np.hypot((x - w / 2) / (w * 0.56), (y - h * 0.52) / (h * 0.68))
    grey = a[..., :3].mean(-1, keepdims=True)
    a[..., :3] = (grey + (a[..., :3] - grey) * 0.72) * (1 - 0.52 * np.clip(d, 0, 1.15) ** 2)[..., None]
    save(os.path.join(out, "room.jpg"), a[..., :3], 84)


def _slat_wood():
    m = Mat("slat", (0.3, 0.15, 0.07), 0.42, Coat_Weight=0.2, Coat_Roughness=0.3)
    info = m.node("ObjectInfo")
    v = m.coord((1, 1, 0.06))
    off = m.node("VectorMath", operation="MULTIPLY_ADD", ins={1: (37.0, 53.0, 19.0)})
    m.t.links.new(info.outputs["Random"], off.inputs[0])
    m.t.links.new(v, off.inputs[2])
    n = m.noise(16, 5, 0.65, off.outputs[0], 0.4)
    col = m.ramp(n, [(0.3, srgb(0x2A1C13)), (0.55, srgb(0x4A3425)), (0.75, srgb(0x644A35))])
    m.set("Base Color", m.mix(1.0, col, m.range(info.outputs["Random"], 0, 1, 0.6, 1.15), "MULTIPLY"))
    m.set("Normal", m.bump(n, 0.2, 0.02))
    return m


def stage_floor(out, tmp):
    """Straight down on worn stage boards and the edge of a rug: pedals lie here."""
    reset()
    look("AgX", "AgX - Medium High Contrast", 0.35)
    W, H = 1920, 1200
    camera_flat(W, H)
    boards = wood(srgb(0x4E3B2D), srgb(0x20160F), 0.55, "X", 0.42, 0.25, ring=1.6)
    planks(-11, 11, -7, 7, 1.32, boards, 0, 11, gap=0.035, length=(7, 13), thick=0.2)
    # nails, two by two
    nail = Mat("nail", (0.10, 0.09, 0.08), 0.45, 0.8)
    rnd = random.Random(5)
    for j in range(11):
        for x in (-7.4, -0.4, 6.9):
            for dy in (0.32, 1.0):
                lathe("nail", [(0, 0.012), (0.045, 0.010), (0.055, 0.0)], nail, (x + rnd.uniform(-0.05, 0.05), -7 + j * 1.32 + dy, 0.0), 20)
    area((-9, 11, 13), (-1, 1, 0), 7, 5200, (1, 0.84, 0.66), 4)
    area((13, -2, 7), (0, 0, 0), 2.5, 700, (0.62, 0.76, 1), 7)
    world((0.03, 0.028, 0.026), 1.0)
    a = load(render(os.path.join(tmp, "floor.png"), 500))
    h, w, _ = a.shape
    y, x = np.mgrid[0:h, 0:w]
    d = np.hypot((x - w / 2) / (w * 0.62), (y - h / 2) / (h * 0.66))
    a[..., :3] *= (1 - 0.62 * np.clip(d, 0, 1.2) ** 2.2)[..., None]
    save(os.path.join(out, "floor.jpg"), a[..., :3], 82)


def strip_board(out, tmp):
    """Carpeted pedalboard under the gear of the signal strip, seen from above."""
    reset()
    look("AgX", "AgX - Medium High Contrast", 0.0)
    camera_flat(1920, 250)
    m = Mat("carpet", (0.030, 0.029, 0.029), 0.95, Sheen_Weight=0.6, Sheen_Roughness=0.4)
    n = m.noise(40, 6, 0.85)
    m.set("Normal", m.bump(n, 1.0, 0.10))
    m.set("Base Color", m.mix(1.0, (0.036, 0.034, 0.033), m.range(n, 0.3, 0.7, 0.35, 1.5), "MULTIPLY"))
    box("carpet", (22, 6, 0.1), m, (0, 0, -0.05))
    area((-7, 6, 5), (-2, 0, 0), 6, 900, (1, 0.93, 0.85), 2)
    area((9, 4, 5), (4, 0, 0), 4, 380, (0.85, 0.92, 1), 2)
    world((0.05, 0.05, 0.05), 1.0)
    a = load(render(os.path.join(tmp, "strip.png"), 400))
    save(os.path.join(out, "strip.jpg"), a[..., :3], 80)


def rack_case(out, tmp):
    """Rack case from the front: covered shell with metal corners, steel rails, dark inside."""
    from amps import corners, front_light
    reset()
    look("AgX", "AgX - Medium High Contrast", 0.25)
    pw, ph, m = 1240, 700, 40
    w, h = pw / 100, ph / 100
    camera_flat(pw + 2 * m, ph + 2 * m, lens_distance=70)
    front_light(pw, 0.8)
    slab("shell", w, h, 2.0, 0.14, tolex(srgb(0x1D1C1B), 0.9), edge=0.05, holes=[(0, 0, w - 0.28, h - 0.28, 0.03)])
    box("back", (w, h, 0.05), Mat("in", (0.006, 0.006, 0.006), 0.9), (0, 0, -2))
    rail = Mat("rail", (0.30, 0.30, 0.31), 0.4, 1.0)
    dark = Mat("hole", (0.002, 0.002, 0.002), 0.9)
    for sx in (-1, 1):
        box("rail", (0.36, h - 0.28, 0.06), rail, (sx * (w / 2 - 0.33), 0, -0.22), edge=0.01)
        for i in range(-17, 18):
            box("hole", (0.13, 0.13, 0.07), dark, (sx * (w / 2 - 0.33), i * 0.2, -0.215))
    corners(w, h, 0.14, 0.15, 0.48, Mat("steel", (0.34, 0.34, 0.35), 0.36, 1.0), 0.035)
    a = load(render(os.path.join(tmp, "case.png"), 384, alpha=True))
    save_photo(out, "case", a, 88)


def cheek(out, tmp):
    """Walnut side cheek of cased units, left one."""
    reset()
    look("AgX", "AgX - Medium High Contrast", 0.35)
    camera_flat(68, 700)
    area((-5, 6, 8), (0, 0, 0), 5, 900, (1, 0.95, 0.88), 3)
    area((3, 0, 3), (0, 0, 0), 1, 60, (0.9, 0.95, 1), 7)
    world((0.12, 0.12, 0.12), 1.0)
    slab("cheek", 0.68, 7.0, 0.5, 0.10, wood(srgb(0x8A5630), srgb(0x3A1F0E), 2.4, "Y", 0.32, 0.5, ring=1.5), edge=0.08, seg=6)
    a = load(render(os.path.join(tmp, "cheek.png"), 256, alpha=True))
    save(os.path.join(out, "cheek.png"), a)


def treadle(out, tmp):
    """Ribbed rubber of a rocker pedal."""
    reset()
    look("AgX", "AgX - Medium High Contrast", 0.35)
    camera_flat(700, 420)
    rig_top(7, 0.8)
    m = rubber(0.022, 0.5)
    slab("pad", 6.9, 4.1, 0.10, 0.20, m, (0, 0, 0), 0.05)
    for i in range(16):
        slab("rib", 6.3, 0.11, 0.09, 0.05, m, (0, 1.725 - i * 0.23, 0.06), 0.035)
    a = load(render(os.path.join(tmp, "rubber.png"), 256, alpha=True))
    save(os.path.join(out, "rubber.png"), a)


def microphone(out, tmp):
    """Handheld dynamic on a boom clip in front of a cabinet. The capsule points at the speaker,
    up and to the left; the stand leaves the picture at the bottom. Drawn on the 150 x 190 grid of
    the interface at twice the size."""
    reset()
    look("AgX", "AgX - Medium High Contrast", 0.35)
    K = 2
    camera_flat(150 * K, 190 * K, lens_distance=16)
    bpy.context.scene.camera.data.angle = 2 * math.atan(1.9 / 2 / 16)
    s = 2.4
    area((-1.0 * s, 1.3 * s, 1.5 * s), (0, 0, 0), 1.0 * s, 150, (1, 0.96, 0.9), 0.6 * s)
    area((1.5 * s, 0.0, 0.5 * s), (0, 0, 0), 0.25 * s, 45, (0.80, 0.9, 1), 1.6 * s)
    area((-1.4 * s, -0.8 * s, 0.4 * s), (0, 0, 0), 0.2 * s, 16, (1, 0.75, 0.5), 1.2 * s)
    world_gradient((0.10, 0.10, 0.11), (0.03, 0.03, 0.03), 1.0)
    P = lambda x, y, z=0.0: Vector(((x - 75) / 100, (95 - y) / 100, z))
    # axis of the barrel in the picture: from the capsule down to the right, and towards the viewer
    head = P(44, 40, 0.0)
    tail = P(124, 147, 0.75)
    ax = (tail - head).normalized()
    rot = ax.to_track_quat("Z", "Y").to_euler()

    def on_axis(name, prof, mat, n=96):
        ob = lathe(name, prof, mat, head, n)
        ob.rotation_euler = rot
        return ob

    r = 0.245
    # capsule: a dark inner ball, woven wire around it
    on_axis("foam", [(0, -r * 0.93), (r * 0.5, -r * 0.8), (r * 0.8, -r * 0.45), (r * 0.92, 0), (r * 0.8, r * 0.45), (r * 0.6, r * 0.7)], Mat("foam", (0.010, 0.010, 0.011), 0.95))
    steel = Mat("wire", (0.60, 0.60, 0.61), 0.28, 1.0)
    wires = bpy.data.curves.new("wires", "CURVE")
    wires.dimensions = "3D"
    wires.bevel_depth, wires.bevel_resolution = 0.0056, 2
    n = 44
    for d in (1, -1):
        for i in range(n):
            sp = wires.splines.new("POLY")
            pts = []
            for k in range(41):
                t = k / 40
                th = math.radians(4 + 138 * t)
                ph = 2 * math.pi * i / n + d * t * 1.15
                rr = r + (0.004 if (k + i * 2) % 4 < 2 else -0.002) * d
                pts.append((rr * math.sin(th) * math.cos(ph), rr * math.sin(th) * math.sin(ph), -rr * math.cos(th), 1))
            sp.points.add(len(pts) - 1)
            for p, c in zip(sp.points, pts):
                p.co = c
    ob = bpy.data.objects.new("wires", wires)
    ob.location, ob.rotation_euler = head, rot
    wires.materials.append(steel.m)
    bpy.context.collection.objects.link(ob)
    on_axis("band", [(r * 1.0, -0.028), (r * 1.045, -0.022), (r * 1.045, 0.022), (r * 1.0, 0.028)], chrome(0.16))
    L = (tail - head).length
    body = Mat("body", (0.030, 0.030, 0.032), 0.36, 0.55, Coat_Weight=0.25, Coat_Roughness=0.25)
    body.set("Normal", body.bump(body.noise(70, 2), 0.10, 0.004))
    on_axis("neck", [(r * 0.62, r * 0.72), (0.185, r * 0.80), (0.190, r * 0.95), (0.186, 0.30)], chrome(0.2))
    on_axis("barrel", [(0.178, 0.30), (0.176, 0.33), (0.152, 0.60), (0.118, L * 0.80), (0.112, L * 0.93), (0.100, L * 0.945), (0.100, L)], body)
    on_axis("ring", [(0.176, 0.335), (0.182, 0.345), (0.180, 0.365), (0.172, 0.375)], chrome(0.12))
    on_axis("jack", [(0.088, L), (0.088, L + 0.10), (0.070, L + 0.12), (0.045, L + 0.16)], Mat("jack", (0.32, 0.32, 0.33), 0.3, 1.0))
    # clip and stand
    clip = rubber(0.018, 0.5)
    on_axis("clip", [(0.155, L * 0.60), (0.178, L * 0.61), (0.168, L * 0.77), (0.140, L * 0.78)], clip)
    joint = P(97.5, 122, 0.30)
    pole = Mat("pole", (0.33, 0.33, 0.34), 0.24, 1.0)
    lathe("joint", [(0, 0.10), (0.06, 0.10), (0.085, 0.07), (0.085, -0.07), (0, -0.1)], Mat("j", (0.05, 0.05, 0.05), 0.35, 0.5), joint, 48)
    lathe("pole", [(0.043, 0.0), (0.043, -4)], pole, joint, 48, rot=(math.pi / 2 * 3, 0, 0)).rotation_euler = (-math.pi / 2, 0, 0)
    lathe("collar", [(0.043, 0), (0.066, -0.01), (0.066, -0.2), (0.043, -0.21)], Mat("collar", (0.03, 0.03, 0.03), 0.4), joint + Vector((0, -0.14, 0)), 48).rotation_euler = (-math.pi / 2, 0, 0)
    end = head + ax * (L + 0.14)
    tube("cable", [end, end + ax * 0.10 + Vector((0, -0.03, 0)), P(134, 172, 0.7), P(118, 196, 0.45), P(108, 230, 0.4)], 0.026, rubber(0.014, 0.45))
    a = load(render(os.path.join(tmp, "mic.png"), 700, alpha=True))
    save(os.path.join(out, "mic.png"), a)


def cables(out, tmp):
    """Instrument cable plugged into the left side of a pedal, plug at the right end; mirrored
    for the other side by the interface would turn the light, so both are rendered."""
    for side in ("l", "r"):
        reset()
        look("AgX", "AgX - Medium High Contrast", 0.25)
        W, H = 760, 260
        camera_flat(W, H)
        rig_top(4.5, 0.85)
        catcher(30)
        s = 1 if side == "l" else -1
        X = lambda v: s * (v - W / 2) / 100
        lead = rubber(0.016, 0.38)
        z = 0.24
        steel = chrome(0.13)
        # sleeve lies along the plug's axis, its end inside the pedal
        def along(name, prof, mat):
            ob = lathe(name, prof, mat, (X(W), 0.45, z), 64)
            ob.rotation_euler = (0, -s * math.pi / 2, 0)
            return ob
        along("tip", [(0.09, -0.1), (0.09, 0.10)], Mat("tip", (0.75, 0.6, 0.3), 0.25, 1.0))
        shell = [(0.09, 0.05), (0.17, 0.05), (0.18, 0.07), (0.18, 0.20), (0.165, 0.215)]
        for i in range(9):
            shell += [(0.172, 0.24 + i * 0.03), (0.160, 0.255 + i * 0.03)]
        shell += [(0.168, 0.53), (0.168, 0.80), (0.135, 0.92), (0.10, 0.94)]
        along("shell", shell, steel)
        along("boot", [(0.10, 0.93), (0.098, 1.0), (0.075, 1.35), (0.062, 1.36)], rubber(0.02, 0.5))
        y0 = 0.45
        pts = [(X(W - 125), y0, z), (X(W - 175), y0 - 0.02, z), (X(520), y0 - 0.22, 0.10), (X(400), y0 - 0.62, 0.07), (X(250), y0 - 0.95, 0.07), (X(110), y0 - 0.80, 0.07), (X(-60), y0 - 0.35, 0.07)]
        tube("lead", pts, 0.058, lead, 32)
        a = load(render(os.path.join(tmp, f"cable-{side}.png"), 384, alpha=True))
        # shadows fade towards the frame, the cable itself runs out of it
        h, w, _ = a.shape
        lum = a[..., :3].max(-1)
        y = np.arange(h)[:, None]
        edge = np.clip(np.minimum(y, h - 1 - y) / 40, 0, 1)
        a[..., 3] = np.where(lum > 0.012, a[..., 3], a[..., 3] * edge)
        save(os.path.join(out, f"cable-{side}.png"), a)


JOBS = {
    "room": studio_room,
    "floor": stage_floor,
    "strip": strip_board,
    "case": rack_case,
    "cheek": cheek,
    "rubber": treadle,
    "mic": microphone,
    "cable": cables,
}
