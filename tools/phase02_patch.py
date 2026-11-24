# Phase 2 (v02-stone) edits applied to web/viewer_template.html (after Phase 1).
#
# Same format as phase01_patch.py: ("rep", old, new) with old occurring exactly once.
# Run: python tools/phase02_patch.py web/viewer_template.html
import sys

E = []
rep = lambda old, new: E.append(("rep", old, new))

# ---------------------------------------------------------------- imports, data placeholders, demo modes
rep("  textureLoad, pass, renderOutput, convertToTexture, screenUV, mx_fractal_noise_float, cameraViewMatrix, varying,",
    "  textureLoad, pass, renderOutput, convertToTexture, screenUV, mx_fractal_noise_float, cameraViewMatrix, varying,\n"
    "  texture, triplanarTextures, bumpMap, vertexColor, normalLocal, abs, length, mx_noise_float,")
rep("const DATA = { glb: '__GLB__' };",
    "const DATA = { glb: '__GLB__', granite: '__TEX_GRANITE__', graniteRH: '__TEX_GRANITE_RH__' };")
rep("const DEMO = PARAMS.has('demo');",
    "const DEMO = PARAMS.has('demo');\nconst DEMO_MODE = PARAMS.get('demo') || 'stone';            // ?demo (stone close-up) or ?demo=impact")

# ---------------------------------------------------------------- buttons: C compares stone, D toggles density
rep('''    <button class="b" id="bDensity">Dense particles<kbd>C</kbd></button>''',
    '''    <button class="b" id="bStone">Granite (v02)<kbd>C</kbd></button>
    <button class="b" id="bDensity">Dense particles<kbd>D</kbd></button>''')

# ---------------------------------------------------------------- granite textures + materials
rep("  const stoneMat = new THREE.MeshStandardMaterial({ map: stoneMap, bumpMap: stoneBump, bumpScale: 2.5, roughness: 0.82, vertexColors: true, color: '#c9bfae' });\n"
    "  const staticMat = stoneMat.clone(); staticMat.color.set('#b4aa98');\n"
    "  const rockMat = new THREE.MeshStandardMaterial({ map: stoneMap, bumpMap: stoneBump, bumpScale: 3, roughness: 0.9, color: '#a39a8f', flatShading: true });",
'''  // v01 stone materials, kept for the before/after comparison (C)
  const oldStoneMat = new THREE.MeshStandardMaterial({ map: stoneMap, bumpMap: stoneBump, bumpScale: 2.5, roughness: 0.82, vertexColors: true, color: '#c9bfae' });
  const oldStaticMat = oldStoneMat.clone(); oldStaticMat.color.set('#b4aa98');
  const oldRockMat = new THREE.MeshStandardMaterial({ map: stoneMap, bumpMap: stoneBump, bumpScale: 3, roughness: 0.9, color: '#a39a8f', flatShading: true });

  // ---------------- granite (Phase 2): seamless set baked in Blender, projected triplanar in object space ----------------
  setMsg('Loading the granite…'); await nextFrame();
  const texLoader = new THREE.TextureLoader();
  const loadTex = (b64, file, srgb) => new Promise((res, rej) => texLoader.load(
    b64.length > 64 ? 'data:image/jpeg;base64,' + b64 : (PARAMS.get('tex') || '../build/') + file,
    t => { t.wrapS = t.wrapT = THREE.RepeatWrapping; t.anisotropy = 8; t.colorSpace = srgb ? THREE.SRGBColorSpace : THREE.NoColorSpace; res(t); }, undefined, rej));
  const [graniteTex, graniteRHTex] = await Promise.all([loadTex(DATA.granite, 'granite_color.jpg', true), loadTex(DATA.graniteRH, 'granite_rh.jpg', false)]);
  const GRANITE_TILE = 0.45;                      // metres per texture tile
  function graniteMaterial({ tint = [1, 1, 1], rock = false, tile = GRANITE_TILE } = {}) {
    const m = new THREE.MeshStandardNodeMaterial({ flatShading: rock });
    const s = float(1 / tile);
    const col = triplanarTextures(texture(graniteTex), null, null, s).xyz;
    const rhS = triplanarTextures(texture(graniteRHTex), null, null, s);
    const rough = rhS.x, height = rhS.y;
    let base = mix(vec3(0.33, 0.325, 0.32), col, 0.7).mul(vec3(...tint));   // calmer contrast at viewing distance
    let roughN = rough;
    if (!rock) {
      // Exact distance to the nearest edge, from each piece's own box or cylinder shape (attributes set at load).
      const p = positionLocal, half = attribute('aHalf', 'vec3'), shape = attribute('aShape', 'float');
      const q = half.sub(abs(p));
      const boxEdge = q.x.add(q.y).add(q.z).sub(tmin(q.x, tmin(q.y, q.z))).sub(tmax(q.x, tmax(q.y, q.z)));
      const cylEdge = select(abs(normalLocal.y).greaterThan(0.5), half.x.sub(length(p.xz)), half.y.sub(abs(p.y)));
      const edgeDist = mix(boxEdge, cylEdge, shape);
      const wear = oneMinus(smoothstep(0.0, mix(0.02, 0.085, height), edgeDist));          // chipped, irregular edges
      const ao = vertexColor().x;                                                           // baked in Blender
      const grime = oneMinus(smoothstep(0.25, 0.85, ao));
      const vertical = oneMinus(abs(normalLocal.y));
      const streak = smoothstep(0.15, 0.75, mx_noise_float(vec3(p.x.mul(2.6), p.y.mul(0.22), p.z.mul(2.6))).mul(0.5).add(0.5));
      base = base.mul(attribute('aTint', 'vec3'));
      base = mix(base, base.mul(1.22).add(0.025), wear.mul(0.8));                              // worn edges lighter
      base = mix(base, base.mul(vec3(0.6, 0.57, 0.5)), grime.mul(0.75));                       // dirt in hollows and joints
      base = base.mul(oneMinus(streak.mul(vertical).mul(0.22)));                               // rain stains on standing faces
      base = base.mul(ao);
      roughN = rough.add(grime.mul(0.12)).sub(wear.mul(0.06));
    }
    m.colorNode = base;
    m.roughnessNode = tclamp(roughN, 0.25, 0.95);
    m.metalnessNode = float(0);
    m.normalNode = bumpMap(height, rock ? 1.6 : 1.1);
    return m;
  }
  const stoneMat = graniteMaterial();
  const staticMat = graniteMaterial({ tint: [0.9, 0.9, 0.88] });
  const rockMat = graniteMaterial({ tint: [0.42, 0.4, 0.38], rock: true, tile: 0.8 });''')

# ---------------------------------------------------------------- per-piece shape attributes for edge wear
rep("    g.computeBoundingBox(); boxUV(g, 0.42);\n    m.material = kind === 'static' ? staticMat : stoneMat;",
'''    g.computeBoundingBox(); boxUV(g, 0.42);
    {
      const sz = new THREE.Vector3(); g.boundingBox.getSize(sz); const n = g.attributes.position.count;
      const half = new Float32Array(n * 3), shp = new Float32Array(n).fill(kind === 'drum' ? 1 : 0), tint = new Float32Array(n * 3);
      const tk = 0.92 + Math.random() * 0.16, tw = (Math.random() - 0.5) * 0.04;
      for (let i = 0; i < n; i++) { half.set([sz.x / 2, sz.y / 2, sz.z / 2], i * 3); tint.set([tk + tw, tk, tk - tw], i * 3); }
      g.setAttribute('aHalf', new THREE.BufferAttribute(half, 3)); g.setAttribute('aShape', new THREE.BufferAttribute(shp, 1)); g.setAttribute('aTint', new THREE.BufferAttribute(tint, 3));
    }
    m.material = kind === 'static' ? staticMat : stoneMat;''')

# ---------------------------------------------------------------- compare toggle (C), density moves to D
rep('''    DENS = d; $('bDensity').textContent = ''; $('bDensity').append(d > 1 ? 'Dense particles' : 'v00 particles', Object.assign(document.createElement('kbd'), { textContent: 'C' }));''',
    '''    DENS = d; $('bDensity').textContent = ''; $('bDensity').append(d > 1 ? 'Dense particles' : 'v00 particles', Object.assign(document.createElement('kbd'), { textContent: 'D' }));''')
rep('''  $('bDensity').onclick = () => setDensity(DENS > 1 ? 1 : 10);''',
'''  $('bDensity').onclick = () => setDensity(DENS > 1 ? 1 : 10);
  let graniteOn = true;
  function setGranite(on) {
    graniteOn = on;
    for (const p of pieces) p.mesh.material = p.kind === 'static' ? (on ? staticMat : oldStaticMat) : (on ? stoneMat : oldStoneMat);
    for (const b of boulders.concat(chunks)) b.mesh.material = on ? rockMat : oldRockMat;
    $('bStone').textContent = ''; $('bStone').append(on ? 'Granite (v02)' : 'Old stone (v01)', Object.assign(document.createElement('kbd'), { textContent: 'C' }));
    cmpEl.textContent = on ? 'After: granite (v02)' : 'Before: v01 stone'; cmpEl.classList.add('show');
    clearTimeout(cmpTimer); cmpTimer = setTimeout(() => cmpEl.classList.remove('show'), 1800);
  }
  $('bStone').onclick = () => setGranite(!graniteOn);''')
rep("else if (k === 'c') setDensity(DENS > 1 ? 1 : 10);",
    "else if (k === 'c') setGranite(!graniteOn); else if (k === 'd') setDensity(DENS > 1 ? 1 : 10);")
rep("    const geo = rockGeo(r), mesh = new THREE.Mesh(geo, rockMat);",
    "    const geo = rockGeo(r), mesh = new THREE.Mesh(geo, (typeof graniteOn === 'undefined' || graniteOn) ? rockMat : oldRockMat);")

# ---------------------------------------------------------------- warm-up compiles both material sets; stone demo shot
rep("    await renderer.compileAsync(scene, camera);\n    pipeline.render();",
'''    await renderer.compileAsync(scene, camera);
    pipeline.render();
    setGranite(false); await renderer.compileAsync(scene, camera); pipeline.render(); setGranite(true);
    cmpEl.classList.remove('show');''')
rep('''  if (DEMO) {
    endIntro(); autoWaves = false; $('auto').checked = false; perfEl.hidden = false;
    camera.position.set(16, 9, -16); controls.target.set(-1, 4, -33); controls.autoRotate = false; controls.update();
  }''', '''  let demoDrift = false;
  if (DEMO) {
    endIntro(); autoWaves = false; $('auto').checked = false; perfEl.hidden = false; controls.autoRotate = false;
    if (DEMO_MODE === 'impact') { camera.position.set(16, 9, -16); controls.target.set(-1, 4, -33); }
    else { camera.position.set(-6.4, 2.2, 9.8); controls.target.set(-5.4, 3.0, 4.6); demoDrift = true; }
    controls.update();
    renderer.domElement.addEventListener('pointerdown', () => { demoDrift = false; }, { once: true });
  }''')
rep("    if (DEMO && introT < 0) { demoTimer -= dt; if (demoTimer <= 0) { releaseBoulders(3, -52, -46); demoTimer = 9; } }",
    '''    if (DEMO && introT < 0 && DEMO_MODE === 'impact') { demoTimer -= dt; if (demoTimer <= 0) { releaseBoulders(3, -52, -46); demoTimer = 9; } }
    if (demoDrift) { const s = Math.sin(time * 0.22); camera.position.set(-6.4 + s * 1.1, 2.2 + s * 0.15, 9.8 - s * 0.4); controls.target.set(-5.4, 3.0, 4.6); camera.lookAt(controls.target); }''')
rep("skip: () => endIntro(), strikeTemple: () => strikeTemple(), sfx, renderer, setDensity,",
    "skip: () => endIntro(), strikeTemple: () => strikeTemple(), sfx, renderer, setDensity, setGranite, get demoDrift() { return demoDrift; }, set demoDrift(v) { demoDrift = v; },")


# ---------------------------------------------------------------- warm-up rock inside the shadow camera (first-shadow stall)
rep('warmRock.position.set(0, -50, 0);',
    'warmRock.position.set(0, 0.1, 0); warmRock.scale.setScalar(0.25);   // hidden inside the foundation, but within the shadow camera so its shadow pipeline compiles too')

def apply(text):
    for e in E:
        _, old, new = e
        n = text.count(old)
        if n != 1: raise SystemExit(f"rep: found {n}x: {old[:90]!r}")
        text = text.replace(old, new)
    return text


if __name__ == "__main__":
    path = sys.argv[1]
    out = apply(open(path, encoding="utf-8").read())
    open(path, "w", encoding="utf-8").write(out)
    print(f"applied {len(E)} edits -> {path} ({len(out)} chars)")
