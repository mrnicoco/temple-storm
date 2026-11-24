# Phase 1 (v01-webgpu) edits applied to web/viewer_template.html.
#
# Each edit is either a literal replacement ("rep", old, new) where old must occur exactly once,
# or a span replacement ("span", start, end, new) replacing from the start marker up to (not
# including) the end marker. Run: python tools/phase01_patch.py web/viewer_template.html
import sys

E = []
rep = lambda old, new: E.append(("rep", old, new))
span = lambda start, end, new: E.append(("span", start, end, new))

# ---------------------------------------------------------------- import map
span('<script type="importmap">', '</head>', '''<script type="importmap">
{"imports":{
  "three":"https://cdn.jsdelivr.net/npm/three@0.187.0/build/three.webgpu.js",
  "three/webgpu":"https://cdn.jsdelivr.net/npm/three@0.187.0/build/three.webgpu.js",
  "three/tsl":"https://cdn.jsdelivr.net/npm/three@0.187.0/build/three.tsl.js",
  "three/addons/":"https://cdn.jsdelivr.net/npm/three@0.187.0/examples/jsm/",
  "rapier":"https://cdn.jsdelivr.net/npm/@dimforge/rapier3d-compat@0.14.0/rapier.es.js"
}}
</script>
''')

# ---------------------------------------------------------------- CSS + HTML additions
rep('body.cine #sound{bottom:calc(11vh + 16px)}', '''body.cine #sound{bottom:calc(11vh + 16px)}
#perf{position:fixed;left:16px;top:16px;z-index:6;font:12px/1.55 ui-monospace,SFMono-Regular,Menlo,monospace;background:var(--panel);backdrop-filter:blur(10px);-webkit-backdrop-filter:blur(10px);border:1px solid var(--line);border-radius:10px;padding:10px 12px;color:var(--text);white-space:pre;pointer-events:none}
#perf[hidden]{display:none}
#cmp{position:fixed;left:50%;top:16px;transform:translateX(-50%);z-index:6;font-size:12px;letter-spacing:.06em;color:var(--text);background:var(--panel);border:1px solid var(--line);border-radius:20px;padding:6px 14px;pointer-events:none;opacity:0;transition:opacity .4s}
#cmp.show{opacity:1}''')
rep('''    <button class="b" id="bTemple" style="grid-column:1/-1">Strike the temple<kbd>T</kbd></button>''',
    '''    <button class="b" id="bTemple" style="grid-column:1/-1">Strike the temple<kbd>T</kbd></button>
    <button class="b" id="bDensity">Dense particles<kbd>C</kbd></button>
    <button class="b" id="bPerf">Stats<kbd>P</kbd></button>''')
rep('<div id="hint">Drag to orbit · Scroll to zoom · Double-click to drop a boulder</div>',
    '<div id="hint">Drag to orbit · Scroll to zoom · Double-click to drop a boulder</div>\n<div id="perf" hidden></div>\n<div id="cmp"></div>')

# ---------------------------------------------------------------- module imports
span("import * as THREE from 'three';", "const DATA = { glb: '", '''import * as THREE from 'three/webgpu';
import { Fn, If, uniform, float, int, vec2, vec3, vec4, ivec2, uv, time, attribute, storage, instancedArray, instanceIndex,
  positionLocal, positionView, normalize, mix, smoothstep, saturate, exp, pow, dot, floor, oneMinus, select, sin, fract,
  textureLoad, pass, renderOutput, convertToTexture, screenUV, mx_fractal_noise_float,
  clamp as tclamp, max as tmax } from 'three/tsl';
import { bloom } from 'three/addons/tsl/display/BloomNode.js';
import { softParticles } from 'three/addons/tsl/utils/SoftParticles.js';
import { OrbitControls } from 'three/addons/controls/OrbitControls.js';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';
import * as RAPIER_NS from 'rapier';
const RAPIER = RAPIER_NS.default ?? RAPIER_NS;
const PARAMS = new URLSearchParams(location.search);
const DEMO = PARAMS.has('demo');

''')

# ---------------------------------------------------------------- GPU particle system
span("// ---------------- particles ----------------\nconst PVERT", "// ---------------- synthesized audio", '''// ---------------- GPU particles (WebGPU compute) ----------------
// Simulation runs entirely on the GPU. The CPU only writes newly emitted particles into a small
// staging buffer; a compute pass copies them into a ring buffer, and a second pass integrates all
// live particles. Sprites read the same storage buffers directly.
const particleSystems = [];
const P_dt = uniform(0), P_wind = uniform(new THREE.Vector3()), P_fog = uniform(0.017);
let simClock = 0;
const fmod = (x, m) => x.sub(floor(x.div(m)).mul(m));
function makeHeightSampler(tex) {
  return Fn(([p]) => {
    const g = tclamp(p.xz.add(T_HALF).div(T_STEP), 0.0, T_N - 1.001);
    const i0 = floor(g), f = g.sub(i0);
    const ix = int(i0.x), iz = int(i0.y);
    const h = (dx, dz) => textureLoad(tex, ivec2(ix.add(dx), iz.add(dz))).x;
    return mix(mix(h(0, 0), h(1, 0), f.x), mix(h(0, 1), h(1, 1), f.x), f.y);
  });
}
class GPUParticles {
  constructor(max, o) {
    this.max = max; this.stageMax = o.stage || 4096; this.n = 0; this.cursor = 0;
    this.expiry = new Float32Array(max); this.lit = !o.additive;
    const mk = () => new THREE.StorageInstancedBufferAttribute(new Float32Array(this.stageMax * 4), 4);
    this.stage = [mk(), mk(), mk(), mk()];
    const S = this.stage.map(a => storage(a, 'vec4', this.stageMax));
    const A = instancedArray(max, 'vec4'), B = instancedArray(max, 'vec4');   // A: pos.xyz, age   B: vel.xyz, life
    const C = instancedArray(max, 'vec4'), D = instancedArray(max, 'vec4');   // C: rgb, alpha     D: size start, size end
    this.uCount = uniform(0, 'uint'); this.uCursor = uniform(0, 'uint');
    const count = this.uCount, cursor = this.uCursor;
    this.spawnNode = Fn(() => {
      If(instanceIndex.lessThan(count), () => {
        const dst = instanceIndex.add(cursor).mod(max);
        A.element(dst).assign(S[0].element(instanceIndex));
        B.element(dst).assign(S[1].element(instanceIndex));
        C.element(dst).assign(S[2].element(instanceIndex));
        D.element(dst).assign(S[3].element(instanceIndex));
      });
    })().compute(this.stageMax);
    const g = float(o.gravity || 0), drag = float(o.drag || 0), windF = float(o.wind || 0);
    const ground = o.ground ? o.heightSampler : null;
    this.updateNode = Fn(() => {
      const a = A.element(instanceIndex), b = B.element(instanceIndex);
      If(a.w.lessThan(b.w), () => {
        const vel = b.xyz.toVar();
        vel.y.subAssign(g.mul(P_dt));
        vel.assign(vel.mul(exp(drag.negate().mul(P_dt))).add(vec3(P_wind.x, 0, P_wind.z).mul(windF).mul(P_dt)));
        const pos = a.xyz.add(vel.mul(P_dt)).toVar();
        if (ground) {
          const h = ground(pos);
          If(pos.y.lessThan(h), () => { pos.y.assign(h); vel.y.mulAssign(-0.25); vel.x.mulAssign(0.5); vel.z.mulAssign(0.5); });
        }
        a.assign(vec4(pos, a.w.add(P_dt)));
        b.assign(vec4(vel, b.w));
      });
    })().compute(max);

    const mat = new THREE.SpriteNodeMaterial({ transparent: true, depthWrite: false, fog: !o.additive,
      blending: o.additive ? THREE.AdditiveBlending : THREE.NormalBlending });
    const aA = A.toAttribute(), aB = B.toAttribute(), aC = C.toAttribute(), aD = D.toAttribute();
    const t = saturate(aA.w.div(tmax(aB.w, 1e-4)));
    mat.positionNode = aA.xyz;
    mat.scaleNode = select(aA.w.lessThan(aB.w), mix(aD.x, aD.y, t), 0.0);
    this.uLight = uniform(1);
    mat.colorNode = this.lit ? aC.xyz.mul(this.uLight) : aC.xyz;
    const r = uv().sub(0.5).length().mul(2.0);
    let op = aC.w.mul(smoothstep(0.0, 0.08, t)).mul(oneMinus(smoothstep(0.55, 1.0, t)))
      .mul(pow(saturate(oneMinus(r)), o.falloff || 1.6)).mul(o.inner ?? 1);
    if (o.additive) op = op.mul(exp(P_fog.mul(positionView.z).pow(2).negate()));
    if (o.soft) op = softParticles({ opacity: op, distance: o.soft });
    mat.opacityNode = op;
    this.sprite = new THREE.Sprite(mat);
    this.sprite.count = max; this.sprite.frustumCulled = false; this.sprite.renderOrder = o.order || 1;
    particleSystems.push(this);
  }
  emit(x, y, z, vx, vy, vz, life, s0, s1, r, g, b, a, age = 0) {
    if (this.n >= this.stageMax) return;
    const i = this.n++, j = i * 4, s0a = this.stage[0].array, s1a = this.stage[1].array, s2a = this.stage[2].array, s3a = this.stage[3].array;
    s0a[j] = x; s0a[j + 1] = y; s0a[j + 2] = z; s0a[j + 3] = age;
    s1a[j] = vx; s1a[j + 1] = vy; s1a[j + 2] = vz; s1a[j + 3] = life;
    s2a[j] = r; s2a[j + 1] = g; s2a[j + 2] = b; s2a[j + 3] = a;
    s3a[j] = s0; s3a[j + 1] = s1; s3a[j + 2] = 0; s3a[j + 3] = 0;
    this.expiry[(this.cursor + i) % this.max] = simClock + life - age;
  }
  flush(renderer) {
    if (this.n > 0) {
      for (const a of this.stage) { a.clearUpdateRanges(); a.addUpdateRange(0, this.n * 4); a.needsUpdate = true; }
      this.uCount.value = this.n; this.uCursor.value = this.cursor;
      renderer.compute(this.spawnNode);
      this.cursor = (this.cursor + this.n) % this.max; this.n = 0;
    }
    renderer.compute(this.updateNode);
  }
  alive() { let c = 0; for (let i = 0; i < this.max; i++) if (this.expiry[i] > simClock) c++; return c; }
}

''')

# ---------------------------------------------------------------- renderer
span("  const renderer = new THREE.WebGLRenderer(", "  const scene = new THREE.Scene();", '''  if (!navigator.gpu) throw new Error('This version needs WebGPU: use a recent Chrome, Edge or Safari on desktop.');
  const renderer = new THREE.WebGPURenderer({ antialias: false, powerPreference: 'high-performance' });
  let pixelRatio = Math.min(devicePixelRatio, 1.75);
  renderer.setPixelRatio(pixelRatio);
  renderer.setSize(innerWidth, innerHeight);
  renderer.shadowMap.enabled = true;
  renderer.shadowMap.type = THREE.PCFShadowMap;
  renderer.toneMapping = THREE.ACESFilmicToneMapping;
  renderer.toneMappingExposure = 1.3;
  await renderer.init();
  if (!renderer.backend.isWebGPUBackend) throw new Error('WebGPU is not available in this browser, so this version cannot run.');
  document.body.prepend(renderer.domElement);

''')

# ---------------------------------------------------------------- sky (TSL)
span("  const sky = new THREE.Mesh(new THREE.SphereGeometry(500, 48, 24), new THREE.ShaderMaterial({", "  sky.renderOrder = -10;", '''  const skyU = { flash: uniform(0), flashDir: uniform(new THREE.Vector3(1, 0.4, 0).normalize()) };
  const cvec = c => { const k = new THREE.Color(c); return vec3(k.r, k.g, k.b); };
  const skyMat = new THREE.MeshBasicNodeMaterial({ side: THREE.BackSide, depthWrite: false, depthTest: false, fog: false });
  skyMat.colorNode = Fn(() => {
    const d = normalize(positionLocal);
    const col = mix(cvec('#2a3444'), cvec('#070a10'), smoothstep(0.0, 0.55, d.y)).toVar();
    const p = d.xz.div(tmax(d.y, 0.0).add(0.14));
    const drift = vec2(time.mul(0.018), time.mul(0.009));
    const c1 = mx_fractal_noise_float(vec3(p.mul(1.1).add(drift), 0.0), 4, 2.0, 0.5).mul(0.5).add(0.5);
    const c2 = mx_fractal_noise_float(vec3(p.mul(2.7).sub(drift.mul(1.6)).add(c1.mul(1.5)), 3.7), 4, 2.0, 0.5).mul(0.5).add(0.5);
    const cloud = smoothstep(0.32, 0.8, c1.mul(0.65).add(c2.mul(0.5)));
    const cloudCol = mix(vec3(0.012, 0.015, 0.022), vec3(0.07, 0.085, 0.115), c2);
    col.assign(mix(col, cloudCol, cloud.mul(smoothstep(-0.05, 0.12, d.y))));
    const fl = pow(tmax(dot(d, skyU.flashDir), 0.0), 5.0);
    col.addAssign(vec3(0.55, 0.62, 0.85).mul(skyU.flash).mul(fl.mul(2.2).add(0.12)).mul(cloud.mul(1.2).add(0.35)));
    return mix(cvec('#1c2430'), col, smoothstep(-0.03, 0.2, d.y));
  })();
  const sky = new THREE.Mesh(new THREE.SphereGeometry(500, 48, 24), skyMat);
''')
rep("    sky.material.uniforms.uFlashDir.value.set(x, 45, z).normalize();", "    skyU.flashDir.value.set(x, 45, z).normalize();")

# ---------------------------------------------------------------- GLB: embedded, or fetched in development
rep('''  const bin = atob(DATA.glb), buf = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) buf[i] = bin.charCodeAt(i);
  const gltf = await new GLTFLoader().parseAsync(buf.buffer, '');''',
'''  let glbBuffer;
  if (DATA.glb.length > 64) {
    const bin = atob(DATA.glb), buf = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) buf[i] = bin.charCodeAt(i);
    glbBuffer = buf.buffer;
  } else {
    glbBuffer = await (await fetch(PARAMS.get('glb') || '../build/storm_ruins.glb')).arrayBuffer();
  }
  const gltf = await new GLTFLoader().parseAsync(glbBuffer, '');''')

# ---------------------------------------------------------------- particle systems + height texture
span("  const dust = new Particles(3500,", "  // ---------------- rain ----------------", '''  const heightTex = new THREE.DataTexture(grid, T_N, T_N, THREE.RedFormat, THREE.FloatType);
  heightTex.magFilter = heightTex.minFilter = THREE.NearestFilter;
  heightTex.needsUpdate = true;
  const heightSampler = makeHeightSampler(heightTex);
  let DENS = 10;                                   // particle density multiplier (C toggles 10x / 1x)
  const dust = new GPUParticles(40000, { stage: 8192, gravity: -0.15, drag: 1.4, wind: 0.5, falloff: 2.0, inner: 0.55, soft: 0.8 });
  const gravel = new GPUParticles(24000, { stage: 8192, gravity: 9.8, drag: 0.3, ground: true, heightSampler, falloff: 1.2 });
  const fire = new GPUParticles(4000, { additive: true, gravity: -1.5, drag: 1.2, wind: 0.15, order: 3 });
  const embers = new GPUParticles(4000, { additive: true, gravity: -0.6, drag: 0.4, wind: 0.6, order: 3 });
  const splash = new GPUParticles(16000, { additive: true, gravity: 6, drag: 0, order: 2 });
  const mist = new GPUParticles(256, { stage: 128, drag: 0, wind: 0, order: 0, falloff: 2.0, inner: 0.55, soft: 3 });
  for (const s of particleSystems) scene.add(s.sprite);

''')

# ---------------------------------------------------------------- rain (TSL)
span("  const rainMat = new THREE.ShaderMaterial({", "  const rain = new THREE.LineSegments(rainGeo, rainMat);", '''  const rainU = { cam: uniform(new THREE.Vector3()), wind: uniform(new THREE.Vector3()), flash: uniform(0) };
  const rainMat = new THREE.LineBasicNodeMaterial({ transparent: true, depthWrite: false, fog: false });
  const tail = attribute('aTail', 'float');
  rainMat.positionNode = Fn(() => {
    const H = float(RH), Bx = float(RB), S = float(24.0);
    const p = attribute('position', 'vec3');
    const c = fmod(p.y.sub(time.mul(S)), H);
    const ft = H.sub(c).div(S);
    const wx = p.x.add(rainU.wind.x.mul(ft)), wz = p.z.add(rainU.wind.z.mul(ft));
    const x = rainU.cam.x.add(fmod(wx.sub(rainU.cam.x).add(Bx.mul(0.5)), Bx)).sub(Bx.mul(0.5));
    const z = rainU.cam.z.add(fmod(wz.sub(rainU.cam.z).add(Bx.mul(0.5)), Bx)).sub(Bx.mul(0.5));
    const y = rainU.cam.y.sub(H.mul(0.45)).add(c);
    const dir = normalize(vec3(rainU.wind.x, S.negate(), rainU.wind.z));
    return vec3(x, y, z).sub(dir.mul(0.75).mul(tail));
  })();
  const viewDist = positionView.z.negate();
  rainMat.opacityNode = oneMinus(tail.mul(0.95)).mul(oneMinus(smoothstep(3.0, RB * 0.55, viewDist))).mul(smoothstep(0.8, 5.0, viewDist)).mul(0.2);
  rainMat.colorNode = vec3(0.55, 0.62, 0.75).mul(rainU.flash.mul(4.0).add(1.0));
''')

# ---------------------------------------------------------------- terrain collider: heightfield
rep('''    const cd = RAPIER.ColliderDesc.trimesh(new Float32Array(tpos.array), tIndex).setFriction(0.9).setRestitution(0.05);''',
'''    // Heightfield: rows along Z, heights stored column by column (verified numerically).
    const hs = new Float32Array(T_N * T_N);
    for (let ix = 0; ix < T_N; ix++) for (let iz = 0; iz < T_N; iz++) hs[ix * T_N + iz] = grid[iz * T_N + ix];
    const cd = RAPIER.ColliderDesc.heightfield(T_N - 1, T_N - 1, hs, { x: T_SIZE, y: 1, z: T_SIZE }).setFriction(0.9).setRestitution(0.05);''')
rep("    tpos.array.set(tpos0); tcol.array.set(tcol0); tpos.needsUpdate = tcol.needsUpdate = true; tg.computeVertexNormals(); rebuildGrid();",
    "    tpos.array.set(tpos0); tcol.array.set(tcol0); tpos.needsUpdate = tcol.needsUpdate = true; tg.computeVertexNormals(); rebuildGrid(); heightTex.needsUpdate = true;")
rep('''    tpos.needsUpdate = tcol.needsUpdate = true; tg.computeVertexNormals();
    colliderDirty = true;''', '''    tpos.needsUpdate = tcol.needsUpdate = true; tg.computeVertexNormals();
    heightTex.needsUpdate = true;
    colliderDirty = true;''')
rep("if (colliderTimer <= 0) { makeTerrainCollider(); colliderDirty = false; colliderTimer = 0.3; }",
    "if (colliderTimer <= 0) { makeTerrainCollider(); colliderDirty = false; colliderTimer = 0.05; }")

# ---------------------------------------------------------------- density-aware emitters
rep('''    const n = Math.floor(clamp(25 + 45 * s, 10, big ? 220 : 120));''',
    '''    const n = Math.floor(clamp(25 + 45 * s, 10, big ? 220 : 120) * DENS), am = DENS > 1 ? 0.32 : 1, sm = DENS > 1 ? 0.75 : 1;''')
rep('''        rand(2.2, 4.8), rand(0.8, 1.6) * Math.sqrt(s), rand(3.5, 7) * Math.sqrt(s), DUST_COL[0] * k, DUST_COL[1] * k, DUST_COL[2] * k, rand(0.18, 0.32));''',
    '''        rand(2.2, 4.8), rand(0.8, 1.6) * Math.sqrt(s) * sm, rand(3.5, 7) * Math.sqrt(s) * sm, DUST_COL[0] * k, DUST_COL[1] * k, DUST_COL[2] * k, rand(0.18, 0.32) * am);''')
rep('''      gravel.emit(x, y + 0.3, z, Math.cos(a) * sp, rand(2.5, 7) * Math.sqrt(s), Math.sin(a) * sp, rand(1.2, 2.4), rand(0.07, 0.16), rand(0.05, 0.12), 0.22 * k, 0.2 * k, 0.18 * k, 1);''',
    '''      gravel.emit(x, y + 0.3, z, Math.cos(a) * sp, rand(2.5, 7) * Math.sqrt(s), Math.sin(a) * sp, rand(1.2, 2.4), rand(0.07, 0.16) * sm, rand(0.05, 0.12) * sm, 0.22 * k, 0.2 * k, 0.18 * k, 1);''')
rep('''    for (let i = 0; i < 160; i++) {''', '''    for (let i = 0; i < 160 * DENS; i++) {''')
rep('''      for (let i = 0; i < 4; i++) {
        const k = rand(0.6, 1.3);''', '''      for (let i = 0, nf = DENS > 1 ? 10 : 4; i < nf; i++) {
        const k = rand(0.6, 1.3);''')
rep('''      if (Math.random() < dt * 9) embers.emit(''', '''      if (Math.random() < dt * 9 * (DENS > 1 ? 4 : 1)) embers.emit(''')
rep('''    const splashes = Math.floor(rainLevel * 70 * dt * 60 / 2);''', '''    const splashes = Math.floor(rainLevel * 70 * dt * 60 / 2 * (DENS > 1 ? 6 : 1));''')
rep('''    mist.emit(x, heightAt(x, z) + rand(0.6, 2.6), z, wind.x * 0.12, 0, wind.z * 0.12, life, rand(16, 22), rand(24, 32), 0.30 * k, 0.33 * k, 0.40 * k, rand(0.05, 0.1));
    if (initial) mist.life[(mist.cursor + mist.max - 1) % mist.max] = life * rand(0.3, 0.9);''',
    '''    mist.emit(x, heightAt(x, z) + rand(0.6, 2.6), z, wind.x * 0.12, 0, wind.z * 0.12, life, rand(16, 22), rand(24, 32), 0.30 * k, 0.33 * k, 0.40 * k, rand(0.05, 0.1), initial ? life * rand(0.1, 0.7) : 0);''')

# ---------------------------------------------------------------- post-processing: RenderPipeline
span("  // ---------------- post-processing ----------------", "  function resize() {", '''  // ---------------- post-processing (node render pipeline) ----------------
  const pipeline = new THREE.RenderPipeline(renderer);
  pipeline.outputColorTransform = false;                 // tone mapping is applied explicitly, before the grade
  const scenePass = pass(scene, camera);
  const sceneColor = scenePass.getTextureNode('output');
  const bloomPass = bloom(sceneColor, 0.55, 0.6, 0.9);
  const toned = convertToTexture(renderOutput(sceneColor.add(bloomPass)));
  const gradeU = { flash: uniform(0), aspect: uniform(1) };
  pipeline.outputNode = Fn(() => {
    const u = screenUV;
    const c = u.sub(0.5);
    const ca = c.mul(vec2(gradeU.aspect, 1.0));
    const r2 = dot(ca, ca);
    const off = c.mul(0.0035).mul(r2);
    const col = vec3(toned.sample(u.sub(off)).x, toned.sample(u).y, toned.sample(u.add(off)).z).toVar();
    const l = dot(col, vec3(0.299, 0.587, 0.114));
    col.assign(mix(vec3(l), col, 0.8));
    col.mulAssign(vec3(0.97, 1.0, 1.05));
    col.addAssign(vec3(0.0, 0.006, 0.018).mul(oneMinus(smoothstep(0.0, 0.4, l))));
    col.assign(col.sub(0.5).mul(1.07).add(0.5));
    col.addAssign(gradeU.flash.mul(0.05));
    col.mulAssign(oneMinus(smoothstep(0.18, 0.95, r2).mul(0.62)));
    const n = fract(sin(dot(u.mul(1371.3), vec2(12.9898, 78.233)).add(time.mul(3.17))).mul(43758.5453));
    col.addAssign(n.sub(0.5).mul(0.045));
    return vec4(saturate(col), 1.0);
  })();

''')
rep('''    composer.setPixelRatio(pixelRatio); composer.setSize(innerWidth, innerHeight);
    grade.uniforms.uAspect.value = camera.aspect;
    const scale = innerHeight * pixelRatio / (2 * Math.tan(THREE.MathUtils.degToRad(camera.fov) / 2));
    for (const s of particleSystems) s.mat.uniforms.uScale.value = scale;''',
'''    gradeU.aspect.value = camera.aspect;''')
rep('''    const hq = e.target.checked; bloom.enabled = hq; renderer.shadowMap.enabled = hq;''',
    '''    const hq = e.target.checked; bloomPass.strength.value = hq ? 0.55 : 0; renderer.shadowMap.enabled = hq; moon.castShadow = hq;''')

# ---------------------------------------------------------------- controls: density, stats, demo
rep('''  $('bTemple').onclick = () => strikeTemple();''', '''  $('bTemple').onclick = () => strikeTemple();
  const cmpEl = $('cmp'); let cmpTimer = 0;
  function setDensity(d) {
    DENS = d; $('bDensity').textContent = ''; $('bDensity').append(d > 1 ? 'Dense particles' : 'v00 particles', Object.assign(document.createElement('kbd'), { textContent: 'C' }));
    cmpEl.textContent = d > 1 ? 'After: dense GPU particles (v01)' : 'Before: v00 particle density'; cmpEl.classList.add('show');
    clearTimeout(cmpTimer); cmpTimer = setTimeout(() => cmpEl.classList.remove('show'), 1800);
  }
  const perfEl = $('perf');
  const togglePerf = () => { perfEl.hidden = !perfEl.hidden; };
  $('bDensity').onclick = () => setDensity(DENS > 1 ? 1 : 10);
  $('bPerf').onclick = togglePerf;''')
rep('''else if (k === 't') strikeTemple();''', '''else if (k === 't') strikeTemple(); else if (k === 'c') setDensity(DENS > 1 ? 1 : 10); else if (k === 'p') togglePerf();''')

# ---------------------------------------------------------------- timer (THREE.Clock is deprecated in r187) + warm-up + demo
rep('''  const clock = new THREE.Clock();
  let acc = 0, mistTimer = 0, statTimer = 0;
  startIntro();''', '''  const clock = { last: performance.now(), elapsed: 0, delta() { const n = performance.now(), d = (n - this.last) / 1000; this.last = n; this.elapsed += d; return d; } };
  let acc = 0, mistTimer = 0, statTimer = 0, demoTimer = 2;
  const perf = { frames: 0, cpu: 0, phys: 0, worstFrame: 0, last: performance.now() };

  // Warm-up: compile every pipeline before the first frame, so nothing compiles mid-impact.
  setMsg('Preparing the GPU…'); await nextFrame();
  for (const s of particleSystems) { s.emit(0, -1000, 0, 0, 0, 0, 0.001, 0, 0, 0, 0, 0, 0); s.flush(renderer); }
  { const warmRock = new THREE.Mesh(rockGeo(1), rockMat); warmRock.position.set(0, -50, 0); scene.add(warmRock);
    const warmBolt = new THREE.LineSegments(new THREE.BufferGeometry().setAttribute('position', new THREE.Float32BufferAttribute([0, -60, 0, 1, -60, 0], 3)), boltMat); scene.add(warmBolt);
    camera.position.set(26, 12, 30); camera.lookAt(0, 2, 0);
    await renderer.compileAsync(scene, camera);
    pipeline.render();
    scene.remove(warmRock, warmBolt); warmRock.geometry.dispose(); warmBolt.geometry.dispose(); }

  startIntro();
  if (DEMO) {
    endIntro(); autoWaves = false; $('auto').checked = false; perfEl.hidden = false;
    camera.position.set(16, 9, -16); controls.target.set(-1, 4, -33); controls.autoRotate = false; controls.update();
  }''')
rep('''  renderer.setAnimationLoop(() => {
    const dt = Math.min(clock.getDelta(), 0.05);
    const time = clock.elapsedTime;''', '''  renderer.setAnimationLoop(() => {
    const frameStart = performance.now();
    const rawDt = clock.delta(), dt = Math.min(rawDt, 0.05);
    const time = clock.elapsed;
    perf.worstFrame = Math.max(perf.worstFrame, rawDt * 1000);''')
rep('''    acc += dt; let steps = 0;''', '''    const physStart = performance.now();
    acc += dt; let steps = 0;''')
rep('''    for (const p of pieces) if (p.kind !== 'static' && !p.body.isSleeping()) syncMesh(p);''',
    '''    for (const p of pieces) if (p.kind !== 'static' && !p.body.isSleeping()) syncMesh(p);
    perf.phys += performance.now() - physStart;''')
rep('''    sky.material.uniforms.uTime.value = time; sky.material.uniforms.uFlash.value = flash;
    grade.uniforms.uTime.value = time; grade.uniforms.uFlash.value = flash;
    rainMat.uniforms.uTime.value = time; rainMat.uniforms.uCam.value.copy(camera.position); rainMat.uniforms.uWind.value.copy(wind); rainMat.uniforms.uFlash.value = flash;''',
    '''    skyU.flash.value = flash; gradeU.flash.value = flash;
    rainU.cam.value.copy(camera.position); rainU.wind.value.copy(wind); rainU.flash.value = flash;''')
rep('''    const light = 1 + flash * 1.4;
    for (const s of particleSystems) {
      s.update(dt, wind);
      const u = s.mat.uniforms; u.uFogColor.value.copy(scene.fog.color); u.uFogDensity.value = scene.fog.density; if (s.lit) u.uLight.value = light;
    }''', '''    const light = 1 + flash * 1.4;
    simClock += dt; P_dt.value = dt; P_wind.value.copy(wind); P_fog.value = scene.fog.density;
    for (const s of particleSystems) { if (s.lit) s.uLight.value = light; s.flush(renderer); }
    if (DEMO && introT < 0) { demoTimer -= dt; if (demoTimer <= 0) { releaseBoulders(3, -52, -46); demoTimer = 9; } }''')
rep('''    composer.render(dt);
  });''', '''    pipeline.render();
    perf.frames++; perf.cpu += performance.now() - frameStart;
    const pNow = performance.now();
    if (pNow - perf.last > 500) {
      const span = (pNow - perf.last) / 1000, f = Math.max(perf.frames, 1);
      if (!perfEl.hidden) {
        const live = particleSystems.reduce((n, s) => n + s.alive(), 0), info = renderer.info.render;
        perfEl.textContent = `FPS          ${(perf.frames / span).toFixed(0)}\\nworst frame  ${perf.worstFrame.toFixed(1)} ms\\nCPU / frame  ${(perf.cpu / f).toFixed(2)} ms\\nphysics      ${(perf.phys / f).toFixed(2)} ms\\nparticles    ${live.toLocaleString('en')}\\ndraw calls   ${info.drawCalls}\\ntriangles    ${info.triangles.toLocaleString('en')}\\ndensity      ${DENS > 1 ? 'dense (v01)' : 'v00'}`;
      }
      window.__perf = { fps: perf.frames / span, worst: perf.worstFrame, cpu: perf.cpu / f, phys: perf.phys / f, particles: particleSystems.reduce((n, s) => n + s.alive(), 0) };
      perf.frames = 0; perf.cpu = 0; perf.phys = 0; perf.worstFrame = 0; perf.last = pNow;
    }
  });''')
rep('''skip: () => endIntro(), strikeTemple: () => strikeTemple(), sfx,''',
    '''skip: () => endIntro(), strikeTemple: () => strikeTemple(), sfx, renderer, setDensity, get perf() { return window.__perf; },''')


def apply(text):
    for e in E:
        if e[0] == "rep":
            _, old, new = e
            n = text.count(old)
            if n != 1: raise SystemExit(f"rep: found {n}x: {old[:80]!r}")
            text = text.replace(old, new)
        else:
            _, a, b, new = e
            i = text.find(a)
            if i < 0 or text.count(a) != 1: raise SystemExit(f"span start not unique: {a[:80]!r}")
            j = text.find(b, i)
            if j < 0: raise SystemExit(f"span end not found: {b[:80]!r}")
            text = text[:i] + new + text[j:]
    return text


if __name__ == "__main__":
    path = sys.argv[1]
    src = open(path, encoding="utf-8").read()
    out = apply(src)
    open(path, "w", encoding="utf-8").write(out)
    print(f"applied {len(E)} edits -> {path} ({len(out)} chars)")
