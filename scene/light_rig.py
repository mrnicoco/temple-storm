"""Light rig matching the viewer (Phase 4). Units calibrated against three.js (docs/phases/04-baked-light):
a sun's strength is the irradiance it delivers (= three's directional intensity); a point light of P watts
radiates P/(4 pi) per steradian (three's 28 -> 4 pi x 28 W); a uniform world of radiance L gives pi L on an
up-facing plane, so three's hemisphere intensity I maps to a world strength I / pi.
Viewer coordinates (x, y, z) are Blender (x, -z, y).
"""
import bpy, math
from mathutils import Vector
import layout

MOON_POS = (-42.0, 52.0, 22.0)            # viewer: directional light position, target at the origin
MOON = ("#9db3e0", 1.1)
SKY = ("#4a5a7a", 0.8)                    # viewer: hemisphere sky colour, intensity
BRAZIERS = [("L", -4.2, 9.2), ("R", 4.2, 9.2)]   # viewer x, z
BRAZIER = ("#ff8a3c", 28.0)               # viewer: point light colour, intensity (decay 2)


def lin(hexcol):
    c = [int(hexcol[i:i + 2], 16) / 255 for i in (1, 3, 5)]
    return tuple(v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4 for v in c)


def make(scene):
    def light(name, kind):
        ob = bpy.data.objects.get(name)
        if ob is None:
            ob = bpy.data.objects.new(name, bpy.data.lights.new(name, kind)); scene.collection.objects.link(ob)
        return ob
    moon = light("Light_Moon", 'SUN')
    d = -Vector((MOON_POS[0], -MOON_POS[2], MOON_POS[1])).normalized()
    moon.rotation_mode = 'QUATERNION'; moon.rotation_quaternion = d.to_track_quat('-Z', 'Y')
    moon.data.energy = MOON[1]; moon.data.color = lin(MOON[0]); moon.data.angle = math.radians(0.5)
    out = {"moon_dir": tuple(round(v, 3) for v in d)}
    for side, x, z in BRAZIERS:
        b = light("Light_Brazier" + side, 'POINT')
        b.location = (x, -z, layout.height(x, -z) + 2.1)
        b.data.energy = 4 * math.pi * BRAZIER[1]; b.data.color = lin(BRAZIER[0]); b.data.shadow_soft_size = 0.25
        out["brazier" + side] = tuple(round(v, 2) for v in b.location)
    w = scene.world; w.use_nodes = True
    bg = next(n for n in w.node_tree.nodes if n.type == 'BACKGROUND')
    bg.inputs[0].default_value = (*lin(SKY[0]), 1.0); bg.inputs[1].default_value = SKY[1] / math.pi
    return out
