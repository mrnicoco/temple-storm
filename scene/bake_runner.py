"""Background bake runner (Phase 4): blender -b <scene copy>.blend --python scene/bake_runner.py -- SRC [SRC ...]
Bakes each source with scene/bake_light.py and writes lightmaps next to the build; progress in bake_progress.json."""
import bpy, os, sys, json, time
HERE = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, HERE)
import bake_light
args = sys.argv[sys.argv.index("--") + 1:]
samples = int(os.environ.get("BAKE_SAMPLES", "128"))
out_dirs = os.environ["BAKE_OUT"].split(os.pathsep)
meta = os.environ["BAKE_META"]; prog = os.environ["BAKE_PROGRESS"]
prefs = bpy.context.preferences.addons["cycles"].preferences
prefs.compute_device_type = 'METAL'; prefs.get_devices()
for d in prefs.devices: d.use = True
sc = bpy.data.scenes["StormRuins"]; bpy.context.window_manager  # noqa
state = {"sources": args, "done": [], "samples": samples, "started": time.time()}
json.dump(state, open(prog, "w"))
for s in args:
    t0 = time.time(); state["current"] = s; json.dump(state, open(prog, "w"))
    arrays = bake_light.bake(sc, s, samples=samples)
    p99 = bake_light.save(arrays, s, out_dirs, meta)
    state["done"].append({"source": s, "seconds": round(time.time() - t0, 1), "p99": p99}); state["current"] = None
    json.dump(state, open(prog, "w"))
state["finished"] = time.time(); json.dump(state, open(prog, "w"))
