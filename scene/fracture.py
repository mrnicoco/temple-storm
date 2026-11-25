"""Pre-fractured boulders (Phase 8).

run(variants, out_dirs, progress) copies each boulder template (unit radius) into a work scene, fractures it with Cell
Fracture from seed points (denser in a cone around a nominal impact zone, local -Y), fractures again every large
fragment (> BIG of the volume) for the second rupture, marks broken faces, and exports boulders_frac.glb:
  Boulder_A_whole, Boulder_A_frag_00 .., Boulder_A_frag_03_sub_00 ..
Each fragment's origin is its centre of volume; its node position is its offset in the boulder's frame (sub-fragments:
in the boulder's frame too). Colour attribute FracMask (COLOR_0): R = AO (from the template), G = broken face.
Blender coordinates: Z up (the glTF exporter converts).
"""
import bpy, bmesh, json, math, os, random, time
from mathutils import Vector

N1, N2, BIG, DENSE = 18, 6, 0.09, 0.6


def _progress(path, **kw):
    tmp = path + ".tmp"; json.dump(kw, open(tmp, "w")); os.replace(tmp, path)


def _seeds(n, rnd, dense, radius=0.85):
    pts = []
    while len(pts) < n:
        p = Vector((rnd.uniform(-1, 1), rnd.uniform(-1, 1), rnd.uniform(-1, 1)))
        if p.length > 1: continue
        p *= radius
        if len(pts) < int(n * dense):                  # cone around the nominal impact zone (local -Y)
            if p.normalized().dot(Vector((0, -1, 0))) < 0.5 or p.length < 0.35: continue
        pts.append(p)
    return pts


def _volume(ob):
    bm = bmesh.new(); bm.from_mesh(ob.data); v = _centroid(bm)[1]; bm.free(); return v


def _cell(src_bm, seeds, i):
    """Voronoi cell i: the source mesh cut by the bisector planes towards every other seed, each cut closed by a face
    (material index 1, flat, sharp border). Returns a bmesh or None when the cell misses the mesh."""
    bm = src_bm.copy(); si = seeds[i]
    for j, sj in enumerate(seeds):
        if j == i: continue
        n = (sj - si).normalized(); mid = (si + sj) * 0.5
        geom = list(bm.verts) + list(bm.edges) + list(bm.faces)
        if not bm.faces: break
        bmesh.ops.bisect_plane(bm, geom=geom, plane_co=mid, plane_no=n, clear_outer=True, clear_inner=False)
        border = [e for e in bm.edges if len(e.link_faces) == 1]
        if border:
            res = bmesh.ops.holes_fill(bm, edges=border, sides=0)
            for f in res["faces"]: f.material_index = 1; f.smooth = False
            for e in border: e.smooth = False
    if len(bm.faces) < 4: bm.free(); return None
    return bm


def _centroid(bm):
    """Centre of volume of a closed mesh (signed tetrahedra) and its volume."""
    bm2 = bm.copy(); bmesh.ops.triangulate(bm2, faces=bm2.faces)
    c, vol = Vector((0, 0, 0)), 0.0
    for f in bm2.faces:
        a, b_, c_ = (v.co for v in f.verts)
        v6 = a.dot(b_.cross(c_)); vol += v6; c += (a + b_ + c_) * v6
    bm2.free()
    return (c / (4 * vol) if abs(vol) > 1e-9 else Vector((0, 0, 0))), abs(vol) / 6


def _fracture(ob, seeds, collection):
    """Fracture ob (mesh in the boulder's frame) into Voronoi cells; returns objects whose origin is their centre of
    volume and location their offset in the boulder's frame."""
    src = bmesh.new(); src.from_mesh(ob.data); src.transform(ob.matrix_basis)
    frags = []
    for i in range(len(seeds)):
        cb = _cell(src, seeds, i)
        if cb is None: continue
        c, vol = _centroid(cb)
        if vol < 1e-5: cb.free(); continue
        bmesh.ops.translate(cb, verts=cb.verts, vec=-c)
        me = bpy.data.meshes.new(ob.name + f"_cell{i}"); cb.to_mesh(me); cb.free()
        for m in ob.data.materials: me.materials.append(m)
        fo = bpy.data.objects.new(me.name, me); fo.location = c; collection.objects.link(fo)
        frags.append(fo)
    src.free()
    return frags


def _mark(ob, ao_src=None):
    """FracMask colour (corners): R = AO, G = 1 on broken faces (material index 1)."""
    me = ob.data
    if "FracMask" in me.color_attributes: me.color_attributes.remove(me.color_attributes["FracMask"])
    ca = me.color_attributes.new("FracMask", 'FLOAT_COLOR', 'CORNER')
    ao = me.color_attributes.get("AO")
    for poly in me.polygons:
        inner = 1.0 if poly.material_index == 1 else 0.0
        for li in poly.loop_indices:
            a = 1.0
            if ao is not None and not inner:
                a = ao.data[me.loops[li].vertex_index].color[0] if ao.domain == 'POINT' else ao.data[li].color[0]
            ca.data[li].color = (a, inner, 0.0, 1.0)
    me.color_attributes.active_color = ca; me.color_attributes.render_color_index = list(me.color_attributes).index(ca)


def run(variants, out_dirs, progress):
    t0 = time.time()
    sc = bpy.data.scenes["StormRuins"]
    work = bpy.data.scenes.get("FractureWork") or bpy.data.scenes.new("FractureWork")
    col = work.collection
    for o in list(col.objects): bpy.data.objects.remove(o, do_unlink=True)
    stone = bpy.data.materials.get("StormStone.001") or bpy.data.materials.new("StormStone")
    fresh = bpy.data.materials.get("FreshStone") or bpy.data.materials.new("FreshStone")
    report = {}
    for vi, v in enumerate(variants):
        _progress(progress, stage="fracture", variant=v, done=vi, total=len(variants), seconds=round(time.time() - t0, 1))
        src = sc.objects["Boulder_" + v]
        whole = src.copy(); whole.data = src.data.copy(); whole.name = f"Boulder_{v}_whole"; whole.location = (0, 0, 0)
        whole.rotation_euler = (0, 0, 0); whole.scale = (1, 1, 1); col.objects.link(whole)
        whole.data.materials.clear(); whole.data.materials.append(stone); whole.data.materials.append(fresh)
        rnd = random.Random(1000 + vi)
        if True:
            frags = _fracture(whole, _seeds(N1, rnd, DENSE), col)
            vol = _volume(whole); frags.sort(key=lambda o: -_volume(o))
            subs_total = 0
            for i, f in enumerate(frags):
                f.name = f"Boulder_{v}_frag_{i:02d}"
                fv = _volume(f)
                if fv > BIG * vol:
                    sub_seeds = [f.location + Vector((rnd.uniform(-1, 1), rnd.uniform(-1, 1), rnd.uniform(-1, 1))) * (fv ** (1 / 3)) * 0.35 for _ in range(N2)]
                    subs = _fracture(f, sub_seeds, col)
                    for j, s in enumerate(sorted(subs, key=lambda o: -_volume(o))): s.name = f"Boulder_{v}_frag_{i:02d}_sub_{j:02d}"; _mark(s)
                    subs_total += len(subs)
                _mark(f)
        _mark(whole)
        report[v] = {"fragments": len(frags), "sub_fragments": subs_total}
    _progress(progress, stage="export", done=len(variants), total=len(variants), seconds=round(time.time() - t0, 1))
    for d in out_dirs:
        with bpy.context.temp_override(scene=work, view_layer=work.view_layers[0]):
            bpy.ops.export_scene.gltf(filepath=os.path.join(d, "boulders_frac.glb"), export_format='GLB', use_selection=False,
                use_active_scene=True, export_apply=True, export_vertex_color='ACTIVE', export_draco_mesh_compression_enable=True,
                export_draco_mesh_compression_level=6, export_materials='NONE', export_yup=True)
    _progress(progress, stage="done", report=report, seconds=round(time.time() - t0, 1))
    return report
