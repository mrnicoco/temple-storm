# Shared layout for "Temple of the Storm" (Blender coordinates: Z up, hill toward +Y)
import math, random

SIZE = 130.0   # terrain extent (m)
N = 161        # vertices per side
TOP = 1.2      # temple platform top height


def _hash(ix, iy, seed=0):
    h = (ix * 374761393 + iy * 668265263 + seed * 982451653) & 0xffffffff
    h = ((h ^ (h >> 13)) * 1274126177) & 0xffffffff
    h ^= h >> 16
    return h / 4294967296.0


def vnoise(x, y, seed=0):
    xi, yi = math.floor(x), math.floor(y)
    xf, yf = x - xi, y - yi
    u = xf * xf * (3 - 2 * xf); v = yf * yf * (3 - 2 * yf)
    a = _hash(xi, yi, seed); b = _hash(xi + 1, yi, seed)
    c = _hash(xi, yi + 1, seed); d = _hash(xi + 1, yi + 1, seed)
    top = a + (b - a) * u; bot = c + (d - c) * u
    return top + (bot - top) * v


def fbm(x, y, octaves=5, seed=0):
    s = 0.0; amp = 0.5; f = 1.0; n = 0.0
    for o in range(octaves):
        s += amp * (vnoise(x * f, y * f, seed + o) * 2 - 1)
        n += amp; amp *= 0.5; f *= 2.03
    return s / n


def sstep(a, b, t):
    t = max(0.0, min(1.0, (t - a) / (b - a)))
    return t * t * (3 - 2 * t)


def escarpment(x):
    """Escarpment behind the temple (Phase 3): foot line y_e(x) and full step height S(x), in metres."""
    ye = 45.0 + 4.0 * math.sin(0.07 * x + 0.6) + 2.0 * math.sin(0.19 * x + 1.3)
    S = 13.0 + 3.0 * math.sin(0.05 * x + 2.0) + 2.0 * math.sin(0.13 * x)
    return ye, S


def height(x, y):
    r = math.hypot(x, y)
    plaza = 1.0 - sstep(15.0, 27.0, r)
    base = fbm(x * 0.03, y * 0.03, 5, 1) * 2.2 + fbm(x * 0.13, y * 0.13, 3, 7) * 0.4
    ye, S = escarpment(x)
    rav = math.exp(-(x / 8.0) ** 2)                                  # ravine through the cliffs: the boulders' way down
    lower = (sstep(18.0, ye, y) ** 1.3) * 9.0                         # slope from the plaza to the cliff foot
    cliff = S * sstep(ye - 0.05, ye + 0.35, y)                         # near-vertical face (2 fine-grid cells)
    upper = sstep(ye, 65.0, y) * 8.0                                   # plateau rising behind the cliff
    T = 0.3 * S; L = T / math.tan(math.radians(33.0))                  # scree talus at the foot, 33 degrees
    talus = T * min(1.0, max(0.0, (y - (ye - L)) / L)) ** 1.6 * (1.0 - sstep(ye, ye + 0.3, y))
    ramp = S * sstep(ye - 12.0, ye + 6.0, y)                           # in the ravine the step becomes a steep ramp
    esc = (cliff * (1.0 - rav) + ramp * rav) + upper                  # talus: simulated in terrain_fine.py
    channel = 1.0 - 0.3 * math.exp(-(x / 9.0) ** 2) * sstep(18.0, 40.0, y)
    rim = sstep(34.0, 62.0, abs(x)) * 10.0 + sstep(28.0, 62.0, -y) * 5.0
    rough = fbm(x * 0.07 + 40, y * 0.07, 4, 3) * 3.0 * sstep(24.0, 55.0, y)
    h = lower * channel + esc + rim + base + rough
    return h * (1 - plaza) + plaza * base * 0.12

def terrain():
    """Returns verts, faces, colors (linear RGB) for an N x N grid."""
    step = SIZE / (N - 1)
    half = SIZE / 2
    H = [[height(-half + i * step, -half + j * step) for i in range(N)] for j in range(N)]
    verts, cols = [], []
    for j in range(N):
        for i in range(N):
            x = -half + i * step; y = -half + j * step; z = H[j][i]
            i0, i1 = max(i - 1, 0), min(i + 1, N - 1)
            j0, j1 = max(j - 1, 0), min(j + 1, N - 1)
            dx = (H[j][i1] - H[j][i0]) / ((i1 - i0) * step)
            dy = (H[j1][i] - H[j0][i]) / ((j1 - j0) * step)
            slope = math.hypot(dx, dy)
            rock = sstep(0.55, 1.05, slope)
            mud = 1.0 - sstep(13.0, 24.0, math.hypot(x, y))
            v = 0.85 + 0.3 * vnoise(x * 0.35, y * 0.35, 21)
            grass = (0.10 * v, 0.108 * v, 0.062 * v)
            dirt = (0.11 * v, 0.085 * v, 0.06 * v)
            stone = (0.2 * v, 0.195 * v, 0.185 * v)
            g = [grass[k] + (dirt[k] - grass[k]) * mud for k in range(3)]
            g = [g[k] + (stone[k] - g[k]) * rock for k in range(3)]
            verts.append((x, y, z)); cols.append(tuple(g))
    faces = []
    for j in range(N - 1):
        for i in range(N - 1):
            a = j * N + i
            faces.append((a, a + 1, a + N + 1, a + N))
    return verts, faces, cols


def box_mesh(sx, sy, sz, cell=0.45):
    """Box with each face subdivided (unshared verts per face for flat shading)."""
    nx = max(1, round(sx / cell)); ny = max(1, round(sy / cell)); nz = max(1, round(sz / cell))
    hx, hy, hz = sx / 2, sy / 2, sz / 2
    verts, faces = [], []

    def face(origin, du, dv, nu, nv):
        base = len(verts)
        for b in range(nv + 1):
            for a in range(nu + 1):
                verts.append(tuple(origin[k] + du[k] * a / nu + dv[k] * b / nv for k in range(3)))
        for b in range(nv):
            for a in range(nu):
                i = base + b * (nu + 1) + a
                faces.append((i, i + 1, i + nu + 2, i + nu + 1))

    face((-hx, -hy, hz), (sx, 0, 0), (0, sy, 0), nx, ny)          # top  (+Z)
    face((-hx, hy, -hz), (sx, 0, 0), (0, -sy, 0), nx, ny)         # bottom (-Z)
    face((-hx, -hy, -hz), (sx, 0, 0), (0, 0, sz), nx, nz)         # front (-Y)
    face((hx, hy, -hz), (-sx, 0, 0), (0, 0, sz), nx, nz)          # back (+Y)
    face((hx, -hy, -hz), (0, sy, 0), (0, 0, sz), ny, nz)          # right (+X)
    face((-hx, hy, -hz), (0, -sy, 0), (0, 0, sz), ny, nz)         # left (-X)
    return verts, faces


FLUTES = 20


def _flute_r(r, i, seg):
    """Radius at ring vertex i: concave flutes, arris (ridge) where i % (seg // FLUTES) == 0."""
    per = seg // FLUTES
    return r * (1.0 - 0.045 * math.sin(math.pi * (i % per) / per))


def drum_mesh(r, h, seg=80, rings=3):
    """Fluted column drum along Z (20 concave flutes). Returns verts, faces, smooth flags."""
    verts, faces, smooth = [], [], []
    for k in range(rings + 1):
        z = -h / 2 + h * k / rings
        for i in range(seg):
            a = 2 * math.pi * i / seg
            rr = _flute_r(r, i, seg)
            verts.append((math.cos(a) * rr, math.sin(a) * rr, z))
    for k in range(rings):
        for i in range(seg):
            a = k * seg + i; b = k * seg + (i + 1) % seg
            faces.append((a, b, b + seg, a + seg)); smooth.append(True)
    for zc, flip in ((-h / 2, True), (h / 2, False)):
        c = len(verts); verts.append((0.0, 0.0, zc))
        ring = len(verts)
        for i in range(seg):
            a = 2 * math.pi * i / seg
            rr = _flute_r(r, i, seg)
            verts.append((math.cos(a) * rr, math.sin(a) * rr, zc))
        for i in range(seg):
            p, q = ring + i, ring + (i + 1) % seg
            faces.append((c, q, p) if flip else (c, p, q)); smooth.append(False)
    return verts, faces, smooth


def layout(seed=11):
    """List of pieces: dict(name, type 'box'|'drum', dims, loc, rot)."""
    rnd = random.Random(seed)
    P = []

    def box(name, sx, sy, sz, x, y, z, rz=0.0, rx=0.0, ry=0.0, props=None):
        P.append(dict(name=name, type='box', dims=(sx, sy, sz), loc=(x, y, z), rot=(rx, ry, rz), props=props or {}))

    def drum(name, r, h, x, y, z, rx=0.0, ry=0.0, rz=0.0):
        P.append(dict(name=name, type='drum', dims=(r, h), loc=(x, y, z), rot=(rx, ry, rz)))

    # Platform (static). Step 0 extends below ground as a foundation.

    def support(x, y):
        s = height(x, y)
        if abs(x) <= 10.5 and abs(y) <= 7.0: s = max(s, 0.4)
        if abs(x) <= 9.9 and abs(y) <= 6.4: s = max(s, 0.8)
        if abs(x) <= 9.3 and abs(y) <= 5.8: s = max(s, TOP)
        return s

    # Colonnade
    R, DH, NDR = 0.48, 1.25, 5
    xs = [-8.1, -5.4, -2.7, 0.0, 2.7, 5.4, 8.1]
    cols = [(x, -4.6, 'front', i) for i, x in enumerate(xs)] + [(x, 4.6, 'back', i) for i, x in enumerate(xs)]
    cols += [(-8.1, -1.55, 'side', -1), (-8.1, 1.55, 'side', -1), (8.1, -1.55, 'side', -1), (8.1, 1.55, 'side', -1)]
    occupied = [(c[0], c[1]) for c in cols]
    intact = {}
    fallen = []
    for n, (x, y, row, idx) in enumerate(cols):
        roll = rnd.random()
        if row == 'back':
            state = 'intact' if roll < 0.75 else 'broken'
        else:
            state = 'intact' if roll < 0.45 else ('broken' if roll < 0.82 else 'stump')
        nd = NDR if state == 'intact' else (rnd.randint(2, 4) if state == 'broken' else 1)
        box(f"Block_Plinth{n:02d}", 1.2, 1.2, 0.3, x, y, TOP + 0.15 + 0.002)
        z0 = TOP + 0.3 + 0.004
        for k in range(nd):
            drum(f"Drum_C{n:02d}_{k}", R, DH, x, y, z0 + DH / 2 + k * (DH + 0.003), rz=rnd.uniform(0, 6.28))
        top = z0 + nd * (DH + 0.003)
        if state == 'intact':
            box(f"Block_Cap{n:02d}", 1.35, 1.35, 0.35, x, y, top + 0.175 + 0.002)
            intact[(row, idx)] = top + 0.35 + 0.004
        else:
            fallen += [x] * 0
            for _ in range(NDR - nd):
                if rnd.random() < 0.6:
                    fallen.append((x, y))
    # Architraves on even pairs of intact columns
    for row, y in (('front', -4.6), ('back', 4.6)):
        for i in (0, 2, 4):
            if (row, i) in intact and (row, i + 1) in intact:
                ztop = max(intact[(row, i)], intact[(row, i + 1)])
                box(f"Block_Beam_{row}{i}", 3.9, 1.1, 0.8, (xs[i] + xs[i + 1]) / 2, y, ztop + 0.4 + 0.002)

    # Fallen drums lying around
    placed = []
    for n, (cx, cy) in enumerate(fallen):
        for _ in range(30):
            a = rnd.uniform(0, 2 * math.pi); d = rnd.uniform(2.0, 6.5)
            x, y = cx + math.cos(a) * d, cy + math.sin(a) * d
            yaw = rnd.uniform(0, math.pi)
            ex, ey = math.cos(yaw) * DH / 2 + 0.6, math.sin(yaw) * DH / 2 + 0.6
            if any(abs(x - ox) < 1.5 and abs(y - oy) < 1.5 for ox, oy in occupied + placed): continue
            if -4.9 < x < 4.9 and -2.6 < y < 3.6: continue  # keep cella clear
            s = min(support(x + dx, y + dy) for dx in (-ex, ex) for dy in (-ey, ey))
            if max(support(x + dx, y + dy) for dx in (-ex, ex) for dy in (-ey, ey)) - s > 0.05: continue
            drum(f"Drum_Fallen{n:02d}", R, DH, x, y, s + R + 0.01, ry=math.pi / 2, rz=yaw)
            placed.append((x, y)); break

    # Cella walls (running bond, ruined profile)
    BL, BW, BH = 1.2, 0.6, 0.55

    def wall(name, x0, y0, x1, y1, maxc, seed2):
        length = math.hypot(x1 - x0, y1 - y0); ux, uy = (x1 - x0) / length, (y1 - y0) / length
        yaw = math.atan2(uy, ux); nb = int(length / BL)
        prof = [max(1, min(maxc, int(maxc * (0.35 + 0.75 * vnoise(i * 0.55, seed2, 5)) ))) for i in range(nb + 1)]
        for c in range(maxc):
            off = (BL / 2) if c % 2 else 0.0
            for i in range(nb):
                s = off + i * BL + BL / 2
                if s + BL / 2 > length + 1e-6: continue
                col_i = int(s / BL)
                if c >= prof[col_i]: continue
                if c > 0 and c >= prof[min(col_i + (1 if c % 2 else 0), nb)]: continue
                box(f"Block_{name}_{c}_{i}", BL - 0.004, BW, BH, x0 + ux * s, y0 + uy * s, TOP + BH / 2 + c * (BH + 0.002) + 0.002, rz=yaw)

    wall("CellaBack", -4.5, 3.2, 4.5, 3.2, 6, 1.0)
    wall("CellaL", -4.5, -2.2, -4.5, 3.2 - BW / 2 - 0.01, 5, 2.0)
    wall("CellaR", 4.5, 3.2 - BW / 2 - 0.01, 4.5, -2.2, 5, 3.0)

    # Arch gateway in front (static)
    gy = -17.0
    g0 = min(height(x, gy) for x in (-3.5, -2.6, 2.6, 3.5)) - 0.3
    box("Static_ArchL", 1.3, 1.3, 5.5, -2.6, gy, g0 + 2.75)
    box("Static_ArchR", 1.3, 1.3, 5.5, 2.6, gy, g0 + 2.75)
    box("Static_ArchTop", 6.8, 1.5, 1.0, 0.0, gy, g0 + 5.5 + 0.5)

    # Hillside wall across the gully (boulder target)
    wy = 35.0
    hs = [height(x, wy + dy) for x in [i * 0.5 for i in range(-16, 17)] for dy in (-0.6, 0.6)]
    wtop = max(hs) + 0.05; wbot = min(hs) - 0.8
    box("Static_WallBase", 15.6, 1.2, wtop - wbot, 0.0, wy, (wtop + wbot) / 2)
    for c in range(2):
        off = 0.6 if c % 2 else 0.0
        for i in range(12):
            x = -7.2 + off + i * 1.2
            if x > 7.2 + 1e-6 or abs(x) < 2.6: continue
            if rnd.random() < 0.18 * c: continue
            box(f"Block_HillWall_{c}_{i}", 1.196, 0.7, 0.6, x, wy, wtop + 0.3 + c * 0.602 + 0.002)

    # Standing stones on the slope
    for n, (x, y) in enumerate([(-5.5, 19.5), (4.0, 21.0), (-1.0, 33.0)]):
        sx, sy, sz = 1.1, 0.8, rnd.uniform(3.2, 4.4)
        s = max(height(x + dx, y + dy) for dx in (-1.0, 1.0) for dy in (-0.9, 0.9)) + 0.1
        yaw = rnd.uniform(-0.4, 0.4)
        box(f"Static_StoneBase{n}", 1.8, 1.5, 2.0, x, y, s - 1.0, rz=yaw)
        box(f"Block_Stone{n}", sx, sy, sz, x, y, s + sz / 2 + 0.003, rz=yaw)

    # stone platform: slabs stay flat under plinths and the cella walls
    protected = [(cx - 0.75, cy - 0.75, cx + 0.75, cy + 0.75) for cx, cy, _, _ in cols]
    protected += [(-4.9, 2.8, 4.9, 3.6), (-4.9, -2.5, -4.1, 3.6), (4.1, -2.5, 4.9, 3.6)]
    platform(box, random.Random(seed + 101), protected)
    return P

def platform(box, rnd, protected):
    """Platform made of separate stones (Phase 2): hidden foundation and cores, two rings of tread
    blocks, and a floor of uneven paving slabs. `protected` holds (x0, y0, x1, y1) rectangles under
    plinths and walls, where slabs stay flat and are never raised."""
    box("Static_Found", 21.0, 14.0, 1.0, 0, 0, -0.5)
    box("Static_CoreA", 19.8, 12.8, 0.4, 0, 0, 0.2)
    box("Static_CoreB", 18.6, 11.6, 0.36, 0, 0, 0.58)
    SLAB_BASE = 0.76

    def ring(level, ox, oy, ix, iy, z0, h, L):
        n = 0
        d = (oy - iy) / 2
        for side in (-1, 1):                                   # long rows (front = -y, back = +y)
            yc = side * (iy / 2 + d / 2); nb = max(1, round(ox / L)); seg = ox / nb
            for i in range(nb):
                xc = -ox / 2 + seg * (i + 0.5)
                dz = -rnd.uniform(0.0, 0.03)
                box(f"Static_Tread{level}_{n:03d}", seg - 0.012, d - 0.012, h, xc, yc, z0 + h / 2 + dz,
                    rx=rnd.uniform(-0.01, 0.01), ry=rnd.uniform(-0.01, 0.01), props={"tread_front": 1.0 if side < 0 else 0.0})
                n += 1
        dx = (ox - ix) / 2
        for side in (-1, 1):                                   # short sides
            xc = side * (ix / 2 + dx / 2); nb = max(1, round(iy / L)); seg = iy / nb
            for i in range(nb):
                yc = -iy / 2 + seg * (i + 0.5)
                box(f"Static_Tread{level}_{n:03d}", dx - 0.012, seg - 0.012, h, xc, yc, z0 + h / 2 - rnd.uniform(0.0, 0.03),
                    rx=rnd.uniform(-0.01, 0.01), ry=rnd.uniform(-0.01, 0.01))
                n += 1

    ring("A", 21.0, 14.0, 19.8, 12.8, 0.0, 0.4, 1.2)
    ring("B", 19.8, 12.8, 18.6, 11.6, 0.4, 0.4, 1.2)

    def hit(x0, y0, x1, y1):
        return any(x0 < px1 and x1 > px0 and y0 < py1 and y1 > py0 for px0, py0, px1, py1 in protected)

    W, D, rows = 18.6, 11.6, 12
    rd = D / rows; n = 0
    for r in range(rows):
        y0 = -D / 2 + r * rd; x = -W / 2
        while x < W / 2 - 1e-6:
            L = rnd.uniform(0.85, 1.45)
            if W / 2 - (x + L) < 0.6: L = W / 2 - x               # no sliver at the row end
            x0, x1, yc = x, x + L, y0 + rd / 2
            x = x1
            safe = hit(x0, y0, x1, y0 + rd)
            if not safe and rnd.random() < 0.06: continue          # missing slab
            g = rnd.uniform(0.01, 0.03)
            if safe:
                dz, rx, ry = -rnd.uniform(0.0, 0.01), 0.0, 0.0
            else:
                dz, rx, ry = rnd.uniform(-0.05, 0.008), rnd.uniform(-0.025, 0.025), rnd.uniform(-0.025, 0.025)
            h = 1.2 - SLAB_BASE
            if not safe and rnd.random() < 0.10:                   # cracked in two along its length
                f = rnd.uniform(0.35, 0.65); xm = x0 + (x1 - x0) * f
                for k, (a, b) in enumerate(((x0, xm), (xm, x1))):
                    box(f"Static_Slab{n:03d}{'ab'[k]}", b - a - g - 0.008, rd - g, h, (a + b) / 2, yc,
                        SLAB_BASE + h / 2 + dz + rnd.uniform(-0.015, 0.005), rx=rx + rnd.uniform(-0.01, 0.01), ry=ry + rnd.uniform(-0.01, 0.01))
            else:
                box(f"Static_Slab{n:03d}", L - g, rd - g, h, (x0 + x1) / 2, yc, SLAB_BASE + h / 2 + dz, rx=rx, ry=ry)
            n += 1

