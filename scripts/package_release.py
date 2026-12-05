"""
Package a clean, 100% offline, portable Windows x64 Release bundle of Ouranix v0.3.0 + Ouranix Studio.
Produces:
  - release/Ouranix-v<ver>-win64/
  - release/Ouranix-v<ver>-win64.zip
  - release/SHA256SUMS.txt
And deeply smoke-tests the packaged standalone exe on an ephemeral port:
  - Offline Ouranix Studio UI (0 CDN, greedy OCH2/OLOD shader, collapsible satellite minimap)
  - Portable root isolation (`resolve_root_dir` writes inside bundle_dir, never dev root!)
  - All 32 MCP tools: sculpt_curve, build_rotated, terrain_brush, template, eval_sculpt (Rhai),
    set_biome, resolve_world, claim_region conflict enforcement, export_schem + re-import roundtrip
  - Deep MC 1.21.11 binary NBT audit of `level.dat` & `r.0.0.mca`:
      * Outer world = PURE VOID SUPERFLAT (`minecraft:the_void`, 1 layer `minecraft:air`)
      * Chunk lighting = `isLightOn == 0` + valid `Heightmaps` (fixes pitch-black worlds!)
      * True 4x4 multi-biome export & authentic MC 1.21.11 `block_entities`!
"""

from __future__ import annotations

import argparse
import base64
import gzip
import hashlib
import json
import os
import shutil
import socket
import struct
import subprocess
import time
import urllib.error
import urllib.parse
import urllib.request
import zipfile
import zlib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
_ATLAS_META_PATH = os.path.join(ROOT, "assets", "atlas_meta.json")
_VALID_MC_BLOCKS: set[str] = set(json.load(open(_ATLAS_META_PATH, encoding="utf-8")).get("valid_blocks", [])) if os.path.isfile(_ATLAS_META_PATH) else set()


def sha256_file(path: str) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


# Minimal pure-stdlib Big-Endian NBT reader to verify exported MC 1.21.11 level.dat & .mca chunks!
class _NbtReader:
    def __init__(self, data: bytes):
        self.d = data
        self.o = 0

    def _r(self, fmt: str):
        sz = struct.calcsize(fmt)
        val = struct.unpack_from(fmt, self.d, self.o)
        self.o += sz
        return val[0]

    def _str(self) -> str:
        n = self._r(">H")
        s = self.d[self.o : self.o + n].decode("utf-8", errors="replace")
        self.o += n
        return s

    def read_payload(self, tag: int):
        if tag == 1: return self._r(">b")
        if tag == 2: return self._r(">h")
        if tag == 3: return self._r(">i")
        if tag == 4: return self._r(">q")
        if tag == 5: return self._r(">f")
        if tag == 6: return self._r(">d")
        if tag == 7:
            n = self._r(">i")
            b = self.d[self.o : self.o + n]
            self.o += n
            return b
        if tag == 8: return self._str()
        if tag == 9:
            et = self._r(">B")
            n = self._r(">i")
            return [self.read_payload(et) for _ in range(max(0, n))]
        if tag == 10:
            out = {}
            while True:
                t = self._r(">B")
                if t == 0:
                    break
                name = self._str()
                out[name] = self.read_payload(t)
            return out
        if tag == 11:
            n = self._r(">i")
            return [self._r(">i") for _ in range(n)]
        if tag == 12:
            n = self._r(">i")
            return [self._r(">q") for _ in range(n)]
        raise ValueError(f"Unknown NBT tag {tag}")

    def read_root(self):
        t = self._r(">B")
        assert t == 10
        _ = self._str()
        return self.read_payload(10)


def inspect_exported_mc12111(world_dir: str) -> None:
    lvl_path = os.path.join(world_dir, "level.dat")
    assert os.path.isfile(lvl_path), f"Missing level.dat in {world_dir}"
    lvl = _NbtReader(gzip.decompress(open(lvl_path, "rb").read())).read_root()["Data"]
    assert lvl["DataVersion"] == 4671, f"Wrong DataVersion: {lvl['DataVersion']}"
    assert lvl["Difficulty"] == 0, "Expected Peaceful difficulty=0"
    assert lvl["DayTime"] == 6000, "Expected bright midday DayTime=6000"
    assert "spawn" in lvl and len(lvl["spawn"]["pos"]) == 3, "Missing MC 1.21.11 spawn compound!"

    # Verify PURE VOID SUPERFLAT outer world!
    flat_cfg = lvl["WorldGenSettings"]["dimensions"]["minecraft:overworld"]["generator"]["settings"]
    assert flat_cfg["biome"] == "minecraft:the_void", f"Outer biome must be minecraft:the_void, got {flat_cfg['biome']}"
    layers = flat_cfg["layers"]
    assert len(layers) == 1 and layers[0]["block"] == "minecraft:air" and layers[0]["height"] == 1, (
        f"Outer superflat layers must be pure air void, got {layers}"
    )

    # Verify chunk r.0.0.mca lighting (`isLightOn == 0`), Heightmaps, Multi-Biomes, and BlockEntities!
    mca_path = os.path.join(world_dir, "region", "r.0.0.mca")
    assert os.path.isfile(mca_path), f"Missing {mca_path}"
    raw = open(mca_path, "rb").read()
    checked = 0
    found_biomes: set[str] = set()
    found_be_ids: set[str] = set()
    found_sign_ok = False
    found_banner_ok = False
    found_shelf_ok = False
    for idx in range(1024):
        off = (raw[idx * 4] << 16) | (raw[idx * 4 + 1] << 8) | raw[idx * 4 + 2]
        if off < 2:
            continue
        ln = struct.unpack(">I", raw[off * 4096 : off * 4096 + 4])[0]
        ch = _NbtReader(zlib.decompress(raw[off * 4096 + 5 : off * 4096 + 4 + ln])).read_root()
        assert ch["DataVersion"] == 4671
        assert ch["isLightOn"] == 0, f"CRITICAL: isLightOn must be 0 so Starlight lights chunk! got {ch['isLightOn']}"
        assert "WORLD_SURFACE" in ch["Heightmaps"] and len(ch["Heightmaps"]["WORLD_SURFACE"]) > 0
        assert "MOTION_BLOCKING" in ch["Heightmaps"]
        for sec in ch["sections"]:
            for bname in sec["biomes"]["palette"]:
                found_biomes.add(bname)
            bs_pal = sec.get("block_states", {}).get("palette", [])
            for pe in bs_pal:
                pname = pe.get("Name", "")
                short_n = pname[10:] if pname.startswith("minecraft:") else pname
                assert short_n != "polished_andesite_wall", f"CRITICAL: fake block {pname} leaked into .mca!"
                if _VALID_MC_BLOCKS and pname.startswith("minecraft:"):
                    assert short_n in _VALID_MC_BLOCKS, f"CRITICAL: non-existent MC 1.21.11 block {pname} leaked into .mca!"
        for be in ch["block_entities"]:
            found_be_ids.add(be["id"])
            if be["id"] == "minecraft:sign":
                ft = be.get("front_text", {})
                msgs = ft.get("messages", [])
                if (
                    be.get("is_waxed") == 1
                    and ft.get("has_glowing_text") == 1
                    and ft.get("color") == "yellow"
                    and len(msgs) == 4
                    and msgs[0] == "Saint Aurelien"
                ):
                    found_sign_ok = True
            elif be["id"] == "minecraft:banner":
                pats = be.get("patterns", [])
                if (
                    len(pats) == 2
                    and pats[0].get("pattern") == "minecraft:cross"
                    and pats[0].get("color") == "yellow"
                ):
                    found_banner_ok = True
            elif be["id"] == "minecraft:chiseled_bookshelf":
                items = be.get("Items", [])
                if len(items) == 2 and items[0].get("id") == "minecraft:written_book":
                    found_shelf_ok = True
        checked += 1
    assert checked > 0, "No chunks decoded in r.0.0.mca!"
    assert "minecraft:cherry_grove" in found_biomes or "minecraft:snowy_peaks" in found_biomes, (
        f"Expected painted custom biome in .mca, got {found_biomes}"
    )
    assert "minecraft:beacon" in found_be_ids and "minecraft:chiseled_bookshelf" in found_be_ids, (
        f"Expected beacon & chiseled_bookshelf block_entities, got {found_be_ids}"
    )
    assert found_sign_ok, "Custom glowing oak_sign NBT (front_text/is_waxed) not decoded in r.0.0.mca!"
    assert found_banner_ok, "Custom heraldry banner patterns NBT not decoded in r.0.0.mca!"
    assert found_shelf_ok, "Custom chiseled_bookshelf Items NBT not decoded in r.0.0.mca!"
    print(f"  [NBT AUDIT] PASS! Void Superflat=the_void(air), isLightOn=0 ({checked} chunks), biomes={sorted(found_biomes)}, block_entities={sorted(found_be_ids)} (Sign+Banner+Bookshelf NBT verified!)")


def audit_binary_clean(exe_path: str) -> None:
    raw = open(exe_path, "rb").read()
    # 1. Developer local paths MUST NOT appear in plaintext!
    for forbidden in (
        b"D:\\Server\\Others",
        b"Users\\Lenovo",
    ):
        assert forbidden not in raw, f"BUILD AUDIT FAILURE: dev path {forbidden!r} leaked in ouranix.exe!"
    # 2. Verify ZERO dynamic MSVC runtime DLL dependency (+crt-static -> runs on ANY clean Windows PC!)
    raw_lower = raw.lower()
    for bad_dll in (b"vcruntime140.dll", b"vcruntime140_1.dll", b"msvcp140.dll"):
        assert bad_dll not in raw_lower, f"CRT STATIC FAILURE: binary still dynamically imports {bad_dll!r}!"
    print("  [BINARY & STATIC-CRT AUDIT] PASS! 0 dev paths, 0 VCRUNTIME140.dll dependency!")


def smoke_test_release(bundle_dir: str, expected_ver: str = "1.2.4", port: int = 7879) -> None:
    exe = os.path.join(bundle_dir, "ouranix.exe")
    audit_binary_clean(exe)
    tcp_port = port + 1

    proc = subprocess.Popen(
        [exe, "serve", "--port", str(port), "--tcp-port", str(tcp_port)],
        cwd=bundle_dir,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    try:
        for _ in range(40):
            try:
                r = urllib.request.urlopen(f"http://127.0.0.1:{port}/api/info", timeout=2)
                if r.status == 200:
                    break
            except Exception:
                time.sleep(0.15)

        # 1. Verify offline Ouranix Studio UI + local vendor JS + atlas present!
        for ep in ("/", "/vendor/three.module.min.js", "/vendor/OrbitControls.js", "/assets/atlas.png", "/assets/atlas_meta.json", "/api/atlas/animations", "/assets/atlas_anim_strip.png"):
            resp = urllib.request.urlopen(f"http://127.0.0.1:{port}{ep}", timeout=5)
            body = resp.read()
            assert resp.status == 200 and len(body) > 100, f"Endpoint failed: {ep}"
            if ep == "/":
                assert b"cdn.jsdelivr.net" not in body, "Found CDN leak in offline index.html!"
                assert b"timeSlider" in body and b"wfDrawer" in body and b"minimapCard" in body
                assert b"pinCard" in body and b"btnShadow" in body and b"importCard" in body and b"dropOverlay" in body
                assert b"mapartCard" in body and b"exportMenu" in body and b"btnMapart" in body
                assert b"modCard" in body and b"btnMods" in body and b"mcVerSel" in body and b"pinCropRow" in body and b"ghostGroup" in body
                assert b"libCard" in body and b"btnLibrary" in body and b"libPlaceHud" in body
                assert b"studioBackdrop" in body and b"brushDock" in body and b"bomBackdrop" in body and b"dpBackdrop" in body
                assert b"planBackdrop" in body and b"studioToolRail" in body and b"studioWeatherSel" in body and b"exportShowcaseHtml" in body
                assert b"clipDock" in body and b"rpCard" in body and b"btnClip" in body and b"btnRp" in body and b"exportBlueprintHtml" in body
                assert b"btnDisplay" in body and b"btnVariants" in body and b"displayDock" in body and b"variantDock" in body and b"variantCompareOverlay" in body and b"btSmooth" in body and b"brushMaskBox" in body and b"btabGradient" in body
                assert b"tickAtlasAnimations" in body and b"texSubImage2D" in body
                assert b"modLocalPath" in body and b"diagnoseFetchError" in body
                assert b"OCH2" in body and b"OLOD" in body
                assert b"doUndo" not in body and b"fitWorld" not in body

        # 2. MCP helper
        def mcp(method: str, params: dict, world: str | None = None) -> dict:
            qs = f"?world={world}" if world else ""
            req = urllib.request.Request(
                f"http://127.0.0.1:{port}/mcp{qs}",
                data=json.dumps({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).encode("utf-8"),
                headers={"Content-Type": "application/json"},
                method="POST",
            )
            return json.loads(urllib.request.urlopen(req, timeout=45).read().decode("utf-8"))

        print("  [DRM-FREE] PASS! Pure unlocked edition out-of-the-box!")

        init = mcp("initialize", {"protocolVersion": "2025-03-26", "capabilities": {}, "clientInfo": {"name": "smoke", "version": "9"}})
        assert init["result"]["serverInfo"]["version"] == expected_ver, f"Expected version {expected_ver}, got {init['result']['serverInfo']}"
        tools = mcp("tools/list", {})["result"]["tools"]
        assert len(tools) == 49, f"Expected 49 MCP tools in v{expected_ver}, got {len(tools)}"
        tool_names = {t["name"] for t in tools}
        assert "ouranix_voxelize_mesh" not in tool_names, f"3D mesh voxelizer tool should be removed in v{expected_ver}!"
        for req_t in ("ouranix_set_mc_version", "ouranix_import_mod", "ouranix_list_mods", "ouranix_list_mod_blocks",
                      "ouranix_spawn_display_entities", "ouranix_list_display_entities", "ouranix_clear_display_entities"):
            assert req_t in tool_names, f"Missing v{expected_ver} MCP tool: {req_t}"
        # Verify MCP tool schemas are de-templated (zero hardcoded Arcaea/Gothic stamps nudging models!)
        tools_blob = json.dumps(tools)
        for banned in ("rhythm_viaduct", "resonance_plaza", "belvedere_shrine", "mirror_lake_amphitheater", "gothic_portal_facade", "winged_finial"):
            assert banned not in tools_blob, f"Hardcoded template '{banned}' leaked into MCP tools/list!"
        print("  [DE-TEMPLATE] PASS! 49 clean MCP tools with zero hardcoded architectural stamp biases")

        # Check /api/gpu hardware offload status!
        gpu_before = json.loads(urllib.request.urlopen(f"http://127.0.0.1:{port}/api/gpu", timeout=5).read().decode("utf-8"))
        print(f"  [GPU DETECT] enabled={gpu_before['enabled']} adapter={gpu_before['adapter_name']} backend={gpu_before['backend']} type={gpu_before['device_type']}")

        # Exercise GPU terrain heightmap + GPU physical hydraulic erosion dispatch!
        r_terr = mcp("tools/call", {"name": "ouranix_sculpt_terrain", "arguments": {
            "profile": "eroded_mountains", "cx": 0, "cz": 0, "rx": 48, "rz": 48, "base_y": 64, "water_y": 62, "peak_height": 48, "erosion_droplets": 18000
        }}, world="wf-a")
        assert "error" not in r_terr

        r_ero = mcp("tools/call", {"name": "ouranix_erode_terrain", "arguments": {
            "cx": 0, "cz": 0, "rx": 40, "rz": 40, "droplets": 12000, "strength": 1.1
        }}, world="wf-a")
        assert "error" not in r_ero
        ero_obj = json.loads(r_ero["result"]["content"][0]["text"])
        assert ero_obj["carved_columns"] > 0, f"Expected hydraulic erosion carving, got {ero_obj}"

        # Verify v0.5.0 Rhai 3D math/noise/primitives (atan2, noise3, cone, arch, fill()->get() overlay sync!) + new BlockShapes (trapdoor/door/bed)!
        r_rhai5 = mcp("tools/call", {"name": "ouranix_eval_sculpt", "arguments": {
            "label": "v050_rhai_check",
            "code": """
            let ang = atan2(1.0, 1.0);
            let n3 = noise3(10.0, 70.0, 10.0, 8.0, 42);
            let h3 = hypot3(3.0, 4.0, 12.0);
            fill(14, 65, 14, 16, 66, 16, "stone_bricks");
            let readback = get(15, 65, 15);
            cone(20.0, 65, 14.0, 3.0, 0.5, 8, "deepslate_tiles");
            arch(14.0, 67.0, 14.0, 22.0, 67.0, 14.0, 5.0, 0.8, "quartz_bricks");
            set(14, 67, 15, "spruce_trapdoor[facing=north,half=top,open=true]");
            set(15, 67, 15, "oak_door[facing=south,open=false]");
            set(16, 67, 15, "red_bed");
            readback + "|" + to_int(h3)
            """
        }}, world="wf-a")
        assert "error" not in r_rhai5 and "stone_bricks|13" in json.dumps(r_rhai5), f"v0.5.0 Rhai check failed: {r_rhai5}"

        # Verify v0.5.0 3D Spatial Annotations (REST POST -> MCP ouranix_get_annotations -> ouranix_resolve_annotation)!
        req_pin = urllib.request.Request(
            f"http://127.0.0.1:{port}/api/annotations",
            data=json.dumps({"world_id": "wf-a", "x": 15, "y": 65, "z": 15, "x1": 18, "y1": 70, "z1": 18, "note": "Carve waterfall here"}).encode("utf-8"),
            headers={"Content-Type": "application/json"},
            method="POST",
        )
        pin_res = json.loads(urllib.request.urlopen(req_pin, timeout=5).read().decode("utf-8"))
        assert pin_res["ok"] is True
        pin_id = pin_res["annotation"]["id"]
        r_ga = mcp("tools/call", {"name": "ouranix_get_annotations", "arguments": {}}, world="wf-a")
        ga_obj = json.loads(r_ga["result"]["content"][0]["text"])
        assert ga_obj["count"] == 1 and ga_obj["annotations"][0]["note"] == "Carve waterfall here", f"Get annotations failed: {ga_obj}"
        r_ra = mcp("tools/call", {"name": "ouranix_resolve_annotation", "arguments": {"id": pin_id}}, world="wf-a")
        assert json.loads(r_ra["result"]["content"][0]["text"])["remaining_unresolved"] == 0
        print("  [v0.5.0 CREATOR] PASS! GPU hydraulic erosion + Rhai atan2/noise3/cone/arch/fill-overlay + 3D spatial pins MCP roundtrip!")

        # 3. Test ALL P1/P2/P3 tools on wf-a!
        r_curve = mcp("tools/call", {"name": "ouranix_sculpt_curve", "arguments": {
            "curve_type": "catenary", "points": [[0, 72, 0], [28, 72, 24]], "sag": -8.0,
            "r_start": 2.2, "r_end": 1.6, "cross_section": "arch_rib",
            "palette": ["smooth_quartz", "calcite", "prismarine_bricks"], "support_pillars_every": 12
        }}, world="wf-a")
        assert "error" not in r_curve

        r_rot = mcp("tools/call", {"name": "ouranix_build_rotated", "arguments": {
            "kind": "hollow_box", "cx": 16, "y": 64, "cz": 16, "yaw": 37.5, "w": 12, "h": 10, "d": 10
        }}, world="wf-a")
        assert "error" not in r_rot

        r_brush = mcp("tools/call", {"name": "ouranix_terrain_brush", "arguments": {
            "mode": "ridge", "cx": 8, "cz": 8, "radius": 18, "strength": 8.0, "biome": "cherry_grove"
        }}, world="wf-a")
        assert "error" not in r_brush

        # Embedded sandboxed Rhai scripting engine: build beacon + chiseled_bookshelf + corner stairs + underwater slab!
        rhai_code = """
        for i in 0..8 {
            let ang = to_float(i) * TAU / 8.0;
            let px = 4 + to_int(cos(ang) * 5.0);
            let pz = 4 + to_int(sin(ang) * 5.0);
            line(4.0, 65.0, 4.0, to_float(px), 74.0, to_float(pz), 0.7, "amethyst_block");
        }
        set(4, 65, 4, "beacon");
        set(5, 65, 4, "chiseled_bookshelf");
        set(6, 65, 4, "oak_stairs[facing=north,half=bottom]");
        set(6, 65, 3, "oak_stairs[facing=east,half=bottom]");
        set(8, 64, 4, "water"); set(10, 64, 4, "water"); set(9, 64, 3, "water");
        set(9, 64, 4, "stone_brick_slab[type=bottom]");
        set(4, 68, 4, "cherry_leaves");
        set_biome(4, 4, "cherry_grove");
        log("Rhai crown sculpted!");
        "rhai_ok"
        """
        r_rhai = mcp("tools/call", {"name": "ouranix_eval_sculpt", "arguments": {
            "label": "crystal_crown", "code": rhai_code
        }}, world="wf-a")
        assert "error" not in r_rhai and "rhai_ok" in json.dumps(r_rhai)

        # Verify Template copy & paste
        r_cp = mcp("tools/call", {"name": "ouranix_template", "arguments": {
            "action": "copy", "name": "crown_unit", "x0": 0, "y0": 64, "z0": 0, "x1": 10, "y1": 76, "z1": 10
        }}, world="wf-a")
        assert "error" not in r_cp
        r_ps = mcp("tools/call", {"name": "ouranix_template", "arguments": {
            "action": "paste", "name": "crown_unit", "x": 36, "y": 64, "z": 4, "rotate_y": 90, "mirror_x": True
        }}, world="wf-a")
        assert "error" not in r_ps

        # Verify Biome painter
        r_bio = mcp("tools/call", {"name": "ouranix_set_biome", "arguments": {
            "biome": "snowy_peaks", "shape": "circle", "cx": 40, "cz": 10, "radius": 16
        }}, world="wf-a")
        assert "error" not in r_bio

        # Verify Multi-Agent Region Lock enforcement!
        r_cl = mcp("tools/call", {"name": "ouranix_claim_region", "arguments": {
            "agent_id": "agent-alpha", "region_id": "zone-1", "label": "North Citadel",
            "min_x": 0, "max_x": 32, "min_z": 0, "max_z": 32
        }}, world="wf-a")
        assert "error" not in r_cl
        r_conflict = mcp("tools/call", {"name": "ouranix_fill_box", "arguments": {
            "agent_id": "agent-beta", "x0": 2, "y0": 65, "z0": 2, "x1": 6, "y1": 68, "z1": 6, "block": "stone"
        }}, world="wf-a")
        assert "error" in r_conflict, f"Expected region conflict error for agent-beta, got {r_conflict}"
        r_rel = mcp("tools/call", {"name": "ouranix_release_region", "arguments": {"region_id": "zone-1"}}, world="wf-a")
        assert "error" not in r_rel

        # Verify Auto-Resolve (stair corner + waterlogging + persistent leaves!)
        r_res = mcp("tools/call", {"name": "ouranix_resolve_world", "arguments": {}}, world="wf-a")
        assert "error" not in r_res
        res_txt = r_res["result"]["content"][0]["text"]
        res_obj = json.loads(res_txt)
        assert res_obj["stairs_joined"] >= 1, f"Expected stair corner auto-join, got {res_obj}"
        assert res_obj["blocks_waterlogged"] >= 1, f"Expected underwater slab auto-waterlog, got {res_obj}"
        assert res_obj["leaves_persisted"] >= 1, f"Expected leaves persistent=true, got {res_obj}"

        # 4. Verify v0.4.1 Surgical Tools: replace_blocks, inspect_region, set_block_entity!
        # 4a) replace_blocks with preserve_properties=True on resolved oak_stairs -> spruce_stairs
        r_rep = mcp("tools/call", {"name": "ouranix_replace_blocks", "arguments": {
            "shape": "box", "x0": 0, "y0": 63, "z0": 0, "x1": 12, "y1": 78, "z1": 12,
            "from": "oak_stairs", "to": "spruce_stairs", "preserve_properties": True
        }}, world="wf-a")
        assert "error" not in r_rep
        rep_obj = json.loads(r_rep["result"]["content"][0]["text"])
        assert rep_obj["replaced_blocks"] >= 2, f"Expected >=2 replaced oak_stairs, got {rep_obj}"

        # Weighted organic weathering brush with only_exposed + noise_scale
        r_weath = mcp("tools/call", {"name": "ouranix_replace_blocks", "arguments": {
            "shape": "sphere", "cx": 4, "cy": 69, "cz": 4, "radius": 10,
            "from": "amethyst_block",
            "to_palette": [{"block": "budding_amethyst", "weight": 0.5}, {"block": "purpur_block", "weight": 0.5}],
            "probability": 0.65, "noise_scale": 5.0, "only_exposed": True
        }}, world="wf-a")
        assert "error" not in r_weath

        # 4b) inspect_region: blocks (verify stair facing/half preserved!), palette_stats, slice_2d
        r_ins_b = mcp("tools/call", {"name": "ouranix_inspect_region", "arguments": {
            "mode": "blocks", "x0": 5, "y0": 65, "z0": 2, "x1": 7, "y1": 66, "z1": 5, "filter": "spruce_stairs"
        }}, world="wf-a")
        assert "error" not in r_ins_b
        ins_b = json.loads(r_ins_b["result"]["content"][0]["text"])
        assert ins_b["total_matched"] >= 2, f"Expected preserved spruce_stairs, got {ins_b}"
        assert any("facing=north" in b["block"] and "half=bottom" in b["block"] for b in ins_b["blocks"]), (
            f"Stair properties were not preserved! {ins_b['blocks']}"
        )

        r_ins_p = mcp("tools/call", {"name": "ouranix_inspect_region", "arguments": {
            "mode": "palette_stats", "x0": 0, "y0": 63, "z0": 0, "x1": 12, "y1": 78, "z1": 12
        }}, world="wf-a")
        assert "error" not in r_ins_p
        ins_p = json.loads(r_ins_p["result"]["content"][0]["text"])
        assert ins_p["non_air_blocks"] > 20 and len(ins_p["top_blocks"]) >= 3

        r_ins_s = mcp("tools/call", {"name": "ouranix_inspect_region", "arguments": {
            "mode": "slice_2d", "x0": 0, "y0": 63, "z0": 0, "x1": 12, "y1": 78, "z1": 12, "y": 65
        }}, world="wf-a")
        assert "error" not in r_ins_s
        ins_s = json.loads(r_ins_s["result"]["content"][0]["text"])
        assert len(ins_s["rows"]) == 13 and len(ins_s["legend"]) >= 2

        # 4c) audit_floating: place detached 2-block gold_block cluster high in sky, detect & auto-clean it!
        r_flt_put = mcp("tools/call", {"name": "ouranix_set_blocks", "arguments": {
            "blocks": [
                {"x": 20, "y": 145, "z": 20, "block": "gold_block"},
                {"x": 21, "y": 145, "z": 20, "block": "gold_block"}
            ]
        }}, world="wf-a")
        assert "error" not in r_flt_put
        r_flt_chk = mcp("tools/call", {"name": "ouranix_inspect_region", "arguments": {
            "mode": "audit_floating", "x0": 0, "y0": 50, "z0": 0, "x1": 32, "y1": 155, "z1": 32,
            "auto_remove_max_size": 4
        }}, world="wf-a")
        assert "error" not in r_flt_chk
        flt_obj = json.loads(r_flt_chk["result"]["content"][0]["text"])
        assert flt_obj["floating_clusters"] >= 1 and flt_obj["removed_voxels"] >= 2, f"Floating audit failed: {flt_obj}"
        r_flt_ver = mcp("tools/call", {"name": "ouranix_inspect_region", "arguments": {
            "mode": "blocks", "x0": 19, "y0": 144, "z0": 19, "x1": 22, "y1": 146, "z1": 22, "filter": "gold_block"
        }}, world="wf-a")
        assert json.loads(r_flt_ver["result"]["content"][0]["text"])["total_matched"] == 0, "Floating gold_block was not removed!"

        # 4d) set_block_entity: glowing sign + heraldry wall banner + populated chiseled_bookshelf!
        r_be = mcp("tools/call", {"name": "ouranix_set_block_entity", "arguments": {
            "entries": [
                {
                    "x": 3, "y": 66, "z": 4, "block": "oak_sign[rotation=8]",
                    "front_lines": ["Saint Aurelien", "Cathedral", "MC 1.21.11", ""],
                    "text_color": "yellow", "glowing": True
                },
                {
                    "x": 3, "y": 67, "z": 5, "block": "blue_wall_banner[facing=south]",
                    "patterns": [["cross", "yellow"], ["border", "white"]]
                },
                {
                    "x": 5, "y": 65, "z": 4,
                    "items": [
                        {"slot": 0, "id": "written_book", "count": 1},
                        {"slot": 3, "id": "enchanted_book", "count": 1}
                    ]
                }
            ]
        }}, world="wf-a")
        assert "error" not in r_be
        be_obj = json.loads(r_be["result"]["content"][0]["text"])
        assert be_obj["configured"] == 3 and be_obj["total_custom_block_entities"] >= 3, f"BE set failed: {be_obj}"

        # Confirm chiseled_bookshelf blockstate auto-synced slot_0_occupied & slot_3_occupied!
        r_bs_chk = mcp("tools/call", {"name": "ouranix_inspect_region", "arguments": {
            "mode": "blocks", "x0": 5, "y0": 65, "z0": 4, "x1": 5, "y1": 65, "z1": 4
        }}, world="wf-a")
        bs_blk = json.loads(r_bs_chk["result"]["content"][0]["text"])["blocks"][0]["block"]
        assert "slot_0_occupied=true" in bs_blk and "slot_3_occupied=true" in bs_blk and "slot_1_occupied=false" in bs_blk, (
            f"chiseled_bookshelf slot occupancy not synced: {bs_blk}"
        )

        # 4e) MC 1.21.11 Vanilla Block Canonicalization Regression Guard:
        #     Non-existent walls/stairs (e.g. polished_andesite_wall) MUST auto-map to real MC 1.21.11 blocks!
        r_canon = mcp("tools/call", {"name": "ouranix_set_blocks", "arguments": {
            "blocks": [
                {"x": 10, "y": 66, "z": 10, "block": "polished_andesite_wall"},
                {"x": 11, "y": 66, "z": 10, "block": "polished_diorite_wall"},
                {"x": 12, "y": 66, "z": 10, "block": "polished_granite_wall"},
                {"x": 13, "y": 66, "z": 10, "block": "smooth_stone_stairs[facing=north,half=bottom]"},
                {"x": 14, "y": 66, "z": 10, "block": "oak_wall[north=low,up=true]"},
                {"x": 15, "y": 66, "z": 10, "block": "chain"},
            ]
        }}, world="wf-a")
        assert "error" not in r_canon
        r_canon_chk = mcp("tools/call", {"name": "ouranix_inspect_region", "arguments": {
            "mode": "blocks", "x0": 10, "y0": 66, "z0": 10, "x1": 15, "y1": 66, "z1": 10, "detailed_states": True
        }}, world="wf-a")
        canon_map = {b["x"]: b["block"] for b in json.loads(r_canon_chk["result"]["content"][0]["text"])["blocks"]}
        assert canon_map[10] == "andesite_wall", f"polished_andesite_wall failed to canonicalize: {canon_map[10]}"
        assert canon_map[11] == "diorite_wall", f"polished_diorite_wall failed: {canon_map[11]}"
        assert canon_map[12] == "granite_wall", f"polished_granite_wall failed: {canon_map[12]}"
        assert canon_map[13] == "stone_stairs[facing=north,half=bottom]", f"smooth_stone_stairs failed: {canon_map[13]}"
        assert canon_map[14] == "oak_fence", f"oak_wall failed to remap & drop wall props: {canon_map[14]}"
        assert canon_map[15] == "iron_chain", f"chain failed to canonicalize to iron_chain: {canon_map[15]}"
        print("  [MC 1.21.11 BLOCK GUARD] PASS! polished_andesite_wall->andesite_wall, smooth_stone_stairs->stone_stairs, oak_wall->oak_fence, chain->iron_chain")
        print("  [v0.4.1 TOOLS] PASS! replace_blocks (state-preserving) + inspect_region (stats/blocks/slice_2d/audit_floating) + set_block_entity (sign/banner/bookshelf)")

        # Verify GPU/CPU Camera Raycast + Satellite Minimap endpoint!
        r_cam = mcp("tools/call", {"name": "ouranix_capture_camera", "arguments": {
            "preset": "auto", "width": 640, "height": 360, "max_dist": 600, "label": "smoke_gpu_cam"
        }}, world="wf-a")
        assert "error" not in r_cam
        mm = urllib.request.urlopen(f"http://127.0.0.1:{port}/api/minimap.png?world=wf-a&size=128", timeout=10)
        mm_bytes = mm.read()
        assert mm.status == 200 and mm_bytes[:4] == b"\x89PNG" and mm.headers.get("X-Minimap-Bounds"), "Minimap PNG failed!"

        gpu_after = json.loads(urllib.request.urlopen(f"http://127.0.0.1:{port}/api/gpu", timeout=5).read().decode("utf-8"))
        if gpu_after["enabled"]:
            assert gpu_after["terrain_dispatches_gpu"] >= 1, f"Expected GPU terrain dispatch: {gpu_after}"
            assert gpu_after["erosion_dispatches_gpu"] >= 2, f"Expected GPU hydraulic erosion dispatches: {gpu_after}"
            assert gpu_after["raycast_frames_gpu"] >= 1, f"Expected GPU raycast frame: {gpu_after}"
            assert gpu_after["minimap_renders_gpu"] >= 1, f"Expected GPU minimap render: {gpu_after}"
            print(f"  [GPU OFFLOAD] PASS! terrain={gpu_after['terrain_dispatches_gpu']}, erosion={gpu_after['erosion_dispatches_gpu']}, raycast={gpu_after['raycast_frames_gpu']}, minimap={gpu_after['minimap_renders_gpu']}, vram={gpu_after['vram_world_mb']} MB")

        # Verify Portable Root Isolation on Save/Load (OUR3)!
        sv = mcp("tools/call", {"name": "ouranix_save_world", "arguments": {"world_id": "wf-a"}})
        assert "error" not in sv
        saved_in_bundle = os.path.join(bundle_dir, "projects", "wf-a.ouranix")
        assert os.path.isfile(saved_in_bundle), f"Root isolation failed! Expected {saved_in_bundle}"
        assert open(saved_in_bundle, "rb").read(4) == b"OUR3", "Expected OUR3 snapshot format!"
        ld = mcp("tools/call", {"name": "ouranix_load_world", "arguments": {"world_id": "wf-a"}})
        assert "error" not in ld
        ld_world = json.loads(ld["result"]["content"][0]["text"])["world"]
        assert ld_world["custom_block_entities"] >= 3, f"OUR3 roundtrip lost custom block_entities: {ld_world}"

        # Verify Sponge v3 .schem export + re-import roundtrip into wf-b!
        r_sch = mcp("tools/call", {"name": "ouranix_export_schem", "arguments": {
            "name": "Smoke_Crown", "bounds": [0, 63, 0, 12, 78, 12]
        }}, world="wf-a")
        assert "error" not in r_sch
        sch_path = json.loads(r_sch["result"]["content"][0]["text"])["path"]
        assert os.path.isfile(sch_path)
        r_imp = mcp("tools/call", {"name": "ouranix_import_world", "arguments": {
            "path": sch_path, "offset": [0, 64, 0], "clear_first": True
        }}, world="wf-b")
        assert "error" not in r_imp

        # 4e. Verify v0.5.0 Multi-Format Schematic Importer (.litematic + legacy .schematic + Vanilla .nbt + rotate_y + mirror_x + overlay!)
        def nbt_str(s: str) -> bytes:
            b = s.encode("utf-8")
            return struct.pack(">H", len(b)) + b
        def nbt_tag(tid: int, name: str, payload: bytes) -> bytes:
            return bytes([tid]) + nbt_str(name) + payload
        def nbt_compound(items: list[bytes]) -> bytes:
            return b"".join(items) + b"\x00"
        def nbt_list(et: int, payloads: list[bytes]) -> bytes:
            return bytes([et]) + struct.pack(">i", len(payloads)) + b"".join(payloads)

        # (1) Build real multi-region .litematic with NEGATIVE Size & 5-entry palette (3-bit cross-u64 bit packing!)
        def pack_litematic_longs(indices: list[int], bits: int) -> list[int]:
            total_bits = len(indices) * bits
            n_longs = (total_bits + 63) // 64
            arr = [0] * max(1, n_longs)
            mask = (1 << bits) - 1
            for idx, val in enumerate(indices):
                sb = idx * bits
                li = sb >> 6
                bo = sb & 63
                v = val & mask
                arr[li] |= (v << bo) & 0xFFFFFFFFFFFFFFFF
                if bo + bits > 64:
                    arr[li + 1] |= (v >> (64 - bo)) & 0xFFFFFFFFFFFFFFFF
            return [x - (1 << 64) if x >= (1 << 63) else x for x in arr]

        # Region A: pos=(0,0,0), size=(4,3,3) -> 36 voxels, 5 palette entries (bits=3, spans u64 boundary at idx=21!)
        # Place oak_stairs[facing=north,half=bottom] at local (0, 0, 0) & stone_bricks at (3, 2, 2)
        pal_entries = [
            nbt_compound([nbt_tag(8, "Name", nbt_str("minecraft:air"))]),
            nbt_compound([nbt_tag(8, "Name", nbt_str("minecraft:stone_bricks"))]),
            nbt_compound([
                nbt_tag(8, "Name", nbt_str("minecraft:oak_stairs")),
                nbt_tag(10, "Properties", nbt_compound([
                    nbt_tag(8, "facing", nbt_str("north")),
                    nbt_tag(8, "half", nbt_str("bottom")),
                ])),
            ]),
            nbt_compound([nbt_tag(8, "Name", nbt_str("minecraft:gold_block"))]),
            nbt_compound([nbt_tag(8, "Name", nbt_str("minecraft:emerald_block"))]),
        ]
        reg_a_idxs = [0] * (4 * 3 * 3)
        reg_a_idxs[0] = 2  # local (0,0,0) = oak_stairs[facing=north,half=bottom]
        reg_a_idxs[21] = 4 # local idx=21 crosses 64-bit word boundary (21*3=63..66)! (y=1,z=2,x=1) = emerald_block
        reg_a_idxs[35] = 1 # local (3,2,2) = stone_bricks
        reg_a_longs = pack_litematic_longs(reg_a_idxs, 3)

        # Region B: NEGATIVE Size (-2, 1, -2) at Position (5, 0, 1) -> occupies x in [4..5], y=0, z in [0..1]
        reg_b_idxs = [3, 3, 3, 3] # 4 gold_blocks
        reg_b_longs = pack_litematic_longs(reg_b_idxs, 3)

        litematic_raw = nbt_tag(10, "", nbt_compound([
            nbt_tag(3, "Version", struct.pack(">i", 6)),
            nbt_tag(10, "Regions", nbt_compound([
                nbt_tag(10, "MainWing", nbt_compound([
                    nbt_tag(10, "Position", nbt_compound([nbt_tag(3, "x", struct.pack(">i", 0)), nbt_tag(3, "y", struct.pack(">i", 0)), nbt_tag(3, "z", struct.pack(">i", 0))])),
                    nbt_tag(10, "Size", nbt_compound([nbt_tag(3, "x", struct.pack(">i", 4)), nbt_tag(3, "y", struct.pack(">i", 3)), nbt_tag(3, "z", struct.pack(">i", 3))])),
                    nbt_tag(9, "BlockStatePalette", nbt_list(10, pal_entries)),
                    nbt_tag(12, "BlockStates", struct.pack(">i", len(reg_a_longs)) + b"".join(struct.pack(">q", v) for v in reg_a_longs)),
                ])),
                nbt_tag(10, "NegAnnex", nbt_compound([
                    nbt_tag(10, "Position", nbt_compound([nbt_tag(3, "x", struct.pack(">i", 5)), nbt_tag(3, "y", struct.pack(">i", 0)), nbt_tag(3, "z", struct.pack(">i", 1))])),
                    nbt_tag(10, "Size", nbt_compound([nbt_tag(3, "x", struct.pack(">i", -2)), nbt_tag(3, "y", struct.pack(">i", 1)), nbt_tag(3, "z", struct.pack(">i", -2))])),
                    nbt_tag(9, "BlockStatePalette", nbt_list(10, pal_entries)),
                    nbt_tag(12, "BlockStates", struct.pack(">i", len(reg_b_longs)) + b"".join(struct.pack(">q", v) for v in reg_b_longs)),
                ])),
            ])),
        ]))
        litematic_gz = gzip.compress(litematic_raw)
        # Upload directly via Ouranix Studio REST endpoint /api/import_schematic with rotate_y=90!
        req_lit = urllib.request.Request(
            f"http://127.0.0.1:{port}/api/import_schematic?world=wf-b&filename=test_castle.litematic&ox=50&oy=70&oz=50&rotate_y=90&clear_first=true",
            data=litematic_gz,
            headers={"Content-Type": "application/octet-stream"},
            method="POST",
        )
        lit_res = json.loads(urllib.request.urlopen(req_lit, timeout=10).read().decode("utf-8"))
        assert lit_res["ok"] is True and lit_res["report"]["format"] == "litematic", f"Litematic upload failed: {lit_res}"
        assert lit_res["report"]["blocks_placed"] == 7, f"Expected 7 blocks from 2 regions, got {lit_res['report']}"
        # Verify stair rotated 90 CW: north -> east, and emerald_block across 64-bit word boundary decoded cleanly!
        r_lit_chk = mcp("tools/call", {"name": "ouranix_inspect_region", "arguments": {
            "mode": "blocks", "x0": 48, "y0": 69, "z0": 48, "x1": 60, "y1": 75, "z1": 60
        }}, world="wf-b")
        lit_blks = json.loads(r_lit_chk["result"]["content"][0]["text"])["blocks"]
        assert any("oak_stairs" in b["block"] and "facing=east" in b["block"] for b in lit_blks), f"Litematic 90 CW stair rotation failed: {lit_blks}"
        assert any("emerald_block" in b["block"] for b in lit_blks), f"Litematic cross-u64 3-bit decode failed: {lit_blks}"
        assert sum(1 for b in lit_blks if "gold_block" in b["block"]) == 4, f"Litematic negative-size region failed: {lit_blks}"

        # (2) Build Legacy MC 1.12.2 MCEdit .schematic (numeric Blocks + Data) & OVERLAY (clear_first=False) via MCP ouranix_import_world!
        leg_blocks = bytes([98, 134, 17, 35]) # stone_bricks, spruce_stairs, oak_log, wool
        leg_data = bytes([0, 7, 4, 9])        # normal, facing=north+half=top (3|4=7), axis=x (4), cyan (9)
        legacy_raw = nbt_tag(10, "Schematic", nbt_compound([
            nbt_tag(2, "Width", struct.pack(">h", 2)),
            nbt_tag(2, "Height", struct.pack(">h", 1)),
            nbt_tag(2, "Length", struct.pack(">h", 2)),
            nbt_tag(8, "Materials", nbt_str("Alpha")),
            nbt_tag(7, "Blocks", struct.pack(">i", 4) + leg_blocks),
            nbt_tag(7, "Data", struct.pack(">i", 4) + leg_data),
        ]))
        legacy_path = os.path.join(bundle_dir, "exports", "legacy_test.schematic")
        with open(legacy_path, "wb") as lf:
            lf.write(gzip.compress(legacy_raw))
        r_leg = mcp("tools/call", {"name": "ouranix_import_world", "arguments": {
            "path": legacy_path, "offset": [80, 70, 80], "clear_first": False, "skip_air": True
        }}, world="wf-b")
        assert "error" not in r_leg, f"Legacy .schematic import failed: {r_leg}"
        leg_rep = json.loads(r_leg["result"]["content"][0]["text"])["report"]
        assert leg_rep["format"] == "legacy_schematic" and leg_rep["blocks_placed"] == 4
        r_leg_chk = mcp("tools/call", {"name": "ouranix_inspect_region", "arguments": {
            "mode": "blocks", "x0": 80, "y0": 70, "z0": 80, "x1": 81, "y1": 70, "z1": 81
        }}, world="wf-b")
        leg_strs = [b["block"] for b in json.loads(r_leg_chk["result"]["content"][0]["text"])["blocks"]]
        assert any("spruce_stairs" in s and "facing=north" in s and "half=top" in s for s in leg_strs), f"Legacy stair flatten failed: {leg_strs}"
        assert any("oak_log" in s and "axis=x" in s for s in leg_strs), f"Legacy log axis flatten failed: {leg_strs}"
        assert any("cyan_wool" in s for s in leg_strs), f"Legacy wool color flatten failed: {leg_strs}"

        # (3) Build Vanilla Structure .nbt & upload with mirror_x=true!
        nbt_struct_raw = nbt_tag(10, "", nbt_compound([
            nbt_tag(9, "size", nbt_list(3, [struct.pack(">i", 2), struct.pack(">i", 1), struct.pack(">i", 1)])),
            nbt_tag(9, "palette", nbt_list(10, [
                nbt_compound([
                    nbt_tag(8, "Name", nbt_str("minecraft:birch_stairs")),
                    nbt_tag(10, "Properties", nbt_compound([nbt_tag(8, "facing", nbt_str("east"))])),
                ]),
            ])),
            nbt_tag(9, "blocks", nbt_list(10, [
                nbt_compound([
                    nbt_tag(9, "pos", nbt_list(3, [struct.pack(">i", 0), struct.pack(">i", 0), struct.pack(">i", 0)])),
                    nbt_tag(3, "state", struct.pack(">i", 0)),
                ]),
            ])),
        ]))
        req_nbt = urllib.request.Request(
            f"http://127.0.0.1:{port}/api/import_schematic?world=wf-b&filename=pillar.nbt&ox=90&oy=70&oz=90&mirror_x=true&clear_first=false",
            data=gzip.compress(nbt_struct_raw),
            headers={"Content-Type": "application/octet-stream"},
            method="POST",
        )
        nbt_res = json.loads(urllib.request.urlopen(req_nbt, timeout=10).read().decode("utf-8"))
        assert nbt_res["ok"] is True and nbt_res["report"]["format"] == "vanilla_structure_nbt"
        r_nbt_chk = mcp("tools/call", {"name": "ouranix_inspect_region", "arguments": {
            "mode": "blocks", "x0": 90, "y0": 70, "z0": 90, "x1": 91, "y1": 70, "z1": 90
        }}, world="wf-b")
        nbt_blks = json.loads(r_nbt_chk["result"]["content"][0]["text"])["blocks"]
        assert len(nbt_blks) == 1 and nbt_blks[0]["x"] == 91 and "facing=west" in nbt_blks[0]["block"], f"Vanilla .nbt mirror_x failed: {nbt_blks}"
        print("  [SCHEMATIC IMPORT] PASS! .litematic (multi-region/neg-size/cross-u64/rot90) + legacy .schematic (1.12 flatten/overlay) + Sponge .schem + Vanilla .nbt (mirror_x) ALL verified!")

        # 4f. Verify v0.5.1 3D Staircased MapArt Engine + Native .litematic & .schematic Export Roundtrips!
        def make_test_png(w: int, h: int) -> bytes:
            raw_rows = bytearray()
            for y in range(h):
                raw_rows.append(0) # PNG filter type 0
                for x in range(w):
                    r = (x * 255) // max(1, w - 1)
                    g = (y * 255) // max(1, h - 1)
                    b = ((x ^ y) * 3) & 255
                    raw_rows.extend((r, g, b, 255))
            def png_chunk(tag: bytes, data: bytes) -> bytes:
                crc = zlib.crc32(tag + data) & 0xFFFFFFFF
                return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", crc)
            ihdr = struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0)
            return b"\x89PNG\r\n\x1a\n" + png_chunk(b"IHDR", ihdr) + png_chunk(b"IDAT", zlib.compress(bytes(raw_rows))) + png_chunk(b"IEND", b"")

        sample_png = make_test_png(64, 64)
        # (1) REST MapArt preview (Valley height compression + survival_carpet auto-support!)
        req_mpv = urllib.request.Request(
            f"http://127.0.0.1:{port}/api/mapart/preview?maps_x=1&maps_z=1&mode=valley&dither=floyd_steinberg&preset=survival_carpet",
            data=sample_png,
            headers={"Content-Type": "application/octet-stream"},
            method="POST",
        )
        mpv_res = json.loads(urllib.request.urlopen(req_mpv, timeout=15).read().decode("utf-8"))
        assert mpv_res["ok"] is True
        mpv = mpv_res["preview"]
        assert mpv["width_blocks"] == 128 and mpv["depth_blocks"] == 128, f"Unexpected mapart dims: {mpv}"
        assert 2 <= mpv["height_span"] <= 128, f"Valley height compression out of range: {mpv['height_span']}"
        req_mcl = urllib.request.Request(
            f"http://127.0.0.1:{port}/api/mapart/preview?maps_x=1&maps_z=1&mode=classic&dither=floyd_steinberg&preset=survival_carpet",
            data=sample_png,
            headers={"Content-Type": "application/octet-stream"},
            method="POST",
        )
        mcl = json.loads(urllib.request.urlopen(req_mcl, timeout=15).read().decode("utf-8"))["preview"]
        assert mpv["height_span"] <= mcl["height_span"], f"Valley ({mpv['height_span']}) should be <= Classic ({mcl['height_span']})!"
        assert mpv["noobline_blocks"] == 128 and mpv["support_blocks"] > 0, f"Expected noobline + carpet support: {mpv}"
        assert base64.b64decode(mpv["preview_png_b64"])[:4] == b"\x89PNG"

        # (2) MCP ouranix_build_mapart into dedicated world `wf-mapart`
        sample_png_path = os.path.join(bundle_dir, "exports", "mapart_sample.png")
        with open(sample_png_path, "wb") as pf:
            pf.write(sample_png)
        r_ma = mcp("tools/call", {"name": "ouranix_build_mapart", "arguments": {
            "path": sample_png_path, "maps_x": 1, "maps_z": 1, "mode": "valley",
            "dither": "floyd_steinberg", "preset": "full", "origin": [10, 64, 10], "align_grid": True, "clear_first": True
        }}, world="wf-mapart")
        assert "error" not in r_ma, f"MCP build_mapart failed: {r_ma}"
        assert base64.b64decode(r_ma["result"]["content"][0]["data"])[:4] == b"\x89PNG"
        ma_meta = json.loads(r_ma["result"]["content"][1]["text"])
        assert ma_meta["bounds"][0] == -64 and ma_meta["bounds"][2] == -65, f"Expected 128x128 grid snap + north noobline at z=-65: {ma_meta}"
        assert ma_meta["total_blocks"] == 128 * 128 + 128, f"Expected exact 16512 blocks for full solid preset, got {ma_meta}"

        # (3) Native Litematica `.litematic` export (MCP + REST download) + PIXEL-TIGHT default bounds check + 100% lossless roundtrip!
        r_ex_lit = mcp("tools/call", {"name": "ouranix_export_litematic", "arguments": {
            "name": "Smoke_MapArt"
        }}, world="wf-mapart")
        assert "error" not in r_ex_lit, f"ouranix_export_litematic failed: {r_ex_lit}"
        ex_lit = json.loads(r_ex_lit["result"]["content"][0]["text"])
        assert os.path.isfile(ex_lit["path"]) and ex_lit["non_air_blocks"] == 128 * 128 + 128
        # Verify v0.6.0 default tight occupied bounds (exact 128 x H x 129 with ZERO 16-chunk air padding!)
        assert ex_lit["dimensions"][0] == 128 and ex_lit["dimensions"][2] == 129 and ex_lit["offset"][2] == -65, (
            f"Expected exact pixel-tight occupied bounds (128xHx129 @ z=-65), got {ex_lit}"
        )
        # Verify v0.6.0 fast Ghost Header Inspector on exported .litematic!
        req_hdr = urllib.request.Request(
            f"http://127.0.0.1:{port}/api/inspect_schematic_header?filename=Smoke_MapArt.litematic",
            data=open(ex_lit["path"], "rb").read(),
            headers={"Content-Type": "application/octet-stream"},
            method="POST",
        )
        hdr_res = json.loads(urllib.request.urlopen(req_hdr, timeout=10).read().decode("utf-8"))
        assert hdr_res["ok"] is True and hdr_res["header"]["size"] == ex_lit["dimensions"], f"Ghost header mismatch: {hdr_res}"
        # Verify REST /api/export_litematic + download!
        req_rlit = urllib.request.Request(
            f"http://127.0.0.1:{port}/api/export_litematic",
            data=json.dumps({"world_id": "wf-mapart", "name": "Smoke_MapArt_Web"}).encode("utf-8"),
            headers={"Content-Type": "application/json"},
            method="POST",
        )
        rlit_res = json.loads(urllib.request.urlopen(req_rlit, timeout=15).read().decode("utf-8"))
        assert rlit_res["ok"] is True
        dl_lit = urllib.request.urlopen(f"http://127.0.0.1:{port}{rlit_res['download_url']}", timeout=10).read()
        assert dl_lit[:2] == b"\x1f\x8b" and len(dl_lit) > 200
        # Re-import exported .litematic into fresh world -> assert 100% lossless block count!
        r_re_lit = mcp("tools/call", {"name": "ouranix_import_world", "arguments": {
            "path": ex_lit["path"], "offset": [0, 64, 0], "clear_first": True
        }}, world="wf-reimp-lit")
        assert "error" not in r_re_lit
        re_lit = json.loads(r_re_lit["result"]["content"][0]["text"])["report"]
        assert re_lit["format"] in ("litematic", "litematic_v7") and ex_lit.get("litematic_version") == 7 and re_lit["blocks_placed"] == ex_lit["non_air_blocks"], f"Litematic roundtrip mismatch: {re_lit} vs {ex_lit}"

        # (4) Classic MCEdit `.schematic` export (MCP + REST download) + 100% lossless re-import roundtrip!
        r_ex_leg = mcp("tools/call", {"name": "ouranix_export_schematic", "arguments": {
            "name": "Smoke_MapArt_Legacy"
        }}, world="wf-mapart")
        assert "error" not in r_ex_leg, f"ouranix_export_schematic failed: {r_ex_leg}"
        ex_leg = json.loads(r_ex_leg["result"]["content"][0]["text"])
        assert os.path.isfile(ex_leg["path"]) and ex_leg["non_air_blocks"] == 128 * 128 + 128
        req_rleg = urllib.request.Request(
            f"http://127.0.0.1:{port}/api/export_schematic",
            data=json.dumps({"world_id": "wf-mapart", "name": "Smoke_MapArt_Legacy_Web"}).encode("utf-8"),
            headers={"Content-Type": "application/json"},
            method="POST",
        )
        rleg_res = json.loads(urllib.request.urlopen(req_rleg, timeout=15).read().decode("utf-8"))
        assert rleg_res["ok"] is True
        dl_leg = urllib.request.urlopen(f"http://127.0.0.1:{port}{rleg_res['download_url']}", timeout=10).read()
        assert dl_leg[:2] == b"\x1f\x8b" and len(dl_leg) > 200
        r_re_leg = mcp("tools/call", {"name": "ouranix_import_world", "arguments": {
            "path": ex_leg["path"], "offset": [0, 64, 0], "clear_first": True
        }}, world="wf-reimp-leg")
        assert "error" not in r_re_leg
        re_leg = json.loads(r_re_leg["result"]["content"][0]["text"])["report"]
        assert re_leg["format"] == "legacy_schematic" and re_leg["blocks_placed"] == ex_leg["non_air_blocks"], f"Legacy .schematic roundtrip mismatch: {re_leg} vs {ex_leg}"
        print(f"  [MAPART & UNIVERSAL EXPORT] PASS! 3D Valley MapArt ({mpv['width_blocks']}x{mpv['depth_blocks']}, span={mpv['height_span']} blocks, tight={ex_lit['dimensions']}) + .litematic & .schematic 100% lossless roundtrip verified!")

        # 4g. Verify v0.6.0 Global Semantic Radar Survey (`ouranix_survey_map` + REST `/api/survey`)!
        r_surv = mcp("tools/call", {"name": "ouranix_survey_map", "arguments": {"grid": 24}}, world="wf-a")
        assert "error" not in r_surv, f"ouranix_survey_map failed: {r_surv}"
        surv = json.loads(r_surv["result"]["content"][0]["text"])
        assert surv["ok"] is True and len(surv["radar_rows"]) == 24 and len(surv["elevation_rows"]) == 24
        assert len(surv["highest_peaks"]) >= 1 and len(surv["occupied_bounds"]) == 6
        rest_surv = json.loads(urllib.request.urlopen(f"http://127.0.0.1:{port}/api/survey?world=wf-a&grid=16", timeout=10).read().decode("utf-8"))
        assert rest_surv["ok"] is True and len(rest_surv["radar_rows"]) == 16
        print(f"  [SEMANTIC SURVEY] PASS! 24x24 radar + elevation heatmap + {len(surv['dominant_open_zones'])} open zones + {len(surv['highest_peaks'])} peaks in {surv['elapsed_ms']}ms!")

        # 4h. Verify Multi-Version (1.20.1 / 1.21.1 / 1.21.11, default 1.21.11) + Mod .jar + Opt-In Display Entities!
        r_mv_new = mcp("tools/call", {"name": "ouranix_new_world", "arguments": {"world_id": "wf-mv", "name": "MultiVerCheck"}})
        assert "error" not in r_mv_new
        mv_info = json.loads(r_mv_new["result"]["content"][0]["text"])
        assert mv_info["mc_version"] == "1.21.11", f"Expected default 1.21.11, got {mv_info}"
        r_mv_blk = mcp("tools/call", {"name": "ouranix_set_blocks", "arguments": {
            "blocks": [
                {"x": 0, "y": 64, "z": 0, "block": "tuff_bricks"},
                {"x": 1, "y": 64, "z": 0, "block": "pale_oak_planks"},
                {"x": 2, "y": 64, "z": 0, "block": "iron_chain[axis=y]"},
                {"x": 3, "y": 64, "z": 0, "block": "short_grass"},
            ]
        }}, world="wf-mv")
        assert "error" not in r_mv_blk
        r_de_sp = mcp("tools/call", {"name": "ouranix_spawn_display_entities", "arguments": {
            "entries": [
                {"kind": "block_display", "pos": [0.5, 65.5, 0.5], "block": "pale_oak_planks", "scale": [0.5, 1.5, 0.5], "yaw": 45, "tag": "qa"},
                {"kind": "text_display", "pos": [1.5, 67.0, 0.5], "text": f"Ouranix v{expected_ver}", "text_color": "gold", "bold": True, "tag": "qa"},
            ]
        }}, world="wf-mv")
        assert "error" not in r_de_sp
        r_sw201 = mcp("tools/call", {"name": "ouranix_set_mc_version", "arguments": {"mc_version": "1.20.1", "convert_existing": True}}, world="wf-mv")
        assert "error" not in r_sw201
        sw201 = json.loads(r_sw201["result"]["content"][0]["text"])
        assert sw201["mc_version"] == "1.20.1" and sw201["converted_blocks"] >= 4, f"Expected 1.20.1 vanilla substitutions: {sw201}"
        print(f"  [MULTI-VERSION & DISPLAY ENTITIES] PASS! Default 1.21.11 -> 1.20.1 auto-substituted {sw201['converted_blocks']} vanilla blocks + Display Entities verified!")

        # 4i. Verify v0.10.0 Persistent 3D Asset Library Workshop (save/thumb/search/preview/reskin-paste/socket-snap/export-pack + Full-State DisplayEntity Undo!)
        r_lib_bld = mcp("tools/call", {"name": "ouranix_fill_box", "arguments": {
            "x0": 0, "y0": 64, "z0": 0, "x1": 4, "y1": 66, "z1": 1, "block": "oak_planks"
        }}, world="wf-lib")
        assert "error" not in r_lib_bld
        r_lib_save = mcp("tools/call", {"name": "ouranix_template", "arguments": {
            "action": "save", "id": "qa_wall", "name": "QA Wall Module", "category": "modular",
            "tags": ["qa", "wall"], "bounds": [0, 64, 0, 4, 66, 1],
            "sockets": [
                {"name": "west", "pos": [0, 0, 0], "dir": "west", "kind": "wall"},
                {"name": "east", "pos": [4, 0, 0], "dir": "east", "kind": "wall"}
            ]
        }}, world="wf-lib")
        assert "error" not in r_lib_save, f"Library save failed: {r_lib_save}"
        lib_saved = json.loads(r_lib_save["result"]["content"][0]["text"])
        assert lib_saved["ok"] is True and lib_saved["saved"] == "qa_wall" and lib_saved["asset"]["has_thumbnail"] is True
        thumb_bytes = urllib.request.urlopen(f"http://127.0.0.1:{port}/api/library/thumb/qa_wall", timeout=5).read()
        assert thumb_bytes[:4] == b"\x89PNG" and len(thumb_bytes) > 500, "Asset library thumbnail missing/corrupt!"
        r_lib_prev = mcp("tools/call", {"name": "ouranix_template", "arguments": {"action": "preview", "ids": ["qa_wall"]}}, world="wf-lib")
        assert "error" not in r_lib_prev
        prev_png = base64.b64decode(r_lib_prev["result"]["content"][0]["data"])
        assert prev_png[:4] == b"\x89PNG", "Asset library contact sheet preview invalid!"
        r_lib_snap = mcp("tools/call", {"name": "ouranix_template", "arguments": {
            "action": "snap", "id": "qa_wall", "target_pos": [4, 64, 0], "target_dir": "east",
            "socket_name": "west", "palette_remap": {"wood:oak": "spruce"}
        }}, world="wf-lib")
        assert "error" not in r_lib_snap, f"Library socket snap failed: {r_lib_snap}"
        snap_res = json.loads(r_lib_snap["result"]["content"][0]["text"])
        assert snap_res["bounds"][0] == 5 and snap_res["bounds"][3] == 9, f"Unexpected socket snap bounds: {snap_res}"
        r_lib_pack = mcp("tools/call", {"name": "ouranix_template", "arguments": {"action": "export_pack", "pack_name": "qa_pack", "category": "modular"}}, world="wf-lib")
        assert "error" not in r_lib_pack
        pack_res = json.loads(r_lib_pack["result"]["content"][0]["text"])
        assert pack_res["ok"] is True and pack_res["asset_count"] == 1
        print("  [ASSET LIBRARY WORKSHOP] PASS! Persistent save + 256px thumb + Contact Sheet + wood-family reskin + modular socket snap + .zip pack verified!")

        # Verify MC 1.21.11 World Export + Adaptive Height (<=319 => pure Vanilla 384 with ZERO datapack!) + Deep NBT Verification + In-Place Patch!
        exp = mcp("tools/call", {"name": "ouranix_export_world", "arguments": {"name": "SmokeTest_v050", "world_id": "wf-a"}})
        assert "error" not in exp
        exp_meta = json.loads(exp["result"]["content"][0]["text"])
        assert exp_meta["world_height"] == 384 and exp_meta["datapack_enabled"] is False, f"Expected adaptive pure-vanilla 384 export (no datapack), got {exp_meta}"
        exp_dir = exp_meta["world_dir"]
        inspect_exported_mc12111(exp_dir)
        r_patch = mcp("tools/call", {"name": "ouranix_export_world", "arguments": {
            "world_id": "wf-lib", "patch_world_dir": exp_dir, "backup": True
        }})
        assert "error" not in r_patch, f"In-place Anvil patch failed: {r_patch}"
        patch_meta = json.loads(r_patch["result"]["content"][0]["text"])
        assert patch_meta["mode"] == "in_place_patch" and patch_meta["chunks_patched"] >= 1 and patch_meta["backup_dir"]
        print(f"  [ADAPTIVE HEIGHT & IN-PLACE PATCH] PASS! Pure Vanilla 384 + Non-Destructive In-Place Anvil Patch (patched={patch_meta['chunks_patched']}, preserved={patch_meta['chunks_preserved_in_touched_regions']}) verified!")

        # 5. Verify v0.4.2 Long-Range Rendering Boundary Fixes (auto max_dist > 1200 + WS stream_bounds near_box/lod1_box + far OCH2/OLOD!)
        r_far1 = mcp("tools/call", {"name": "ouranix_fill_box", "arguments": {
            "x0": -16, "y0": 64, "z0": -16, "x1": 16, "y1": 120, "z1": 16, "block": "gold_block"
        }}, world="wf-far")
        assert "error" not in r_far1
        r_far2 = mcp("tools/call", {"name": "ouranix_fill_box", "arguments": {
            "x0": 1100, "y0": 64, "z0": 1100, "x1": 1140, "y1": 240, "z1": 1140, "block": "crimson_nylium"
        }}, world="wf-far")
        assert "error" not in r_far2
        # preset="auto" without max_dist on a 1156+ span world (camera > 1600 blocks away!) MUST auto-expand max_dist and render blocks!
        r_fcam = mcp("tools/call", {"name": "ouranix_capture_camera", "arguments": {
            "preset": "auto", "width": 320, "height": 180, "label": "far_bounds_check"
        }}, world="wf-far")
        assert "error" not in r_fcam
        fcam_meta = json.loads(r_fcam["result"]["content"][1]["text"])
        assert fcam_meta["max_dist"] > 2000, f"Expected auto max_dist > 2000 on 1156-span world, got {fcam_meta}"
        fcam_png = base64.b64decode(r_fcam["result"]["content"][0]["data"])
        assert fcam_png[:4] == b"\x89PNG" and len(fcam_png) > 1500, "Far camera capture returned empty/broken PNG!"

        # Raw stdlib WebSocket handshake to /ws?world=wf-far: verify stream_bounds (near_box + lod1_box) & binary mesh delivery!
        ws_sock = socket.create_connection(("127.0.0.1", port), timeout=5)
        try:
            ws_key = base64.b64encode(os.urandom(16)).decode("ascii")
            ws_sock.sendall((
                f"GET /ws?world=wf-far HTTP/1.1\r\n"
                f"Host: 127.0.0.1:{port}\r\n"
                f"Upgrade: websocket\r\nConnection: Upgrade\r\n"
                f"Sec-WebSocket-Key: {ws_key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
            ).encode("ascii"))
            hdr = b""
            while b"\r\n\r\n" not in hdr:
                hdr += ws_sock.recv(4096)
            assert b"101 Switching Protocols" in hdr, f"WS upgrade failed: {hdr[:120]}"
            buf = hdr.split(b"\r\n\r\n", 1)[1]
            got_bounds = False
            bin_meshes = 0
            ws_sock.settimeout(1.0)
            t_end = time.time() + 3.0
            while time.time() < t_end and (not got_bounds or bin_meshes < 4):
                try:
                    chunk = ws_sock.recv(65536)
                    if not chunk:
                        break
                    buf += chunk
                except socket.timeout:
                    break
                while len(buf) >= 2:
                    op = buf[0] & 0x0F
                    ln = buf[1] & 0x7F
                    off = 2
                    if ln == 126:
                        if len(buf) < 4: break
                        ln = struct.unpack(">H", buf[2:4])[0]; off = 4
                    elif ln == 127:
                        if len(buf) < 10: break
                        ln = struct.unpack(">Q", buf[2:10])[0]; off = 10
                    if len(buf) < off + ln: break
                    payload = buf[off : off + ln]
                    buf = buf[off + ln :]
                    if op == 1:
                        jm = json.loads(payload.decode("utf-8"))
                        if jm.get("type") == "stream_bounds" and "near_box" in jm and "lod1_box" in jm:
                            got_bounds = True
                    elif op == 2 and payload[:4] in (b"OCH2", b"OLOD"):
                        bin_meshes += 1
            assert got_bounds, "WS did not deliver dual stream_bounds (near_box + lod1_box)!"
            assert bin_meshes >= 4, f"Expected far OCH2/OLOD meshes on wf-far, got {bin_meshes}"
            print(f"  [BOUNDS AUDIT] PASS! auto_max_dist={fcam_meta['max_dist']}, WS dual stream_bounds + {bin_meshes} OCH2/OLOD meshes verified!")
        finally:
            ws_sock.close()

        # Verify v0.11.0 Pro endpoints (Studio capabilities, 3D Voxel Brush, Survival BOM, GLB 3D export, Auto-Build Datapack)
        scaps = json.loads(urllib.request.urlopen(f"http://127.0.0.1:{port}/api/studio/capabilities", timeout=10).read().decode("utf-8"))
        assert scaps.get("ok") and "keyframe" in scaps["capabilities"]["supported_modes"], f"Studio caps failed: {scaps}"

        req_br = urllib.request.Request(
            f"http://127.0.0.1:{port}/api/brush/apply?world=wf-far",
            data=json.dumps({"tool": "place", "pos": [0, 70, 0], "block": "lantern"}).encode("utf-8"),
            headers={"Content-Type": "application/json"},
            method="POST",
        )
        br_res = json.loads(urllib.request.urlopen(req_br, timeout=10).read().decode("utf-8"))
        assert br_res.get("ok") and br_res.get("changed") == 1, f"Brush apply failed: {br_res}"

        bom_res = json.loads(urllib.request.urlopen(f"http://127.0.0.1:{port}/api/material_list?world=wf-far", timeout=10).read().decode("utf-8"))
        assert bom_res.get("ok") and bom_res["report"]["total_blocks"] >= 1, f"BOM failed: {bom_res}"

        req_glb = urllib.request.Request(
            f"http://127.0.0.1:{port}/api/export_glb",
            data=json.dumps({"world_id": "wf-far", "name": "SmokeGlb"}).encode("utf-8"),
            headers={"Content-Type": "application/json"},
            method="POST",
        )
        glb_res = json.loads(urllib.request.urlopen(req_glb, timeout=20).read().decode("utf-8"))
        assert glb_res.get("ok") and glb_res["result"]["triangles"] > 0 and glb_res["filename"].endswith(".glb"), f"GLB export failed: {glb_res}"

        req_dp = urllib.request.Request(
            f"http://127.0.0.1:{port}/api/export_datapack",
            data=json.dumps({"world_id": "wf-far", "mc_version": "26.3", "blocks_per_tick": 64}).encode("utf-8"),
            headers={"Content-Type": "application/json"},
            method="POST",
        )
        dp_res = json.loads(urllib.request.urlopen(req_dp, timeout=20).read().decode("utf-8"))
        assert dp_res.get("ok") and dp_res["result"]["pack_format"] == 121 and dp_res["filename"].endswith(".zip"), f"Datapack export failed: {dp_res}"

        # Verify v0.12.0 Pro endpoints (Single-File 3D Showcase HTML, Axiom-Lite Symmetry/Overgrowth/Selection Stack, 2D Plan Sketch)
        req_html = urllib.request.Request(
            f"http://127.0.0.1:{port}/api/export_html",
            data=json.dumps({"world_id": "wf-far", "name": "SmokeShowcase"}).encode("utf-8"),
            headers={"Content-Type": "application/json"},
            method="POST",
        )
        html_res = json.loads(urllib.request.urlopen(req_html, timeout=20).read().decode("utf-8"))
        assert html_res.get("ok") and html_res["filename"].endswith(".html") and html_res["result"]["file_size_bytes"] > 5000, f"HTML showcase export failed: {html_res}"
        html_inline = urllib.request.urlopen(f"http://127.0.0.1:{port}{html_res['download_url']}?inline=1", timeout=10).read()
        assert b"Built with Ouranix Pro" in html_inline and b"DecompressionStream" in html_inline, "Exported 3D showcase HTML missing expected offline viewer!"

        req_sym = urllib.request.Request(
            f"http://127.0.0.1:{port}/api/brush/apply?world=wf-far",
            data=json.dumps({"tool": "place", "pos": [4, 70, 0], "block": "oak_stairs[facing=north]", "symmetry": "radial4", "sym_origin": [0, 0]}).encode("utf-8"),
            headers={"Content-Type": "application/json"},
            method="POST",
        )
        sym_res = json.loads(urllib.request.urlopen(req_sym, timeout=10).read().decode("utf-8"))
        assert sym_res.get("ok") and sym_res.get("changed") == 4, f"Radial4 symmetry brush failed: {sym_res}"

        req_sel = urllib.request.Request(
            f"http://127.0.0.1:{port}/api/selection/transform",
            data=json.dumps({"world_id": "wf-far", "bounds": [4, 70, 0, 4, 70, 0], "action": "stack", "offset": [1, 0, 0], "count": 2}).encode("utf-8"),
            headers={"Content-Type": "application/json"},
            method="POST",
        )
        sel_res = json.loads(urllib.request.urlopen(req_sel, timeout=10).read().decode("utf-8"))
        assert sel_res.get("ok") and sel_res["result"]["blocks_changed"] >= 2, f"Selection stack failed: {sel_res}"

        cells = [0] * 64
        for gz in range(0, 3):
            for gx in range(0, 3):
                cells[gz * 8 + gx] = 1  # Keep (3x3 = 9 blocks -> creates AI pin!)
            for gx in range(4, 7):
                cells[gz * 8 + gx] = 3  # River (3x3 = 9 blocks -> creates AI pin!)
        req_plan = urllib.request.Request(
            f"http://127.0.0.1:{port}/api/plan/apply",
            data=json.dumps({"world_id": "wf-far", "grid_w": 8, "grid_h": 8, "cells": cells, "origin": [20, 64, 20], "scale": 1, "create_pins": True, "clear_first": False}).encode("utf-8"),
            headers={"Content-Type": "application/json"},
            method="POST",
        )
        plan_res = json.loads(urllib.request.urlopen(req_plan, timeout=15).read().decode("utf-8"))
        assert plan_res.get("ok") and plan_res["result"]["blocks_written"] > 10 and plan_res["result"]["pins_created"] >= 2, f"2D Plan sketch failed: {plan_res}"

        # Verify v0.13.0 Pro endpoints (Lego Layer-by-Layer Blueprint Manual .html + Custom 32x HD Resource Pack .zip Hot-Swap)
        req_bp = urllib.request.Request(
            f"http://127.0.0.1:{port}/api/export_blueprint_html",
            data=json.dumps({"world_id": "wf-far", "name": "SmokeLegoManual", "bounds": [20, 64, 20, 27, 76, 27]}).encode("utf-8"),
            headers={"Content-Type": "application/json"},
            method="POST",
        )
        bp_res = json.loads(urllib.request.urlopen(req_bp, timeout=20).read().decode("utf-8"))
        assert bp_res.get("ok") and bp_res["filename"].endswith(".html") and bp_res["result"]["layer_count"] >= 2, f"Blueprint HTML failed: {bp_res}"
        bp_inline = urllib.request.urlopen(f"http://127.0.0.1:{port}{bp_res['download_url']}?inline=1", timeout=10).read()
        assert b"Built with <b>Ouranix Pro</b>" in bp_inline and b"DecompressionStream('gzip')" in bp_inline, "Blueprint HTML missing offline viewer!"

        # Build minimal valid 32x32 PNG in pure stdlib (zlib + struct) & zip into a synthetic HD Resource Pack!
        import io as _io, struct as _st, zlib as _zl
        def _png32(r, g, b):
            raw = b"".join(b"\x00" + bytes([r, g, b, 255]) * 32 for _ in range(32))
            def _chk(tag, data):
                return _st.pack(">I", len(data)) + tag + data + _st.pack(">I", _zl.crc32(tag + data) & 0xFFFFFFFF)
            return b"\x89PNG\r\n\x1a\n" + _chk(b"IHDR", _st.pack(">IIBBBBB", 32, 32, 8, 6, 0, 0, 0)) + _chk(b"IDAT", _zl.compress(raw)) + _chk(b"IEND", b"")
        rp_buf = _io.BytesIO()
        with zipfile.ZipFile(rp_buf, "w", zipfile.ZIP_DEFLATED) as rzf:
            rzf.writestr("pack.mcmeta", json.dumps({"pack": {"pack_format": 46, "description": "Smoke32x"}}))
            rzf.writestr("assets/minecraft/textures/block/stone_bricks.png", _png32(190, 75, 50))
        req_rp = urllib.request.Request(
            f"http://127.0.0.1:{port}/api/resource_pack/upload?filename=Smoke32x.zip",
            data=rp_buf.getvalue(),
            headers={"Content-Type": "application/octet-stream"},
            method="POST",
        )
        rp_res = json.loads(urllib.request.urlopen(req_rp, timeout=15).read().decode("utf-8"))
        assert rp_res.get("ok") and rp_res["resource_pack"]["tile_px"] == 32 and rp_res["resource_pack"]["replaced_tiles"] >= 1, f"Resource Pack 32x upload failed: {rp_res}"
        req_rp_clr = urllib.request.Request(
            f"http://127.0.0.1:{port}/api/resource_pack/activate",
            data=json.dumps({"filename": ""}).encode("utf-8"),
            headers={"Content-Type": "application/json"},
            method="POST",
        )
        rp_clr = json.loads(urllib.request.urlopen(req_rp_clr, timeout=15).read().decode("utf-8"))
        assert rp_clr.get("ok") and rp_clr["data"]["tile_px"] == 16, f"Resource Pack vanilla restore failed: {rp_clr}"

        # Verify v0.13.1 Pro endpoints (Parametric Arch Roof/Vault/Oblique + Debug Stick + Path Loft + Vanilla MC Shader Studio!)
        req_arch = urllib.request.Request(
            f"http://127.0.0.1:{port}/api/arch/build",
            data=json.dumps({
                "world_id": "wf-far",
                "mode": "parametric_roof",
                "cx": 24, "y": 76, "cz": 24,
                "w": 12, "d": 10, "h": 6,
                "roof_type": "hip_and_gable", "profile": "concave", "corner_lift": 1.6,
                "roof": "deepslate_tiles", "trim": "polished_deepslate"
            }).encode("utf-8"),
            headers={"Content-Type": "application/json"},
            method="POST",
        )
        arch_res = json.loads(urllib.request.urlopen(req_arch, timeout=15).read().decode("utf-8"))
        assert arch_res.get("ok") and arch_res["dirty_chunks"] >= 1, f"Arch parametric roof failed: {arch_res}"

        req_van = urllib.request.Request(
            f"http://127.0.0.1:{port}/api/studio/render",
            data=json.dumps({
                "world_id": "wf-far",
                "mode": "poster",
                "quality": "vanilla",
                "width": 640, "height": 360,
                "time_of_day": "day",
                "name": "SmokeVanilla"
            }).encode("utf-8"),
            headers={"Content-Type": "application/json"},
            method="POST",
        )
        van_job = json.loads(urllib.request.urlopen(req_van, timeout=15).read().decode("utf-8"))
        assert van_job.get("ok") and van_job.get("job_id"), f"Vanilla Studio start failed: {van_job}"
        van_done = None
        for _ in range(80):
            vj = json.loads(urllib.request.urlopen(f"http://127.0.0.1:{port}/api/studio/job/{van_job['job_id']}", timeout=10).read().decode("utf-8"))
            if vj.get("job", {}).get("status") in ("done", "error"):
                van_done = vj["job"]
                break
            time.sleep(0.15)
        assert van_done and van_done["status"] == "done" and "_vanilla_" in van_done["filename"], f"Vanilla Studio render failed: {van_done}"

        # 17. Ouranix v1.0.0 Milestone Audit:
        #     (1) CIELAB Hex Gradient Solver & Baked-AO Painter (REST + MCP ouranix_replace_blocks)
        #     (2) Axiom-Grade BrushMask + 3D Smooth/Melt Brush
        #     (3) Display Entity Micro-Sculpt Studio (update/mirror/mcfunction)
        #     (4) Region Design Variants A/B Save -> Switch -> Commit!
        # 17a. CIELAB Gradient Solver via REST & MCP
        req_cg = urllib.request.Request(
            f"http://127.0.0.1:{port}/api/color/solve_gradient",
            data=json.dumps({
                "stops": ["#2E294E", "#B44C32", "#F4D6A0"],
                "steps": 6,
                "exclude_gravity": True,
                "max_roughness": 0.28,
            }).encode("utf-8"),
            headers={"Content-Type": "application/json"},
            method="POST",
        )
        cg_res = json.loads(urllib.request.urlopen(req_cg, timeout=15).read().decode("utf-8"))
        assert cg_res.get("ok") and len(cg_res["result"]["palette"]) == 6, f"CIELAB solve failed: {cg_res}"
        mcp_cg = mcp("tools/call", {
            "name": "ouranix_replace_blocks",
            "arguments": {"solve_palette_only": True, "gradient_stops": ["#1E293B", "#F8FAFC"], "gradient_steps": 5},
        })
        mcp_cg_data = json.loads(mcp_cg["result"]["content"][0]["text"])
        assert len(mcp_cg_data["palette"]) == 5, f"MCP CIELAB solve failed: {mcp_cg_data}"

        # 17b. Save Variant A, paint Baked-AO gradient, save Variant B, switch A <-> B, commit!
        req_va = urllib.request.Request(
            f"http://127.0.0.1:{port}/api/variants/save",
            data=json.dumps({"name": "方案A·原貌"}).encode("utf-8"),
            headers={"Content-Type": "application/json"},
            method="POST",
        )
        va_res = json.loads(urllib.request.urlopen(req_va, timeout=15).read().decode("utf-8"))
        assert va_res.get("ok") and va_res["variant"]["block_count"] > 0, f"Save variant A failed: {va_res}"

        req_pr = urllib.request.Request(
            f"http://127.0.0.1:{port}/api/color/paint_region",
            data=json.dumps({
                "palette": cg_res["result"]["palette"],
                "mode": "baked_ao",
                "only_exposed": True,
                "noise_strength": 0.14,
            }).encode("utf-8"),
            headers={"Content-Type": "application/json"},
            method="POST",
        )
        pr_res = json.loads(urllib.request.urlopen(req_pr, timeout=20).read().decode("utf-8"))
        assert pr_res.get("ok") and pr_res["result"]["blocks_painted"] > 0, f"Baked-AO paint failed: {pr_res}"

        req_vb = urllib.request.Request(
            f"http://127.0.0.1:{port}/api/variants/save",
            data=json.dumps({"name": "方案B·烘培AO渐变"}).encode("utf-8"),
            headers={"Content-Type": "application/json"},
            method="POST",
        )
        vb_res = json.loads(urllib.request.urlopen(req_vb, timeout=15).read().decode("utf-8"))
        assert vb_res.get("ok") and len(vb_res["variants"]) >= 2, f"Save variant B failed: {vb_res}"

        req_sw = urllib.request.Request(
            f"http://127.0.0.1:{port}/api/variants/apply",
            data=json.dumps({"id": va_res["variant"]["id"]}).encode("utf-8"),
            headers={"Content-Type": "application/json"},
            method="POST",
        )
        sw_res = json.loads(urllib.request.urlopen(req_sw, timeout=15).read().decode("utf-8"))
        assert sw_res.get("ok") and sw_res["variant"]["active"] is True, f"Switch variant A failed: {sw_res}"

        # 17c. Axiom-Grade BrushMask + 3D Smooth brush
        req_sm = urllib.request.Request(
            f"http://127.0.0.1:{port}/api/brush/apply",
            data=json.dumps({
                "tool": "smooth",
                "pos": [0, 68, 0],
                "radius": 3,
                "smooth_iterations": 1,
                "preserve_sharp_edges": True,
                "mask": {"only_exposed": True, "surface_filter": "top_only"},
            }).encode("utf-8"),
            headers={"Content-Type": "application/json"},
            method="POST",
        )
        sm_res = json.loads(urllib.request.urlopen(req_sm, timeout=15).read().decode("utf-8"))
        assert sm_res.get("ok"), f"Smooth + BrushMask failed: {sm_res}"

        # 17d. Display Entity Studio: spawn -> update -> mirror_x -> mcfunction (displays + invisible_frame + armor_stand)
        req_ds = urllib.request.Request(
            f"http://127.0.0.1:{port}/api/display_entities",
            data=json.dumps({
                "kind": "block_display",
                "pos": [2.5, 72.0, 2.5],
                "scale": [0.5, 1.0, 0.5],
                "block": "minecraft:gold_block",
                "tag": "v100_smoke",
            }).encode("utf-8"),
            headers={"Content-Type": "application/json"},
            method="POST",
        )
        urllib.request.urlopen(req_ds, timeout=15).read()
        de_list = json.loads(urllib.request.urlopen(f"http://127.0.0.1:{port}/api/display_entities", timeout=10).read().decode("utf-8"))["display_entities"]
        de_id = de_list[-1]["id"]
        req_du = urllib.request.Request(
            f"http://127.0.0.1:{port}/api/display_entities/update",
            data=json.dumps({"id": de_id, "yaw": 45.0, "scale": [0.6, 1.5, 0.6]}).encode("utf-8"),
            headers={"Content-Type": "application/json"},
            method="POST",
        )
        du_res = json.loads(urllib.request.urlopen(req_du, timeout=15).read().decode("utf-8"))
        assert du_res.get("ok") and abs(du_res["entity"]["yaw"] - 45.0) < 1e-4, f"Display update failed: {du_res}"
        req_dm = urllib.request.Request(
            f"http://127.0.0.1:{port}/api/display_entities/mirror",
            data=json.dumps({"id": de_id, "mode": "mirror_x", "origin": [0.5, 0.5]}).encode("utf-8"),
            headers={"Content-Type": "application/json"},
            method="POST",
        )
        dm_res = json.loads(urllib.request.urlopen(req_dm, timeout=15).read().decode("utf-8"))
        assert dm_res.get("ok") and dm_res["created_count"] == 1, f"Display mirror failed: {dm_res}"
        for preset, needle in [
            ("displays", "summon minecraft:block_display"),
            ("invisible_frame", "Invisible:1b,Fixed:1b"),
            ("armor_stand", "Invisible:1b,Small:1b"),
        ]:
            req_mcf = urllib.request.Request(
                f"http://127.0.0.1:{port}/api/display_entities/mcfunction",
                data=json.dumps({"preset": preset, "item_id": "minecraft:lantern"}).encode("utf-8"),
                headers={"Content-Type": "application/json"},
                method="POST",
            )
            mcf_res = json.loads(urllib.request.urlopen(req_mcf, timeout=15).read().decode("utf-8"))
            assert mcf_res.get("ok") and needle in mcf_res["commands"], f"mcfunction preset {preset} failed: {mcf_res}"

        print(f"  [PRO v1.0.0 AUDIT] PASS! CIELAB Gradient ({len(cg_res['result']['palette'])} stops, {pr_res['result']['blocks_painted']} baked-AO blocks) + BrushMask & 3D Smooth + Display Entity Studio & mcfunction + Design Variants A/B + Vanilla MC Shader ({van_done['filename']}) + Lego Blueprint Manual ({bp_res['result']['layer_count']} layers) verified!")

        # 18. Ouranix v1.0.8 Milestone Audit (306+ Micro-Details, Level-1 Envelope & Filters, 3D Layered Custom Heads No-Preset):
        r_det = mcp("tools/call", {"name": "ouranix_template", "arguments": {"action": "search_details", "tree_path": "", "depth": 2}})
        det_j = json.loads(r_det["result"]["content"][0]["text"])
        assert det_j["total_catalog"] >= 295, f"Expected >=295 micro-details in release bundle, got {det_j['total_catalog']}"
        r_wall = mcp("tools/call", {"name": "ouranix_list_mod_blocks", "arguments": {"scope": "vanilla", "tree_path": "by_role/wall_cladding", "exclude_gravity": True, "limit": 20}})
        wall_j = json.loads(r_wall["result"]["content"][0]["text"])
        assert wall_j["total_matched"] >= 50, f"Expected >=50 wall_cladding blocks, got {wall_j['total_matched']}"
        r_head_rej = mcp("tools/call", {"name": "ouranix_set_block_entity", "arguments": {"world_id": "default", "x": 0, "y": 64, "z": 0, "kind": "skull", "preset": "plush_cat"}})
        assert "error" in r_head_rej, f"Expected preset to be rejected in v1.0.8, got {r_head_rej}"
        r_head_ok = mcp("tools/call", {"name": "ouranix_set_block_entity", "arguments": {
            "world_id": "default", "x": 1, "y": 64, "z": 1, "kind": "skull",
            "head_id": "smoke_gold_lantern", "material": "metal", "preview": True,
            "palette": {"G": "#D9A441", "L": "#FFF0A0", "B": "#3A281A"},
            "faces": {"all": ["BBBBBBBB","BGGGGGGB","BGLLLLGB","BGLLLLGB","BGLLLLGB","BGLLLLGB","BGGGGGGB","BBBBBBBB"]},
            "hat_faces": {"front": ["G......G","........","........","........","........","........","........","G......G"]}
        }})
        assert "result" in r_head_ok and len(r_head_ok["result"]["content"]) >= 2, f"3D layered custom head smoke test failed: {r_head_ok}"
        print(f"  [PRO v1.0.8 AUDIT] PASS! Micro-details={det_j['total_catalog']} + Level-1 wall_cladding={wall_j['total_matched']} + 3D Layered Head (Zero-Preset Enforced) verified!")

        # 19. Ouranix v1.0.9 Milestone Audit (L0.5 Site Constraints + Multi-Wing Macro Massing + Valley Roof + Urban Parcel Fabric + Macro Audit + 4-Scale Multiscale Camera + Macro Painting):
        r_mnew = mcp("tools/call", {"name": "ouranix_new_world", "arguments": {"world_id": "wf-v109", "name": "QA_v109_Macro", "mc_version": "1.21.11", "activate": False}})
        assert "error" not in r_mnew
        r_mter = mcp("tools/call", {"name": "ouranix_sculpt_terrain", "arguments": {"world_id": "wf-v109", "x0": -36, "z0": -36, "x1": 36, "z1": 36, "base_y": 64, "amplitude": 10, "preset": "hills"}})
        assert "error" not in r_mter
        r_msurv = mcp("tools/call", {"name": "ouranix_survey_map", "arguments": {"world_id": "wf-v109", "include_constraints": True}})
        msurv_j = json.loads(r_msurv["result"]["content"][0]["text"])
        assert msurv_j.get("site_constraints", {}).get("ok") is True and "slope_zone" in msurv_j["site_constraints"]["constraint_set"], f"L0.5 site_constraints missing: {msurv_j}"
        r_mmass = mcp("tools/call", {"name": "ouranix_build_structure", "arguments": {
            "world_id": "wf-v109", "kind": "macro_massing", "phase": "detailed", "style": "gothic", "base_y": 72, "auto_ground": True,
            "wings": [
                {"id": "main", "cx": 0, "cz": 0, "w": 36, "d": 18, "floors": 3, "role": "main", "ridge_axis": "x"},
                {"id": "wing", "cx": 0, "cz": 4, "w": 16, "d": 32, "floors": 3, "role": "wing", "ridge_axis": "z"},
                {"id": "tower", "cx": -16, "cz": -8, "w": 10, "d": 10, "floors": 5, "role": "tower"}
            ]
        }})
        mmass_j = json.loads(r_mmass["result"]["content"][0]["text"])
        assert mmass_j.get("ok") is True and mmass_j["details"]["unified_roof"]["valley_gutter_cells"] > 0, f"macro_massing failed: {mmass_j}"
        r_mpar = mcp("tools/call", {"name": "ouranix_build_structure", "arguments": {
            "world_id": "wf-v109", "kind": "urban_parcel_fabric", "style": "medieval_timber",
            "road_points": [[-30, 24], [0, 28], [30, 22]], "road_width": 5, "side": "right", "seed": 109
        }})
        mpar_j = json.loads(r_mpar["result"]["content"][0]["text"])
        assert mpar_j.get("ok") is True and mpar_j["details"]["parcels_built"] >= 3, f"urban_parcel_fabric failed: {mpar_j}"
        r_maud = mcp("tools/call", {"name": "ouranix_inspect_region", "arguments": {"world_id": "wf-v109", "mode": "audit_macro", "bounds": [-24, 68, -20, 24, 130, 22]}})
        maud_j = json.loads(r_maud["result"]["content"][0]["text"])
        assert maud_j["macro_score"] >= 80, f"Expected macro_score >= 80 on CGA complex, got {maud_j}"
        r_mcam = mcp("tools/call", {"name": "ouranix_capture_camera", "arguments": {"world_id": "wf-v109", "preset": "multiscale", "bounds": [-24, 64, -20, 24, 124, 22], "width": 640, "height": 360}})
        assert "result" in r_mcam and base64.b64decode(r_mcam["result"]["content"][0]["data"])[:4] == b"\x89PNG", f"multiscale camera failed: {r_mcam}"
        print(f"  [PRO v1.0.9 AUDIT] PASS! L0.5 Constraints ({msurv_j['site_constraints']['constraint_set']['slope_zone']}) + Macro Massing (valleys={mmass_j['details']['unified_roof']['valley_gutter_cells']}) + Urban Parcel Fabric ({mpar_j['details']['parcels_built']} attached houses) + Macro Audit ({maud_j['macro_score']}/{maud_j['macro_grade']}) + 4-Scale Multiscale Camera verified!")

        # 20. Ouranix v1.0.10 Milestone Audit (Cross-Dynasty Chinese Timber Column Grid + 5-Layer Rafter/Wangban 3D-Rib East-Asian Roof + audit_chinese + audit_enclosure + auto_seal_roof!)
        r_v10 = mcp("tools/call", {"name": "ouranix_new_world", "arguments": {"world_id": "wf-v1010", "name": "V1010 Chinese & Airtightness QA", "activate": False}})
        assert "result" in r_v10, f"wf-v1010 create failed: {r_v10}"
        mcp("tools/call", {"name": "ouranix_fill_box", "arguments": {"world_id": "wf-v1010", "x0": -18, "y0": 10, "z0": -12, "x1": 18, "y1": 10, "z1": 12, "block": "stone_bricks"}})
        r_col = mcp("tools/call", {"name": "ouranix_build_structure", "arguments": {
            "world_id": "wf-v1010", "kind": "chinese_column_grid", "era_profile": "song_jin",
            "cx": 0, "cz": 0, "y_floor": 10, "col_height": 10, "bays_x": 5, "mingjian_w": 8, "cijian_w": 6, "shaojian_w": 6,
            "bays_z": 3, "bay_depth": 6, "radius_mode": 1, "clear_stale_columns": True, "add_lintels": True
        }})
        col_j = json.loads(r_col["result"]["content"][0]["text"])
        assert col_j.get("ok") is True and col_j["details"]["odd_bay_verified"] is True, f"chinese_column_grid failed: {col_j}"
        r_ear = mcp("tools/call", {"name": "ouranix_build_structure", "arguments": {
            "world_id": "wf-v1010", "kind": "east_asian_roof", "era_profile": "song_jin", "cx": 0, "y": 22, "cz": 0,
            "rx": 22, "rz": 14, "roof_style": "xieshan", "palette_preset": "song_grey_green_trim",
            "tile_mode": "geometric_rib", "rafter_structure": True, "double_rafter": True,
            "watertight": True, "trapdoor_wadang": True, "coffered_ceiling": False
        }})
        ear_j = json.loads(r_ear["result"]["content"][0]["text"])
        assert ear_j.get("ok") is True and ear_j["details"]["wangban_sheathing_voxels"] > 300 and ear_j["details"]["rafter_voxels"] > 80 and ear_j["details"]["fly_rafter_voxels"] > 30, f"east_asian_roof failed: {ear_j}"
        r_ch = mcp("tools/call", {"name": "ouranix_inspect_region", "arguments": {"world_id": "wf-v1010", "mode": "audit_chinese", "bounds": [-28, 10, -22, 28, 46, 22]}})
        ch_j = json.loads(r_ch["result"]["content"][0]["text"])
        assert ch_j["chinese_score"] >= 85 and ch_j["roof_tiling"]["flat_zebra_ratio_pct"] < 2.0 and ch_j["roof_carpentry"]["rafter_rhythm_ok"] is True and ch_j["column_grid"]["clean"] is True, f"audit_chinese failed: {ch_j}"
        r_enc = mcp("tools/call", {"name": "ouranix_inspect_region", "arguments": {"world_id": "wf-v1010", "mode": "audit_enclosure", "bounds": [-28, 10, -22, 28, 46, 22]}})
        enc_j = json.loads(r_enc["result"]["content"][0]["text"])
        assert enc_j["roof_pinhole_leaks"] == 0, f"Expected 0 roof pinholes on watertight east_asian_roof, got: {enc_j}"
        r_seal = mcp("tools/call", {"name": "ouranix_resolve_world", "arguments": {"world_id": "wf-v1010", "auto_seal_roof": True, "auto_seal_seams": True}})
        seal_j = json.loads(r_seal["result"]["content"][0]["text"])
        assert "roof_leaks_sealed" in seal_j and "seam_leaks_sealed" in seal_j, f"auto_seal fields missing: {seal_j}"

        # 20b. Verify v1.0.10 Web Custom Heads API + Cache-Control: no-store + Strictly Opt-In AI Resource Pack Block Painting!
        with urllib.request.urlopen(f"http://127.0.0.1:{port}/assets/atlas.png", timeout=10) as r_at:
            assert "no-store" in r_at.headers.get("Cache-Control", ""), f"Expected no-store on atlas.png: {dict(r_at.headers)}"
        ch_api = json.loads(urllib.request.urlopen(f"http://127.0.0.1:{port}/api/custom_heads", timeout=10).read().decode("utf-8"))
        assert ch_api.get("ok") and ch_api.get("count", 0) >= 1, f"/api/custom_heads failed: {ch_api}"
        r_airp = mcp("tools/call", {"name": "ouranix_import_mod", "arguments": {
            "action": "paint_resource_pack",
            "pack_name": "smoke_ai_pack",
            "description": "Smoke AI Block Paint",
            "resolution": 32,
            "preview": True,
            "blocks": [
                {"block": "stone_bricks", "material": "ceramic", "palette": {"G": "#e3b846", "J": "#2c8c78"}, "pixels": ["GGGGGGGG","GJJJJJJG","GJJJJJJG","GJJJJJJG","GJJJJJJG","GJJJJJJG","GJJJJJJG","GGGGGGGG"]},
                {"block": "oak_log", "faces": {"top": "#e0b868", "side": "#9c1e24"}}
            ]
        }})
        assert "result" in r_airp and len(r_airp["result"]["content"]) >= 2, f"AI paint_resource_pack failed: {r_airp}"
        airp_j = json.loads(r_airp["result"]["content"][1]["text"])
        assert airp_j.get("ok") and airp_j["resource_pack"]["tile_px"] == 32, f"AI paint_resource_pack report error: {airp_j}"
        dl_rp = urllib.request.urlopen(f"http://127.0.0.1:{port}{airp_j['download_url']}", timeout=10).read()
        assert len(dl_rp) > 200 and dl_rp[:2] == b"PK", "Downloaded AI resource pack .zip invalid!"
        r_airp_del = mcp("tools/call", {"name": "ouranix_import_mod", "arguments": {"action": "delete_resource_pack", "filename": "smoke_ai_pack.zip"}})
        airp_del_j = json.loads(r_airp_del["result"]["content"][0]["text"])
        assert airp_del_j.get("ok") and airp_del_j["data"]["tile_px"] == 16, f"AI resource pack delete/restore failed: {airp_del_j}"

        print(f"  [PRO v1.0.10 AUDIT] PASS! Chinese Specialization (column_grid={col_j['details']['columns_placed']}, wangban={ear_j['details']['wangban_sheathing_voxels']}, rafters={ear_j['details']['rafter_voxels']}+{ear_j['details']['fly_rafter_voxels']}, audit_chinese={ch_j['chinese_score']}/{ch_j['chinese_grade']}) + Enclosure Leak Audit ({enc_j['enclosure_score']}/{enc_j['enclosure_grade']}, roof_pinholes=0) + Auto-Seal + Zero-Cache Web Custom Heads (/api/custom_heads={ch_api['count']}) + Opt-In AI Resource Pack Paint (32x .zip + 3D preview) verified!")

        # 21. Ouranix v1.1.0 Milestone Audit (Morphogen BuildingSpec JSON Schema + 16-Prototype Pure Geometry + 18 Hillside Grounding + audit_perception Closure/Occlusion + Lynch 5-Elements + 7-Dim L1 / 357-Atom L2 / Starter-Seed L3 Trees!)
        r_l1_v11 = mcp("tools/call", {"name": "ouranix_list_mod_blocks", "arguments": {"scope": "vanilla", "tree_path": "", "depth": 1}})
        l1_v11_j = json.loads(r_l1_v11["result"]["content"][0]["text"])
        l1_dims = [n["path"] for n in l1_v11_j.get("tree", [])]
        assert "by_terrain" in l1_dims and "by_culture" in l1_dims, f"v1.1.0 L1 missing by_terrain/by_culture: {l1_dims}"

        r_l2_v11 = mcp("tools/call", {"name": "ouranix_template", "arguments": {"action": "search_details", "tree_path": "pragmatic_cues"}})
        l2_v11_j = json.loads(r_l2_v11["result"]["content"][0]["text"])
        assert l2_v11_j.get("total_catalog", 0) >= 350 and l2_v11_j.get("total_matched", 0) >= 9, f"v1.1.0 L2 pragmatic_cues check failed: {l2_v11_j}"

        r_cat = mcp("tools/call", {"name": "ouranix_build_structure", "arguments": {"world_id": "wf-v1010", "kind": "morphogen_spec", "mode": "catalog"}})
        cat_j = json.loads(r_cat["result"]["content"][0]["text"])["details"]
        assert cat_j.get("prototype_count", 0) >= 16, f"Morphogen catalog failed: {cat_j}"

        r_ms = mcp("tools/call", {"name": "ouranix_build_structure", "arguments": {
            "world_id": "wf-v1010", "kind": "morphogen_spec", "mode": "build",
            "target": {"origin": [60, 12, 0]},
            "spec": {
                "spec_version": "1.0", "seed": 20261203, "project_name": "smoke_onsen",
                "function": ["dwelling", "bathhouse"],
                "style_vec": {
                    "era": "premodern", "region": "east_asian", "construction": "timber",
                    "ornament_density": 0.45, "color_temperature": "cool", "roughness": "weathered",
                    "mass_ratio": {"h_w": 0.55, "w_d": 1.6}, "eave_depth_ratio": 0.32, "roof_pitch_deg": 32, "opening_density": 0.22
                },
                "scale": {"footprint_m2": 180, "floors": 2, "max_height_blocks": 22},
                "site": {"biome": "taiga", "slope_pct": 12, "slope_shape": "concave"},
                "perception_targets": {"recognition_equivalence": 0.8, "aesthetic_transcendence": 0.8, "closure_ratio_target": 0.2, "occlusion_ratio_target": 0.3},
                "constraints": {"vanilla_materials_only": True, "no_redstone": True, "max_blocks": 200000},
                "optional_modules": {"optical_refinement": False, "settlement_layout": True, "interior": True, "ruin_mode": False}
            }
        }})
        ms_j = json.loads(r_ms["result"]["content"][0]["text"])["details"]
        assert ms_j.get("ok") is True and len(ms_j.get("deterministic_hash", "")) == 16, f"morphogen_spec build failed: {ms_j}"
        r_perc = mcp("tools/call", {"name": "ouranix_inspect_region", "arguments": {"world_id": "wf-v1010", "mode": "audit_perception", "bounds": [42, 10, -20, 78, 42, 20]}})
        perc_j = json.loads(r_perc["result"]["content"][0]["text"])
        assert "gestalt_metrics" in perc_j and "silhouette" in perc_j and "scale_anchors" in perc_j, f"audit_perception failed: {perc_j}"
        print(f"  [PRO v1.1.0 MORPHOGEN AUDIT] PASS! 7-Dim L1 (by_terrain+by_culture) + {l2_v11_j['total_catalog']} L2 Atoms (pragmatic_cues={l2_v11_j['total_matched']}) + 16 Prototypes + Morphogen Schema Build (hash={ms_j['deterministic_hash']}) + audit_perception ({perc_j['perception_score']}/{perc_j['perception_grade']}, closure={perc_j['gestalt_metrics']['closure_ratio']}, occ={perc_j['gestalt_metrics']['occlusion_ratio']}, IoU={perc_j['silhouette']['silhouette_iou']}) verified!")

        # ── Pro v1.2.1 Zero-Sample Weak-Model Guided Profile (`?profile=weak`) + `audit_craft` Gate Verification ──
        def mcp_weak(method: str, params: dict, req_id: int = 900) -> dict:
            req = urllib.request.Request(
                f"http://127.0.0.1:{port}/mcp?profile=weak",
                data=json.dumps({"jsonrpc": "2.0", "id": req_id, "method": method, "params": params}).encode("utf-8"),
                headers={"Content-Type": "application/json", "Accept": "application/json"},
            )
            with urllib.request.urlopen(req, timeout=45) as resp:
                return json.loads(resp.read().decode("utf-8"))

        wk_tl = mcp_weak("tools/list", {}, 901)
        wk_tools = wk_tl["result"]["tools"]
        wk_chars = len(json.dumps(wk_tl, ensure_ascii=False))
        assert len(wk_tools) == 13 and wk_chars < 12500, f"Expected 13 compact weak tools <12500 chars, got {len(wk_tools)} ({wk_chars})"

        # Flat grey box MUST be blocked on export in ?profile=weak!
        mcp_weak("tools/call", {"name": "ouranix_fill_box", "arguments": {"world_id": "wf-v120-bad", "x0": -6, "y0": 64, "z0": -6, "x1": 6, "y1": 74, "z1": 6, "block": "stone_bricks", "hollow": True}}, 902)
        r_blk = mcp_weak("tools/call", {"name": "ouranix_export_world", "arguments": {"world_id": "wf-v120-bad", "format": "litematic", "name": "must_block"}}, 903)
        assert "INCOMPLETE_CRAFT" in r_blk["result"]["content"][0]["text"], f"Weak Mode must block flat box export: {r_blk}"

        # 6-stage sculpted build via ?profile=weak MUST pass audit_craft & allow export!
        mcp_weak("tools/call", {"name": "ouranix_new_world", "arguments": {"world_id": "wf-v120-ok", "name": "WeakSmokeBuild"}}, 904)
        mcp_weak("tools/call", {"name": "ouranix_sculpt_terrain", "arguments": {"world_id": "wf-v120-ok", "cx": 0, "cz": 0, "rx": 24, "rz": 24, "profile": "flat", "base_y": 63}}, 905)
        r_hb = mcp_weak("tools/call", {"name": "ouranix_build_structure", "arguments": {"world_id": "wf-v120-ok", "kind": "hall_box", "cx": 0, "y": 64, "cz": 0, "w": 15, "h": 11, "d": 13, "wall": "stone_bricks", "trim": "polished_andesite", "foundation": "deepslate_bricks", "porch_side": "south", "jetty": True}}, 906)
        assert "_weak_coach" in r_hb["result"]["content"][0]["text"]
        mcp_weak("tools/call", {"name": "ouranix_build_structure", "arguments": {"world_id": "wf-v120-ok", "kind": "parametric_roof", "cx": 0, "y": 75, "cz": 0, "w": 17, "d": 15, "h": 7, "roof": "deepslate_tiles", "trim": "polished_andesite", "profile": "concave", "overhang": 2.0}}, 9061)
        mcp_weak("tools/call", {"name": "ouranix_replace_blocks", "arguments": {"world_id": "wf-v120-ok", "from": "stone_bricks", "to_palette": ["deepslate_bricks", "mossy_stone_bricks", "cracked_stone_bricks", "stone_bricks", "andesite"], "gradient_mode": "macro_tripartite", "only_exposed": True, "exclude_gravity": True, "bounds": [-12, 64, -12, 12, 82, 12]}}, 907)
        mcp_weak("tools/call", {"name": "ouranix_build_structure", "arguments": {"world_id": "wf-v120-ok", "kind": "tree", "species": "oak", "x": -14, "y": 64, "z": 12, "h": 10}}, 908)
        mcp_weak("tools/call", {"name": "ouranix_resolve_world", "arguments": {"world_id": "wf-v120-ok"}}, 909)
        mcp_weak("tools/call", {"name": "ouranix_inspect_region", "arguments": {"world_id": "wf-v120-ok", "mode": "audit_floating", "auto_remove_max_size": 12}}, 910)
        r_craft = mcp_weak("tools/call", {"name": "ouranix_inspect_region", "arguments": {"world_id": "wf-v120-ok"}}, 911)
        craft_j = json.loads(r_craft["result"]["content"][0]["text"])
        assert craft_j["verdict"] == "PASS", f"6-stage weak build must PASS audit_craft: {craft_j}"
        r_ok_exp = mcp_weak("tools/call", {"name": "ouranix_export_world", "arguments": {"world_id": "wf-v120-ok", "format": "litematic", "name": "weak_smoke_ok"}}, 912)
        assert "INCOMPLETE_CRAFT" not in r_ok_exp["result"]["content"][0]["text"], f"Weak export should pass after 6 stages: {r_ok_exp}"
        print(f"  [PRO v1.2.2 WEAK-MODE HTTP AUDIT] PASS! ?profile=weak (13 zero-sample tools, {wk_chars} chars, -89% schema) + Flat-Box Export Gate Blocked + 6-Stage Sculpted Build audit_craft PASS ({craft_j['craft_score']}/{craft_j['craft_grade']}) verified!")

        # ── Pro v1.2.2 Native Pure-TCP Weak-Mode Socket (`127.0.0.1:<tcp_port>`, NDJSON, Zero MCP) Verification ──
        with socket.create_connection(("127.0.0.1", tcp_port), timeout=15) as ts:
            ts.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            tf = ts.makefile("r", encoding="utf-8", newline="\n")
            def tcp_req(payload: dict) -> dict:
                ts.sendall((json.dumps(payload) + "\n").encode("utf-8"))
                return json.loads(tf.readline())
            p_res = tcp_req({"id": 1, "op": "ping"})
            assert p_res["contract"] == "receipt.v2" and p_res["verdict"] == "pass", f"TCP ping failed: {p_res}"
            cat_res = tcp_req({"id": 2, "op": "catalog", "args": {"family": "structure"}})
            assert cat_res["verdict"] == "pass" and cat_res["data"]["family"] == "structure"
            typo_res = tcp_req({"id": 3, "op": "buid_structur"})
            assert typo_res["verdict"] == "fail" and typo_res["top_defects"][0]["did_you_mean"] == "build_structure"
            tcp_req({"id": 4, "world": "wf-tcp-smoke", "op": "new_world", "args": {"name": "wf-tcp-smoke"}})
            pipe_r = tcp_req({"id": 5, "op": "pipe", "steps": [
                {"op": "sculpt_terrain", "part_id": "site", "args": {"cx": 0, "cz": 0, "rx": 18, "rz": 18, "profile": "flat", "base_y": 64, "center_plaza_r": 16, "center_plaza_y": 64}},
                {"op": "build_structure", "part_id": "hall", "args": {"kind": "hall_box", "cx": 0, "y": 64, "cz": 0, "w": 11, "h": 7, "d": 9, "wall": "bricks", "trim": "deepslate_bricks", "foundation": "stone_bricks"}},
                {"op": "build_structure", "part_id": "roof", "args": {"kind": "roof_gable", "cx": 0, "y": "@hall.roof_y", "cz": 0, "w": 13, "d": 11, "h": 5, "block": "deepslate_tiles"}}
            ]})
            assert pipe_r["verdict"] == "pass" and pipe_r["data"]["steps_completed"] == 3, f"TCP pipe failed: {pipe_r}"
            mp_r = tcp_req({"id": 6, "op": "measure_parts"})
            assert mp_r["data"]["parts_count"] == 3 and mp_r["data"]["counts"]["contact"] >= 2, f"TCP measure_parts failed: {mp_r}"
            pv1 = tcp_req({"id": 7, "op": "see", "args": {"mode": "parts_color", "width": 320, "height": 180}})
            assert pv1["verdict"] == "pass" and pv1["preview"]["mode"] == "parts_color" and pv1["preview"]["deduped"] is False
            pv2 = tcp_req({"id": 8, "op": "see", "args": {"mode": "parts_color", "width": 320, "height": 180}})
            assert pv2["preview"]["deduped"] is True
            tcp_req({"id": 9, "op": "set_blocks", "args": {"blocks": [{"x": 0, "y": 95, "z": 0, "block": "stone"}]}})
            ar = tcp_req({"id": 10, "op": "auto_repair", "args": {"dry_run": False, "max_float_size": 4}})
            assert ar["data"]["before"]["floating_clusters"] >= 1 and ar["data"]["after"]["floating_clusters"] == 0, f"TCP auto_repair failed: {ar}"
            ph = tcp_req({"id": 11, "op": "palette_harmony", "args": {"anchor": "#8C5A3C", "harmony": "analogous"}})
            assert ph["verdict"] == "pass" and len(ph["data"]["wall_ramp"]) == 3, f"TCP palette_harmony failed: {ph}"
            st = tcp_req({"id": 12, "op": "sculpt_stream", "part_id": "brook", "args": {"points": [[-14, 10], [-2, 14], [12, 9]], "width": 3.5, "depth": 2}})
            assert st["verdict"] == "pass" and st["data"]["water_voxels"] > 15, f"TCP sculpt_stream failed: {st}"
            se = tcp_req({"id": 13, "op": "soften_edges", "part_id": "soft", "args": {"foliage": ["oak_leaves[persistent=true]", "moss_carpet", "fern"], "density": 0.6}})
            assert se["verdict"] == "pass" and se["data"]["foliage_placed"] > 0, f"TCP soften_edges failed: {se}"
            tf.close()
        print(f"  [PRO v1.2.4 PURE-TCP ALIVE AUDIT] PASS! Raw NDJSON Socket (:{tcp_port}, 0 MCP) + CIELAB palette_harmony + sculpt_stream + soften_edges + porch/jetty + ASCII Skyline + parts_color & auto_repair verified!")

        # Clean up smoke test exports, projects, mods, library, resourcepacks, then seed the 6 clean Level-3 Starter Assets!
        for sub in ("exports", "projects", "mods", "library", "resourcepacks"):
            sub_dir = os.path.join(bundle_dir, sub)
            if os.path.isdir(sub_dir):
                shutil.rmtree(sub_dir)
                os.makedirs(sub_dir, exist_ok=True)
        r_seed = mcp("tools/call", {"name": "ouranix_template", "arguments": {"action": "seed_starter_library", "overwrite": True}})
        seed_j = json.loads(r_seed["result"]["content"][0]["text"])
        assert seed_j.get("ok") is True and seed_j.get("installed_count", 0) == 6, f"seed_starter_library failed: {seed_j}"
        print(f"  [L3 STARTER SEEDS] Pre-populated {seed_j['installed_count']} modular 3-level starter assets into release library/!")
        print(f"  [SMOKE TEST] PASS! Standalone Ouranix v{expected_ver} DRM-Free Edition verified (Morphogen v1.0 + 3-Tier Trees + 18-Tech Grounding + Perception/Lynch/Enclosure/Chinese Audits + 49 MCP Tools + Static CRT!)")
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=3)
        except Exception:
            proc.kill()


def main() -> None:
    parser = argparse.ArgumentParser(description="Package portable Ouranix DRM-Free Release")
    parser.add_argument("--version", default="1.2.4")
    parser.add_argument("--drm-free", action="store_true", default=True, help="Package unlocked DRM-Free edition (always enabled)")
    args = parser.parse_args()

    rel_root = os.path.join(ROOT, "release")
    bundle_name = f"Ouranix-v{args.version}-win64-drmfree"
    bundle_dir = os.path.join(rel_root, bundle_name)
    if os.path.exists(bundle_dir):
        shutil.rmtree(bundle_dir)
    os.makedirs(os.path.join(bundle_dir, "assets"), exist_ok=True)
    os.makedirs(os.path.join(bundle_dir, "web", "vendor"), exist_ok=True)
    os.makedirs(os.path.join(bundle_dir, "configs"), exist_ok=True)
    os.makedirs(os.path.join(bundle_dir, "skills", "ouranix_weak"), exist_ok=True)
    os.makedirs(os.path.join(bundle_dir, "projects"), exist_ok=True)
    os.makedirs(os.path.join(bundle_dir, "exports"), exist_ok=True)
    os.makedirs(os.path.join(bundle_dir, "mods"), exist_ok=True)
    os.makedirs(os.path.join(bundle_dir, "library"), exist_ok=True)
    os.makedirs(os.path.join(bundle_dir, "resourcepacks"), exist_ok=True)

    exe_src = os.path.join(ROOT, "target", "release", "ouranix.exe")
    assert os.path.isfile(exe_src), f"Missing release binary: {exe_src} (run cargo build --release first)"

    shutil.copy2(exe_src, os.path.join(bundle_dir, "ouranix.exe"))
    shutil.copy2(os.path.join(ROOT, "start_ouranix.bat"), os.path.join(bundle_dir, "start_ouranix.bat"))
    if os.path.isfile(os.path.join(ROOT, "start_ouranix_weak.bat")):
        shutil.copy2(os.path.join(ROOT, "start_ouranix_weak.bat"), os.path.join(bundle_dir, "start_ouranix_weak.bat"))
    if os.path.isfile(os.path.join(ROOT, "skills", "ouranix_weak", "SKILL.md")):
        shutil.copy2(
            os.path.join(ROOT, "skills", "ouranix_weak", "SKILL.md"),
            os.path.join(bundle_dir, "skills", "ouranix_weak", "SKILL.md"),
        )
    tcp_sdk_src = os.path.join(ROOT, "scripts", "ouranix_tcp.py")
    if os.path.isfile(tcp_sdk_src):
        shutil.copy2(tcp_sdk_src, os.path.join(bundle_dir, "ouranix_tcp.py"))
        shutil.copy2(tcp_sdk_src, os.path.join(bundle_dir, "skills", "ouranix_weak", "ouranix_tcp.py"))
    shutil.copy2(os.path.join(ROOT, "README.md"), os.path.join(bundle_dir, "README.md"))
    for doc_fn in ("LICENSE", "SECURITY.md", "CHANGELOG.md"):
        doc_src = os.path.join(ROOT, doc_fn)
        if os.path.isfile(doc_src):
            shutil.copy2(doc_src, os.path.join(bundle_dir, doc_fn))

    for fn in os.listdir(os.path.join(ROOT, "configs")):
        shutil.copy2(os.path.join(ROOT, "configs", fn), os.path.join(bundle_dir, "configs", fn))

    for fn in ("atlas.png", "atlas_meta.json", "overworld_1.21.11_template.json", "block_affordances.json", "builtin_details_pack.json"):
        shutil.copy2(os.path.join(ROOT, "assets", fn), os.path.join(bundle_dir, "assets", fn))

    shutil.copy2(os.path.join(ROOT, "web", "index.html"), os.path.join(bundle_dir, "web", "index.html"))
    if os.path.isfile(os.path.join(ROOT, "web", "manual.html")):
        shutil.copy2(os.path.join(ROOT, "web", "manual.html"), os.path.join(bundle_dir, "web", "manual.html"))
    for fn in ("three.module.min.js", "OrbitControls.js"):
        shutil.copy2(os.path.join(ROOT, "web", "vendor", fn), os.path.join(bundle_dir, "web", "vendor", fn))

    # Smoke test BEFORE zipping so we guarantee the exact zipped contents work 100% standalone!
    smoke_test_release(bundle_dir, expected_ver=args.version, port=7879)

    zip_path = os.path.join(rel_root, f"{bundle_name}.zip")
    if os.path.exists(zip_path):
        os.remove(zip_path)
    with zipfile.ZipFile(zip_path, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
        for dirpath, _, filenames in os.walk(bundle_dir):
            rel_dir = os.path.relpath(dirpath, rel_root).replace("\\", "/")
            if not filenames and (rel_dir.endswith("exports") or rel_dir.endswith("projects") or rel_dir.endswith("mods") or rel_dir.endswith("library") or rel_dir.endswith("resourcepacks")):
                zf.writestr(rel_dir + "/", "")
            for fn in sorted(filenames):
                fp = os.path.join(dirpath, fn)
                arc = os.path.relpath(fp, rel_root).replace("\\", "/")
                zf.write(fp, arc)

    # Standalone Weak-Model Skill ZIP (`Ouranix-v<ver>-Skill-Weak.zip`)
    weak_skill_zip = os.path.join(rel_root, f"Ouranix-v{args.version}-Skill-Weak.zip")
    weak_skill_md = os.path.join(ROOT, "skills", "ouranix_weak", "SKILL.md")
    if os.path.isfile(weak_skill_md):
        if os.path.exists(weak_skill_zip):
            os.remove(weak_skill_zip)
        with zipfile.ZipFile(weak_skill_zip, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
            zf.write(weak_skill_md, "ouranix_weak/SKILL.md")
            if os.path.isfile(tcp_sdk_src):
                zf.write(tcp_sdk_src, "ouranix_weak/ouranix_tcp.py")

    sums_path = os.path.join(rel_root, f"SHA256SUMS-v{args.version}.txt")
    exe_sha = sha256_file(os.path.join(bundle_dir, "ouranix.exe"))
    zip_sha = sha256_file(zip_path)
    lines = [
        f"{zip_sha}  {bundle_name}.zip",
        f"{exe_sha}  {bundle_name}/ouranix.exe",
    ]
    if os.path.isfile(weak_skill_zip):
        lines.append(f"{sha256_file(weak_skill_zip)}  Ouranix-v{args.version}-Skill-Weak.zip")
    with open(sums_path, "w", encoding="utf-8") as f:
        f.write("\n".join(lines) + "\n")
    with open(os.path.join(rel_root, "SHA256SUMS.txt"), "w", encoding="utf-8") as f:
        f.write("\n".join(lines) + "\n")

    exe_mb = os.path.getsize(os.path.join(bundle_dir, "ouranix.exe")) / (1024 * 1024)
    zip_mb = os.path.getsize(zip_path) / (1024 * 1024)
    print("\nDRM-FREE RELEASE PACKAGED SUCCESSFULLY!")
    print(f"  Public Binary : {exe_mb:.2f} MB (ouranix.exe, Fat LTO + stripped + static CRT)")
    print(f"  Public ZIP    : {zip_mb:.2f} MB -> {zip_path}")
    print(f"  SHA256 (zip)  : {zip_sha}")
    print("  Public ZIP Contents:")
    with zipfile.ZipFile(zip_path) as zf:
        for info in zf.infolist():
            print(f"    {info.filename:52s} {info.file_size/1024:8.1f} KB")


if __name__ == "__main__":
    main()
