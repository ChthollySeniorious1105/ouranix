import * as THREE from "three";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";
import { initClientJarModal } from "/js/client_jar_modal.js";
import { initPartsHistoryPanel } from "/js/parts_history_panel.js";
import { initTaskWizard } from "/js/task_wizard.js";
function optionalElement(id, tag) {
    const el = document.getElementById(id);
    return el instanceof HTMLElement && el.localName === tag
        ? el
        : null;
}
function requiredElement(id, tag) {
    const el = optionalElement(id, tag);
    if (!el)
        throw new Error(`Expected <${tag} id="${id}"> in the studio`);
    return el;
}
function canvas2d(canvas, options) {
    const ctx = canvas.getContext("2d", options);
    if (!ctx)
        throw new Error("2D canvas context unavailable");
    return ctx;
}
function errorMessage(error) {
    return error instanceof Error
        ? error.message || String(error)
        : String(error);
}
// Defense-in-depth: strip any `?token=` or `?code=` query parameter from address bar / history immediately.
if (window.location.search &&
    /(?:^|[?&])(?:token|code)=/.test(window.location.search)) {
    try {
        const cleanUrl = new URL(window.location.href);
        cleanUrl.searchParams.delete("token");
        cleanUrl.searchParams.delete("code");
        window.history.replaceState(null, "", cleanUrl.pathname + cleanUrl.search + cleanUrl.hash);
    }
    catch (_) { }
}
function boxFromCorners(a, b) {
    return [
        Math.min(a[0], b[0]),
        Math.min(a[1], b[1]),
        Math.min(a[2], b[2]),
        Math.max(a[0], b[0]),
        Math.max(a[1], b[1]),
        Math.max(a[2], b[2]),
    ];
}
function uiIcon(id) {
    return `<svg class="ui-ico" aria-hidden="true"><use href="#ico-${id}"/></svg>`;
}
const canvas = requiredElement("canvas3d", "canvas");
const renderer = new THREE.WebGLRenderer({
    canvas,
    antialias: true,
    powerPreference: "high-performance",
});
renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
renderer.toneMapping = THREE.ACESFilmicToneMapping;
renderer.toneMappingExposure = 1.08;
renderer.outputColorSpace = THREE.SRGBColorSpace;
const scene = new THREE.Scene();
const camera = new THREE.PerspectiveCamera(54, window.innerWidth / window.innerHeight, 0.8, 24000);
camera.position.set(110, 145, 190);
const controls = new OrbitControls(camera, renderer.domElement);
controls.enabled = false; // In-place Free-Look camera: turning view NEVER changes camera.position!
controls.target.set(0, 96, 0);
// In-Place Free-Look Camera Controller (camera.position stays 100% fixed when rotating view!)
let camYaw = 0;
let camPitch = 0;
let camLookDist = 64;
let camDragMode = null; // 'look' (left-drag in-place rotation) | 'pan' (right/middle-drag lateral translate)
let camDragPrev = [0, 0];
const _freeLookDir = new THREE.Vector3();
const _freeRight = new THREE.Vector3();
const _freeUp = new THREE.Vector3();
function applyFreeLookRotation() {
    _freeLookDir
        .set(-Math.sin(camYaw) * Math.cos(camPitch), Math.sin(camPitch), -Math.cos(camYaw) * Math.cos(camPitch))
        .normalize();
    controls.target
        .copy(camera.position)
        .addScaledVector(_freeLookDir, camLookDist);
    camera.lookAt(controls.target);
}
function syncFreeLookFromCamera() {
    _freeLookDir.subVectors(controls.target, camera.position);
    const len = _freeLookDir.length();
    camLookDist = Math.max(8, Math.min(800, len > 1e-3 ? len : 64));
    if (len > 1e-3) {
        _freeLookDir.divideScalar(len);
        camYaw = Math.atan2(-_freeLookDir.x, -_freeLookDir.z);
        camPitch = Math.max(-1.5, Math.min(1.5, Math.asin(Math.max(-0.999, Math.min(0.999, _freeLookDir.y)))));
    }
    camera.lookAt(controls.target);
}
controls.update = () => {
    syncFreeLookFromCamera();
    return false; // Free-look synchronizes its target without moving the camera.
};
syncFreeLookFromCamera();
canvas.addEventListener("contextmenu", (e) => e.preventDefault());
canvas.addEventListener("wheel", (e) => {
    e.preventDefault();
    applyFreeLookRotation();
    const step = -Math.sign(e.deltaY) * (e.shiftKey ? 24 : 9);
    camera.position.addScaledVector(_freeLookDir, step);
    controls.target.addScaledVector(_freeLookDir, step);
}, { passive: false });
window.addEventListener("pointermove", (e) => {
    if (!camDragMode)
        return;
    const dx = e.clientX - camDragPrev[0];
    const dy = e.clientY - camDragPrev[1];
    camDragPrev = [e.clientX, e.clientY];
    if (camDragMode === "look") {
        // Rotate view IN PLACE — camera.position stays strictly unchanged!
        camYaw -= dx * 0.0042;
        camPitch = Math.max(-1.5, Math.min(1.5, camPitch - dy * 0.0042));
        applyFreeLookRotation();
    }
    else if (camDragMode === "pan") {
        camera.getWorldDirection(_freeLookDir);
        _freeRight.crossVectors(_freeLookDir, camera.up).normalize();
        _freeUp.crossVectors(_freeRight, _freeLookDir).normalize();
        const panScale = Math.max(0.08, Math.min(1.6, camLookDist * 0.0022));
        camera.position.addScaledVector(_freeRight, -dx * panScale);
        camera.position.addScaledVector(_freeUp, dy * panScale);
        controls.target.addScaledVector(_freeRight, -dx * panScale);
        controls.target.addScaledVector(_freeUp, dy * panScale);
        camera.lookAt(controls.target);
    }
});
window.addEventListener("pointercancel", () => {
    camDragMode = null;
});
// Official MC 1.21.11 + Dynamic Mod & Custom Head Composite Atlas (zero-cache atomic hot-reload!)
let atlasGridCols = 32.0;
let atlasVersion = 0;
let loadedAtlasVersion = 0;
let loadedAtlasGridCols = 32.0;
let pendingAtlasVersion = 0;
let pendingAtlasGridCols = 0;
let atlasLoadSeq = 0;
let atlasMetaBlocks = {};
const modBlockTileMap = new Map();
function syncAtlasMeta(ver = null, autoLoadTex = true) {
    const qs = ver ? `?v=${ver}&t=${Date.now()}` : `?t=${Date.now()}`;
    return fetch(`/assets/atlas_meta.json${qs}`, { cache: "no-store" })
        .then((r) => r.json())
        .then((m) => {
        if (m && m.grid_cols) {
            const srvCols = Number(m.grid_cols) || 32.0;
            const srvVer = Number(m.atlas_version || 1);
            if (m.blocks)
                atlasMetaBlocks = m.blocks;
            atlasVersion = srvVer;
            if (autoLoadTex &&
                (srvVer !== loadedAtlasVersion || srvCols !== loadedAtlasGridCols)) {
                reloadAtlasTexture(srvVer, srvCols);
            }
        }
        return m;
    })
        .catch(() => null);
}
const texLoader = new THREE.TextureLoader();
let atlasTex = new THREE.DataTexture(new Uint8Array([255, 255, 255, 255]), 1, 1, THREE.RGBAFormat);
atlasTex.magFilter = THREE.NearestFilter;
atlasTex.minFilter = THREE.NearestFilter;
atlasTex.generateMipmaps = false;
atlasTex.colorSpace = THREE.SRGBColorSpace;
atlasTex.needsUpdate = true;
// Real-Time `.png.mcmeta` Animated Atlas Engine:
// Updates ONLY dirty animated tiles at MC's 20 TPS (50ms) tick rhythm via zero-copy `gl.texSubImage2D` (< 0.05ms)!
let animAtlasTiles = [];
let animTilePx = 16;
let animAtlasPx = 512;
let animBlendScratch = null;
let animTickAccum = 0;
let animStartMs = performance.now();
let animSyncSeq = 0;
async function syncAtlasAnimations(version) {
    const seq = ++animSyncSeq;
    try {
        const vq = version ? `?v=${version}&t=${Date.now()}` : `?t=${Date.now()}`;
        const res = await fetch(`/api/atlas/animations${vq}`, {
            cache: "no-store",
        });
        if (!res.ok || seq !== animSyncSeq)
            return;
        const manifest = await res.json();
        if (!manifest || !manifest.tiles || manifest.tiles.length === 0) {
            animAtlasTiles = [];
            return;
        }
        const img = new Image();
        img.crossOrigin = "anonymous";
        await new Promise((resolve, reject) => {
            img.onload = () => resolve();
            img.onerror = reject;
            img.src = `/assets/atlas_anim_strip.png${vq}`;
        });
        if (seq !== animSyncSeq)
            return;
        const c = document.createElement("canvas");
        c.width = img.width;
        c.height = img.height;
        const ctx = canvas2d(c, { willReadFrequently: true });
        ctx.drawImage(img, 0, 0);
        const full = ctx.getImageData(0, 0, img.width, img.height).data;
        const tpx = Number(manifest.tile_px) || 16;
        const apx = Number(manifest.atlas_px) || Number(manifest.grid_cols || 32) * tpx;
        const rowBytes = tpx * 4;
        const parsed = [];
        for (const td of manifest.tiles) {
            const fCount = Number(td.frame_count) || 0;
            const sheetRowY = (Number(td.sheet_row) || 0) * tpx;
            if (fCount < 2)
                continue;
            // Pre-flip each frame vertically ONCE so WebGL2 `texSubImage2D` runs on the zero-copy UNPACK_FLIP_Y=false fast path!
            const frames = [];
            for (let fi = 0; fi < fCount; fi++) {
                const fx0 = fi * tpx;
                const buf = new Uint8Array(tpx * rowBytes);
                for (let py = 0; py < tpx; py++) {
                    const srcY = sheetRowY + py;
                    const dstY = tpx - 1 - py;
                    const srcOff = (srcY * img.width + fx0) * 4;
                    const dstOff = dstY * rowBytes;
                    buf.set(full.subarray(srcOff, srcOff + rowBytes), dstOff);
                }
                frames.push(buf);
            }
            parsed.push({
                tileIdx: td.tile_idx,
                tx: td.tx,
                ty: td.ty,
                interpolate: !!td.interpolate,
                totalTicks: Math.max(1, Number(td.total_ticks) || 1),
                schedule: td.schedule || [],
                frames,
                lastKey: -1,
            });
        }
        animTilePx = tpx;
        animAtlasPx = apx;
        animBlendScratch = new Uint8Array(tpx * rowBytes);
        animAtlasTiles = parsed;
    }
    catch (_) { }
}
function tickAtlasAnimations(dt) {
    if (!animAtlasTiles.length || !atlasTex)
        return;
    animTickAccum += dt;
    // Strictly tick at MC 20 TPS (50ms) cadence — never every 144Hz render frame!
    if (animTickAccum < 0.05)
        return;
    animTickAccum %= 0.05;
    const texProps = renderer.properties.get(atlasTex);
    const webglTex = texProps && texProps.__webglTexture;
    if (!webglTex)
        return;
    const mcTick = (performance.now() - animStartMs) * 0.02;
    let gl = null;
    let prevFlip = false;
    let prevTex = null;
    for (let ti = 0; ti < animAtlasTiles.length; ti++) {
        const t = animAtlasTiles[ti];
        const sched = t.schedule;
        if (!sched.length)
            continue;
        const tMod = mcTick % t.totalTicks;
        let acc = 0;
        let stepI = 0;
        let localT = 0;
        for (let si = 0; si < sched.length; si++) {
            const dur = Math.max(1, sched[si][1]);
            if (tMod < acc + dur || si + 1 === sched.length) {
                stepI = si;
                localT = Math.min(0.9999, Math.max(0, (tMod - acc) / dur));
                break;
            }
            acc += dur;
        }
        const fa = Math.min(t.frames.length - 1, sched[stepI][0]);
        const nextStep = (stepI + 1) % sched.length;
        const fb = Math.min(t.frames.length - 1, sched[nextStep][0]);
        const q = t.interpolate && fa !== fb ? Math.min(3, Math.floor(localT * 4)) : 0;
        const key = (stepI << 3) | q;
        if (key === t.lastKey)
            continue;
        t.lastKey = key;
        let pixels = t.frames[fa];
        if (q > 0 && animBlendScratch) {
            const a = t.frames[fa];
            const b = t.frames[fb];
            const wB = q * 0.25;
            const wA = 1.0 - wB;
            for (let p = 0; p < animBlendScratch.length; p++) {
                animBlendScratch[p] = (a[p] * wA + b[p] * wB + 0.5) | 0;
            }
            pixels = animBlendScratch;
        }
        if (!gl) {
            gl = renderer.getContext();
            prevFlip = Boolean(gl.getParameter(gl.UNPACK_FLIP_Y_WEBGL));
            prevTex = gl.getParameter(gl.TEXTURE_BINDING_2D);
            gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false);
            gl.bindTexture(gl.TEXTURE_2D, webglTex);
        }
        const xOff = t.tx * animTilePx;
        const yOff = animAtlasPx - (t.ty + 1) * animTilePx;
        if (xOff >= 0 &&
            yOff >= 0 &&
            xOff + animTilePx <= animAtlasPx &&
            yOff + animTilePx <= animAtlasPx) {
            gl.texSubImage2D(gl.TEXTURE_2D, 0, xOff, yOff, animTilePx, animTilePx, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
        }
    }
    if (gl) {
        gl.bindTexture(gl.TEXTURE_2D, prevTex);
        gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, prevFlip);
    }
}
function reloadAtlasTexture(version, gridCols, force = false) {
    const targetVer = Number(version || atlasVersion + 1);
    const targetCols = Number(gridCols || atlasGridCols || 32);
    if (!force &&
        ((targetVer === loadedAtlasVersion && targetCols === loadedAtlasGridCols) ||
            (targetVer === pendingAtlasVersion &&
                targetCols === pendingAtlasGridCols))) {
        return;
    }
    const seq = ++atlasLoadSeq;
    pendingAtlasVersion = targetVer;
    pendingAtlasGridCols = targetCols;
    atlasVersion = targetVer;
    // Pause animated tile blitting while atlas dimensions/texture are switching
    animAtlasTiles = [];
    const url = `/assets/atlas.png?v=${targetVer}&s=${seq}&t=${Date.now()}`;
    fetch(url, { cache: "no-store" })
        .then((res) => {
        if (!res.ok)
            throw new Error("atlas fetch failed: " + res.status);
        return res.blob();
    })
        .then((blob) => new Promise((resolve, reject) => {
        const objUrl = URL.createObjectURL(blob);
        const img = new Image();
        img.onload = () => {
            URL.revokeObjectURL(objUrl);
            resolve(img);
        };
        img.onerror = (err) => {
            URL.revokeObjectURL(objUrl);
            reject(err);
        };
        img.src = objUrl;
    }))
        .then((img) => {
        if (seq !== atlasLoadSeq)
            return;
        const nextTex = new THREE.Texture(img);
        nextTex.magFilter = THREE.NearestFilter;
        nextTex.minFilter = THREE.NearestFilter;
        nextTex.generateMipmaps = false;
        nextTex.colorSpace = THREE.SRGBColorSpace;
        nextTex.flipY = true;
        nextTex.needsUpdate = true;
        const oldTex = atlasTex;
        atlasTex = nextTex;
        loadedAtlasVersion = targetVer;
        loadedAtlasGridCols = targetCols;
        atlasGridCols = targetCols;
        if (pendingAtlasVersion === targetVer &&
            pendingAtlasGridCols === targetCols) {
            pendingAtlasVersion = 0;
            pendingAtlasGridCols = 0;
        }
        for (const mat of allMaterials) {
            mat.uniforms.uAtlas.value = atlasTex;
            mat.uniforms.uGridCols.value = atlasGridCols;
            mat.uniformsNeedUpdate = true;
        }
        matShadowDepth.uniforms.uAtlas.value = atlasTex;
        matShadowDepth.uniforms.uGridCols.value = atlasGridCols;
        matShadowDepth.uniformsNeedUpdate = true;
        if (oldTex && oldTex !== atlasTex)
            oldTex.dispose();
        if (activeDisplayEntities.length > 0)
            renderDisplayEntities3D(activeDisplayEntities);
        if (modOpen)
            searchModBlocksUi();
        syncAtlasAnimations(targetVer);
    })
        .catch(() => {
        if (seq === atlasLoadSeq) {
            pendingAtlasVersion = 0;
            pendingAtlasGridCols = 0;
        }
    });
    syncAtlasMeta(targetVer, false);
}
syncAtlasMeta(null, true);
// Real-Time 2048x2048 Directional Sun Soft Shadow Map (v0.5.0!)
const SHADOW_SIZE = 2048;
const shadowDepthTex = new THREE.DepthTexture(SHADOW_SIZE, SHADOW_SIZE);
shadowDepthTex.type = THREE.UnsignedIntType;
shadowDepthTex.minFilter = THREE.NearestFilter;
shadowDepthTex.magFilter = THREE.NearestFilter;
const shadowRT = new THREE.WebGLRenderTarget(SHADOW_SIZE, SHADOW_SIZE, {
    minFilter: THREE.NearestFilter,
    magFilter: THREE.NearestFilter,
    depthBuffer: true,
    depthTexture: shadowDepthTex,
});
const shadowCam = new THREE.OrthographicCamera(-160, 160, 160, -160, 20, 820);
const shadowMatrix = new THREE.Matrix4();
const matShadowDepth = new THREE.ShaderMaterial({
    uniforms: {
        uAtlas: { value: atlasTex },
        uGridCols: { value: atlasGridCols },
        uClipEnabled: { value: 0.0 },
        uClipMin: { value: new THREE.Vector3(-1e6, -1e6, -1e6) },
        uClipMax: { value: new THREE.Vector3(1e6, 1e6, 1e6) },
    },
    vertexShader: `
    attribute vec2 aUvQ;
    attribute vec3 aPacked;
    varying vec2 vLocalUv;
    varying vec2 vTileFlag;
    varying vec3 vWorldPos;
    void main() {
      float isHiUv = mod(floor(aPacked.z / 16.0), 2.0);
      vLocalUv = mix(aUvQ / 16.0, aUvQ / 1024.0, isHiUv);
      vTileFlag = vec2(aPacked.x, aPacked.z);
      vec4 wp = modelMatrix * vec4(position, 1.0);
      vWorldPos = wp.xyz;
      gl_Position = projectionMatrix * viewMatrix * wp;
    }
  `,
    fragmentShader: `
    uniform sampler2D uAtlas;
    uniform float uGridCols;
    uniform float uClipEnabled;
    uniform vec3 uClipMin;
    uniform vec3 uClipMax;
    varying vec2 vLocalUv;
    varying vec2 vTileFlag;
    varying vec3 vWorldPos;
    void main() {
      if (uClipEnabled > 0.5) {
        if (vWorldPos.x < uClipMin.x || vWorldPos.x > uClipMax.x ||
            vWorldPos.y < uClipMin.y || vWorldPos.y > uClipMax.y ||
            vWorldPos.z < uClipMin.z || vWorldPos.z > uClipMax.z) {
          discard;
        }
      }
      float flags = floor(vTileFlag.y + 0.5);
      float isPartial = mod(flags, 2.0);
      float isHiUv = mod(floor(flags / 16.0), 2.0);
      float noShadow = mod(floor(flags / 32.0), 2.0);
      if (noShadow > 0.5) discard;
      vec2 tiledUv = mix(fract(vLocalUv), clamp(vLocalUv, 0.0, 1.0), step(0.5, isPartial));
      vec2 insetUv = mix(0.008 + tiledUv * 0.984, 0.004 + tiledUv * 0.992, isHiUv);
      float tile = floor(vTileFlag.x + 0.5);
      float tx = mod(tile, uGridCols);
      float ty = floor(tile / uGridCols);
      vec2 atlasUv = vec2((tx + insetUv.x) / uGridCols, 1.0 - (ty + insetUv.y) / uGridCols);
      if (texture2D(uAtlas, atlasUv).a < 0.08) discard;
      gl_FragColor = vec4(1.0);
    }
  `,
    side: THREE.FrontSide,
});
let shadowsEnabled = true;
let vanillaMode = false;
const sharedUniforms = {
    uFogColor: { value: new THREE.Color(0x9ec7ef) },
    uFogDensity: { value: 0.00028 },
    uLightTint: { value: new THREE.Color(1.0, 1.0, 1.0) },
    uLightScale: { value: 1.0 },
    uSunDir: { value: new THREE.Vector3(0.35, 0.88, 0.32).normalize() },
    uTime: { value: 0.0 },
    uNearBox: { value: new THREE.Vector4(-1e9, 1e9, -1e9, 1e9) },
    uLod1Box: { value: new THREE.Vector4(-1e9, 1e9, -1e9, 1e9) },
    uShadowMap: { value: shadowDepthTex },
    uShadowMatrix: { value: shadowMatrix },
    uShadowsOn: { value: 1.0 },
    uVanillaMode: { value: 0.0 },
    uClipEnabled: { value: 0.0 },
    uClipMin: { value: new THREE.Vector3(-1e6, -1e6, -1e6) },
    uClipMax: { value: new THREE.Vector3(1e6, 1e6, 1e6) },
};
function makeChunkMaterial(transparent, lodLevel) {
    return new THREE.ShaderMaterial({
        uniforms: {
            uAtlas: { value: atlasTex },
            uGridCols: { value: atlasGridCols },
            uFogColor: sharedUniforms.uFogColor,
            uFogDensity: sharedUniforms.uFogDensity,
            uLightTint: sharedUniforms.uLightTint,
            uLightScale: sharedUniforms.uLightScale,
            uSunDir: sharedUniforms.uSunDir,
            uTime: sharedUniforms.uTime,
            uNearBox: sharedUniforms.uNearBox,
            uLod1Box: sharedUniforms.uLod1Box,
            uShadowMap: sharedUniforms.uShadowMap,
            uShadowMatrix: sharedUniforms.uShadowMatrix,
            uShadowsOn: sharedUniforms.uShadowsOn,
            uVanillaMode: sharedUniforms.uVanillaMode,
            uClipEnabled: sharedUniforms.uClipEnabled,
            uClipMin: sharedUniforms.uClipMin,
            uClipMax: sharedUniforms.uClipMax,
            uOpacity: { value: transparent ? 0.76 : 1.0 },
            uLodLevel: { value: lodLevel },
        },
        vertexShader: `
      attribute vec2 aUvQ;
      attribute vec3 aPacked;
      varying vec2 vLocalUv;
      varying vec2 vTileFlag;
      varying vec4 vMeta;
      varying vec3 vWorldPos;
      varying float vDist;
      void main() {
        // Zero-Copy GPU Vertex Unpacking (raw 16-byte Uint16 VBO decoded directly in GPU vertex shader!)
        // bit4 of aPacked.z (flags) enables 1/1024 hi-res sub-texel UV for custom 3D mod models!
        float isHiUv = mod(floor(aPacked.z / 16.0), 2.0);
        vLocalUv = mix(aUvQ / 16.0, aUvQ / 1024.0, isHiUv);
        vTileFlag = vec2(aPacked.x, aPacked.z);
        float m = aPacked.y;
        float light = mod(m, 256.0) / 200.0;
        float nrm = mod(floor(m / 256.0), 8.0);
        float isWater = mod(floor(m / 4096.0), 2.0);
        float isEmissive = mod(floor(m / 8192.0), 2.0);
        vMeta = vec4(light, nrm, isWater, isEmissive);
        vec4 worldPos = modelMatrix * vec4(position, 1.0);
        vWorldPos = worldPos.xyz;
        vec4 mvPos = viewMatrix * worldPos;
        vDist = length(mvPos.xyz);
        gl_Position = projectionMatrix * mvPos;
      }
    `,
        fragmentShader: `
      uniform sampler2D uAtlas;
      uniform float uGridCols;
      uniform vec3 uFogColor;
      uniform float uFogDensity;
      uniform vec3 uLightTint;
      uniform float uLightScale;
      uniform vec3 uSunDir;
      uniform float uTime;
      uniform vec4 uNearBox;
      uniform vec4 uLod1Box;
      uniform sampler2D uShadowMap;
      uniform mat4 uShadowMatrix;
      uniform float uShadowsOn;
      uniform float uVanillaMode;
      uniform float uClipEnabled;
      uniform vec3 uClipMin;
      uniform vec3 uClipMax;
      uniform float uOpacity;
      uniform float uLodLevel;
      varying vec2 vLocalUv;
      varying vec2 vTileFlag;
      varying vec4 vMeta;
      varying vec3 vWorldPos;
      varying float vDist;

      vec3 decodeNormal(float nid) {
        if (nid < 0.5) return vec3(0.0, 1.0, 0.0);
        if (nid < 1.5) return vec3(0.0, -1.0, 0.0);
        if (nid < 2.5) return vec3(1.0, 0.0, 0.0);
        if (nid < 3.5) return vec3(-1.0, 0.0, 0.0);
        if (nid < 4.5) return vec3(0.0, 0.0, 1.0);
        return vec3(0.0, 0.0, -1.0);
      }

      vec3 biomeTintRGB(float tid) {
        if (tid < 0.5) return vec3(1.0);
        if (tid < 1.5) return vec3(0.95, 1.06, 0.91); // meadow / plains
        if (tid < 2.5) return vec3(0.88, 1.13, 0.87); // cherry / lush jungle
        if (tid < 3.5) return vec3(0.78, 0.95, 0.92); // taiga / alpine pine
        if (tid < 4.5) return vec3(1.13, 1.03, 0.75); // desert / badlands / savanna
        if (tid < 5.5) return vec3(0.74, 0.85, 0.68); // swamp
        return vec3(0.88, 0.91, 0.91);                // pale / stony
      }

      float sampleSoftShadow(vec3 wpos, vec3 nrm) {
        if (uShadowsOn < 0.5 || uLodLevel > 0.5) return 1.0;
        vec4 sp = uShadowMatrix * vec4(wpos + nrm * 0.08, 1.0);
        vec3 proj = sp.xyz / sp.w * 0.5 + 0.5;
        if (proj.x <= 0.01 || proj.x >= 0.99 || proj.y <= 0.01 || proj.y >= 0.99 || proj.z >= 0.998 || proj.z <= 0.001) {
          return 1.0;
        }
        float bias = 0.0006;
        float tx = 1.0 / 2048.0;
        float vis = 0.0;
        vis += (proj.z - bias <= texture2D(uShadowMap, proj.xy + vec2(-tx, -tx)).r) ? 1.0 : 0.0;
        vis += (proj.z - bias <= texture2D(uShadowMap, proj.xy + vec2( tx, -tx)).r) ? 1.0 : 0.0;
        vis += (proj.z - bias <= texture2D(uShadowMap, proj.xy + vec2(-tx,  tx)).r) ? 1.0 : 0.0;
        vis += (proj.z - bias <= texture2D(uShadowMap, proj.xy + vec2( tx,  tx)).r) ? 1.0 : 0.0;
        float edge = min(min(proj.x, 1.0 - proj.x), min(proj.y, 1.0 - proj.y));
        float fade = smoothstep(0.01, 0.12, edge);
        return mix(1.0, mix(0.72, 1.0, vis * 0.25), fade);
      }

      void main() {
        // Real-time GPU 3D Section Box Clipping (X/Y/Z live interior cutaway!)
        float clipRim = 0.0;
        if (uClipEnabled > 0.5) {
          if (vWorldPos.x < uClipMin.x || vWorldPos.x > uClipMax.x ||
              vWorldPos.y < uClipMin.y || vWorldPos.y > uClipMax.y ||
              vWorldPos.z < uClipMin.z || vWorldPos.z > uClipMax.z) {
            discard;
          }
          float dRim = min(min(uClipMax.y - vWorldPos.y, uClipMax.x - vWorldPos.x), uClipMax.z - vWorldPos.z);
          clipRim = 1.0 - smoothstep(0.0, 0.14, dRim);
        }
        // Seamless zero-overlap masking: OLOD1 masks inside Near OCH2; OLOD2 masks inside both Near & OLOD1!
        if (uLodLevel > 0.5) {
          if (vWorldPos.x >= uNearBox.x && vWorldPos.x <= uNearBox.y &&
              vWorldPos.z >= uNearBox.z && vWorldPos.z <= uNearBox.w) {
            discard;
          }
        }
        if (uLodLevel > 1.5) {
          if (vWorldPos.x >= uLod1Box.x && vWorldPos.x <= uLod1Box.y &&
              vWorldPos.z >= uLod1Box.z && vWorldPos.z <= uLod1Box.w) {
            discard;
          }
        }

        // Decode bit0 = partial sub-block UV, bits1..3 = 3-bit biome tint ID, bit4 = hi-res UV, bit5 = noShadow
        float flags = floor(vTileFlag.y + 0.5);
        float isPartial = mod(flags, 2.0);
        float tintId = floor(mod(floor(flags * 0.5), 8.0) + 0.5);
        float isHiUv = mod(floor(flags / 16.0), 2.0);
        float noShadow = mod(floor(flags / 32.0), 2.0);
        vec2 tiledUv = mix(fract(vLocalUv), clamp(vLocalUv, 0.0, 1.0), step(0.5, isPartial));
        vec2 insetUv = mix(0.008 + tiledUv * 0.984, 0.004 + tiledUv * 0.992, isHiUv);
        float tile = floor(vTileFlag.x + 0.5);
        float tx = mod(tile, uGridCols);
        float ty = floor(tile / uGridCols);
        vec2 atlasUv = vec2((tx + insetUv.x) / uGridCols, 1.0 - (ty + insetUv.y) / uGridCols);

        vec4 tex = texture2D(uAtlas, atlasUv);
        if (tex.a < 0.08) discard;

        vec3 nrm = decodeNormal(vMeta.y);
        float isWater = vMeta.z;
        float isEmissive = vMeta.w;
        vec3 texRgb = tex.rgb;
        if (tintId > 0.5) {
          float chroma = max(abs(texRgb.r - texRgb.g), max(abs(texRgb.g - texRgb.b), abs(texRgb.r - texRgb.b)));
          if (chroma < 0.06) {
            texRgb *= vec3(0.55, 0.84, 0.41);
          }
        }
        vec3 baseCol = texRgb * biomeTintRGB(tintId);
        vec3 lit;
        if (uVanillaMode > 0.5) {
          // Authentic Minecraft Java Edition Vanilla Directional Face Shading:
          // +Y = 1.00, ±Z (N/S) = 0.80, ±X (E/W) = 0.60, -Y = 0.50 + crisp smooth AO (NO cast shadows / NO warm shader cast!)
          float vFace = 0.80;
          if (vMeta.y < 0.5) vFace = 1.00;
          else if (vMeta.y < 1.5) vFace = 0.50;
          else if (vMeta.y < 3.5) vFace = 0.60;
          float vAo = mix(0.60, 1.00, clamp(vMeta.x / 0.92, 0.0, 1.0));
          float vDayScale = mix(0.36, 1.00, clamp((uLightScale - 0.36) / 0.68, 0.0, 1.0));
          vec3 vSkyTint = mix(vec3(0.76, 0.82, 0.96), vec3(1.00, 1.00, 1.00), vDayScale);
          lit = mix(baseCol * vFace * vAo * vSkyTint * vDayScale, baseCol * 1.08, isEmissive);
        } else {
          float sunDot = max(dot(nrm, uSunDir), 0.0);
          float sunFactor = mix(0.88, 1.16, sunDot);
          float shadowVis = (sunDot > 0.04 && isEmissive < 0.5 && noShadow < 0.5) ? sampleSoftShadow(vWorldPos, nrm) : 1.0;
          float baseLight = max(vMeta.x * sunFactor * shadowVis, 0.26);
          if (isWater > 0.5) {
            float wave = sin(vWorldPos.x * 0.42 + uTime * 1.9) * cos(vWorldPos.z * 0.42 - uTime * 1.5);
            baseCol = mix(baseCol, uFogColor * 1.05, 0.16 + 0.06 * wave);
            baseLight += 0.05 * wave;
          }
          lit = mix(baseCol * baseLight * uLightTint * uLightScale, baseCol * 1.48, isEmissive);
        }
        if (clipRim > 0.01) {
          lit = mix(lit, vec3(0.32, 0.84, 1.0), clipRim * 0.42);
        }
        float fogF = 1.0 - exp(-pow(vDist * uFogDensity, 2.0));
        lit = mix(lit, uFogColor, clamp(fogF, 0.0, uVanillaMode > 0.5 ? 0.55 : 0.78));
        gl_FragColor = vec4(lit, tex.a * uOpacity);
        if (uVanillaMode < 0.5) {
          #include <tonemapping_fragment>
        }
        #include <colorspace_fragment>
      }
    `,
        transparent,
        depthWrite: !transparent,
        side: transparent ? THREE.DoubleSide : THREE.FrontSide,
    });
}
const matOpaque = makeChunkMaterial(false, 0.0);
const matTrans = makeChunkMaterial(true, 0.0);
const matLod1Op = makeChunkMaterial(false, 1.0);
const matLod1Tr = makeChunkMaterial(true, 1.0);
const matLod2Op = makeChunkMaterial(false, 2.0);
const matLod2Tr = makeChunkMaterial(true, 2.0);
const allMaterials = [
    matOpaque,
    matTrans,
    matLod1Op,
    matLod1Tr,
    matLod2Op,
    matLod2Tr,
];
// Continuous 24-Hour Time-of-Day + Real-Time Rotating Sun Direction!
const TIME_KEYS = [
    {
        h: 0.0,
        bg: [0.03, 0.05, 0.11],
        fog: [0.05, 0.08, 0.16],
        tint: [0.58, 0.68, 0.96],
        scale: 0.38,
        fd: 0.00038,
    },
    {
        h: 5.0,
        bg: [0.06, 0.09, 0.2],
        fog: [0.14, 0.15, 0.28],
        tint: [0.7, 0.72, 0.92],
        scale: 0.48,
        fd: 0.00035,
    },
    {
        h: 6.5,
        bg: [0.88, 0.56, 0.46],
        fog: [0.95, 0.68, 0.54],
        tint: [1.08, 0.88, 0.74],
        scale: 0.86,
        fd: 0.00032,
    },
    {
        h: 9.0,
        bg: [0.46, 0.71, 0.94],
        fog: [0.64, 0.8, 0.95],
        tint: [1.0, 0.99, 0.97],
        scale: 1.0,
        fd: 0.00026,
    },
    {
        h: 12.0,
        bg: [0.42, 0.68, 0.93],
        fog: [0.62, 0.79, 0.95],
        tint: [1.0, 1.0, 1.0],
        scale: 1.04,
        fd: 0.00024,
    },
    {
        h: 16.5,
        bg: [0.49, 0.7, 0.9],
        fog: [0.7, 0.8, 0.91],
        tint: [1.04, 0.96, 0.88],
        scale: 0.96,
        fd: 0.00028,
    },
    {
        h: 18.2,
        bg: [0.84, 0.48, 0.38],
        fog: [0.85, 0.52, 0.46],
        tint: [1.1, 0.78, 0.62],
        scale: 0.8,
        fd: 0.00034,
    },
    {
        h: 19.8,
        bg: [0.13, 0.14, 0.3],
        fog: [0.18, 0.16, 0.36],
        tint: [0.74, 0.68, 0.96],
        scale: 0.52,
        fd: 0.00038,
    },
    {
        h: 24.0,
        bg: [0.03, 0.05, 0.11],
        fog: [0.05, 0.08, 0.16],
        tint: [0.58, 0.68, 0.96],
        scale: 0.38,
        fd: 0.00038,
    },
];
function lerp(a, b, t) {
    return a + (b - a) * t;
}
function lerp3(a, b, t) {
    return [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)];
}
function applyTimeOfDay(hour) {
    const h = Math.max(0, Math.min(24, Number(hour)));
    let k0 = TIME_KEYS[0], k1 = TIME_KEYS[TIME_KEYS.length - 1];
    for (let i = 0; i < TIME_KEYS.length - 1; i++) {
        if (h >= TIME_KEYS[i].h && h <= TIME_KEYS[i + 1].h) {
            k0 = TIME_KEYS[i];
            k1 = TIME_KEYS[i + 1];
            break;
        }
    }
    const t = (h - k0.h) / Math.max(0.001, k1.h - k0.h);
    const bg = vanillaMode && h >= 7.5 && h <= 17.5
        ? [0.47, 0.655, 1.0]
        : lerp3(k0.bg, k1.bg, t);
    const fg = vanillaMode && h >= 7.5 && h <= 17.5
        ? [0.753, 0.847, 1.0]
        : lerp3(k0.fog, k1.fog, t);
    const tn = lerp3(k0.tint, k1.tint, t);
    const sc = lerp(k0.scale, k1.scale, t);
    const fd = vanillaMode ? lerp(k0.fd, k1.fd, t) * 0.55 : lerp(k0.fd, k1.fd, t);
    scene.background = new THREE.Color(bg[0], bg[1], bg[2]);
    scene.fog = new THREE.FogExp2(new THREE.Color(fg[0], fg[1], fg[2]).getHex(), fd);
    sharedUniforms.uFogColor.value.setRGB(fg[0], fg[1], fg[2]);
    sharedUniforms.uFogDensity.value = fd;
    sharedUniforms.uLightTint.value.setRGB(tn[0], tn[1], tn[2]);
    sharedUniforms.uLightScale.value = sc;
    // Smooth orbital sun/moon directional vector
    const sunAng = ((h - 6.0) / 12.0) * Math.PI;
    const sy = Math.max(0.18, Math.abs(Math.sin(sunAng)));
    sharedUniforms.uSunDir.value.set(Math.cos(sunAng), sy, 0.38).normalize();
    const hh = Math.floor(h) % 24;
    const mm = Math.floor((h - Math.floor(h)) * 60);
    requiredElement("timeLabel", "span").innerText = `${String(hh).padStart(2, "0")}:${String(mm).padStart(2, "0")}`;
    requiredElement("timeIcon", "span").innerHTML = uiIcon(h >= 5.5 && h < 8.0
        ? "sunset"
        : h >= 8.0 && h < 17.2
            ? "sun"
            : h >= 17.2 && h < 19.6
                ? "sunset"
                : "moon");
}
const timeSlider = requiredElement("timeSlider", "input");
timeSlider.addEventListener("input", () => applyTimeOfDay(timeSlider.value));
timeSlider.addEventListener("change", () => saveUserConfigPatch({ time_of_day: String(timeSlider.value) }));
applyTimeOfDay(timeSlider.value);
const gridHelper = new THREE.GridHelper(256, 16, 0x3b4859, 0x252e3a);
gridHelper.position.y = 64;
scene.add(gridHelper);
// Clean Render Groups: opaque near chunks cast shadows, transparent water/glass & far LOD stay separated!
const opaqueGroup = new THREE.Group();
const transGroup = new THREE.Group();
const lodGroup = new THREE.Group();
const pinGroup = new THREE.Group();
const ghostGroup = new THREE.Group();
const displayGroup = new THREE.Group();
const measureGroup = new THREE.Group();
const loftPreviewGroup = new THREE.Group();
const auditGroup = new THREE.Group();
scene.add(opaqueGroup);
scene.add(transGroup);
scene.add(lodGroup);
scene.add(pinGroup);
scene.add(ghostGroup);
scene.add(displayGroup);
scene.add(measureGroup);
scene.add(loftPreviewGroup);
scene.add(auditGroup);
let activeDisplayEntities = [];
const billboardNodes = [];
function eulerToQuatMcThree(yawDeg, pitchDeg, rollDeg) {
    const sy = Math.sin((yawDeg * Math.PI) / 360), cy = Math.cos((yawDeg * Math.PI) / 360);
    const sp = Math.sin((pitchDeg * Math.PI) / 360), cp = Math.cos((pitchDeg * Math.PI) / 360);
    const sr = Math.sin((rollDeg * Math.PI) / 360), cr = Math.cos((rollDeg * Math.PI) / 360);
    const qx = cy * sp * cr + sy * cp * sr;
    const qy = sy * cp * cr - cy * sp * sr;
    const qz = cy * cp * sr - sy * sp * cr;
    const qw = cy * cp * cr + sy * sp * sr;
    return new THREE.Quaternion(qx, qy, qz, qw).normalize();
}
function mcColorToCss(col) {
    const s = (col || "white").trim().toLowerCase();
    if (s.startsWith("#") && (s.length === 7 || s.length === 4))
        return s;
    const map = {
        gold: "#ffbe3d",
        yellow: "#ffff55",
        aqua: "#48e8f5",
        cyan: "#48e8f5",
        dark_aqua: "#18afb9",
        green: "#55ff55",
        dark_green: "#1eaa38",
        red: "#ff5555",
        dark_red: "#ba2424",
        light_purple: "#ff55ff",
        pink: "#f472b6",
        dark_purple: "#aa33dd",
        purple: "#a855f7",
        blue: "#60a5fa",
        dark_blue: "#3b82f6",
        gray: "#b4bcc8",
        dark_gray: "#6e7682",
        black: "#1c2028",
    };
    return map[s] || "#f8fafc";
}
function makeTextDisplayPlane(de) {
    const txt = de.text || "Text Display";
    const lines = txt.split("\n");
    const cvs = document.createElement("canvas");
    const ctx = canvas2d(cvs);
    const fontSz = 42;
    const font = `${de.bold ? "700" : "500"} ${fontSz}px -apple-system, BlinkMacSystemFont, "Segoe UI", "PingFang SC", sans-serif`;
    ctx.font = font;
    let maxW = 120;
    for (const ln of lines)
        maxW = Math.max(maxW, ctx.measureText(ln).width);
    const padX = 28, padY = 18, lineH = 54;
    cvs.width = Math.min(1024, Math.ceil(maxW + padX * 2));
    cvs.height = Math.min(512, Math.ceil(lines.length * lineH + padY * 2));
    const bgA = ((de.background >>> 24) & 0xff) / 255.0;
    const bgR = (de.background >>> 16) & 0xff;
    const bgG = (de.background >>> 8) & 0xff;
    const bgB = de.background & 0xff;
    if (bgA > 0.01) {
        ctx.fillStyle = `rgba(${bgR},${bgG},${bgB},${Math.max(0.25, bgA)})`;
        ctx.beginPath();
        ctx.roundRect(4, 4, cvs.width - 8, cvs.height - 8, 14);
        ctx.fill();
    }
    ctx.font = font;
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.shadowColor = "rgba(0,0,0,0.85)";
    ctx.shadowBlur = 6;
    ctx.fillStyle = mcColorToCss(de.text_color);
    lines.forEach((ln, i) => {
        ctx.fillText(ln, cvs.width / 2, padY + lineH * (i + 0.5));
    });
    const tex = new THREE.CanvasTexture(cvs);
    tex.colorSpace = THREE.SRGBColorSpace;
    tex.needsUpdate = true;
    const wWorld = cvs.width / 120;
    const hWorld = cvs.height / 120;
    const geo = new THREE.PlaneGeometry(wWorld, hWorld);
    const mat = new THREE.MeshBasicMaterial({
        map: tex,
        transparent: true,
        side: THREE.DoubleSide,
        depthWrite: false,
    });
    const mesh = new THREE.Mesh(geo, mat);
    mesh.renderOrder = 4;
    return mesh;
}
function makeTexturedUnitBoxGeo(tileIdx) {
    const geo = new THREE.BoxGeometry(1, 1, 1);
    geo.translate(0.5, 0.5, 0.5); // Exact Minecraft block_display [0..1]^3 pivot!
    const cols = Math.max(1, atlasGridCols);
    const tx = tileIdx % cols;
    const ty = Math.floor(tileIdx / cols);
    const u0 = (tx + 0.02) / cols;
    const u1 = (tx + 0.98) / cols;
    const v1 = 1.0 - (ty + 0.02) / cols;
    const v0 = 1.0 - (ty + 0.98) / cols;
    const uv = geo.attributes.uv;
    for (let i = 0; i < uv.count; i++) {
        const lu = uv.getX(i);
        const lv = uv.getY(i);
        uv.setXY(i, lu > 0.5 ? u1 : u0, lv > 0.5 ? v1 : v0);
    }
    uv.needsUpdate = true;
    return geo;
}
function resolveDisplayBlockTile(spec) {
    const raw = (spec || "").trim().toLowerCase();
    const baseFull = raw.split("[")[0];
    const modTile = modBlockTileMap.get(baseFull);
    if (modTile !== undefined)
        return modTile;
    const short = baseFull.startsWith("minecraft:")
        ? baseFull.slice(10)
        : baseFull;
    const entry = atlasMetaBlocks[short];
    if (entry && typeof entry.side === "number")
        return entry.side;
    return null;
}
function disposeNode(node, releaseMaps = false) {
    node.geometry?.dispose();
    if (!node.material)
        return;
    const materials = Array.isArray(node.material)
        ? node.material
        : [node.material];
    for (const material of materials) {
        if (releaseMaps &&
            material instanceof THREE.MeshBasicMaterial &&
            material.map !== atlasTex)
            material.map?.dispose();
        material.dispose();
    }
}
function clearOverlay(group, recursive = false) {
    for (const node of [...group.children]) {
        group.remove(node);
        if (recursive)
            node.traverse((child) => disposeNode(child, true));
        else
            disposeNode(node);
    }
}
// v1.0.0 Studio State (CIELAB Gradient, Display Entity Studio, Design Variants & Split Compare)
let displayOpen = false;
let variantOpen = false;
let selectedDisplayId = null;
let dePlaceMode = false;
let gradPickingStopIdx = null;
let solvedGradientData = null;
let activeVariants = [];
const linkedDecisionId = (new URLSearchParams(window.location.search).get("decision") || "").trim();
let activeDecisionState = {
    decision: null,
    previewedVariantId: null,
    minimized: false,
    submitting: false,
    submittingVariantId: null,
};
let variantCompareState = { active: false, leftId: null, rightId: null, pct: 50 };
function updateDisplayBadgeUi(cnt) {
    const b = optionalElement("displayBadge", "span");
    if (b) {
        b.innerText = String(cnt || 0);
        b.style.display = (cnt || 0) > 0 ? "flex" : "none";
    }
    const lbl = optionalElement("deCountLbl", "strong");
    if (lbl)
        lbl.innerText = String(cnt || 0);
}
function updateVariantBadgeUi(cnt) {
    const b = optionalElement("variantBadge", "span");
    if (b) {
        b.innerText = String(cnt || 0);
        b.style.display = (cnt || 0) > 0 ? "flex" : "none";
    }
}
function renderDisplayEntities3D(list) {
    activeDisplayEntities = Array.isArray(list) ? list : [];
    updateDisplayBadgeUi(activeDisplayEntities.length);
    billboardNodes.length = 0;
    clearOverlay(displayGroup, true);
    for (const de of activeDisplayEntities) {
        const pos = de.pos || [0, 65, 0];
        const tr = de.translation || [0, 0, 0];
        const sc = de.scale || [1, 1, 1];
        const root = new THREE.Group();
        root.userData.displayId = de.id;
        root.position.set(pos[0] + tr[0], pos[1] + tr[1], pos[2] + tr[2]);
        if (de.kind === "text_display") {
            const plane = makeTextDisplayPlane(de);
            plane.scale.set(sc[0], sc[1], sc[2]);
            if (de.billboard && de.billboard !== "fixed") {
                billboardNodes.push({ node: root, mode: de.billboard });
            }
            else {
                root.quaternion.copy(eulerToQuatMcThree(de.yaw || 0, de.pitch || 0, de.roll || 0));
            }
            root.add(plane);
        }
        else if (de.kind === "item_display") {
            const colHex = typeof de.glow_color === "number" ? de.glow_color : 0xffe066;
            const gem = new THREE.Mesh(new THREE.OctahedronGeometry(0.45, 0), new THREE.MeshBasicMaterial({
                color: colHex,
                transparent: true,
                opacity: 0.92,
            }));
            const ring = new THREE.Mesh(new THREE.TorusGeometry(0.62, 0.04, 8, 24), new THREE.MeshBasicMaterial({
                color: colHex,
                transparent: true,
                opacity: 0.55,
            }));
            gem.scale.set(sc[0], sc[1], sc[2]);
            ring.scale.set(sc[0], sc[1], sc[2]);
            root.quaternion.copy(eulerToQuatMcThree(de.yaw || 0, de.pitch || 0, de.roll || 0));
            root.add(gem);
            root.add(ring);
            if (de.billboard && de.billboard !== "fixed") {
                billboardNodes.push({ node: root, mode: de.billboard });
            }
        }
        else {
            // block_display: authentic MC T * R * S transform on [0..1]^3 textured block!
            const tileIdx = resolveDisplayBlockTile(de.block_spec);
            let mesh;
            if (tileIdx !== null) {
                const geo = makeTexturedUnitBoxGeo(tileIdx);
                const mat = new THREE.MeshBasicMaterial({
                    map: atlasTex,
                    transparent: true,
                    alphaTest: 0.08,
                });
                mesh = new THREE.Mesh(geo, mat);
            }
            else {
                const geo = new THREE.BoxGeometry(1, 1, 1);
                geo.translate(0.5, 0.5, 0.5);
                mesh = new THREE.Mesh(geo, new THREE.MeshBasicMaterial({ color: 0xeab308 }));
            }
            const scaleWrap = new THREE.Group();
            scaleWrap.scale.set(sc[0], sc[1], sc[2]);
            scaleWrap.add(mesh);
            root.quaternion.copy(eulerToQuatMcThree(de.yaw || 0, de.pitch || 0, de.roll || 0));
            root.add(scaleWrap);
        }
        // Tag all child meshes for instant 3D click selection + glowing highlight box on active selection!
        root.traverse((obj) => {
            obj.userData.displayId = de.id;
        });
        if (selectedDisplayId && de.id === selectedDisplayId) {
            const boxG = new THREE.BoxGeometry(Math.max(0.25, sc[0]) + 0.08, Math.max(0.25, sc[1]) + 0.08, Math.max(0.25, sc[2]) + 0.08);
            if (de.kind === "block_display")
                boxG.translate(sc[0] * 0.5, sc[1] * 0.5, sc[2] * 0.5);
            const wire = new THREE.LineSegments(new THREE.EdgesGeometry(boxG), new THREE.LineBasicMaterial({
                color: 0x38bdf8,
                transparent: true,
                opacity: 0.96,
            }));
            boxG.dispose();
            root.add(wire);
        }
        displayGroup.add(root);
    }
    renderDisplayStudioUi();
}
function clearGhostPreview() {
    clearOverlay(ghostGroup);
}
function showGhostBox(minX, minY, minZ, maxX, maxY, maxZ, hexColor = 0x38bdf8) {
    clearGhostPreview();
    const w = Math.max(1, maxX - minX + 1);
    const h = Math.max(1, maxY - minY + 1);
    const d = Math.max(1, maxZ - minZ + 1);
    const cx = (minX + maxX + 1) * 0.5;
    const cy = (minY + maxY + 1) * 0.5;
    const cz = (minZ + maxZ + 1) * 0.5;
    const boxGeo = new THREE.BoxGeometry(w, h, d);
    const fillMat = new THREE.MeshBasicMaterial({
        color: hexColor,
        transparent: true,
        opacity: 0.14,
        depthWrite: false,
        side: THREE.DoubleSide,
    });
    const fillMesh = new THREE.Mesh(boxGeo, fillMat);
    fillMesh.position.set(cx, cy, cz);
    ghostGroup.add(fillMesh);
    const edgeGeo = new THREE.EdgesGeometry(boxGeo);
    const wire = new THREE.LineSegments(edgeGeo, new THREE.LineBasicMaterial({
        color: hexColor,
        transparent: true,
        opacity: 0.95,
    }));
    wire.position.set(cx, cy, cz);
    ghostGroup.add(wire);
}
// Multi-Agent 3D Region Lock Wireframes Container
const regionGroup = new THREE.Group();
scene.add(regionGroup);
let activeRegions = [];
let activeAnnotations = [];
let pinMode = false;
let pickedPtA = null;
let pickedPtB = null;
let waitingBoxB = false;
function toggleShadows() {
    if (vanillaMode) {
        showToast("原版着色器模式下不投射光影阴影；点击「原版」切回光影模式即可开启软阴影", 2400);
        return;
    }
    shadowsEnabled = !shadowsEnabled;
    sharedUniforms.uShadowsOn.value = shadowsEnabled ? 1.0 : 0.0;
    const button = requiredElement("btnShadow", "button");
    button.classList.toggle("active", shadowsEnabled);
    button.setAttribute("aria-pressed", String(shadowsEnabled));
    showToast(shadowsEnabled ? "已开启实时太阳软阴影" : "已关闭实时阴影", 1600);
}
function toggleVanillaMode(force) {
    vanillaMode = typeof force === "boolean" ? force : !vanillaMode;
    sharedUniforms.uVanillaMode.value = vanillaMode ? 1.0 : 0.0;
    sharedUniforms.uShadowsOn.value = !vanillaMode && shadowsEnabled ? 1.0 : 0.0;
    const btn = optionalElement("btnVanilla", "button");
    if (btn) {
        btn.classList.toggle("active", vanillaMode);
        btn.setAttribute("aria-pressed", String(vanillaMode));
    }
    const shadow = requiredElement("btnShadow", "button");
    shadow.disabled = vanillaMode;
    shadow.setAttribute("aria-pressed", String(!vanillaMode && shadowsEnabled));
    shadow.classList.toggle("active", !vanillaMode && shadowsEnabled);
    applyTimeOfDay(timeSlider.value);
    if (!_hydratingUserConfig) {
        saveUserConfigPatch({
            render_quality: vanillaMode ? "vanilla" : "cinematic",
        });
    }
    showToast(vanillaMode
        ? "已切换至 Minecraft 原版着色器（+Y=1.0 / ±Z=0.8 / ±X=0.6 / -Y=0.5 · 平滑 AO · 无光影偏色）"
        : "已切回实时光影渲染模式", 2400);
}
function togglePinMode(force) {
    pinMode = typeof force === "boolean" ? force : !pinMode;
    if (pinMode)
        closeAllStudioPanels("pin");
    requiredElement("btnPin", "button").classList.toggle("active", pinMode);
    requiredElement("pinCard", "aside").classList.toggle("open", pinMode);
    if (pinMode) {
        renderPinList();
        showToast("标点模式已开启：点击任意 3D 方块即可取坐标并给 AI 留言", 2400);
    }
}
function renderAnnotations3D(anns) {
    activeAnnotations = anns || [];
    clearOverlay(pinGroup);
    for (const a of activeAnnotations) {
        if (a.resolved)
            continue;
        const col = new THREE.Color(a.x1 != null ? "#fbbf24" : "#38bdf8");
        // Glowing vertical marker pillar + diamond pin head
        const beamGeo = new THREE.CylinderGeometry(0.14, 0.14, 18, 6);
        const beam = new THREE.Mesh(beamGeo, new THREE.MeshBasicMaterial({
            color: col,
            transparent: true,
            opacity: 0.85,
        }));
        beam.position.set(a.x + 0.5, a.y + 10, a.z + 0.5);
        pinGroup.add(beam);
        const headGeo = new THREE.OctahedronGeometry(1.15, 0);
        const head = new THREE.Mesh(headGeo, new THREE.MeshBasicMaterial({ color: col }));
        head.position.set(a.x + 0.5, a.y + 19.5, a.z + 0.5);
        pinGroup.add(head);
        if (a.x1 != null && a.y1 != null && a.z1 != null) {
            const w = Math.abs(a.x1 - a.x) + 1;
            const h = Math.abs(a.y1 - a.y) + 1;
            const d = Math.abs(a.z1 - a.z) + 1;
            const box = new THREE.BoxGeometry(w, h, d);
            const edges = new THREE.EdgesGeometry(box);
            box.dispose();
            const wire = new THREE.LineSegments(edges, new THREE.LineBasicMaterial({
                color: col,
                transparent: true,
                opacity: 0.9,
            }));
            wire.position.set((a.x + a.x1 + 1) * 0.5, (a.y + a.y1 + 1) * 0.5, (a.z + a.z1 + 1) * 0.5);
            pinGroup.add(wire);
        }
    }
    renderPinList();
}
function renderPinList() {
    const box = optionalElement("pinList", "div");
    if (!box)
        return;
    box.innerHTML = "";
    for (const a of activeAnnotations) {
        const row = document.createElement("div");
        row.className = `pin-item${a.resolved ? " done" : ""}`;
        row.onclick = () => {
            controls.target.set(a.x + 0.5, a.y + 1, a.z + 0.5);
            camera.position.set(a.x + 28, a.y + 24, a.z + 28);
            controls.update();
            sendCamPos(true);
        };
        const coordStr = a.x1 != null
            ? `[${a.x},${a.y},${a.z}]→[${a.x1},${a.y1},${a.z1}]`
            : `(${a.x}, ${a.y}, ${a.z})`;
        row.innerHTML = `
      <div style="min-width:0;flex:1;">
        <div class="pin-item-meta">${escHtml(coordStr)}</div>
        <div style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">${escHtml(a.note || "（无留言）")}</div>
      </div>
      <button class="icon-btn mini-btn del" data-click="deletePin" data-click-args="${escAttrJson([a.id])}" data-stop="1" title="删除图钉" aria-label="删除图钉">${uiIcon("trash")}</button>
    `;
        box.appendChild(row);
    }
}
function togglePinBoxCorner() {
    waitingBoxB = !waitingBoxB;
    requiredElement("pinBoxTxt", "span").innerText = waitingBoxB
        ? "请点击终点 B 方块..."
        : pickedPtB
            ? `终点 B: (${pickedPtB.join(",")})`
            : "单点模式";
}
async function copyPickedCoords() {
    if (!pickedPtA)
        return;
    const txt = pickedPtB
        ? `[${Math.min(pickedPtA[0], pickedPtB[0])}, ${Math.min(pickedPtA[1], pickedPtB[1])}, ${Math.min(pickedPtA[2], pickedPtB[2])}, ${Math.max(pickedPtA[0], pickedPtB[0])}, ${Math.max(pickedPtA[1], pickedPtB[1])}, ${Math.max(pickedPtA[2], pickedPtB[2])}]`
        : `(${pickedPtA[0]}, ${pickedPtA[1]}, ${pickedPtA[2]})`;
    try {
        await navigator.clipboard.writeText(txt);
    }
    catch (_) { }
    showToast("已复制坐标: " + txt, 2000);
}
async function savePickedPin() {
    if (!pickedPtA) {
        showToast("请先在 3D 场景中点击一个方块", 2000);
        return;
    }
    const noteInp = requiredElement("pinNoteInput", "input");
    const note = (noteInp.value || "").trim();
    const payload = {
        world_id: viewingWorldId,
        x: pickedPtA[0],
        y: pickedPtA[1],
        z: pickedPtA[2],
        note,
        ...(pickedPtB && { x1: pickedPtB[0], y1: pickedPtB[1], z1: pickedPtB[2] }),
        camera_pos: [
            Math.round(camera.position.x),
            Math.round(camera.position.y),
            Math.round(camera.position.z),
        ],
    };
    const res = await fetch("/api/annotations", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload),
    });
    const data = await res.json();
    if (data.ok) {
        noteInp.value = "";
        pickedPtB = null;
        waitingBoxB = false;
        requiredElement("pinBoxTxt", "span").innerText = "单点模式";
        renderAnnotations3D(data.annotations);
        showToast("已保存 3D 图钉，可直接让 AI 按标点修改！", 2600);
    }
}
async function deletePin(id) {
    const qs = viewingWorldId
        ? `?world=${encodeURIComponent(viewingWorldId)}`
        : "";
    const res = await fetch(`/api/annotations/${encodeURIComponent(id)}${qs}`, {
        method: "DELETE",
    });
    const data = await res.json();
    if (data.ok)
        renderAnnotations3D(data.annotations);
}
async function clearAllPins() {
    const qs = viewingWorldId
        ? `?world=${encodeURIComponent(viewingWorldId)}`
        : "";
    await fetch(`/api/annotations/clear${qs}`, { method: "POST" });
    renderAnnotations3D([]);
    showToast("已清空所有 3D 图钉", 1600);
}
// 3D Voxel Picking on Click (in Pin Mode, Asset Placement Mode, or Alt+Click anytime!)
const raycaster = new THREE.Raycaster();
const ptrNdc = new THREE.Vector2();
let downXY = [0, 0];
let libOpen = false;
let libAssetsList = [];
let libSearchTimer;
let libPlaceAsset = null;
let libPlaceRotDeg = 0;
let libPlaceMirrorX = false;
let libHoverPt = null;
function raycastSceneVoxel(clientX, clientY, outward = false) {
    const rect = canvas.getBoundingClientRect();
    ptrNdc.x = ((clientX - rect.left) / rect.width) * 2 - 1;
    ptrNdc.y = -((clientY - rect.top) / rect.height) * 2 + 1;
    raycaster.setFromCamera(ptrNdc, camera);
    const hits = raycaster.intersectObjects([...opaqueGroup.children, ...transGroup.children], false);
    if (!hits.length)
        return null;
    const h = hits[0];
    const nrm = h.face
        ? h.face.normal.clone().transformDirection(h.object.matrixWorld)
        : new THREE.Vector3(0, 1, 0);
    const v = h.point.clone().addScaledVector(nrm, outward ? 0.5 : -0.08);
    return [Math.floor(v.x), Math.floor(v.y), Math.floor(v.z)];
}
function updateLibGhostPreview() {
    if (!libPlaceAsset || !libHoverPt)
        return;
    const [sw, sh, sd] = libPlaceAsset.size || [1, 1, 1];
    const [ax, ay, az] = libPlaceAsset.anchor || [
        Math.floor(sw / 2),
        0,
        Math.floor(sd / 2),
    ];
    const turns = (((libPlaceRotDeg / 90) % 4) + 4) % 4;
    const rw = turns % 2 === 1 ? sd : sw;
    const rd = turns % 2 === 1 ? sw : sd;
    const mx = libPlaceMirrorX ? sw - 1 - ax : ax;
    let fx = mx, fz = az;
    if (turns === 1) {
        fx = sd - 1 - az;
        fz = mx;
    }
    else if (turns === 2) {
        fx = sw - 1 - mx;
        fz = sd - 1 - az;
    }
    else if (turns === 3) {
        fx = az;
        fz = sw - 1 - mx;
    }
    const ox = libHoverPt[0] - fx;
    const oy = libHoverPt[1] - ay;
    const oz = libHoverPt[2] - fz;
    showGhostBox(ox, oy, oz, ox + rw - 1, oy + sh - 1, oz + rd - 1, 0x34d399);
}
canvas.addEventListener("pointermove", (e) => {
    if (libPlaceAsset) {
        const pt = raycastSceneVoxel(e.clientX, e.clientY, true);
        if (pt) {
            libHoverPt = pt;
            updateLibGhostPreview();
        }
        return;
    }
    if (archPickingCenter || measureMode) {
        const pt = raycastSceneVoxel(e.clientX, e.clientY, false);
        if (pt)
            showGhostBox(pt[0], pt[1], pt[2], pt[0], pt[1], pt[2], measureMode ? 0x38bdf8 : 0xc084fc);
        return;
    }
    if (brushMode) {
        const isDbg = brushPanelTab === "debug";
        const isLoftPt = brushPanelTab === "loft" && loftPickingPts;
        const outward = !isDbg &&
            !isLoftPt &&
            !brushPickingSym &&
            !brushPickingSel &&
            brushTool === "place" &&
            !e.altKey;
        const pt = raycastSceneVoxel(e.clientX, e.clientY, outward);
        const coordEl = optionalElement("brushHoverCoord", "span");
        if (pt) {
            brushHoverPt = pt;
            if (coordEl)
                coordEl.innerText = `(${pt[0]}, ${pt[1]}, ${pt[2]})`;
            const rad = !isDbg &&
                !isLoftPt &&
                !brushPickingSym &&
                !brushPickingSel &&
                (brushTool === "sphere" ||
                    brushTool === "cube" ||
                    brushTool === "paint" ||
                    brushTool === "overgrowth")
                ? Number(optionalElement("brushRadSlider", "input")?.value || 2)
                : 0;
            const col = isDbg
                ? 0x38bdf8
                : isLoftPt
                    ? 0x22d3ee
                    : brushPickingSym
                        ? 0xc084fc
                        : brushPickingSel
                            ? 0x34d399
                            : brushTool === "break"
                                ? 0xf43f5e
                                : brushTool === "replace_connected"
                                    ? 0xa855f7
                                    : brushTool === "paint"
                                        ? 0xf59e0b
                                        : brushTool === "overgrowth"
                                            ? 0x22c55e
                                            : brushTool === "eyedropper" || e.altKey
                                                ? 0xfbbf24
                                                : 0x38bdf8;
            if (!brushSelA ||
                !brushSelB ||
                (brushPanelTab !== "select" && brushPanelTab !== "loft")) {
                showGhostBox(pt[0] - rad, pt[1] - rad, pt[2] - rad, pt[0] + rad, pt[1] + rad, pt[2] + rad, col);
            }
        }
        else {
            brushHoverPt = null;
            if (coordEl)
                coordEl.innerText = "悬停 3D";
            if (!brushSelA || !brushSelB)
                clearGhostPreview();
        }
    }
});
canvas.addEventListener("pointerdown", (e) => {
    downXY = [e.clientX, e.clientY];
    camDragPrev = [e.clientX, e.clientY];
    if (e.button === 0)
        camDragMode = "look";
    else if (e.button === 1 || e.button === 2)
        camDragMode = "pan";
});
window.addEventListener("pointerup", () => {
    camDragMode = null;
});
canvas.addEventListener("pointerup", async (e) => {
    if (e.button !== 0)
        return;
    if (Math.hypot(e.clientX - downXY[0], e.clientY - downXY[1]) > 5)
        return;
    if (gradPickingStopIdx !== null) {
        const pt = raycastSceneVoxel(e.clientX, e.clientY, false);
        if (pt) {
            await finishGradEyedropper(pt);
        }
        return;
    }
    if (displayOpen) {
        if (dePlaceMode) {
            const pt = raycastSceneVoxel(e.clientX, e.clientY, true);
            if (pt) {
                await spawnDisplayAtPos([pt[0] + 0.5, pt[1] + 0.5, pt[2] + 0.5]);
            }
            return;
        }
        const hitId = raycastDisplayEntityId(e.clientX, e.clientY);
        if (hitId) {
            selectDisplayEntity(hitId);
            return;
        }
    }
    if (archPickingCenter) {
        const pt = raycastSceneVoxel(e.clientX, e.clientY, false);
        if (pt) {
            requiredElement("archCx", "input").value = String(pt[0]);
            requiredElement("archY", "input").value = String(pt[1] + 1);
            requiredElement("archCz", "input").value = String(pt[2]);
            archPickingCenter = false;
            optionalElement("btnArchPickPt", "button")?.classList.remove("active");
            clearGhostPreview();
            showToast(`建筑中心已设为 (${pt[0]}, ${pt[1] + 1}, ${pt[2]})`, 2000);
        }
        return;
    }
    if (measureMode) {
        const pt = raycastSceneVoxel(e.clientX, e.clientY, false);
        if (pt)
            handleMeasureClick(pt);
        return;
    }
    if (libPlaceAsset) {
        const pt = raycastSceneVoxel(e.clientX, e.clientY, true) || libHoverPt;
        if (!pt)
            return;
        const qs = viewingWorldId
            ? `?world=${encodeURIComponent(viewingWorldId)}`
            : "";
        try {
            const res = await fetch(`/api/library/paste${qs}`, {
                method: "POST",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify({
                    id: libPlaceAsset.id,
                    x: pt[0],
                    y: pt[1],
                    z: pt[2],
                    rotate_y: libPlaceRotDeg,
                    mirror_x: libPlaceMirrorX,
                    use_anchor: true,
                }),
            });
            const data = await parseJsonSafe(res);
            if (res.ok && data.asset_id) {
                showToast(`已放置「${libPlaceAsset.name}」@ (${pt[0]}, ${pt[1]}, ${pt[2]}) · Ctrl+Z 可撤销`, 2200);
            }
            else {
                showToast(data.error || "放置资产失败", 2600);
            }
        }
        catch (err) {
            showToast(await diagnoseFetchError(err, "放置资产失败"), 3000);
        }
        return;
    }
    if (brushMode) {
        const isPickSym = brushPickingSym;
        const isPickSel = !!brushPickingSel;
        const isDbg = !isPickSym && !isPickSel && brushPanelTab === "debug";
        const isLoftPt = !isPickSym && !isPickSel && brushPanelTab === "loft" && loftPickingPts;
        const isPick = !isPickSym &&
            !isPickSel &&
            !isDbg &&
            !isLoftPt &&
            (e.altKey || brushTool === "eyedropper");
        const outward = !isPickSym &&
            !isPickSel &&
            !isDbg &&
            !isLoftPt &&
            !isPick &&
            brushTool === "place";
        const pt = raycastSceneVoxel(e.clientX, e.clientY, outward);
        if (!pt)
            return;
        if (isPickSym) {
            brushSymOrigin = [pt[0], pt[2]];
            brushPickingSym = false;
            optionalElement("btnPickSym", "button")?.classList.remove("active");
            updateSymmetryGuide();
            showToast(`对称中心已设为 XZ (${pt[0]}, ${pt[2]})`, 2000);
        }
        else if (isPickSel) {
            if (brushPickingSel === "A") {
                brushSelA = pt;
                brushPickingSel = "B";
                showToast(`选区点 A = (${pt.join(", ")})，请再点击对角点 B`, 2200);
            }
            else {
                brushSelB = pt;
                brushPickingSel = null;
                showToast(`选区已框定！可用于移动阵列或曲线截面放样`, 2200);
            }
            refreshBrushSelPreview();
        }
        else if (isDbg) {
            await handleDebugStickClick(pt, e.shiftKey);
        }
        else if (isLoftPt) {
            addLoftControlPoint(pt);
        }
        else if (isPick) {
            await pickBlockEyedropper(pt);
        }
        else {
            await applyBrushStroke(pt);
        }
        return;
    }
    if (!pinMode && !e.altKey)
        return;
    const pt = raycastSceneVoxel(e.clientX, e.clientY, false);
    if (!pt)
        return;
    if (!pinMode)
        togglePinMode(true);
    if (waitingBoxB && pickedPtA) {
        pickedPtB = pt;
        waitingBoxB = false;
        const x0 = Math.min(pickedPtA[0], pickedPtB[0]), x1 = Math.max(pickedPtA[0], pickedPtB[0]);
        const y0 = Math.min(pickedPtA[1], pickedPtB[1]), y1 = Math.max(pickedPtA[1], pickedPtB[1]);
        const z0 = Math.min(pickedPtA[2], pickedPtB[2]), z1 = Math.max(pickedPtA[2], pickedPtB[2]);
        requiredElement("pinBoxTxt", "span").innerText = `框选 ${x1 - x0 + 1}×${y1 - y0 + 1}×${z1 - z0 + 1}`;
        requiredElement("pinCropRow", "div").style.display = "flex";
        showGhostBox(x0, y0, z0, x1, y1, z1, 0x34d399);
    }
    else {
        pickedPtA = pt;
        requiredElement("pinCoordTxt", "span").innerText = `(${pt[0]}, ${pt[1]}, ${pt[2]})`;
        if (pickedPtB) {
            const x0 = Math.min(pickedPtA[0], pickedPtB[0]), x1 = Math.max(pickedPtA[0], pickedPtB[0]);
            const y0 = Math.min(pickedPtA[1], pickedPtB[1]), y1 = Math.max(pickedPtA[1], pickedPtB[1]);
            const z0 = Math.min(pickedPtA[2], pickedPtB[2]), z1 = Math.max(pickedPtA[2], pickedPtB[2]);
            requiredElement("pinBoxTxt", "span").innerText = `框选 ${x1 - x0 + 1}×${y1 - y0 + 1}×${z1 - z0 + 1}`;
            showGhostBox(x0, y0, z0, x1, y1, z1, 0x34d399);
        }
    }
    showToast(`已拾取方块 (${pt[0]}, ${pt[1]}, ${pt[2]})`, 1600);
});
function clearPinSelectionBox() {
    pickedPtB = null;
    waitingBoxB = false;
    requiredElement("pinBoxTxt", "span").innerText = "单点模式";
    requiredElement("pinCropRow", "div").style.display = "none";
    clearGhostPreview();
}
async function exportSelectedBox(fmt) {
    if (!pickedPtA || !pickedPtB) {
        showToast("请先用 标点 模式框选起点 A 和终点 B", 2200);
        return;
    }
    const bounds = boxFromCorners(pickedPtA, pickedPtB);
    await exportSchematicFormat(fmt, bounds);
}
function renderRegions3D(locks) {
    activeRegions = locks || [];
    clearOverlay(regionGroup);
    for (const r of activeRegions) {
        const w = Math.max(2, r.max_x - r.min_x + 1);
        const d = Math.max(2, r.max_z - r.min_z + 1);
        const h = 140;
        const box = new THREE.BoxGeometry(w, h, d);
        const edges = new THREE.EdgesGeometry(box);
        box.dispose();
        const col = new THREE.Color(r.color || "#38bdf8");
        const line = new THREE.LineSegments(edges, new THREE.LineBasicMaterial({
            color: col,
            transparent: true,
            opacity: 0.72,
        }));
        line.position.set((r.min_x + r.max_x + 1) * 0.5, 64 + h * 0.5 - 12, (r.min_z + r.max_z + 1) * 0.5);
        regionGroup.add(line);
    }
    drawMinimapOverlay();
}
// Live Chunk & Far-LOD Registries
const chunkMeshes = new Map();
const lodMeshes = new Map();
let workflows = [];
let viewingWorldId = null;
let serverPort = Number(location.port) || 7860;
let hasFittedOnce = false;
let ws = null;
let reconnectTimer;
let minimapBounds = [-128, 128, -128, 128];
let minimapObjectUrl;
let minimapOpen = false;
let lastSentCam = { x: 1e9, z: 1e9 };
function disposeEntry(map, key) {
    const entry = map.get(key);
    if (!entry)
        return;
    if (entry.op) {
        if (entry.op.parent)
            entry.op.parent.remove(entry.op);
        entry.op.geometry.dispose();
    }
    if (entry.tr) {
        if (entry.tr.parent)
            entry.tr.parent.remove(entry.tr);
        entry.tr.geometry.dispose();
    }
    map.delete(key);
}
function clearAllChunks() {
    // Meshes awaiting upload belong to the old stream too.
    pendingBinaryMeshes.clear();
    for (const k of Array.from(chunkMeshes.keys()))
        disposeEntry(chunkMeshes, k);
    for (const k of Array.from(lodMeshes.keys()))
        disposeEntry(lodMeshes, k);
    hasFittedOnce = false;
    lastSentCam = { x: 1e9, z: 1e9 };
}
// Zero-Copy Interleaved Uint16 VBO upload (ZERO JS per-vertex CPU loop, 2.75x lower GPU VRAM!)
function buildGeomFromPacked16(u16, u16Off, vertCount) {
    if (vertCount === 0)
        return null;
    const slice = u16.slice(u16Off, u16Off + vertCount * 8);
    const ib = new THREE.InterleavedBuffer(slice, 8);
    const geo = new THREE.BufferGeometry();
    geo.setAttribute("position", new THREE.InterleavedBufferAttribute(ib, 3, 0, false));
    geo.setAttribute("aUvQ", new THREE.InterleavedBufferAttribute(ib, 2, 3, false));
    geo.setAttribute("aPacked", new THREE.InterleavedBufferAttribute(ib, 3, 5, false));
    geo.computeBoundingSphere();
    return geo;
}
// 60fps Incremental Dirty-Chunk Upload Queue: coalesces duplicate chunk meshes within each frame
// and budgets WebGL2 buffer uploads to <=8ms per animation frame to prevent frame drops during bursts!
const pendingBinaryMeshes = new Map();
function enqueueBinaryMesh(buf) {
    if (!buf || buf.byteLength < 24)
        return;
    const dv = new DataView(buf);
    const m0 = dv.getUint8(0), m1 = dv.getUint8(1), m2 = dv.getUint8(2), m3 = dv.getUint8(3);
    let key;
    if (m0 === 79 && m1 === 67 && m2 === 72 && m3 === 50) {
        key = `C:${dv.getInt32(4, true)},${dv.getInt32(8, true)}`;
    }
    else if (m0 === 79 &&
        m1 === 76 &&
        m2 === 79 &&
        m3 === 68 &&
        buf.byteLength >= 28) {
        key = `L${dv.getUint32(12, true)}:${dv.getInt32(4, true)},${dv.getInt32(8, true)}`;
    }
    else {
        applyBinaryMesh(buf);
        return;
    }
    // Overwrite any stale un-uploaded mesh for the same chunk so only the latest version uploads!
    if (pendingBinaryMeshes.has(key))
        pendingBinaryMeshes.delete(key);
    pendingBinaryMeshes.set(key, buf);
}
function flushPendingBinaryMeshes(budgetMs = 8.0) {
    if (pendingBinaryMeshes.size === 0)
        return;
    const t0 = performance.now();
    for (const [key, buf] of pendingBinaryMeshes) {
        pendingBinaryMeshes.delete(key);
        applyBinaryMesh(buf);
        if (performance.now() - t0 >= budgetMs)
            break;
    }
}
function applyBinaryMesh(buf) {
    const dv = new DataView(buf);
    if (buf.byteLength < 24)
        return;
    const m0 = dv.getUint8(0), m1 = dv.getUint8(1), m2 = dv.getUint8(2), m3 = dv.getUint8(3);
    // Near Greedy Chunk: "OCH2" (79, 67, 72, 50)
    if (m0 === 79 && m1 === 67 && m2 === 72 && m3 === 50) {
        const cx = dv.getInt32(4, true);
        const cz = dv.getInt32(8, true);
        const yOrigin = dv.getInt32(12, true);
        const opVerts = dv.getUint32(16, true);
        const trVerts = dv.getUint32(20, true);
        const key = `${cx},${cz}`;
        disposeEntry(chunkMeshes, key);
        if (opVerts === 0 && trVerts === 0)
            return;
        const u16 = new Uint16Array(buf, 24);
        const entry = { op: null, tr: null };
        const geoOp = buildGeomFromPacked16(u16, 0, opVerts);
        if (geoOp) {
            entry.op = new THREE.Mesh(geoOp, matOpaque);
            entry.op.position.set(cx * 16 - 2, yOrigin, cz * 16 - 2);
            entry.op.scale.set(1 / 32, 1 / 32, 1 / 32);
            entry.op.frustumCulled = true;
            opaqueGroup.add(entry.op);
        }
        const geoTr = buildGeomFromPacked16(u16, opVerts * 8, trVerts);
        if (geoTr) {
            entry.tr = new THREE.Mesh(geoTr, matTrans);
            entry.tr.position.set(cx * 16 - 2, yOrigin, cz * 16 - 2);
            entry.tr.scale.set(1 / 32, 1 / 32, 1 / 32);
            entry.tr.renderOrder = 2;
            transGroup.add(entry.tr);
        }
        chunkMeshes.set(key, entry);
        requiredElement("emptyHint", "div").classList.add("hidden");
        gridHelper.visible = false;
        return;
    }
    // Far-Field LOD Super-Chunk: "OLOD" (79, 76, 79, 68)
    if (m0 === 79 &&
        m1 === 76 &&
        m2 === 79 &&
        m3 === 68 &&
        buf.byteLength >= 28) {
        const sx = dv.getInt32(4, true);
        const sz = dv.getInt32(8, true);
        const level = dv.getUint32(12, true);
        const yOrigin = dv.getInt32(16, true);
        const opVerts = dv.getUint32(20, true);
        const trVerts = dv.getUint32(24, true);
        const key = `L${level}:${sx},${sz}`;
        disposeEntry(lodMeshes, key);
        if (opVerts === 0 && trVerts === 0)
            return;
        const chunksPerSide = level <= 1 ? 4 : 8;
        const xzDiv = level <= 1 ? 4.0 : 2.0;
        const u16 = new Uint16Array(buf, 28);
        const entry = { op: null, tr: null };
        const geoOp = buildGeomFromPacked16(u16, 0, opVerts);
        if (geoOp) {
            entry.op = new THREE.Mesh(geoOp, level <= 1 ? matLod1Op : matLod2Op);
            entry.op.position.set(sx * chunksPerSide * 16, yOrigin, sz * chunksPerSide * 16);
            entry.op.scale.set(1 / xzDiv, 1 / 16, 1 / xzDiv);
            entry.op.frustumCulled = true;
            lodGroup.add(entry.op);
        }
        const geoTr = buildGeomFromPacked16(u16, opVerts * 8, trVerts);
        if (geoTr) {
            entry.tr = new THREE.Mesh(geoTr, level <= 1 ? matLod1Tr : matLod2Tr);
            entry.tr.position.set(sx * chunksPerSide * 16, yOrigin, sz * chunksPerSide * 16);
            entry.tr.scale.set(1 / xzDiv, 1 / 16, 1 / xzDiv);
            entry.tr.renderOrder = 1;
            lodGroup.add(entry.tr);
        }
        lodMeshes.set(key, entry);
        requiredElement("emptyHint", "div").classList.add("hidden");
        gridHelper.visible = false;
    }
}
function updateGpuBadge(gpu) {
    const el = optionalElement("gpuBadge", "div");
    if (!el || !gpu)
        return;
    if (gpu.enabled) {
        el.classList.remove("cpu");
        el.innerText = `GPU 加速: ${gpu.adapter_name} (${gpu.backend})`;
        el.title = `已将光线追踪、地形噪声与小地图计算卸载至硬件 GPU`;
    }
    else {
        el.classList.add("cpu");
        el.innerText = `CPU 多线程模式 (未检测到可用独立/核显)`;
    }
}
let toastTimer;
function toastHost() {
    return document.activeElement?.closest("dialog[open]") ?? document.body;
}
function showToast(msg, ms = 2400) {
    const el = requiredElement("toast", "div");
    const host = toastHost();
    // A live region outside a native modal is inert while the modal has focus.
    if (el.parentElement !== host)
        host.append(el);
    el.innerText = msg;
    el.classList.add("show");
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => el.classList.remove("show"), ms);
}
function autoFrame(bounds) {
    if (!bounds)
        return;
    const cx = (bounds.min_x + bounds.max_x) * 0.5;
    const cy = (bounds.min_y + bounds.max_y) * 0.45;
    const cz = (bounds.min_z + bounds.max_z) * 0.5;
    const span = Math.min(3600, Math.max(bounds.max_x - bounds.min_x, bounds.max_z - bounds.min_z, bounds.max_y - bounds.min_y, 64));
    controls.target.set(cx, cy, cz);
    camera.position.set(cx + span * 0.55, cy + span * 0.45, cz + span * 0.72);
    controls.update();
    sendCamPos(true);
}
function syncMcVersionUi(ver) {
    const v = ver || "1.21.11";
    const sel = optionalElement("mcVerSel", "select");
    if (sel && sel.value !== v)
        sel.value = v;
    const expTitle = optionalElement("expWorldTitle", "strong");
    if (expTitle)
        expTitle.innerText = `导出 MC ${v} 存档 (.zip)`;
    const litTitle = optionalElement("expLitTitle", "strong");
    if (litTitle) {
        const lv = v === "1.20.1" ? "v6" : "v7";
        litTitle.innerText = `导出 Litematica ${lv} 投影 (.litematic)`;
    }
}
async function onMcVersionChanged(ver) {
    try {
        const res = await fetch("/api/mc_version", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({
                world_id: viewingWorldId,
                mc_version: ver,
                convert_existing: true,
            }),
        });
        const data = await parseJsonSafe(res);
        if (!res.ok || !data.ok) {
            showToast("切换版本失败: " + (data.error || "未知错误"), 3000);
            return;
        }
        syncMcVersionUi(data.mc_version);
        const subCnt = data.converted_blocks || 0;
        const subKinds = Object.keys(data.substitutions || {}).length;
        if (subCnt > 0) {
            showToast(`已切换至 MC ${data.mc_version}：自动替换 ${subKinds} 类 / ${subCnt.toLocaleString()} 个高版本方块`, 3800);
        }
        else {
            showToast(`当前工作流已切换为 MC ${data.mc_version}（DataVersion ${data.data_version}）`, 2400);
        }
        if (modOpen)
            refreshModsPanel();
    }
    catch (e) {
        showToast("切换 MC 版本异常: " + errorMessage(e), 3000);
    }
}
let lastUndoDepth = 0;
function updateWorldHud(info) {
    if (!info)
        return;
    lastUndoDepth = info.undo_depth || 0;
    requiredElement("activeTitle", "span").innerText =
        info.name || viewingWorldId || "Ouranix_Realm";
    if (info.mc_version)
        syncMcVersionUi(info.mc_version);
    if (info.region_locks)
        renderRegions3D(info.region_locks);
    if (info.chunk_count === 0) {
        requiredElement("emptyHint", "div").classList.remove("hidden");
        gridHelper.visible = true;
    }
    else if (!hasFittedOnce && info.bounds) {
        hasFittedOnce = true;
        autoFrame(info.bounds);
    }
    if (info.bounds)
        syncClipBoundsFromWorld(info.bounds);
    if (minimapOpen)
        refreshMinimap();
    updateStudioHistoryHint();
}
// ============================================================================
// Pro Cinematic GPU Render Studio Controller (4K Poster / 60fps Orbit / Timelapse MP4)
// ============================================================================
let studioMode = "poster";
let studioPollTimer;
let studioKeyframes = [];
let studioBgmPath = null;
function updateStudioWeatherLbl() {
    const sel = optionalElement("studioWeatherSel", "select");
    const iv = Number(optionalElement("studioWeatherInt", "input")?.value || 1.0).toFixed(1);
    const el = optionalElement("studioWeatherVal", "em");
    const names = {
        clear: "晴朗",
        rain: "细雨反光",
        snow: "漫天飞雪",
        fireflies: "夏夜萤火虫",
    };
    if (el && sel)
        el.innerText = `${names[sel.value] || "晴朗"} · ${iv}`;
}
async function uploadStudioBgm(inp) {
    const f = inp.files && inp.files[0];
    if (!f)
        return;
    const lbl = optionalElement("studioBgmLbl", "em");
    if (lbl)
        lbl.innerText = "上传中...";
    try {
        const buf = await f.arrayBuffer();
        const res = await fetch(`/api/studio/upload_bgm?name=${encodeURIComponent(f.name)}`, {
            method: "POST",
            headers: { "Content-Type": "application/octet-stream" },
            body: buf,
        });
        const data = await parseJsonSafe(res);
        if (!res.ok || !data.ok)
            throw new Error(data.error || "上传 BGM 失败");
        studioBgmPath = data.bgm_path;
        if (lbl)
            lbl.innerText = `${f.name.slice(0, 18)} (${data.size_kb} KB)`;
        const cb = optionalElement("btnClearBgm", "button");
        if (cb)
            cb.style.display = "inline-flex";
        showToast(`BGM 已就绪：${f.name}（成片自动混音并尾声淡出）`, 2600);
    }
    catch (e) {
        if (lbl)
            lbl.innerText = "上传失败";
        showToast("上传 BGM 失败: " + errorMessage(e), 3200);
    }
}
function clearStudioBgm() {
    studioBgmPath = null;
    const lbl = optionalElement("studioBgmLbl", "em");
    if (lbl)
        lbl.innerText = "未选音轨";
    const cb = optionalElement("btnClearBgm", "button");
    if (cb)
        cb.style.display = "none";
    const inp = optionalElement("studioBgmFile", "input");
    if (inp)
        inp.value = "";
}
function renderStudioKeyframes() {
    const list = optionalElement("studioKfList", "div");
    if (!list)
        return;
    if (!studioKeyframes.length) {
        list.innerHTML = `<span style="font-size:11px;color:var(--ink-3);">尚无关键帧，记录当前视角以开始。</span>`;
        return;
    }
    list.innerHTML = studioKeyframes
        .map((kf, i) => `
    <div class="studio-kf-chip">
      <span>#${i + 1} (${kf.cam.map((v) => Math.round(v)).join(",")})</span>
      <button data-click="previewStudioKeyframe" data-click-args="${escAttrJson([i])}" class="icon-btn" title="预览关键帧" aria-label="预览关键帧">${uiIcon("eye")}</button>
      <button data-click="removeStudioKeyframe" data-click-args="${escAttrJson([
        i,
    ])}" class="icon-btn" title="删除关键帧" aria-label="删除关键帧">${uiIcon("trash")}</button>
    </div>
  `)
        .join("");
}
function addStudioKeyframe() {
    studioKeyframes.push({
        cam: [
            Number(camera.position.x.toFixed(2)),
            Number(camera.position.y.toFixed(2)),
            Number(camera.position.z.toFixed(2)),
        ],
        look_at: [
            Number(controls.target.x.toFixed(2)),
            Number(controls.target.y.toFixed(2)),
            Number(controls.target.z.toFixed(2)),
        ],
        fov_deg: Number((camera.fov || 48).toFixed(1)),
    });
    renderStudioKeyframes();
    showToast(`已录制关键帧 #${studioKeyframes.length}`, 1800);
}
function removeStudioKeyframe(idx) {
    studioKeyframes.splice(idx, 1);
    renderStudioKeyframes();
}
function clearStudioKeyframes() {
    studioKeyframes = [];
    renderStudioKeyframes();
}
function previewStudioKeyframe(idx) {
    const kf = studioKeyframes[idx];
    if (!kf)
        return;
    camera.position.set(kf.cam[0], kf.cam[1], kf.cam[2]);
    controls.target.set(kf.look_at[0], kf.look_at[1], kf.look_at[2]);
    controls.update();
    showToast(`已切换视口至关键帧 #${idx + 1}`, 1500);
}
async function exportStudioCameraPath() {
    const fmt = optionalElement("studioPathFmtSel", "select")?.value || "all";
    const durationSec = Number(optionalElement("studioDurSel", "select")?.value || 12);
    const fps = Number(optionalElement("studioFpsSel", "select")?.value || 30);
    const payload = {
        world_id: viewingWorldId,
        keyframes: studioKeyframes,
        duration_sec: durationSec,
        fps,
        format: fmt,
        fov_deg: Number((camera.fov || 48).toFixed(1)),
    };
    try {
        const res = await fetch("/api/studio/export_camera_path", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify(payload),
        });
        const data = await parseJsonSafe(res);
        if (!res.ok || !data.ok || !data.export) {
            throw new Error(data.error || "导出游戏内运镜轨道失败");
        }
        const exp = data.export;
        const a = document.createElement("a");
        a.href = exp.download_url;
        a.download = exp.filename;
        document.body.appendChild(a);
        a.click();
        a.remove();
        showToast(`已导出游戏内运镜轨道：${exp.filename}（${exp.keyframe_count} 关键帧 · ${exp.sampled_points} 采样点）`, 3600);
    }
    catch (e) {
        showToast(`导出轨道失败：${errorMessage(e)}`, 3600);
    }
}
function updateStudioOpticsLbl() {
    const dof = Number(optionalElement("studioDofSlider", "input")?.value || 0);
    const blm = Number(optionalElement("studioBloomSlider", "input")?.value || 0.42);
    const el = optionalElement("studioOpticsVal", "em");
    if (el)
        el.innerText = `${dof > 0.005 ? "DOF " + dof.toFixed(2) : "DOF 关"} · Bloom ${blm.toFixed(2)}`;
}
function updateStudioHistoryHint() {
    const txt = optionalElement("studioHistText", "span");
    if (!txt)
        return;
    if (lastUndoDepth >= 2) {
        txt.innerText = `⏱ 已捕获 ${lastUndoDepth} 步真实施工事务栈 · 将按建造顺序逐帧生长成片！`;
    }
    else {
        txt.innerText = `⏱ 当前工作区施工历史 ${lastUndoDepth} 步 · 将自动启用建筑逐层/中心绽放生长回放`;
    }
}
function updateStudioDurLbl() {
    const fps = optionalElement("studioFpsSel", "select")?.value || "60";
    const dur = optionalElement("studioDurSel", "select")?.value || "8";
    const el = optionalElement("studioDurLbl", "em");
    if (el)
        el.innerText = `${fps}fps · ${dur}s (${Number(fps) * Number(dur)}帧)`;
}
function updateStudioElevLbl() {
    const ev = optionalElement("studioElevSlider", "input")?.value || "26";
    const ex = Number(optionalElement("studioExpSlider", "input")?.value || "1.08").toFixed(2);
    const el = optionalElement("studioElevVal", "em");
    if (el)
        el.innerText = `${ev}° · EV ${ex}`;
}
function setStudioMode(mode) {
    studioMode = mode;
    requiredElement("stabPoster", "button").classList.toggle("active", mode === "poster");
    requiredElement("stabOrbit", "button").classList.toggle("active", mode === "orbit");
    requiredElement("stabTimelapse", "button").classList.toggle("active", mode === "timelapse");
    requiredElement("stabKeyframe", "button").classList.toggle("active", mode === "keyframe");
    const isVid = mode !== "poster";
    requiredElement("studioVideoFpsWrap", "div").style.display = isVid
        ? "flex"
        : "none";
    requiredElement("studioCamSrcWrap", "div").style.display = isVid
        ? "none"
        : "flex";
    requiredElement("studioHistBanner", "div").classList.toggle("show", mode === "timelapse");
    requiredElement("studioKfBox", "div").classList.toggle("show", mode === "keyframe");
    const resSel = optionalElement("studioResSel", "select");
    if (resSel) {
        resSel.value = isVid ? "1920x1080" : "3840x2160";
        requiredElement("studioResHint", "em").innerText = resSel.value.replace("x", "×");
    }
    const ssaaChk = optionalElement("studioChkSsaa", "input");
    if (ssaaChk)
        ssaaChk.checked = !isVid;
    const durSel = optionalElement("studioDurSel", "select");
    if (durSel && (mode === "timelapse" || mode === "keyframe"))
        durSel.value = "10";
    if (durSel && mode === "orbit")
        durSel.value = "8";
    updateStudioDurLbl();
    updateStudioHistoryHint();
    renderStudioKeyframes();
}
async function openStudioModal() {
    requiredElement("studioBackdrop", "dialog").showModal();
    updateStudioHistoryHint();
    updateStudioDurLbl();
    updateStudioElevLbl();
    updateStudioOpticsLbl();
    renderStudioKeyframes();
    checkClientJarFallback(false);
    try {
        const res = await fetch("/api/studio/capabilities");
        const data = await parseJsonSafe(res);
        if (data.ok && data.capabilities) {
            const c = data.capabilities;
            const badge = optionalElement("studioCapsBadge", "span");
            if (badge) {
                badge.innerText = `${c.gpu_enabled ? "GPU " + c.gpu_name : "CPU"} · ${c.ffmpeg_available ? c.video_encoder : "PNG帧包模式(未装ffmpeg)"}`;
            }
        }
    }
    catch (_) { }
}
function closeStudioModal() {
    requiredElement("studioBackdrop", "dialog").close();
}
async function startStudioRender() {
    if (studioMode === "keyframe" && studioKeyframes.length < 2) {
        showToast("关键帧运镜至少需要录制 2 个机位！请先点击「+ 记录当前视角」", 3200);
        return;
    }
    const btn = requiredElement("btnStartStudio", "button");
    const progBox = requiredElement("studioProgressBox", "div");
    const prevBox = requiredElement("studioPreviewBox", "div");
    const resStr = requiredElement("studioResSel", "select").value || "1920x1080";
    const [rw, rh] = resStr.split("x").map(Number);
    const wmTxt = (optionalElement("studioWatermarkTxt", "input")?.value || "").trim();
    const qualityVal = optionalElement("studioQualitySel", "select")?.value || "cinematic";
    const payload = {
        world_id: viewingWorldId,
        mode: studioMode,
        quality: qualityVal,
        width: rw,
        height: rh,
        fps: Number(requiredElement("studioFpsSel", "select").value || 60),
        duration_sec: Number(requiredElement("studioDurSel", "select").value || 8),
        ssaa: requiredElement("studioChkSsaa", "input").checked ? 2 : 1,
        time_of_day: requiredElement("studioTodSel", "select").value || "sunset",
        fog_density: Number(requiredElement("studioFogSlider", "input").value || 1.0),
        gi_strength: Number(requiredElement("studioGiSlider", "input").value || 1.0),
        elevation_deg: Number(requiredElement("studioElevSlider", "input").value || 26),
        exposure: Number(requiredElement("studioExpSlider", "input").value || 1.08),
        soft_shadows: requiredElement("studioChkSoftShadow", "input").checked,
        water_reflections: requiredElement("studioChkWater", "input").checked,
        dof_aperture: Number(optionalElement("studioDofSlider", "input")?.value || 0),
        bloom_strength: Number(optionalElement("studioBloomSlider", "input")?.value || 0.42),
        weather: optionalElement("studioWeatherSel", "select")?.value || "clear",
        weather_intensity: Number(optionalElement("studioWeatherInt", "input")?.value || 1.0),
        phase_subtitles: !!optionalElement("studioChkSubtitles", "input")?.checked,
        bgm_path: studioBgmPath || null,
        bgm_volume: 0.72,
        watermark: !!optionalElement("studioChkWatermark", "input")?.checked,
        watermark_text: wmTxt || null,
        letterbox: !!optionalElement("studioChkLetterbox", "input")?.checked,
        keyframes: studioMode === "keyframe" ? studioKeyframes : [],
        timelapse_strategy: requiredElement("studioTlStrategy", "select").value || "auto",
        ...(studioMode === "poster" &&
            requiredElement("studioCamMode", "select").value === "viewport" && {
            cam: [camera.position.x, camera.position.y, camera.position.z],
            look_at: [controls.target.x, controls.target.y, controls.target.z],
            fov_deg: camera.fov || 48,
        }),
    };
    btn.disabled = true;
    btn.innerText = "GPU 渲染中...";
    progBox.classList.add("show");
    prevBox.classList.remove("show");
    requiredElement("studioBarFill", "div").style.width = "3%";
    requiredElement("studioPctTxt", "span").innerText = "3%";
    requiredElement("studioStageTxt", "span").innerText =
        "正在提交任务至 GPU 渲染工坊...";
    try {
        const res = await fetch("/api/studio/render", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify(payload),
        });
        const data = await parseJsonSafe(res);
        if (!res.ok || !data.ok)
            throw new Error(data.error || "提交渲染任务失败");
        const jobId = data.job_id;
        clearInterval(studioPollTimer);
        studioPollTimer = setInterval(async () => {
            try {
                const jr = await fetch(`/api/studio/job/${encodeURIComponent(jobId)}`);
                const jd = await parseJsonSafe(jr);
                if (!jd.ok || !jd.job)
                    return;
                const job = jd.job;
                const pct = Math.round((job.progress || 0) * 100);
                requiredElement("studioBarFill", "div").style.width = `${pct}%`;
                requiredElement("studioPctTxt", "span").innerText = `${pct}%`;
                requiredElement("studioStageTxt", "span").innerText =
                    job.stage || "渲染中...";
                if (job.status === "done") {
                    clearInterval(studioPollTimer);
                    btn.disabled = false;
                    btn.innerHTML = uiIcon("play") + "再次渲染";
                    const slot = requiredElement("studioMediaSlot", "div");
                    const inlineUrl = `${job.download_url}?inline=1`;
                    if (job.filename.endsWith(".mp4")) {
                        slot.innerHTML = `<video controls autoplay loop muted playsinline src="${escHtml(inlineUrl)}"></video>`;
                    }
                    else if (job.filename.endsWith(".png")) {
                        slot.innerHTML = `<img src="${escHtml(inlineUrl)}" alt="Cinematic Render" />`;
                    }
                    else {
                        slot.innerHTML = `<div style="padding:18px;text-align:center;color:var(--ink-2);font-size:12px;">${uiIcon("library")} 已导出无损帧序列压缩包：${escHtml(job.filename)}（安装 ffmpeg 后将直接封装 60fps MP4）</div>`;
                    }
                    requiredElement("studioResultMeta", "span").innerText = `${job.width}×${job.height}${job.fps ? " @ " + job.fps + "fps" : ""} · ${job.encoder} · ${job.size_mb} MB · 耗时 ${job.elapsed_sec}s`;
                    const dl = requiredElement("studioDownloadLink", "a");
                    dl.href = job.download_url;
                    dl.download = job.filename;
                    prevBox.classList.add("show");
                    prevBox.scrollIntoView({
                        behavior: matchMedia("(prefers-reduced-motion: reduce)").matches
                            ? "instant"
                            : "smooth",
                        block: "end",
                    });
                    showToast(`渲染完成: ${job.filename} (${job.size_mb} MB · ${job.elapsed_sec}s)`, 4500);
                }
                else if (job.status === "error") {
                    clearInterval(studioPollTimer);
                    btn.disabled = false;
                    btn.innerHTML = uiIcon("play") + "开始 GPU 光影渲染";
                    showToast("渲染失败: " + (job.error || "未知错误"), 4500);
                    requiredElement("studioStageTxt", "span").innerText =
                        "" + (job.error || "渲染失败");
                }
            }
            catch (_) { }
        }, 350);
    }
    catch (e) {
        btn.disabled = false;
        btn.innerHTML = uiIcon("play") + "开始 GPU 光影渲染";
        showToast("渲染工坊异常: " + errorMessage(e), 4000);
        requiredElement("studioStageTxt", "span").innerText = "" + errorMessage(e);
    }
}
// Collapsible Satellite Minimap + Schematic Import + 3D MapArt Studio + Mod JAR Browser!
let importOpen = false;
let mapartOpen = false;
let modOpen = false;
let modSearchTimer;
let loadedModsList = [];
let pendingImportFile = null;
let pendingImportBytes = null;
let pendingImportDims = null;
let pendingMapartFile = null;
let pendingMapartBytes = null;
let mapartPreviewTimer;
function numericControlValue(id) {
    const el = document.getElementById(id);
    return el instanceof HTMLInputElement || el instanceof HTMLSelectElement
        ? el.value
        : "";
}
function parseIntSafe(id, def, min = -1000000000, max = 1000000000) {
    const v = parseInt(numericControlValue(id), 10);
    return Number.isFinite(v) ? Math.max(min, Math.min(max, v)) : def;
}
function parseFloatSafe(id, def) {
    const v = parseFloat(numericControlValue(id));
    return Number.isFinite(v) ? v : def;
}
function isRecord(value) {
    return value !== null && typeof value === "object" && !Array.isArray(value);
}
async function parseJsonSafe(res) {
    const raw = await res.text();
    if (!raw)
        return { ok: false, error: `HTTP ${res.status}` };
    try {
        const value = JSON.parse(raw);
        if (isRecord(value))
            return value;
        return { ok: false, error: `HTTP ${res.status}: expected a JSON object` };
    }
    catch (_) {
        if (res.status === 413) {
            return {
                ok: false,
                error: "文件超出单次 HTTP 上传限制 (1 GB)，请使用「本地路径直读」直接读取磁盘文件",
            };
        }
        return { ok: false, error: `HTTP ${res.status}: ${raw.slice(0, 180)}` };
    }
}
async function diagnoseFetchError(err, label, isMesh = false) {
    const msg = errorMessage(err);
    if (!/Failed to fetch|NetworkError|Load failed/i.test(msg)) {
        return `${label}: ${msg}`;
    }
    try {
        const probe = await fetch("/api/info", { cache: "no-store" });
        if (probe.ok) {
            return isMesh
                ? `${label}: 上传连接被中断（常见原因：文件直接从压缩包内拖出、文件被占用/过大、或本机代理拦截 127.0.0.1），请先解压到本地，或直接粘贴磁盘路径到下方「本地路径直读」`
                : `${label}: 上传连接被中断（可能是从压缩包内直接拖入、文件过大或本机代理拦截 127.0.0.1），请先解压到本地磁盘后重试`;
        }
    }
    catch (_) {
        return `${label}: 无法连接到 Ouranix 本地服务（请确认 ouranix.exe 仍在运行、核对地址栏端口并刷新页面）`;
    }
    return `${label}: ${msg}`;
}
function toggleImportCard(force) {
    importOpen = typeof force === "boolean" ? force : !importOpen;
    if (importOpen)
        closeAllStudioPanels("import");
    requiredElement("importCard", "aside").classList.toggle("open", importOpen);
    requiredElement("btnImport", "button").classList.toggle("active", importOpen);
    if (importOpen && pendingImportDims)
        refreshImportGhost();
    else if (!importOpen)
        clearGhostPreview();
}
function toggleMapartCard(force) {
    mapartOpen = typeof force === "boolean" ? force : !mapartOpen;
    if (mapartOpen)
        closeAllStudioPanels("mapart");
    requiredElement("mapartCard", "aside").classList.toggle("open", mapartOpen);
    requiredElement("btnMapart", "button").classList.toggle("active", mapartOpen);
}
function updateModBadgeUi(modCount) {
    const b = optionalElement("modBadge", "span");
    if (!b)
        return;
    if (modCount > 0) {
        b.innerText = String(modCount);
        b.style.display = "inline-block";
    }
    else {
        b.style.display = "none";
    }
}
function updateLibBadgeUi(cnt) {
    const b = optionalElement("libBadge", "span");
    if (!b)
        return;
    if (cnt > 0) {
        b.innerText = String(cnt);
        b.style.display = "inline-block";
    }
    else {
        b.style.display = "none";
    }
}
function toggleModCard(force) {
    modOpen = typeof force === "boolean" ? force : !modOpen;
    if (modOpen)
        closeAllStudioPanels("mod");
    requiredElement("modCard", "aside").classList.toggle("open", modOpen);
    requiredElement("btnMods", "button").classList.toggle("active", modOpen);
    if (modOpen)
        refreshModsPanel();
}
function toggleLibCard(force) {
    libOpen = typeof force === "boolean" ? force : !libOpen;
    if (libOpen)
        closeAllStudioPanels("lib");
    requiredElement("libCard", "aside").classList.toggle("open", libOpen);
    requiredElement("btnLibrary", "button").classList.toggle("active", libOpen);
    if (libOpen)
        refreshLibraryPanel();
}
function toggleLibSaveBox(force) {
    const box = requiredElement("libSaveBox", "div");
    const open = typeof force === "boolean" ? force : !box.classList.contains("open");
    box.classList.toggle("open", open);
    const txt = requiredElement("libSaveBoundsTxt", "span");
    if (pickedPtA && pickedPtB) {
        const x0 = Math.min(pickedPtA[0], pickedPtB[0]), x1 = Math.max(pickedPtA[0], pickedPtB[0]);
        const y0 = Math.min(pickedPtA[1], pickedPtB[1]), y1 = Math.max(pickedPtA[1], pickedPtB[1]);
        const z0 = Math.min(pickedPtA[2], pickedPtB[2]), z1 = Math.max(pickedPtA[2], pickedPtB[2]);
        txt.innerText = `来源：3D 框选 (${x0},${y0},${z0})→(${x1},${y1},${z1}) · ${x1 - x0 + 1}×${y1 - y0 + 1}×${z1 - z0 + 1}`;
    }
    else {
        txt.innerText = "来源：当前世界全部占用包围盒（也可先用 标点 框选局部）";
    }
}
function openSaveAssetFromSelection() {
    toggleLibCard(true);
    toggleLibSaveBox(true);
    optionalElement("libSaveName", "input")?.focus();
}
function scheduleLibrarySearch() {
    clearTimeout(libSearchTimer);
    libSearchTimer = setTimeout(() => refreshLibraryPanel(), 180);
}
function escHtml(s) {
    return String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c] ?? c));
}
function safeImgSrc(u) {
    const s = String(u ?? "").trim();
    if (s.startsWith("data:image/") ||
        (s.startsWith("/") && !s.startsWith("//") && !/[\\\t\r\n]/.test(s)))
        return escHtml(s);
    return "";
}
function safeCssHex(s) {
    const v = String(s ?? "").trim();
    return /^#[0-9a-fA-F]{3,8}$/.test(v) ? v : "#888888";
}
function escAttrJson(arr) {
    return escHtml(JSON.stringify(arr));
}
async function refreshLibraryPanel() {
    try {
        const q = (optionalElement("libSearchInput", "input")?.value || "").trim();
        const cat = optionalElement("libCatFilter", "select")?.value || "";
        const params = new URLSearchParams();
        if (q)
            params.set("q", q);
        if (cat)
            params.set("category", cat);
        params.set("limit", "100");
        const res = await fetch(`/api/library?${params.toString()}`, {
            cache: "no-store",
        });
        const data = await parseJsonSafe(res);
        if (!res.ok || !data.ok)
            return;
        libAssetsList = data.assets || [];
        updateLibBadgeUi(data.total || 0);
        const sel = optionalElement("libCatFilter", "select");
        if (sel && data.categories) {
            const prev = sel.value;
            const cats = Object.keys(data.categories).sort();
            sel.innerHTML =
                `<option value="">全部分类 (${data.total || 0})</option>` +
                    cats
                        .map((c) => `<option value="${escHtml(c)}">${escHtml(c)} (${data.categories[c]})</option>`)
                        .join("");
            sel.value = prev;
        }
        const stats = requiredElement("libStats", "div");
        if ((data.total || 0) === 0) {
            stats.innerText =
                "资产库为空 · 框选建筑「+ 存为资产」或拖入 .litematic/.schem/.zip 资产包";
        }
        else {
            stats.innerText = `共 ${data.total} 个持久化结构资产（当前显示 ${libAssetsList.length} 个）· 点击「摆放」可 3D 虚影落地`;
        }
        const grid = requiredElement("libGrid", "div");
        grid.innerHTML = libAssetsList
            .map((a) => {
            const placing = libPlaceAsset && libPlaceAsset.id === a.id;
            const sz = a.size ? `${a.size[0]}×${a.size[1]}×${a.size[2]}` : "";
            const sock = a.sockets && a.sockets.length
                ? `<span class="lib-sock-pill">${a.sockets.length}接口</span>`
                : "";
            const thumb = a.has_thumbnail
                ? `<img src="/api/library/thumb/${encodeURIComponent(a.id)}?v=${a.updated_at || 0}" alt="${escHtml(a.name)}" loading="lazy" />`
                : `<span style="font-size:10px;color:var(--ink-3);">无缩略图</span>`;
            const metaLine = `${a.tree_path || a.category}${a.tags && a.tags.length ? " · " + a.tags.slice(0, 2).join(",") : ""}`;
            return `
        <div class="lib-card ${placing ? "placing" : ""}">
          <div class="lib-thumb-wrap">${thumb}${sock}<span class="lib-dim-pill">${sz}</span></div>
          <div class="lib-name" title="${escHtml(a.name)} (${escHtml(a.id)})">${escHtml(a.name)}</div>
          <div class="lib-meta" title="${escHtml(metaLine)}">${escHtml(metaLine)}</div>
          <div class="lib-actions">
            <button class="mini-btn" style="flex:1;color:#6ee7b7;" data-click="startLibPlacement" data-click-args="${escAttrJson([a.id])}">${placing ? "摆放中" : "摆放"}</button>
            <button class="mini-btn" title="复制资产 ID 给 AI 复用" data-click="copyLibAssetId" data-click-args="${escAttrJson([a.id])}">ID</button>
            <button class="icon-btn mini-btn del" data-click="deleteLibAssetUi" data-click-args="${escAttrJson([a.id])}" title="删除资产" aria-label="删除资产">${uiIcon("trash")}</button>
          </div>
        </div>`;
        })
            .join("");
    }
    catch (_) { }
}
function startLibPlacement(id) {
    const found = libAssetsList.find((a) => a.id === id);
    if (!found)
        return;
    if (libPlaceAsset && libPlaceAsset.id === id) {
        exitLibPlacement();
        return;
    }
    libPlaceAsset = found;
    libPlaceRotDeg = 0;
    libPlaceMirrorX = false;
    libHoverPt = null;
    requiredElement("libPlaceLabel", "span").innerText = `摆放：${found.name}`;
    requiredElement("libPlaceRot", "span").innerText = "0°";
    requiredElement("libPlaceMir", "span").innerText = "关";
    requiredElement("libPlaceHud", "div").classList.add("open");
    refreshLibraryPanel();
    showToast(`已进入 3D 摆放模式：移动鼠标预览，R 旋转，M 镜像，左键落地，Esc 退出`, 2800);
}
function exitLibPlacement() {
    libPlaceAsset = null;
    libHoverPt = null;
    requiredElement("libPlaceHud", "div").classList.remove("open");
    clearGhostPreview();
    if (libOpen)
        refreshLibraryPanel();
}
async function copyLibAssetId(id) {
    try {
        await navigator.clipboard.writeText(id);
        showToast(`已复制资产 ID: ${id}`, 1600);
    }
    catch (_) {
        showToast(id, 1800);
    }
}
async function submitSaveAssetToLibrary() {
    const name = (optionalElement("libSaveName", "input")?.value || "").trim();
    if (!name) {
        showToast("请输入资产名称", 2000);
        return;
    }
    const category = optionalElement("libSaveCat", "select")?.value || "structure";
    const tags = (optionalElement("libSaveTags", "input")?.value || "")
        .split(",")
        .map((s) => s.trim())
        .filter(Boolean);
    const description = (optionalElement("libSaveDesc", "input")?.value || "").trim();
    const payload = {
        name,
        category,
        tags,
        description,
        bounds: pickedPtA && pickedPtB ? boxFromCorners(pickedPtA, pickedPtB) : undefined,
    };
    const qs = viewingWorldId
        ? `?world=${encodeURIComponent(viewingWorldId)}`
        : "";
    try {
        showToast("正在生成缩略图并保存资产...", 2000);
        const res = await fetch(`/api/library/save${qs}`, {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify(payload),
        });
        const data = await parseJsonSafe(res);
        if (!res.ok || !data.ok) {
            showToast(data.error || "保存资产失败", 2800);
            return;
        }
        requiredElement("libSaveName", "input").value = "";
        requiredElement("libSaveTags", "input").value = "";
        requiredElement("libSaveDesc", "input").value = "";
        toggleLibSaveBox(false);
        await refreshLibraryPanel();
        showToast(`已收录资产「${data.asset?.name || name}」(${data.saved})`, 2600);
    }
    catch (err) {
        showToast(await diagnoseFetchError(err, "保存资产失败"), 3000);
    }
}
async function importLibFilesUi(files) {
    if (!files || !files.length)
        return;
    let totalImp = 0;
    for (const f of Array.from(files)) {
        try {
            const buf = await f.arrayBuffer();
            const qs = new URLSearchParams({ filename: f.name });
            const res = await fetch(`/api/library/import?${qs.toString()}`, {
                method: "POST",
                headers: { "Content-Type": "application/octet-stream" },
                body: buf,
            });
            const data = await parseJsonSafe(res);
            if (res.ok && data.ok)
                totalImp += data.imported_count || 1;
            else
                showToast(`${f.name}: ${data.error || "入库失败"}`, 2800);
        }
        catch (err) {
            showToast(await diagnoseFetchError(err, `导入 ${f.name} 失败`), 3000);
        }
    }
    if (totalImp > 0) {
        await refreshLibraryPanel();
        showToast(`成功收录 ${totalImp} 个 3D 结构资产！`, 2600);
    }
}
async function importLibFromLocalPath() {
    const inp = requiredElement("libLocalPath", "input");
    const p = (inp?.value || "").trim().replace(/^["']|["']$/g, "");
    if (!p)
        return;
    try {
        showToast("正在批量解析并渲染资产缩略图...", 2400);
        const res = await fetch("/api/library/import", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ path: p }),
        });
        const data = await parseJsonSafe(res);
        if (!res.ok || !data.ok) {
            showToast(data.error || "路径入库失败", 3000);
            return;
        }
        inp.value = "";
        await refreshLibraryPanel();
        showToast(`成功收录 ${data.imported_count || 0} 个结构资产！`, 2600);
    }
    catch (err) {
        showToast(await diagnoseFetchError(err, "路径入库失败"), 3000);
    }
}
async function exportLibraryPackUi() {
    const cat = optionalElement("libCatFilter", "select")?.value || "";
    const pack_name = cat
        ? `ouranix_${cat.replace(/\//g, "_")}`
        : "ouranix_library";
    try {
        const res = await fetch("/api/library/export_pack", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ pack_name, category: cat || undefined }),
        });
        const data = await parseJsonSafe(res);
        if (!res.ok || !data.ok) {
            showToast(data.error || "导出资产包失败", 2800);
            return;
        }
        showToast(`已打包 ${data.asset_count} 个资产 → ${data.filename}`, 3000);
        if (data.download_url)
            window.open(data.download_url, "_blank");
    }
    catch (err) {
        showToast(await diagnoseFetchError(err, "导出资产包失败"), 3000);
    }
}
async function deleteLibAssetUi(id) {
    if (!confirm(`确定从持久化资产库中删除「${id}」吗？`))
        return;
    try {
        const res = await fetch(`/api/library/${encodeURIComponent(id)}`, {
            method: "DELETE",
        });
        const data = await parseJsonSafe(res);
        if (res.ok && data.ok) {
            if (libPlaceAsset && libPlaceAsset.id === id)
                exitLibPlacement();
            await refreshLibraryPanel();
            showToast(`已删除资产 ${id}`, 1800);
        }
    }
    catch (_) { }
}
async function refreshModsPanel() {
    try {
        const res = await fetch("/api/mods", { cache: "no-store" });
        const data = await parseJsonSafe(res);
        if (!res.ok || !data.ok)
            return;
        loadedModsList = data.mods || [];
        updateModBadgeUi(loadedModsList.length);
        const curVer = optionalElement("mcVerSel", "select")?.value || "1.21.11";
        const statsEl = requiredElement("modStats", "div");
        if (loadedModsList.length === 0) {
            statsEl.innerText =
                "尚未导入模组 · 拖入 .jar 或填写 mods/ 路径（支持 1.20.1 / 1.21.1 / 1.21.11 NeoForge/Fabric/Forge）";
        }
        else {
            statsEl.innerText = `已加载 ${data.total_mods} 个模组 · ${data.total_mod_blocks.toLocaleString()} 种模组方块 · 图集 ${data.atlas_px}px (${data.atlas_grid_cols}×${data.atlas_grid_cols})`;
        }
        const listEl = requiredElement("modList", "div");
        listEl.innerHTML = loadedModsList
            .map((m) => {
            const vers = m.compatible_mc_versions && m.compatible_mc_versions.length
                ? m.compatible_mc_versions.join("/")
                : m.mc_version_range || "通用";
            const warn = m.compatible_mc_versions &&
                m.compatible_mc_versions.length &&
                !m.compatible_mc_versions.includes(curVer)
                ? ` <span style="color:#fbbf24;" title="当前世界目标版本为 MC ${escHtml(curVer)}">${uiIcon("warn")}${escHtml(vers)}</span>`
                : ` · MC ${escHtml(vers)}`;
            const loaderStr = escHtml(m.loaders && m.loaders.length ? m.loaders.join("+") : m.loader);
            return `
      <div class="mod-item">
        <div style="min-width:0;flex:1;">
          <div style="font-weight:600;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;" title="${escHtml(m.filename)}">${escHtml(m.name)} <span style="font-weight:400;color:var(--ink-3);">${escHtml(m.version)}</span></div>
          <div class="mod-item-meta">${loaderStr}${warn} · ${m.block_count.toLocaleString()} 方块</div>
        </div>
        <button class="mini-btn del" data-click="removeModById" data-click-args="${escAttrJson([m.mod_id])}">移除</button>
      </div>`;
        })
            .join("");
        const nsSel = requiredElement("modBlockNs", "select");
        const prevNs = nsSel.value;
        const allNs = new Set();
        for (const m of loadedModsList)
            for (const n of m.namespaces || [])
                allNs.add(n);
        nsSel.innerHTML =
            '<option value="">全部模组</option>' +
                Array.from(allNs)
                    .sort()
                    .map((n) => `<option value="${escHtml(n)}">${escHtml(n)}</option>`)
                    .join("");
        if (prevNs && allNs.has(prevNs))
            nsSel.value = prevNs;
        await searchModBlocksUi();
    }
    catch (_) { }
}
function scheduleModBlockSearch() {
    clearTimeout(modSearchTimer);
    modSearchTimer = setTimeout(() => searchModBlocksUi(), 160);
}
async function searchModBlocksUi() {
    const gridEl = optionalElement("modBlockGrid", "div");
    if (!gridEl)
        return;
    if (loadedModsList.length === 0) {
        gridEl.innerHTML = "";
        return;
    }
    const ns = optionalElement("modBlockNs", "select")?.value || "";
    const q = (optionalElement("modBlockSearch", "input")?.value || "").trim();
    const params = new URLSearchParams({ limit: "48", offset: "0" });
    if (ns)
        params.set("namespace", ns);
    if (q)
        params.set("query", q);
    try {
        const res = await fetch(`/api/mods/blocks?${params.toString()}`, {
            cache: "no-store",
        });
        const data = await parseJsonSafe(res);
        const blocks = data.blocks || [];
        const cols = Number(data.atlas_grid_cols || atlasGridCols || 32);
        const ver = Number(data.atlas_version || atlasVersion || 1);
        const atlasUrl = `/assets/atlas.png?v=${ver}`;
        gridEl.innerHTML = "";
        for (const b of blocks) {
            modBlockTileMap.set(b.id, b.side_tile);
            const tx = b.side_tile % cols;
            const ty = Math.floor(b.side_tile / cols);
            const tile = document.createElement("div");
            tile.className = "mod-block-tile";
            const m3d = b.has_custom_model
                ? ` · 3D模型(${b.model_boxes || 1}盒体)`
                : "";
            tile.title = `${b.id}\n${b.name_zh ? b.name_zh + " / " : ""}${b.name_en} (${b.shape}${m3d})\n点击复制方块 ID`;
            tile.onclick = async () => {
                try {
                    await navigator.clipboard.writeText(b.id);
                }
                catch (_) { }
                showToast(`已复制模组方块 ID: ${b.id}`, 2000);
            };
            const spr = document.createElement("div");
            spr.className = "mod-sprite";
            spr.style.backgroundImage = `url("${atlasUrl}")`;
            spr.style.backgroundSize = `${cols * 32}px ${cols * 32}px`;
            spr.style.backgroundPosition = `-${tx * 32}px -${ty * 32}px`;
            const lbl = document.createElement("div");
            lbl.className = "mod-block-label";
            lbl.innerText = b.name_zh || b.name_en || b.id;
            tile.appendChild(spr);
            tile.appendChild(lbl);
            gridEl.appendChild(tile);
        }
        if (blocks.length === 0) {
            gridEl.innerHTML =
                '<div style="grid-column:1/-1;text-align:center;font-size:11px;color:var(--ink-3);padding:14px;">无匹配模组方块</div>';
        }
    }
    catch (_) { }
}
async function importModJarFiles(fileList) {
    if (!fileList || fileList.length === 0)
        return;
    const statsEl = requiredElement("modStats", "div");
    for (const file of Array.from(fileList)) {
        statsEl.innerText = `正在解析模组 ${file.name} 并提取贴图与方块注册表...`;
        try {
            const buf = await file.arrayBuffer();
            const res = await fetch(`/api/mods/import?filename=${encodeURIComponent(file.name)}`, {
                method: "POST",
                headers: { "Content-Type": "application/octet-stream" },
                body: buf,
            });
            const data = await parseJsonSafe(res);
            if (!res.ok || !data.ok) {
                statsEl.innerText = `导入 ${file.name} 失败: ${data.error || "未知错误"}`;
                showToast(`模组导入失败: ${data.error || file.name}`, 3600);
            }
            else {
                const rep = (data.imported && data.imported[0]) || null;
                showToast(`已导入模组 ${rep ? rep.mod_info.name : file.name}（+${rep ? rep.blocks_added : 0} 方块，图集已热更新）`, 3600);
                reloadAtlasTexture(data.atlas_version, data.atlas_grid_cols);
                await refreshModsPanel();
            }
        }
        catch (e) {
            statsEl.innerText = await diagnoseFetchError(e, "模组导入异常", false);
        }
    }
}
async function loadModFromLocalPath() {
    const inp = requiredElement("modLocalPath", "input");
    const raw = (inp.value || "")
        .trim()
        .replace(/^["']+|["']+$/g, "")
        .trim();
    if (!raw) {
        showToast("请先输入 mods/ 目录内的 .jar 文件名（或输入 . 扫描 mods/）", 2400);
        return;
    }
    inp.value = raw;
    const statsEl = requiredElement("modStats", "div");
    statsEl.innerText = "正在从受限 mods/ 目录解析模组 .jar...";
    try {
        const res = await fetch(`/api/mods/import?local_path=${encodeURIComponent(raw)}`, { method: "POST" });
        const data = await parseJsonSafe(res);
        if (!res.ok || !data.ok) {
            statsEl.innerText = "导入失败: " + (data.error || "路径不可读");
            showToast("模组路径导入失败: " + (data.error || "未知错误"), 3600);
        }
        else {
            const cnt = (data.imported || []).length;
            showToast(`已导入 ${cnt} 个模组，共 ${data.total_mod_blocks.toLocaleString()} 种模组方块！`, 3600);
            reloadAtlasTexture(data.atlas_version, data.atlas_grid_cols);
            await refreshModsPanel();
        }
    }
    catch (e) {
        statsEl.innerText = await diagnoseFetchError(e, "路径导入异常", false);
    }
}
async function removeModById(modId) {
    const res = await fetch(`/api/mods/${encodeURIComponent(modId)}`, {
        method: "DELETE",
    });
    const data = await parseJsonSafe(res);
    if (res.ok && data.ok) {
        showToast(`已移除模组 ${modId}，图集已刷新`, 2400);
        reloadAtlasTexture(data.atlas_version, data.atlas_grid_cols);
        await refreshModsPanel();
    }
}
function buildMapartParams() {
    const p = new URLSearchParams();
    if (viewingWorldId)
        p.set("world", viewingWorldId);
    if (pendingMapartFile)
        p.set("filename", pendingMapartFile.name);
    p.set("maps_x", String(parseIntSafe("maMapsX", 1, 1, 8)));
    p.set("maps_z", String(parseIntSafe("maMapsZ", 1, 1, 8)));
    p.set("mode", requiredElement("maMode", "select").value);
    p.set("dither", requiredElement("maDither", "select").value);
    p.set("preset", requiredElement("maPreset", "select").value);
    p.set("fit", requiredElement("maFit", "select").value);
    p.set("ox", String(parseIntSafe("maOx", -64)));
    p.set("oy", String(parseIntSafe("maOy", 64)));
    p.set("oz", String(parseIntSafe("maOz", -64)));
    p.set("align_grid", requiredElement("maAlign", "input").checked ? "true" : "false");
    p.set("clear_first", requiredElement("maClear", "input").checked ? "true" : "false");
    return p;
}
async function onMapartFilePicked(file) {
    if (!file)
        return;
    pendingMapartFile = file;
    pendingMapartBytes = null;
    const kb = (file.size / 1024).toFixed(1);
    requiredElement("mapartDropBox", "div").innerHTML = `<strong style="color:#38bdf8;">${escHtml(file.name)}</strong><br/><span style="font-size:10.5px;color:var(--ink-3);">${kb} KB · 修改参数会自动刷新游戏内地图预览</span>`;
    try {
        pendingMapartBytes = await file.arrayBuffer();
        await refreshMapartPreview();
    }
    catch (e) {
        requiredElement("mapartStats", "div").innerText =
            "无法读取该图片（若是从压缩包内直接拖出，请先解压到本地）：" +
                errorMessage(e);
    }
}
function scheduleMapartPreview() {
    if (!pendingMapartBytes)
        return;
    clearTimeout(mapartPreviewTimer);
    mapartPreviewTimer = setTimeout(() => refreshMapartPreview(), 160);
}
async function refreshMapartPreview() {
    if (!pendingMapartBytes)
        return;
    const statsEl = requiredElement("mapartStats", "div");
    statsEl.innerText = "正在按 MC 1.21.11 MapColor 求解阶梯色阶...";
    try {
        const res = await fetch(`/api/mapart/preview?${buildMapartParams().toString()}`, {
            method: "POST",
            headers: { "Content-Type": "application/octet-stream" },
            body: pendingMapartBytes,
        });
        const data = await parseJsonSafe(res);
        if (!res.ok || !data.ok) {
            statsEl.innerText = "预览失败: " + (data.error || "未知错误");
            return;
        }
        const pv = data.preview;
        const img = requiredElement("mapartPreviewImg", "img");
        img.src = `data:image/png;base64,${pv.preview_png_b64}`;
        img.style.display = "block";
        requiredElement("mapartPreviewPlaceholder", "span").style.display = "none";
        statsEl.innerText = `${pv.width_blocks}×${pv.depth_blocks} (${pv.maps_x}×${pv.maps_z}联) · 落差 ${pv.height_span} 格 · ${pv.palette_colors} 色\n总计 ${pv.total_blocks.toLocaleString()} 方块（垫底 ${pv.support_blocks.toLocaleString()} + 北基准 ${pv.noobline_blocks} · ${pv.elapsed_ms}ms）`;
        const matsEl = requiredElement("mapartMats", "div");
        matsEl.innerHTML = pv.materials
            .slice(0, 12)
            .map((m) => `<div class="mapart-mat-row"><span>${escHtml(m.block)}</span><span>${m.count.toLocaleString()} (${m.stacks}组)</span></div>`)
            .join("");
        matsEl.classList.add("open");
    }
    catch (e) {
        statsEl.innerText = await diagnoseFetchError(e, "预览异常", false);
    }
}
async function runMapartBuild() {
    if (!pendingMapartBytes) {
        showToast("请先选择或拖入一张图片（PNG/JPG/WebP）", 2400);
        return;
    }
    const btn = requiredElement("btnBuildMapart", "button");
    btn.disabled = true;
    btn.innerText = "正在构建 3D 立体地图画...";
    try {
        const res = await fetch(`/api/mapart/build?${buildMapartParams().toString()}`, {
            method: "POST",
            headers: { "Content-Type": "application/octet-stream" },
            body: pendingMapartBytes,
        });
        const data = await parseJsonSafe(res);
        if (!res.ok || !data.ok) {
            showToast("生成失败: " + (data.error || "未知错误"), 3600);
        }
        else {
            const r = data.report;
            const pv = r.preview;
            showToast(`立体地图画已生成 (${pv.width_blocks}×${pv.depth_blocks} · 落差 ${pv.height_span} 格 · Ctrl+Z 可撤销)`, 3800);
            if (r.bounds && r.bounds.length === 6) {
                autoFrame({
                    min_x: r.bounds[0],
                    min_y: r.bounds[1],
                    min_z: r.bounds[2],
                    max_x: r.bounds[3],
                    max_y: r.bounds[4],
                    max_z: r.bounds[5],
                });
            }
            if (minimapOpen)
                refreshMinimap();
        }
    }
    catch (e) {
        showToast(await diagnoseFetchError(e, "生成异常", false), 4200);
    }
    finally {
        btn.disabled = false;
        btn.innerHTML = uiIcon("mapart") + "生成立体地图画";
    }
}
function refreshImportGhost() {
    if (!pendingImportDims || !importOpen)
        return;
    const ox = parseIntSafe("impOx", 0);
    const oy = parseIntSafe("impOy", 64);
    const oz = parseIntSafe("impOz", 0);
    const rot = parseIntSafe("impRot", 0);
    const odd = (Math.abs(rot) / 90) % 2 === 1;
    const w = odd ? pendingImportDims[2] : pendingImportDims[0];
    const h = pendingImportDims[1];
    const d = odd ? pendingImportDims[0] : pendingImportDims[2];
    showGhostBox(ox, oy, oz, ox + w - 1, oy + h - 1, oz + d - 1, 0x38bdf8);
}
async function onImportFilePicked(file) {
    if (!file)
        return;
    pendingImportFile = file;
    pendingImportBytes = null;
    pendingImportDims = null;
    const kb = (file.size / 1024).toFixed(1);
    const box = requiredElement("importDropBox", "div");
    box.innerHTML = `<strong style="color:#38bdf8;">${escHtml(file.name)}</strong><br/><span style="font-size:10.5px;color:var(--ink-3);">${kb} KB · 正在读取包围盒以显示 3D 虚影...</span>`;
    try {
        pendingImportBytes = await file.arrayBuffer();
        const res = await fetch(`/api/inspect_schematic_header?filename=${encodeURIComponent(file.name)}`, {
            method: "POST",
            headers: { "Content-Type": "application/octet-stream" },
            body: pendingImportBytes,
        });
        const data = await parseJsonSafe(res);
        if (res.ok && data.ok && data.header && data.header.size) {
            pendingImportDims = data.header.size;
            const sz = pendingImportDims.join("×");
            box.innerHTML = `<strong style="color:#38bdf8;">${escHtml(file.name)}</strong><br/><span style="font-size:10.5px;color:#34d399;">${escHtml(data.header.format)} · 尺寸 ${escHtml(sz)} · 蓝色虚影框已就绪</span>`;
            refreshImportGhost();
        }
        else if (!res.ok) {
            box.innerHTML = `<strong style="color:#38bdf8;">${escHtml(file.name)}</strong><br/><span style="font-size:10.5px;color:#f87171;">${escHtml(data.error || "投影头解析失败")}</span>`;
        }
    }
    catch (e) {
        box.innerHTML = `<strong style="color:#38bdf8;">${escHtml(file.name)}</strong><br/><span style="font-size:10.5px;color:#f87171;">${escHtml(await diagnoseFetchError(e, "读取失败", false))}</span>`;
    }
}
function fillImportFromPin() {
    if (!pickedPtA) {
        showToast("请先用 标点 或 Alt+点击 视口中的任意方块", 2200);
        return;
    }
    requiredElement("impOx", "input").value = String(pickedPtA[0]);
    requiredElement("impOy", "input").value = String(pickedPtA[1]);
    requiredElement("impOz", "input").value = String(pickedPtA[2]);
    refreshImportGhost();
    showToast(`已填入图钉坐标 (${pickedPtA.join(", ")})`, 1600);
}
async function runSchematicImport() {
    if (!pendingImportBytes || !pendingImportFile) {
        showToast("请先选择或拖入一个 .litematic / .schem / .schematic / .nbt 文件", 2400);
        return;
    }
    const btn = requiredElement("btnDoImport", "button");
    btn.disabled = true;
    btn.innerText = "正在解析并写入体素...";
    try {
        const params = new URLSearchParams();
        if (viewingWorldId)
            params.set("world", viewingWorldId);
        params.set("filename", pendingImportFile.name);
        params.set("ox", String(parseIntSafe("impOx", 0)));
        params.set("oy", String(parseIntSafe("impOy", 64)));
        params.set("oz", String(parseIntSafe("impOz", 0)));
        params.set("rotate_y", String(parseIntSafe("impRot", 0)));
        params.set("mirror_x", requiredElement("impMirX", "input").checked ? "true" : "false");
        params.set("mirror_z", requiredElement("impMirZ", "input").checked ? "true" : "false");
        params.set("skip_air", requiredElement("impSkipAir", "input").checked ? "true" : "false");
        params.set("clear_first", requiredElement("impClear", "input").checked ? "true" : "false");
        const res = await fetch(`/api/import_schematic?${params.toString()}`, {
            method: "POST",
            headers: { "Content-Type": "application/octet-stream" },
            body: pendingImportBytes,
        });
        const data = await parseJsonSafe(res);
        if (!res.ok || !data.ok) {
            showToast("导入失败: " + (data.error || "格式不受支持"), 3600);
        }
        else {
            const r = data.report;
            clearGhostPreview();
            const sz = r.size ? `${r.size[0]}×${r.size[1]}×${r.size[2]}` : "";
            showToast(`已导入 ${pendingImportFile.name} (${r.blocks_placed.toLocaleString()} 方块 · ${sz})`, 3600);
            if (r.bounds && r.bounds.length === 6) {
                autoFrame({
                    min_x: r.bounds[0],
                    min_y: r.bounds[1],
                    min_z: r.bounds[2],
                    max_x: r.bounds[3],
                    max_y: r.bounds[4],
                    max_z: r.bounds[5],
                });
            }
            if (minimapOpen)
                refreshMinimap();
        }
    }
    catch (e) {
        showToast(await diagnoseFetchError(e, "导入异常", false), 4200);
    }
    finally {
        btn.disabled = false;
        btn.innerHTML = uiIcon("import") + "导入到当前视口 (Ctrl+Z 可撤销)";
    }
}
// Global Drag-and-Drop for .litematic / .schem / .schematic / .nbt
let dragDepth = 0;
window.addEventListener("dragenter", (e) => {
    if (!e.dataTransfer ||
        !Array.from(e.dataTransfer.types || []).includes("Files"))
        return;
    e.preventDefault();
    dragDepth++;
    requiredElement("dropOverlay", "div").classList.add("open");
});
window.addEventListener("dragover", (e) => {
    if (!e.dataTransfer ||
        !Array.from(e.dataTransfer.types || []).includes("Files"))
        return;
    e.preventDefault();
});
window.addEventListener("dragleave", (e) => {
    if (dragDepth > 0)
        dragDepth--;
    if (dragDepth === 0)
        requiredElement("dropOverlay", "div").classList.remove("open");
});
window.addEventListener("drop", (e) => {
    e.preventDefault();
    dragDepth = 0;
    requiredElement("dropOverlay", "div").classList.remove("open");
    const files = e.dataTransfer?.files;
    const f = files?.[0];
    if (!f)
        return;
    if (/\.jar$/i.test(f.name)) {
        toggleModCard(true);
        importModJarFiles(files ?? null);
    }
    else if (/\.zip$/i.test(f.name)) {
        // Smart auto-detection: Minecraft Resource Pack (.zip with pack.mcmeta or textures/block/) vs Asset Library Pack!
        (async () => {
            try {
                const headBuf = await f
                    .slice(0, Math.min(f.size, 131072))
                    .arrayBuffer();
                const tailStart = Math.max(0, f.size - 131072);
                const tailBuf = await f.slice(tailStart, f.size).arrayBuffer();
                const dec = new TextDecoder("latin1");
                const probe = (dec.decode(headBuf) +
                    "\n" +
                    dec.decode(tailBuf)).toLowerCase();
                if (!libOpen &&
                    (probe.includes("pack.mcmeta") ||
                        probe.includes("textures/block/") ||
                        probe.includes("textures/blocks/"))) {
                    toggleRpCard(true);
                    await uploadResourcePackFiles([f]);
                    return;
                }
            }
            catch (_) { }
            toggleLibCard(true);
            importLibFilesUi(files ?? null);
        })();
    }
    else if (/\.(litematic|schem|schematic|nbt)$/i.test(f.name)) {
        if (libOpen) {
            importLibFilesUi(files ?? null);
        }
        else {
            onImportFilePicked(f);
            toggleImportCard(true);
        }
    }
    else if (/\.(png|jpe?g|webp|bmp)$/i.test(f.name)) {
        onMapartFilePicked(f);
        toggleMapartCard(true);
    }
    else {
        showToast("支持拖入模组 (.jar)、投影 (.litematic/.schem/.schematic/.nbt)、资产包 (.zip) 或地图画图片", 3400);
    }
});
function toggleMinimap(force) {
    minimapOpen = typeof force === "boolean" ? force : !minimapOpen;
    if (minimapOpen)
        closeAllStudioPanels("minimap");
    const card = requiredElement("minimapCard", "aside");
    card.inert = !minimapOpen;
    card.classList.toggle("open", minimapOpen);
    requiredElement("btnMap", "button").classList.toggle("active", minimapOpen);
    if (minimapOpen)
        refreshMinimap();
}
async function refreshMinimap() {
    try {
        const qs = viewingWorldId
            ? `?world=${encodeURIComponent(viewingWorldId)}&size=224&t=${Date.now()}`
            : `?size=224&t=${Date.now()}`;
        const res = await fetch(`/api/minimap.png${qs}`);
        const bh = res.headers.get("X-Minimap-Bounds");
        if (bh) {
            const p = bh.split(",").map(Number);
            if (p.length === 4 && p.every(Number.isFinite))
                minimapBounds = p;
        }
        const blob = await res.blob();
        const img = requiredElement("minimapImg", "img");
        if (minimapObjectUrl)
            URL.revokeObjectURL(minimapObjectUrl);
        minimapObjectUrl = URL.createObjectURL(blob);
        img.src = minimapObjectUrl;
        drawMinimapOverlay();
    }
    catch (_) { }
}
function drawMinimapOverlay() {
    if (!minimapOpen)
        return;
    const ov = requiredElement("minimapOverlay", "canvas");
    const ctx = canvas2d(ov);
    const W = ov.width, H = ov.height;
    ctx.clearRect(0, 0, W, H);
    const [minX, maxX, minZ, maxZ] = minimapBounds;
    const spanX = Math.max(1, maxX - minX);
    const spanZ = Math.max(1, maxZ - minZ);
    const toPx = (wx, wz) => [
        ((wx - minX) / spanX) * W,
        ((wz - minZ) / spanZ) * H,
    ];
    // Draw Region Lock overlays
    for (const r of activeRegions) {
        const [x0, z0] = toPx(r.min_x, r.min_z);
        const [x1, z1] = toPx(r.max_x, r.max_z);
        ctx.strokeStyle = r.color || "#38bdf8";
        ctx.lineWidth = 1.6;
        ctx.strokeRect(x0, z0, Math.max(4, x1 - x0), Math.max(4, z1 - z0));
    }
    // Draw live camera marker
    const [cx, cz] = toPx(controls.target.x, controls.target.z);
    ctx.beginPath();
    ctx.arc(Math.max(4, Math.min(W - 4, cx)), Math.max(4, Math.min(H - 4, cz)), 4.5, 0, Math.PI * 2);
    ctx.fillStyle = "#ffffff";
    ctx.fill();
    ctx.lineWidth = 2;
    ctx.strokeStyle = "#0ea5e9";
    ctx.stroke();
}
function teleportFromMinimap(ev) {
    const rect = requiredElement("minimapWrap", "div").getBoundingClientRect();
    const u = Math.max(0, Math.min(1, (ev.clientX - rect.left) / rect.width));
    const v = Math.max(0, Math.min(1, (ev.clientY - rect.top) / rect.height));
    const [minX, maxX, minZ, maxZ] = minimapBounds;
    const wx = minX + u * (maxX - minX);
    const wz = minZ + v * (maxZ - minZ);
    const offset = camera.position.clone().sub(controls.target);
    controls.target.set(wx, controls.target.y, wz);
    camera.position.set(wx + offset.x, Math.max(85, camera.position.y), wz + offset.z);
    controls.update();
    sendCamPos(true);
    drawMinimapOverlay();
    showToast(`已瞬移至 (${Math.round(wx)}, ${Math.round(wz)})`, 1600);
}
function fmtBlocks(n) {
    if (n >= 1000000)
        return `${(n / 1000000).toFixed(2)}M 方块`;
    if (n >= 1000)
        return `${(n / 1000).toFixed(1)}K 方块`;
    return `${n} 方块`;
}
function renderWorkflowList() {
    const box = requiredElement("wfList", "div");
    requiredElement("wfCount", "span").innerText = `${workflows.length} 个项目`;
    box.innerHTML = "";
    for (const wf of workflows) {
        const isViewing = wf.id === viewingWorldId;
        const statusText = wf.status === "building"
            ? "施工中"
            : wf.status === "saved"
                ? "已保存"
                : "待命";
        const card = document.createElement("div");
        card.className = `wf-card${isViewing ? " viewing" : ""}`;
        card.onclick = () => switchWorkflow(wf.id);
        card.innerHTML = `
      <div class="wf-top">
        <div class="wf-name-wrap">
          <span class="wf-dot ${escHtml(wf.status)}"></span>
          <span class="wf-name" title="${escHtml(wf.title)}">${escHtml(wf.title)}</span>
        </div>
        <span class="wf-badge ${escHtml(wf.status)}">${escHtml(statusText)}</span>
      </div>
      <div class="wf-sub">${escHtml(fmtBlocks(wf.non_air_blocks))}${wf.last_activity ? " · " + escHtml(wf.last_activity) : ""}</div>
      <div class="wf-actions">
        <button class="icon-btn mini-btn" data-click="saveWorkflow" data-click-args="${escAttrJson([wf.id])}" data-stop="1" title="保存工作流" aria-label="保存工作流">${uiIcon("save")}</button>
        <button class="icon-btn mini-btn" data-click="copyMcpUrl" data-click-args="${escAttrJson([wf.id])}" data-stop="1" title="复制工作流 MCP 地址" aria-label="复制工作流 MCP 地址">${uiIcon("link")}</button>
        <button class="mini-btn del" data-click="deleteWorkflow" data-click-args="${escAttrJson([wf.id])}" data-stop="1">删除</button>
      </div>
    `;
        box.appendChild(card);
    }
}
function setDrawerOpen(open) {
    const drawer = requiredElement("wfDrawer", "aside");
    drawer.inert = !open;
    drawer.classList.toggle("open", open);
    const button = requiredElement("brandBtn", "button");
    button.classList.toggle("open", open);
    button.setAttribute("aria-expanded", String(open));
}
function toggleDrawer() {
    setDrawerOpen(!requiredElement("wfDrawer", "aside").classList.contains("open"));
}
canvas.addEventListener("pointerdown", () => setDrawerOpen(false));
async function switchWorkflow(id) {
    if (!id || id === viewingWorldId)
        return;
    await fetch(`/api/workflows/${encodeURIComponent(id)}/select`, {
        method: "POST",
    });
    viewingWorldId = id;
    clearAllChunks();
    connectWs(id);
    renderWorkflowList();
}
async function createWorkflow() {
    const inp = requiredElement("newWfName", "input");
    const title = inp.value.trim() || `Workflow_${workflows.length + 1}`;
    inp.value = "";
    const res = await fetch("/api/workflows", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ title }),
    });
    const data = await res.json();
    if (data.ok) {
        workflows = data.workflows || workflows;
        viewingWorldId = data.world_id;
        clearAllChunks();
        connectWs(data.world_id);
        renderWorkflowList();
        showToast(`已创建并行工作流: ${title}`);
    }
}
async function saveWorkflow(id) {
    const target = id || viewingWorldId;
    if (!target)
        return;
    const res = await fetch(`/api/workflows/${encodeURIComponent(target)}/save`, {
        method: "POST",
    });
    const data = await res.json();
    if (data.ok) {
        workflows = data.workflows || workflows;
        renderWorkflowList();
        showToast(`已保存：${data.saved.title}`);
    }
    else {
        showToast("保存失败: " + (data.error || "未知错误"));
    }
}
function saveCurrentWorkflow() {
    return saveWorkflow(viewingWorldId);
}
async function deleteWorkflow(id) {
    const res = await fetch(`/api/workflows/${encodeURIComponent(id)}`, {
        method: "DELETE",
    });
    const data = await res.json();
    if (data.ok) {
        workflows = data.workflows || [];
        if (viewingWorldId === id) {
            viewingWorldId = data.active_id;
            clearAllChunks();
            connectWs(viewingWorldId);
        }
        renderWorkflowList();
        showToast("已删除工作流");
    }
}
async function copyMcpUrl(id) {
    const url = `http://127.0.0.1:${serverPort}/mcp?world=${encodeURIComponent(id)}`;
    try {
        await navigator.clipboard.writeText(url);
    }
    catch (_) { }
    showToast(`已复制并行工作流 MCP 地址: ?world=${id}`, 3000);
}
async function copyClientConfig(client) {
    const qs = viewingWorldId ? `?world=${viewingWorldId}` : "";
    const httpUrl = `http://127.0.0.1:${serverPort}/mcp${qs}`;
    const sseUrl = `http://127.0.0.1:${serverPort}/sse${qs}`;
    const stdioArgs = ["mcp-stdio", "--port", String(serverPort)];
    if (viewingWorldId)
        stdioArgs.push("--world", viewingWorldId);
    let txt = "";
    let label = client;
    if (client === "http_url") {
        txt = httpUrl;
        label = "Streamable HTTP URL";
    }
    else if (client === "sse_url") {
        txt = sseUrl;
        label = "Legacy SSE URL";
    }
    else if (client === "claude") {
        txt = `claude mcp add --transport http ouranix ${httpUrl}`;
        label = "Claude Code";
    }
    else if (client === "codex") {
        txt = `[mcp_servers.ouranix]\nurl = "${httpUrl}"`;
        label = "Codex CLI";
    }
    else if (client === "gemini") {
        txt = JSON.stringify({ mcpServers: { ouranix: { httpUrl } } }, null, 2);
        label = "Gemini CLI";
    }
    else if (client === "opencode") {
        txt = JSON.stringify({ mcp: { ouranix: { type: "remote", url: httpUrl } } }, null, 2);
        label = "OpenCode";
    }
    else if (client === "vscode") {
        txt = JSON.stringify({ servers: { ouranix: { type: "http", url: httpUrl } } }, null, 2);
        label = "VS Code Copilot";
    }
    else if (client === "cline") {
        txt = JSON.stringify({ mcpServers: { ouranix: { type: "streamableHttp", url: httpUrl } } }, null, 2);
        label = "Cline / Roo Code";
    }
    else if (client === "desktop") {
        txt = JSON.stringify({ mcpServers: { ouranix: { command: "ouranix", args: stdioArgs } } }, null, 2);
        label = "Stdio Bridge";
    }
    else if (client === "cherry") {
        txt = `Streamable HTTP: ${httpUrl}\nSSE: ${sseUrl}`;
        label = "Cherry Studio";
    }
    else {
        txt = JSON.stringify({ mcpServers: { ouranix: { url: httpUrl } } }, null, 2);
        label =
            client === "antigravity" ? "Antigravity" : "Cursor / Windsurf / Trae";
    }
    try {
        await navigator.clipboard.writeText(txt);
    }
    catch (_) { }
    showToast(`已复制 ${label} MCP 配置`, 2600);
}
function setExportMenuOpen(open) {
    requiredElement("exportMenu", "div").classList.toggle("open", open);
    requiredElement("btnExport", "button").setAttribute("aria-expanded", String(open));
}
function setExportStatus(button, status = "") {
    button.disabled = Boolean(status);
    button.setAttribute("aria-busy", String(button.disabled));
    button.title = status || "导出";
    button.setAttribute("aria-label", button.title);
}
function toggleExportMenu(e) {
    e?.stopPropagation();
    setExportMenuOpen(!requiredElement("exportMenu", "div").classList.contains("open"));
}
document.addEventListener("click", () => {
    if (requiredElement("exportMenu", "div").classList.contains("open"))
        setExportMenuOpen(false);
});
let pendingExportAction = null;
let skipExportConfirmSession = false;
function closeExportConfirmModal() {
    pendingExportAction = null;
    optionalElement("exportConfirmBackdrop", "dialog")?.close();
}
async function confirmPendingExport() {
    const skipChk = optionalElement("exportSkipConfirmChk", "input");
    if (skipChk && skipChk.checked)
        skipExportConfirmSession = true;
    const fn = pendingExportAction;
    pendingExportAction = null;
    optionalElement("exportConfirmBackdrop", "dialog")?.close();
    if (typeof fn === "function")
        await fn();
}
async function requestExportWithPreview(format, label, boundsOverride, execFn) {
    setExportMenuOpen(false);
    if (skipExportConfirmSession) {
        await execFn();
        return;
    }
    const bd = optionalElement("exportConfirmBackdrop", "dialog");
    if (!bd) {
        await execFn();
        return;
    }
    const titleEl = optionalElement("exportConfirmTitle", "h3");
    const statsEl = optionalElement("exportConfirmStats", "div");
    const safeEl = optionalElement("exportConfirmSafety", "div");
    const partsEl = optionalElement("exportConfirmParts", "div");
    const imgWrap = optionalElement("exportConfirmImgWrap", "div");
    const skipWrap = optionalElement("exportSkipConfirmWrap", "label");
    const goBtn = optionalElement("btnConfirmExportGo", "button");
    if (imgWrap)
        imgWrap.style.display = "none";
    if (skipWrap)
        skipWrap.style.display = "inline-flex";
    if (goBtn) {
        goBtn.style.display = "inline-flex";
        goBtn.innerHTML = uiIcon("download") + " 确认导出";
    }
    if (titleEl)
        titleEl.innerHTML = `${uiIcon("download")} 导出前确认 · ${escHtml(label)}`;
    if (statsEl)
        statsEl.innerHTML = `<div class="export-stat-card" style="grid-column:span 3;"><span>正在校验世界体积与导出安全状态...</span><strong>...</strong></div>`;
    if (safeEl) {
        safeEl.className = "export-safe-pill";
        safeEl.innerText = "正在检查目标路径、块数与原子写入策略...";
    }
    if (partsEl)
        partsEl.style.display = "none";
    pendingExportAction = execFn;
    bd.showModal();
    try {
        const payload = {
            world_id: viewingWorldId,
            format,
            bounds: boundsOverride ?? undefined,
        };
        const res = await fetch("/api/export/preview", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify(payload),
        });
        const d = await parseJsonSafe(res);
        if (!res.ok || !d.ok)
            throw new Error(d.error || "预览失败");
        const dims = Array.isArray(d.dimensions_whd)
            ? d.dimensions_whd.join("×")
            : "0×0×0";
        if (statsEl) {
            statsEl.innerHTML = [
                `<div class="export-stat-card"><span>紧包围尺寸 (W×H×D)</span><strong>${escHtml(dims)}</strong></div>`,
                `<div class="export-stat-card"><span>非空气方块总数</span><strong>${Number(d.non_air_blocks || 0).toLocaleString()}</strong></div>`,
                `<div class="export-stat-card"><span>方块状态 / 命名部件</span><strong>${Number(d.unique_states || 0)} / ${Number(d.parts_count || 0)}</strong></div>`,
            ].join("");
        }
        const overwriteTag = d.target_exists
            ? `将覆盖已有导出文件 exports/${escHtml(d.target_filename || "")}`
            : `新建导出文件 exports/${escHtml(d.target_filename || "")}`;
        if (safeEl) {
            safeEl.className =
                d.target_exists || d.session_lock_detected
                    ? "export-safe-pill warn"
                    : "export-safe-pill";
            safeEl.innerHTML = `<strong>${overwriteTag}</strong>（MC ${escHtml(d.mc_version || "1.21.11")} · 历史快照 ${Number(d.snapshot_count || 0)} 版）<br/>${escHtml(d.backup_note || "")}`;
        }
        if (partsEl && Array.isArray(d.parts_sample) && d.parts_sample.length > 0) {
            partsEl.style.display = "block";
            partsEl.innerHTML = `包含命名部件：<code>${d.parts_sample
                .map(escHtml)
                .join("</code> · <code>")}</code>${d.parts_count > d.parts_sample.length ? ` 等 ${d.parts_count} 项` : ""}`;
        }
    }
    catch (e) {
        if (safeEl) {
            safeEl.className = "export-safe-pill warn";
            safeEl.innerText = "预检信息读取失败（仍可继续导出）: " + errorMessage(e);
        }
    }
}
function showExportedImagePreview(title, metaHtml, previewUrl, downloadUrl, filename) {
    const bd = optionalElement("exportConfirmBackdrop", "dialog");
    const titleEl = optionalElement("exportConfirmTitle", "h3");
    const statsEl = optionalElement("exportConfirmStats", "div");
    const safeEl = optionalElement("exportConfirmSafety", "div");
    const partsEl = optionalElement("exportConfirmParts", "div");
    const imgWrap = optionalElement("exportConfirmImgWrap", "div");
    const imgEl = optionalElement("exportConfirmImg", "img");
    const skipWrap = optionalElement("exportSkipConfirmWrap", "label");
    const goBtn = optionalElement("btnConfirmExportGo", "button");
    if (!bd || !imgEl)
        return;
    if (titleEl)
        titleEl.innerHTML = `${uiIcon("camera")} ${escHtml(title)}`;
    if (statsEl)
        statsEl.innerHTML = metaHtml;
    if (safeEl) {
        safeEl.className = "export-safe-pill";
        safeEl.innerHTML = `已保存至 <code>exports/${escHtml(filename)}</code>，已开始下载。`;
    }
    if (partsEl)
        partsEl.style.display = "none";
    if (imgWrap)
        imgWrap.style.display = "flex";
    imgEl.src = previewUrl;
    if (skipWrap)
        skipWrap.style.display = "none";
    pendingExportAction = () => {
        const a = document.createElement("a");
        a.href = downloadUrl;
        a.download = filename;
        a.click();
    };
    if (goBtn) {
        goBtn.style.display = "inline-flex";
        goBtn.innerHTML = uiIcon("download") + " 再次下载 PNG";
    }
    bd.showModal();
}
async function exportShowcaseCardPng() {
    setExportMenuOpen(false);
    const btn = optionalElement("btnExport", "button");
    if (btn) {
        setExportStatus(btn, "正在渲染作品卡...");
    }
    showToast("正在离线渲染高清作品卡 (.png)...", 2600);
    try {
        const res = await fetch("/api/render/card", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({
                world_id: viewingWorldId,
                title: optionalElement("activeTitle", "span")?.innerText || undefined,
            }),
        });
        const data = await parseJsonSafe(res);
        if (!res.ok || !data.ok)
            throw new Error(data.error || "生成作品卡失败");
        const c = data.card || {};
        const dims = Array.isArray(c.dimensions_whd)
            ? c.dimensions_whd.join("×")
            : "";
        const a = document.createElement("a");
        a.href = data.download_url;
        a.download = data.filename;
        a.click();
        const budgetSummary = c.defect_budget_summary ||
            `结构：${Number(c.blocking_count || 0)} 项阻断 / ${Number(c.advisory_count || 0)} 项建议`;
        const budgetItems = Array.isArray(c.defect_budget_items)
            ? c.defect_budget_items
            : [];
        const budgetDetailHtml = budgetItems.length
            ? `<div style="grid-column:1/-1;font-size:11px;color:var(--ink-2);line-height:1.5;padding:6px 10px;background:rgba(15,23,42,0.55);border-radius:6px;border:1px solid rgba(148,163,184,0.16);">${budgetItems
                .map((it) => `<div>· ${escHtml(String(it))}</div>`)
                .join("")}</div>`
            : "";
        showToast(`作品卡已导出: ${data.filename} (${budgetSummary})`, 3600);
        showExportedImagePreview("作品卡已生成 (.png)", `<div class="export-stat-card"><span>尺寸 (W×H×D)</span><strong>${escHtml(dims)}</strong></div>` +
            `<div class="export-stat-card"><span>非空气方块</span><strong>${Number(c.non_air_blocks || 0).toLocaleString()}</strong></div>` +
            `<div class="export-stat-card"><span>结构状态</span><strong>${escHtml(budgetSummary.replace(/^结构：/, ""))}</strong></div>` +
            budgetDetailHtml, data.preview_url, data.download_url, data.filename);
    }
    catch (e) {
        showToast("导出作品卡失败: " + errorMessage(e), 3800);
    }
    finally {
        if (btn) {
            setExportStatus(btn);
        }
    }
}
async function exportCutawayPlanPng() {
    setExportMenuOpen(false);
    const btn = optionalElement("btnExport", "button");
    if (btn) {
        setExportStatus(btn, "正在生成剖面图...");
    }
    const clipEnabled = !!optionalElement("clipEnableChk", "input")?.checked;
    const clipSlider = optionalElement("clipYMax", "input");
    const clipYVal = clipEnabled && clipSlider ? Number(clipSlider.value) : undefined;
    showToast("正在渲染带尺寸标注与比例尺的水平剖面图 (.png)...", 2600);
    try {
        const res = await fetch("/api/render/cutaway", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({
                world_id: viewingWorldId,
                title: optionalElement("activeTitle", "span")?.innerText || undefined,
                clip_y: Number.isFinite(clipYVal) ? clipYVal : undefined,
                view: "top",
            }),
        });
        const data = await parseJsonSafe(res);
        if (!res.ok || !data.ok)
            throw new Error(data.error || "生成剖面图失败");
        const c = data.cutaway || {};
        const dims = Array.isArray(c.dimensions_whd)
            ? c.dimensions_whd.join("×")
            : "";
        const a = document.createElement("a");
        a.href = data.download_url;
        a.download = data.filename;
        a.click();
        showToast(`带尺寸剖面图已导出: ${data.filename} (Y <= ${c.clip_y})`, 3600);
        showExportedImagePreview(`带尺寸剖面图已生成 (Y <= ${c.clip_y})`, `<div class="export-stat-card"><span>剖切高度 Y</span><strong>Y <= ${escHtml(String(c.clip_y ?? ""))}</strong></div>` +
            `<div class="export-stat-card"><span>建筑尺寸 (W×H×D)</span><strong>${escHtml(dims)}</strong></div>` +
            `<div class="export-stat-card"><span>投影模式</span><strong>正交平面 + 比例尺</strong></div>`, data.preview_url, data.download_url, data.filename);
    }
    catch (e) {
        showToast("导出剖面图失败: " + errorMessage(e), 3800);
    }
    finally {
        if (btn) {
            setExportStatus(btn);
        }
    }
}
async function exportWorld() {
    await requestExportWithPreview("zip", "MC 存档 (.zip)", null, async () => {
        const btn = requiredElement("btnExport", "button");
        setExportStatus(btn, "正在打包存档...");
        try {
            const res = await fetch("/api/export", {
                method: "POST",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify({ world_id: viewingWorldId }),
            });
            const data = await res.json();
            if (data.error)
                throw new Error(data.error);
            showToast(`存档导出完成: ${data.export.zip_mb} MB (H${data.export.world_height} · 纯虚空外围)`, 3600);
            const a = document.createElement("a");
            a.href = data.download_url;
            a.download = data.export.zip_filename;
            a.click();
        }
        catch (e) {
            showToast("导出失败: " + errorMessage(e), 3600);
        }
        finally {
            setExportStatus(btn);
        }
    });
}
async function exportSchematicFormat(fmt, boundsOverride = null) {
    await requestExportWithPreview(fmt, `.${fmt} 投影文件`, boundsOverride, async () => {
        const btn = requiredElement("btnExport", "button");
        setExportStatus(btn, `导出 .${fmt}...`);
        try {
            const ep = fmt === "litematic"
                ? "/api/export_litematic"
                : fmt === "schematic"
                    ? "/api/export_schematic"
                    : "/api/export_schem";
            const payload = {
                world_id: viewingWorldId,
                bounds: boundsOverride ?? undefined,
                name: boundsOverride
                    ? (requiredElement("activeTitle", "span").innerText || "Ouranix") +
                        "_Crop"
                    : undefined,
            };
            const res = await fetch(ep, {
                method: "POST",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify(payload),
            });
            const data = await res.json();
            if (!res.ok || data.error)
                throw new Error(data.error || "导出失败");
            const meta = data.litematic || data.schematic || data.schem;
            if (!meta)
                throw new Error("导出结果缺少文件信息");
            const tag = boundsOverride ? "选区抠图" : "紧边界导出";
            showToast(`${tag}完成: ${meta.filename} (${meta.dimensions.join("×")} · ${meta.size_kb} KB)`, 3800);
            const a = document.createElement("a");
            a.href = data.download_url;
            a.download = meta.filename;
            a.click();
        }
        catch (e) {
            showToast(`导出 .${fmt} 失败: ` + errorMessage(e), 3600);
        }
        finally {
            setExportStatus(btn);
        }
    });
}
// ============================================================================
// PRO v0.11.0: 3D GLB Mesh Export + Survival BOM + Auto-Build Datapack + 3D Voxel Brush
// ============================================================================
async function exportGlbModel() {
    await requestExportWithPreview("glb", "3D 模型 (.glb)", null, async () => {
        const btn = requiredElement("btnExport", "button");
        setExportStatus(btn, "导出 .glb...");
        try {
            const res = await fetch("/api/export_glb", {
                method: "POST",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify({ world_id: viewingWorldId, center_origin: true }),
            });
            const data = await parseJsonSafe(res);
            if (!res.ok || !data.ok)
                throw new Error(data.error || "导出 .glb 失败");
            const r = data.result;
            const kb = Math.round((r.file_size_bytes || 0) / 1024);
            showToast(`3D 模型已导出: ${r.filename} (${r.triangles.toLocaleString()} 三角面 · ${kb} KB · Blender/UE5 直开!)`, 4500);
            const a = document.createElement("a");
            a.href = data.download_url;
            a.download = r.filename;
            a.click();
        }
        catch (e) {
            showToast("导出 .glb 失败: " + errorMessage(e), 3800);
        }
        finally {
            setExportStatus(btn);
        }
    });
}
let lastBomReport = null;
async function openBomModal() {
    setExportMenuOpen(false);
    requiredElement("bomBackdrop", "dialog").showModal();
    requiredElement("bomTableBody", "tbody").innerHTML = `<tr><td colspan="6" style="text-align:center;color:var(--ink-3);padding:20px;">正在统计全图生存材料与潜影盒数量...</td></tr>`;
    try {
        const qs = viewingWorldId
            ? `?world=${encodeURIComponent(viewingWorldId)}`
            : "";
        const res = await fetch(`/api/material_list${qs}`);
        const data = await parseJsonSafe(res);
        if (!res.ok || !data.ok)
            throw new Error(data.error || "读取材料表失败");
        lastBomReport = data.report;
        requiredElement("bomTotBlocks", "strong").innerText = (lastBomReport.total_blocks || 0).toLocaleString();
        requiredElement("bomTotItems", "strong").innerText = (lastBomReport.total_items || 0).toLocaleString();
        requiredElement("bomTotStacks", "strong").innerText = `${(lastBomReport.total_stacks || 0).toLocaleString()} 组`;
        requiredElement("bomTotShulkers", "strong").innerText = `${(lastBomReport.total_shulker_boxes || 0).toLocaleString()} 盒`;
        renderBomTable();
    }
    catch (e) {
        requiredElement("bomTableBody", "tbody").innerHTML = `<tr><td colspan="6" style="text-align:center;color:#fca5a5;padding:20px;">加载失败: ${escHtml(errorMessage(e))}</td></tr>`;
    }
}
function closeBomModal() {
    requiredElement("bomBackdrop", "dialog").close();
}
function renderBomTable() {
    const body = optionalElement("bomTableBody", "tbody");
    if (!body || !lastBomReport)
        return;
    const q = (optionalElement("bomFilterInp", "input")?.value || "")
        .trim()
        .toLowerCase();
    const rows = (lastBomReport.items || []).filter((it) => !q ||
        it.item_id.toLowerCase().includes(q) ||
        it.display_name.toLowerCase().includes(q));
    if (!rows.length) {
        body.innerHTML = `<tr><td colspan="6" style="text-align:center;color:var(--ink-3);padding:18px;">没有匹配的材料记录</td></tr>`;
        return;
    }
    body.innerHTML = rows
        .map((it, i) => {
        const parts = [];
        if (it.shulker_boxes > 0)
            parts.push(`<strong style="color:#fde68a;">${it.shulker_boxes}盒</strong>`);
        if (it.stacks > 0)
            parts.push(`${it.stacks}组`);
        if (it.remainder > 0 || !parts.length)
            parts.push(`${it.remainder}个`);
        const modTag = it.is_modded ? `<span class="bom-mod-tag">MOD</span>` : "";
        return `<tr>
      <td style="font-family:var(--mono);color:var(--ink-3);">${i + 1}</td>
      <td>${escHtml(it.display_name)}${modTag}</td>
      <td style="font-family:var(--mono);font-size:10.5px;color:#93c5fd;">${escHtml(it.item_id)}</td>
      <td style="font-family:var(--mono);text-align:right;font-weight:700;">${it.count.toLocaleString()}</td>
      <td style="font-family:var(--mono);">${parts.join(" + ")}</td>
      <td style="font-size:10.5px;color:var(--ink-3);">${escHtml(it.note || "")}</td>
    </tr>`;
    })
        .join("");
}
async function downloadBom(fmt) {
    try {
        const res = await fetch("/api/export_bom", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ world_id: viewingWorldId, format: fmt }),
        });
        const data = await parseJsonSafe(res);
        if (!res.ok || !data.ok)
            throw new Error(data.error || "导出失败");
        showToast(`已导出材料清单: ${data.filename}`, 3200);
        const a = document.createElement("a");
        a.href = data.download_url;
        a.download = data.filename;
        a.click();
    }
    catch (e) {
        showToast("导出材料清单失败: " + errorMessage(e), 3200);
    }
}
function openDatapackModal() {
    setExportMenuOpen(false);
    const curVer = optionalElement("mcVerSel", "select")?.value || "1.21.11";
    const dpSel = optionalElement("dpVerSel", "select");
    if (dpSel)
        dpSel.value = curVer;
    requiredElement("dpResultBox", "div").style.display = "none";
    requiredElement("dpBackdrop", "dialog").showModal();
}
function closeDatapackModal() {
    requiredElement("dpBackdrop", "dialog").close();
}
async function runExportDatapack() {
    const btn = requiredElement("btnExportDp", "button");
    const box = requiredElement("dpResultBox", "div");
    btn.disabled = true;
    btn.innerText = "正在编译 .mcfunction...";
    try {
        const res = await fetch("/api/export_datapack", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({
                world_id: viewingWorldId,
                mc_version: requiredElement("dpVerSel", "select").value,
                blocks_per_tick: Number(requiredElement("dpSpeedSel", "select").value || 128),
                order: requiredElement("dpOrderSel", "select").value || "auto",
                sound_fx: !!requiredElement("dpSoundChk", "input").checked,
            }),
        });
        const data = await parseJsonSafe(res);
        if (!res.ok || !data.ok)
            throw new Error(data.error || "生成数据包失败");
        const r = data.result;
        box.style.display = "block";
        box.innerHTML = `已生成 <strong>${escHtml(r.filename)}</strong> (MC ${escHtml(r.mc_version)} · pack_format ${escHtml(r.pack_format)})<br/>
      共 ${r.total_blocks.toLocaleString()} 方块 → RLE 压缩为 ${r.total_commands.toLocaleString()} 条指令 (${r.total_batches} 帧 · 预计 ~${r.estimated_duration_sec} 秒 · 顺序: ${escHtml(r.order_used)})<br/>
      游戏内命令：<code>/reload</code> → <code>/function ouranix:build_start</code>（暂停 <code>build_pause</code> / 瞬间建成 <code>build_instant</code>）`;
        showToast(`自动生长数据包已下载: ${r.filename}`, 4200);
        const a = document.createElement("a");
        a.href = data.download_url;
        a.download = r.filename;
        a.click();
    }
    catch (e) {
        showToast("生成数据包失败: " + errorMessage(e), 3600);
    }
    finally {
        btn.disabled = false;
        btn.innerHTML = uiIcon("bolt") + "生成并下载数据包 (.zip)";
    }
}
// ============================================================================
// Clean Left-Rail Mutual-Exclusion Workspace Manager + Single-File HTML Export
// + Axiom-Lite Brush/Symmetry/Paint/Overgrowth/Selection + 2D Plan & Heightmap!
// ============================================================================
let clipOpen = false;
let perturbOpen = false;
let auditOpen = false;
let _hydratingUserConfig = false;
let perturbConfig = {
    enabled: true,
    intensity: 0.45,
    intensity_pct: 45,
    leave_blank_prob: 0.56,
    max_slots: 2,
    intensity_label: "balanced (均衡)",
};
let rpOpen = false;
let clipWorldBounds = {
    min_x: -64,
    max_x: 64,
    min_y: 0,
    max_y: 128,
    min_z: -64,
    max_z: 64,
};
function closeAllStudioPanels(except = "") {
    setDrawerOpen(false);
    if (except !== "arch" && archOpen)
        toggleArchDock(false);
    if (except !== "display" && displayOpen)
        toggleDisplayDock(false);
    if (except !== "variants" && variantOpen)
        toggleVariantDock(false);
    if (except !== "perturb" && perturbOpen)
        togglePerturbDock(false);
    if (except !== "audit" && auditOpen)
        toggleAuditDock(false);
    if (except !== "measure" && measureMode)
        toggleMeasureMode(false);
    if (except !== "brush" && brushMode)
        toggleBrushMode(false);
    if (except !== "pin" && pinMode)
        togglePinMode(false);
    if (except !== "clip" && clipOpen)
        toggleClipDock(false);
    if (except !== "parts" && partsHistoryCtl?.isOpen())
        partsHistoryCtl.togglePartsDock(false);
    if (except !== "rp" && rpOpen)
        toggleRpCard(false);
    if (except !== "import" && importOpen)
        toggleImportCard(false);
    if (except !== "mapart" && mapartOpen)
        toggleMapartCard(false);
    if (except !== "mod" && modOpen)
        toggleModCard(false);
    if (except !== "lib" && libOpen)
        toggleLibCard(false);
    if (except !== "minimap" && minimapOpen)
        toggleMinimap(false);
}
// ============================================================================
// Lego-Style Single-File Layer-by-Layer Build Blueprint Manual (.html) Exporter
// ============================================================================
async function exportBlueprintHtml() {
    const ptA = brushSelA || pickedPtA;
    const ptB = brushSelB || pickedPtB;
    const bounds = ptA && ptB ? boxFromCorners(ptA, ptB) : null;
    await requestExportWithPreview("blueprint_html", "乐高式逐层建造说明书 (.html)", bounds, async () => {
        const btn = optionalElement("btnExport", "button");
        if (btn) {
            setExportStatus(btn, "生成逐层说明书...");
        }
        try {
            const payload = {
                world_id: viewingWorldId,
                bounds: bounds ?? undefined,
            };
            const res = await fetch("/api/export_blueprint_html", {
                method: "POST",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify(payload),
            });
            const data = await parseJsonSafe(res);
            if (!res.ok || !data.ok)
                throw new Error(data.error || "导出逐层建造说明书失败");
            const r = data.result;
            const kb = Math.round((r.file_size_bytes || 0) / 1024);
            showToast(`乐高式逐层建造说明书已导出: ${r.filename} (${r.layer_count} 层 · ${kb} KB · 离线双击照着盖!)`, 5000);
            const a = document.createElement("a");
            a.href = data.download_url;
            a.download = r.filename;
            a.click();
        }
        catch (e) {
            showToast("导出逐层说明书失败: " + errorMessage(e), 3800);
        }
        finally {
            if (btn) {
                setExportStatus(btn);
            }
        }
    });
}
// ============================================================================
// Real-Time WebGL2 3D Section Box Clipping Plane Controller (X / Y / Z)
// ============================================================================
function syncClipBoundsFromWorld(b) {
    if (!b)
        return;
    const prev = clipWorldBounds;
    clipWorldBounds = {
        min_x: b.min_x,
        max_x: b.max_x + 1,
        min_y: b.min_y,
        max_y: b.max_y + 1,
        min_z: b.min_z,
        max_z: b.max_z + 1,
    };
    const ySl = optionalElement("clipYMax", "input");
    const xSl = optionalElement("clipXMax", "input");
    const zSl = optionalElement("clipZMax", "input");
    if (!ySl || !xSl || !zSl)
        return;
    const wasFullY = Number(ySl.value) >= prev.max_y;
    const wasFullX = Number(xSl.value) >= prev.max_x;
    const wasFullZ = Number(zSl.value) >= prev.max_z;
    ySl.min = String(clipWorldBounds.min_y);
    ySl.max = String(clipWorldBounds.max_y);
    if (wasFullY ||
        Number(ySl.value) > clipWorldBounds.max_y ||
        Number(ySl.value) < clipWorldBounds.min_y) {
        ySl.value = String(clipWorldBounds.max_y);
    }
    xSl.min = String(clipWorldBounds.min_x);
    xSl.max = String(clipWorldBounds.max_x);
    if (wasFullX ||
        Number(xSl.value) > clipWorldBounds.max_x ||
        Number(xSl.value) < clipWorldBounds.min_x) {
        xSl.value = String(clipWorldBounds.max_x);
    }
    zSl.min = String(clipWorldBounds.min_z);
    zSl.max = String(clipWorldBounds.max_z);
    if (wasFullZ ||
        Number(zSl.value) > clipWorldBounds.max_z ||
        Number(zSl.value) < clipWorldBounds.min_z) {
        zSl.value = String(clipWorldBounds.max_z);
    }
    applyClipUniforms();
}
function toggleClipDock(force) {
    clipOpen = typeof force === "boolean" ? force : !clipOpen;
    if (clipOpen)
        closeAllStudioPanels("clip");
    optionalElement("clipDock", "aside")?.classList.toggle("open", clipOpen);
    optionalElement("btnClip", "button")?.classList.toggle("active", clipOpen);
    if (clipOpen) {
        showToast("拖动 Y 高度滑块即可实时切开屋顶，透视室内每一层！", 2400);
    }
}
function onClipSliderInput() {
    const chk = optionalElement("clipEnableChk", "input");
    if (chk && !chk.checked)
        chk.checked = true;
    applyClipUniforms();
}
function stepClipY(delta) {
    const sl = optionalElement("clipYMax", "input");
    const chk = optionalElement("clipEnableChk", "input");
    if (!sl)
        return;
    if (chk && !chk.checked)
        chk.checked = true;
    const next = Math.max(Number(sl.min), Math.min(Number(sl.max), Number(sl.value) + delta));
    sl.value = String(next);
    applyClipUniforms();
}
function resetClipPlane() {
    const chk = optionalElement("clipEnableChk", "input");
    if (chk)
        chk.checked = false;
    const ySl = optionalElement("clipYMax", "input");
    const xSl = optionalElement("clipXMax", "input");
    const zSl = optionalElement("clipZMax", "input");
    if (ySl)
        ySl.value = ySl.max;
    if (xSl)
        xSl.value = xSl.max;
    if (zSl)
        zSl.value = zSl.max;
    applyClipUniforms();
}
function applyClipUniforms() {
    const enabled = !!optionalElement("clipEnableChk", "input")?.checked;
    const yMax = Number(optionalElement("clipYMax", "input")?.value ?? clipWorldBounds.max_y);
    const xMax = Number(optionalElement("clipXMax", "input")?.value ?? clipWorldBounds.max_x);
    const zMax = Number(optionalElement("clipZMax", "input")?.value ?? clipWorldBounds.max_z);
    const yLbl = optionalElement("clipYReadout", "strong");
    const xLbl = optionalElement("clipXVal", "span");
    const zLbl = optionalElement("clipZVal", "span");
    if (yLbl)
        yLbl.innerText =
            enabled && yMax < clipWorldBounds.max_y ? `Y ≤ ${yMax}` : "全显";
    if (xLbl)
        xLbl.innerText =
            enabled && xMax < clipWorldBounds.max_x ? String(xMax) : "全";
    if (zLbl)
        zLbl.innerText =
            enabled && zMax < clipWorldBounds.max_z ? String(zMax) : "全";
    const ev = enabled ? 1.0 : 0.0;
    sharedUniforms.uClipEnabled.value = ev;
    sharedUniforms.uClipMin.value.set(-1e6, -1e6, -1e6);
    sharedUniforms.uClipMax.value.set(xMax + 0.01, yMax + 0.01, zMax + 0.01);
    matShadowDepth.uniforms.uClipEnabled.value = ev;
    matShadowDepth.uniforms.uClipMin.value.copy(sharedUniforms.uClipMin.value);
    matShadowDepth.uniforms.uClipMax.value.copy(sharedUniforms.uClipMax.value);
    // Switch opaque chunks to DoubleSide while sliced so cut rooms show crisp solid interior walls!
    const wantSide = enabled ? THREE.DoubleSide : THREE.FrontSide;
    if (matOpaque.side !== wantSide) {
        matOpaque.side = wantSide;
        matOpaque.needsUpdate = true;
    }
}
// ============================================================================
// Custom Minecraft Resource Pack (.zip) HD Hot-Swap Controller
// ============================================================================
function updateRpBadgeUi(activeInfo) {
    const b = optionalElement("rpBadge", "span");
    if (!b)
        return;
    if (activeInfo && activeInfo.tile_px) {
        b.innerText = `${activeInfo.tile_px}×`;
        b.style.display = "inline-flex";
    }
    else {
        b.style.display = "none";
    }
}
function renderRpPanelData(d) {
    if (!d)
        return;
    const act = d.active;
    updateRpBadgeUi(act);
    const icon = optionalElement("rpIconImg", "img");
    const nm = optionalElement("rpActiveName", "div");
    const ds = optionalElement("rpActiveDesc", "div");
    const btnV = optionalElement("btnRpVanilla", "button");
    if (act) {
        if (icon) {
            if (act.icon_data_url) {
                icon.src = act.icon_data_url;
                icon.style.display = "block";
            }
            else {
                icon.style.display = "none";
            }
        }
        if (nm)
            nm.innerText = `${act.name} (${act.tile_px}×${act.tile_px} HD)`;
        if (ds)
            ds.innerText = `${act.description} · 已替换 ${act.replaced_tiles}/${act.total_vanilla_tiles} 贴图（同步 Ouranix Studio + GPU + GLB/HTML）`;
        if (btnV)
            btnV.style.display = "inline-block";
    }
    else {
        if (icon)
            icon.style.display = "none";
        if (nm)
            nm.innerText = "原版默认 16× 材质";
        if (ds)
            ds.innerText =
                "支持拖入 Faithful 32× / Mizuno's / Conquest / 国风古建 .zip，免重启热切换全链路材质";
        if (btnV)
            btnV.style.display = "none";
    }
    const list = optionalElement("rpSavedList", "div");
    if (!list)
        return;
    const packs = d.packs || [];
    if (!packs.length) {
        list.innerHTML =
            '<div style="font-size:11px;color:var(--ink-3);padding:6px;">尚未保存任何资源包 · 拖入 .zip 即可自动保存并热切换</div>';
        return;
    }
    list.innerHTML = packs
        .map((p) => `
    <div class="pin-item" style="justify-content:space-between;align-items:center;">
      <div style="min-width:0;flex:1;">
        <div style="font-weight:600;color:${p.active ? "#7dd3fc" : "var(--ink)"};overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">${p.active ? "" : ""}${escHtml(p.filename)}</div>
        <div style="font-size:10px;color:var(--ink-3);font-family:var(--mono);">${p.size_kb} KB</div>
      </div>
      <div style="display:flex;gap:4px;">
        ${p.active
        ? '<button class="mini-btn" data-click="activateResourcePack" data-click-args="[&quot;&quot;]">卸下</button>'
        : `<button class="mini-btn" data-click="activateResourcePack" data-click-args="${escAttrJson([p.filename])}">应用</button>`}
        <a class="mini-btn" style="text-decoration:none;" href="/api/resource_pack/download/${encodeURIComponent(p.filename)}" download="${escHtml(p.filename)}">⬇</a>
        <button class="mini-btn del" data-click="deleteResourcePack" data-click-args="${escAttrJson([p.filename])}">删</button>
      </div>
    </div>
  `)
        .join("");
}
async function refreshResourcePacksPanel() {
    try {
        const res = await fetch("/api/resource_packs");
        const data = await parseJsonSafe(res);
        if (res.ok && data.ok)
            renderRpPanelData(data.data);
    }
    catch (_) { }
}
function toggleRpCard(force) {
    rpOpen = typeof force === "boolean" ? force : !rpOpen;
    if (rpOpen)
        closeAllStudioPanels("rp");
    optionalElement("rpCard", "aside")?.classList.toggle("open", rpOpen);
    optionalElement("btnRp", "button")?.classList.toggle("active", rpOpen);
    if (rpOpen)
        refreshResourcePacksPanel();
}
async function uploadResourcePackFiles(files) {
    const f = files && files[0];
    if (!f)
        return;
    showToast(`正在解析资源包 ${f.name} 并重绘 HD 图集...`, 3000);
    try {
        const buf = await f.arrayBuffer();
        const res = await fetch(`/api/resource_pack/upload?filename=${encodeURIComponent(f.name)}`, {
            method: "POST",
            headers: { "Content-Type": "application/octet-stream" },
            body: buf,
        });
        const data = await parseJsonSafe(res);
        if (!res.ok || !data.ok)
            throw new Error(data.error || "资源包导入失败");
        renderRpPanelData(data.data);
        reloadAtlasTexture(data.atlas_version, data.atlas_grid_cols, true);
        const rp = data.resource_pack;
        showToast(`资源包「${rp.name}」(${rp.tile_px}× HD · ${rp.replaced_tiles} 张贴图) 已全链路热生效！`, 4200);
    }
    catch (e) {
        showToast("资源包加载失败: " + errorMessage(e), 4000);
    }
}
async function uploadResourcePackLocal() {
    const inp = optionalElement("rpLocalPath", "input");
    const lp = (inp?.value || "").trim();
    if (!lp) {
        showToast("请先输入 resourcepacks/ 目录内的 .zip 文件名", 2200);
        return;
    }
    showToast("正在读取本地资源包并重绘 HD 图集...", 3000);
    try {
        const res = await fetch(`/api/resource_pack/upload?local_path=${encodeURIComponent(lp)}`, { method: "POST" });
        const data = await parseJsonSafe(res);
        if (!res.ok || !data.ok)
            throw new Error(data.error || "加载失败");
        if (inp)
            inp.value = "";
        renderRpPanelData(data.data);
        reloadAtlasTexture(data.atlas_version, data.atlas_grid_cols, true);
        const rp = data.resource_pack;
        showToast(`资源包「${rp.name}」(${rp.tile_px}× HD) 已热生效！`, 4200);
    }
    catch (e) {
        showToast("本地资源包加载失败: " + errorMessage(e), 4000);
    }
}
async function activateResourcePack(filename) {
    try {
        const res = await fetch("/api/resource_pack/activate", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ filename }),
        });
        const data = await parseJsonSafe(res);
        if (!res.ok || !data.ok)
            throw new Error(data.error || "切换失败");
        renderRpPanelData(data.data);
        reloadAtlasTexture(data.atlas_version, data.atlas_grid_cols, true);
        showToast(filename ? `已切换至资源包 ${filename}` : "↩ 已恢复原版 16× 默认材质", 2800);
    }
    catch (e) {
        showToast("切换资源包失败: " + errorMessage(e), 3400);
    }
}
async function deleteResourcePack(filename) {
    try {
        const res = await fetch(`/api/resource_pack/${encodeURIComponent(filename)}`, { method: "DELETE" });
        const data = await parseJsonSafe(res);
        if (!res.ok || !data.ok)
            throw new Error(data.error || "删除失败");
        renderRpPanelData(data.data);
        reloadAtlasTexture(data.atlas_version, data.atlas_grid_cols, true);
        showToast(`已删除资源包 ${filename}`, 2200);
    }
    catch (e) {
        showToast("删除资源包失败: " + errorMessage(e), 3200);
    }
}
async function exportShowcaseHtml() {
    await requestExportWithPreview("html", "单文件交互 3D 展厅 (.html)", null, async () => {
        const btn = requiredElement("btnExport", "button");
        setExportStatus(btn, "打包 3D 展厅...");
        try {
            const res = await fetch("/api/export_html", {
                method: "POST",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify({ world_id: viewingWorldId }),
            });
            const data = await parseJsonSafe(res);
            if (!res.ok || !data.ok)
                throw new Error(data.error || "导出交互展厅失败");
            const r = data.result;
            const kb = Math.round((r.file_size_bytes || 0) / 1024);
            showToast(`离线单文件 3D 展厅已导出: ${r.filename} (${kb} KB，可离线浏览)`, 4800);
            const a = document.createElement("a");
            a.href = data.download_url;
            a.download = r.filename;
            a.click();
        }
        catch (e) {
            showToast("导出 3D 展厅失败: " + errorMessage(e), 3800);
        }
        finally {
            setExportStatus(btn);
        }
    });
}
// Interactive Axiom-Lite 3D Voxel Sculpt Brush & Selection Transform State
let brushMode = false;
let brushPanelTab = "sculpt";
let brushTool = "place";
let brushBlock = "minecraft:stone_bricks";
let brushHoverPt = null;
let brushSearchTimer;
let brushSymOrigin = [0, 0];
let brushPickingSym = false;
let brushPickingSel = null; // null | 'A' | 'B'
let brushSelA = null;
let brushSelB = null;
let symGuideGroup = new THREE.Group();
scene.add(symGuideGroup);
const PAINT_PRESETS = {
    castle_stone: [
        { block: "stone_bricks", weight: 0.45 },
        { block: "mossy_stone_bricks", weight: 0.25 },
        { block: "cracked_stone_bricks", weight: 0.2 },
        { block: "cobblestone", weight: 0.1 },
    ],
    deepslate_dark: [
        { block: "deepslate_bricks", weight: 0.42 },
        { block: "cracked_deepslate_bricks", weight: 0.24 },
        { block: "deepslate_tiles", weight: 0.22 },
        { block: "cobbled_deepslate", weight: 0.12 },
    ],
    warm_wood: [
        { block: "oak_planks", weight: 0.44 },
        { block: "spruce_planks", weight: 0.32 },
        { block: "stripped_oak_wood", weight: 0.24 },
    ],
    sandstone_ruin: [
        { block: "smooth_sandstone", weight: 0.48 },
        { block: "sandstone", weight: 0.3 },
        { block: "cut_sandstone", weight: 0.22 },
    ],
};
function triggerUndo() {
    return triggerHistory("undo");
}
function triggerRedo() {
    return triggerHistory("redo");
}
function setBrushPanelTab(tab) {
    brushPanelTab = tab;
    optionalElement("btabSculpt", "button")?.classList.toggle("active", tab === "sculpt");
    optionalElement("btabGradient", "button")?.classList.toggle("active", tab === "gradient");
    optionalElement("btabSelect", "button")?.classList.toggle("active", tab === "select");
    optionalElement("btabDebug", "button")?.classList.toggle("active", tab === "debug");
    optionalElement("btabLoft", "button")?.classList.toggle("active", tab === "loft");
    const ps = optionalElement("brushPanelSculpt", "div");
    const pg = optionalElement("brushPanelGradient", "div");
    const px = optionalElement("brushPanelSelect", "div");
    const pd = optionalElement("brushPanelDebug", "div");
    const pl = optionalElement("brushPanelLoft", "div");
    if (ps)
        ps.style.display = tab === "sculpt" ? "flex" : "none";
    if (pg)
        pg.style.display = tab === "gradient" ? "flex" : "none";
    if (px)
        px.style.display = tab === "select" ? "flex" : "none";
    if (pd)
        pd.style.display = tab === "debug" ? "flex" : "none";
    if (pl)
        pl.style.display = tab === "loft" ? "flex" : "none";
    if (tab === "select" || tab === "loft") {
        refreshBrushSelPreview();
    }
    else {
        brushPickingSel = null;
    }
    if (tab !== "gradient")
        gradPickingStopIdx = null;
    if (tab !== "loft") {
        loftPickingPts = false;
        optionalElement("btnLoftAddPts", "button")?.classList.remove("active");
    }
}
function toggleBrushMode(force) {
    brushMode = typeof force === "boolean" ? force : !brushMode;
    if (brushMode)
        closeAllStudioPanels("brush");
    optionalElement("btnBrush", "button")?.classList.toggle("active", brushMode);
    optionalElement("brushDock", "div")?.classList.toggle("open", brushMode);
    if (brushMode) {
        if (libPlaceAsset)
            exitLibPlacement();
        searchBrushBlocks(optionalElement("brushSearchInp", "input")?.value || "");
        updateSymmetryGuide();
        showToast("手修工坊已开启：支持平滑/融化 · 高级遮罩 · CIELAB色号渐变 · 调试棒 (Ctrl+Z 撤销)", 2600);
    }
    else {
        brushPickingSym = false;
        brushPickingSel = null;
        gradPickingStopIdx = null;
        clearGhostPreview();
        while (symGuideGroup.children.length > 0)
            symGuideGroup.remove(symGuideGroup.children[0]);
    }
}
function setBrushTool(tool) {
    brushTool = tool;
    const map = {
        place: "btPlace",
        break: "btBreak",
        sphere: "btSphere",
        cube: "btCube",
        smooth: "btSmooth",
        melt: "btMelt",
        replace_connected: "btReplace",
        paint: "btPaint",
        overgrowth: "btOvergrowth",
        eyedropper: "btPick",
    };
    for (const [k, id] of Object.entries(map)) {
        optionalElement(id, "button")?.classList.toggle("active", k === tool);
    }
    const pr = optionalElement("brushPaintOptRow", "div");
    const ov = optionalElement("brushOvergrowthRow", "div");
    const sm = optionalElement("brushSmoothRow", "div");
    if (pr)
        pr.style.display = tool === "paint" ? "flex" : "none";
    if (ov)
        ov.style.display = tool === "overgrowth" ? "flex" : "none";
    if (sm)
        sm.style.display = tool === "smooth" || tool === "melt" ? "flex" : "none";
}
function startPickSymOrigin() {
    brushPickingSym = true;
    optionalElement("btnPickSym", "button")?.classList.add("active");
    showToast("请在 3D 视口中点击任意方块设为对称轴中心", 2400);
}
function resetSymOrigin() {
    brushSymOrigin = [0, 0];
    updateSymmetryGuide();
}
function updateSymmetryGuide() {
    while (symGuideGroup.children.length > 0)
        symGuideGroup.remove(symGuideGroup.children[0]);
    const sym = optionalElement("brushSymSel", "select")?.value || "none";
    const row = optionalElement("brushSymOriginRow", "div");
    const txt = optionalElement("brushSymOriginTxt", "span");
    if (row)
        row.style.display = sym !== "none" ? "flex" : "none";
    if (txt)
        txt.innerText = `对称中心 XZ: (${brushSymOrigin[0]}, ${brushSymOrigin[1]})`;
    if (!brushMode || sym === "none")
        return;
    const ox = brushSymOrigin[0] + 0.5;
    const oz = brushSymOrigin[1] + 0.5;
    const baseY = controls.target.y;
    const span = 64;
    const addLine = (a, b, hex) => {
        const g = new THREE.BufferGeometry().setFromPoints([
            new THREE.Vector3(...a),
            new THREE.Vector3(...b),
        ]);
        const m = new THREE.LineBasicMaterial({
            color: hex,
            transparent: true,
            opacity: 0.72,
        });
        symGuideGroup.add(new THREE.Line(g, m));
    };
    if (sym === "x" || sym === "xz" || sym === "radial4" || sym === "radial8") {
        addLine([ox, baseY, oz - span], [ox, baseY, oz + span], 0x38bdf8);
    }
    if (sym === "z" || sym === "xz" || sym === "radial4" || sym === "radial8") {
        addLine([ox - span, baseY, oz], [ox + span, baseY, oz], 0xc084fc);
    }
    addLine([ox, baseY - 24, oz], [ox, baseY + 48, oz], 0xfbbf24);
}
function startBrushSelPick(which) {
    brushPickingSel = which;
    showToast(`请在 3D 视口中点击设置选区对角点 ${which}`, 2200);
}
function clearBrushSelection() {
    brushSelA = null;
    brushSelB = null;
    brushPickingSel = null;
    clearGhostPreview();
    refreshBrushSelPreview();
}
function refreshBrushSelPreview() {
    const el = optionalElement("selBoundsTxt", "span");
    const loftEl = optionalElement("loftSelTxt", "span");
    if (brushSelA && brushSelB) {
        const x0 = Math.min(brushSelA[0], brushSelB[0]), x1 = Math.max(brushSelA[0], brushSelB[0]);
        const y0 = Math.min(brushSelA[1], brushSelB[1]), y1 = Math.max(brushSelA[1], brushSelB[1]);
        const z0 = Math.min(brushSelA[2], brushSelB[2]), z1 = Math.max(brushSelA[2], brushSelB[2]);
        if (el)
            el.innerText = `已框选 ${x1 - x0 + 1}×${y1 - y0 + 1}×${z1 - z0 + 1} · (${x0},${y0},${z0})→(${x1},${y1},${z1})`;
        if (loftEl)
            loftEl.innerText = `截面 ${x1 - x0 + 1}×${y1 - y0 + 1}×${z1 - z0 + 1} 已锁定`;
        showGhostBox(x0, y0, z0, x1, y1, z1, 0x34d399);
    }
    else if (brushSelA) {
        if (el)
            el.innerText = `已设点 A (${brushSelA.join(",")}) · 请点击设点 B`;
        if (loftEl)
            loftEl.innerText = `截面 A=(${brushSelA.join(",")}) · 请点 B`;
    }
    else {
        if (el)
            el.innerText = "尚未框选 A / B 两点";
        if (loftEl)
            loftEl.innerText = "截面: 尚未框选 A / B";
    }
}
async function runSelectionTransform(action) {
    if (!brushSelA || !brushSelB) {
        showToast("请先点击设点 A 和 B 框选一段建筑！", 2600);
        return;
    }
    const bounds = boxFromCorners(brushSelA, brushSelB);
    const offset = [
        Number(optionalElement("selDx", "input")?.value || 0),
        Number(optionalElement("selDy", "input")?.value || 0),
        Number(optionalElement("selDz", "input")?.value || 0),
    ];
    const count = Number(optionalElement("selStackCnt", "input")?.value || 4);
    try {
        const res = await fetch("/api/selection/transform", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({
                world_id: viewingWorldId,
                bounds,
                action,
                offset,
                count,
                rotate_deg: 90,
                skip_air: true,
            }),
        });
        const data = await parseJsonSafe(res);
        if (!res.ok || !data.ok)
            throw new Error(data.error || "选区变换失败");
        const r = data.result;
        lastUndoDepth = r.undo_depth || lastUndoDepth + 1;
        if (r.new_bounds && r.new_bounds.length === 6) {
            brushSelA = [r.new_bounds[0], r.new_bounds[1], r.new_bounds[2]];
            brushSelB = [r.new_bounds[3], r.new_bounds[4], r.new_bounds[5]];
            refreshBrushSelPreview();
        }
        showToast(`选区「${action}」完成，影响 ${r.blocks_changed.toLocaleString()} 个方块 · Ctrl+Z 可撤销`, 2600);
    }
    catch (e) {
        showToast("选区变换失败: " + errorMessage(e), 3200);
    }
}
function selectBrushBlock(id) {
    brushBlock = id;
    const lbl = optionalElement("brushBlockLbl", "strong");
    if (lbl)
        lbl.innerText = id;
    document
        .querySelectorAll(".brush-blk-pill")
        .forEach((el) => {
        el.classList.toggle("sel", el.dataset.blk === id);
    });
}
function searchBrushBlocks(q) {
    clearTimeout(brushSearchTimer);
    brushSearchTimer = setTimeout(async () => {
        try {
            const qs = new URLSearchParams({ q: q || "", limit: "42" });
            if (viewingWorldId)
                qs.set("world", viewingWorldId);
            const res = await fetch(`/api/blocks/search?${qs.toString()}`);
            const data = await parseJsonSafe(res);
            const list = optionalElement("brushPaletteList", "div");
            if (!list || !data.ok)
                return;
            list.innerHTML = (data.items || [])
                .map((it) => {
                const short = it.id.startsWith("minecraft:")
                    ? it.id.slice(10)
                    : it.id;
                const sel = it.id === brushBlock ? " sel" : "";
                return `<button class="brush-blk-pill${sel}" data-blk="${escHtml(it.id)}" data-click="selectBrushBlock" data-click-args="${escAttrJson([
                    it.id,
                ])}" title="${escHtml(it.id)}">${it.is_modded ? "" : ""}${escHtml(short)}</button>`;
            })
                .join("");
        }
        catch (_) { }
    }, 110);
}
async function pickBlockEyedropper(pt) {
    try {
        const qs = new URLSearchParams({
            x: String(pt[0]),
            y: String(pt[1]),
            z: String(pt[2]),
        });
        if (viewingWorldId)
            qs.set("world", viewingWorldId);
        const res = await fetch(`/api/block_at?${qs.toString()}`);
        const data = await parseJsonSafe(res);
        if (res.ok && data.ok && !data.is_air) {
            selectBrushBlock(data.block);
            if (brushTool === "eyedropper")
                setBrushTool("place");
            showToast(`吸管已拾取: ${data.block}`, 1800);
        }
    }
    catch (_) { }
}
function readBrushMaskPayload() {
    const only_exposed = !!optionalElement("maskOnlyExposed", "input")?.checked;
    const surface_filter = optionalElement("maskSurfaceSel", "select")?.value || "any";
    const incRaw = (optionalElement("maskIncludeInp", "input")?.value || "").trim();
    const excRaw = (optionalElement("maskExcludeInp", "input")?.value || "").trim();
    const include_blocks = incRaw
        ? incRaw
            .split(/[,，\s]+/)
            .map((s) => s.trim())
            .filter(Boolean)
        : [];
    const exclude_blocks = excRaw
        ? excRaw
            .split(/[,，\s]+/)
            .map((s) => s.trim())
            .filter(Boolean)
        : [];
    const minYRaw = (optionalElement("maskMinY", "input")?.value || "").trim();
    const maxYRaw = (optionalElement("maskMaxY", "input")?.value || "").trim();
    const minSRaw = (optionalElement("maskMinSlope", "input")?.value || "").trim();
    const maxSRaw = (optionalElement("maskMaxSlope", "input")?.value || "").trim();
    const min_y = minYRaw !== "" && Number.isFinite(Number(minYRaw))
        ? Math.round(Number(minYRaw))
        : null;
    const max_y = maxYRaw !== "" && Number.isFinite(Number(maxYRaw))
        ? Math.round(Number(maxYRaw))
        : null;
    const min_slope_deg = minSRaw !== "" && Number.isFinite(Number(minSRaw)) ? Number(minSRaw) : null;
    const max_slope_deg = maxSRaw !== "" && Number.isFinite(Number(maxSRaw)) ? Number(maxSRaw) : null;
    const active = only_exposed ||
        surface_filter !== "any" ||
        include_blocks.length > 0 ||
        exclude_blocks.length > 0 ||
        min_y !== null ||
        max_y !== null ||
        min_slope_deg !== null ||
        max_slope_deg !== null;
    if (!active)
        return null;
    return {
        only_exposed,
        surface_filter,
        include_blocks,
        exclude_blocks,
        min_y,
        max_y,
        min_slope_deg,
        max_slope_deg,
    };
}
function updateBrushMaskSummary() {
    const m = readBrushMaskPayload();
    const el = optionalElement("brushMaskStatus", "span");
    if (!el)
        return;
    if (!m) {
        el.innerText = "未启用";
        el.style.color = "#94a3b8";
        return;
    }
    const parts = [];
    if (m.only_exposed)
        parts.push("仅表皮");
    if (m.surface_filter && m.surface_filter !== "any")
        parts.push(m.surface_filter);
    if (m.include_blocks.length)
        parts.push("白名单");
    if (m.exclude_blocks.length)
        parts.push("黑名单");
    if (m.min_y !== null || m.max_y !== null)
        parts.push("Y区间");
    if (m.min_slope_deg !== null || m.max_slope_deg !== null)
        parts.push("坡度");
    el.innerText = "已启用: " + parts.join("·");
    el.style.color = "#38bdf8";
}
function clearBrushMask() {
    const ids = [
        "maskIncludeInp",
        "maskExcludeInp",
        "maskMinY",
        "maskMaxY",
        "maskMinSlope",
        "maskMaxSlope",
    ];
    for (const id of ids) {
        const el = optionalElement(id, "input");
        if (el)
            el.value = "";
    }
    const chk = optionalElement("maskOnlyExposed", "input");
    if (chk)
        chk.checked = false;
    const sel = optionalElement("maskSurfaceSel", "select");
    if (sel)
        sel.value = "any";
    updateBrushMaskSummary();
}
async function applyBrushStroke(pt) {
    try {
        const presetKey = optionalElement("brushPaintPreset", "select")?.value || "castle_stone";
        let paintPal = [];
        if (brushTool === "paint") {
            if (presetKey === "custom_cielab" &&
                solvedGradientData &&
                Array.isArray(solvedGradientData.palette) &&
                solvedGradientData.palette.length >= 2) {
                paintPal = solvedGradientData.palette.map((b) => ({
                    block: b,
                    weight: 1.0,
                }));
            }
            else {
                paintPal = PAINT_PRESETS[presetKey] || PAINT_PRESETS.castle_stone;
            }
        }
        const mask = readBrushMaskPayload();
        const res = await fetch("/api/brush/apply", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({
                world_id: viewingWorldId,
                tool: brushTool,
                pos: pt,
                block: brushBlock,
                radius: Number(optionalElement("brushRadSlider", "input")?.value || 2),
                mode: optionalElement("brushModeSel", "select")?.value || "all",
                symmetry: optionalElement("brushSymSel", "select")?.value || "none",
                sym_origin: brushSymOrigin,
                palette: paintPal,
                gradient_mode: brushTool === "paint"
                    ? optionalElement("brushPaintMode", "select")?.value || "noise"
                    : "",
                overgrowth_style: optionalElement("brushOvergrowthStyle", "select")?.value ||
                    "moss_flora",
                mask,
                smooth_iterations: Number(optionalElement("brushSmoothIter", "input")?.value || 2),
                preserve_sharp_edges: optionalElement("brushKeepSharp", "input")?.checked !== false,
                max_blocks: 6000,
            }),
        });
        const data = await parseJsonSafe(res);
        if (!res.ok || !data.ok) {
            showToast(data.error || "笔刷操作失败", 2400);
            return;
        }
        if (data.changed > 0) {
            lastUndoDepth = data.undo_depth || lastUndoDepth + 1;
            if (brushTool === "replace_connected" || data.changed > 1) {
                showToast(`已修改 ${data.changed} 个方块 (${brushTool}) · Ctrl+Z 可撤销`, 1800);
            }
        }
    }
    catch (e) {
        showToast("手修笔刷通信异常: " + errorMessage(e), 2600);
    }
}
// ============================================================================
// 2D Plan Sketch Canvas & Real Heightmap PNG -> 3D Terrain Controller
// ============================================================================
const PLAN_N = 64;
const PLAN_COLORS = [
    "#0d1320",
    "#ef4444",
    "#94a3b8",
    "#38bdf8",
    "#22c55e",
    "#facc15",
    "#fb923c",
];
let planGrid = new Uint8Array(PLAN_N * PLAN_N);
let planUndoStack = [];
let planZone = 1;
let planDrawing = false;
let pendingHeightmapBytes = null;
function renderPlanCanvas() {
    const c = optionalElement("planCanvas", "canvas");
    if (!c)
        return;
    const ctx = canvas2d(c);
    for (let z = 0; z < PLAN_N; z++) {
        for (let x = 0; x < PLAN_N; x++) {
            ctx.fillStyle = PLAN_COLORS[planGrid[z * PLAN_N + x]] || PLAN_COLORS[0];
            ctx.fillRect(x, z, 1, 1);
        }
    }
}
function initPlanCanvasEvents() {
    const c = optionalElement("planCanvas", "canvas");
    if (!c || c.dataset.bound)
        return;
    c.dataset.bound = "1";
    const paintAt = (e) => {
        const rect = c.getBoundingClientRect();
        const gx = Math.floor(((e.clientX - rect.left) / rect.width) * PLAN_N);
        const gz = Math.floor(((e.clientY - rect.top) / rect.height) * PLAN_N);
        const r = Number(optionalElement("planBrushSize", "input")?.value || 3);
        const r2 = (r - 0.3) * (r - 0.3);
        for (let dz = -r; dz <= r; dz++) {
            for (let dx = -r; dx <= r; dx++) {
                if (dx * dx + dz * dz > r2)
                    continue;
                const x = gx + dx, z = gz + dz;
                if (x >= 0 && z >= 0 && x < PLAN_N && z < PLAN_N) {
                    planGrid[z * PLAN_N + x] = planZone;
                }
            }
        }
        renderPlanCanvas();
    };
    c.addEventListener("pointerdown", (e) => {
        planUndoStack.push(new Uint8Array(planGrid));
        if (planUndoStack.length > 24)
            planUndoStack.shift();
        planDrawing = true;
        c.setPointerCapture(e.pointerId);
        paintAt(e);
    });
    c.addEventListener("pointermove", (e) => {
        if (planDrawing)
            paintAt(e);
    });
    c.addEventListener("pointerup", () => {
        planDrawing = false;
    });
}
function openPlanModal() {
    closeAllStudioPanels();
    requiredElement("planBackdrop", "dialog").showModal();
    initPlanCanvasEvents();
    renderPlanCanvas();
}
function closePlanModal() {
    requiredElement("planBackdrop", "dialog").close();
}
function setPlanTab(tab) {
    optionalElement("ptabSketch", "button")?.classList.toggle("active", tab === "sketch");
    optionalElement("ptabHeightmap", "button")?.classList.toggle("active", tab === "heightmap");
    requiredElement("planPanelSketch", "div").style.display =
        tab === "sketch" ? "flex" : "none";
    requiredElement("planPanelHeightmap", "div").style.display =
        tab === "heightmap" ? "flex" : "none";
}
function setPlanZone(z) {
    planZone = z;
    document
        .querySelectorAll("#planZoneGrid .zone-btn")
        .forEach((b) => {
        b.classList.toggle("active", Number(b.dataset.zone) === z);
    });
}
function planUndoStroke() {
    const previous = planUndoStack.pop();
    if (!previous)
        return;
    planGrid = previous;
    renderPlanCanvas();
}
function planClearCanvas() {
    planUndoStack.push(new Uint8Array(planGrid));
    planGrid.fill(0);
    renderPlanCanvas();
}
function planFillDemo() {
    planUndoStack.push(new Uint8Array(planGrid));
    planGrid.fill(4); // lush forest backdrop
    for (let z = 6; z < 58; z++) {
        for (let x = 6; x < 58; x++) {
            // Moat river around castle
            if (x < 10 || x >= 54 || z < 10 || z >= 54)
                planGrid[z * PLAN_N + x] = 3;
            // Curtain walls
            else if (x < 12 || x >= 52 || z < 12 || z >= 52)
                planGrid[z * PLAN_N + x] = 2;
            // Central grand plaza & avenue
            else if (Math.abs(x - 32) <= 3 && z >= 26)
                planGrid[z * PLAN_N + x] = 5;
            // Main Keep in upper-center
            else if (x >= 23 && x <= 41 && z >= 15 && z <= 28)
                planGrid[z * PLAN_N + x] = 1;
            // Market / residential districts flanking the avenue
            else if (z >= 33 &&
                z <= 47 &&
                ((x >= 15 && x <= 25) || (x >= 39 && x <= 49)))
                planGrid[z * PLAN_N + x] = 6;
        }
    }
    renderPlanCanvas();
}
async function applyPlanSketch() {
    const btn = requiredElement("btnApplyPlan", "button");
    btn.disabled = true;
    btn.innerText = "正在生成 3D 布局白模...";
    try {
        const scale = Number(optionalElement("planScaleSel", "select")?.value || 2);
        const half = Math.floor((PLAN_N * scale) / 2);
        const res = await fetch("/api/plan/apply", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({
                world_id: viewingWorldId,
                grid_w: PLAN_N,
                grid_h: PLAN_N,
                cells: Array.from(planGrid),
                origin: [-half, 64, -half],
                scale,
                create_pins: !!optionalElement("planChkPins", "input")?.checked,
                clear_first: !!optionalElement("planChkClear", "input")?.checked,
            }),
        });
        const data = await parseJsonSafe(res);
        if (!res.ok || !data.ok)
            throw new Error(data.error || "生成失败");
        const r = data.result;
        closePlanModal();
        if (Array.isArray(data.annotations))
            renderAnnotations3D(data.annotations);
        showToast(`平面白模生成完成！写入 ${r.blocks_written.toLocaleString()} 方块 · 自动插入 ${r.pins_created} 个 AI 区域标点`, 4200);
    }
    catch (e) {
        showToast("平面草图生成失败: " + errorMessage(e), 3600);
    }
    finally {
        btn.disabled = false;
        btn.innerHTML = uiIcon("sparkles") + "一键生成 3D 布局白模与分区标点";
    }
}
async function onHeightmapFilePicked(inp) {
    const f = inp.files && inp.files[0];
    if (!f)
        return;
    pendingHeightmapBytes = await f.arrayBuffer();
    const img = requiredElement("hmPreviewImg", "img");
    const ph = optionalElement("hmPlaceholder", "span");
    img.src = URL.createObjectURL(f);
    img.style.display = "block";
    if (ph)
        ph.style.display = "none";
}
async function applyHeightmapImport() {
    if (!pendingHeightmapBytes) {
        showToast("请先点击左侧虚线框上传一张灰度高度图 (.png / .jpg)！", 2800);
        return;
    }
    const btn = requiredElement("btnApplyHeightmap", "button");
    btn.disabled = true;
    btn.innerText = "GPU 水力侵蚀与建图中...";
    try {
        const sz = optionalElement("hmSizeSel", "select")?.value || "192";
        const qs = new URLSearchParams({
            width_blocks: sz,
            depth_blocks: sz,
            peak_height: optionalElement("hmPeakSlider", "input")?.value || "76",
            water_y: optionalElement("hmWaterSlider", "input")?.value || "64",
            erosion_drops: optionalElement("hmErodeSlider", "input")?.value || "24000",
            theme: optionalElement("hmThemeSel", "select")?.value || "temperate",
            scatter_trees: optionalElement("hmChkTrees", "input")?.checked
                ? "true"
                : "false",
            clear_first: optionalElement("hmChkClear", "input")?.checked
                ? "true"
                : "false",
        });
        if (viewingWorldId)
            qs.set("world", viewingWorldId);
        const res = await fetch(`/api/terrain/heightmap?${qs.toString()}`, {
            method: "POST",
            headers: { "Content-Type": "application/octet-stream" },
            body: pendingHeightmapBytes,
        });
        const data = await parseJsonSafe(res);
        if (!res.ok || !data.ok)
            throw new Error(data.error || "导入高度图失败");
        const r = data.result;
        closePlanModal();
        showToast(`高度图地形生成完成！${r.width_blocks}×${r.depth_blocks} · ${r.erosion_used} · 种植 ${r.trees_planted} 棵树 (${r.elapsed_ms}ms)`, 4800);
    }
    catch (e) {
        showToast("高度图导入失败: " + errorMessage(e), 3800);
    }
    finally {
        btn.disabled = false;
        btn.innerHTML = uiIcon("terrain") + "一键生成 GPU 侵蚀 3D 地形";
    }
}
function sendCamPos(force = false) {
    if (!ws || ws.readyState !== 1)
        return;
    const cx = camera.position.x;
    const cz = camera.position.z;
    if (!force && Math.hypot(cx - lastSentCam.x, cz - lastSentCam.z) < 28)
        return;
    lastSentCam = { x: cx, z: cz };
    ws.send(JSON.stringify({ type: "cam_pos", x: cx, z: cz, near_r: 36 }));
}
function connectWs(worldId = null) {
    const decision = activeDecisionState.decision;
    if (worldId && decision && decision.world_id !== worldId)
        closeDecisionTray(decision.id);
    clearTimeout(reconnectTimer);
    if (ws) {
        ws.onopen = null;
        ws.onmessage = null;
        ws.onclose = null;
        try {
            ws.close();
        }
        catch (_) { }
    }
    const proto = location.protocol === "https:" ? "wss" : "ws";
    const qs = worldId ? `?world=${encodeURIComponent(worldId)}` : "";
    ws = new WebSocket(`${proto}://${location.host}/ws${qs}`);
    ws.binaryType = "arraybuffer";
    ws.onopen = () => {
        requiredElement("wsDot", "span").classList.remove("offline");
    };
    ws.onclose = () => {
        requiredElement("wsDot", "span").classList.add("offline");
        reconnectTimer = setTimeout(() => connectWs(viewingWorldId), 1500);
    };
    ws.onmessage = (ev) => {
        if (ev.data instanceof ArrayBuffer) {
            enqueueBinaryMesh(ev.data);
            return;
        }
        try {
            if (typeof ev.data !== "string")
                return;
            const msg = JSON.parse(ev.data);
            if (msg.type === "workflows_updated") {
                workflows = msg.workflows || [];
                if (msg.port)
                    serverPort = msg.port;
                if (!viewingWorldId)
                    viewingWorldId = msg.viewing_id || msg.active_id;
                if (msg.gpu)
                    updateGpuBadge(msg.gpu);
                renderWorkflowList();
            }
            else if (msg.type === "atlas_ready") {
                const loadBanner = optionalElement("atlasLoadingBanner", "div");
                if (loadBanner)
                    loadBanner.hidden = true;
                if (msg.atlas_version && msg.atlas_grid_cols) {
                    reloadAtlasTexture(msg.atlas_version, msg.atlas_grid_cols);
                }
                checkClientJarFallback(true);
                if (!msg.is_fallback) {
                    showToast("本机原版贴图提取完成，已自动热刷新 3D 视口！", 3200);
                }
            }
            else if (msg.type === "world_reset") {
                clearAllChunks();
                selectedDisplayId = null;
                activeVariants = [];
                updateVariantBadgeUi(0);
                if (variantCompareState.active)
                    stopVariantSplitCompare();
                renderDisplayEntities3D([]);
                updateWorldHud(msg.info);
                if (msg.activity)
                    showToast(msg.activity);
            }
            else if (msg.type === "world_info") {
                updateWorldHud(msg.info);
                if (msg.annotations)
                    renderAnnotations3D(msg.annotations);
                if (msg.display_entities)
                    renderDisplayEntities3D(msg.display_entities);
                if (msg.mods) {
                    updateModBadgeUi(msg.mods.mod_count || 0);
                    const srvVer = Number(msg.mods.atlas_version || 1);
                    const srvCols = Number(msg.mods.atlas_grid_cols || 32);
                    if (srvVer !== loadedAtlasVersion ||
                        srvCols !== loadedAtlasGridCols) {
                        reloadAtlasTexture(srvVer, srvCols);
                    }
                }
                if (msg.activity)
                    showToast(msg.activity);
                if (Array.isArray(msg.pending_decisions) &&
                    msg.pending_decisions.length > 0) {
                    // The initial socket may arrive after the GET for an explicitly linked decision.
                    const pending = msg.pending_decisions;
                    const decision = pending.find((d) => d.id === linkedDecisionId) ??
                        pending[pending.length - 1];
                    openDecisionTray(decision, false);
                }
            }
            else if (msg.type === "decision_created" && msg.decision) {
                if (!viewingWorldId || msg.world_id === viewingWorldId) {
                    openDecisionTray(msg.decision, true);
                    showToast(`收到新的设计决策：${msg.decision.prompt || "请选择方案"}`, 3200);
                }
                else {
                    showToast(`工作流 ${msg.world_id} 有待确认的设计分支，可切换查看`, 3200);
                }
            }
            else if (msg.type === "decision_answered" && msg.decision) {
                if (activeDecisionState.decision?.id === msg.decision.id) {
                    closeDecisionTray(msg.decision.id);
                    const byLbl = msg.decision.chosen_by === "human_chat" ? "聊天端" : "Studio";
                    showToast(`决策已由 ${byLbl} 敲定方案 #${msg.decision.chosen_index || "?"}`, 2600);
                }
                refreshVariantsList();
            }
            else if (msg.type === "decision_cancelled") {
                if (activeDecisionState.decision?.id === msg.decision_id) {
                    closeDecisionTray(msg.decision_id);
                    showToast("当前设计决策已取消", 2200);
                }
            }
            else if (msg.type === "variant_committed") {
                refreshVariantsList();
            }
            else if (msg.type === "atlas_updated") {
                updateModBadgeUi(msg.mod_count || 0);
                reloadAtlasTexture(msg.version, msg.grid_cols, true);
                if (modOpen)
                    refreshModsPanel();
                refreshResourcePacksPanel();
                checkClientJarFallback(false);
                const headCount = Number(msg.custom_head_count || 0);
                const headSuffix = headCount > 0 ? ` · ${headCount} 个自定义头颅` : "";
                showToast(`贴图图集已热更新（${msg.mod_count || 0} 个模组 · ${(msg.mod_blocks || 0).toLocaleString()} 方块${headSuffix}）`, 2600);
            }
            else if (msg.type === "library_updated") {
                updateLibBadgeUi(msg.count || 0);
                if (libOpen)
                    refreshLibraryPanel();
            }
            else if (msg.type === "display_entities_updated") {
                renderDisplayEntities3D(msg.display_entities || []);
                if (msg.info)
                    updateWorldHud(msg.info);
                if (msg.activity)
                    showToast(msg.activity);
            }
            else if (msg.type === "variants_updated") {
                activeVariants = Array.isArray(msg.variants) ? msg.variants : [];
                updateVariantBadgeUi(activeVariants.length);
                renderVariantsUi();
            }
            else if (msg.type === "annotations_updated") {
                renderAnnotations3D(msg.annotations || []);
            }
            else if (msg.type === "evict_chunks" && Array.isArray(msg.chunks)) {
                for (const [cx, cz] of msg.chunks)
                    disposeEntry(chunkMeshes, `${cx},${cz}`);
            }
            else if (msg.type === "evict_lod1" && Array.isArray(msg.chunks)) {
                for (const [sx, sz] of msg.chunks)
                    disposeEntry(lodMeshes, `L1:${sx},${sz}`);
            }
            else if (msg.type === "stream_bounds" &&
                Array.isArray(msg.near_box) &&
                msg.near_box.length === 4) {
                sharedUniforms.uNearBox.value.set(msg.near_box[0], msg.near_box[1], msg.near_box[2], msg.near_box[3]);
                if (Array.isArray(msg.lod1_box) && msg.lod1_box.length === 4) {
                    sharedUniforms.uLod1Box.value.set(msg.lod1_box[0], msg.lod1_box[1], msg.lod1_box[2], msg.lod1_box[3]);
                }
            }
            else if (msg.type === "regions_updated") {
                renderRegions3D(msg.regions || []);
            }
            else if (msg.type === "focus_camera" && msg.cam && msg.look_at) {
                camera.position.set(msg.cam[0], msg.cam[1], msg.cam[2]);
                controls.target.set(msg.look_at[0], msg.look_at[1], msg.look_at[2]);
                controls.update();
                sendCamPos(true);
            }
            else if (msg.type === "export_ready") {
                showToast(`存档已就绪 (${msg.export.zip_mb} MB)`, 3000);
            }
        }
        catch (_) { }
    };
}
async function bootstrapApp() {
    connectWs();
    refreshLibraryPanel();
    refreshResourcePacksPanel();
}
bootstrapApp();
// Silent Minecraft Free-Fly (WASD / QE / Space / Shift) + Ctrl+Z / Ctrl+Y History Hotkeys
async function triggerHistory(act) {
    const qs = viewingWorldId
        ? `?world=${encodeURIComponent(viewingWorldId)}`
        : "";
    try {
        const r = await fetch(`/api/${act}${qs}`, { method: "POST" });
        if (r.ok)
            showToast(act === "undo" ? "已撤销上一步操作" : "已重做操作", 1600);
    }
    catch (_) { }
}
// ============================================================================
// Debug Stick + Path Loft + 3D Laser Measure Ruler + Parametric Architecture
// ============================================================================
// ---- 3D Debug Stick Controller ----
let dbgLastInfo = null;
let dbgActiveProp = null;
function renderDebugStickPanel(info) {
    dbgLastInfo = info;
    const tEl = optionalElement("dbgBlockTitle", "span");
    const pEl = optionalElement("dbgPosTxt", "span");
    const listEl = optionalElement("dbgPropList", "div");
    if (!info) {
        if (tEl)
            tEl.innerText = "点击 3D 方块检视状态...";
        if (pEl)
            pEl.innerText = "-";
        if (listEl)
            listEl.innerHTML =
                '<div style="font-size:11px;color:var(--ink-3);text-align:center;padding:10px 4px;">尚未选中方块</div>';
        return;
    }
    if (tEl)
        tEl.innerText = info.full_spec;
    if (pEl)
        pEl.innerText = `(${info.pos.join(",")})`;
    if (!info.properties || !info.properties.length) {
        if (listEl)
            listEl.innerHTML =
                '<div style="font-size:11px;color:#fbbf24;padding:8px;text-align:center;">该方块无额外可切换状态属性</div>';
        return;
    }
    if (!dbgActiveProp ||
        !info.properties.some((p) => p.name === dbgActiveProp)) {
        dbgActiveProp = info.properties[0].name;
    }
    if (listEl) {
        listEl.innerHTML = info.properties
            .map((p) => `
      <div class="dbg-prop-row ${p.name === dbgActiveProp ? "active" : ""}" data-click="selectDebugProp" data-click-args="${escAttrJson([
            p.name,
        ])}">
        <span style="font-family:var(--mono);color:#cbd5e1;">${escHtml(p.name)}</span>
        <button class="dbg-prop-val" data-click="cycleSpecificDebugProp" data-click-args="${escAttrJson([p.name, "$shift"])}" data-stop="1">${escHtml(p.value)} ↻</button>
      </div>
    `)
            .join("");
    }
}
function selectDebugProp(propName) {
    dbgActiveProp = propName;
    renderDebugStickPanel(dbgLastInfo);
}
async function handleDebugStickClick(pt, reverse) {
    const qs = viewingWorldId
        ? `?world=${encodeURIComponent(viewingWorldId)}`
        : "";
    const sameBlock = dbgLastInfo &&
        dbgLastInfo.pos[0] === pt[0] &&
        dbgLastInfo.pos[1] === pt[1] &&
        dbgLastInfo.pos[2] === pt[2];
    try {
        // If clicking the same block again OR cycling directly, cycle active property; otherwise inspect first if no matching prop, or cycle primary!
        const propToUse = sameBlock ? dbgActiveProp : null;
        const res = await fetch(`/api/debug_stick/cycle${qs}`, {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({
                world_id: viewingWorldId,
                pos: pt,
                property: propToUse,
                reverse: !!reverse,
            }),
        });
        const data = await parseJsonSafe(res);
        if (res.ok && data.ok && data.info) {
            renderDebugStickPanel(data.info);
            showGhostBox(pt[0], pt[1], pt[2], pt[0], pt[1], pt[2], 0x38bdf8);
            showToast(`${data.info.full_spec}`, 1600);
        }
        else {
            // Fallback inspect (e.g. solid cube with no states)
            const ir = await fetch(`/api/debug_stick/inspect?x=${pt[0]}&y=${pt[1]}&z=${pt[2]}${viewingWorldId ? "&world=" + encodeURIComponent(viewingWorldId) : ""}`);
            const idata = await parseJsonSafe(ir);
            if (ir.ok && idata.info)
                renderDebugStickPanel(idata.info);
            showToast(data.error || "该方块无状态可切换", 2000);
        }
    }
    catch (err) {
        showToast(await diagnoseFetchError(err, "调试棒调用失败"), 2600);
    }
}
async function cycleSpecificDebugProp(propName, reverse = false) {
    if (!dbgLastInfo)
        return;
    dbgActiveProp = propName;
    const qs = viewingWorldId
        ? `?world=${encodeURIComponent(viewingWorldId)}`
        : "";
    const res = await fetch(`/api/debug_stick/cycle${qs}`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
            world_id: viewingWorldId,
            pos: dbgLastInfo.pos,
            property: propName,
            reverse,
        }),
    });
    const data = await parseJsonSafe(res);
    if (res.ok && data.ok && data.info) {
        renderDebugStickPanel(data.info);
        showToast(`${data.info.full_spec}`, 1400);
    }
}
function cycleActiveDebugProp(reverse = false) {
    if (!dbgLastInfo || !dbgActiveProp) {
        showToast("请先点击 3D 视口中的方块", 1800);
        return;
    }
    cycleSpecificDebugProp(dbgActiveProp, reverse);
}
function lockDebugStateToBrush() {
    if (!dbgLastInfo) {
        showToast("请先用调试棒点击调好一个目标方块", 2000);
        return;
    }
    selectBrushBlock(dbgLastInfo.full_spec);
    setBrushPanelTab("sculpt");
    setBrushTool("place");
    showToast(`已锁定朝向状态「${dbgLastInfo.full_spec}」到单块连刷！`, 2600);
}
// ---- Custom Cross-Section Path Loft Controller ----
let loftPoints = [];
let loftPickingPts = false;
function toggleLoftPointPicking(force) {
    loftPickingPts = typeof force === "boolean" ? force : !loftPickingPts;
    optionalElement("btnLoftAddPts", "button")?.classList.toggle("active", loftPickingPts);
    if (loftPickingPts) {
        brushPickingSel = null;
        showToast("请在 3D 视口依次点击 2~12 个曲线控制点（实时预览样条线）", 2600);
    }
}
function addLoftControlPoint(pt) {
    if (loftPoints.length >= 12) {
        showToast("最多支持 12 个曲线控制点", 1800);
        return;
    }
    loftPoints.push([pt[0], pt[1] + 1, pt[2]]);
    updateLoftPreview3D();
    showToast(`已添加曲线点 #${loftPoints.length}: (${pt[0]}, ${pt[1] + 1}, ${pt[2]})`, 1400);
}
function undoLoftPoint() {
    loftPoints.pop();
    updateLoftPreview3D();
}
function clearLoftPoints() {
    loftPoints = [];
    updateLoftPreview3D();
}
function updateLoftPreview3D() {
    clearOverlay(loftPreviewGroup);
    const el = optionalElement("loftPtsTxt", "span");
    if (el)
        el.innerText = `路径点: ${loftPoints.length} 个${loftPoints.length < 2 ? "（至少 2 点）" : " · 可放样!"}`;
    if (!loftPoints.length)
        return;
    const vecs = loftPoints.map((p) => new THREE.Vector3(p[0] + 0.5, p[1] + 0.5, p[2] + 0.5));
    for (let i = 0; i < vecs.length; i++) {
        const sp = new THREE.Mesh(new THREE.SphereGeometry(0.42, 12, 10), new THREE.MeshBasicMaterial({ color: i === 0 ? 0x34d399 : 0x22d3ee }));
        sp.position.copy(vecs[i]);
        loftPreviewGroup.add(sp);
    }
    if (vecs.length >= 2) {
        const ctype = optionalElement("loftCurveType", "select")?.value || "catmull_rom";
        let ptsOut = vecs;
        if (ctype === "catmull_rom" && vecs.length >= 3) {
            const curve = new THREE.CatmullRomCurve3(vecs);
            ptsOut = curve.getPoints(Math.min(120, vecs.length * 24));
        }
        const line = new THREE.Line(new THREE.BufferGeometry().setFromPoints(ptsOut), new THREE.LineBasicMaterial({
            color: 0x38bdf8,
            transparent: true,
            opacity: 0.92,
        }));
        loftPreviewGroup.add(line);
    }
}
async function runPathLoft() {
    if (!brushSelA || !brushSelB) {
        showToast("请先点击「截面点 A / B」框选一段城墙/拱廊/桥面截面！", 2600);
        return;
    }
    if (loftPoints.length < 2) {
        showToast("请先点击「点选曲线控制点」在 3D 视口拾取至少 2 个路径点！", 2600);
        return;
    }
    const btn = optionalElement("btnRunLoft", "button");
    if (btn) {
        btn.disabled = true;
        btn.innerText = "曲线放样计算中...";
    }
    try {
        const bounds = boxFromCorners(brushSelA, brushSelB);
        const res = await fetch("/api/sculpt/loft", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({
                world_id: viewingWorldId,
                bounds,
                points: loftPoints,
                curve_type: optionalElement("loftCurveType", "select")?.value || "catmull_rom",
                slice_axis: optionalElement("loftSliceAxis", "select")?.value || "auto",
                skip_air: true,
                auto_resolve: true,
            }),
        });
        const data = await parseJsonSafe(res);
        if (!res.ok || !data.ok)
            throw new Error(data.error || "曲线截面放样失败");
        const r = data.result;
        showToast(`曲线截面放样完成！长度 ${r.curve_length} 格 · 生成 ${r.blocks_placed} 方块 · Ctrl+Z 一键撤销`, 3800);
        loftPickingPts = false;
        optionalElement("btnLoftAddPts", "button")?.classList.remove("active");
    }
    catch (err) {
        showToast("放样失败: " + errorMessage(err), 3200);
    }
    finally {
        if (btn) {
            btn.disabled = false;
            btn.innerHTML = uiIcon("loft") + "沿 3D 曲线无破洞放样";
        }
    }
}
// ---- 3D Laser Measure Ruler ----
let measureMode = false;
let measurePtA = null;
let measurePtB = null;
function gcdInt(a, b) {
    a = Math.abs(Math.round(a));
    b = Math.abs(Math.round(b));
    while (b) {
        const t = b;
        b = a % b;
        a = t;
    }
    return a || 1;
}
function clearMeasureRuler() {
    measurePtA = null;
    measurePtB = null;
    clearOverlay(measureGroup);
    requiredElement("measureStepHint", "span").innerText = "点击 3D 方块设起点 A";
    requiredElement("mDelta", "strong").innerText = "-";
    requiredElement("mDist", "strong").innerText = "-";
    requiredElement("mSlope", "strong").innerText = "-";
    requiredElement("mMid", "span").innerText = "中点与奇偶中轴: 等待选择两点";
    requiredElement("mSpan", "span").innerText = "";
}
function toggleMeasureMode(force) {
    measureMode = typeof force === "boolean" ? force : !measureMode;
    if (measureMode)
        closeAllStudioPanels("measure");
    optionalElement("btnMeasure", "button")?.classList.toggle("active", measureMode);
    optionalElement("measureHud", "div")?.classList.toggle("open", measureMode);
    if (!measureMode) {
        clearMeasureRuler();
        clearGhostPreview();
    }
    else {
        showToast("3D 激光测距尺已开启：依次点击两个方块测量跨度、奇偶对称中轴与坡度比", 2600);
    }
}
function handleMeasureClick(pt) {
    if (!measurePtA || (measurePtA && measurePtB)) {
        clearMeasureRuler();
        measurePtA = pt;
        const sp = new THREE.Mesh(new THREE.SphereGeometry(0.35, 12, 10), new THREE.MeshBasicMaterial({ color: 0x34d399 }));
        sp.position.set(pt[0] + 0.5, pt[1] + 0.5, pt[2] + 0.5);
        measureGroup.add(sp);
        requiredElement("measureStepHint", "span").innerText = `起点 A=(${pt.join(",")}) · 请点击终点 B`;
        return;
    }
    measurePtB = pt;
    const a = new THREE.Vector3(measurePtA[0] + 0.5, measurePtA[1] + 0.5, measurePtA[2] + 0.5);
    const b = new THREE.Vector3(measurePtB[0] + 0.5, measurePtB[1] + 0.5, measurePtB[2] + 0.5);
    const spB = new THREE.Mesh(new THREE.SphereGeometry(0.35, 12, 10), new THREE.MeshBasicMaterial({ color: 0xf43f5e }));
    spB.position.copy(b);
    measureGroup.add(spB);
    // Main cyan 3D laser beam + R/G/B orthogonal axis projection legs!
    const addSeg = (p1, p2, hex) => {
        measureGroup.add(new THREE.Line(new THREE.BufferGeometry().setFromPoints([p1, p2]), new THREE.LineBasicMaterial({ color: hex })));
    };
    addSeg(a, b, 0x38bdf8);
    const pX = new THREE.Vector3(b.x, a.y, a.z);
    const pXZ = new THREE.Vector3(b.x, a.y, b.z);
    addSeg(a, pX, 0xf87171);
    addSeg(pX, pXZ, 0x60a5fa);
    addSeg(pXZ, b, 0x4ade80);
    // Midpoint amber marker
    const mid = a.clone().add(b).multiplyScalar(0.5);
    const spM = new THREE.Mesh(new THREE.OctahedronGeometry(0.32, 0), new THREE.MeshBasicMaterial({ color: 0xfbbf24 }));
    spM.position.copy(mid);
    measureGroup.add(spM);
    const dx = measurePtB[0] - measurePtA[0];
    const dy = measurePtB[1] - measurePtA[1];
    const dz = measurePtB[2] - measurePtA[2];
    const sx = Math.abs(dx) + 1, sy = Math.abs(dy) + 1, sz = Math.abs(dz) + 1;
    const dist3 = Math.hypot(dx, dy, dz);
    const distH = Math.hypot(dx, dz);
    const mx = (measurePtA[0] + measurePtB[0]) / 2;
    const my = (measurePtA[1] + measurePtB[1]) / 2;
    const mz = (measurePtA[2] + measurePtB[2]) / 2;
    const parX = sx % 2 === 1 ? "奇(单中)" : "偶(双中)";
    const parZ = sz % 2 === 1 ? "奇(单中)" : "偶(双中)";
    const g = gcdInt(Math.abs(dy), Math.round(distH));
    const slopeTxt = distH < 0.01
        ? "垂直 90°"
        : `${Math.round(Math.abs(dy) / g)}:${Math.max(1, Math.round(distH / g))} (${((Math.atan2(Math.abs(dy), distH) * 180) / Math.PI).toFixed(1)}°)`;
    requiredElement("measureStepHint", "span").innerText = `A(${measurePtA.join(",")}) → B(${measurePtB.join(",")})`;
    requiredElement("mDelta", "strong").innerText = `${dx} / ${dy} / ${dz}`;
    requiredElement("mDist", "strong").innerText = `${dist3.toFixed(2)}m / 水平 ${distH.toFixed(1)}m`;
    requiredElement("mSlope", "strong").innerText = slopeTxt;
    requiredElement("mMid", "span").innerText = `中点 (${mx.toFixed(1)}, ${my.toFixed(1)}, ${mz.toFixed(1)}) · X:${parX} Z:${parZ}`;
    requiredElement("mSpan", "span").innerText = `含端点跨度 ${sx}×${sy}×${sz}`;
}
// ---- Parametric Architectural Geometry & Interior Structural Studio ----
let archOpen = false;
let archTab = "roof";
let archPickingCenter = false;
function onStudioQualityChanged(q) {
    const btn = optionalElement("btnStartStudio", "button");
    if (!btn)
        return;
    if (q === "vanilla")
        btn.innerText = "开始原版着色器渲染";
    else if (q === "standard")
        btn.innerText = "开始快速标准渲染";
    else
        btn.innerHTML = uiIcon("play") + "开始 GPU 光影渲染";
}
function toggleArchDock(force) {
    archOpen = typeof force === "boolean" ? force : !archOpen;
    if (archOpen)
        closeAllStudioPanels("arch");
    optionalElement("btnArch", "button")?.classList.toggle("active", archOpen);
    optionalElement("archDock", "div")?.classList.toggle("open", archOpen);
    if (!archOpen) {
        archPickingCenter = false;
        optionalElement("btnArchPickPt", "button")?.classList.remove("active");
        clearGhostPreview();
    }
}
function setArchTab(tab) {
    archTab = tab;
    ["roof", "vault", "interior", "oblique"].forEach((k) => {
        optionalElement("atab" + k[0].toUpperCase() + k.slice(1), "button")?.classList.toggle("active", k === tab);
        const p = optionalElement("archPanel" + k[0].toUpperCase() + k.slice(1), "div");
        if (p)
            p.style.display = k === tab ? "flex" : "none";
    });
    const cr = optionalElement("archCenterRow", "div");
    if (cr)
        cr.style.display = tab === "interior" ? "none" : "flex";
}
function startArchCenterPick() {
    archPickingCenter = !archPickingCenter;
    optionalElement("btnArchPickPt", "button")?.classList.toggle("active", archPickingCenter);
    if (archPickingCenter)
        showToast("请点击 3D 视口中任意方块设为建筑中心点 (CX, Y, CZ)", 2400);
}
function setAoYaw(deg) {
    requiredElement("aoYaw", "input").value = String(deg);
    requiredElement("aoYawLbl", "em").innerText = deg + "°";
}
function fillInteriorBoundsFromSelection() {
    const a = brushSelA || pickedPtA;
    const b = brushSelB || pickedPtB;
    if (!a || !b) {
        showToast("尚未框选 A / B 选区，已保持当前坐标", 2200);
        return;
    }
    requiredElement("aiX0", "input").value = String(Math.min(a[0], b[0]));
    requiredElement("aiY0", "input").value = String(Math.min(a[1], b[1]));
    requiredElement("aiZ0", "input").value = String(Math.min(a[2], b[2]));
    requiredElement("aiX1", "input").value = String(Math.max(a[0], b[0]));
    requiredElement("aiY1", "input").value = String(Math.max(a[1], b[1]));
    requiredElement("aiZ1", "input").value = String(Math.max(a[2], b[2]));
    showToast("已自动填入当前 A / B 选区边界", 1800);
}
function fillInteriorBoundsFromWorld() {
    if (!clipWorldBounds) {
        showToast("当前世界尚无建筑边界", 2000);
        return;
    }
    requiredElement("aiX0", "input").value = String(clipWorldBounds.min_x);
    requiredElement("aiY0", "input").value = String(clipWorldBounds.min_y);
    requiredElement("aiZ0", "input").value = String(clipWorldBounds.min_z);
    requiredElement("aiX1", "input").value = String(clipWorldBounds.max_x - 1);
    requiredElement("aiY1", "input").value = String(clipWorldBounds.max_y - 1);
    requiredElement("aiZ1", "input").value = String(clipWorldBounds.max_z - 1);
    showToast("已自动包围当前世界建筑边界", 1800);
}
async function runArchBuild(mode) {
    const cx = Number(optionalElement("archCx", "input")?.value || 0);
    const y = Number(optionalElement("archY", "input")?.value || 72);
    const cz = Number(optionalElement("archCz", "input")?.value || 0);
    const body = { world_id: viewingWorldId, mode };
    if (mode === "parametric_roof") {
        Object.assign(body, {
            cx,
            y,
            cz,
            footprint: requiredElement("arFootprint", "select").value,
            roof_type: requiredElement("arType", "select").value,
            profile: requiredElement("arProfile", "select").value,
            sides: Number(requiredElement("arSides", "input").value || 8),
            w: Number(requiredElement("arW", "input").value || 18),
            d: Number(requiredElement("arD", "input").value || 14),
            h: Number(requiredElement("arH", "input").value || 9),
            curvature: Number(requiredElement("arCurv", "input").value || 0.65),
            corner_lift: Number(requiredElement("arLift", "input").value || 2.0),
            roof: requiredElement("arMatRoof", "input").value.trim() || "deepslate_tiles",
            trim: requiredElement("arMatTrim", "input").value.trim() ||
                "polished_deepslate",
            gable_wall: requiredElement("arMatWall", "input").value.trim() || "calcite",
            auto_subblocks: !!requiredElement("arSubblocks", "input").checked,
        });
    }
    else if (mode === "parametric_vault") {
        Object.assign(body, {
            cx,
            y,
            cz,
            vault_type: requiredElement("avType", "select").value,
            arch_profile: requiredElement("avArch", "select").value,
            w: Number(requiredElement("avW", "input").value || 14),
            d: Number(requiredElement("avD", "input").value || 14),
            h: Number(requiredElement("avH", "input").value || 9),
            spring_h: Number(requiredElement("avSpring", "input").value || 4),
            sides: Number(requiredElement("avSides", "input").value || 8),
            spokes: Number(requiredElement("avSides", "input").value || 12),
            oculus_radius: Number(requiredElement("avOculus", "input").value || 0),
            web: requiredElement("avWeb", "input").value.trim() || "calcite",
            rib: requiredElement("avRib", "input").value.trim() || "deepslate_bricks",
            glass: requiredElement("avGlass", "input").value.trim() ||
                "cyan_stained_glass",
        });
    }
    else if (mode === "interior_structure") {
        Object.assign(body, {
            bounds: [
                Number(requiredElement("aiX0", "input").value),
                Number(requiredElement("aiY0", "input").value),
                Number(requiredElement("aiZ0", "input").value),
                Number(requiredElement("aiX1", "input").value),
                Number(requiredElement("aiY1", "input").value),
                Number(requiredElement("aiZ1", "input").value),
            ],
            floor_height: Number(requiredElement("aiFloorH", "input").value || 5),
            bay_size: Number(requiredElement("aiBay", "input").value || 5),
            stair_type: requiredElement("aiStairType", "select").value,
            truss_style: requiredElement("aiTrussStyle", "select").value,
            floor: requiredElement("aiFloorMat", "input").value.trim() || "spruce_planks",
            beam: requiredElement("aiBeamMat", "input").value.trim() ||
                "stripped_spruce_log",
            column: requiredElement("aiColMat", "input").value.trim() || "stone_brick_wall",
            floors: !!requiredElement("aiDoFloors", "input").checked,
            columns: !!requiredElement("aiDoCols", "input").checked,
            stairs: !!requiredElement("aiDoStairs", "input").checked,
            trusses: !!requiredElement("aiDoTrusses", "input").checked,
        });
    }
    else if (mode === "rotated") {
        const kind = requiredElement("aoKind", "select").value;
        Object.assign(body, {
            kind,
            cx,
            y,
            cz,
            yaw: Number(requiredElement("aoYaw", "input").value || 30),
            w: Number(requiredElement("aoW", "input").value || 14),
            h: Number(requiredElement("aoH", "input").value || 8),
            d: Number(requiredElement("aoD", "input").value || 12),
            wall: requiredElement("aoWall", "input").value.trim() || "calcite",
            trim: requiredElement("aoTrim", "input").value.trim() || "deepslate_bricks",
            roof: requiredElement("aoRoof", "input").value.trim() || "deepslate_tiles",
            watertight: true,
            anti_alias: true,
        });
        if (kind === "rotate_bounds") {
            const a = brushSelA || pickedPtA;
            const b = brushSelB || pickedPtB;
            if (!a || !b) {
                showToast("旋转已有建筑前，请先用笔刷选区或标点框选 A / B 两点！", 2800);
                return;
            }
            body.source_bounds = boxFromCorners(a, b);
        }
    }
    try {
        const res = await fetch("/api/arch/build", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify(body),
        });
        const data = await parseJsonSafe(res);
        if (!res.ok || !data.ok)
            throw new Error(data.error || "建筑几何求解失败");
        showToast(`${data.label} 完成（更新 ${data.dirty_chunks} 区块 · Ctrl+Z 一键撤销）`, 3200);
    }
    catch (err) {
        showToast("建筑求解失败: " + errorMessage(err), 3200);
    }
}
const keys = new Set();
window.addEventListener("keydown", (e) => {
    if (document.querySelector("dialog[open]"))
        return;
    if (e.code === "Space" &&
        e.target instanceof Element &&
        e.target.closest("button, a, summary"))
        return;
    if (document.activeElement &&
        (document.activeElement.tagName === "INPUT" ||
            document.activeElement.tagName === "TEXTAREA" ||
            document.activeElement.tagName === "SELECT"))
        return;
    if ((e.ctrlKey || e.metaKey) && e.code === "KeyZ") {
        e.preventDefault();
        triggerHistory(e.shiftKey ? "redo" : "undo");
        return;
    }
    if ((e.ctrlKey || e.metaKey) && e.code === "KeyY") {
        e.preventDefault();
        triggerHistory("redo");
        return;
    }
    if (libPlaceAsset) {
        if (e.code === "Escape") {
            e.preventDefault();
            exitLibPlacement();
            return;
        }
        if (e.code === "KeyR") {
            e.preventDefault();
            libPlaceRotDeg = (libPlaceRotDeg + 90) % 360;
            requiredElement("libPlaceRot", "span").innerText = `${libPlaceRotDeg}°`;
            updateLibGhostPreview();
            return;
        }
        if (e.code === "KeyM") {
            e.preventDefault();
            libPlaceMirrorX = !libPlaceMirrorX;
            requiredElement("libPlaceMir", "span").innerText = libPlaceMirrorX
                ? "开"
                : "关";
            updateLibGhostPreview();
            return;
        }
    }
    keys.add(e.code);
});
window.addEventListener("keyup", (e) => keys.delete(e.code));
const fwd = new THREE.Vector3();
const right = new THREE.Vector3();
const up = new THREE.Vector3(0, 1, 0);
const clock = new THREE.Clock();
let camTickAccum = 0;
function resize() {
    renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    renderer.setSize(window.innerWidth, window.innerHeight, false);
    camera.aspect = window.innerWidth / Math.max(1, window.innerHeight);
    camera.updateProjectionMatrix();
}
window.addEventListener("resize", resize);
resize();
function animate() {
    requestAnimationFrame(animate);
    flushPendingBinaryMeshes(8.0);
    const dt = Math.min(0.05, clock.getDelta());
    sharedUniforms.uTime.value += dt;
    tickAtlasAnimations(dt);
    camTickAccum += dt;
    const speed = keys.has("ShiftLeft") || keys.has("ShiftRight") ? 180 : 52;
    let moved = false;
    camera.getWorldDirection(fwd);
    right.crossVectors(fwd, up).normalize();
    const delta = new THREE.Vector3();
    if (keys.has("KeyW")) {
        delta.addScaledVector(fwd, speed * dt);
        moved = true;
    }
    if (keys.has("KeyS")) {
        delta.addScaledVector(fwd, -speed * dt);
        moved = true;
    }
    if (keys.has("KeyD")) {
        delta.addScaledVector(right, speed * dt);
        moved = true;
    }
    if (keys.has("KeyA")) {
        delta.addScaledVector(right, -speed * dt);
        moved = true;
    }
    if (keys.has("KeyE") || keys.has("Space")) {
        delta.y += speed * dt;
        moved = true;
    }
    if (keys.has("KeyQ")) {
        delta.y -= speed * dt;
        moved = true;
    }
    if (moved) {
        camera.position.add(delta);
        controls.target.add(delta);
    }
    applyFreeLookRotation();
    if (camTickAccum >= 0.25) {
        camTickAccum = 0;
        sendCamPos(false);
        drawMinimapOverlay();
    }
    // Real-Time 2048x2048 Sun Shadow Depth Pass (skipped cleanly in Vanilla MC Shader mode!)
    if (shadowsEnabled && !vanillaMode && opaqueGroup.children.length > 0) {
        camera.getWorldDirection(_freeLookDir);
        const shAnchorX = camera.position.x + _freeLookDir.x * 48;
        const shAnchorY = camera.position.y + _freeLookDir.y * 48;
        const shAnchorZ = camera.position.z + _freeLookDir.z * 48;
        const sx = Math.round(shAnchorX / 4) * 4;
        const sy = Math.round(shAnchorY / 4) * 4;
        const sz = Math.round(shAnchorZ / 4) * 4;
        const sd = sharedUniforms.uSunDir.value;
        shadowCam.position.set(sx + sd.x * 360, sy + sd.y * 360, sz + sd.z * 360);
        shadowCam.lookAt(sx, sy, sz);
        shadowCam.updateMatrixWorld();
        shadowCam.updateProjectionMatrix();
        shadowMatrix.multiplyMatrices(shadowCam.projectionMatrix, shadowCam.matrixWorldInverse);
        const prevGrid = gridHelper.visible;
        transGroup.visible = false;
        lodGroup.visible = false;
        regionGroup.visible = false;
        pinGroup.visible = false;
        ghostGroup.visible = false;
        displayGroup.visible = false;
        measureGroup.visible = false;
        loftPreviewGroup.visible = false;
        auditGroup.visible = false;
        gridHelper.visible = false;
        scene.overrideMaterial = matShadowDepth;
        renderer.setRenderTarget(shadowRT);
        renderer.clear();
        renderer.render(scene, shadowCam);
        renderer.setRenderTarget(null);
        scene.overrideMaterial = null;
        transGroup.visible = true;
        lodGroup.visible = true;
        regionGroup.visible = true;
        pinGroup.visible = true;
        ghostGroup.visible = true;
        displayGroup.visible = true;
        measureGroup.visible = true;
        loftPreviewGroup.visible = true;
        auditGroup.visible = true;
        gridHelper.visible = prevGrid;
    }
    for (const b of billboardNodes) {
        if (b.mode === "vertical") {
            b.node.lookAt(camera.position.x, b.node.position.y, camera.position.z);
        }
        else {
            b.node.lookAt(camera.position);
        }
    }
    renderer.render(scene, camera);
}
// ============================================================================
// v1.0.0 Pillar 1: Perceptual CIELAB Hex Gradient Solver & Baked-AO Painter
// ============================================================================
function startGradEyedropper(idx) {
    gradPickingStopIdx = idx;
    showToast(`请点击 3D 场景中的方块作为渐变色标 #${idx + 1}`, 2400);
}
async function finishGradEyedropper(pt) {
    const idx = gradPickingStopIdx;
    gradPickingStopIdx = null;
    if (idx === null)
        return;
    try {
        const qs = new URLSearchParams({
            x: String(pt[0]),
            y: String(pt[1]),
            z: String(pt[2]),
        });
        if (viewingWorldId)
            qs.set("world", viewingWorldId);
        const res = await fetch(`/api/block_at?${qs.toString()}`);
        const data = await parseJsonSafe(res);
        if (res.ok && data.ok && !data.is_air) {
            const clean = String(data.block || "")
                .split("[")[0]
                .replace(/^minecraft:/, "");
            const inp = optionalElement(`gradStop${idx}`, "input");
            if (inp)
                inp.value = clean;
            showToast(`渐变色标 #${idx + 1} 已设为 ${clean}`, 1800);
            await solveCielabGradient();
        }
    }
    catch (_) { }
}
async function solveCielabGradient() {
    const stops = [0, 1, 2]
        .map((i) => (optionalElement(`gradStop${i}`, "input")?.value || "").trim())
        .filter(Boolean);
    if (stops.length < 2) {
        showToast("请至少填写 2 个 Hex 色号或方块名！", 2400);
        return;
    }
    const btn = optionalElement("btnSolveGradient", "button");
    if (btn) {
        btn.disabled = true;
        btn.innerText = "正在 CIELAB 求解...";
    }
    try {
        const res = await fetch("/api/color/solve_gradient", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({
                world_id: viewingWorldId,
                stops,
                steps: Number(optionalElement("gradSteps", "input")?.value || 6),
                full_cubes_only: optionalElement("gradFullOnly", "input")?.checked !== false,
                exclude_gravity: !!optionalElement("gradExclGrav", "input")?.checked,
                include_mods: optionalElement("gradIncMods", "input")?.checked !== false,
                max_roughness: Number(optionalElement("gradMaxRough", "input")?.value || 0.26),
                face: optionalElement("gradFaceSel", "select")?.value || "side",
            }),
        });
        const data = await parseJsonSafe(res);
        if (!res.ok || !data.ok)
            throw new Error(data.error || "CIELAB 渐变求解失败");
        solvedGradientData = data.result;
        const sw = optionalElement("gradSwatches", "div");
        if (sw) {
            sw.innerHTML = (solvedGradientData.stops || [])
                .map((st, i) => `
        <span class="grad-chip" data-click="selectBrushBlockWithToast" data-click-args="${escAttrJson([st.block])}" title="#${i + 1} ${escHtml(st.block)} · 实际色 ${escHtml(st.block_hex)} · ΔE=${st.delta_e.toFixed(1)} · 粗糙度=${st.roughness.toFixed(2)}">
          <span class="grad-dot" style="background:${safeCssHex(st.block_hex)};"></span>
          <span>${escHtml(st.block.replace(/^minecraft:/, ""))}</span>
        </span>
      `)
                .join("");
        }
        showToast(`CIELAB 已求解 ${solvedGradientData.palette.length} 阶丝滑渐变色带！`, 2200);
    }
    catch (e) {
        showToast("色号求解失败: " + errorMessage(e), 3000);
    }
    finally {
        if (btn) {
            btn.disabled = false;
            btn.innerHTML = uiIcon("paint") + "CIELAB 自动求解丝滑渐变色带";
        }
    }
}
function loadSolvedGradientToBrush() {
    if (!solvedGradientData || !solvedGradientData.palette?.length) {
        showToast("请先点击「CIELAB 自动求解丝滑渐变色带」！", 2200);
        return;
    }
    const sel = optionalElement("brushPaintPreset", "select");
    if (sel)
        sel.value = "custom_cielab";
    const pm = optionalElement("brushPaintMode", "select");
    const gm = optionalElement("gradPaintModeSel", "select")?.value || "baked_ao";
    if (pm && ["vertical", "directional_light", "baked_ao"].includes(gm))
        pm.value = gm;
    setBrushPanelTab("sculpt");
    setBrushTool("paint");
    showToast("已将 CIELAB 渐变色带载入做旧笔刷，直接点涂建筑表面！", 2400);
}
async function copySolvedGradientNames() {
    if (!solvedGradientData || !solvedGradientData.palette?.length) {
        showToast("尚无已求解的渐变色带", 1800);
        return;
    }
    const txt = solvedGradientData.palette.join(", ");
    try {
        await navigator.clipboard.writeText(txt);
        showToast("已复制方块渐变色带列表", 1800);
    }
    catch (_) {
        showToast(txt, 3000);
    }
}
async function runPaintGradientRegion() {
    const stops = [0, 1, 2]
        .map((i) => (optionalElement(`gradStop${i}`, "input")?.value || "").trim())
        .filter(Boolean);
    const pal = solvedGradientData && solvedGradientData.palette.length >= 2
        ? solvedGradientData.palette
        : [];
    if (pal.length < 2 && stops.length < 2) {
        showToast("请先求解渐变色带或输入 2 个起止色号！", 2400);
        return;
    }
    const btn = optionalElement("btnPaintGradientRegion", "button");
    if (btn) {
        btn.disabled = true;
        btn.innerText = "正在绘画式涂装...";
    }
    try {
        const ptA = brushSelA || pickedPtA;
        const ptB = brushSelB || pickedPtB;
        const bounds = ptA && ptB ? boxFromCorners(ptA, ptB) : null;
        const mode = optionalElement("gradPaintModeSel", "select")?.value || "baked_ao";
        const res = await fetch("/api/color/paint_region", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({
                world_id: viewingWorldId,
                bounds,
                palette: pal,
                stops: pal.length >= 2 ? [] : stops,
                steps: Number(optionalElement("gradSteps", "input")?.value || 6),
                mode,
                invert: !!optionalElement("gradInvert", "input")?.checked,
                noise_strength: Number(optionalElement("gradNoiseStr", "input")?.value || 0.16),
                noise_scale: 0.22,
                only_exposed: optionalElement("gradOnlyExp", "input")?.checked !== false,
                preserve_properties: true,
                exclude_gravity: !!optionalElement("gradExclGrav", "input")?.checked,
                mask: readBrushMaskPayload(),
            }),
        });
        const data = await parseJsonSafe(res);
        if (!res.ok || !data.ok)
            throw new Error(data.error || "渐变涂装失败");
        const r = data.result;
        lastUndoDepth = r.undo_depth || lastUndoDepth + 1;
        showToast(`渐变涂装 (${mode}) 完成！已上色 ${r.blocks_painted.toLocaleString()} 格 · Ctrl+Z 可撤销`, 2800);
    }
    catch (e) {
        showToast("渐变涂装失败: " + errorMessage(e), 3000);
    }
    finally {
        if (btn) {
            btn.disabled = false;
            btn.innerHTML =
                uiIcon("brush") + "一键涂装当前选区 / 全建筑 (Ctrl+Z可撤)";
        }
    }
}
// ============================================================================
// v1.0.0 Pillar 3: Interactive 3D Display Entity Micro-Sculpt Studio
// ============================================================================
function raycastDisplayEntityId(clientX, clientY) {
    if (!displayGroup.children.length)
        return null;
    const rect = canvas.getBoundingClientRect();
    const ndc = new THREE.Vector2(((clientX - rect.left) / rect.width) * 2 - 1, -((clientY - rect.top) / rect.height) * 2 + 1);
    const rc = new THREE.Raycaster();
    rc.setFromCamera(ndc, camera);
    const hits = rc.intersectObjects(displayGroup.children, true);
    for (const h of hits) {
        let cur = h.object;
        while (cur) {
            if (typeof cur.userData.displayId === "string" && cur.userData.displayId)
                return cur.userData.displayId;
            cur = cur.parent;
        }
    }
    return null;
}
function toggleDisplayDock(force) {
    displayOpen = typeof force === "boolean" ? force : !displayOpen;
    if (displayOpen)
        closeAllStudioPanels("display");
    optionalElement("btnDisplay", "button")?.classList.toggle("active", displayOpen);
    optionalElement("displayDock", "div")?.classList.toggle("open", displayOpen);
    if (!displayOpen) {
        dePlaceMode = false;
        optionalElement("btnDePlace3d", "button")?.classList.remove("active");
    }
    else {
        renderDisplayStudioUi();
    }
}
function toggleDePlaceMode() {
    dePlaceMode = !dePlaceMode;
    optionalElement("btnDePlace3d", "button")?.classList.toggle("active", dePlaceMode);
    if (dePlaceMode) {
        showToast("请在 3D 视口中点击任意表面放置展示实体（再点按钮退出放置）", 2400);
    }
}
async function spawnDisplayAtPos(pos) {
    const kind = optionalElement("deNewKind", "select")?.value || "block_display";
    const entry = {
        kind,
        pos: [
            Number(pos[0].toFixed(2)),
            Number(pos[1].toFixed(2)),
            Number(pos[2].toFixed(2)),
        ],
        scale: kind === "block_display" ? [0.5, 0.5, 0.5] : [1.0, 1.0, 1.0],
        yaw: 0,
        pitch: 0,
        roll: 0,
        block: kind === "block_display"
            ? brushBlock || "minecraft:spruce_log"
            : undefined,
        item: kind === "item_display" ? "minecraft:nether_star" : undefined,
        text: kind === "text_display" ? "Ouranix 微雕招牌" : undefined,
        text_color: "gold",
        bold: true,
        billboard: kind === "text_display" ? "center" : "fixed",
        bright: true,
        tag: "studio_micro",
    };
    try {
        const qs = viewingWorldId
            ? `?world=${encodeURIComponent(viewingWorldId)}`
            : "";
        const res = await fetch(`/api/display_entities${qs}`, {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify(entry),
        });
        const data = await parseJsonSafe(res);
        if (!res.ok)
            throw new Error(data.error || "放置展示实体失败");
        // Fetch fresh list & auto-select newest entity!
        const lr = await fetch(`/api/display_entities${qs}`);
        const ld = await parseJsonSafe(lr);
        if (ld.ok &&
            Array.isArray(ld.display_entities) &&
            ld.display_entities.length > 0) {
            selectedDisplayId =
                ld.display_entities[ld.display_entities.length - 1].id;
            renderDisplayEntities3D(ld.display_entities);
        }
        dePlaceMode = false;
        optionalElement("btnDePlace3d", "button")?.classList.remove("active");
        showToast(`已放置 ${kind}，可在左侧实时微调亚格位置/缩放/旋转！`, 2200);
    }
    catch (e) {
        showToast("放置展示实体失败: " + errorMessage(e), 2800);
    }
}
async function spawnDisplayAtFocus() {
    const t = controls.target;
    await spawnDisplayAtPos([
        Math.round(t.x) + 0.5,
        Math.round(t.y) + 1.0,
        Math.round(t.z) + 0.5,
    ]);
}
function renderDisplayStudioUi() {
    const listEl = optionalElement("deList", "div");
    const inspEl = optionalElement("deInspector", "div");
    if (!listEl)
        return;
    if (!activeDisplayEntities.length) {
        listEl.innerHTML =
            '<div style="font-size:11px;color:var(--ink-3);text-align:center;padding:8px;">暂无展示实体 · 点上方「点击 3D 放置」或「+ 新建」</div>';
        if (inspEl)
            inspEl.style.display = "none";
        selectedDisplayId = null;
        return;
    }
    if (selectedDisplayId &&
        !activeDisplayEntities.some((d) => d.id === selectedDisplayId)) {
        selectedDisplayId = null;
    }
    listEl.innerHTML = activeDisplayEntities
        .map((de, idx) => {
        const icon = uiIcon(de.kind === "text_display"
            ? "chat"
            : de.kind === "item_display"
                ? "sparkles"
                : "cube");
        const label = de.kind === "text_display"
            ? de.text || "text_display"
            : de.kind === "item_display"
                ? de.item_id || "item"
                : (de.block_spec || "block").replace(/^minecraft:/, "");
        const act = de.id === selectedDisplayId ? " active" : "";
        return `<div class="de-item${act}" data-click="selectDisplayEntity" data-click-args="${escAttrJson([de.id])}">
      <span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">${icon} #${idx + 1} ${escHtml(label)}</span>
      <span style="font-family:var(--mono);font-size:9.5px;color:#94a3b8;flex-shrink:0;">${de.tag
            ? "#" + escHtml(de.tag)
            : de.pos.map((n) => n.toFixed(1)).join(",")}</span>
    </div>`;
    })
        .join("");
    const sel = activeDisplayEntities.find((d) => d.id === selectedDisplayId);
    if (!inspEl)
        return;
    if (!sel) {
        inspEl.style.display = "none";
        return;
    }
    inspEl.style.display = "flex";
    requiredElement("deSelTitle", "strong").innerText = sel.id;
    requiredElement("deSelKindPill", "span").innerText = sel.kind;
    requiredElement("dePosX", "input").value = Number(sel.pos[0]).toFixed(2);
    requiredElement("dePosY", "input").value = Number(sel.pos[1]).toFixed(2);
    requiredElement("dePosZ", "input").value = Number(sel.pos[2]).toFixed(2);
    requiredElement("deScX", "input").value = Number(sel.scale[0]).toFixed(2);
    requiredElement("deScY", "input").value = Number(sel.scale[1]).toFixed(2);
    requiredElement("deScZ", "input").value = Number(sel.scale[2]).toFixed(2);
    requiredElement("deYaw", "input").value = Number(sel.yaw || 0).toFixed(1);
    requiredElement("dePitch", "input").value = Number(sel.pitch || 0).toFixed(1);
    requiredElement("deRoll", "input").value = Number(sel.roll || 0).toFixed(1);
    requiredElement("deBlockSpec", "input").value = sel.block_spec || "";
    requiredElement("deTag", "input").value = sel.tag || "";
    requiredElement("deTextInp", "input").value = sel.text || "";
    requiredElement("deTextCol", "input").value = sel.text_color || "white";
    requiredElement("deItemId", "input").value = sel.item_id || "";
    requiredElement("deTagItem", "input").value = sel.tag || "";
    requiredElement("deBright", "input").checked = !!sel.bright;
    requiredElement("deBillboard", "select").value = sel.billboard || "fixed";
    requiredElement("deBlockRow", "div").style.display =
        sel.kind === "block_display" ? "grid" : "none";
    requiredElement("deTextRow", "div").style.display =
        sel.kind === "text_display" ? "grid" : "none";
    requiredElement("deItemRow", "div").style.display =
        sel.kind === "item_display" ? "grid" : "none";
}
function selectDisplayEntity(id) {
    selectedDisplayId = id;
    renderDisplayEntities3D(activeDisplayEntities);
}
function nudgeDePos(axis, delta) {
    const ids = ["dePosX", "dePosY", "dePosZ"];
    const el = optionalElement(ids[axis], "input");
    if (!el)
        return;
    el.value = (Number(el.value || 0) + delta).toFixed(2);
    applySelectedDeUpdate();
}
function snapDeAngle(deg) {
    const el = optionalElement("deYaw", "input");
    if (el)
        el.value = String(deg);
    applySelectedDeUpdate();
}
let deUpdateTimer;
function applySelectedDeUpdate() {
    if (!selectedDisplayId)
        return;
    clearTimeout(deUpdateTimer);
    deUpdateTimer = setTimeout(async () => {
        const sel = activeDisplayEntities.find((d) => d.id === selectedDisplayId);
        if (!sel)
            return;
        const payload = {
            world_id: viewingWorldId,
            id: selectedDisplayId,
            pos: [
                Number(optionalElement("dePosX", "input")?.value || sel.pos[0]),
                Number(optionalElement("dePosY", "input")?.value || sel.pos[1]),
                Number(optionalElement("dePosZ", "input")?.value || sel.pos[2]),
            ],
            scale: [
                Number(optionalElement("deScX", "input")?.value || sel.scale[0]),
                Number(optionalElement("deScY", "input")?.value || sel.scale[1]),
                Number(optionalElement("deScZ", "input")?.value || sel.scale[2]),
            ],
            yaw: Number(optionalElement("deYaw", "input")?.value || 0),
            pitch: Number(optionalElement("dePitch", "input")?.value || 0),
            roll: Number(optionalElement("deRoll", "input")?.value || 0),
            block_spec: sel.kind === "block_display"
                ? optionalElement("deBlockSpec", "input")?.value || sel.block_spec
                : undefined,
            item_id: sel.kind === "item_display"
                ? optionalElement("deItemId", "input")?.value || sel.item_id
                : undefined,
            text: sel.kind === "text_display"
                ? optionalElement("deTextInp", "input")?.value || ""
                : undefined,
            text_color: sel.kind === "text_display"
                ? optionalElement("deTextCol", "input")?.value || "white"
                : undefined,
            bright: !!optionalElement("deBright", "input")?.checked,
            billboard: optionalElement("deBillboard", "select")?.value || "fixed",
            tag: optionalElement("deTag", "input")?.value || "",
        };
        try {
            const res = await fetch("/api/display_entities/update", {
                method: "POST",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify(payload),
            });
            const data = await parseJsonSafe(res);
            if (res.ok && data.ok && data.display_entities) {
                renderDisplayEntities3D(data.display_entities);
            }
        }
        catch (_) { }
    }, 90);
}
async function mirrorSelectedDe(mode) {
    if (!selectedDisplayId)
        return;
    const origin = [brushSymOrigin[0] + 0.5, brushSymOrigin[1] + 0.5];
    try {
        const res = await fetch("/api/display_entities/mirror", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({
                world_id: viewingWorldId,
                id: selectedDisplayId,
                mode,
                origin,
                offset: [1.0, 0.0, 0.0],
            }),
        });
        const data = await parseJsonSafe(res);
        if (!res.ok || !data.ok)
            throw new Error(data.error || "复制/镜像失败");
        if (Array.isArray(data.created) && data.created.length > 0) {
            selectedDisplayId = data.created[0].id;
        }
        if (data.display_entities)
            renderDisplayEntities3D(data.display_entities);
        showToast(`展示实体 ${mode} 成功 (+${data.created_count} 个) · Ctrl+Z 可撤销`, 2000);
    }
    catch (e) {
        showToast("展示实体镜像失败: " + errorMessage(e), 2600);
    }
}
async function deleteSelectedDe() {
    if (!selectedDisplayId)
        return;
    try {
        const res = await fetch("/api/display_entities/delete", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ world_id: viewingWorldId, id: selectedDisplayId }),
        });
        const data = await parseJsonSafe(res);
        if (!res.ok || !data.ok)
            throw new Error(data.error || "删除失败");
        selectedDisplayId = null;
        if (data.display_entities)
            renderDisplayEntities3D(data.display_entities);
        showToast("已删除展示实体 · Ctrl+Z 可撤销", 1800);
    }
    catch (e) {
        showToast("删除失败: " + errorMessage(e), 2400);
    }
}
function exportDisplayOrnamentJson() {
    if (!activeDisplayEntities.length) {
        showToast("当前没有展示实体可打包", 2000);
        return;
    }
    const blob = new Blob([
        JSON.stringify({ ouranix_ornament_v1: true, entities: activeDisplayEntities }, null, 2),
    ], { type: "application/json" });
    const a = document.createElement("a");
    a.href = URL.createObjectURL(blob);
    a.download = `ouranix_display_ornament_${Date.now()}.json`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 2000);
    showToast(`已打包 ${activeDisplayEntities.length} 个展示实体为可复用微雕饰件 JSON！`, 2200);
}
async function importDisplayOrnamentJson(ev) {
    const file = ev.target instanceof HTMLInputElement ? ev.target.files?.[0] : undefined;
    if (!file)
        return;
    try {
        const txt = await file.text();
        const obj = JSON.parse(txt);
        const values = Array.isArray(obj)
            ? obj
            : isRecord(obj) && Array.isArray(obj.entities)
                ? obj.entities
                : [];
        const list = values.filter(isRecord);
        if (!list.length)
            throw new Error("JSON 中没有找到展示实体数组");
        const entries = list.map((d) => ({
            kind: d.kind || "block_display",
            pos: d.pos || [0.5, 65, 0.5],
            scale: d.scale || [1, 1, 1],
            yaw: d.yaw || 0,
            pitch: d.pitch || 0,
            roll: d.roll || 0,
            translation: d.translation || [0, 0, 0],
            block: d.block_spec || d.block,
            item: d.item_id || d.item,
            text: d.text,
            text_color: d.text_color,
            bold: d.bold,
            billboard: d.billboard || "fixed",
            bright: d.bright !== false,
            tag: d.tag || "imported_ornament",
        }));
        const qs = viewingWorldId
            ? `?world=${encodeURIComponent(viewingWorldId)}`
            : "";
        const res = await fetch(`/api/display_entities${qs}`, {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ entries }),
        });
        if (!res.ok)
            throw new Error("导入失败");
        const lr = await fetch(`/api/display_entities${qs}`);
        const ld = await parseJsonSafe(lr);
        if (ld.ok)
            renderDisplayEntities3D(ld.display_entities || []);
        showToast(`已导入 ${entries.length} 个微雕展示实体！`, 2200);
    }
    catch (e) {
        showToast("导入微雕 JSON 失败: " + errorMessage(e), 2800);
    }
    finally {
        if (ev.target instanceof HTMLInputElement)
            ev.target.value = "";
    }
}
async function generateCreativeMcFunction() {
    const preset = optionalElement("deMcfPreset", "select")?.value || "displays";
    const sel = activeDisplayEntities.find((d) => d.id === selectedDisplayId);
    const pos = sel
        ? sel.pos
        : [
            Math.round(controls.target.x) + 0.5,
            Math.round(controls.target.y) + 1.0,
            Math.round(controls.target.z) + 0.5,
        ];
    try {
        const res = await fetch("/api/display_entities/mcfunction", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({
                world_id: viewingWorldId,
                preset,
                pos,
                item_id: (optionalElement("deMcfItem", "input")?.value || "minecraft:lantern").trim(),
                pose: optionalElement("deMcfPose", "select")?.value || "hanging_lantern",
                facing: 3,
                small: true,
            }),
        });
        const data = await parseJsonSafe(res);
        if (!res.ok || !data.ok)
            throw new Error(data.error || "生成命令失败");
        const out = optionalElement("deMcfOut", "textarea");
        if (out)
            out.value = data.commands || "";
        showToast(`已生成 MC ${data.mc_version} 精确 .mcfunction 命令 (${data.line_count} 行)`, 2200);
    }
    catch (e) {
        showToast("生成命令失败: " + errorMessage(e), 2600);
    }
}
async function copyDeMcfOut() {
    const txt = optionalElement("deMcfOut", "textarea")?.value || "";
    if (!txt) {
        showToast("请先点击「生成命令」", 1800);
        return;
    }
    try {
        await navigator.clipboard.writeText(txt);
        showToast("已复制 .mcfunction 命令到剪贴板！", 1800);
    }
    catch (_) {
        showToast("请手动全选文本框复制", 2000);
    }
}
// ============================================================================
// v1.0.0 Pillar 4: Region Design Variants (Branches A/B/C) & Split-Screen Compare
// ============================================================================
function renderFrameOnceForCapture(mime = "image/jpeg", quality = 0.9) {
    try {
        renderer.render(scene, camera);
        return renderer.domElement.toDataURL(mime, quality);
    }
    catch (_) {
        return "";
    }
}
function captureSmallThumbnail() {
    try {
        renderer.render(scene, camera);
        const src = renderer.domElement;
        const tw = 160, th = 112;
        const c = document.createElement("canvas");
        c.width = tw;
        c.height = th;
        const ctx = canvas2d(c);
        ctx.drawImage(src, 0, 0, tw, th);
        return c.toDataURL("image/jpeg", 0.72);
    }
    catch (_) {
        return "";
    }
}
async function toggleVariantDock(force) {
    variantOpen = typeof force === "boolean" ? force : !variantOpen;
    if (variantOpen)
        closeAllStudioPanels("variants");
    optionalElement("btnVariants", "button")?.classList.toggle("active", variantOpen);
    optionalElement("variantDock", "div")?.classList.toggle("open", variantOpen);
    if (variantOpen) {
        updateVariantRegionLabel();
        await refreshVariantsList();
    }
}
function updateVariantRegionLabel() {
    const el = optionalElement("varRegionTxt", "span");
    if (!el)
        return;
    const ptA = brushSelA || pickedPtA;
    const ptB = brushSelB || pickedPtB;
    if (ptA && ptB) {
        const x0 = Math.min(ptA[0], ptB[0]), x1 = Math.max(ptA[0], ptB[0]);
        const y0 = Math.min(ptA[1], ptB[1]), y1 = Math.max(ptA[1], ptB[1]);
        const z0 = Math.min(ptA[2], ptB[2]), z1 = Math.max(ptA[2], ptB[2]);
        el.innerText = `局部选区 ${x1 - x0 + 1}×${y1 - y0 + 1}×${z1 - z0 + 1}`;
    }
    else {
        el.innerText = "范围: 自动覆盖全场景建筑";
    }
}
async function refreshVariantsList() {
    try {
        const qs = viewingWorldId
            ? `?world=${encodeURIComponent(viewingWorldId)}`
            : "";
        const res = await fetch(`/api/variants/list${qs}`);
        const data = await parseJsonSafe(res);
        if (res.ok && data.ok) {
            activeVariants = data.variants || [];
            updateVariantBadgeUi(activeVariants.length);
            renderVariantsUi();
        }
    }
    catch (_) { }
}
function renderVariantsUi() {
    const listEl = optionalElement("variantList", "div");
    const selL = optionalElement("varCmpLeftSel", "select");
    const selR = optionalElement("varCmpRightSel", "select");
    if (!listEl)
        return;
    if (!activeVariants.length) {
        listEl.innerHTML =
            '<div style="font-size:11px;color:var(--ink-3);text-align:center;padding:12px 6px;">暂无已保存方案 · 点击「保存分支」拍下当前方案 A，改完材质/形态后再存方案 B！</div>';
        if (selL)
            selL.innerHTML = '<option value="">请至少保存 2 个方案</option>';
        if (selR)
            selR.innerHTML = '<option value="">请至少保存 2 个方案</option>';
        return;
    }
    listEl.innerHTML = activeVariants
        .map((v) => `
    <div class="var-card${v.active ? " active" : ""}">
      ${safeImgSrc(v.thumbnail)
        ? `<img class="var-thumb" src="${safeImgSrc(v.thumbnail)}" alt="" />`
        : `<div class="var-thumb" style="display:flex;align-items:center;justify-content:center;font-size:16px;">${uiIcon("variants")}</div>`}
      <div style="flex:1;min-width:0;display:flex;flex-direction:column;gap:3px;">
        <div style="display:flex;align-items:center;gap:5px;">
          <strong style="font-size:11.5px;color:#f1f5f9;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">${escHtml(v.name)}</strong>
          ${v.active
        ? '<span style="font-size:9.5px;padding:1px 5px;border-radius:999px;background:rgba(52,211,153,0.24);color:#6ee7b7;flex-shrink:0;">当前</span>'
        : ""}
        </div>
        <div style="font-size:10px;color:var(--ink-3);font-family:var(--mono);">${v.block_count.toLocaleString()} 方块 · ${v.unique_blocks} 材质${v.display_count ? ` · ${v.display_count} 实体` : ""}</div>
        <div style="display:flex;gap:4px;margin-top:2px;">
          <button class="mini-btn" style="flex:1;background:rgba(56,189,248,0.18);border-color:rgba(56,189,248,0.45);color:#bae6fd;" data-click="applyDesignVariant" data-click-args="${escAttrJson([v.id])}">切换</button>
          <button class="mini-btn" style="background:rgba(16,185,129,0.20);border-color:rgba(16,185,129,0.48);color:#a7f3d0;" data-click="commitDesignVariant" data-click-args="${escAttrJson([v.id])}" title="敲定此方案并保存落盘">${uiIcon("check")} 敲定</button>
          <button class="icon-btn mini-btn del" data-click="deleteDesignVariant" data-click-args="${escAttrJson([v.id])}" title="删除方案分支" aria-label="删除方案分支">${uiIcon("trash")}</button>
        </div>
      </div>
    </div>
  `)
        .join("");
    if (selL && selR) {
        const prevL = selL.value;
        const prevR = selR.value;
        const opts = activeVariants
            .map((v) => `<option value="${escHtml(v.id)}">${escHtml(v.name)}</option>`)
            .join("");
        selL.innerHTML = opts;
        selR.innerHTML = opts;
        if (activeVariants.some((v) => v.id === prevL))
            selL.value = prevL;
        else
            selL.value = activeVariants[0].id;
        if (activeVariants.some((v) => v.id === prevR))
            selR.value = prevR;
        else
            selR.value = activeVariants[Math.min(1, activeVariants.length - 1)].id;
    }
}
async function saveCurrentVariant() {
    const inp = optionalElement("varNameInp", "input");
    const rawName = (inp?.value || "").trim();
    const ptA = brushSelA || pickedPtA;
    const ptB = brushSelB || pickedPtB;
    const bounds = ptA && ptB ? boxFromCorners(ptA, ptB) : null;
    const thumb = captureSmallThumbnail();
    try {
        const res = await fetch("/api/variants/save", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({
                world_id: viewingWorldId,
                name: rawName,
                bounds,
                thumbnail: thumb,
            }),
        });
        const data = await parseJsonSafe(res);
        if (!res.ok || !data.ok)
            throw new Error(data.error || "保存方案分支失败");
        activeVariants = data.variants || [];
        updateVariantBadgeUi(activeVariants.length);
        renderVariantsUi();
        if (inp)
            inp.value = "";
        showToast(`已保存设计方案分支「${data.variant.name}」(${data.variant.block_count.toLocaleString()} 方块)`, 2400);
    }
    catch (e) {
        showToast("保存分支失败: " + errorMessage(e), 2800);
    }
}
async function applyDesignVariant(id, silent = false) {
    try {
        const res = await fetch("/api/variants/apply", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ world_id: viewingWorldId, id }),
        });
        const data = await parseJsonSafe(res);
        if (!res.ok || !data.ok)
            throw new Error(data.error || "切换方案失败");
        activeVariants = data.variants || activeVariants;
        updateVariantBadgeUi(activeVariants.length);
        renderVariantsUi();
        if (!silent)
            showToast(`已无损切换至「${data.variant.name}」· Ctrl+Z 可撤销`, 2200);
        return true;
    }
    catch (e) {
        if (!silent)
            showToast("切换方案失败: " + errorMessage(e), 2800);
        return false;
    }
}
let committingVariant = false;
async function commitDesignVariant(id) {
    if (!id || committingVariant)
        return;
    committingVariant = true;
    showToast("正在敲定并保存方案...", 2000);
    try {
        const res = await fetch("/api/variants/commit", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({
                world_id: viewingWorldId,
                id,
                prune_others: false,
            }),
        });
        const data = await parseJsonSafe(res);
        if (!res.ok || !data.ok)
            throw new Error(data.error || "敲定方案失败");
        activeVariants = data.variants || [];
        renderVariantsUi();
        // Auto-save workflow to disk upon final commit!
        if (viewingWorldId) {
            fetch(`/api/workflows/${encodeURIComponent(viewingWorldId)}/save`, {
                method: "POST",
            }).catch(() => { });
        }
        showToast(`已敲定「${data.variant.name}」并同步落盘保存！`, 2600);
    }
    catch (e) {
        showToast("敲定方案失败: " + errorMessage(e), 2800);
    }
    finally {
        committingVariant = false;
    }
}
async function deleteDesignVariant(id) {
    try {
        const res = await fetch("/api/variants/delete", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ world_id: viewingWorldId, id }),
        });
        const data = await parseJsonSafe(res);
        if (!res.ok || !data.ok)
            throw new Error(data.error || "删除失败");
        activeVariants = data.variants || [];
        updateVariantBadgeUi(activeVariants.length);
        renderVariantsUi();
        showToast("已删除设计方案分支", 1800);
    }
    catch (e) {
        showToast("删除分支失败: " + errorMessage(e), 2400);
    }
}
function setVariantWipePct(pct) {
    const clamped = Math.max(4, Math.min(96, pct));
    variantCompareState.pct = clamped;
    const img = optionalElement("variantCompareImg", "img");
    const line = optionalElement("variantWipeLine", "div");
    const handle = optionalElement("variantWipeHandle", "div");
    if (img)
        img.style.clipPath = `inset(0 ${(100 - clamped).toFixed(2)}% 0 0)`;
    if (line)
        line.style.left = `${clamped.toFixed(2)}%`;
    if (handle)
        handle.style.left = `${clamped.toFixed(2)}%`;
}
(function bindVariantWipeDrag() {
    const handle = optionalElement("variantWipeHandle", "div");
    if (!handle)
        return;
    let dragging = false;
    handle.addEventListener("pointerdown", (e) => {
        dragging = true;
        handle.setPointerCapture(e.pointerId);
        e.stopPropagation();
    });
    window.addEventListener("pointermove", (e) => {
        if (!dragging)
            return;
        const pct = (e.clientX / Math.max(1, window.innerWidth)) * 100;
        setVariantWipePct(pct);
    });
    window.addEventListener("pointerup", () => {
        dragging = false;
    });
})();
function waitMs(ms) {
    return new Promise((r) => setTimeout(r, ms));
}
async function startVariantSplitCompare(explicitLeftId, explicitRightId) {
    if (explicitLeftId &&
        explicitRightId &&
        (!activeVariants.some((v) => v.id === explicitLeftId) ||
            !activeVariants.some((v) => v.id === explicitRightId))) {
        await refreshVariantsList();
    }
    if (activeVariants.length < 2) {
        showToast("请至少保存 2 个不同的设计方案分支后再开启分屏对比！", 2600);
        return;
    }
    const leftId = explicitLeftId || optionalElement("varCmpLeftSel", "select")?.value;
    const rightId = explicitRightId || optionalElement("varCmpRightSel", "select")?.value;
    if (!leftId || !rightId || leftId === rightId) {
        showToast("请选择 2 个不同的方案作为左 A 与右 B！", 2400);
        return;
    }
    variantCompareState = { active: true, leftId, rightId, pct: 50 };
    toggleVariantDock(false);
    await refreshVariantSplitCompare();
}
async function refreshVariantSplitCompare() {
    if (!variantCompareState.active)
        return;
    const { leftId, rightId } = variantCompareState;
    const vL = activeVariants.find((v) => v.id === leftId);
    const vR = activeVariants.find((v) => v.id === rightId);
    if (!vL || !vR) {
        stopVariantSplitCompare();
        return;
    }
    const overlay = optionalElement("variantCompareOverlay", "div");
    const bar = optionalElement("variantCompareBar", "div");
    if (overlay)
        overlay.classList.remove("open");
    showToast(`正在同步分屏视角: 「${vL.name}」 vs 「${vR.name}」...`, 1600);
    // 1) Switch to Left Variant A, wait briefly for WS chunk mesh streaming, capture crisp frame!
    await applyDesignVariant(vL.id, true);
    await waitMs(380);
    const imgData = renderFrameOnceForCapture("image/jpeg", 0.92);
    // 2) Switch live WebGL canvas to Right Variant B!
    await applyDesignVariant(vR.id, true);
    await waitMs(220);
    const img = optionalElement("variantCompareImg", "img");
    if (img && imgData)
        img.src = imgData;
    requiredElement("varWipeLeftLbl", "span").innerText = vL.name;
    requiredElement("varWipeRightLbl", "span").innerText = vR.name;
    setVariantWipePct(variantCompareState.pct || 50);
    if (overlay)
        overlay.classList.add("open");
    if (bar)
        bar.classList.add("open");
    showToast("分屏对比已就绪！左右拖动中间拉杆，随时可旋转镜头后点「同步视角」", 2600);
}
async function adoptCompareSide(side) {
    const id = side === "left" ? variantCompareState.leftId : variantCompareState.rightId;
    stopVariantSplitCompare();
    if (!id)
        return;
    const decision = activeDecisionState.decision;
    if (decision?.status === "pending" &&
        decision.options.some((option) => option.variant_id === id)) {
        await adoptDecisionOption(id);
    }
    else {
        await commitDesignVariant(id);
    }
}
function stopVariantSplitCompare() {
    variantCompareState.active = false;
    optionalElement("variantCompareOverlay", "div")?.classList.remove("open");
    optionalElement("variantCompareBar", "div")?.classList.remove("open");
}
// ============================================================================
// Dual-End Interactive Design Decision Tray (L1 ?decision= Deep Link + L2 Tray)
// ============================================================================
function focusBoundsInViewport(bounds) {
    if (!isBox(bounds))
        return;
    const cx = (bounds[0] + bounds[3]) * 0.5 + 0.5;
    const cy = (bounds[1] + bounds[4]) * 0.5 + 0.5;
    const cz = (bounds[2] + bounds[5]) * 0.5 + 0.5;
    const dx = Math.max(1, bounds[3] - bounds[0] + 1);
    const dy = Math.max(1, bounds[4] - bounds[1] + 1);
    const dz = Math.max(1, bounds[5] - bounds[2] + 1);
    const span = Math.max(dx, dy, dz, 8);
    const dist = span * 1.48 + 6;
    camera.position.set(cx + dist * 0.72, cy + dist * 0.52 + dy * 0.12, cz + dist * 0.72);
    controls.target.set(cx, cy, cz);
    controls.update();
    // An initial world_info frame must not undo an explicit deep-link focus.
    hasFittedOnce = true;
    sendCamPos(true);
}
function renderDecisionTray() {
    const tray = optionalElement("decisionTray", "section");
    const pill = optionalElement("decisionTrayPill", "button");
    const promptEl = optionalElement("decisionTrayPrompt", "strong");
    const cardsEl = optionalElement("decisionCards", "div");
    const pillTxt = optionalElement("decisionTrayPillTxt", "span");
    const dec = activeDecisionState.decision;
    if (!tray || !pill || !cardsEl)
        return;
    if (!dec || dec.status !== "pending") {
        tray.hidden = true;
        pill.hidden = true;
        return;
    }
    if (promptEl)
        promptEl.textContent = dec.prompt || "请选择更偏好的建筑方案";
    if (pillTxt)
        pillTxt.textContent = `待确认方案 (${(dec.options || []).length} 选 1)`;
    if (activeDecisionState.minimized) {
        tray.hidden = true;
        pill.hidden = false;
        return;
    }
    pill.hidden = true;
    tray.hidden = false;
    const opts = Array.isArray(dec.options) ? dec.options : [];
    const isSubmitting = !!activeDecisionState.submitting;
    tray.classList.toggle("is-submitting", isSubmitting);
    const reasonEl = optionalElement("decisionReasonInput", "input");
    if (reasonEl)
        reasonEl.disabled = isSubmitting;
    const skipBtn = tray.querySelector('[data-click="cancelActiveDecision"]');
    if (skipBtn instanceof HTMLButtonElement)
        skipBtn.disabled = isSubmitting;
    cardsEl.classList.toggle("grid-2", opts.length <= 2 || opts.length === 4);
    cardsEl.innerHTML = opts
        .map((opt) => {
        const isPrev = activeDecisionState.previewedVariantId === opt.variant_id;
        const isThisAdopt = isSubmitting &&
            activeDecisionState.submittingVariantId === opt.variant_id;
        const thumbSrc = safeImgSrc(opt.thumbnail);
        const audit = opt.audit || null;
        const blkCnt = audit ? Number(audit.blocking_count || 0) : 0;
        const advCnt = audit ? Number(audit.advisory_count || 0) : 0;
        const auditLbl = audit
            ? blkCnt === 0
                ? advCnt > 0
                    ? `0 阻断 · ${advCnt} 建议`
                    : "0 阻断"
                : `${blkCnt} 阻断`
            : "待校验";
        const axisLbl = opt.axis_value
            ? `${opt.axis || "axis"}: ${opt.axis_value}`
            : opt.axis || "方案";
        const vidArg = escAttrJson([opt.variant_id]);
        const disAttr = isSubmitting ? " disabled" : "";
        return `
      <div class="decision-card${isPrev ? " previewing" : ""}${isThisAdopt ? " adopting" : ""}">
        <div class="decision-thumb-wrap">
          ${thumbSrc
            ? `<img src="${thumbSrc}" alt="" />`
            : `<div style="width:100%;height:100%;display:flex;align-items:center;justify-content:center;color:var(--ink-3);">${uiIcon("variants")}</div>`}
          <span class="decision-key-chip">${Number(opt.index || 1)}</span>
        </div>
        <div class="decision-card-title" title="${escHtml(opt.label || "")}">${escHtml(opt.label || `方案 ${opt.index}`)}</div>
        <div class="decision-card-meta">
          <span class="decision-axis-pill">${escHtml(axisLbl)}</span>
          <span class="decision-audit-pill${blkCnt > 0 ? " warn" : ""}">${escHtml(auditLbl)}</span>
        </div>
        <div class="decision-card-note" title="${escHtml(opt.note || "")}">${escHtml(opt.note || "点击预览在 3D 视口中实时切换观察")}</div>
        <div class="decision-card-btns">
          <button class="mini-btn" data-click="previewDecisionOption" data-click-args="${vidArg}"${disAttr}>预览</button>
          <button class="mini-btn" data-click="compareDecisionOption" data-click-args="${vidArg}"${disAttr}>分屏对比</button>
          <button class="mini-btn adopt-btn${isThisAdopt ? " is-loading" : ""}" data-click="adoptDecisionOption" data-click-args="${vidArg}"${disAttr}>${isThisAdopt ? "应用中..." : "采用"}</button>
        </div>
      </div>
    `;
    })
        .join("");
}
function openDecisionTray(dec, autoFocus = false) {
    if (!dec || dec.status !== "pending")
        return;
    if (activeDecisionState.decision?.id === dec.id) {
        // A snapshot and both WS channels can deliver the same decision. Keep the user's draft.
        activeDecisionState.decision = dec;
        if (!activeDecisionState.submitting) {
            renderDecisionTray();
        }
        return;
    }
    activeDecisionState = {
        decision: dec,
        previewedVariantId: dec.options?.[0]?.variant_id || null,
        minimized: false,
        submitting: false,
        submittingVariantId: null,
    };
    const reasonEl = optionalElement("decisionReasonInput", "input");
    if (reasonEl)
        reasonEl.value = "";
    renderDecisionTray();
    refreshVariantsList();
    if (autoFocus && dec.bounds)
        focusBoundsInViewport(dec.bounds);
}
function closeDecisionTray(id) {
    if (activeDecisionState.decision?.id !== id)
        return;
    activeDecisionState = {
        decision: null,
        previewedVariantId: null,
        minimized: false,
        submitting: false,
        submittingVariantId: null,
    };
    renderDecisionTray();
}
function focusActiveDecisionBounds() {
    const b = activeDecisionState.decision?.bounds;
    if (b) {
        focusBoundsInViewport(b);
        showToast("已将镜头对准当前设计分支区域", 1600);
    }
}
function minimizeDecisionTray() {
    activeDecisionState.minimized = true;
    renderDecisionTray();
}
function restoreDecisionTray() {
    activeDecisionState.minimized = false;
    renderDecisionTray();
}
async function previewDecisionOption(variantId) {
    if (!activeDecisionState.decision?.options.some((option) => option.variant_id === variantId))
        return;
    activeDecisionState.previewedVariantId = variantId;
    renderDecisionTray();
    await applyDesignVariant(variantId, false);
}
async function compareDecisionOption(variantId) {
    const dec = activeDecisionState.decision;
    if (!dec || !Array.isArray(dec.options) || dec.options.length < 2)
        return;
    if (!dec.options.some((option) => option.variant_id === variantId))
        return;
    let leftId = activeDecisionState.previewedVariantId;
    if (!leftId || leftId === variantId) {
        const other = dec.options.find((o) => o.variant_id !== variantId);
        leftId = other ? other.variant_id : null;
    }
    if (!leftId || leftId === variantId)
        return;
    activeDecisionState.minimized = true;
    renderDecisionTray();
    await startVariantSplitCompare(leftId, variantId);
}
async function adoptDecisionOption(variantId) {
    const state = activeDecisionState;
    const dec = state.decision;
    if (!dec ||
        !dec.options.some((option) => option.variant_id === variantId) ||
        state.submitting)
        return;
    state.submitting = true;
    state.submittingVariantId = variantId;
    state.previewedVariantId = variantId;
    renderDecisionTray();
    showToast("正在应用所选方案...", 2400);
    const reason = (optionalElement("decisionReasonInput", "input")?.value || "").trim();
    try {
        const res = await fetch(`/api/decisions/${encodeURIComponent(dec.id)}/answer`, {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({
                variant_id: variantId,
                by: "human_studio",
                reason: reason || undefined,
                prune_others: true,
            }),
        });
        const data = await parseJsonSafe(res);
        if (res.ok && data.ok) {
            if (variantCompareState.active &&
                (!activeDecisionState.decision ||
                    activeDecisionState.decision.id === dec.id))
                stopVariantSplitCompare();
            closeDecisionTray(dec.id);
            const verdict = data.audit_after?.verdict || "";
            showToast(`已采用方案 #${data.chosen_index || "?"} 并同步至 Agent${verdict ? `（合并后审计: ${verdict}）` : ""}`, 3000);
            refreshVariantsList();
        }
        else if (res.status === 409) {
            closeDecisionTray(dec.id);
            showToast(data.error || "该决策已在另一端回答", 2800);
        }
        else {
            showToast(data.error || "提交选择失败", 2800);
        }
    }
    catch (err) {
        showToast(await diagnoseFetchError(err, "提交设计选择失败"), 3000);
    }
    finally {
        if (activeDecisionState.decision &&
            activeDecisionState.decision.id === dec.id) {
            activeDecisionState.submitting = false;
            activeDecisionState.submittingVariantId = null;
            renderDecisionTray();
        }
    }
}
async function adoptPreviewedDecision() {
    if (activeDecisionState.previewedVariantId) {
        await adoptDecisionOption(activeDecisionState.previewedVariantId);
    }
}
async function cancelActiveDecision() {
    const dec = activeDecisionState.decision;
    if (!dec)
        return;
    try {
        await fetch(`/api/decisions/${encodeURIComponent(dec.id)}/cancel`, {
            method: "POST",
        });
    }
    catch (_) { }
    closeDecisionTray(dec.id);
}
// Keyboard 1-4 preview + Enter adopt while Decision Tray is open
window.addEventListener("keydown", (e) => {
    const dec = activeDecisionState.decision;
    if (!dec ||
        dec.status !== "pending" ||
        activeDecisionState.minimized ||
        document.querySelector("dialog[open]"))
        return;
    const tag = (document.activeElement?.tagName || "").toLowerCase();
    if (tag === "input" ||
        tag === "textarea" ||
        tag === "select" ||
        e.isComposing ||
        (document.activeElement instanceof HTMLElement &&
            document.activeElement.isContentEditable))
        return;
    if (e.metaKey ||
        e.ctrlKey ||
        e.altKey ||
        (e.key === "Enter" && (tag === "button" || tag === "a")))
        return;
    if (e.key >= "1" && e.key <= "4") {
        const idx = Number(e.key);
        const opt = (dec.options || []).find((o) => Number(o.index) === idx);
        if (opt) {
            e.preventDefault();
            previewDecisionOption(opt.variant_id);
        }
    }
    else if (e.key === "Enter" && activeDecisionState.previewedVariantId) {
        e.preventDefault();
        adoptDecisionOption(activeDecisionState.previewedVariantId);
    }
    else if (e.key === "Escape") {
        minimizeDecisionTray();
    }
});
async function initDecisionDeepLink() {
    try {
        const decId = linkedDecisionId;
        if (!decId)
            return;
        const res = await fetch(`/api/decisions/${encodeURIComponent(decId)}`, {
            cache: "no-store",
        });
        const data = await parseJsonSafe(res);
        if (!res.ok || !data.ok || !data.decision) {
            showToast(`未找到决策 ${decId}（可能已过期或重启）`, 3200);
            return;
        }
        const dec = data.decision;
        if (dec.world_id && dec.world_id !== viewingWorldId)
            await switchWorkflow(dec.world_id);
        if (dec.status === "pending") {
            openDecisionTray(dec, true);
            showToast(`已定位到待决策分支：${dec.prompt}`, 2800);
        }
        else {
            if (dec.bounds)
                focusBoundsInViewport(dec.bounds);
            showToast(`该决策已结束（状态: ${dec.status}，采用方案 #${dec.chosen_index || "-"}）`, 3000);
        }
    }
    catch (_) { }
}
// ============================================================================
// v1.1.2 Stochastic Prompt Chunk Perturbation Slider Controller (Zero Word Pool)
// ============================================================================
function syncPerturbUi(cfg) {
    if (!cfg)
        return;
    perturbConfig = { ...perturbConfig, ...cfg };
    const pct = Math.round((Number(perturbConfig.intensity) || 0) * 100);
    const enabled = !!perturbConfig.enabled && pct > 0;
    const maxSlots = Number.isFinite(Number(perturbConfig.max_slots))
        ? Number(perturbConfig.max_slots)
        : enabled
            ? pct < 35
                ? 1
                : pct < 68
                    ? 2
                    : pct < 90
                        ? 3
                        : 4
            : 0;
    const maxCoords = Number.isFinite(Number(perturbConfig.max_coords))
        ? Number(perturbConfig.max_coords)
        : enabled
            ? pct < 35
                ? 1
                : pct < 68
                    ? 3
                    : 4
            : 0;
    const zhLbl = !enabled
        ? "关闭"
        : pct < 35
            ? "克制"
            : pct < 68
                ? "均衡"
                : pct < 90
                    ? "大胆"
                    : "高探索";
    const chk = optionalElement("perturbEnableChk", "input");
    const sl = optionalElement("perturbIntensitySlider", "input");
    const pctEl = optionalElement("perturbPctVal", "span");
    const rdEl = optionalElement("perturbReadout", "strong");
    const badge = optionalElement("perturbBadge", "span");
    if (chk)
        chk.checked = !!perturbConfig.enabled;
    if (sl)
        sl.value = String(pct);
    if (pctEl) {
        pctEl.innerText = `${pct}%`;
        pctEl.style.color = !enabled
            ? "#9ba4b4"
            : pct >= 68
                ? "#fbbf24"
                : "#34d399";
    }
    if (rdEl) {
        rdEl.innerText = enabled
            ? `${zhLbl} ${pct}% · ${maxSlots} 槽 · ${maxCoords} 维坐标`
            : "关闭 0% · 严格按原提示词执行";
        rdEl.style.color = !enabled ? "#9ba4b4" : pct >= 68 ? "#fbbf24" : "#34d399";
    }
    if (badge) {
        badge.innerText = enabled ? `${pct}%` : "关";
        badge.classList.toggle("green", enabled);
    }
}
async function loadPerturbConfig() {
    try {
        const res = await fetch("/api/prompt_perturbation");
        if (res.ok) {
            const data = await res.json();
            if (data && data.ok)
                syncPerturbUi(data);
        }
    }
    catch (_) { }
}
let _perturbSaveTimer;
async function savePerturbConfig(enabled, intensity, toastMsg = "") {
    try {
        const res = await fetch("/api/prompt_perturbation", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ enabled, intensity }),
        });
        if (res.ok) {
            const data = await res.json();
            if (data && data.ok) {
                syncPerturbUi(data);
                if (toastMsg)
                    showToast(toastMsg, 2200);
            }
        }
    }
    catch (e) {
        showToast("同步提示词微扰配置失败: " + errorMessage(e), 2600);
    }
}
function togglePerturbDock(force) {
    perturbOpen = typeof force === "boolean" ? force : !perturbOpen;
    if (perturbOpen) {
        closeAllStudioPanels("perturb");
        loadPerturbConfig();
    }
    optionalElement("perturbDock", "aside")?.classList.toggle("open", perturbOpen);
    optionalElement("btnPerturb", "button")?.classList.toggle("active", perturbOpen);
}
function onPerturbToggleChange() {
    const chk = optionalElement("perturbEnableChk", "input");
    const sl = optionalElement("perturbIntensitySlider", "input");
    const enabled = !!chk?.checked;
    let pct = Number(sl?.value || 45);
    if (enabled && pct <= 0) {
        pct = 45;
        if (sl)
            sl.value = "45";
    }
    const intensity = pct / 100;
    syncPerturbUi({
        enabled,
        intensity,
        max_slots: enabled ? (pct < 35 ? 1 : pct < 68 ? 2 : pct < 90 ? 3 : 4) : 0,
        max_coords: enabled ? (pct < 35 ? 1 : pct < 68 ? 3 : 4) : 0,
    });
    savePerturbConfig(enabled, intensity, enabled
        ? `提示词词块微扰已开启（强度 ${pct}%）`
        : "提示词词块微扰已关闭（严格按原词执行）");
}
function onPerturbSliderInput(commitNow) {
    const sl = optionalElement("perturbIntensitySlider", "input");
    const chk = optionalElement("perturbEnableChk", "input");
    const pct = Math.max(0, Math.min(100, Number(sl?.value || 0)));
    const enabled = pct > 0;
    if (chk)
        chk.checked = enabled;
    const intensity = pct / 100;
    syncPerturbUi({
        enabled,
        intensity,
        max_slots: enabled ? (pct < 35 ? 1 : pct < 68 ? 2 : pct < 90 ? 3 : 4) : 0,
        max_coords: enabled ? (pct < 35 ? 1 : pct < 68 ? 3 : 4) : 0,
    });
    clearTimeout(_perturbSaveTimer);
    if (commitNow) {
        savePerturbConfig(enabled, intensity);
    }
    else {
        _perturbSaveTimer = setTimeout(() => savePerturbConfig(enabled, intensity), 180);
    }
}
function setPerturbPreset(enabled, pct) {
    const intensity = Math.max(0, Math.min(100, pct)) / 100;
    syncPerturbUi({ enabled, intensity });
    savePerturbConfig(enabled, intensity, enabled ? `词块微扰已切换至 ${pct}%` : "词块微扰已关闭（严格按原词执行）");
}
async function previewPerturbPrompt() {
    const inp = optionalElement("perturbTestInput", "input");
    const out = optionalElement("perturbPreviewOut", "div");
    const prompt = (inp?.value || "").trim();
    if (!prompt || !out)
        return;
    try {
        const res = await fetch("/api/prompt_perturbation/preview", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ prompt }),
        });
        const data = await res.json();
        const tplHtml = escHtml(data.slot_template || data.original_prompt)
            .replace(/【\+自拟前修饰】/g, '<span style="color:#34d399;font-weight:700;background:rgba(52,211,153,0.14);padding:1px 4px;border-radius:4px;">【+自拟前修饰】</span>')
            .replace(/【\+自拟后修饰】/g, '<span style="color:#fbbf24;font-weight:700;background:rgba(251,191,36,0.14);padding:1px 4px;border-radius:4px;">【+自拟后修饰】</span>')
            .replace(/\[\+expand before\]/g, '<span style="color:#34d399;font-weight:700;background:rgba(52,211,153,0.14);padding:1px 4px;border-radius:4px;">[+expand before]</span>')
            .replace(/\[\+expand after\]/g, '<span style="color:#fbbf24;font-weight:700;background:rgba(251,191,36,0.14);padding:1px 4px;border-radius:4px;">[+expand after]</span>');
        const tags = (data.chunks || [])
            .map((c) => {
            const col = c.action === "leave_blank" ? "#9ba4b4" : "#7dd3fc";
            const act = c.action === "leave_blank"
                ? "留白"
                : c.action === "expand_before"
                    ? "前开槽"
                    : c.action === "expand_after"
                        ? "后开槽"
                        : "前后开槽";
            return `<span style="display:inline-block;margin:2px 4px 0 0;padding:1px 6px;border-radius:999px;border:1px solid rgba(255,255,255,0.12);font-size:10.5px;color:${col};">${escHtml(c.original_chunk)} · ${act}</span>`;
        })
            .join("");
        const coords = (data.orthogonal_coords || [])
            .map((ax) => {
            const ic = ax.axis === "relief_profile"
                ? ""
                : ax.axis === "orientation_axis"
                    ? ""
                    : ax.axis === "massing_silhouette"
                        ? ""
                        : "";
            return `<div style="font-size:10.5px;color:#e2e8f0;background:rgba(167,139,250,0.10);border:1px solid rgba(167,139,250,0.28);border-radius:6px;padding:3px 7px;margin-top:4px;"><span style="color:#c4b5fd;font-weight:600;">${ic} ${escHtml(ax.axis_label_zh)}：</span>${escHtml(ax.value_zh)}</div>`;
        })
            .join("");
        const lockedNote = (data.locked_physical_axes || []).length
            ? `<div style="font-size:10px;color:#9ba4b4;margin-top:4px;">原词已锁定坐标（自动跳过防冲突）：${escHtml(data.locked_physical_axes.join(", "))}</div>`
            : "";
        out.style.display = "block";
        out.innerHTML = `<div style="margin-bottom:5px;">${tplHtml}</div><div style="font-size:10.5px;color:var(--ink-2);">seed: <code style="color:#a78bfa;">${escHtml(data.used_seed)}</code> · 开槽 ${data.active_slot_count || 0}/${data.max_slots || 0} · 物理坐标 ${(data.orthogonal_coords || []).length}/${data.max_coords || 0}</div><div style="margin-top:4px;">${tags}</div>${coords}${lockedNote}`;
    }
    catch (e) {
        out.style.display = "block";
        out.innerText = "预览失败: " + errorMessage(e);
    }
}
// ============================================================================
// Persistent Local Config Sync (ouranix_config.json) + 3D Audit Red-Box Highlighter
// ============================================================================
async function saveUserConfigPatch(patch) {
    if (_hydratingUserConfig)
        return;
    try {
        await fetch("/api/config", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify(patch),
        });
    }
    catch (_) { }
}
async function loadUserConfig() {
    _hydratingUserConfig = true;
    try {
        const res = await fetch("/api/config");
        if (res.ok) {
            const data = await res.json();
            if (data && data.ok) {
                if (data.prompt_perturbation) {
                    syncPerturbUi(data.prompt_perturbation);
                }
                if (data.time_of_day !== undefined && data.time_of_day !== null) {
                    const presetMap = {
                        dawn: 6.2,
                        morning: 9.0,
                        noon: 12.0,
                        afternoon: 15.2,
                        sunset: 17.8,
                        night: 22.0,
                    };
                    const rawT = String(data.time_of_day).trim().toLowerCase();
                    const parsedT = Object.hasOwn(presetMap, rawT)
                        ? presetMap[rawT]
                        : parseFloat(rawT);
                    if (Number.isFinite(parsedT)) {
                        timeSlider.value = String(Math.max(0, Math.min(24, parsedT)));
                        applyTimeOfDay(timeSlider.value);
                    }
                }
                if (data.render_quality === "vanilla" && !vanillaMode) {
                    toggleVanillaMode(true);
                }
                else if (data.render_quality === "cinematic" && vanillaMode) {
                    toggleVanillaMode(false);
                }
            }
        }
    }
    catch (_) {
    }
    finally {
        _hydratingUserConfig = false;
    }
}
function toggleAuditDock(force) {
    auditOpen = typeof force === "boolean" ? force : !auditOpen;
    if (auditOpen)
        closeAllStudioPanels("audit");
    optionalElement("auditDock", "aside")?.classList.toggle("open", auditOpen);
    optionalElement("btnAudit", "button")?.classList.toggle("active", auditOpen);
}
function clearAuditMarkers() {
    clearOverlay(auditGroup);
    const badge = optionalElement("auditBadge", "span");
    if (badge) {
        badge.style.display = "none";
        badge.innerText = "0";
    }
    const list = optionalElement("auditMarkerList", "div");
    if (list)
        list.innerHTML = "";
}
function renderAuditMarkers3D(markers) {
    clearAuditMarkers();
    const listEl = optionalElement("auditMarkerList", "div");
    const badge = optionalElement("auditBadge", "span");
    if (!Array.isArray(markers) || markers.length === 0) {
        if (badge) {
            badge.style.display = "none";
            badge.innerText = "0";
        }
        return;
    }
    if (badge) {
        badge.style.display = "inline-block";
        badge.innerText = String(markers.length);
        badge.classList.toggle("green", false);
    }
    const itemsHtml = [];
    markers.slice(0, 120).forEach((m, idx) => {
        const pos = Array.isArray(m.pos) ? m.pos : [m.x || 0, m.y || 0, m.z || 0];
        const sz = Array.isArray(m.size) ? m.size : [1, 1, 1];
        const x = Number(pos[0]) || 0;
        const y = Number(pos[1]) || 0;
        const z = Number(pos[2]) || 0;
        const sx = Math.max(1, Number(sz[0]) || 1);
        const sy = Math.max(1, Number(sz[1]) || 1);
        const szz = Math.max(1, Number(sz[2]) || 1);
        const cx = x + sx * 0.5;
        const cy = y + sy * 0.5;
        const cz = z + szz * 0.5;
        const isErr = m.severity === "error";
        const colorHex = isErr ? 0xff3b3b : 0xfbbf24;
        const boxGeo = new THREE.BoxGeometry(sx + 0.08, sy + 0.08, szz + 0.08);
        const fillMat = new THREE.MeshBasicMaterial({
            color: colorHex,
            transparent: true,
            opacity: isErr ? 0.3 : 0.2,
            depthTest: false,
        });
        const fillMesh = new THREE.Mesh(boxGeo, fillMat);
        fillMesh.position.set(cx, cy, cz);
        fillMesh.renderOrder = 950;
        auditGroup.add(fillMesh);
        const edges = new THREE.EdgesGeometry(boxGeo);
        const lineMat = new THREE.LineBasicMaterial({
            color: isErr ? 0xff7070 : 0xfde047,
            depthTest: false,
        });
        const wire = new THREE.LineSegments(edges, lineMat);
        wire.position.copy(fillMesh.position);
        wire.renderOrder = 951;
        auditGroup.add(wire);
        const pillCol = isErr ? "#fca5a5" : "#fde047";
        const pillBg = isErr ? "rgba(239,68,68,0.16)" : "rgba(251,191,36,0.14)";
        const hintTitle = m.fix_hint ? ` title="${escHtml(m.fix_hint)}"` : "";
        const fixBtn = m.auto_fixable && m.code
            ? `<button class="mini-btn" style="padding:3px 7px;font-size:10.5px;color:#34d399;border-color:rgba(52,211,153,0.55);flex-shrink:0;" data-click="runCraftAutoFix" data-click-args="${escAttrJson([m.code])}">修复此项</button>`
            : "";
        itemsHtml.push(`<div style="display:flex;align-items:center;gap:4px;">` +
            `<button class="mini-btn"${hintTitle} style="flex:1;min-width:0;text-align:left;padding:6px 8px;display:flex;justify-content:space-between;align-items:center;gap:6px;background:${pillBg};border-color:${isErr ? "rgba(248,113,113,0.38)" : "rgba(251,191,36,0.34)"};" data-click="focusAuditMarker" data-click-args="${escAttrJson([
                cx,
                cy,
                cz,
                Math.max(sx, sy, szz),
            ])}">` +
            `<span style="font-size:11px;color:#e2e8f0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">#${idx + 1} ${escHtml(m.label || m.kind || "缺陷")}</span>` +
            `<code style="font-size:10.5px;color:${pillCol};flex-shrink:0;">[${x},${y},${z}]</code></button>${fixBtn}</div>`);
    });
    if (listEl)
        listEl.innerHTML = itemsHtml.join("");
}
function focusAuditMarker(cx, cy, cz, span = 1) {
    const tx = Number(cx);
    const ty = Number(cy);
    const tz = Number(cz);
    const dist = Math.max(8, Number(span || 1) * 1.35 + 5);
    controls.target.set(tx, ty, tz);
    camera.position.set(tx + dist, ty + dist * 0.75, tz + dist);
    controls.update();
    showToast(`已定位至缺陷坐标 [${Math.floor(tx)}, ${Math.floor(ty)}, ${Math.floor(tz)}]`, 1800);
}
async function runAuditCheck(mode, autoSeal = false) {
    const sumEl = optionalElement("auditSummary", "div");
    if (sumEl)
        sumEl.innerHTML = `<span style="color:#7dd3fc;">正在运行 ${escHtml(mode)}${autoSeal ? " + 自动补封" : ""}...</span>`;
    try {
        const res = await fetch("/api/audit/run", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({
                world_id: viewingWorldId,
                mode,
                auto_seal: autoSeal,
            }),
        });
        const data = await res.json();
        if (!res.ok || !data.ok) {
            if (sumEl)
                sumEl.innerText = "体检失败: " + (data.error || res.status);
            return;
        }
        const markers = data.markers || [];
        renderAuditMarkers3D(markers);
        const sealRes = data.auto_seal_result;
        const sealedCount = sealRes
            ? (sealRes.roof_leaks_sealed ?? 0) + (sealRes.seam_leaks_sealed ?? 0) ||
                (sealRes.sealed_blocks ?? sealRes.placed_blocks ?? 0)
            : 0;
        const sealInfo = sealRes
            ? `<div style="margin-top:4px;color:#34d399;">已自动补封屋顶/墙缝（修复 ${sealedCount} 格，视口已刷新）</div>`
            : "";
        let craftHeader = "";
        if (mode === "audit_craft" && data.report) {
            const r = data.report;
            const vCol = r.verdict === "PASS"
                ? "#34d399"
                : r.verdict === "FIXABLE"
                    ? "#fbbf24"
                    : "#fca5a5";
            const blkN = (r.blocking_defects || []).length;
            const advN = (r.advisories || []).length;
            const budgetTxt = (r.defect_budget && r.defect_budget.summary) ||
                `结构：${blkN} 项阻断 / ${advN} 项建议`;
            const budgetItems = r.defect_budget && Array.isArray(r.defect_budget.items)
                ? r.defect_budget.items.slice(0, 4)
                : [];
            const itemLines = budgetItems.length
                ? `<div style="font-size:10.5px;color:var(--ink-2);margin-top:2px;">${budgetItems
                    .map((it) => `· ${escHtml(it.label || it.code || "")}`)
                    .join("<br/>")}</div>`
                : "";
            craftHeader = `<div style="margin-bottom:4px;"><strong style="color:${vCol};">${escHtml(budgetTxt)} (${escHtml(r.verdict || "")})</strong>${itemLines}</div>`;
        }
        const verdict = markers.length === 0
            ? `<strong style="color:#34d399;">${uiIcon("check")} ${escHtml(mode)} 体检通过（0 处缺陷）</strong>`
            : `<strong style="color:#fca5a5;">${uiIcon("warn")} ${escHtml(mode)} 检出 ${markers.length} 处缺陷</strong>（点击条目定位，可修复项可直接点右侧按钮修复）`;
        if (sumEl)
            sumEl.innerHTML = `${craftHeader}${verdict}${sealInfo}`;
        showToast(markers.length === 0
            ? `${mode} 通过！`
            : `检出 ${markers.length} 处问题并已在 3D 视口红框标记`, 2400);
    }
    catch (e) {
        if (sumEl)
            sumEl.innerText = "体检请求异常: " + errorMessage(e);
    }
}
async function runCraftAutoFix(defectCode = "ALL") {
    const sumEl = optionalElement("auditSummary", "div");
    const label = defectCode && defectCode !== "ALL" ? defectCode : "全部可自动修复项";
    if (sumEl)
        sumEl.innerHTML = `<span style="color:#34d399;">正在执行智能修复（${escHtml(label)}）...</span>`;
    try {
        const res = await fetch("/api/audit/fix", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({
                world_id: viewingWorldId,
                defect_code: defectCode || "ALL",
            }),
        });
        const data = await res.json();
        if (!res.ok || !data.ok) {
            if (sumEl)
                sumEl.innerText = "智能修复失败: " + (data.error || res.status);
            return;
        }
        const before = data.before || {};
        const after = data.after || {};
        const acts = Array.isArray(data.actions_applied)
            ? data.actions_applied
            : [];
        const actLines = acts.length
            ? acts
                .map((a) => `<div style="font-size:10.5px;color:#a7f3d0;margin-top:2px;">• ${escHtml(a.summary || a.defect_code)}</div>`)
                .join("")
            : '<div style="font-size:10.5px;color:var(--ink-2);margin-top:2px;">当前世界没有命中可自动修复的结构缺陷。</div>';
        if (sumEl) {
            sumEl.innerHTML =
                `<strong style="color:#34d399;">${uiIcon("check")} 智能修复完成：${escHtml(before.verdict || "")} → ${escHtml(after.verdict || "")}（阻断 ${Number(before.blocking_defects || 0)} → ${Number(after.blocking_defects || 0)}）</strong>` +
                    `<div style="font-size:11px;color:#e2e8f0;margin-top:2px;">修改 ${Number(data.total_voxels_changed || 0)} 格 · 建议 ${Number(before.advisory_defects || 0)} → ${Number(after.advisory_defects || 0)}（支持 Ctrl+Z 撤销）</div>` +
                    actLines;
        }
        if (Number(data.total_voxels_changed || 0) > 0)
            refreshWorldAfterMutation();
        partsHistoryCtl.refresh();
        showToast(`智能修复完成：修改 ${Number(data.total_voxels_changed || 0)} 格`, 2600);
        // Re-run craft audit markers so list refreshes to remaining defects
        const remaining = Array.isArray(data.remaining_defects)
            ? data.remaining_defects
            : [];
        if (remaining.length === 0) {
            clearAuditMarkers();
        }
        else {
            await runAuditCheck("audit_craft", false);
        }
    }
    catch (e) {
        if (sumEl)
            sumEl.innerText = "智能修复请求异常: " + errorMessage(e);
    }
}
const { checkClientJarFallback } = initClientJarModal({
    showToast,
    parseJsonSafe,
    reloadAtlasTexture,
});
const partsHistoryCtl = initPartsHistoryPanel({
    THREE,
    scene,
    camera,
    controls,
    sharedUniforms,
    matShadowDepth,
    matOpaque,
    getViewingWorldId: () => viewingWorldId,
    showToast,
    parseJsonSafe,
    applyClipUniforms,
    closeAllStudioPanels,
    refreshWorldAfterMutation,
    onSelectWorkflow: selectOrRefreshWorkflow,
});
function refreshWorldAfterMutation() {
    clearAllChunks();
    connectWs(viewingWorldId);
}
async function selectOrRefreshWorkflow(worldId) {
    if (worldId && worldId !== viewingWorldId)
        await switchWorkflow(worldId);
    else
        refreshWorldAfterMutation();
}
const wizardActions = {
    toggleArchDock,
    togglePartsDock: partsHistoryCtl.togglePartsDock,
    toggleClipDock,
    toggleAuditDock,
    openPlanModal,
    toggleLibCard,
    toggleVanillaMode,
    toggleImportCard,
    togglePinMode,
    toggleVariantDock,
    toggleModCard,
    toggleMeasureMode,
    toggleBrushMode,
    openStudioModal,
};
initTaskWizard({
    showToast,
    getViewingWorldId: () => viewingWorldId,
    openStudioAction: (action) => {
        if (Object.hasOwn(wizardActions, action))
            wizardActions[action]();
    },
    onWizardGenerated: async (worldId) => {
        await selectOrRefreshWorkflow(worldId);
        await partsHistoryCtl.refresh();
    },
});
function applyDeTagPreset(el) {
    const inp = optionalElement("deTag", "input");
    if (inp && el)
        inp.value = el.value;
    applySelectedDeUpdate();
}
function syncStudioTodHint(el) {
    const hint = optionalElement("studioTodHint", "em");
    if (hint && el && el.options && el.options[el.selectedIndex]) {
        hint.innerText = el.options[el.selectedIndex].text.split(" ")[1] || "";
    }
}
function openBrushSelectTab() {
    toggleBrushMode(true);
    setBrushPanelTab("select");
}
function selectBrushBlockWithToast(block) {
    selectBrushBlock(block);
    showToast(`已选方块: ${block}`, 1500);
}
function toggleToolRail() {
    const tools = requiredElement("studioRailTools", "div");
    const button = requiredElement("btnToggleRail", "button");
    const expand = tools.hidden;
    if (!expand && tools.contains(document.activeElement))
        button.focus();
    tools.inert = !expand;
    tools.hidden = !expand;
    document.body.classList.toggle("rail-collapsed", !expand);
    button.setAttribute("aria-expanded", String(expand));
    button.title = expand ? "收起工具栏" : "展开工具栏";
    button.setAttribute("aria-label", button.title);
}
function toggleMoreRailTools() {
    const group = requiredElement("railMoreTools", "div");
    const button = requiredElement("btnMoreTools", "button");
    const expand = group.hidden;
    if (!expand && group.contains(document.activeElement))
        button.focus();
    group.inert = !expand;
    group.hidden = !expand;
    button.setAttribute("aria-expanded", String(expand));
}
// A wrapped toolbar or a change in text zoom changes the space available to every dock.
const topbar = document.querySelector(".topbar");
if (topbar) {
    const sizeWorkspace = () => {
        document.body.style.setProperty("--tools-top", `${Math.ceil(topbar.getBoundingClientRect().bottom) + 10}px`);
    };
    sizeWorkspace();
    new ResizeObserver(sizeWorkspace).observe(topbar);
}
// Escape takes the same path as the close button (including EULA download and export guards).
for (const dialog of document.querySelectorAll("dialog.studio-backdrop")) {
    dialog.addEventListener("close", () => {
        const toast = dialog.querySelector("#toast");
        if (toast)
            toastHost().append(toast);
    });
    dialog.addEventListener("cancel", (event) => {
        event.preventDefault();
        dialog.querySelector("[data-dismiss-dialog]")?.click();
    });
}
// Declarative arguments come from HTML/JSON, not typed callers. Narrow them at registration.
function argument(accepts, run) {
    return (value) => {
        if (accepts(value))
            return run(value);
    };
}
const isText = (v) => typeof v === "string";
const isNumber = (v) => typeof v === "number" && Number.isFinite(v);
const isFlag = (v) => v === undefined || typeof v === "boolean";
const isOptionalText = (v) => v === undefined || isText(v);
const isInput = (v) => v instanceof HTMLInputElement;
const isSelect = (v) => v instanceof HTMLSelectElement;
const isFiles = (v) => v instanceof FileList;
const isFile = (v) => v instanceof File;
const isEvent = (v) => v instanceof Event;
const isMouse = (v) => v instanceof MouseEvent;
const isBox = (v) => Array.isArray(v) && v.length === 6 && v.every(isNumber);
function textAndFlag(run) {
    return (text, flag) => {
        if (isText(text) && isFlag(flag))
            return run(text, flag);
    };
}
window.OuranixUI?.registerActions({
    toggleMoreRailTools,
    toggleToolRail,
    activateResourcePack: argument(isText, activateResourcePack),
    addStudioKeyframe,
    adoptCompareSide: argument(isText, adoptCompareSide),
    adoptDecisionOption: argument(isText, adoptDecisionOption),
    adoptPreviewedDecision,
    applyClipUniforms,
    applyDeTagPreset: argument(isInput, applyDeTagPreset),
    applyDesignVariant: textAndFlag(applyDesignVariant),
    applyHeightmapImport,
    applyPlanSketch,
    applySelectedDeUpdate,
    cancelActiveDecision,
    clearAllPins,
    clearAuditMarkers,
    clearBrushMask,
    clearBrushSelection,
    clearLoftPoints,
    clearMeasureRuler,
    clearPinSelectionBox,
    clearStudioBgm,
    clearStudioKeyframes,
    closeAllStudioPanels: argument(isOptionalText, closeAllStudioPanels),
    closeBomModal,
    closeDatapackModal,
    closePlanModal,
    closeStudioModal,
    commitDesignVariant: argument(isText, commitDesignVariant),
    compareDecisionOption: argument(isText, compareDecisionOption),
    copyClientConfig: argument(isText, copyClientConfig),
    copyDeMcfOut,
    copyLibAssetId: argument(isText, copyLibAssetId),
    copyMcpUrl: argument(isText, copyMcpUrl),
    copyPickedCoords,
    copySolvedGradientNames,
    createWorkflow,
    cycleActiveDebugProp: argument(isFlag, cycleActiveDebugProp),
    cycleSpecificDebugProp: textAndFlag(cycleSpecificDebugProp),
    deleteDesignVariant: argument(isText, deleteDesignVariant),
    deleteLibAssetUi: argument(isText, deleteLibAssetUi),
    deletePin: argument(isText, deletePin),
    deleteResourcePack: argument(isText, deleteResourcePack),
    deleteSelectedDe,
    deleteWorkflow: argument(isText, deleteWorkflow),
    downloadBom: argument(isText, downloadBom),
    exitLibPlacement,
    closeExportConfirmModal,
    confirmPendingExport,
    exportBlueprintHtml,
    exportCutawayPlanPng,
    exportDisplayOrnamentJson,
    exportGlbModel,
    exportLibraryPackUi,
    exportSchematicFormat: (fmt, bounds) => {
        if (isText(fmt) && (bounds == null || isBox(bounds)))
            return exportSchematicFormat(fmt, bounds);
    },
    exportSelectedBox: argument(isText, exportSelectedBox),
    exportShowcaseCardPng,
    exportShowcaseHtml,
    exportStudioCameraPath,
    exportWorld,
    fillImportFromPin,
    fillInteriorBoundsFromSelection,
    fillInteriorBoundsFromWorld,
    focusActiveDecisionBounds,
    focusAuditMarker: (x, y, z, span) => {
        if (isNumber(x) &&
            isNumber(y) &&
            isNumber(z) &&
            (span === undefined || isNumber(span)))
            focusAuditMarker(x, y, z, span);
    },
    generateCreativeMcFunction,
    importDisplayOrnamentJson: argument(isEvent, importDisplayOrnamentJson),
    importLibFilesUi: argument(isFiles, importLibFilesUi),
    importLibFromLocalPath,
    importModJarFiles: argument(isFiles, importModJarFiles),
    loadModFromLocalPath,
    loadSolvedGradientToBrush,
    lockDebugStateToBrush,
    minimizeDecisionTray,
    mirrorSelectedDe: argument(isText, mirrorSelectedDe),
    nudgeDePos: (axis, delta) => {
        if ((axis === 0 || axis === 1 || axis === 2) && isNumber(delta))
            nudgeDePos(axis, delta);
    },
    onClipSliderInput,
    onHeightmapFilePicked: argument(isInput, onHeightmapFilePicked),
    onImportFilePicked: argument(isFile, onImportFilePicked),
    onMapartFilePicked: argument(isFile, onMapartFilePicked),
    onMcVersionChanged: argument(isText, onMcVersionChanged),
    onPerturbSliderInput: argument(isFlag, onPerturbSliderInput),
    onPerturbToggleChange,
    onStudioQualityChanged: argument(isText, onStudioQualityChanged),
    openBomModal,
    openBrushSelectTab,
    openDatapackModal,
    openPlanModal,
    openSaveAssetFromSelection,
    openStudioModal,
    planClearCanvas,
    planFillDemo,
    planUndoStroke,
    previewDecisionOption: argument(isText, previewDecisionOption),
    previewPerturbPrompt,
    previewStudioKeyframe: argument(isNumber, previewStudioKeyframe),
    refreshImportGhost,
    refreshLibraryPanel,
    refreshMinimap,
    refreshVariantSplitCompare,
    removeModById: argument(isText, removeModById),
    removeStudioKeyframe: argument(isNumber, removeStudioKeyframe),
    renderBomTable,
    resetClipPlane,
    resetSymOrigin,
    restoreDecisionTray,
    runArchBuild: argument(isText, runArchBuild),
    runAuditCheck: textAndFlag(runAuditCheck),
    runCraftAutoFix: argument(isOptionalText, runCraftAutoFix),
    runExportDatapack,
    runMapartBuild,
    runPaintGradientRegion,
    runPathLoft,
    runSchematicImport,
    runSelectionTransform: argument(isText, runSelectionTransform),
    saveCurrentVariant,
    saveCurrentWorkflow,
    savePickedPin,
    saveWorkflow: (id) => {
        if (id == null || isText(id))
            return saveWorkflow(id ?? null);
    },
    scheduleLibrarySearch,
    scheduleMapartPreview,
    scheduleModBlockSearch,
    searchBrushBlocks: argument(isText, searchBrushBlocks),
    searchModBlocksUi,
    selectBrushBlock: argument(isText, selectBrushBlock),
    selectBrushBlockWithToast: argument(isText, selectBrushBlockWithToast),
    selectDebugProp: argument(isText, selectDebugProp),
    selectDisplayEntity: argument(isText, selectDisplayEntity),
    setAoYaw: argument(isNumber, setAoYaw),
    setArchTab: argument(isText, setArchTab),
    setBrushPanelTab: argument(isText, setBrushPanelTab),
    setBrushTool: argument(isText, setBrushTool),
    setPerturbPreset: (enabled, pct) => {
        if (typeof enabled === "boolean" && isNumber(pct))
            setPerturbPreset(enabled, pct);
    },
    setPlanTab: argument(isText, setPlanTab),
    setPlanZone: argument(isNumber, setPlanZone),
    setStudioMode: argument(isText, setStudioMode),
    snapDeAngle: argument(isNumber, snapDeAngle),
    solveCielabGradient,
    spawnDisplayAtFocus,
    startArchCenterPick,
    startBrushSelPick: (which) => {
        if (which === "A" || which === "B")
            startBrushSelPick(which);
    },
    startGradEyedropper: argument(isNumber, startGradEyedropper),
    startLibPlacement: argument(isText, startLibPlacement),
    startPickSymOrigin,
    startStudioRender,
    startVariantSplitCompare: (left, right) => {
        if (isOptionalText(left) && isOptionalText(right))
            return startVariantSplitCompare(left, right);
    },
    stepClipY: argument(isNumber, stepClipY),
    stopVariantSplitCompare,
    submitSaveAssetToLibrary,
    syncStudioTodHint: argument(isSelect, syncStudioTodHint),
    teleportFromMinimap: argument(isMouse, teleportFromMinimap),
    toggleArchDock: argument(isFlag, toggleArchDock),
    toggleAuditDock: argument(isFlag, toggleAuditDock),
    toggleBrushMode: argument(isFlag, toggleBrushMode),
    toggleClipDock: argument(isFlag, toggleClipDock),
    toggleDePlaceMode,
    toggleDisplayDock: argument(isFlag, toggleDisplayDock),
    toggleDrawer,
    toggleExportMenu: (event) => {
        if (event === undefined || isEvent(event))
            toggleExportMenu(event);
    },
    toggleImportCard: argument(isFlag, toggleImportCard),
    toggleLibCard: argument(isFlag, toggleLibCard),
    toggleLibSaveBox: argument(isFlag, toggleLibSaveBox),
    toggleLoftPointPicking: argument(isFlag, toggleLoftPointPicking),
    toggleMapartCard: argument(isFlag, toggleMapartCard),
    toggleMeasureMode: argument(isFlag, toggleMeasureMode),
    toggleMinimap: argument(isFlag, toggleMinimap),
    toggleModCard: argument(isFlag, toggleModCard),
    togglePerturbDock: argument(isFlag, togglePerturbDock),
    togglePinBoxCorner,
    togglePinMode: argument(isFlag, togglePinMode),
    toggleRpCard: argument(isFlag, toggleRpCard),
    toggleShadows,
    toggleVanillaMode: argument(isFlag, toggleVanillaMode),
    toggleVariantDock: argument(isFlag, toggleVariantDock),
    triggerRedo,
    triggerUndo,
    undoLoftPoint,
    updateBrushMaskSummary,
    updateLoftPreview3D,
    updateStudioDurLbl,
    updateStudioElevLbl,
    updateStudioOpticsLbl,
    updateStudioWeatherLbl,
    updateSymmetryGuide,
    uploadResourcePackFiles: argument(isFiles, uploadResourcePackFiles),
    uploadResourcePackLocal,
    uploadStudioBgm: argument(isInput, uploadStudioBgm),
});
loadPerturbConfig();
loadUserConfig();
checkClientJarFallback(true);
initDecisionDeepLink();
animate();
