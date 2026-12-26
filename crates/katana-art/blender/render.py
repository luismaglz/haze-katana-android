"""Renders the photographed gear of PC mode with Cycles.

usage: blender -b -P crates/katana-art/blender/render.py -- crates/katana-studio/assets/photo [name...] [--fast]

Without names everything is rendered. Uses the GPU when Cycles finds one, else the CPU."""

import os
import sys
import tempfile
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.dont_write_bytecode = True

import studio  # noqa: E402
import controls  # noqa: E402

JOBS = {
    "knob-silver": lambda o, t: controls.knobs(o, t, "silver"),
    "knob-black": lambda o, t: controls.knobs(o, t, "black"),
    "knob-cream": lambda o, t: controls.knobs(o, t, "cream"),
    "knob-gold": lambda o, t: controls.knobs(o, t, "gold"),
    "foot": controls.footswitch,
    "lamp": controls.lamps,
    "slide": controls.slide,
    "small": controls.small,
}
for part in ("bodies", "amps", "heads", "cabs", "rooms", "club", "pedals", "driver", "practice"):
    try:
        JOBS.update(__import__(part).JOBS)
    except ModuleNotFoundError as e:
        if e.name != part:
            raise

args = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
if "--fast" in args:
    studio.SAMPLES = 0.15
    controls.FRAMES = 7
names = [a for a in args if not a.startswith("--")]
out = os.path.abspath(names[0] if names else "crates/katana-studio/assets/photo")
os.makedirs(out, exist_ok=True)
with tempfile.TemporaryDirectory() as tmp:
    for name, job in JOBS.items():
        if len(names) > 1 and not any(name == n or name.startswith(n + "-") for n in names[1:]):
            continue
        t = time.time()
        job(out, tmp)
        print(f"== {name}: {time.time() - t:.1f} s", flush=True)
