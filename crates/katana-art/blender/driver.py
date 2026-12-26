"""The speaker behind the grille, seen past its edge: the close-up on which the microphones are placed.

The interface draws the grid and the microphones over it, so the camera is part of the contract:
`plane()` prints the homography from (offset along the cone, distance from it) to the picture,
which `ui/mic-view.slint` holds."""

import math
import os

import bpy
import numpy as np
from mathutils import Matrix, Vector

from amps import speaker
from rooms import persp
from studio import Mat, area, lathe, load, look, render, reset, save, slab, world_gradient

W, H = 1200, 800
LOC, AT, FOV = Vector((-5.4, 4.0, 6.0)), Vector((0.35, 0.05, 1.0)), 34


def plane(cam):
    """3 x 3 matrix that takes (x, z, 1) of the plane y = 0 to the picture, in shares of its size."""
    f = (W / 2) / math.tan(cam.data.angle / 2)
    bpy.context.view_layer.update()
    m = cam.matrix_world.inverted()
    rows = []
    for k in ((f / W, 0, -0.5), (0, -f / H, -0.5)):
        rows.append([k[0] * m[0][c] + k[1] * m[1][c] + k[2] * m[2][c] for c in (0, 2, 3)])
    rows.append([-m[2][c] for c in (0, 2, 3)])
    s = rows[2][2]
    h = Matrix([[v / s for v in r] for r in rows])
    print("HOMOGRAPHY", [[round(v, 5) for v in r] for r in h])
    print("INVERSE", [[round(v, 5) for v in r] for r in h.inverted()])


def driver(out, tmp):
    reset()
    look("AgX", "AgX - Medium High Contrast", 0.35)
    cam = persp(LOC, AT, FOV, (LOC - Vector((0, 0, 0))).length, 4.0, W, H)
    cam.data.sensor_fit = "HORIZONTAL"
    # upright along y, the axis of the speaker lies flat
    back = (LOC - AT).normalized()
    right = Vector((0, 1, 0)).cross(back).normalized()
    cam.matrix_world = Matrix((right, back.cross(right), back)).transposed().to_4x4()
    cam.location = LOC
    speaker(0, 0, 0, 1.5)
    # the board it is screwed to, dark, and the ring of its cut-out
    board = Mat("board", (0.010, 0.0098, 0.0095), 0.75)
    board.set("Normal", board.bump(board.noise(18, 5), 0.25, 0.02))
    slab("baffle", 40, 40, 0.3, 0.1, board, (0, 0, -0.42), holes=[(0, 0, 2.96, 2.96, 1.479)], corner=40)
    lathe("ring", [(1.50, -0.10), (1.60, -0.11), (1.63, -0.14), (1.63, -0.42)], Mat("ring", (0.03, 0.03, 0.032), 0.4, 0.7), n=160)
    area((-2.5, 5.0, 4.0), (0, 0, 0), 1.8, 420, (1, 0.95, 0.88))
    area((5.5, 2.0, 2.2), (0.6, 0, 0), 1.0, 240, (1.0, 0.66, 0.38), 2.4)
    area((-5.0, -1.5, 2.0), (0, 0, -0.3), 0.8, 110, (0.65, 0.8, 1.0), 2.2)
    world_gradient((0.05, 0.05, 0.055), (0.012, 0.012, 0.012), 0.6)
    plane(cam)
    a = load(render(os.path.join(tmp, "driver.png"), 400))
    # the board goes into the dark around the speaker
    y, x = np.mgrid[0:H, 0:W]
    d = np.hypot((x / W - 0.36) / 0.62, (y / H - 0.50) / 0.66)
    k = np.clip((1.0 - d) / 0.45, 0, 1)
    # and nothing is left of it at the border of the picture
    side = np.minimum(np.minimum(x, W - 1 - x) / W, np.minimum(y, H - 1 - y) / H)
    k = np.minimum(k, np.clip(side / 0.045, 0, 1))
    k = (k * k * (3 - 2 * k))[..., None]
    a[..., :3] = a[..., :3] * k + np.array((14, 13, 12), np.float32) / 255 * (1 - k)
    save(os.path.join(out, "driver.jpg"), a[..., :3], 90)


JOBS = {"driver": driver}
