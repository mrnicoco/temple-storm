
"""Decode a Draco GLB and re-export it uncompressed (Phase 12: the native viewer reads plain glTF).
Usage: blender -b --factory-startup --python scene/undraco.py -- IN.glb OUT.glb"""
import bpy, sys, json, os
a = sys.argv[sys.argv.index("--") + 1:]
src, dst = a[0], a[1]
for o in list(bpy.data.objects): bpy.data.objects.remove(o)
bpy.ops.import_scene.gltf(filepath=src, merge_vertices=False, import_shading='NORMALS', bone_heuristic='TEMPERANCE')
bpy.ops.export_scene.gltf(filepath=dst + ".tmp.glb", export_format='GLB', use_selection=False, export_materials='NONE',
    export_normals=True, export_yup=True, export_apply=False, export_vertex_color='ACTIVE', export_all_vertex_colors=True,
    export_active_vertex_color_when_no_material=True, export_draco_mesh_compression_enable=False, export_texcoords=True)
os.replace(dst + ".tmp.glb", dst)
print("UNDRACO_OK", dst)
