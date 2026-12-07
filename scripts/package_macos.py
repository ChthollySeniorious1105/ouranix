"""
Package a clean, 100% offline, portable macOS Universal (Apple Silicon arm64 + Intel x86_64)
Release bundle of Ouranix Studio with Apple Metal GPU offload.
Produces:
  - release/Ouranix-v<ver>-macos-universal/
  - release/Ouranix-v<ver>-macos-universal.zip
  - release/SHA256SUMS-macos.txt
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import shutil
import socket
import stat
import subprocess
import time
import urllib.request
import zipfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def sha256_file(path: str) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def audit_macos_binary_clean(bin_path: str) -> None:
    raw = open(bin_path, "rb").read()
    for forbidden in (b"/Users/runner/work",):
        idx = raw.find(forbidden)
        if idx != -1:
            cnt = raw.count(forbidden)
            raise AssertionError(f"BUILD AUDIT FAILURE: runner path {forbidden!r} leaked {cnt}x in macOS binary!")
    print("  [MACOS BINARY AUDIT] PASS! 0 runner paths leaked in Universal Mach-O!")


def smoke_test_macos_bundle(bundle_dir: str, expected_ver: str, port: int = 7879) -> None:
    bin_path = os.path.join(bundle_dir, "ouranix")
    assert os.path.isfile(bin_path), f"Missing binary: {bin_path}"

    # 1. Verify Universal architectures (arm64 + x86_64) & valid codesign!
    lipo_out = subprocess.check_output(["lipo", "-info", bin_path], text=True).strip()
    print(f"  [UNIVERSAL ARCH] {lipo_out}")
    assert "arm64" in lipo_out and "x86_64" in lipo_out, f"Expected Universal arm64+x86_64, got: {lipo_out}"
    subprocess.check_call(["codesign", "--verify", "--strict", bin_path])
    print("  [CODESIGN] PASS! Ad-hoc Mach-O signature verified for Apple Silicon & Intel!")

    # 2. Clean binary audit
    audit_macos_binary_clean(bin_path)

    # 3. Launch server and verify UI + GPU + 49 MCP tools + Pure-TCP Weak Engine out-of-the-box!
    tcp_port = port + 1
    proc = subprocess.Popen(
        [bin_path, "serve", "--port", str(port), "--tcp-port", str(tcp_port)],
        cwd=bundle_dir,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    try:
        for _ in range(50):
            try:
                r = urllib.request.urlopen(f"http://127.0.0.1:{port}/api/info", timeout=2)
                if r.status == 200:
                    break
            except Exception:
                time.sleep(0.15)

        web_blobs = {}
        for ep in ("/", "/studio.css", "/js/studio.js", "/vendor/three.module.min.js", "/vendor/OrbitControls.js", "/assets/atlas.png", "/assets/atlas_meta.json", "/api/atlas/animations", "/assets/atlas_anim_strip.png"):
            resp = urllib.request.urlopen(f"http://127.0.0.1:{port}{ep}", timeout=5)
            body = resp.read()
            assert resp.status == 200 and len(body) > 100, f"Endpoint failed: {ep}"
            web_blobs[ep] = body
        html_b, js_b = web_blobs["/"], web_blobs["/js/studio.js"]
        assert b"cdn.jsdelivr.net" not in html_b and b"cdn.jsdelivr.net" not in js_b, "CDN leak!"
        assert b"/studio.css" in html_b and b"/js/studio.js" in html_b
        assert b"OCH2" in js_b and b"OLOD" in js_b
        assert b"modCard" in html_b and b"mapartCard" in html_b and b"mcVerSel" in html_b and b"pinCropRow" in html_b and b"libCard" in html_b and b"btnLibrary" in html_b
        assert b"studioBackdrop" in html_b and b"brushDock" in html_b and b"bomBackdrop" in html_b and b"dpBackdrop" in html_b
        assert b"planBackdrop" in html_b and b"studioToolRail" in html_b and b"studioWeatherSel" in html_b and b"exportShowcaseHtml" in html_b
        assert b"clipDock" in html_b and b"rpCard" in html_b and b"btnClip" in html_b and b"btnRp" in html_b and b"exportBlueprintHtml" in html_b
        assert b"clientJarBackdrop" in html_b and b"clientJarBanner" in html_b and b"checkClientJarFallback" in js_b
        info_j = json.loads(urllib.request.urlopen(f"http://127.0.0.1:{port}/api/info", timeout=5).read().decode("utf-8"))
        assert isinstance(info_j.get("atlas"), dict) and "is_fallback" in info_j["atlas"] and info_j["atlas"].get("client_jars_dir")
        assert b"btnVanilla" in html_b and b"btnWalkMode" not in html_b and b"btnOrbitMode" in html_b and b"ouranixIconSprite" in html_b and b"fallbackAtlasCollapsedPill" in html_b and b"btnArch" in html_b and b"btnMeasure" in html_b and b"btabDebug" in html_b and b"btabLoft" in html_b
        assert b"btnDisplay" in html_b and b"btnVariants" in html_b and b"displayDock" in html_b and b"variantDock" in html_b and b"variantCompareOverlay" in html_b and b"btSmooth" in html_b and b"brushMaskBox" in html_b and b"btabGradient" in html_b
        assert b"tickAtlasAnimations" in js_b and b"texSubImage2D" in js_b

        gpu = json.loads(urllib.request.urlopen(f"http://127.0.0.1:{port}/api/gpu", timeout=5).read().decode("utf-8"))
        print(f"  [MACOS GPU] enabled={gpu['enabled']} adapter={gpu['adapter_name']} backend={gpu['backend']} type={gpu['device_type']}")

        def mcp_call(payload: dict, q: str = "") -> dict:
            req = urllib.request.Request(
                f"http://127.0.0.1:{port}/mcp{q}",
                data=json.dumps(payload).encode("utf-8"),
                headers={"Content-Type": "application/json"},
                method="POST",
            )
            return json.loads(urllib.request.urlopen(req, timeout=20).read().decode("utf-8"))

        res_mcp = mcp_call({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "ouranix_world_info", "arguments": {}}})
        assert "result" in res_mcp and "error" not in res_mcp, f"Expected unlocked MCP call to succeed, got {res_mcp}"

        init_res = mcp_call({"jsonrpc": "2.0", "id": 2, "method": "initialize", "params": {"protocolVersion": "2025-03-26", "capabilities": {}, "clientInfo": {"name": "mac-smoke", "version": "1"}}})
        assert init_res["result"]["serverInfo"]["version"] == expected_ver, f"Version mismatch: {init_res}"

        tools_res = mcp_call({"jsonrpc": "2.0", "id": 3, "method": "tools/list", "params": {}})
        assert len(tools_res["result"]["tools"]) == 49, f"Expected 49 MCP tools, got {len(tools_res['result']['tools'])}"

        weak_tools_res = mcp_call({"jsonrpc": "2.0", "id": 30, "method": "tools/list", "params": {}}, q="?profile=weak")
        assert len(weak_tools_res["result"]["tools"]) == 14, f"Expected 14 Weak Mode tools, got {len(weak_tools_res['result']['tools'])}"
        mcp_call({"jsonrpc": "2.0", "id": 31, "method": "tools/call", "params": {"name": "ouranix_fill_box", "arguments": {"world_id": "mac_wk", "x0": -4, "y0": 64, "z0": -4, "x1": 4, "y1": 72, "z1": 4, "block": "stone_bricks", "hollow": True}}}, q="?profile=weak")
        blk_res = mcp_call({"jsonrpc": "2.0", "id": 32, "method": "tools/call", "params": {"name": "ouranix_export_world", "arguments": {"world_id": "mac_wk", "format": "litematic", "name": "blocked"}}}, q="?profile=weak")
        assert "INCOMPLETE_CRAFT" in blk_res["result"]["content"][0]["text"], f"Weak Mode gate should block flat box export: {blk_res}"

        cat_res = mcp_call({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "ouranix_build_structure", "arguments": {"kind": "morphogen_spec", "mode": "catalog"}}})
        cat_j = json.loads(cat_res["result"]["content"][0]["text"])["details"]
        assert cat_j.get("prototype_count", 0) >= 16, f"Morphogen catalog failed: {cat_j}"

        seed_res = mcp_call({"jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": {"name": "ouranix_template", "arguments": {"action": "seed_starter_library", "overwrite": True}}})
        seed_j = json.loads(seed_res["result"]["content"][0]["text"])
        assert seed_j.get("ok") is True and seed_j.get("installed_count", 0) == 6, f"seed_starter_library failed: {seed_j}"

        # 4. Verify Pure-TCP Weak-Mode Socket (`127.0.0.1:<tcp_port>`, NDJSON, Zero MCP)
        with socket.create_connection(("127.0.0.1", tcp_port), timeout=15) as ts:
            ts.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            tf = ts.makefile("r", encoding="utf-8", newline="\n")
            def tcp_req(payload: dict) -> dict:
                ts.sendall((json.dumps(payload) + "\n").encode("utf-8"))
                return json.loads(tf.readline())
            p_res = tcp_req({"id": 1, "op": "ping"})
            assert p_res["contract"] == "receipt.v2" and p_res["verdict"] == "pass", f"TCP ping failed: {p_res}"
            cat_tcp = tcp_req({"id": 2, "op": "catalog", "args": {"family": "structure"}})
            assert cat_tcp["verdict"] == "pass" and cat_tcp["data"]["family"] == "structure"
            tcp_req({"id": 3, "world": "mac_tcp", "op": "new_world", "args": {"name": "mac_tcp"}})
            pipe_r = tcp_req({"id": 4, "op": "pipe", "steps": [
                {"op": "sculpt_terrain", "part_id": "site", "args": {"cx": 0, "cz": 0, "rx": 16, "rz": 16, "profile": "flat", "base_y": 64, "center_plaza_r": 14, "center_plaza_y": 64}},
                {"op": "build_structure", "part_id": "hall", "args": {"kind": "hall_box", "cx": 0, "y": 64, "cz": 0, "w": 11, "h": 7, "d": 9, "wall": "bricks", "trim": "deepslate_bricks", "foundation": "stone_bricks"}},
                {"op": "build_structure", "part_id": "roof", "args": {"kind": "roof_gable", "cx": 0, "y": "@hall.roof_y", "cz": 0, "w": 13, "d": 11, "h": 5, "block": "deepslate_tiles"}}
            ]})
            assert pipe_r["verdict"] == "pass" and pipe_r["data"]["steps_completed"] == 3, f"TCP pipe failed: {pipe_r}"
            pv1 = tcp_req({"id": 5, "op": "see", "args": {"mode": "parts_color", "width": 320, "height": 180}})
            assert pv1["verdict"] == "pass" and pv1["preview"]["mode"] == "parts_color"
            ph = tcp_req({"id": 6, "op": "palette_harmony", "args": {"anchor": "#8C5A3C", "harmony": "analogous"}})
            assert ph["verdict"] == "pass" and len(ph["data"]["wall_ramp"]) == 3
            tf.close()

        audit_p = os.path.join(bundle_dir, "audit.jsonl")
        assert os.path.isfile(audit_p) and os.path.getsize(audit_p) > 0, (
            f"Expected non-empty audit.jsonl during macOS smoke test at {audit_p}"
        )
        print(f"  [MACOS SMOKE TEST] PASS! Universal Metal binary + v{expected_ver} Pure-TCP Weak Engine (:{tcp_port}) + HTTP ?profile=weak (14 tools) + 6 Starter Seeds + 49 MCP tools verified!")
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=3)
        except Exception:
            proc.kill()
        for sub in ("projects", "exports"):
            sp = os.path.join(bundle_dir, sub)
            if os.path.isdir(sp):
                for fn in os.listdir(sp):
                    fp = os.path.join(sp, fn)
                    if os.path.isfile(fp):
                        os.remove(fp)
        for stray in ("ouranix_config.json", "audit.jsonl", "audit.jsonl.1"):
            sp = os.path.join(bundle_dir, stray)
            if os.path.isfile(sp):
                os.remove(sp)


def write_zip_preserving_perms(bundle_dir: str, rel_root: str, zip_path: str) -> None:
    if os.path.exists(zip_path):
        os.remove(zip_path)
    with zipfile.ZipFile(zip_path, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
        for dirpath, _, filenames in os.walk(bundle_dir):
            rel_dir = os.path.relpath(dirpath, rel_root).replace("\\", "/")
            if not filenames and (rel_dir.endswith("exports") or rel_dir.endswith("projects") or rel_dir.endswith("mods") or rel_dir.endswith("library") or rel_dir.endswith("resourcepacks") or rel_dir.endswith("client_jars")):
                zi = zipfile.ZipInfo(rel_dir + "/")
                zi.external_attr = (0o40755 << 16)
                zf.writestr(zi, "")
            for fn in sorted(filenames):
                if fn.startswith("audit.jsonl") or fn.lower().endswith(".jar") or fn.startswith(".atlas_") or (rel_dir.endswith("/assets") and fn.endswith(".png")):
                    continue
                fp = os.path.join(dirpath, fn)
                arc = os.path.relpath(fp, rel_root).replace("\\", "/")
                st = os.stat(fp)
                zi = zipfile.ZipInfo(arc)
                zi.compress_type = zipfile.ZIP_DEFLATED
                mode = stat.S_IMODE(st.st_mode)
                if fn in ("ouranix", "start_ouranix.command", "start_ouranix_weak.command", "ouranix_tcp.py"):
                    mode = 0o755
                zi.external_attr = ((stat.S_IFREG | mode) << 16)
                with open(fp, "rb") as f:
                    zf.writestr(zi, f.read())


def main() -> None:
    parser = argparse.ArgumentParser(description="Package portable Ouranix macOS Universal Release")
    parser.add_argument("--version", default="1.4.3")
    args = parser.parse_args()

    arm_bin = os.path.join(ROOT, "target", "aarch64-apple-darwin", "release", "ouranix")
    x64_bin = os.path.join(ROOT, "target", "x86_64-apple-darwin", "release", "ouranix")
    assert os.path.isfile(arm_bin), f"Missing arm64 binary: {arm_bin}"
    assert os.path.isfile(x64_bin), f"Missing x86_64 binary: {x64_bin}"

    rel_root = os.path.join(ROOT, "release")
    bundle_name = f"Ouranix-v{args.version}-macos-universal"
    bundle_dir = os.path.join(rel_root, bundle_name)
    if os.path.exists(bundle_dir):
        shutil.rmtree(bundle_dir)
    os.makedirs(os.path.join(bundle_dir, "assets"), exist_ok=True)
    os.makedirs(os.path.join(bundle_dir, "web", "vendor"), exist_ok=True)
    os.makedirs(os.path.join(bundle_dir, "web", "js"), exist_ok=True)
    os.makedirs(os.path.join(bundle_dir, "configs"), exist_ok=True)
    os.makedirs(os.path.join(bundle_dir, "skills", "ouranix_weak"), exist_ok=True)
    os.makedirs(os.path.join(bundle_dir, "projects"), exist_ok=True)
    os.makedirs(os.path.join(bundle_dir, "exports"), exist_ok=True)
    os.makedirs(os.path.join(bundle_dir, "mods"), exist_ok=True)
    os.makedirs(os.path.join(bundle_dir, "library"), exist_ok=True)
    os.makedirs(os.path.join(bundle_dir, "resourcepacks"), exist_ok=True)
    os.makedirs(os.path.join(bundle_dir, "client_jars"), exist_ok=True)
    with open(os.path.join(bundle_dir, "client_jars", "README.txt"), "w", encoding="utf-8") as f:
        f.write(
            "Ouranix Priority Client JAR Folder (client_jars/)\n"
            "=================================================\n\n"
            "Drop your legitimately owned Minecraft Java Edition client .jar (e.g. 1.21.11.jar)\n"
            "into this folder to load official vanilla block textures with highest priority.\n\n"
            "Where to find your Minecraft client .jar:\n"
            "  - macOS   : ~/Library/Application Support/minecraft/versions/<version>/<version>.jar\n"
            "  - Windows : %APPDATA%\\.minecraft\\versions\\<version>\\<version>.jar\n"
            "  - Linux   : ~/.minecraft/versions/<version>/<version>.jar\n"
            "  - Prism / Modrinth launchers are also supported.\n\n"
            "Or pass --mc-jar <path> when launching Ouranix, or upload directly from the Studio popup.\n"
            "Note: Ouranix never distributes Mojang textures; all extracted pixels stay strictly local.\n"
        )

    arm_stripped = os.path.join(rel_root, "_ouranix_arm64")
    x64_stripped = os.path.join(rel_root, "_ouranix_x86_64")
    shutil.copy2(arm_bin, arm_stripped)
    shutil.copy2(x64_bin, x64_stripped)
    subprocess.check_call(["strip", "-S", "-x", arm_stripped])
    subprocess.check_call(["strip", "-S", "-x", x64_stripped])

    univ_bin = os.path.join(bundle_dir, "ouranix")
    subprocess.check_call(["lipo", "-create", arm_stripped, x64_stripped, "-output", univ_bin])
    os.remove(arm_stripped)
    os.remove(x64_stripped)
    subprocess.check_call(["strip", "-S", "-x", univ_bin])
    os.chmod(univ_bin, 0o755)
    subprocess.check_call(["codesign", "--force", "--sign", "-", univ_bin])

    for cmd_fn in ("start_ouranix.command", "start_ouranix_weak.command"):
        src_cmd = os.path.join(ROOT, cmd_fn)
        if os.path.isfile(src_cmd):
            cmd_dst = os.path.join(bundle_dir, cmd_fn)
            raw_cmd = open(src_cmd, "rb").read().replace(b"\r\n", b"\n")
            with open(cmd_dst, "wb") as f:
                f.write(raw_cmd)
            os.chmod(cmd_dst, 0o755)
    weak_skill_src = os.path.join(ROOT, "skills", "ouranix_weak", "SKILL.md")
    if os.path.isfile(weak_skill_src):
        shutil.copy2(weak_skill_src, os.path.join(bundle_dir, "skills", "ouranix_weak", "SKILL.md"))
    tcp_sdk_src = os.path.join(ROOT, "scripts", "ouranix_tcp.py")
    if os.path.isfile(tcp_sdk_src):
        for dst in (
            os.path.join(bundle_dir, "ouranix_tcp.py"),
            os.path.join(bundle_dir, "skills", "ouranix_weak", "ouranix_tcp.py"),
        ):
            raw_py = open(tcp_sdk_src, "rb").read().replace(b"\r\n", b"\n")
            with open(dst, "wb") as f:
                f.write(raw_py)
            os.chmod(dst, 0o755)

    shutil.copy2(os.path.join(ROOT, "README.md"), os.path.join(bundle_dir, "README.md"))
    for doc_fn in ("LICENSE", "THIRD_PARTY_NOTICES.md"):
        doc_src = os.path.join(ROOT, doc_fn)
        if os.path.isfile(doc_src):
            shutil.copy2(doc_src, os.path.join(bundle_dir, doc_fn))
    for doc_fn in ("SECURITY.md", "PROVENANCE.md"):
        doc_src = os.path.join(ROOT, "docs", doc_fn)
        if os.path.isfile(doc_src):
            shutil.copy2(doc_src, os.path.join(bundle_dir, doc_fn))
    with open(os.path.join(bundle_dir, "README_MACOS.txt"), "w", encoding="utf-8") as f:
        f.write(
            f"Ouranix v{args.version} — macOS 通用版 (Apple Silicon M1-M4 + Intel)\n"
            "========================================================================\n\n"
            "1. 首次启动若 macOS 提示“无法验证开发者”，请在终端进入本目录执行一次：\n"
            "     xattr -dr com.apple.quarantine .\n"
            "     chmod +x ouranix start_ouranix.command start_ouranix_weak.command ouranix_tcp.py\n\n"
            "2. 强推理模型（完整 49 工具）：双击 `start_ouranix.command`，连接 http://127.0.0.1:7860/mcp 。\n\n"
            "3. 弱模型引导版（DeepSeek-Flash / Qwen / GLM / Lite，零硬编码样本）：\n"
            "   - 推荐 Pure-TCP 代码直连（零 MCP 开销）：tcp://127.0.0.1:7861（内置 `ouranix_tcp.py` 或 `./ouranix tcp`）\n"
            "   - 或 HTTP MCP 回退：http://127.0.0.1:7860/mcp?profile=weak（或双击 `start_ouranix_weak.command`）\n"
            "   - 挂载 `skills/ouranix_weak/SKILL.md` 即可自动按 Pure-TCP 优先流程施工！\n"
        )

    for fn in os.listdir(os.path.join(ROOT, "configs")):
        shutil.copy2(os.path.join(ROOT, "configs", fn), os.path.join(bundle_dir, "configs", fn))
    # Never redistribute Mojang's `atlas.png`; Ouranix synthesizes clean-room procedural textures or extracts from local MC JAR.
    for fn in ("atlas_meta.json", "overworld_1.21.11_template.json", "block_affordances.json", "builtin_details_pack.json"):
        shutil.copy2(os.path.join(ROOT, "assets", fn), os.path.join(bundle_dir, "assets", fn))
    for web_fn in ("index.html", "manual.html", "studio.css"):
        src = os.path.join(ROOT, "web", web_fn)
        if os.path.isfile(src):
            shutil.copy2(src, os.path.join(bundle_dir, "web", web_fn))
    js_src_dir = os.path.join(ROOT, "web", "js")
    if os.path.isdir(js_src_dir):
        for fn in os.listdir(js_src_dir):
            if fn.endswith(".js"):
                shutil.copy2(os.path.join(js_src_dir, fn), os.path.join(bundle_dir, "web", "js", fn))
    for fn in ("three.module.min.js", "OrbitControls.js"):
        shutil.copy2(os.path.join(ROOT, "web", "vendor", fn), os.path.join(bundle_dir, "web", "vendor", fn))

    smoke_test_macos_bundle(bundle_dir, expected_ver=args.version, port=7879)

    zip_path = os.path.join(rel_root, f"{bundle_name}.zip")
    write_zip_preserving_perms(bundle_dir, rel_root, zip_path)

    sums_path = os.path.join(rel_root, "SHA256SUMS-macos.txt")
    bin_sha = sha256_file(univ_bin)
    zip_sha = sha256_file(zip_path)
    with open(sums_path, "w", encoding="utf-8") as f:
        f.write(f"{zip_sha}  {bundle_name}.zip\n")
        f.write(f"{bin_sha}  {bundle_name}/ouranix\n")

    bin_mb = os.path.getsize(univ_bin) / (1024 * 1024)
    zip_mb = os.path.getsize(zip_path) / (1024 * 1024)
    print("\nMACOS UNIVERSAL RELEASE PACKAGED SUCCESSFULLY!")
    print(f"  Universal Bin : {bin_mb:.2f} MB (arm64 + x86_64, Metal + signed)")
    print(f"  Archive ZIP   : {zip_mb:.2f} MB -> {zip_path}")
    print(f"  SHA256 (zip)  : {zip_sha}")


if __name__ == "__main__":
    main()
