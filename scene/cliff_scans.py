"""Scanned rock faces along the escarpment (Phase 3).

Poly Haven CC0 scans (see assets/polyhaven/SOURCES.md, outside the repository): each piece is cropped,
simplified, then bent onto the escarpment: its local X runs along the escarpment line, its height is remapped
column by column from 1 m below the talus to just above the plateau edge, and it is pushed forward until its
front surface lies in front of the terrain's step everywhere. Objects are named CliffScan_<asset>_<k>.
make_all(scene) returns the objects; export_textures(dirs) writes 1K colour and normal textures.
"""
import bpy, bmesh, os, io, contextlib, numpy as np
from mathutils import Matrix
import layout

DEPTH = 0.35
ASSETS = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "assets", "polyhaven")
# asset, local X crop, Blender world X span, target triangles, mirrored
PLAN = [
    ("coastal_cliff_01", (-38.0, 30.0), (-64.0, -3.0), 90000, False),
    ("coastal_cliff_02", (-20.5, 20.4), (3.0, 47.0), 70000, False),
    ("mountainside", (-5.0, 5.2), (45.0, 56.0), 20000, False),
    ("mountainside", (-5.0, 5.2), (54.0, 64.5), 20000, True),
]


def _import(aid):
    before = set(bpy.data.objects)
    with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
        bpy.ops.import_scene.gltf(filepath=os.path.join(ASSETS, aid, f"{aid}_2k.gltf"))
    new = [o for o in bpy.data.objects if o not in before]
    o = next(o for o in new if o.type == 'MESH')
    mw = o.matrix_world.copy(); o.parent = None; o.data.transform(mw); o.matrix_world = Matrix.Identity(4)
    for e in new:
        if e is not o: bpy.data.objects.remove(e, do_unlink=True)
    return o


def _place(o, crop, span, tris, mirror):
    me = o.data
    bm = bmesh.new(); bm.from_mesh(me)
    for co, no in (((crop[0], 0, 0), (-1, 0, 0)), ((crop[1], 0, 0), (1, 0, 0))):
        bmesh.ops.bisect_plane(bm, geom=bm.verts[:] + bm.edges[:] + bm.faces[:], plane_co=co, plane_no=no, clear_outer=True)
    bm.to_mesh(me); bm.free()
    mod = o.modifiers.new("dec", 'DECIMATE'); mod.ratio = min(1.0, tris / max(1, len(me.polygons)))
    dg = bpy.context.evaluated_depsgraph_get()
    low = bpy.data.meshes.new_from_object(o.evaluated_get(dg)); o.modifiers.clear(); o.data = low; bpy.data.meshes.remove(me)
    me = low
    n = len(me.vertices); co = np.empty(n * 3); me.vertices.foreach_get("co", co); co = co.reshape(-1, 3)
    x, y, z = co[:, 0].copy(), co[:, 1].copy() * DEPTH, co[:, 2].copy()     # depth compressed: sloping fronts stand up
    if mirror: x = -x
    x0, x1 = (-crop[1], -crop[0]) if mirror else crop
    u = (x - x0) / (x1 - x0); X = span[0] + u * (span[1] - span[0])
    # escarpment geometry sampled every 25 cm along X, then interpolated per vertex
    gx = np.arange(span[0] - 1.0, span[1] + 1.01, 0.25)
    ye = np.array([layout.escarpment(v)[0] for v in gx])
    zf = np.array([layout.height(v, layout.escarpment(v)[0] - 4.0) - 1.5 for v in gx])   # foot buried in the talus
    zt = np.array([layout.height(v, layout.escarpment(v)[0] + 0.8) + 0.2 for v in gx])
    YE, ZF, ZT = np.interp(X, gx, ye), np.interp(X, gx, zf), np.interp(X, gx, zt)
    Z = ZF + (z - z.min()) / (z.max() - z.min()) * (ZT - ZF)
    # project onto the wall: in 1 m cells of (width, height), find the front surface (min y), compute the offset
    # that brings it 15 cm in front of the terrain step, smooth those offsets over a few metres (keeps local relief,
    # removes the scan's overall lean), and apply them per vertex
    W = (x1 - x0); NU = max(2, int(W) + 1); NZ = 12
    iu = np.clip((u * (NU - 1)).round().astype(int), 0, NU - 1)
    zn = (z - z.min()) / (z.max() - z.min()); iz = np.clip((zn * (NZ - 1)).round().astype(int), 0, NZ - 1)
    front = np.full((NU, NZ), np.nan)
    for a_, b_, yy in zip(iu, iz, y):
        if not (front[a_, b_] <= yy): front[a_, b_] = yy
    for _ in range(NU + NZ):                                  # fill empty cells from neighbours
        if not np.isnan(front).any(): break
        f2 = front.copy()
        for a_ in range(NU):
            for b_ in range(NZ):
                if np.isnan(front[a_, b_]):
                    nb = [front[c, d] for c, d in ((a_ - 1, b_), (a_ + 1, b_), (a_, b_ - 1), (a_, b_ + 1)) if 0 <= c < NU and 0 <= d < NZ and not np.isnan(front[c, d])]
                    if nb: f2[a_, b_] = min(nb)
        front = f2
    off = -0.15 - front
    for _ in range(3):                                        # smooth over a few metres
        pad = np.pad(off, 1, mode="edge")
        off = sum(pad[1 + da:1 + da + NU, 1 + db:1 + db + NZ] for da in (-1, 0, 1) for db in (-1, 0, 1)) / 9.0
    # bilinear sample of the offset field per vertex
    fu = u * (NU - 1); fz = zn * (NZ - 1)
    u0 = np.clip(np.floor(fu).astype(int), 0, NU - 2); z0 = np.clip(np.floor(fz).astype(int), 0, NZ - 2)
    tu = np.clip(fu - u0, 0, 1); tz = np.clip(fz - z0, 0, 1)
    O = (off[u0, z0] * (1 - tu) * (1 - tz) + off[u0 + 1, z0] * tu * (1 - tz) + off[u0, z0 + 1] * (1 - tu) * tz + off[u0 + 1, z0 + 1] * tu * tz)
    Y = YE + O + y
    me.vertices.foreach_set("co", np.stack([X, Y, Z], -1).ravel())
    if mirror: me.flip_normals()
    me.update()
    if me.has_custom_normals:
        with bpy.context.temp_override(object=o, active_object=o, selected_objects=[o], selected_editable_objects=[o]):
            bpy.ops.mesh.customdata_custom_splitnormals_clear()
    me.shade_smooth()
    return len(me.polygons)


def make_all(scene):
    prev = bpy.context.window.scene; bpy.context.window.scene = scene
    made, info = [], []
    for k, (aid, crop, span, tris, mirror) in enumerate(PLAN):
        o = _import(aid)
        for c in list(o.users_collection): c.objects.unlink(o)
        scene.collection.objects.link(o)
        nt = _place(o, crop, span, tris, mirror)
        o.name = o.data.name = f"CliffScan_{aid}_{k}"
        made.append(o); info.append({"asset": aid, "tris": nt, "x": span})
    bpy.context.window.scene = prev
    return made, info


def export_textures(dirs, size=1024):
    """1K colour (sRGB) and normal (Non-Color) textures: scan_<asset>_diff.jpg, scan_<asset>_nor.jpg."""
    bake = bpy.data.scenes["GraniteBake"]; bake.view_settings.view_transform = 'Standard'
    st = bake.render.image_settings; st.file_format = 'JPEG'; st.color_mode = 'RGB'; st.quality = 88
    out = []
    for aid in sorted({p[0] for p in PLAN}):
        for kind, cs in (("diff", 'sRGB'), ("nor_gl", 'Non-Color')):
            img = bpy.data.images.load(os.path.join(ASSETS, aid, "textures", f"{aid}_{kind}_2k.jpg"), check_existing=False)
            img.colorspace_settings.name = cs; img.scale(size, size)
            name = f"scan_{aid}_{'diff' if kind == 'diff' else 'nor'}.jpg"
            for d in dirs: img.save_render(os.path.join(d, name), scene=bake)
            bpy.data.images.remove(img); out.append(name)
    return out
