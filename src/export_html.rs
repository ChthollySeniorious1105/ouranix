use crate::export_glb::build_glb_bytes;
use crate::world::World;
use base64::Engine;
use flate2::Compression;
use flate2::write::GzEncoder;
use serde::Serialize;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize)]
pub struct HtmlShowcaseExportResult {
    pub path: String,
    pub filename: String,
    pub vertices: usize,
    pub triangles: usize,
    pub blocks: usize,
    pub glb_raw_bytes: usize,
    pub glb_gzip_bytes: usize,
    pub file_size_bytes: u64,
    pub elapsed_ms: u64,
}

fn sanitize_stem(raw: &str) -> String {
    crate::io_guard::sanitize_safe_stem(raw, "Ouranix_Showcase")
}

fn esc_html(s: &str) -> String {
    crate::io_guard::escape_html_strict(s)
}

/// Export a 100% offline, zero-CDN, double-click-ready Single-File Interactive 3D Showcase `.html`!
/// Embeds gzip-compressed glTF 2.0 `.glb` + pure WebGL2 interactive PBR/Day-Night/ACES viewer with
/// subtle `Built with Ouranix Pro` branding pill — opens instantaneously via `file:///` on Windows/macOS/Mobile!
pub fn export_showcase_html(
    world: &World,
    exports_dir: &Path,
    name: &str,
    bounds: Option<[i32; 6]>,
    atlas_png_override: Option<&[u8]>,
) -> Result<HtmlShowcaseExportResult, String> {
    let t0 = Instant::now();
    fs::create_dir_all(exports_dir).map_err(|e| format!("创建导出目录失败: {}", e))?;

    let (glb_bytes, meta) = build_glb_bytes(world, name, bounds, true, atlas_png_override)?;
    let mut gz = GzEncoder::new(Vec::new(), Compression::best());
    gz.write_all(&glb_bytes)
        .map_err(|e| format!("gzip 压缩 GLB 失败: {}", e))?;
    let gz_bytes = gz
        .finish()
        .map_err(|e| format!("完成 gzip 压缩失败: {}", e))?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&gz_bytes);

    let title_clean = esc_html(if name.trim().is_empty() {
        &world.name
    } else {
        name.trim()
    });
    let mc_ver = world.mc_version.as_str();
    let html = build_showcase_template(&title_clean, mc_ver, meta.blocks, meta.triangles, &b64);

    let stem = sanitize_stem(name);
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let filename = format!("{}_3DShowcase_{}.html", stem, ts);
    let out_path = exports_dir.join(&filename);
    crate::projects::write_file_atomic(&out_path, html.as_bytes(), false)
        .map_err(|e| format!("原子写入交互式 3D 展厅 HTML 失败: {}", e))?;

    Ok(HtmlShowcaseExportResult {
        path: out_path.to_string_lossy().to_string(),
        filename,
        vertices: meta.vertices,
        triangles: meta.triangles,
        blocks: meta.blocks,
        glb_raw_bytes: glb_bytes.len(),
        glb_gzip_bytes: gz_bytes.len(),
        file_size_bytes: html.len() as u64,
        elapsed_ms: t0.elapsed().as_millis() as u64,
    })
}

fn build_showcase_template(
    title: &str,
    mc_ver: &str,
    blocks: usize,
    triangles: usize,
    glb_gz_b64: &str,
) -> String {
    format!(
        r##"<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="UTF-8" />
<meta name="viewport" content="width=device-width,initial-scale=1,maximum-scale=1,user-scalable=no" />
<title>{title} — 3D Interactive Showcase · Built with Ouranix Pro</title>
<style>
  *{{box-sizing:border-box;margin:0;padding:0}}
  html,body{{width:100%;height:100%;overflow:hidden;background:#090d16;font-family:-apple-system,BlinkMacSystemFont,"Segoe UI","Microsoft YaHei",sans-serif;color:#eef2ff;user-select:none}}
  canvas{{display:block;width:100vw;height:100vh;cursor:grab;touch-action:none}}
  canvas:active{{cursor:grabbing}}
  .hud-top{{position:fixed;top:16px;left:18px;display:flex;flex-direction:column;gap:4px;padding:11px 16px;border-radius:14px;background:rgba(10,14,24,0.68);backdrop-filter:blur(14px);border:1px solid rgba(255,255,255,0.12);box-shadow:0 12px 36px rgba(0,0,0,0.42);pointer-events:none}}
  .hud-top h1{{font-size:15px;font-weight:700;letter-spacing:.02em;color:#f8fafc}}
  .hud-top p{{font-size:11px;font-family:ui-monospace,Consolas,monospace;color:#94a3b8}}
  .hud-bar{{position:fixed;left:50%;bottom:20px;transform:translateX(-50%);display:flex;align-items:center;gap:6px;padding:6px 9px;border-radius:999px;background:rgba(10,14,24,0.74);backdrop-filter:blur(16px);border:1px solid rgba(255,255,255,0.14);box-shadow:0 16px 40px rgba(0,0,0,0.48)}}
  .pill{{border:1px solid rgba(255,255,255,0.10);background:rgba(255,255,255,0.05);color:#cbd5e1;padding:6px 12px;border-radius:999px;font-size:12px;cursor:pointer;transition:all .14s;white-space:nowrap}}
  .pill:hover{{background:rgba(255,255,255,0.14);color:#fff}}
  .pill.active{{background:linear-gradient(135deg,rgba(245,158,11,0.34),rgba(139,92,246,0.34));border-color:rgba(251,191,36,0.68);color:#fef3c7;font-weight:600}}
  .sep{{width:1px;height:18px;background:rgba(255,255,255,0.14);margin:0 2px}}
  .brand-pill{{position:fixed;right:18px;bottom:20px;display:flex;align-items:center;gap:7px;padding:7px 13px;border-radius:999px;background:rgba(10,14,24,0.72);backdrop-filter:blur(14px);border:1px solid rgba(165,185,255,0.28);font-family:ui-monospace,Consolas,monospace;font-size:11px;color:#e2e8f0;letter-spacing:.03em;box-shadow:0 10px 28px rgba(0,0,0,0.38)}}
  .brand-gem{{width:9px;height:9px;transform:rotate(45deg);background:linear-gradient(135deg,#fde68a,#818cf8);box-shadow:0 0 10px rgba(251,191,36,0.75)}}
  .brand-pill b{{color:#fde68a}}
  .loading{{position:fixed;inset:0;display:flex;align-items:center;justify-content:center;background:#090d16;font-size:13px;color:#94a3b8;z-index:20;transition:opacity .35s}}
  .hint{{position:fixed;left:18px;bottom:20px;font-size:11px;color:rgba(203,213,225,0.68);background:rgba(10,14,24,0.48);padding:5px 10px;border-radius:999px;pointer-events:none}}
  @media (max-width:720px){{.hint{{display:none}}.brand-pill{{bottom:72px;right:12px}}.hud-bar{{max-width:96vw;overflow-x:auto}}}}
</style>
</head>
<body>
<div class="loading" id="loader">正在解码离线 3D 展厅模型...</div>
<canvas id="gl"></canvas>
<div class="hud-top">
  <h1>{title}</h1>
  <p>{blocks} BLOCKS · {triangles} TRIS · MC {mc_ver} · 100% OFFLINE 3D</p>
</div>
<div class="hint">左键拖拽旋转 · 右键平移 · 滚轮缩放</div>
<div class="hud-bar">
  <button class="pill" data-tod="day" onclick="setTod('day')">☀ 正午</button>
  <button class="pill active" data-tod="sunset" onclick="setTod('sunset')">🌇 日落</button>
  <button class="pill" data-tod="twilight" onclick="setTod('twilight')">🌆 暮光</button>
  <button class="pill" data-tod="night" onclick="setTod('night')">🌙 夜景</button>
  <span class="sep"></span>
  <button class="pill active" id="btnSpin" onclick="toggleSpin()">🔄 巡航</button>
  <button class="pill" onclick="resetCam()">🎯 复位</button>
</div>
<div class="brand-pill"><span class="brand-gem"></span><span>Built with <b>Ouranix Pro</b></span></div>
<script id="ouranix-glb-gz" type="text/plain">{glb_gz_b64}</script>
<script>
(async function(){{
  const canvas = document.getElementById('gl');
  const gl = canvas.getContext('webgl2', {{antialias:true, alpha:false, powerPreference:'high-performance'}});
  if(!gl){{ document.getElementById('loader').innerText='当前浏览器不支持 WebGL2'; return; }}

  // Decode embedded gzip-compressed GLB completely offline (zero CDN, file:/// safe!)
  const b64 = document.getElementById('ouranix-glb-gz').textContent.trim();
  const binStr = atob(b64);
  const gzBytes = new Uint8Array(binStr.length);
  for(let i=0;i<binStr.length;i++) gzBytes[i]=binStr.charCodeAt(i);
  const ds = new DecompressionStream('gzip');
  const glbBuf = await new Response(new Blob([gzBytes]).stream().pipeThrough(ds)).arrayBuffer();
  const dv = new DataView(glbBuf);
  if(dv.getUint32(0,true)!==0x46546C67) throw new Error('Invalid GLB');
  const jsonLen = dv.getUint32(12,true);
  const gltf = JSON.parse(new TextDecoder().decode(new Uint8Array(glbBuf,20,jsonLen)));
  const binStart = 20 + jsonLen + 8;

  // Load embedded crisp pixel-art atlas PNG
  const imgBv = gltf.bufferViews[gltf.images[0].bufferView];
  const imgBlob = new Blob([new Uint8Array(glbBuf, binStart + (imgBv.byteOffset||0), imgBv.byteLength)], {{type:'image/png'}});
  const imgBmp = await createImageBitmap(imgBlob);
  const tex = gl.createTexture();
  gl.bindTexture(gl.TEXTURE_2D, tex);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, imgBmp);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);

  function compile(type, src){{
    const s=gl.createShader(type); gl.shaderSource(s,src); gl.compileShader(s);
    if(!gl.getShaderParameter(s,gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s));
    return s;
  }}
  const prog = gl.createProgram();
  gl.attachShader(prog, compile(gl.VERTEX_SHADER, `#version 300 es
    layout(location=0) in vec3 aPos;
    layout(location=1) in vec3 aNrm;
    layout(location=2) in vec2 aUv;
    layout(location=3) in vec4 aCol;
    uniform mat4 uProj, uView;
    out vec3 vPos, vNrm;
    out vec2 vUv;
    out vec4 vCol;
    void main(){{
      vPos = aPos; vNrm = aNrm; vUv = aUv; vCol = aCol;
      gl_Position = uProj * uView * vec4(aPos, 1.0);
    }}`));
  gl.attachShader(prog, compile(gl.FRAGMENT_SHADER, `#version 300 es
    precision highp float;
    in vec3 vPos, vNrm;
    in vec2 vUv;
    in vec4 vCol;
    uniform sampler2D uAtlas;
    uniform vec3 uSunDir, uSunCol, uSkyTop, uSkyHor, uCamPos;
    uniform float uAmbient, uEmissive, uAlphaCut, uFogDist;
    out vec4 oCol;
    vec3 aces(vec3 x){{ return clamp((x*(2.51*x+0.03))/(x*(2.43*x+0.59)+0.14),0.0,1.0); }}
    void main(){{
      vec4 t = texture(uAtlas, vUv);
      if(uAlphaCut > 0.1 && t.a < 0.45) discard;
      vec3 base = pow(t.rgb * vCol.rgb, vec3(2.2));
      vec3 n = normalize(vNrm);
      float ndl = max(dot(n, normalize(uSunDir)), 0.0);
      vec3 hemi = mix(uSkyHor * 0.48, uSkyTop * 0.72 + uSkyHor * 0.32, n.y * 0.5 + 0.5) * uAmbient;
      vec3 lit = base * (uSunCol * ndl + hemi);
      if(uEmissive > 0.5) lit = base * 2.4 + vec3(0.35, 0.24, 0.08);
      float dist = length(uCamPos - vPos);
      float fog = clamp((dist - uFogDist * 0.55) / max(uFogDist * 0.85, 1.0), 0.0, 0.78);
      lit = mix(lit, uSkyHor, fog * fog);
      vec3 mapped = pow(aces(lit * 1.12), vec3(1.0 / 2.2));
      oCol = vec4(mapped, t.a * vCol.a);
    }}`));
  gl.linkProgram(prog);

  // Fullscreen sky gradient background shader
  const skyProg = gl.createProgram();
  gl.attachShader(skyProg, compile(gl.VERTEX_SHADER, `#version 300 es
    out vec2 vUv;
    void main(){{
      vec2 p = vec2((gl_VertexID & 1) * 4 - 1, (gl_VertexID & 2) * 2 - 1);
      vUv = p * 0.5 + 0.5;
      gl_Position = vec4(p, 0.9999, 1.0);
    }}`));
  gl.attachShader(skyProg, compile(gl.FRAGMENT_SHADER, `#version 300 es
    precision highp float;
    in vec2 vUv;
    uniform vec3 uSkyTop, uSkyHor;
    out vec4 oCol;
    void main(){{
      float t = pow(clamp(vUv.y, 0.0, 1.0), 0.75);
      vec3 c = pow(clamp(mix(uSkyHor, uSkyTop, t), 0.0, 1.0), vec3(1.0 / 2.2));
      oCol = vec4(c, 1.0);
    }}`));
  gl.linkProgram(skyProg);
  const skyVao = gl.createVertexArray();

  // Build VAO per glTF primitive + compute bounding sphere
  const prims = [];
  let bMin=[1e9,1e9,1e9], bMax=[-1e9,-1e9,-1e9];
  function sliceBv(accIdx){{
    const a = gltf.accessors[accIdx];
    const bv = gltf.bufferViews[a.bufferView];
    return new Uint8Array(glbBuf, binStart + (bv.byteOffset||0) + (a.byteOffset||0), bv.byteLength);
  }}
  for(const p of gltf.meshes[0].primitives){{
    const posAcc = gltf.accessors[p.attributes.POSITION];
    if(posAcc.min) for(let k=0;k<3;k++){{ bMin[k]=Math.min(bMin[k],posAcc.min[k]); bMax[k]=Math.max(bMax[k],posAcc.max[k]); }}
    const vao = gl.createVertexArray(); gl.bindVertexArray(vao);
    const bindAttr = (loc, idx, size, type, norm) => {{
      const buf = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, buf);
      gl.bufferData(gl.ARRAY_BUFFER, sliceBv(idx), gl.STATIC_DRAW);
      gl.enableVertexAttribArray(loc); gl.vertexAttribPointer(loc, size, type, norm, 0, 0);
    }};
    bindAttr(0, p.attributes.POSITION, 3, gl.FLOAT, false);
    bindAttr(1, p.attributes.NORMAL, 3, gl.FLOAT, false);
    bindAttr(2, p.attributes.TEXCOORD_0, 2, gl.FLOAT, false);
    bindAttr(3, p.attributes.COLOR_0, 4, gl.UNSIGNED_BYTE, true);
    const ib = gl.createBuffer(); gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, ib);
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, sliceBv(p.indices), gl.STATIC_DRAW);
    const mat = gltf.materials[p.material] || {{}};
    prims.push({{
      vao, count: gltf.accessors[p.indices].count,
      isBlend: mat.alphaMode === 'BLEND',
      isEmissive: !!mat.emissiveTexture,
      doubleSided: !!mat.doubleSided,
    }});
  }}
  // Render opaque first, emissive second, translucent last!
  prims.sort((a,b)=>(a.isBlend?2:a.isEmissive?1:0)-(b.isBlend?2:b.isEmissive?1:0));

  const cx=(bMin[0]+bMax[0])*0.5, cy=(bMin[1]+bMax[1])*0.45, cz=(bMin[2]+bMax[2])*0.5;
  const radius = Math.max(8, Math.hypot(bMax[0]-bMin[0], bMax[1]-bMin[1], bMax[2]-bMin[2])*0.55);
  let target=[cx,cy,cz], yaw=0.72, pitch=0.42, dist=radius*2.25;
  let tTarget=[...target], tYaw=yaw, tPitch=pitch, tDist=dist;
  let autoSpin=true, tod='sunset';

  const TODS = {{
    day:      {{sun:[0.54,0.74,0.40], sunCol:[1.85,1.76,1.56], top:[0.14,0.36,0.78], hor:[0.62,0.78,0.95], amb:0.95}},
    sunset:   {{sun:[0.78,0.24,0.56], sunCol:[2.35,1.26,0.62], top:[0.12,0.14,0.34], hor:[0.86,0.42,0.24], amb:0.74}},
    twilight: {{sun:[-0.45,0.42,-0.72], sunCol:[0.62,0.72,1.15], top:[0.03,0.05,0.16], hor:[0.14,0.20,0.40], amb:0.52}},
    night:    {{sun:[-0.42,0.55,-0.68], sunCol:[0.26,0.36,0.62], top:[0.01,0.018,0.06], hor:[0.03,0.05,0.12], amb:0.32}},
  }};
  window.setTod = (k) => {{
    tod = k;
    document.querySelectorAll('[data-tod]').forEach(el=>el.classList.toggle('active', el.dataset.tod===k));
  }};
  window.toggleSpin = () => {{
    autoSpin = !autoSpin;
    document.getElementById('btnSpin').classList.toggle('active', autoSpin);
  }};
  window.resetCam = () => {{ tTarget=[cx,cy,cz]; tYaw=0.72; tPitch=0.42; tDist=radius*2.25; }};

  // Smooth mouse + touch orbit/pan/zoom controls
  let drag=0, lx=0, ly=0, pinchD=0;
  canvas.addEventListener('contextmenu', e=>e.preventDefault());
  canvas.addEventListener('pointerdown', e=>{{ drag = e.button===2||e.shiftKey ? 2 : 1; lx=e.clientX; ly=e.clientY; canvas.setPointerCapture(e.pointerId); }});
  canvas.addEventListener('pointerup', ()=>{{ drag=0; }});
  canvas.addEventListener('pointermove', e=>{{
    if(!drag) return;
    const dx=e.clientX-lx, dy=e.clientY-ly; lx=e.clientX; ly=e.clientY;
    if(drag===1){{ tYaw -= dx*0.0065; tPitch = Math.max(-1.42, Math.min(1.48, tPitch + dy*0.0065)); }}
    else {{
      const s = tDist * 0.0014;
      const rx = Math.sin(tYaw), rz = -Math.cos(tYaw);
      tTarget[0] -= (dx*rx)*s; tTarget[2] -= (dx*rz)*s; tTarget[1] += dy*s;
    }}
  }});
  canvas.addEventListener('wheel', e=>{{ e.preventDefault(); tDist = Math.max(radius*0.35, Math.min(radius*8, tDist*(1+e.deltaY*0.001))); }}, {{passive:false}});
  canvas.addEventListener('touchstart', e=>{{ if(e.touches.length===2) pinchD=Math.hypot(e.touches[0].clientX-e.touches[1].clientX, e.touches[0].clientY-e.touches[1].clientY); }}, {{passive:true}});
  canvas.addEventListener('touchmove', e=>{{
    if(e.touches.length===2){{
      const nd=Math.hypot(e.touches[0].clientX-e.touches[1].clientX, e.touches[0].clientY-e.touches[1].clientY);
      if(pinchD>0) tDist=Math.max(radius*0.35, Math.min(radius*8, tDist*(pinchD/nd)));
      pinchD=nd;
    }}
  }}, {{passive:true}});

  function mat4Persp(fov, asp, n, f){{
    const t=1/Math.tan(fov*0.5), nf=1/(n-f);
    return new Float32Array([t/asp,0,0,0, 0,t,0,0, 0,0,(f+n)*nf,-1, 0,0,2*f*n*nf,0]);
  }}
  function mat4Look(e, c){{
    let fx=c[0]-e[0], fy=c[1]-e[1], fz=c[2]-e[2];
    const fl=Math.hypot(fx,fy,fz)||1; fx/=fl; fy/=fl; fz/=fl;
    let rx=-fz, ry=0, rz=fx; const rl=Math.hypot(rx,rz)||1; rx/=rl; rz/=rl;
    const ux=ry*fz-rz*fy, uy=rz*fx-rx*fz, uz=rx*fy-ry*fx;
    return new Float32Array([
      rx,ux,-fx,0, ry,uy,-fy,0, rz,uz,-fz,0,
      -(rx*e[0]+ry*e[1]+rz*e[2]), -(ux*e[0]+uy*e[1]+uz*e[2]), fx*e[0]+fy*e[1]+fz*e[2], 1
    ]);
  }}

  const uProj=gl.getUniformLocation(prog,'uProj'), uView=gl.getUniformLocation(prog,'uView');
  const uSunDir=gl.getUniformLocation(prog,'uSunDir'), uSunCol=gl.getUniformLocation(prog,'uSunCol');
  const uSkyTop=gl.getUniformLocation(prog,'uSkyTop'), uSkyHor=gl.getUniformLocation(prog,'uSkyHor');
  const uCamPos=gl.getUniformLocation(prog,'uCamPos'), uAmbient=gl.getUniformLocation(prog,'uAmbient');
  const uEmissive=gl.getUniformLocation(prog,'uEmissive'), uAlphaCut=gl.getUniformLocation(prog,'uAlphaCut');
  const uFogDist=gl.getUniformLocation(prog,'uFogDist');
  const suTop=gl.getUniformLocation(skyProg,'uSkyTop'), suHor=gl.getUniformLocation(skyProg,'uSkyHor');

  const loader=document.getElementById('loader');
  loader.style.opacity='0'; setTimeout(()=>loader.remove(), 360);

  let lastT = performance.now();
  function frame(now){{
    const dt = Math.min((now-lastT)*0.001, 0.05); lastT=now;
    if(autoSpin && !drag) tYaw += dt * 0.22;
    const k = 1 - Math.exp(-dt * 10);
    yaw += (tYaw-yaw)*k; pitch += (tPitch-pitch)*k; dist += (tDist-dist)*k;
    for(let i=0;i<3;i++) target[i] += (tTarget[i]-target[i])*k;

    const dpr = Math.min(window.devicePixelRatio||1, 2);
    const W = Math.floor(window.innerWidth*dpr), H = Math.floor(window.innerHeight*dpr);
    if(canvas.width!==W || canvas.height!==H){{ canvas.width=W; canvas.height=H; }}
    gl.viewport(0,0,W,H);
    const rig = TODS[tod];

    // Sky pass
    gl.disable(gl.DEPTH_TEST); gl.disable(gl.CULL_FACE); gl.disable(gl.BLEND);
    gl.useProgram(skyProg);
    gl.uniform3fv(suTop, rig.top); gl.uniform3fv(suHor, rig.hor);
    gl.bindVertexArray(skyVao); gl.drawArrays(gl.TRIANGLES, 0, 3);

    // 3D Voxel pass
    gl.enable(gl.DEPTH_TEST); gl.clear(gl.DEPTH_BUFFER_BIT);
    const cam = [
      target[0] + dist * Math.cos(pitch) * Math.cos(yaw),
      target[1] + dist * Math.sin(pitch),
      target[2] + dist * Math.cos(pitch) * Math.sin(yaw),
    ];
    gl.useProgram(prog);
    gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.uniformMatrix4fv(uProj, false, mat4Persp(0.84, W/Math.max(1,H), 0.3, radius*16));
    gl.uniformMatrix4fv(uView, false, mat4Look(cam, target));
    gl.uniform3fv(uSunDir, rig.sun); gl.uniform3fv(uSunCol, rig.sunCol);
    gl.uniform3fv(uSkyTop, rig.top); gl.uniform3fv(uSkyHor, rig.hor);
    gl.uniform3fv(uCamPos, cam); gl.uniform1f(uAmbient, rig.amb);
    gl.uniform1f(uFogDist, radius*9.5);

    for(const p of prims){{
      if(p.doubleSided) gl.disable(gl.CULL_FACE); else gl.enable(gl.CULL_FACE);
      if(p.isBlend){{
        gl.enable(gl.BLEND); gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA); gl.depthMask(false);
        gl.uniform1f(uAlphaCut, 0.0);
      }} else {{
        gl.disable(gl.BLEND); gl.depthMask(true);
        gl.uniform1f(uAlphaCut, 1.0);
      }}
      gl.uniform1f(uEmissive, p.isEmissive ? 1.0 : 0.0);
      gl.bindVertexArray(p.vao);
      gl.drawElements(gl.TRIANGLES, p.count, gl.UNSIGNED_INT, 0);
    }}
    gl.depthMask(true);
    requestAnimationFrame(frame);
  }}
  requestAnimationFrame(frame);
}})();
</script>
</body>
</html>"##
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_single_file_html_showcase_export() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let tmp = std::env::temp_dir().join("ouranix_test_v012_html");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let mut w = World::new(&assets);
        w.name = "SkyPavilion".to_string();
        let sb = w.palette.get_or_insert("stone_bricks");
        let lant = w.palette.get_or_insert("lantern");
        for x in 0..5 {
            for z in 0..5 {
                w.set_id(x, 64, z, sb);
            }
        }
        w.set_id(2, 65, 2, lant);

        let res = export_showcase_html(&w, &tmp, "SkyPavilion", None, None).unwrap();
        assert!(res.triangles > 0 && res.glb_gzip_bytes < res.glb_raw_bytes);
        let html = fs::read_to_string(&res.path).unwrap();
        assert!(html.contains("Built with <b>Ouranix Pro</b>"));
        assert!(html.contains("DecompressionStream('gzip')"));
        assert!(
            !html.contains("cdn.jsdelivr.net"),
            "Showcase HTML must be 100% offline zero-CDN!"
        );

        // Adversarial XSS payload in title MUST be strictly escaped!
        let xss = export_showcase_html(
            &w,
            &tmp,
            "</title><script>alert('xss')</script>",
            None,
            None,
        )
        .unwrap();
        let xhtml = fs::read_to_string(&xss.path).unwrap();
        assert!(
            !xhtml.contains("<script>alert('xss')</script>"),
            "Raw XSS script leaked into showcase HTML!"
        );
        assert!(xhtml.contains("&lt;script&gt;alert(&#39;xss&#39;)&lt;/script&gt;"));

        let _ = fs::remove_dir_all(&tmp);
    }
}
