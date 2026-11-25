"""Lightmap bakes (Phase 4).

setup(scene) prepares the targets: one 2048 atlas for the static temple (UV "LM", see lightmap_uv.py) and one
2048 map for the terrain (UV "LM" = ((x + 65) / 130, (y + 65) / 130), the viewer's mapping). Bake materials give
surfaces a realistic albedo so light bounces correctly; dynamic pieces are excluded. bake(scene, source) bakes
one source alone: moon / brazierL / brazierR -> indirect only (their direct light stays real-time);
sky -> direct + indirect (replaces the viewer's flat hemisphere light). save(...) writes log-encoded JPEGs.
"""
import bpy, os, math, json, numpy as np

RES = 2048
TEMPLE_ALBEDO = (0.30, 0.29, 0.27)        # weathered granite, linear
GROUND_ALBEDO = (0.16, 0.15, 0.12)        # mixed grass, dirt and scree, linear
DYNAMIC = ("Drum_Fallen", "Block_Stone", "Boulder_")
SOURCES = {"moon": ("Light_Moon", {'INDIRECT'}), "sky": (None, {'DIRECT', 'INDIRECT'}),
           "brazierL": ("Light_BrazierL", {'INDIRECT'}), "brazierR": ("Light_BrazierR", {'INDIRECT'})}


def _bake_mat(name, albedo, image):
    m = bpy.data.materials.get(name) or bpy.data.materials.new(name)
    m.use_nodes = True; nt = m.node_tree; nt.nodes.clear()
    bsdf = nt.nodes.new("ShaderNodeBsdfDiffuse"); bsdf.inputs[0].default_value = (*albedo, 1.0)
    out = nt.nodes.new("ShaderNodeOutputMaterial"); nt.links.new(bsdf.outputs[0], out.inputs[0])
    uvn = nt.nodes.new("ShaderNodeUVMap"); uvn.uv_map = "LM"
    img = nt.nodes.new("ShaderNodeTexImage"); img.image = image; nt.links.new(uvn.outputs[0], img.inputs[0])
    nt.nodes.active = img
    return m


def setup(scene):
    import lightmap_uv
    imgs = {}
    for k in ("temple", "terrain"):
        img = bpy.data.images.get("LM_" + k)
        if img is None or tuple(img.size) != (RES, RES): img = bpy.data.images.new("LM_" + k, RES, RES, float_buffer=True)
        img.colorspace_settings.name = 'Non-Color'; imgs[k] = img
    ter = scene.objects["Terrain"]; uvs = ter.data.uv_layers
    lm = uvs.get("LM") or uvs.new(name="LM")
    co = np.empty(len(ter.data.vertices) * 3); ter.data.vertices.foreach_get("co", co); co = co.reshape(-1, 3)
    li = np.empty(len(ter.data.loops), np.int64); ter.data.loops.foreach_get("vertex_index", li)
    lm.data.foreach_set("uv", np.stack([(co[li, 0] + 65) / 130, (co[li, 1] + 65) / 130], -1).ravel())
    mt = _bake_mat("Bake_Temple", TEMPLE_ALBEDO, imgs["temple"]); mg = _bake_mat("Bake_Ground", GROUND_ALBEDO, imgs["terrain"])
    saved = {}
    for o in scene.objects:
        if o.type != 'MESH': continue
        saved[o.name] = ([m for m in o.data.materials], o.hide_render)
        if o.name.startswith(DYNAMIC): o.hide_render = True; continue
        o.data.materials.clear()
        o.data.materials.append(mg if o.name == "Terrain" else mt)
    scene["_bake_saved"] = json.dumps({k: ([m.name if m else "" for m in v[0]], v[1]) for k, v in saved.items()})
    return {k: v.name for k, v in imgs.items()}


def restore(scene):
    saved = json.loads(scene.get("_bake_saved", "{}"))
    for name, (mats, hide) in saved.items():
        o = scene.objects.get(name)
        if not o: continue
        o.data.materials.clear()
        for m in mats: o.data.materials.append(bpy.data.materials.get(m) if m else None)
        o.hide_render = hide


def bake(scene, source, samples=256):
    light_name, passes = SOURCES[source]
    sc = scene; sc.render.engine = 'CYCLES'; sc.cycles.samples = samples; sc.cycles.device = 'GPU'
    bg = next(n for n in sc.world.node_tree.nodes if n.type == 'BACKGROUND')
    sky_strength = bg.inputs[1].default_value
    if source != "sky": bg.inputs[1].default_value = 0.0
    lights = [o for o in sc.objects if o.type == 'LIGHT']
    for o in lights: o.hide_render = (o.name != light_name)
    for s in bpy.data.scenes:
        for vl in s.view_layers:
            for o in s.objects:
                try: o.select_set(False, view_layer=vl)
                except Exception: pass
    targets = [o for o in sc.objects if o.type == 'MESH' and not o.hide_render]
    for o in targets: o.select_set(True)
    bpy.context.view_layer.objects.active = targets[0]
    sc.render.bake.target = 'IMAGE_TEXTURES'; sc.render.bake.margin = 6; sc.render.bake.margin_type = 'EXTEND'
    bpy.ops.object.bake(type='DIFFUSE', pass_filter=passes, target='IMAGE_TEXTURES')
    bg.inputs[1].default_value = sky_strength
    for o in lights: o.hide_render = False
    out = {}
    for k in ("temple", "terrain"):
        img = bpy.data.images["LM_" + k]; a = np.empty(RES * RES * 4, np.float32); img.pixels.foreach_get(a)
        out[k] = a.reshape(RES, RES, 4)[..., :3].copy()
    return out


def save(arrays, source, out_dirs, meta_path):
    """Log encoding per channel: e = log2(1 + k L) / log2(1 + k Lmax), decoded in the viewer from lightmaps.json."""
    meta = json.load(open(meta_path)) if os.path.exists(meta_path) else {}
    bakesc = bpy.data.scenes["GraniteBake"]; bakesc.view_settings.view_transform = 'Standard'
    st = bakesc.render.image_settings; st.file_format = 'JPEG'; st.color_mode = 'RGB'; st.quality = 92
    for k, a in arrays.items():
        a = np.maximum(a, 0.0); lmax = float(np.percentile(a, 99.9)) * 1.2 + 1e-6; kk = 64.0 / lmax
        e = np.clip(np.log2(1 + kk * a) / math.log2(1 + kk * lmax), 0, 1)
        name = f"lm_{k}_{source}"
        img = bpy.data.images.get(name) or bpy.data.images.new(name, RES, RES, alpha=False)
        img.colorspace_settings.name = 'Non-Color'
        img.pixels.foreach_set(np.concatenate([e, np.ones((RES, RES, 1))], -1).astype(np.float32).ravel())
        for d in out_dirs: img.save_render(os.path.join(d, name + ".jpg"), scene=bakesc)
        meta[name] = {"k": kk, "lmax": lmax}
    json.dump(meta, open(meta_path, "w"), indent=1)
    return {k: round(float(np.percentile(np.maximum(a, 0), 99)), 4) for k, a in arrays.items()}
