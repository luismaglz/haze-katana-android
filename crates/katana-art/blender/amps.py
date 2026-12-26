"""Amplifier heads and combos by PC voicing, the stack they stand on, and speaker cabinets.

Heads are photographed in their final colours, one per voicing. The widest and tallest one is
rendered; src/photo.rs takes strips out of the middle for smaller windows, which works because the
cloth, the bars and the slots repeat every 40 px. Cabinets are photographed in the finish of
their family, one picture per number of speakers."""

import os

import bmesh
import bpy
import numpy as np

from studio import *

W = 1240  # px of the widest head
PANEL, GRILLE = 241, 260
COMBO = 340  # the grille of a combo, which stands on the floor in full
CROWN = 44  # px of the top seen above the front; the camera looks slightly down on it
DEPTH, RISE, FAR = 3.0, 4.84, 30.0
FRAME = 16

# covering, cloth, cloth fleck, piping, control panel (T.amp-hue in ui/theme.slint)
VOICES = {
    "acoustic": (0x6E4426, 0xA88C5C, 0xE2CC98, 0xD9BD84, 0x2B1A12),
    "clean": (0x1B1C1E, 0x8C9092, 0xE4E8EA, 0xC9CCD0, 0x24262A),
    "pushed": (0xB48A4A, 0x5A2A1E, 0xC9A05A, 0xD9BD84, 0xB4B4B0),
    "crunch": (0x17171A, 0x6F6349, 0xCDBB8C, 0xEDE6D2, 0xDDC79A),
    "lead": (0x18191B, 0x1D1E20, 0x55585C, 0xC9CCD0, 0x383B40),
    "brown": (0x34180F, 0x2C1A12, 0x7A5636, 0xD9BD84, 0x3A2016),
    "modern": (0x131417, 0x0C0D0F, None, 0x7D8792, 0x464B53),
    "bass": (0x16191A, 0x3A4644, 0xAEBDB8, 0xC9CCD0, 0x7D8F86),
    "capture": (0x2C2F34, 0x3A3D41, 0x7E8389, 0xC9CCD0, 0x26282B),
    # the amplifier of AMP mode, one for every type; club.py has what stands on its cloth
    "haze": (0x17171A, 0x1E1C1A, 0x5A5046, 0xC79A5C, 0x4C453E),
}


def front_light(w, power=1.0):
    """Studio front light for gear that stands upright: key from the upper left, weak fill, and
    a strip above that grazes the covering and brings out its grain."""
    s = w / 100
    area((-0.75 * s, 0.85 * s, 1.0 * s), (0, 0, 0), 0.6 * s, 26 * s * s * power, (1, 0.95, 0.88), 0.6 * s)
    area((0.15 * s, 1.0 * s, 0.22 * s), (0.05 * s, -0.1 * s, 0), 0.9 * s, 5.5 * s * s * power, (1, 0.93, 0.84), 0.12 * s)
    area((1.1 * s, 0.1 * s, 0.7 * s), (0, 0, 0), 0.4 * s, 4.5 * s * s * power, (0.82, 0.90, 1.0), 0.9 * s)
    # what polished parts mirror
    o = area((-0.25 * s, 0.35 * s, 1.5 * s), (-0.25 * s, 0.35 * s, 0), 0.7 * s, 2.0 * s * s * power, (1, 0.97, 0.94), 0.14 * s)
    o.rotation_euler = (0, 0, math.radians(14))
    world_gradient((0.05, 0.05, 0.055), (0.05, 0.05, 0.055), 1.0)


def camera_over(w, h, top, cy=0.0):
    """Square on to the front, which keeps its scale and right angles, from above the edge `top`:
    what lies behind the front shows over it."""
    cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam"))
    bpy.context.collection.objects.link(cam)
    sc = bpy.context.scene
    sc.camera = cam
    span = max(w, h) / 100
    cam.location = (0, top + RISE, FAR)
    cam.data.type = "PERSP"
    cam.data.angle = 2 * math.atan(span / 2 / FAR)
    cam.data.shift_y = (cy - top - RISE) / span
    sc.render.resolution_x, sc.render.resolution_y = int(w), int(h)


def tweed(light, dark):
    """Lacquered twill: narrow diagonal threads, yellowed unevenly."""
    m = Mat("tweed", light, 0.42, Coat_Weight=0.35, Coat_Roughness=0.25)
    sep = m.node("SeparateXYZ")
    m.t.links.new(m.coord((1, 1, 1)), sep.inputs[0])
    d = m.math("ADD", sep.outputs[0], m.math("SUBTRACT", sep.outputs[1], sep.outputs[2]))
    wave = m.math("MULTIPLY_ADD", m.math("SINE", m.math("MULTIPLY", d, 2 * math.pi / 0.05)), 0.5, 0.5)
    e = m.math("SUBTRACT", sep.outputs[0], sep.outputs[1])
    cross = m.math("MULTIPLY_ADD", m.math("SINE", m.math("MULTIPLY", e, 2 * math.pi / 0.025)), 0.5, 0.5)
    h = m.math("MULTIPLY", wave, m.math("MULTIPLY_ADD", cross, 0.4, 0.6))
    col = m.mix(m.range(h, 0.1, 0.7, 0.0, 1.0), (*dark, 1), (*light, 1))
    m.set("Base Color", m.mix(1.0, col, m.range(m.noise(0.9, 4), 0.3, 0.7, 0.72, 1.1), "MULTIPLY"))
    m.set("Normal", m.bump(h, 0.5, 0.012))
    return m


def covering(kind, colors):
    if kind == "pushed":
        return tweed(srgb(colors[0]), srgb(0x6A4318))
    return tolex(srgb(colors[0]), 0.9, 1.25)


def plate(name, pts, depth, mat, loc, edge):
    """Prism over an outline, face at z = loc.z."""
    n = len(pts)
    me = bpy.data.meshes.new(name)
    me.from_pydata([(x, y, 0) for x, y in pts] + [(x, y, -depth) for x, y in pts], [],
                   [tuple(range(n)), tuple(range(2 * n - 1, n - 1, -1))] + [(i, i + n, (i + 1) % n + n, (i + 1) % n) for i in range(n)])
    me.update()
    return bevel(put(name, me, mat, loc), edge, 4, 50)


def corners(w, h, r, band, arm, mat, z):
    """Metal corner pieces that wrap the four corners."""
    for sx, sy in ((-1, 1), (1, 1), (1, -1), (-1, -1)):
        pts = []
        for i in range(9):
            a = math.radians(90 + 90 * i / 8)
            pts.append((r + r * math.cos(a), -r + r * math.sin(a)))
        k = 0.05
        pts += [(0, -arm + k), (k, -arm), (band - k, -arm), (band, -arm + k), (band, -band - k), (band + k, -band),
                (arm - k, -band), (arm, -band + k), (arm, -k), (arm - k, 0)]
        pts = [(x * -sx if sx > 0 else x, y * sy) for x, y in pts]
        if sx * sy > 0:
            pts = pts[::-1]
        x0, y0 = sx * w / 2, sy * h / 2
        plate("corner", [(x + x0 if sx < 0 else x + x0, y + y0) for x, y in pts], 0.05, mat, (0, 0, z), 0.014)
        for ax, ay in ((arm - 0.09, band / 2), (band / 2, arm - 0.09)):
            screw((x0 - sx * ax, y0 - sy * ay, z), 0.036, ax + ay + sx)


def piping(w, h, x, y, z, mat, r=0.022):
    """Cord around an opening."""
    cu = bpy.data.curves.new("pipe", "CURVE")
    cu.dimensions = "3D"
    cu.bevel_depth, cu.bevel_resolution = r, 6
    sp = cu.splines.new("POLY")
    pts = outline(w, h, 0.05, 5)
    sp.points.add(len(pts) - 1)
    for p, (a, b) in zip(sp.points, pts):
        p.co = (a, b, 0, 1)
    sp.use_cyclic_u = True
    ob = bpy.data.objects.new("pipe", cu)
    ob.location = (x, y, z)
    bpy.context.collection.objects.link(ob)
    cu.materials.append(mat.m)


def speaker(x, y, z, r):
    """Guitar speaker seen from the front: pressed basket, rolled edge, ribbed paper cone, cap."""
    paper = Mat("paper", (0.052, 0.049, 0.045), 0.85)
    paper.set("Normal", paper.bump(paper.noise(30, 4), 0.3, 0.02))
    steel = Mat("basket", (0.10, 0.10, 0.105), 0.42, 0.6)
    lathe("basket", [(r * 0.90, 0.02), (r * 0.93, 0.05), (r * 0.99, 0.05), (r, 0.03), (r, -0.1)], steel, (x, y, z), 128)
    roll = [(r * (0.90 - 0.025 * i), 0.012 + 0.045 * abs(math.sin(i * math.pi / 2.0))) for i in range(5)]
    lathe("edge", roll, Mat("edge", (0.03, 0.029, 0.028), 0.6), (x, y, z), 128)
    cone = []
    for i in range(40):
        t = i / 39
        cone.append((r * (0.80 - 0.50 * t), -0.02 - r * 0.42 * t ** 1.15 + 0.010 * math.sin(t * 34)))
    lathe("cone", cone, paper, (x, y, z), 128)
    zc = z - r * 0.40
    lathe("cap", [(0, r * 0.13), (r * 0.12, r * 0.118), (r * 0.22, r * 0.07), (r * 0.29, 0.0), (r * 0.31, -0.02)],
          Mat("cap", (0.07, 0.068, 0.065), 0.5), (x, y, zc), 96)
    for i in range(8):
        a = math.pi / 8 + i * math.pi / 4
        lathe("bolt", [(0, 0.03), (0.035, 0.025), (0.045, 0)], Mat("bolt", (0.3, 0.3, 0.3), 0.3, 1.0), (x + r * 0.955 * math.cos(a), y + r * 0.955 * math.sin(a), z + 0.05), 16)


def grille(kind, colors, w, h, x, y, z):
    skin, cloth, fleck, pipe, _ = colors
    if kind == "modern":
        # polished bars over black
        box("back", (w, h, 0.02), Mat("back", (0.004, 0.004, 0.005), 0.8), (x, y, z - 0.30))
        bar = Mat("bar", (0.42, 0.45, 0.50), 0.22, 1.0)
        n = int(w / 0.4) + 2
        for i in range(-n // 2, n // 2 + 1):
            bx = i * 0.4 + 0.2
            if abs(bx) < w / 2:
                box("bar", (0.17, h, 0.10), bar, (x + bx, y, z - 0.02), edge=0.035)
        return
    c = weave(srgb(cloth), tuple(v * 0.12 for v in srgb(cloth)), 0.025, srgb(fleck) if fleck else None,
              0.30 if kind in ("acoustic", "clean", "pushed") else 0.0)
    box("cloth", (w, h, 0.004), c, (x, y, z))
    if kind in ("acoustic", "clean", "pushed"):
        box("baffle", (w, h, 0.02), Mat("b", (0.012, 0.011, 0.010), 0.9), (x, y, z - 1.0))
        for sx in (-1, 1):
            speaker(x + sx * (w / 2 - 3.05), y + 0.05, z - 0.22, 1.56)
    if kind == "brown":
        slat = Mat("slat", (0.013, 0.010, 0.009), 0.35, Coat_Weight=0.4)
        n = int(w / 0.4) + 2
        for i in range(-n // 2, n // 2 + 1):
            bx = i * 0.4 + 0.2
            if abs(bx) < w / 2:
                box("slat", (0.20, h, 0.08), slat, (x + bx, y, z + 0.05), edge=0.03)
    if kind == "lead":
        wire = Mat("wire", (0.55, 0.56, 0.58), 0.3, 1.0)
        for i in range(-3, 4):
            yy = y + i * 0.4
            if abs(yy - y) < h / 2:
                box("wire", (w, 0.022, 0.022), wire, (x, yy, z + 0.03), edge=0.008)


def head(kind):
    def job(out, tmp):
        reset()
        look("AgX", "AgX - Medium High Contrast", 0.25)
        colors = VOICES[kind]
        combo = kind in ("acoustic", "clean", "pushed", "haze")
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
        skin = covering(kind, colors)
        slab("frame", w, h, DEPTH, 0.14, skin, edge=0.05, holes=[(0, py, iw, ph, 0.05), (0, gy, iw, gh, 0.05)])
        box("inside", (w - 0.1, h - 0.1, 0.05), Mat("i", (0.01, 0.01, 0.01), 0.9), (0, 0, -1.25))
        grille(kind, colors, iw + 0.1, gh + 0.1, 0, gy, -0.24)
        metal_pipe = kind in ("lead", "modern")
        piping(iw - 0.03, gh - 0.03, 0, gy, -0.05, Mat("pipe", srgb(colors[3]), 0.35 if metal_pipe else 0.5, 1.0 if metal_pipe else 0.35))
        # control panel: brushed sheet, on the vintage ones under lacquer
        pm = brushed(srgb(colors[4]), 0.40, 0.85 if kind in ("pushed", "crunch", "lead", "modern", "brown", "bass", "haze") else 0.45, coat=0.0 if kind == "haze" else 0.3)
        slab("panel", iw - 0.03, ph - 0.03, 0.05, 0.05, pm, (0, py, -0.10), 0.012)
        for sx in (-1, 1):
            for sy in (-1, 1):
                screw((sx * (iw / 2 - 0.15), py + sy * (ph / 2 - 0.15), -0.10), 0.062, sx + sy * 0.6)
        if kind not in ("acoustic", "pushed"):
            cm = Mat("steel", (0.34, 0.34, 0.35), 0.36, 1.0) if kind != "brown" else Mat("brass", (0.62, 0.43, 0.18), 0.32, 1.0)
            corners(w, h, 0.14, 0.17, 0.50, cm, 0.035)
        lamp = area((-1.0, py + 1.0, 5.0), (-0.6, py, 0), 7.0, 135, (1, 0.96, 0.9), 0.5)
        lamp.visible_glossy = True
        a = load(render(os.path.join(tmp, f"head-{kind}.png"), 512, alpha=True))
        save(os.path.join(out, f"head-{kind}.jpg"), spill(a[..., :3], a[..., 3]), 88)
        if kind in ("lead", "clean"):
            # one silhouette for the heads, one for the combos
            save(os.path.join(out, "head-a.png" if kind == "lead" else "combo-a.png"), a[..., 3:4])

    return job


def stack(kind):
    """Upper part of the cabinet under a head. It runs out of the picture at the bottom."""

    def job(out, tmp):
        reset()
        look("AgX", "AgX - Medium High Contrast", 0.1)
        colors = VOICES[kind]
        w, vis = 12.2, 6.0
        h = 8.0
        camera_flat(1220, vis * 100, lens_distance=70)
        front_light(1240, 0.62)
        y = vis / 2 - h / 2
        slab("frame", w, h, 1.2, 0.14, covering(kind, colors), (0, y, 0), 0.05, holes=[(0, y * 0, w - 0.36, h - 0.36, 0.05)])
        cl = weave(srgb(colors[1]), tuple(v * 0.12 for v in srgb(colors[1])), 0.025, srgb(colors[2]) if colors[2] else None)
        box("cloth", (w - 0.3, h - 0.3, 0.004), cl, (0, y, -0.24))
        piping(w - 0.39, h - 0.39, 0, y, -0.05, Mat("pipe", srgb(colors[3]), 0.45, 0.6))
        a = load(render(os.path.join(tmp, f"stack-{kind}.png"), 384))
        a[..., 3] = 1
        # shade of the head on top of it
        fall = np.clip(np.arange(a.shape[0]) / 26, 0, 1)[:, None, None]
        a[..., :3] *= 0.30 + 0.70 * fall ** 0.7
        save(os.path.join(out, f"stack-{kind}.jpg"), a[..., :3], 84)

    return job


# px of its top above the front of a cabinet
LID = 40
# px of the front and radius of a twelve inch speaker, in the proportions of real cabinets
CABS = {1: (640, 568, 1.72), 2: (768, 512, 1.56), 4: (680, 660, 1.30)}
# Families of cabinets: covering, cloth, cloth fleck, piping, corners. No maker's name is on them.
FAMILIES = {
    # black levant, near-black cloth, cream cord; the 4x12 has the slanted upper half
    "british": (0x17171A, 0x232220, 0x4E4B44, 0xE6DCC0, "plastic"),
    # orange vinyl, coarse tan basket cloth, broad white cord
    "orange": (0xD2560F, 0x8A7450, 0xD8C594, 0xF1EADA, "plastic"),
    # black basket vinyl, brown cloth with a diamond lattice, gold cord
    "vox": (0x141315, 0x3B1D12, 0xB88C4E, 0xC9A050, None),
    # black vinyl, silver cloth, aluminium trim
    "fender": (0x1A1B1D, 0x8C9092, 0xE4E8EA, 0xC9CCD0, "steel"),
    # rough black vinyl, black jute, no cord, steel corners
    "mesa": (0x101113, 0x121213, 0x2C2C2E, None, "steel"),
    # charcoal vinyl and cloth for names that tell nothing
    "plain": (0x26282B, 0x33353A, 0x5A5D63, 0x4A4D52, "plastic"),
}


def diamonds(base, line, pitch=0.30):
    """Cloth with a lattice of diagonal double threads."""
    m = weave(srgb(base), tuple(v * 0.15 for v in srgb(base)), 0.025, None, 0.36)
    sep = m.node("SeparateXYZ")
    m.t.links.new(m.coord((1, 1, 1)), sep.inputs[0])
    hits = []
    for sign in (0.72, -0.72):
        d = m.math("ADD", m.math("MULTIPLY", sep.outputs[0], 1.0), m.math("MULTIPLY", sep.outputs[1], sign))
        k = m.math("PINGPONG", d, pitch / 2)
        hits.append(m.math("LESS_THAN", k, 0.022))
        hits.append(m.math("COMPARE", k, pitch / 2, 0.012))
    hit = hits[0]
    for x in hits[1:]:
        hit = m.math("MAXIMUM", hit, x)
    old = m.p.inputs["Base Color"].links[0].from_socket
    m.set("Base Color", m.mix(m.math("MULTIPLY", hit, 0.62), old, (*srgb(line), 1)))
    return m


def slant(y0, tilt):
    """Leans everything above the height `y0` backwards, as the upper half of a slanted 4x12."""
    dg = bpy.context.evaluated_depsgraph_get()
    for ob in [o for o in bpy.context.scene.objects if o.type in ("MESH", "CURVE")]:
        me = bpy.data.meshes.new_from_object(ob.evaluated_get(dg))
        me.transform(ob.matrix_world)
        bm = bmesh.new()
        bm.from_mesh(me)
        bmesh.ops.bisect_plane(bm, geom=bm.verts[:] + bm.edges[:] + bm.faces[:], plane_co=(0, y0, 0), plane_no=(0, 1, 0))
        for v in bm.verts:
            if v.co.y > y0 and v.co.z > -DEPTH + 0.2:
                v.co.z = max(v.co.z - (v.co.y - y0) * tilt, -DEPTH + 0.2)
        bm.to_mesh(me)
        bm.free()
        new = bpy.data.objects.new(ob.name, me)
        bpy.context.collection.objects.link(new)
        bpy.data.objects.remove(ob)


def cab(family, n, slanted=False):
    def job(out, tmp):
        cover, cloth, fleck, cord, corner = FAMILIES[family]
        pw, ph, r = CABS[n]
        w, h = pw / 100, ph / 100
        margin = 24
        reset()
        look("AgX", "AgX - Medium High Contrast", 0.30)
        camera_over(pw + 2 * margin, ph + LID + 2 * margin, h / 2, LID / 200)
        front_light(max(pw, ph), 0.85)
        area((-1.5, h / 2 + 5, -4.5), (0, h / 2, -1.2), 7.0, 260, (1, 0.90, 0.78), 1.5)
        f = 0.24
        iw, ih = w - 2 * f, h - 2 * f
        rough = {"mesa": (1.25, 0.8), "vox": (1.0, 1.7), "orange": (0.8, 1.35)}.get(family, (0.9, 1.25))
        slab("frame", w, h, DEPTH, 0.16, tolex(srgb(cover), *rough), edge=0.06, holes=[(0, 0, iw, ih, 0.05)])
        dark = tuple(v * 0.12 for v in srgb(cloth))
        if family == "vox":
            cl = diamonds(cloth, fleck)
        elif family == "orange":
            cl = weave(srgb(cloth), dark, 0.05, srgb(fleck), 0.24)
        else:
            cl = weave(srgb(cloth), dark, 0.025, srgb(fleck), 0.34)
        box("cloth", (iw + 0.1, ih + 0.1, 0.004), cl, (0, 0, -0.20))
        if cord:
            metal = family in ("fender", "vox")
            size = {"orange": 0.045, "british": 0.036, "fender": 0.038}.get(family, 0.028)
            piping(iw - 2 * size, ih - 2 * size, 0, 0, -0.10, Mat("pipe", srgb(cord), 0.32 if metal else 0.5, 0.85 if metal else 0.0), size)
        if family == "vox":
            # the gold cord across the upper part of the cloth
            box("cord", (iw, 0.05, 0.05), Mat("cord", srgb(cord), 0.32, 0.85), (0, ih / 2 - 0.62, -0.17), edge=0.02)
        # the board stands behind the speakers' rims, so they show faintly through the cloth
        box("baffle", (iw + 0.2, ih + 0.2, 0.05), Mat("baffle", (0.010, 0.010, 0.010), 0.8), (0, 0, -1.2))
        for i in range(n):
            x = 0 if n == 1 else iw / 2 * (i % 2 - 0.5)
            y = 0 if n <= 2 else ih / 2 * (0.5 - i // 2)
            speaker(x, y, -0.44, r)
        if corner:
            m = Mat("steel", (0.34, 0.34, 0.35), 0.36, 1.0) if corner == "steel" else Mat("plastic", (0.012, 0.012, 0.013), 0.55)
            corners(w, h, 0.16, 0.24, 0.56, m, 0.035)
        if slanted:
            slant(0.10, 0.20)
        # light behind the cloth, or the speakers would drown; it follows the slant
        glow = (1, 0.97, 0.93)
        if slanted:
            low, high = ih / 2 + 0.10, ih / 2 - 0.10
            area((0, -ih / 2 + low / 2, -0.24), (0, -ih / 2 + low / 2, -2), iw, 0.8 * w * h, glow, low)
            up = area((0, 0.10 + high / 2, -0.25 - high / 2 * 0.20), (0, 0, -2), iw, 0.8 * w * h, glow, high)
            up.rotation_euler = (math.atan(0.20) * -1, 0, 0)
        else:
            area((0, 0, -0.24), (0, 0, -2), w * 0.92, 1.6 * w * h, glow, h * 0.92).rotation_euler = (0, 0, 0)
        name = f"cab-{family}-{n}" + ("a" if slanted else "")
        a = load(render(os.path.join(tmp, name + ".png"), 512, alpha=True))
        save(os.path.join(out, name + ".jpg"), spill(a[..., :3], a[..., 3]), 86)
        # one silhouette for every cabinet of a size, one for the slanted
        if family == "plain" or slanted:
            save(os.path.join(out, f"cab-{n}{'a' if slanted else ''}-mask.png"), a[..., 3:4])

    return job


def handle(out, tmp):
    """Strap handle in the middle of the top, with its shadow. The front edge of the top is 10 px
    above the lower border of the picture."""
    reset()
    look("AgX", "AgX - Medium High Contrast", 0.2)
    w, h = 360, 104
    top = -(h / 2 - 10) / 100
    camera_over(w, h, top)
    front_light(W, 0.8)
    area((-2.5, top + 5, -4.5), (0, top, -1.2), 9.0, 420, (1, 0.90, 0.78), 1.5)
    ground = box("ground", (14, 0.01, DEPTH), Mat("g", (0.05, 0.05, 0.05), 0.9), (0, top - 0.005, -DEPTH / 2))
    ground.is_shadow_catcher = True
    strap = Mat("strap", (0.022, 0.020, 0.019), 0.45)
    strap.set("Normal", strap.bump(strap.noise(20, 4), 0.35, 0.02))
    z, y = -DEPTH / 2, top
    pts = [(-1.45, y + 0.10, z), (-1.2, y + 0.30, z), (-0.6, y + 0.43, z), (0.6, y + 0.43, z), (1.2, y + 0.30, z), (1.45, y + 0.10, z)]
    # a flat strap, not a pipe
    t = tube("strap", [(a, b - y, 0) for a, b, _ in pts], 0.075, strap)
    t.scale, t.location = (1, 1, 2.6), (0, y, z)
    m = chrome(0.16)
    for x in (-1.45, 1.45):
        box("cap", (0.46, 0.20, 0.52), m, (x, y + 0.10, z), edge=0.07, seg=6)
    a = load(render(os.path.join(tmp, "handle.png"), 384, alpha=True))
    save(os.path.join(out, "handle.png"), a)


def badge(out, tmp):
    """Name plates: engraved frame, brass and steel. Cut to the length of the name."""
    for name, c in (("brass", (0.86, 0.63, 0.31)), ("steel", (0.76, 0.77, 0.78))):
        reset()
        look("AgX", "AgX - Medium High Contrast", 0.55)
        camera_flat(640, 72)
        front_light(640, 0.9)
        m = brushed(c, 0.34, 1.0)
        slab("p", 6.16, 0.48, 0.08, 0.05, m, (0, 0, 0.1), 0.016)
        dark = Mat("groove", (0.05, 0.035, 0.02), 0.6)
        piping(6.02, 0.36, 0, 0, 0.098, dark, 0.008)
        catcher(20)
        for x in (-2.98, 2.98):
            screw((x, 0, 0.1), 0.045, x)
        a = fade(load(render(os.path.join(tmp, f"badge-{name}.png"), 256, alpha=True)), 10)
        save(os.path.join(out, f"badge-{name}.png"), a)


JOBS = {f"head-{k}": head(k) for k in VOICES}
JOBS |= {f"stack-{k}": stack(k) for k in VOICES if k != "haze"}
JOBS |= {f"cab-{k}-{n}": cab(k, n) for k in FAMILIES for n in CABS if (k, n) != ("vox", 4)}
JOBS["cab-british-4a"] = cab("british", 4, True)
JOBS |= {"handle": handle, "badge": badge}
