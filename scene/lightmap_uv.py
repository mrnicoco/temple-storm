"""Lightmap UVs for the static temple (Phase 4).

make(scene) gives every static temple piece a UV map "LM": all pieces unwrapped together (Smart UV Project)
and packed into one shared atlas with margins. Hidden structure (Static_Found, Static_Core*) collapses to a
corner texel. Dynamic pieces (fallen drums, loose stones, boulder templates) and the terrain get none
(the terrain's lightmap is mapped from world position in the viewer).
"""
import bpy, math


def is_static_piece(o):
    n = o.name
    if o.type != 'MESH' or n == "Terrain" or n.startswith(("Boulder_", "Drum_Fallen", "Block_Stone")): return False
    return n.startswith(("Drum_", "Block_", "Static_"))


def make(scene, margin=0.003):
    objs = [o for o in scene.objects if is_static_piece(o)]
    hidden = [o for o in objs if o.name.startswith(("Static_Found", "Static_Core"))]
    visible = [o for o in objs if o not in hidden]
    for o in objs:
        uvs = o.data.uv_layers
        lm = uvs.get("LM") or uvs.new(name="LM")
        uvs.active = lm
    for o in hidden:
        for d in o.data.uv_layers["LM"].data: d.uv = (0.0005, 0.0005)
    prev = bpy.context.window.scene; bpy.context.window.scene = scene
    for s in bpy.data.scenes:
        for vl in s.view_layers:
            for ob in s.objects:
                try: ob.select_set(False, view_layer=vl)
                except Exception: pass
    for o in visible: o.select_set(True)
    bpy.context.view_layer.objects.active = visible[0]
    bpy.ops.object.mode_set(mode='EDIT')
    bpy.ops.mesh.select_all(action='SELECT')
    bpy.ops.uv.smart_project(angle_limit=math.radians(66), island_margin=margin, area_weight=0.0, correct_aspect=True, scale_to_bounds=False)
    bpy.ops.uv.select_all(action='SELECT')
    bpy.ops.uv.pack_islands(udim_source='CLOSEST_UDIM', rotate=True, scale=True, margin_method='FRACTION', margin=0.002, shape_method='CONCAVE')   # fills ~45% of the atlas
    bpy.ops.object.mode_set(mode='OBJECT')
    bpy.context.window.scene = prev
    return {"pieces": len(visible), "hidden": len(hidden)}
