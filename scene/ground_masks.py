"""Ground masks for the terrain (Phase 3).

build_masks(scene, out_dir) reads the Terrain grid (161 x 161 over 130 m) and writes:
  ground_splat.png   RGB, 512 x 512, Non-Color: R dirt, G scree, B rock. Grass = 1 - (R + G + B).
  ground_hollow.png  greyscale, 512 x 512: hollows and low points (wet, muddy dirt in the viewer).
                     No alpha channel anywhere: browsers premultiply alpha when decoding images.
                     Pixel (0, 0) is Blender (-65, -65); rows go toward +Y.
  ground_preview.png colour-coded top view for checking (not used by the viewer).
Blender coordinates (Z up). In the viewer: u = (x + 65) / 130, v = (-z + 65) / 130.
"""
import bpy, os, numpy as np

N, SIZE, R = 161, 130.0, 512
PX = SIZE / R                                   # metres per pixel


def _sstep(a, b, x):
    t = np.clip((x - a) / (b - a), 0.0, 1.0); return t * t * (3 - 2 * t)


def _blur(img, radius_m, passes=3):
    """Approximate Gaussian blur: repeated box blur (separable, via cumulative sums)."""
    r = max(1, int(round(radius_m / PX / 1.7)))
    out = img.astype(np.float64)
    for _ in range(passes):
        for axis in (0, 1):
            pad = np.pad(out, [(r + 1, r) if a == axis else (0, 0) for a in (0, 1)], mode="edge")
            c = np.cumsum(pad, axis=axis)
            hi = np.take(c, range(2 * r + 1, c.shape[axis]), axis=axis)
            lo = np.take(c, range(0, c.shape[axis] - 2 * r - 1), axis=axis)
            out = (hi - lo) / (2 * r + 1)
    return out


def _noise(cells, seed, octaves=3):
    """Smooth value noise in [0, 1] over the R x R image, `cells` lattice cells across the first octave."""
    rng = np.random.default_rng(seed); acc = np.zeros((R, R)); amp, tot = 1.0, 0.0
    for o in range(octaves):
        c = cells * 2 ** o; g = rng.random((c + 2, c + 2))
        t = np.linspace(0, c, R, endpoint=False); i = t.astype(int); f = t - i; f = f * f * (3 - 2 * f)
        a = g[np.ix_(i, i)]; b = g[np.ix_(i, i + 1)]; cc = g[np.ix_(i + 1, i)]; d = g[np.ix_(i + 1, i + 1)]
        fx, fy = f[None, :], f[:, None]
        acc += amp * ((a * (1 - fx) + b * fx) * (1 - fy) + (cc * (1 - fx) + d * fx) * fy); tot += amp; amp *= 0.5
    return acc / tot


def heights(scene):
    T = scene.objects["Terrain"]; step = SIZE / (N - 1)
    H = np.zeros((N, N))
    co = np.empty(len(T.data.vertices) * 3); T.data.vertices.foreach_get("co", co); co = co.reshape(-1, 3)
    w = np.array(T.matrix_world); co = co @ w[:3, :3].T + w[:3, 3]
    ix = np.rint((co[:, 0] + 65) / step).astype(int); iy = np.rint((co[:, 1] + 65) / step).astype(int)
    H[iy, ix] = co[:, 2]
    # bilinear upsample to R x R
    t = np.linspace(0, N - 1, R); i = np.minimum(t.astype(int), N - 2); f = t - i
    a = H[np.ix_(i, i)]; b = H[np.ix_(i, i + 1)]; c = H[np.ix_(i + 1, i)]; d = H[np.ix_(i + 1, i + 1)]
    fx, fy = f[None, :], f[:, None]
    return (a * (1 - fx) + b * fx) * (1 - fy) + (c * (1 - fx) + d * fx) * fy


def build_masks(scene, out_dir):
    Hr = heights(scene)
    gy, gx = np.gradient(Hr, PX)
    slope = np.degrees(np.arctan(np.hypot(gx, gy)))
    xs = -65 + (np.arange(R) + 0.5) * PX; X, Y = np.meshgrid(xs, xs)
    n1, n2, n3, n4, n5 = (_noise(c, s) for c, s in ((10, 1), (14, 2), (22, 3), (8, 4), (5, 5)))
    n6 = _noise(6, 6)                                  # large breakup: ledges and chutes
    # bare rock: steep faces, plus outcrops on moderate slopes higher up
    rock = _sstep(33, 46, slope + 18 * (n1 - 0.5)) * (0.25 + 0.75 * _sstep(0.32, 0.55, n6))   # broken by grassy ledges
    rock = np.maximum(rock, _sstep(0.66, 0.76, n5) * _sstep(12, 24, slope) * _sstep(6, 12, Hr))
    # scree: moderate slopes and talus gathering below the rock
    scree = _sstep(16, 30, slope + 16 * (n2 - 0.5)) * (1 - rock) * (0.3 + 0.7 * _sstep(0.35, 0.6, n6 + 0.25 * (n3 - 0.5)))
    scree = np.maximum(scree, np.clip(_blur(rock, 3.0) * 1.3, 0, 1) * (1 - rock))
    scree *= 0.35 + 0.65 * _sstep(0.3, 0.6, n3)
    # dirt: hollows, wear around the platform, the boulder path, the gateway; bare patches
    cav = Hr - _blur(Hr, 4.0)
    hollow = _sstep(0.04, 0.3, -cav)
    dx = np.maximum(np.abs(X) - 10.5, 0); dy = np.maximum(np.abs(Y) - 7.0, 0); d_plat = np.hypot(dx, dy)
    ring = (1 - _sstep(1.5, 7.0, d_plat + 4 * (n3 - 0.5))) * (d_plat > 0)
    meander = 3.0 * np.sin(Y * 0.09) + 2.0 * (n4 - 0.5) * 6
    path = (1 - _sstep(4.0, 9.0, np.abs(X - meander))) * _sstep(9, 15, Y) * (1 - _sstep(48, 58, Y))
    gate = np.maximum(1 - _sstep(3.0, 7.0, np.hypot(X, Y + 17)), (1 - _sstep(1.5, 3.5, np.abs(X))) * _sstep(-19, -16, Y) * (1 - _sstep(-9, -6, Y)))
    patches = _sstep(0.62, 0.74, n4) * 0.7
    dirt = np.maximum.reduce([hollow * 0.9, ring * 0.85, path * 0.8, gate * 0.9, patches])
    dirt *= 0.55 + 0.45 * _sstep(0.25, 0.55, n2)
    dirt *= (1 - rock)
    # grass thins out higher up: the remainder becomes scree
    alt = _sstep(22, 38, Hr + 6 * (n1 - 0.5)) * 0.6
    scree = np.clip(scree + alt * (1 - rock - dirt).clip(0, 1), 0, 1)
    tot = dirt + scree + rock; k = np.where(tot > 1, 1 / np.maximum(tot, 1e-6), 1.0)
    dirt, scree, rock = dirt * k, scree * k, rock * k
    grass = np.clip(1 - dirt - scree - rock, 0, 1)
    macro = _noise(3, 9, octaves=2)                    # preview only; the viewer uses its own low-frequency noise
    one = np.ones_like(dirt)
    splat = np.stack([dirt, scree, rock, one], -1).astype(np.float32)
    hol = np.stack([hollow, hollow, hollow, one], -1).astype(np.float32)
    # write images (Non-Color PNG, exact values)
    bake = bpy.data.scenes["GraniteBake"]; bake.view_settings.view_transform = 'Standard'
    st = bake.render.image_settings; st.file_format = 'PNG'; st.color_depth = '8'
    def save(arr, name, mode="RGB"):
        img = bpy.data.images.get(name) or bpy.data.images.new(name, R, R, alpha=False, float_buffer=False)
        if tuple(img.size) != (R, R): img.scale(R, R)
        img.colorspace_settings.name = 'Non-Color'; img.pixels.foreach_set(arr.ravel())
        st.color_mode = mode; img.save_render(os.path.join(out_dir, name + ".png"), scene=bake)
    save(splat, "ground_splat"); save(hol, "ground_hollow", "BW")
    cols = {"grass": (0.30, 0.40, 0.16), "dirt": (0.45, 0.33, 0.22), "scree": (0.55, 0.55, 0.55), "rock": (0.88, 0.86, 0.80)}
    prev = sum(w[..., None] * np.array(cols[k]) for k, w in (("grass", grass), ("dirt", dirt), ("scree", scree), ("rock", rock)))
    prev *= (0.75 + 0.25 * macro)[..., None]
    plat = (np.abs(X) < 10.5) & (np.abs(Y) < 7.0); prev[plat] = (0.15, 0.15, 0.2)
    save(np.concatenate([np.clip(prev, 0, 1), np.ones((R, R, 1))], -1).astype(np.float32), "ground_preview")
    return {k: round(float(w.mean()), 3) for k, w in (("grass", grass), ("dirt", dirt), ("scree", scree), ("rock", rock))}
