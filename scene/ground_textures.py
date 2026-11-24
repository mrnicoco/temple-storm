"""Seamless ground texture sets (Phase 3): grass, dirt, scree, rock.

bake_all(out_dirs) builds one emission graph per set on the GraniteBake plane, bakes colour (sRGB),
roughness and height at RES, and writes <set>_color.jpg and <set>_rh.jpg (R roughness, G height)
into each directory. Seamless: UV is walked around two circles in 4D noise space.
The bake scene must use the Standard view transform, or colours are altered on save.
"""
import bpy, math, os, numpy as np

RES = 1024


class Graph:
    def __init__(self, mat):
        mat.use_nodes = True; mat.use_fake_user = True
        self.nt = mat.node_tree; self.nt.nodes.clear(); self.N, self.L = self.nt.nodes, self.nt.links
        tc = self.node("ShaderNodeTexCoord"); sep = self.node("ShaderNodeSeparateXYZ"); self.L.new(tc.outputs["UV"], sep.inputs[0])
        self.a = self.m("MULTIPLY", sep.outputs[0], vb=2 * math.pi); self.b = self.m("MULTIPLY", sep.outputs[1], vb=2 * math.pi)
        self.ca, self.sa = self.m("COSINE", self.a), self.m("SINE", self.a)
        self.cb, self.sb = self.m("COSINE", self.b), self.m("SINE", self.b)
        self._coords = {}

    def node(self, t, **kw):
        n = self.N.new(t)
        for k, v in kw.items(): setattr(n, k, v)
        return n

    def m(self, op, a=None, b=None, va=None, vb=None):
        n = self.node("ShaderNodeMath", operation=op)
        if a is not None: self.L.new(a, n.inputs[0])
        elif va is not None: n.inputs[0].default_value = va
        if b is not None: self.L.new(b, n.inputs[1])
        elif vb is not None: n.inputs[1].default_value = vb
        return n.outputs[0]

    def coords(self, stretch=1.0):
        """4D torus coordinates; stretch < 1 elongates features along V."""
        if stretch not in self._coords:
            comb = self.node("ShaderNodeCombineXYZ")
            self.L.new(self.ca, comb.inputs[0]); self.L.new(self.sa, comb.inputs[1])
            self.L.new(self.m("MULTIPLY", self.cb, vb=stretch), comb.inputs[2])
            self._coords[stretch] = (comb.outputs[0], self.m("MULTIPLY", self.sb, vb=stretch))
        return self._coords[stretch]

    def noise(self, scale, detail=3, rough=0.5, wofs=0.0, stretch=1.0):
        v, w = self.coords(stretch)
        n = self.node("ShaderNodeTexNoise", noise_dimensions="4D")
        n.inputs["Scale"].default_value = scale; n.inputs["Detail"].default_value = detail; n.inputs["Roughness"].default_value = rough
        self.L.new(v, n.inputs["Vector"]); self.L.new(self.m("ADD", w, vb=wofs), n.inputs["W"]); return n.outputs["Fac"]

    def vor(self, scale, feature="F1", wofs=0.0):
        v, w = self.coords()
        n = self.node("ShaderNodeTexVoronoi", voronoi_dimensions="4D", feature=feature)
        n.inputs["Scale"].default_value = scale; n.inputs["Randomness"].default_value = 1.0
        self.L.new(v, n.inputs["Vector"]); self.L.new(self.m("ADD", w, vb=wofs), n.inputs["W"]); return n

    def red(self, color):
        s = self.node("ShaderNodeSeparateColor"); self.L.new(color, s.inputs[0]); return s.outputs[0]

    def mr(self, v, a0, a1):
        n = self.node("ShaderNodeMapRange"); self.L.new(v, n.inputs["Value"])
        n.inputs["From Min"].default_value = a0; n.inputs["From Max"].default_value = a1; return n.outputs[0]

    def ramp(self, v, stops, interp="LINEAR"):
        r = self.node("ShaderNodeValToRGB"); r.color_ramp.interpolation = interp; els = r.color_ramp.elements
        while len(els) > 1: els.remove(els[-1])
        els[0].position, els[0].color = stops[0][0], (*stops[0][1], 1)
        for pos, c in stops[1:]: e = els.new(pos); e.color = (*c, 1)
        self.L.new(v, r.inputs["Fac"]); return r.outputs["Color"]

    def mix(self, f, c1, c2):
        n = self.node("ShaderNodeMix", data_type='RGBA'); self.L.new(f, n.inputs["Factor"])
        for sock, c in ((n.inputs[6], c1), (n.inputs[7], c2)):
            if isinstance(c, tuple): sock.default_value = (*c, 1)
            else: self.L.new(c, sock)
        return n.outputs[2]

    def scale(self, color, k):
        n = self.node("ShaderNodeVectorMath", operation="SCALE"); self.L.new(color, n.inputs[0])
        if isinstance(k, float): n.inputs["Scale"].default_value = k
        else: self.L.new(k, n.inputs["Scale"])
        return n.outputs[0]

    def inv(self, v): return self.m("SUBTRACT", None, v, va=1.0)


def _n(g, scale, detail=3, rough=0.5, wofs=0.0, stretch=1.0):
    """Noise stretched to roughly 0..1 (4D noise clusters around 0.5)."""
    return g.mr(g.noise(scale, detail, rough, wofs, stretch), 0.33, 0.67)


def _cells(g, scale, wofs=0.0):
    """(random value per cell, 0..1 rising from the cell edge to about its centre). In 4D the useful
    edge-distance range is about 0.5 / scale (calibrated on the granite)."""
    v = g.vor(scale, wofs=wofs); e = g.vor(scale, "DISTANCE_TO_EDGE", wofs).outputs["Distance"]
    return g.red(v.outputs["Color"]), g.mr(e, 0.0, 0.45 / scale)


def grass(g):
    rnd, tuft = _cells(g, 7.0)
    chosen = g.m("GREATER_THAN", rnd, vb=0.3)                                  # 70% of cells carry a tuft
    cover = g.mr(_n(g, 2.0, 3, 0.5, 1.0), 0.25, 0.75)                          # sparse: tufts thin out in places
    blades = _n(g, 40.0, 3, 0.65, 2.0, stretch=0.3)
    amt = g.m("MULTIPLY", g.m("MULTIPLY", g.m("POWER", tuft, vb=0.6), chosen), g.m("MULTIPLY", cover, g.m("ADD", g.m("MULTIPLY", blades, vb=0.5), vb=0.65)))
    gc = g.ramp(rnd, [(0.3, (0.17, 0.24, 0.09)), (0.65, (0.31, 0.33, 0.15)), (1.0, (0.46, 0.42, 0.27))])
    gc = g.scale(gc, g.m("ADD", g.m("MULTIPLY", blades, vb=0.45), vb=0.7))
    soil = g.ramp(_n(g, 10.0, 4, 0.55, 3.0), [(0.0, (0.12, 0.105, 0.085)), (1.0, (0.24, 0.2, 0.16))])
    prnd, pedge = _cells(g, 30.0, 5.0)
    peb = g.m("MULTIPLY", pedge, g.m("GREATER_THAN", prnd, vb=0.85))
    ground = g.mix(g.mr(peb, 0.0, 0.3), soil, (0.42, 0.41, 0.39))
    col = g.mix(g.mr(amt, 0.1, 0.4), ground, gc)
    height = g.m("ADD", g.m("MULTIPLY", amt, vb=0.7), g.m("ADD", g.m("MULTIPLY", peb, vb=0.25), g.m("MULTIPLY", blades, vb=0.1)))
    rough = g.m("SUBTRACT", None, g.m("MULTIPLY", amt, vb=0.06), va=0.93)
    return col, rough, height


def dirt(g):
    mott = _n(g, 4.0, 6, 0.55, 0.0)
    col = g.ramp(mott, [(0.0, (0.16, 0.135, 0.105)), (0.5, (0.27, 0.225, 0.17)), (1.0, (0.37, 0.32, 0.25))])
    grain = _n(g, 80.0, 2, 0.5, 11.0)
    srnd, sedge = _cells(g, 22.0, 4.0); brnd, bedge = _cells(g, 9.0, 8.0)
    small = g.m("MULTIPLY", sedge, g.m("GREATER_THAN", srnd, vb=0.92))           # scattered gravel, not a pebble bed
    big = g.m("MULTIPLY", bedge, g.m("GREATER_THAN", brnd, vb=0.92))
    stones = g.m("MAXIMUM", small, big)
    stone_c = g.ramp(g.m("MAXIMUM", srnd, brnd), [(0.5, (0.25, 0.22, 0.18)), (1.0, (0.36, 0.33, 0.29))])   # dirt-coated stones
    col = g.mix(g.mr(stones, 0.0, 0.25), col, stone_c)
    clumps = _n(g, 7.0, 4, 0.6, 14.0); ruts = g.mr(_n(g, 2.5, 3, 0.5, 15.0, stretch=0.25), 0.55, 0.8)   # compacted clumps, faint ruts
    col = g.scale(col, g.m("MULTIPLY", g.m("ADD", g.m("MULTIPLY", clumps, vb=0.3), vb=0.78), g.m("SUBTRACT", None, g.m("MULTIPLY", ruts, vb=0.25), va=1.0)))
    col = g.scale(col, g.m("ADD", g.m("MULTIPLY", grain, vb=0.12), vb=0.94))
    height = g.m("ADD", g.m("MULTIPLY", g.m("POWER", stones, vb=0.5), vb=0.6), g.m("ADD", g.m("MULTIPLY", clumps, vb=0.3), g.m("ADD", g.m("MULTIPLY", ruts, vb=-0.2), g.m("MULTIPLY", grain, vb=0.1))))
    rough = g.m("SUBTRACT", None, g.m("MULTIPLY", stones, vb=0.08), va=0.93)
    return col, rough, height


def scree(g):
    mask = g.mr(_n(g, 3.0, 2, 0.5, 4.0), 0.4, 0.6)                             # 1 = big stones, 0 = small
    brnd, bedge = _cells(g, 6.0); srnd, sedge = _cells(g, 15.0, 6.0)
    rnd = g.mix(mask, srnd, brnd); edge = g.mix(mask, sedge, bedge)
    rnd, edge = g.red(rnd), g.red(edge)
    stone_c = g.ramp(rnd, [(0.0, (0.26, 0.26, 0.25)), (0.5, (0.45, 0.44, 0.42)), (1.0, (0.63, 0.62, 0.59))])
    stone_c = g.scale(stone_c, g.m("ADD", g.m("MULTIPLY", _n(g, 50.0, 3, 0.5, 6.0), vb=0.25), vb=0.88))
    gap = g.inv(g.mr(edge, 0.0, 0.25))
    frnd, _ = _cells(g, 40.0, 3.0)
    fines = g.ramp(frnd, [(0.0, (0.07, 0.065, 0.06)), (1.0, (0.24, 0.23, 0.22))])
    col = g.mix(gap, stone_c, fines)
    height = g.m("ADD", g.m("MULTIPLY", g.m("POWER", edge, vb=0.5), vb=0.8), g.m("MULTIPLY", _n(g, 40.0, 3, 0.5, 7.0), vb=0.15))
    rough = g.m("ADD", g.m("MULTIPLY", _n(g, 20.0, 2, 0.5, 9.0), vb=0.08), vb=0.82)
    return col, rough, height


def rock(g):
    strata = _n(g, 3.0, 6, 0.6, 3.0, stretch=0.15)
    col = g.ramp(strata, [(0.0, (0.27, 0.255, 0.225)), (0.5, (0.44, 0.42, 0.37)), (1.0, (0.58, 0.56, 0.51))])
    crack = g.inv(g.mr(g.vor(5.0, "DISTANCE_TO_EDGE", 2.0).outputs["Distance"], 0.0, 0.012))
    weath = g.mr(_n(g, 1.5, 4, 0.5, 5.0), 0.45, 0.75)
    lichen = g.mr(_n(g, 6.0, 5, 0.62, 9.0), 0.72, 0.8)
    col = g.mix(g.m("MULTIPLY", weath, vb=0.6), col, (0.16, 0.15, 0.14))
    col = g.mix(g.m("MULTIPLY", lichen, vb=0.6), col, (0.52, 0.52, 0.4))
    col = g.mix(g.m("MULTIPLY", crack, vb=0.9), col, (0.05, 0.045, 0.04))
    grain = _n(g, 60.0, 2, 0.5, 12.0)
    col = g.scale(col, g.m("ADD", g.m("MULTIPLY", grain, vb=0.2), vb=0.9))
    height = g.m("ADD", g.m("MULTIPLY", strata, vb=0.5), g.m("ADD", g.m("MULTIPLY", crack, vb=-0.6), g.m("MULTIPLY", grain, vb=0.2)))
    rough = g.m("ADD", g.m("MULTIPLY", grain, vb=0.06), vb=0.86)
    return col, rough, height


RECIPES = {"grass": grass, "dirt": dirt, "scree": scree, "rock": rock}


def bake_all(out_dirs, names=None):
    sc = bpy.data.scenes["GraniteBake"]; prev = bpy.context.window.scene; bpy.context.window.scene = sc
    sc.view_settings.view_transform = 'Standard'; sc.view_settings.look = 'None'
    plane = sc.objects["GranitePlane"]
    sc.render.engine = 'CYCLES'; sc.cycles.samples = 12; sc.render.bake.target = 'IMAGE_TEXTURES'; sc.render.bake.margin = 0
    for o in sc.objects: o.select_set(False)
    plane.select_set(True); bpy.context.view_layer.objects.active = plane
    st = sc.render.image_settings; st.file_format = 'JPEG'; st.color_mode = 'RGB'
    stats = {}
    for name in (names or RECIPES):
        mat = bpy.data.materials.get("Ground_" + name) or bpy.data.materials.new("Ground_" + name)
        g = Graph(mat); col, rough, height = RECIPES[name](g)
        emit = g.node("ShaderNodeEmission"); out = g.node("ShaderNodeOutputMaterial"); g.L.new(emit.outputs[0], out.inputs["Surface"])
        inode = g.node("ShaderNodeTexImage")
        plane.data.materials.clear(); plane.data.materials.append(mat)
        def bake(sock, srgb, tag):
            nm = f"ground_{name}_{tag}"; img = bpy.data.images.get(nm)
            if img: bpy.data.images.remove(img)
            img = bpy.data.images.new(nm, RES, RES, alpha=False, float_buffer=not srgb)
            if not srgb: img.colorspace_settings.name = 'Non-Color'
            inode.image = img; g.N.active = inode
            for l in list(emit.inputs["Color"].links): g.L.remove(l)
            g.L.new(sock, emit.inputs["Color"]); bpy.ops.object.bake(type='EMIT'); return img
        def arr(img):
            x = np.empty(RES * RES * 4, np.float32); img.pixels.foreach_get(x); return x.reshape(RES, RES, 4)
        ic = bake(col, True, "c"); st.quality = 90
        for d in out_dirs: ic.save_render(os.path.join(d, f"{name}_color.jpg"), scene=sc)
        r, h = arr(bake(rough, False, "r")), arr(bake(height, False, "h"))
        hh = h[..., 0]; hh = (hh - hh.min()) / max(hh.max() - hh.min(), 1e-6)
        rh = np.zeros_like(r); rh[..., 0] = np.clip(r[..., 0], 0, 1); rh[..., 1] = hh; rh[..., 3] = 1
        irh = bpy.data.images.get(f"ground_{name}_rh") or bpy.data.images.new(f"ground_{name}_rh", RES, RES, alpha=False)
        irh.colorspace_settings.name = 'Non-Color'; irh.pixels.foreach_set(rh.ravel()); st.quality = 92
        for d in out_dirs: irh.save_render(os.path.join(d, f"{name}_rh.jpg"), scene=sc)
        c = arr(ic)
        stats[name] = {"color_mean": [round(float(c[..., i].mean()), 3) for i in range(3)], "color_std": round(float(c[..., 0].std()), 3),
                       "rough": round(float(r[..., 0].mean()), 3),
                       "seam": (round(float(np.abs(np.diff(c[..., 0], axis=1)).mean()), 4), round(float(np.abs(c[:, 0, 0] - c[:, -1, 0]).mean()), 4))}
    plane.data.materials.clear(); plane.data.materials.append(bpy.data.materials["Granite"])
    bpy.context.window.scene = prev
    return stats
