"""Fire flipbook (Phase 5.3): Mantaflow fire simulation rendered as a looping atlas.

Run in a background Blender process:  blender -b --factory-startup --python scene/fire_sim.py -- OUT_DIR [RES]
Builds a gas domain (1.6 x 1.6 x 2.4 m) over a disc emitter shaped like the coal bed, bakes 140 frames, renders frames
45-140 with an orthographic camera (R = flame, G = heat, emission only, no smoke), then assembles a 64-frame loop
(cross-fade of the last 32 rendered frames into the first 32) as an 8 x 8 atlas: fire_flipbook.png + fire_flipbook.json.
Progress in OUT_DIR/fire_progress.json.
"""
import bpy, os, sys, json, time, math
import numpy as np

args = sys.argv[sys.argv.index("--") + 1:]
OUT = args[0]; RES = int(args[1]) if len(args) > 1 else 64
END, R0, NREND, LOOP = 140, 45, 96, 64
FW, FH = 192, 288                     # one frame (1.6 x 2.4 m)
os.makedirs(OUT, exist_ok=True)
PROG = os.path.join(OUT, "fire_progress.json"); state = {"started": time.time(), "res": RES, "stage": "build"}
def save(**kw): state.update(kw); json.dump(state, open(PROG, "w"))
save()

bpy.ops.wm.read_factory_settings(use_empty=True)
sc = bpy.context.scene
sc.frame_start, sc.frame_end = 1, END
bpy.ops.mesh.primitive_cube_add(size=1.0, location=(0, 0, 1.2)); dom = bpy.context.object; dom.name = "FireDomain"
dom.scale = (1.6, 1.6, 2.4); bpy.ops.object.transform_apply(scale=True)
md = dom.modifiers.new("Fluid", 'FLUID'); md.fluid_type = 'DOMAIN'; ds = md.domain_settings
ds.domain_type = 'GAS'; ds.resolution_max = RES; ds.use_adaptive_domain = False
ds.cache_directory = os.path.join(OUT, "cache"); ds.cache_type = 'ALL'; ds.cache_frame_start = 1; ds.cache_frame_end = END
ds.vorticity = 0.3; ds.burning_rate = 0.55; ds.flame_smoke = 0.0; ds.flame_vorticity = 0.95; ds.flame_max_temp = 3.0
ds.use_dissolve_smoke = True; ds.dissolve_speed = 8
bpy.ops.mesh.primitive_cylinder_add(radius=0.42, depth=0.06, location=(0, 0, 0.16)); em = bpy.context.object; em.name = "FireEmitter"
mf = em.modifiers.new("Fluid", 'FLUID'); mf.fluid_type = 'FLOW'; fs = mf.flow_settings
fs.flow_type = 'FIRE'; fs.flow_behavior = 'INFLOW'; fs.flow_source = 'MESH'; fs.surface_distance = 0.6
fs.fuel_amount = 1.5; fs.temperature = 1.4; fs.subframes = 1; fs.surface_distance = 0.3
tex = bpy.data.textures.new("FireSpots", 'CLOUDS'); tex.noise_scale = 0.22; tex.noise_depth = 2
fs.use_texture = True; fs.noise_texture = tex; fs.texture_map_type = 'AUTO'; fs.texture_size = 1.0
fs.texture_offset = 0.0; fs.keyframe_insert("texture_offset", frame=1); fs.texture_offset = 3.0; fs.keyframe_insert("texture_offset", frame=END)   # moving hot spots: separate tongues
bpy.ops.object.effector_add(type='TURBULENCE', location=(0, 0, 1.0)); tb = bpy.context.object
tb.field.strength = 4.0; tb.field.size = 0.2; tb.field.flow = 0.0
save(stage="bake")
with bpy.context.temp_override(object=dom, active_object=dom, selected_objects=[dom], scene=sc):
    bpy.ops.fluid.bake_all()
save(stage="render", bake_s=round(time.time() - state["started"]))

# Emission-only volume: R = flame, G = heat (temperature), no density
m = bpy.data.materials.new("FireVol"); m.use_nodes = True; nt = m.node_tree; nt.nodes.clear()
out = nt.nodes.new("ShaderNodeOutputMaterial")
def attr(name):
    n = nt.nodes.new("ShaderNodeAttribute"); n.attribute_name = name; return n.outputs["Fac"]
comb = nt.nodes.new("ShaderNodeCombineColor"); nt.links.new(attr("flame"), comb.inputs[0]); nt.links.new(attr("temperature"), comb.inputs[1])
em_n = nt.nodes.new("ShaderNodeEmission"); nt.links.new(comb.outputs[0], em_n.inputs["Color"]); em_n.inputs["Strength"].default_value = 1.0
nt.links.new(em_n.outputs[0], out.inputs["Volume"])
dom.data.materials.append(m); em.hide_render = True
cam = bpy.data.objects.new("Cam", bpy.data.cameras.new("Cam")); sc.collection.objects.link(cam); sc.camera = cam
cam.data.type = 'ORTHO'; cam.data.ortho_scale = 2.4; cam.location = (0, -6, 1.2); cam.rotation_euler = (math.radians(90), 0, 0)
sc.render.engine = 'CYCLES'; sc.cycles.samples = 16; sc.cycles.volume_step_rate = 0.5
try:
    p = bpy.context.preferences.addons["cycles"].preferences; p.compute_device_type = 'METAL'; p.get_devices()
    for d in p.devices: d.use = True
    sc.cycles.device = 'GPU'
except Exception: pass
sc.render.resolution_x, sc.render.resolution_y = FW, FH; sc.render.film_transparent = False
sc.world = bpy.data.worlds.new("Black"); sc.world.use_nodes = True; sc.world.node_tree.nodes["Background"].inputs[1].default_value = 0.0
sc.view_settings.view_transform = 'Standard'
sc.render.image_settings.file_format = 'OPEN_EXR'; sc.render.image_settings.color_depth = '32'
frames = []
for i, f in enumerate(range(R0, R0 + NREND)):
    sc.frame_set(f); path = os.path.join(OUT, "frames", f"f{f:03d}.exr"); sc.render.filepath = path
    bpy.ops.render.render(write_still=True)
    img = bpy.data.images.load(path); a = np.empty(FW * FH * 4, np.float32); img.pixels.foreach_get(a); bpy.data.images.remove(img)
    frames.append(a.reshape(FH, FW, 4)[..., :2].copy())
    if i % 8 == 0: save(stage="render", frame=i)
F = np.stack(frames)                                   # (96, H, W, 2)
loop = F[:LOOP].copy(); X = NREND - LOOP              # cross-fade the tail (frames 64..95) into the head (0..31)
for k in range(X):
    w = k / X; loop[k] = F[LOOP + k] * (1 - w) + F[k] * w
scale = np.percentile(loop[..., 0], 99.8) + 1e-6; hscale = np.percentile(loop[..., 1], 99.8) + 1e-6
atlas = np.zeros((FH * 8, FW * 8, 4), np.float32); atlas[..., 3] = 1
for k in range(LOOP):
    r, c = divmod(k, 8)
    tile = np.clip(np.stack([loop[k, ..., 0] / scale, loop[k, ..., 1] / hscale], -1), 0, 1) ** 0.6     # perceptual
    atlas[(7 - r) * FH:(8 - r) * FH, c * FW:(c + 1) * FW, :2] = tile          # Blender images start at the bottom row
img = bpy.data.images.new("fire_flipbook", FW * 8, FH * 8, alpha=False); img.colorspace_settings.name = 'Non-Color'
img.pixels.foreach_set(atlas.ravel()); img.filepath_raw = os.path.join(OUT, "fire_flipbook.png"); img.file_format = 'PNG'; img.save()
json.dump({"cols": 8, "rows": 8, "frames": LOOP, "fps": 24, "frame_px": [FW, FH], "size_m": [1.6, 2.4], "base_m": 0.0,
           "channels": "R flame, G heat; gamma 0.6", "emitter_z": 0.16}, open(os.path.join(OUT, "fire_flipbook.json"), "w"), indent=1)
save(stage="done", finished=time.time())
