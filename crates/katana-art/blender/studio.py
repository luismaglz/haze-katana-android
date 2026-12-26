"""Shared pieces of the gear renders: scene set-up, light rigs, materials, meshes, file output.

Everything is procedural: no textures, HDRIs or fonts are read from disk. One Blender unit is
100 px of the interface at scale 1, so a body of 480 x 300 px is 4.8 x 3.0 units.
"""

import math
import os

import bmesh
import bpy
import numpy as np
from mathutils import Matrix, Vector

SAMPLES = 1.0  # factor on every sample count, --fast lowers it


# ---------------------------------------------------------------- scene


def reset():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.render.engine = "CYCLES"
    prefs = bpy.context.preferences.addons["cycles"].preferences
    for kind in ("CUDA", "OPTIX", "HIP", "METAL", "ONEAPI"):
        try:
            prefs.compute_device_type = kind
            prefs.get_devices()
            gpus = [d for d in prefs.devices if d.type == kind]
        except Exception:
            continue
        if gpus:
            for d in prefs.devices:
                d.use = d.type == kind
            sc.cycles.device = "GPU"
            break
    sc.cycles.use_denoising = True
    sc.cycles.denoiser = "OPENIMAGEDENOISE"
    sc.cycles.use_adaptive_sampling = True
    sc.cycles.adaptive_threshold = 0.01
    sc.cycles.max_bounces = 8
    sc.cycles.transparent_max_bounces = 16
    sc.cycles.sample_clamp_indirect = 6
    sc.cycles.pixel_filter_type = "BLACKMAN_HARRIS"
    sc.cycles.filter_width = 1.2
    sc.render.resolution_percentage = 100
    sc.world = bpy.data.worlds.new("w")
    world((0.02, 0.02, 0.022), 1.0)
    look("AgX", "AgX - Medium High Contrast")
    return sc


def look(view, contrast="None", exposure=0.0):
    vs = bpy.context.scene.view_settings
    vs.view_transform = view
    try:
        vs.look = contrast
    except TypeError:
        vs.look = "None"
    vs.exposure = exposure


def world(color, strength):
    w = bpy.context.scene.world
    w.use_nodes = True
    n = w.node_tree.nodes
    bg = next((x for x in n if x.type == "BACKGROUND"), None)
    if bg is None:
        bg = n.new("ShaderNodeBackground")
        out = n.new("ShaderNodeOutputWorld")
        w.node_tree.links.new(bg.outputs[0], out.inputs[0])
    bg.inputs[0].default_value = (*color, 1)
    bg.inputs[1].default_value = strength


def world_gradient(top, bottom, strength=1.0):
    """Vertical gradient along world Z: something for metal to mirror."""
    w = bpy.context.scene.world
    w.use_nodes = True
    t = w.node_tree
    t.nodes.clear()
    co = t.nodes.new("ShaderNodeTexCoord")
    sep = t.nodes.new("ShaderNodeSeparateXYZ")
    ramp = t.nodes.new("ShaderNodeMapRange")
    ramp.inputs[1].default_value, ramp.inputs[2].default_value = -1, 1
    mix = t.nodes.new("ShaderNodeMix")
    mix.data_type = "RGBA"
    a, b = [s for s in mix.inputs if s.type == "RGBA"]
    a.default_value, b.default_value = (*bottom, 1), (*top, 1)
    bg = t.nodes.new("ShaderNodeBackground")
    bg.inputs[1].default_value = strength
    out = t.nodes.new("ShaderNodeOutputWorld")
    t.links.new(co.outputs["Generated"], sep.inputs[0])
    t.links.new(sep.outputs[2], ramp.inputs[0])
    t.links.new(ramp.outputs[0], mix.inputs[0])
    t.links.new([s for s in mix.outputs if s.type == "RGBA"][0], bg.inputs[0])
    t.links.new(bg.outputs[0], out.inputs[0])


def camera_flat(w, h, cx=0.0, cy=0.0, z=30.0, lens_distance=None):
    """Looks down -Z on a w x h px field. With `lens_distance` a long lens at that height,
    framed so that the plane z = 0 keeps the scale."""
    cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam"))
    bpy.context.collection.objects.link(cam)
    sc = bpy.context.scene
    sc.camera = cam
    span = max(w, h) / 100
    if lens_distance:
        cam.data.type = "PERSP"
        cam.data.angle = 2 * math.atan(span / 2 / lens_distance)
        z = lens_distance
    else:
        cam.data.type = "ORTHO"
        cam.data.ortho_scale = span
    cam.location = (cx, cy, z)
    cam.data.clip_end = 500
    sc.render.resolution_x, sc.render.resolution_y = int(w), int(h)
    return cam


def aim(ob, at):
    d = Vector(at) - ob.location
    ob.rotation_euler = d.to_track_quat("-Z", "Y").to_euler()


def area(loc, at, size, power, color=(1, 1, 1), size_y=None, visible=True, spread=180):
    li = bpy.data.lights.new("a", "AREA")
    li.energy = power
    li.color = color
    li.size = size
    if size_y:
        li.shape = "RECTANGLE"
        li.size_y = size_y
    li.spread = math.radians(spread)
    ob = bpy.data.objects.new("a", li)
    ob.location = loc
    aim(ob, at)
    ob.visible_camera = False
    ob.visible_glossy = visible
    bpy.context.collection.objects.link(ob)
    return ob


def rig_top(span=5.0, power=1.0):
    """Product table seen from above: a large softbox at the upper left, a strip on the right to
    draw the far edges, a dim warm bounce from below."""
    s = span
    area((-1.1 * s, 1.5 * s, 2.0 * s), (0, 0, 0), 1.6 * s, 60 * s * s * power, (1, 0.965, 0.92), 1.1 * s)
    area((2.0 * s, -0.2 * s, 1.1 * s), (0, 0, 0), 0.35 * s, 9 * s * s * power, (0.85, 0.92, 1), 2.4 * s)
    area((-0.3 * s, -2.0 * s, 1.0 * s), (0, 0, 0), 1.8 * s, 5 * s * s * power, (1, 0.86, 0.7), 0.4 * s)
    world_gradient((0.10, 0.105, 0.115), (0.03, 0.026, 0.022), 1.0)


# ---------------------------------------------------------------- materials


class Mat:
    """A principled material and shortcuts to wire textures into it."""

    def __init__(self, name="m", color=(0.8, 0.8, 0.8), rough=0.5, metal=0.0, **kw):
        self.m = bpy.data.materials.new(name)
        self.m.use_nodes = True
        self.t = self.m.node_tree
        self.t.nodes.clear()
        self.out = self.t.nodes.new("ShaderNodeOutputMaterial")
        self.p = self.t.nodes.new("ShaderNodeBsdfPrincipled")
        self.t.links.new(self.p.outputs[0], self.out.inputs[0])
        self.set("Base Color", (*color, 1))
        self.set("Roughness", rough)
        self.set("Metallic", metal)
        for k, v in kw.items():
            self.set(k.replace("_", " "), v)

    def set(self, name, v):
        s = self.p.inputs[name]
        if hasattr(v, "outputs"):
            v = v.outputs[0]
        if isinstance(v, bpy.types.NodeSocket):
            self.t.links.new(v, s)
        else:
            s.default_value = v
        return self

    def node(self, kind, **props):
        n = self.t.nodes.new("ShaderNode" + kind)
        ins = props.pop("ins", {})
        for k, v in props.items():
            setattr(n, k, v)
        for k, v in ins.items():
            s = n.inputs[k]
            if isinstance(v, bpy.types.NodeSocket):
                self.t.links.new(v, s)
            else:
                s.default_value = v
        return n

    def coord(self, scale=(1, 1, 1), kind="Object", rot=(0, 0, 0), loc=(0, 0, 0)):
        c = self.node("TexCoord")
        m = self.node("Mapping", ins={"Vector": c.outputs[kind], "Scale": scale, "Rotation": rot, "Location": loc})
        return m.outputs[0]

    def noise(self, scale=5.0, detail=2.0, rough=0.5, vec=None, distortion=0.0):
        n = self.node("TexNoise", ins={"Scale": scale, "Detail": detail, "Roughness": rough, "Distortion": distortion})
        if vec is not None:
            self.t.links.new(vec, n.inputs["Vector"])
        return n.outputs[0]

    def math(self, op, a, b=0.0, c=0.0, clamp=False):
        n = self.node("Math", operation=op, use_clamp=clamp)
        for i, v in enumerate((a, b, c)):
            if isinstance(v, bpy.types.NodeSocket):
                self.t.links.new(v, n.inputs[i])
            else:
                n.inputs[i].default_value = v
        return n.outputs[0]

    def ramp(self, fac, stops):
        n = self.node("ValToRGB")
        self.t.links.new(fac, n.inputs[0])
        e = n.color_ramp.elements
        while len(e) > 1:
            e.remove(e[-1])
        e[0].position, e[0].color = stops[0][0], rgba(stops[0][1])
        for p, c in stops[1:]:
            x = e.new(p)
            x.color = rgba(c)
        return n.outputs[0]

    def range(self, v, a, b, c, d):
        n = self.node("MapRange", ins={1: a, 2: b, 3: c, 4: d})
        self.t.links.new(v, n.inputs[0])
        return n.outputs[0]

    def mix(self, fac, a, b, mode="MIX"):
        n = self.node("Mix", data_type="RGBA", blend_type=mode)
        cols = [s for s in n.inputs if s.type == "RGBA"]
        for s, v in ((n.inputs[0], fac), (cols[0], a), (cols[1], b)):
            if isinstance(v, bpy.types.NodeSocket):
                self.t.links.new(v, s)
            elif s.type == "RGBA":
                s.default_value = rgba(v)
            else:
                s.default_value = v
        return [s for s in n.outputs if s.type == "RGBA"][0]

    def bump(self, height, strength=0.3, distance=0.01, onto=None):
        n = self.node("Bump", ins={"Strength": strength, "Distance": distance, "Height": height})
        if onto is not None:
            self.t.links.new(onto, n.inputs["Normal"])
        return n.outputs[0]

    def displace(self, height, scale, mid=0.0):
        d = self.node("Displacement", ins={"Height": height, "Scale": scale, "Midlevel": mid})
        self.t.links.new(d.outputs[0], self.out.inputs["Displacement"])
        self.m.displacement_method = "BOTH"


def rgba(c):
    if isinstance(c, (int, float)):
        return (c, c, c, 1)
    return (*c, 1) if len(c) == 3 else c


def srgb(h):
    """0xrrggbb to linear."""
    out = []
    for s in (16, 8, 0):
        v = ((h >> s) & 255) / 255
        out.append(v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4)
    return tuple(out)


def chrome(rough=0.08):
    m = Mat("chrome", (0.86, 0.86, 0.85), rough, 1.0)
    n = m.noise(18, 3)
    m.set("Roughness", m.range(n, 0.3, 0.75, rough * 0.7, rough * 1.8))
    return m


def rubber(v=0.02, rough=0.55):
    m = Mat("rubber", (v, v, v * 0.98), rough)
    m.set("Normal", m.bump(m.noise(60, 3), 0.15, 0.01))
    return m


def spun(color=(0.80, 0.79, 0.77), rough=0.28):
    """Turned metal: grooves run around Z."""
    m = Mat("spun", color, rough, 1.0, Anisotropic=0.85)
    tan = m.node("Tangent", direction_type="RADIAL", axis="Z")
    m.set("Tangent", tan.outputs[0])
    c = m.node("TexCoord")
    g = m.node("VectorMath", operation="LENGTH")
    flat = m.node("VectorMath", operation="MULTIPLY", ins={1: (1, 1, 0)})
    m.t.links.new(c.outputs["Object"], flat.inputs[0])
    m.t.links.new(flat.outputs[0], g.inputs[0])
    ring = m.node("TexNoise", noise_dimensions="1D", ins={"Scale": 160.0, "Detail": 3.0})
    m.t.links.new(g.outputs["Value"], ring.inputs["W"])
    m.set("Roughness", m.range(ring.outputs[0], 0.3, 0.7, rough * 0.7, rough * 1.4))
    return m


def tolex(color, grain=1.0, unit=1.0):
    """Leatherette: pebbles with creases, really displaced in the normal."""
    m = Mat("tolex", color, 0.5, **{"Specular_IOR_Level": 0.42})
    v = m.coord((unit, unit, unit))
    warp = m.node("TexNoise", ins={"Scale": 9.0, "Detail": 2.0})
    m.t.links.new(v, warp.inputs["Vector"])
    add = m.node("VectorMath", operation="MULTIPLY_ADD", ins={1: (0.05, 0.05, 0.05)})
    m.t.links.new(warp.outputs[1], add.inputs[0])
    m.t.links.new(v, add.inputs[2])
    cells = m.node("TexVoronoi", feature="DISTANCE_TO_EDGE", ins={"Scale": 24.0})
    m.t.links.new(add.outputs[0], cells.inputs["Vector"])
    h = m.math("SMOOTH_MIN", cells.outputs[0], 0.22, 0.2)
    fine = m.noise(90, 3, vec=v)
    h2 = m.math("MULTIPLY_ADD", fine, 0.08, h)
    m.set("Normal", m.bump(h2, 0.75 * grain, 0.055))
    dirt = m.range(h, 0.0, 0.16, 0.35, 1.0)
    big = m.range(m.noise(1.2, 3, vec=v), 0.3, 0.7, 0.86, 1.1)
    k = m.math("MULTIPLY", dirt, big)
    m.set("Base Color", m.mix(1.0, (*color, 1), k, "MULTIPLY"))
    m.set("Roughness", m.range(fine, 0.3, 0.7, 0.38, 0.6))
    return m


def wood(light, dark, scale=1.0, axis="X", rough=0.38, coat=0.25, seed=0.0, ring=2.2):
    """Plain-sawn boards: stretched noise for the figure, finer streaks for the pores."""
    m = Mat("wood", light, rough, Coat_Weight=coat, Coat_Roughness=0.22)
    s = (0.10, 1.0, 1.0) if axis == "X" else (1.0, 0.10, 1.0)
    info = m.node("ObjectInfo")
    v = m.coord(tuple(x * scale for x in s), loc=(seed, seed * 1.7, 0))
    off = m.node("VectorMath", operation="MULTIPLY_ADD", ins={1: (37.0, 53.0, 19.0)})
    m.t.links.new(info.outputs["Random"], off.inputs[0])
    m.t.links.new(v, off.inputs[2])
    v = off.outputs[0]
    base = m.noise(ring, 3, 0.55, v, 0.6)
    rings = m.math("FRACT", m.math("MULTIPLY", base, 7.0))
    rings = m.math("PINGPONG", rings, 0.5)
    fig = m.range(rings, 0.0, 0.5, 0.0, 1.0)
    sv = m.coord(tuple(x * scale for x in ((0.025, 1, 1) if axis == "X" else (1, 0.025, 1))), loc=(seed, 0, 0))
    off2 = m.node("VectorMath", operation="MULTIPLY_ADD", ins={1: (11.0, 91.0, 7.0)})
    m.t.links.new(info.outputs["Random"], off2.inputs[0])
    m.t.links.new(sv, off2.inputs[2])
    pores = m.noise(46, 4, 0.7, off2.outputs[0])
    f = m.math("ADD", m.math("MULTIPLY", fig, 0.55), m.math("MULTIPLY", m.range(pores, 0.35, 0.7, 0, 1), 0.6))
    col = m.ramp(f, [(0.05, dark), (0.5, tuple((a + b) / 2 for a, b in zip(light, dark))), (0.95, light)])
    tone = m.range(info.outputs["Random"], 0, 1, 0.62, 1.18)
    m.set("Base Color", m.mix(1.0, col, tone, "MULTIPLY"))
    m.set("Roughness", m.range(pores, 0.3, 0.7, rough * 1.35, rough * 0.8))
    m.set("Normal", m.bump(pores, 0.12, 0.02))
    return m


def weave(color, dark, pitch=0.045, fleck=None, holes=0.0, seed=0.0):
    """Grille cloth: over-and-under threads with bump, optional pale flecks and open gaps."""
    m = Mat("cloth", color, 0.85, Sheen_Weight=0.15)
    c = m.coord((1 / pitch, 1 / pitch, 0.0))
    sep = m.node("SeparateXYZ")
    m.t.links.new(c, sep.inputs[0])
    x, y = sep.outputs[0], sep.outputs[1]
    fx, fy = m.math("FRACT", x), m.math("FRACT", y)
    ix, iy = m.math("FLOOR", x), m.math("FLOOR", y)
    par = m.math("MODULO", m.math("ABSOLUTE", m.math("ADD", ix, iy)), 2.0)
    par = m.math("GREATER_THAN", par, 0.5)
    inv = m.math("SUBTRACT", 1.0, par)
    pi = math.pi
    sx, sy = m.math("SINE", m.math("MULTIPLY", fx, pi)), m.math("SINE", m.math("MULTIPLY", fy, pi))
    # thread along x rises in the middle of the cell, rounded across y, and the other way round
    a = m.math("MULTIPLY", m.math("POWER", sy, 0.5), m.math("MULTIPLY_ADD", sx, 0.45, 0.55))
    b = m.math("MULTIPLY", m.math("POWER", sx, 0.5), m.math("MULTIPLY_ADD", sy, 0.45, 0.55))
    h = m.math("ADD", m.math("MULTIPLY", a, inv), m.math("MULTIPLY", b, par))
    cell = m.node("CombineXYZ")
    m.t.links.new(ix, cell.inputs[0])
    m.t.links.new(iy, cell.inputs[1])
    rnd = m.node("TexWhiteNoise", noise_dimensions="3D")
    m.t.links.new(cell.outputs[0], rnd.inputs[0])
    tone = m.range(rnd.outputs[0], 0, 1, 0.72, 1.15)
    col = m.mix(1.0, (*color, 1), tone, "MULTIPLY")
    if fleck:
        k = m.math("MODULO", m.math("ABSOLUTE", m.math("ADD", ix, m.math("MULTIPLY", iy, 3.0))), 8.0)
        hit = m.math("MULTIPLY", m.math("COMPARE", k, 3.0, 0.2), m.range(rnd.outputs[0], 0, 1, 0.35, 0.8))
        col = m.mix(hit, col, (*fleck, 1))
    col = m.mix(m.range(h, 0.15, 0.75, 1.0, 0.0), col, (*dark, 1))
    m.set("Base Color", col)
    m.set("Normal", m.bump(h, 0.9, pitch * 0.45))
    if holes > 0:
        m.set("Alpha", m.math("GREATER_THAN", h, holes))
    return m


def paint(color, metallic=0.0, rough=0.32, coat=0.6, peel=0.12):
    """Baked enamel with orange peel and faint handling marks."""
    m = Mat("paint", color, rough, metallic, Coat_Weight=coat, Coat_Roughness=0.10)
    p = m.noise(26, 2, 0.4)
    m.set("Normal", m.bump(p, peel, 0.012))
    m.set("Coat Normal", m.bump(p, peel, 0.012))
    wear = m.noise(3.2, 5, 0.6)
    m.set("Roughness", m.range(wear, 0.35, 0.7, rough * 0.85, rough * 1.25))
    return m


def brushed(color, rough=0.33, metal=1.0, axis="X", coat=0.0):
    """Brushed sheet: long hairlines along `axis`."""
    m = Mat("brushed", color, rough, metal, Anisotropic=0.75, Coat_Weight=coat, Coat_Roughness=0.15)
    m.set("Tangent", m.node("Tangent", direction_type="UV_MAP").outputs[0] if False else _axis_tangent(m, axis))
    s = (0.02, 1, 1) if axis == "X" else (1, 0.02, 1)
    a = m.noise(130, 4, 0.75, m.coord(s))
    b = m.noise(40, 3, 0.6, m.coord((s[0] * 0.5, s[1], 1) if axis == "X" else (1, s[1] * 0.5, 1)))
    lines = m.math("ADD", m.math("MULTIPLY", a, 0.6), m.math("MULTIPLY", b, 0.4))
    m.set("Roughness", m.range(lines, 0.35, 0.65, rough * 0.72, rough * 1.4))
    m.set("Base Color", m.mix(1.0, (*color, 1), m.range(lines, 0.3, 0.7, 0.80, 1.10), "MULTIPLY"))
    m.set("Normal", m.bump(lines, 0.10, 0.006))
    return m


def _axis_tangent(m, axis):
    n = m.node("CombineXYZ", ins={0: 1.0 if axis == "X" else 0.0, 1: 0.0 if axis == "X" else 1.0, 2: 0.0})
    return n.outputs[0]


# ---------------------------------------------------------------- meshes


def put(name, me, mat, loc=(0, 0, 0), rot=(0, 0, 0), smooth=35):
    ob = bpy.data.objects.new(name, me)
    ob.location, ob.rotation_euler = loc, rot
    bpy.context.collection.objects.link(ob)
    if mat:
        me.materials.append(mat.m if isinstance(mat, Mat) else mat)
    if smooth:
        me.shade_smooth()
        me.set_sharp_from_angle(angle=math.radians(smooth))
    return ob


def bevel(ob, width, segments=4, angle=35):
    b = ob.modifiers.new("b", "BEVEL")
    b.width, b.segments = width, segments
    b.limit_method = "ANGLE"
    b.angle_limit = math.radians(angle)
    b.harden_normals = True
    return ob


def outline(w, h, r, n=10):
    """Rounded rectangle, counter-clockwise."""
    pts = []
    r = max(r, 1e-4)
    for cx, cy, a0 in ((w / 2 - r, h / 2 - r, 0), (-w / 2 + r, h / 2 - r, 90), (-w / 2 + r, -h / 2 + r, 180), (w / 2 - r, -h / 2 + r, 270)):
        for i in range(n + 1):
            a = math.radians(a0 + 90 * i / n)
            pts.append((cx + r * math.cos(a), cy + r * math.sin(a)))
    return pts


def slab(name, w, h, depth, r, mat, loc=(0, 0, 0), edge=0.0, holes=(), seg=5, corner=10):
    """Plate with its face at z = loc.z and its back `depth` below; rounded corners `r`, edge
    rounding `edge`. `holes` are (cx, cy, w, h, r) openings right through it."""
    cu = bpy.data.curves.new(name, "CURVE")
    cu.dimensions = "2D"
    cu.fill_mode = "BOTH"
    rings = [(outline(w - 2 * edge, h - 2 * edge, max(r - edge, 0.001), corner), 0, 0)]
    for hx, hy, hw, hh, hr in holes:
        rings.append((outline(hw + 2 * edge, hh + 2 * edge, hr + edge, corner), hx, hy))
    for pts, ox, oy in rings:
        sp = cu.splines.new("POLY")
        sp.points.add(len(pts) - 1)
        for p, (x, y) in zip(sp.points, pts):
            p.co = (x + ox, y + oy, 0, 1)
        sp.use_cyclic_u = True
    cu.extrude = max(depth / 2 - edge, 0.0005)
    cu.bevel_depth = edge
    cu.bevel_resolution = seg
    tmp = bpy.data.objects.new("tmp", cu)
    bpy.context.collection.objects.link(tmp)
    dg = bpy.context.evaluated_depsgraph_get()
    me = bpy.data.meshes.new_from_object(tmp.evaluated_get(dg))
    bpy.data.objects.remove(tmp)
    me.transform(Matrix.Translation((0, 0, -depth / 2)))
    me.materials.clear()
    return put(name, me, mat, loc, smooth=40)


def lathe(name, profile, mat, loc=(0, 0, 0), n=96, rot=(0, 0, 0), smooth=35, flute=None):
    """Solid of revolution around Z from (radius, z) pairs, top to bottom. `flute` = (count,
    depth, r_min): grooves cut into everything outside r_min."""
    bm = bmesh.new()
    rings = []
    for r, z in profile:
        if r < 1e-6:
            rings.append([bm.verts.new((0, 0, z))])
            continue
        ring = []
        for i in range(n):
            a = 2 * math.pi * i / n
            k = r
            if flute and r > flute[2]:
                # a ridge, not a groove, stands at twelve o'clock
                k = r - flute[1] * (0.5 - 0.5 * math.cos((a - math.pi / 2) * flute[0])) ** 2.2
            ring.append(bm.verts.new((k * math.cos(a), k * math.sin(a), z)))
        rings.append(ring)
    for a, b in zip(rings, rings[1:]):
        if len(a) == 1 and len(b) == 1:
            continue
        for i in range(n):
            j = (i + 1) % n
            if len(a) == 1:
                bm.faces.new((a[0], b[i], b[j]))
            elif len(b) == 1:
                bm.faces.new((a[i], b[0], a[j]))
            else:
                bm.faces.new((a[i], b[i], b[j], a[j]))
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    bm.free()
    return put(name, me, mat, loc, rot, smooth)


def ribbon(name, profile, width, mat, lift=0.004, n=12):
    """Painted line that follows a (radius, z) profile outwards along +Y."""
    pts = []
    for (r0, z0), (r1, z1) in zip(profile, profile[1:]):
        for i in range(n):
            t = i / n
            pts.append((r0 + (r1 - r0) * t, z0 + (z1 - z0) * t))
    pts.append(profile[-1])
    vs = [(x, r + lift * 0.6, z + lift) for r, z in pts for x in (-width / 2, width / 2)]
    fs = [(2 * i, 2 * i + 1, 2 * i + 3, 2 * i + 2) for i in range(len(pts) - 1)]
    me = bpy.data.meshes.new(name)
    me.from_pydata(vs, [], fs)
    me.update()
    return put(name, me, mat)


def box(name, size, mat, loc=(0, 0, 0), rot=(0, 0, 0), edge=0.0, seg=3):
    bm = bmesh.new()
    bmesh.ops.create_cube(bm, size=1)
    for v in bm.verts:
        v.co = Vector((v.co.x * size[0], v.co.y * size[1], v.co.z * size[2]))
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    bm.free()
    ob = put(name, me, mat, loc, rot)
    if edge:
        bevel(ob, edge, seg)
    return ob


def tube(name, pts, radius, mat, res=24, bev=8):
    """Smooth pipe through points."""
    cu = bpy.data.curves.new(name, "CURVE")
    cu.dimensions = "3D"
    cu.resolution_u = res
    cu.bevel_depth = radius
    cu.bevel_resolution = bev
    cu.use_fill_caps = True
    sp = cu.splines.new("BEZIER")
    sp.bezier_points.add(len(pts) - 1)
    for p, co in zip(sp.bezier_points, pts):
        p.co = co
        p.handle_left_type = p.handle_right_type = "AUTO"
    ob = bpy.data.objects.new(name, cu)
    bpy.context.collection.objects.link(ob)
    cu.materials.append(mat.m if isinstance(mat, Mat) else mat)
    return ob


def catcher(size=60, z=0.0):
    """Ground that only receives the shadow."""
    ob = box("floor", (size, size, 0.01), Mat("c", (0.5, 0.5, 0.5), 1.0), (0, 0, z - 0.005))
    ob.is_shadow_catcher = True
    return ob


def screw(loc, r=0.065, turn=0.4, mat=None):
    """Pan head cross screw."""
    m = mat or Mat("screw", (0.62, 0.61, 0.59), 0.26, 1.0)
    x, y, z = loc
    lathe("screw", [(0, 0.028), (r * 0.5, 0.027), (r * 0.8, 0.021), (r * 0.96, 0.010), (r, 0.0), (r, -0.02)], m, (x, y, z), 48)
    dark = Mat("slot", (0.012, 0.011, 0.01), 0.7)
    for a in (0, math.pi / 2):
        box("slot", (r * 1.15, r * 0.26, 0.02), dark, (x, y, z + 0.0205), (0, 0, turn + a))


# ---------------------------------------------------------------- output


def render(path, samples=128, alpha=False, hdr=False):
    sc = bpy.context.scene
    sc.cycles.samples = max(8, int(samples * SAMPLES))
    sc.render.film_transparent = alpha
    st = sc.render.image_settings
    if hdr:
        st.file_format = "OPEN_EXR"
        st.color_depth = "32"
        st.color_mode = "RGBA"
    else:
        st.file_format = "PNG"
        st.color_depth = "8"
        st.color_mode = "RGBA" if alpha else "RGB"
    sc.render.filepath = path
    bpy.ops.render.render(write_still=True)
    return path


def load(path):
    """Pixels as float32 h x w x 4, top row first, as stored."""
    im = bpy.data.images.load(path, check_existing=False)
    if not path.endswith(".exr"):
        im.colorspace_settings.name = "Non-Color"
    im.alpha_mode = "CHANNEL_PACKED"
    w, h = im.size
    a = np.empty(w * h * 4, np.float32)
    im.pixels.foreach_get(a)
    bpy.data.images.remove(im)
    return a.reshape(h, w, 4)[::-1].copy()


def save(path, a, quality=90):
    """Float h x w x (1, 3, 4) in 0..1 to PNG or JPEG by the extension."""
    h, w, c = a.shape
    full = np.ones((h, w, 4), np.float32)
    if c == 1:
        full[..., :3] = a
    else:
        full[..., :c] = a
    im = bpy.data.images.new("out", w, h, alpha=c == 4, float_buffer=False)
    im.colorspace_settings.name = "Non-Color"
    im.alpha_mode = "CHANNEL_PACKED"
    im.pixels.foreach_set(np.clip(full[::-1], 0, 1).ravel())
    im.update()
    sc = bpy.context.scene
    st = sc.render.image_settings
    keep = (st.file_format, st.color_mode)
    jpg = path.endswith(".jpg")
    st.file_format = "JPEG" if jpg else "PNG"
    st.color_mode = "RGBA" if c == 4 else "BW" if c == 1 else "RGB"
    st.color_depth = "8"
    st.quality = quality
    st.compression = 100
    st.color_management = "OVERRIDE"
    st.view_settings.view_transform = "Raw"
    st.view_settings.look = "None"
    im.save_render(path, scene=sc)
    st.color_management = "FOLLOW_SCENE"
    st.file_format, st.color_mode = keep
    bpy.data.images.remove(im)
    print(f"{os.path.basename(path)}: {w}x{h}, {os.path.getsize(path)} bytes")


def settle(a, body, start=0.72):
    """Fades what lies outside the radius `body` (share of half the frame) to nothing at the
    border, so that a shadow never ends in a straight cut."""
    h, w, _ = a.shape
    y, x = np.mgrid[0:h, 0:w]
    dx, dy = np.abs(x - w / 2 + 0.5) / (w / 2), np.abs(y - h / 2 + 0.5) / (h / 2)
    d = np.maximum(np.maximum(dx, dy), np.hypot(dx, dy) * 0.92)
    k = np.clip((1 - d) / (1 - max(start, body)), 0, 1)
    k = k * k * (3 - 2 * k)
    a = a.copy()
    a[..., 3] *= np.where(np.hypot(dx, dy) < body, 1, k)
    return a


def fade(a, px):
    """The same for wide pictures: the outermost `px` pixels fade out."""
    h, w, _ = a.shape
    y, x = np.mgrid[0:h, 0:w]
    k = np.clip(np.minimum(np.minimum(x, w - 1 - x), np.minimum(y, h - 1 - y)) / px, 0, 1)
    a = a.copy()
    a[..., 3] *= k * k * (3 - 2 * k)
    return a


def pack(path, frames, tmp, quality=90):
    """A knob: every position as its own JPEG and alpha PNG in one file, so that showing one does not
    decode the others. Layout: count, then for each frame the lengths of both (u32, little
    endian), then the data."""
    import struct
    blobs = []
    for a in frames:
        j, p = os.path.join(tmp, "f.jpg"), os.path.join(tmp, "f.png")
        save(j, spill(a[..., :3], a[..., 3], 4), quality)
        save(p, a[..., 3:4])
        blobs += [open(j, "rb").read(), open(p, "rb").read()]
    with open(path, "wb") as f:
        f.write(struct.pack("<I", len(frames)))
        f.write(struct.pack(f"<{len(blobs)}I", *map(len, blobs)))
        for b in blobs:
            f.write(b)
    print(f"{os.path.basename(path)}: {len(frames)} frames, {os.path.getsize(path)} bytes")


def spill(rgb, alpha, steps=24):
    """Carries the colour of the body outwards under its edge, so JPEG has no hard black border."""
    c, k = rgb * alpha[..., None], alpha.copy()
    solid = alpha > 0.98
    out = np.where(solid[..., None], rgb, 0)
    have = solid.astype(np.float32)
    for _ in range(steps):
        s, n = np.zeros_like(out), np.zeros_like(have)
        for ax, d in ((0, 1), (0, -1), (1, 1), (1, -1)):
            s += np.roll(out * have[..., None], d, ax)
            n += np.roll(have, d, ax)
        new = (have == 0) & (n > 0)
        out[new] = (s[new].T / n[new]).T
        have[new] = 1
    mean = rgb[solid].mean(0)
    out[have == 0] = mean
    return out


def save_photo(out, name, a, quality=88):
    """Colour as JPEG and, when the picture has a silhouette, its alpha as a grey PNG."""
    al = a[..., 3]
    if al.min() < 0.99:
        save(os.path.join(out, name + ".jpg"), spill(a[..., :3], al), quality)
        save(os.path.join(out, name + "-a.png"), al[..., None])
    else:
        save(os.path.join(out, name + ".jpg"), a[..., :3], quality)
