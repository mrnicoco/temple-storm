"""Build, bake and export the Temple of the Storm scene.

Run inside Blender (Scripting tab, or `blender --background --python scene/build_scene.py`).
Creates the scene "StormRuins", bakes ambient occlusion into vertex colors,
and exports build/storm_ruins.glb (Y-up, vertex colors, no materials).
"""
import bpy, os, sys
HERE = os.path.dirname(os.path.abspath(__file__)) if "__file__" in globals() else os.getcwd()
sys.path.insert(0, HERE)
from layout import terrain, layout, box_mesh, drum_mesh

OUT = os.path.join(HERE, "..", "build")
os.makedirs(OUT, exist_ok=True)

# ---------------- build ----------------
old = bpy.data.scenes.get("StormRuins")
if old:
    for o in list(old.objects): bpy.data.objects.remove(o, do_unlink=True)
    bpy.data.scenes.remove(old)
sc = bpy.data.scenes.new("StormRuins")
bpy.context.window.scene = sc
coll = sc.collection
world = bpy.data.worlds.new("StormWorld"); sc.world = world
world.light_settings.distance = 2.5
mat = bpy.data.materials.new("StormStone")

def make(name, verts, faces, loc=(0, 0, 0), rot=(0, 0, 0), smooth=None, all_smooth=False):
    me = bpy.data.meshes.new(name); me.from_pydata(verts, [], faces); me.update()
    if all_smooth:
        for p in me.polygons: p.use_smooth = True
    elif smooth is not None:
        for p, s in zip(me.polygons, smooth): p.use_smooth = s
    me.materials.append(mat)
    ob = bpy.data.objects.new(name, me); ob.location = loc; ob.rotation_euler = rot
    coll.objects.link(ob)
    return ob

V, F, COL = terrain()
ter = make("Terrain", V, F, all_smooth=True)
attr = ter.data.color_attributes.new("BaseCol", 'FLOAT_COLOR', 'POINT')
for i, c in enumerate(COL): attr.data[i].color = (c[0], c[1], c[2], 1.0)
import terrain_fine
print('fine terrain', terrain_fine.refine(ter))   # Phase 3: 641 x 641, sculpted from the masks
for p in layout():
    if p['type'] == 'box':
        v, f = box_mesh(*p['dims']); ob = make(p['name'], v, f, p['loc'], p['rot'])
        for k, val in p.get('props', {}).items(): ob[k] = val
    else:
        v, f, s = drum_mesh(*p['dims']); make(p['name'], v, f, p['loc'], p['rot'], smooth=s)

# ---------------- limestone boulder library (Phase 2) ----------------
import boulders
for _b in boulders.make_all(sc): _b.data.materials.append(mat)

# ---------------- limestone cliffs and outcrops (Phase 3) ----------------
# ---------------- rock face along the escarpment (Phase 3) ----------------
# escarpment face: continuous surface sewn into the terrain (Phase 3, step 2); cliff_face.py / cliff_scans.py kept for reference

# ---------------- erosion (Phase 2) ----------------
import erode, math
erode.erode_all(sc.name)
eroded = [o for o in sc.objects if o.type == 'MESH' and (o.name.startswith(("Drum_", "Block_", "Cliff_")) or (o.name.startswith("Static_") and not o.name.startswith("Static_Step")))]
for o in sc.objects: o.select_set(False)
for o in eroded: o.select_set(True)
bpy.context.view_layer.objects.active = eroded[0]
bpy.ops.object.shade_smooth_by_angle(angle=math.radians(30), keep_sharp_edges=True)

# ---------------- braziers (Phase 5.2): antique bronze, on the terrain at the viewer's positions ----------------
import brazier
def place_braziers(sc):
    ter = sc.objects["Terrain"]; from mathutils import Vector
    out = []
    for side, x in (("L", -4.2), ("R", 4.2)):
        y = -9.2; Mi = ter.matrix_world.inverted()
        hit, loc, nrm, idx = ter.ray_cast(Mi @ Vector((x, y, 50.0)), (Mi.to_3x3() @ Vector((0, 0, -1))).normalized())
        z = (ter.matrix_world @ loc).z if hit else 0.0
        out += brazier.make(sc.collection, "Brazier_" + side, (x, y, z))
    return out
print('braziers', len(place_braziers(sc)))

# ---------------- lightmap UVs for the static temple (Phase 4) ----------------
import lightmap_uv
print('lightmap uv', lightmap_uv.make(sc))

# ---------------- bake AO to vertex colors ----------------
sc.render.engine = 'CYCLES'; sc.cycles.samples = 64
sc.render.bake.target = 'VERTEX_COLORS'; sc.render.bake.use_selected_to_active = False
objs = [o for o in sc.objects if o.type == 'MESH']
for o in objs:
    ca = o.data.color_attributes
    a = ca.get("AO") or ca.new("AO", 'FLOAT_COLOR', 'POINT'); ca.active_color = a
for s in bpy.data.scenes:
    for vl in s.view_layers:
        for o in s.objects:
            try: o.select_set(False, view_layer=vl)
            except Exception: pass
for o in objs: o.select_set(True)
bpy.context.view_layer.objects.active = objs[0]
bpy.ops.object.bake(type='AO', target='VERTEX_COLORS')

# Combine: terrain = base color x AO (alpha = AO), ruins = AO (floored at 0.15)
for o in objs:
    ca = o.data.color_attributes; ao = ca["AO"].data
    base = ca["BaseCol"].data if "BaseCol" in ca else None
    cav = ca["Cav"].data if "Cav" in ca else None               # boulders: carved depth darkens pits, grooves, cracks
    for i in range(len(ao)):
        a = 0.15 + 0.85 * ao[i].color[0]
        if cav is not None: a *= 1.0 - 0.7 * cav[i].color[0]
        if base is not None:
            b = base[i].color; ao[i].color = (b[0] * a, b[1] * a, b[2] * a, a)    # alpha = AO alone (Phase 3 ground shader)
        else:
            ao[i].color = (a, a, a, 1.0)
    if base is not None: ca.remove(ca["BaseCol"])
    if cav is not None: ca.remove(ca["Cav"])
    ca.active_color = ca["AO"]

# ---------------- export ----------------
bpy.ops.export_scene.gltf(filepath=os.path.join(OUT, "storm_ruins.glb"), export_format='GLB',
    use_selection=True, use_active_scene=True, export_materials='NONE', export_normals=True,
    export_yup=True, export_apply=True, export_vertex_color='ACTIVE',
    export_active_vertex_color_when_no_material=True)
print("Exported", os.path.join(OUT, "storm_ruins.glb"))
