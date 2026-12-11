#!/usr/bin/env python3
"""
Ouranix CI Documentation & Security Invariant Consistency Guard (`scripts/check_docs_sync.py`).

Prevents silent drift between Rust engine code, MCP/Weak tool schemas, SECURITY.md,
offline user manuals, and Agent Skills:
  1. Verifies `src/mcp/manifest.json` parses cleanly, declares 51 unique `ouranix_*` tools,
     contains zero removed `ops_gothic` preset relics, and every tool name exists in Rust dispatch.
  2. Verifies `bench/fixtures/weak_profile/weak_tools_manifest.json` archives 14 Weak-Mode eval tools,
     and active user docs never advertise removed `start_ouranix*` wrapper scripts.
  3. Verifies `SECURITY.md` stays aligned with `src/server/security.rs` (loopback host list,
     no undocumented `*.localhost` allowance, CSP & `POST /api/auth/session`, generic panic error).
  4. Verifies `docs/MANUAL.md` and `web/manual.html` exist, use the unified `Ouranix` brand
     (zero stray `Artismix` or `ouranos-weak` leaks), and match canonical tool counts.
  5. Verifies `scripts/ouranix_canvas.py` + `scripts/ovox_studio.py` shim import cleanly
     and `scripts/build_skills.py --check` passes with zero duplicated skill scripts/refs.
  6. Verifies strict version consistency across `Cargo.toml`, `scripts/package_release.py`,
     `scripts/package_macos.py`, `scripts/build_skills.py`, `.github/workflows/build.yml`,
     `README.md`, and the latest `vX.Y.Z` Git tag (fails immediately on any mismatch).
"""

from __future__ import annotations

import argparse
import base64
import hashlib
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCRIPTS_DIR = ROOT / "scripts"
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

from build_skills import run_check as check_skills  # noqa: E402

BANNED_GOTHIC_RELICS = {
    "rhythm_viaduct",
    "resonance_plaza",
    "belvedere_shrine",
    "mirror_lake_amphitheater",
    "gothic_portal_facade",
    "winged_finial",
    "lace_spire",
    "gothic_nave",
}


def check_manifest_and_dispatch(errors: list[str]) -> int:
    mf_path = ROOT / "src" / "mcp" / "manifest.json"
    if not mf_path.is_file():
        errors.append("Missing src/mcp/manifest.json")
        return 0
    raw = mf_path.read_text(encoding="utf-8")
    tools = json.loads(raw)
    if not isinstance(tools, list):
        errors.append("src/mcp/manifest.json must be a JSON array")
        return 0

    names = [t.get("name", "") for t in tools]
    if len(names) != 51:
        errors.append(f"Expected 51 flagship tools in manifest.json, found {len(names)}")
    if len(set(names)) != len(names):
        errors.append("Duplicate tool names found in src/mcp/manifest.json")
    non_ouranix = [n for n in names if not n.startswith("ouranix_")]
    if non_ouranix:
        errors.append(f"Non-ouranix tool names in manifest.json: {non_ouranix}")
    for relic in BANNED_GOTHIC_RELICS:
        if relic in raw:
            errors.append(f"Banned ops_gothic relic leaked into manifest.json: {relic}")

    for t in tools:
        tname = t.get("name", "")
        ann = t.get("annotations")
        if not isinstance(ann, dict):
            errors.append(f"manifest.json tool '{tname}' missing MCP annotations object")
        else:
            for hint in ("readOnlyHint", "destructiveHint", "idempotentHint", "openWorldHint"):
                if not isinstance(ann.get(hint), bool):
                    errors.append(f"manifest.json tool '{tname}' annotations missing boolean '{hint}'")
        inp = t.get("inputSchema")
        if not isinstance(inp, dict) or inp.get("type") != "object":
            errors.append(f"manifest.json tool '{tname}' inputSchema must be top-level type='object'")
        else:
            for bad_kw in ("oneOf", "$ref", "allOf", "anyOf"):
                if bad_kw in inp:
                    errors.append(f"manifest.json tool '{tname}' inputSchema must NOT use top-level '{bad_kw}'")
        if tname == "ouranix_build_structure":
            if inp.get("additionalProperties") is not False:
                errors.append("manifest.json 'ouranix_build_structure' must set additionalProperties=false")
            if inp.get("required") != ["kind"]:
                errors.append("manifest.json 'ouranix_build_structure' must set required=['kind']")
        if tname != "ouranix_capture_camera":
            out_s = t.get("outputSchema")
            if not isinstance(out_s, dict) or out_s.get("type") != "object":
                errors.append(f"manifest.json JSON tool '{tname}' missing top-level object outputSchema")
            else:
                for bad_kw in ("oneOf", "$ref", "allOf", "anyOf"):
                    if bad_kw in out_s:
                        errors.append(f"manifest.json tool '{tname}' outputSchema must NOT use top-level '{bad_kw}'")

    # Verify every declared tool name appears in Rust MCP dispatch files
    mcp_rs_blob = "\n".join(
        p.read_text(encoding="utf-8", errors="ignore")
        for p in (ROOT / "src" / "mcp").rglob("*.rs")
    )
    missing_dispatch = [n for n in names if f'"{n}"' not in mcp_rs_blob]
    if missing_dispatch:
        errors.append(f"Manifest tools missing from src/mcp/*.rs dispatch: {missing_dispatch}")

    # Verify Rust CANONICAL_TOOL_COUNT constant matches manifest.json length & zero stale 49-tool CLI/README drift
    mf_rs = (ROOT / "crates" / "ouranix-mcp" / "src" / "manifest.rs").read_text(encoding="utf-8", errors="ignore")
    m_cnt = re.search(r"pub const CANONICAL_TOOL_COUNT:\s*usize\s*=\s*(\d+);", mf_rs)
    if not m_cnt or int(m_cnt.group(1)) != len(names):
        errors.append(
            f"crates/ouranix-mcp/src/manifest.rs CANONICAL_TOOL_COUNT ({m_cnt.group(1) if m_cnt else 'missing'}) "
            f"does not match manifest.json length ({len(names)})"
        )
    main_rs = (ROOT / "src" / "main.rs").read_text(encoding="utf-8", errors="ignore")
    if re.search(r"\b(?:49|50)-Tool\b|\b(?:49|50)\s+MCP\b", main_rs):
        errors.append("src/main.rs still contains stale hardcoded '49/50-Tool' / '49/50 MCP' text")
    readme_txt = (ROOT / "README.md").read_text(encoding="utf-8", errors="ignore")
    if (
        f"{len(names)}-tool" not in readme_txt
        and f"{len(names)} MCP tools" not in readme_txt
        and f"{len(names)} 工具" not in readme_txt
        and f"全部 {len(names)}" not in readme_txt
    ):
        errors.append(f"README.md does not mention canonical {len(names)} tool count")
    # Strict cross-doc tool-count drift guard (catches 49/50/13 regressions across all docs)
    stale_full_re = re.compile(r"(?:\b(?:49|50)-tool\b|\b(?:49|50)\s*工具|\b(?:49|50)\s*个[^。\n]{0,8}工具|\b(?:49|50)\s+MCP\s+tools)", flags=re.I)
    for doc_rel in ("README.md", "README.zh-CN.md", "docs/DESIGN.md", "docs/MANUAL.md", "docs/CONTRIBUTING.md", "configs/README_WORKFLOWS.md", "web/manual.html", "llms.txt"):
        d_txt = (ROOT / doc_rel).read_text(encoding="utf-8", errors="ignore")
        m_stale = stale_full_re.search(d_txt)
        if m_stale:
            errors.append(
                f"{doc_rel} contains stale tool count '{m_stale.group(0)}' (manifest.json has {len(names)} tools)"
            )

    # Verify progressive tool count in src/mcp/protocol.rs stays synced with both E2E suites
    proto_rs = (ROOT / "src" / "mcp" / "protocol.rs").read_text(encoding="utf-8", errors="ignore")
    m_prog = re.search(r"const PROGRESSIVE_CORE_TOOLS:\s*&\[&str\]\s*=\s*&\[(.*?)\];", proto_rs, flags=re.S)
    if m_prog:
        prog_expected = len(re.findall(r'"ouranix_[a-z0-9_]+"', m_prog.group(1))) + 1  # +1 for ouranix_discover_tools
        for rel_e2e in ("scripts/ci_e2e_smoke.py", "scripts/e2e_release_suite.py"):
            e2e_txt = (ROOT / rel_e2e).read_text(encoding="utf-8", errors="ignore")
            m_e2e = re.search(r"assert\s+len\(prog_tools\)\s*==\s*(\d+)", e2e_txt)
            if not m_e2e or int(m_e2e.group(1)) != prog_expected:
                errors.append(
                    f"{rel_e2e} progressive tool count ({m_e2e.group(1) if m_e2e else 'missing'}) "
                    f"does not match protocol.rs PROGRESSIVE_CORE_TOOLS + discover ({prog_expected})"
                )

    return len(names)


def check_weak_manifest(errors: list[str]) -> int:
    wm_path = ROOT / "bench" / "fixtures" / "weak_profile" / "weak_tools_manifest.json"
    if not wm_path.is_file():
        errors.append("Missing archived weak fixture bench/fixtures/weak_profile/weak_tools_manifest.json")
        return 0
    try:
        tools = json.loads(wm_path.read_text(encoding="utf-8"))
    except Exception as exc:
        errors.append(f"Failed to parse {wm_path.relative_to(ROOT)}: {exc}")
        return 0
    if not isinstance(tools, list):
        errors.append("bench/fixtures/weak_profile/weak_tools_manifest.json must be a JSON array")
        return 0
    weak_names = [t.get("name") for t in tools if isinstance(t, dict) and isinstance(t.get("name"), str)]
    if len(weak_names) != 14:
        errors.append(
            f"Expected 14 archived weak-mode eval tools in bench/fixtures/weak_profile/weak_tools_manifest.json, "
            f"found {len(weak_names)}: {weak_names}"
        )
    return len(weak_names)


def check_security_doc_code_alignment(errors: list[str]) -> None:
    sec_md = (ROOT / "docs" / "SECURITY.md").read_text(encoding="utf-8")
    sec_rs = (ROOT / "src" / "server" / "security.rs").read_text(encoding="utf-8")
    tcp_rs = "\n".join(
        p.read_text(encoding="utf-8", errors="ignore")
        for p in sorted((ROOT / "src" / "tcp_weak").glob("*.rs"))
    )

    # 1. Loopback host list alignment (`*.localhost` must not be documented as accepted if code only allows 3 exact hosts)
    m = re.search(r"fn is_local_hostname\([^)]*\)\s*->\s*bool\s*\{([^}]+)\}", sec_rs)
    if not m:
        errors.append("Missing is_local_hostname() in src/server/security.rs")
    else:
        body = m.group(1)
        for exact in ('"127.0.0.1"', '"localhost"', '"::1"'):
            if exact not in body:
                errors.append(f"is_local_hostname() missing required loopback host {exact}")
        allows_sub = ".localhost" in body
        if not allows_sub and "or `*.localhost`)" in sec_md:
            errors.append("SECURITY.md claims `*.localhost` is accepted, but is_local_hostname() only allows exact hosts")

    # 2. CSP + security headers present in security.rs & documented in SECURITY.md
    for hdr in ("CONTENT_SECURITY_POLICY", "X_CONTENT_TYPE_OPTIONS", "X_FRAME_OPTIONS", "REFERRER_POLICY"):
        if hdr not in sec_rs:
            errors.append(f"Missing security response header {hdr} in src/server/security.rs")
    if "Content-Security-Policy" not in sec_md:
        errors.append("SECURITY.md does not document Content-Security-Policy")
    if "/api/auth/session" not in sec_md or "/api/auth/session" not in sec_rs:
        errors.append("POST /api/auth/session must exist in both src/server/security.rs and SECURITY.md")
    if "/api/auth/exchange" not in sec_md or "/api/auth/exchange" not in sec_rs:
        errors.append("POST /api/auth/exchange must exist in both src/server/security.rs and SECURITY.md")
    if "QUERY_TOKEN_REMOVED" not in sec_md or "QUERY_TOKEN_REMOVED" not in sec_rs:
        errors.append("QUERY_TOKEN_REMOVED must exist in both src/server/security.rs and SECURITY.md")
    if "Deprecated `?token=` query login used" in sec_rs:
        errors.append("Legacy `/?token=` browser login path must remain removed from src/server/security.rs")

    # 2b. Strict zero-`unsafe-inline` script-src CSP & zero inline HTML event handlers
    if "script-src 'self' 'unsafe-inline'" in sec_rs:
        errors.append("src/server/security.rs must NOT allow `'unsafe-inline'` in script-src")
    idx_html = (ROOT / "web" / "index.html").read_text(encoding="utf-8")
    m_im = re.search(r'<script\s+type="importmap">([\s\S]*?)</script>', idx_html)
    if not m_im:
        errors.append("Missing <script type=\"importmap\"> in web/index.html")
    else:
        im_sha = base64.b64encode(hashlib.sha256(m_im.group(1).encode("utf-8")).digest()).decode("ascii")
        expected_pin = f"script-src 'self' 'sha256-{im_sha}'"
        if expected_pin not in sec_rs:
            errors.append(
                f"CSP script-src importmap hash drift: src/server/security.rs must contain `{expected_pin}`"
            )
    for web_rel in ("web/index.html", "web/manual.html"):
        wtxt = (ROOT / web_rel).read_text(encoding="utf-8")
        if re.search(r'\s(?:onclick|onchange|oninput|onkeydown|onkeyup|onmousedown|ondblclick|onsubmit)=', wtxt):
            errors.append(f"{web_rel} contains inline on*= event handler(s); use data-* bindings in web/js/ui_bindings.js")
        for m_sc in re.finditer(r'<script([^>]*)>([\s\S]*?)</script>', wtxt):
            attrs, body = m_sc.group(1), m_sc.group(2).strip()
            if body and 'type="importmap"' not in attrs:
                errors.append(f"{web_rel} contains non-importmap inline <script> ({len(body)} chars); externalize to web/js/")
    for js_rel in ("web/js/studio.js", "web/js/manual.js"):
        jtxt = (ROOT / js_rel).read_text(encoding="utf-8")
        if re.search(r'\b(?:onclick|onchange|oninput|onkeydown)="', jtxt):
            errors.append(f"{js_rel} injects inline on*=\"...\" HTML attributes; use data-* declarative bindings")

    # 2c. ui_bindings.js MUST use explicit actionRegistry allowlist (never arbitrary dynamic window lookup)
    uib_txt = (ROOT / "web" / "js" / "ui_bindings.js").read_text(encoding="utf-8")
    uib_code = re.sub(r"/\*[\s\S]*?\*/|//[^\n]*", "", uib_txt)
    if re.search(r"\bwindow\s*\[", uib_code):
        errors.append("web/js/ui_bindings.js must NOT perform dynamic window[...] lookup; use explicit actionRegistry")
    registered_actions: set[str] = set()
    for m_reg in re.finditer(r"registerAction\(\s*'([A-Za-z_$][\w$]*)'", uib_txt):
        registered_actions.add(m_reg.group(1))
    for reg_rel in ("web/js/studio.js", "web/js/i18n.js", "web/js/client_jar_modal.js", "web/js/parts_history_panel.js", "web/js/task_wizard.js", "web/js/manual.js"):
        rtxt = (ROOT / reg_rel).read_text(encoding="utf-8")
        for m_blk in re.finditer(r"registerActions\(\{([\s\S]*?)\}\)", rtxt):
            for line in m_blk.group(1).splitlines():
                m_key = re.match(r"^\s*([A-Za-z_$][\w$]*)\s*(?::|,|$)", line)
                if m_key:
                    registered_actions.add(m_key.group(1))
    for dom_rel in ("web/index.html", "web/js/studio.js", "web/manual.html", "web/js/manual.js"):
        dtxt = (ROOT / dom_rel).read_text(encoding="utf-8")
        used = set(re.findall(r'data-(?:action|click|change|input|enter)="([A-Za-z_$][\w$]*)"', dtxt))
        missing_reg = sorted(a for a in used if a not in registered_actions)
        if missing_reg:
            errors.append(f"{dom_rel} invokes unregistered UI action(s) missing from OuranixUI allowlist: {missing_reg}")

    # 3. Panic handlers must NOT echo raw panic payload `msg` back to clients
    if 'format!("Internal server error (recovered from panic): {}", msg)' in sec_rs:
        errors.append("src/server/security.rs still echoes raw panic text to HTTP clients")
    if 'format!("Internal error (recovered from panic): {}", msg)' in tcp_rs:
        errors.append("src/tcp_weak.rs still echoes raw panic text to TCP clients")


def check_manuals_and_brand_hygiene(errors: list[str]) -> None:
    for rel in ("docs/MANUAL.md", "web/manual.html", "README.md", "README.zh-CN.md", "docs/ARCHITECTURE.md"):
        p = ROOT / rel
        if not p.is_file() or p.stat().st_size < 1000:
            errors.append(f"Missing or unexpectedly small doc: {rel}")
            continue
        txt = p.read_text(encoding="utf-8", errors="ignore")
        if "Ouranix" not in txt:
            errors.append(f"{rel} does not mention canonical brand 'Ouranix'")
        # Only README.md / README.zh-CN.md are allowed to mention historical brand 'Artismix' once
        if rel not in ("README.md", "README.zh-CN.md") and re.search(r"\bartismix\b", txt, flags=re.I):
            errors.append(f"Legacy brand 'Artismix' leaked into {rel}")
        if re.search(r"ouranos[-_]weak", txt, flags=re.I):
            errors.append(f"Legacy 'ouranos-weak' / 'ouranos_weak' leaked into {rel}")

    # Verify canonical ouranix_canvas.py and thin ovox_studio.py shim both import cleanly
    import ouranix_canvas  # noqa: E402
    import ovox_studio  # noqa: E402

    if ovox_studio.OvoxCanvas is not ouranix_canvas.OuranixCanvas:
        errors.append("ovox_studio.OvoxCanvas must be an alias of ouranix_canvas.OuranixCanvas")

    # Verify every concrete `src/...` and `crates/...` path referenced in docs/ARCHITECTURE.md actually exists on disk
    arch_txt = (ROOT / "docs" / "ARCHITECTURE.md").read_text(encoding="utf-8", errors="ignore")
    for ref in sorted(
        set(
            re.findall(
                r"(?<![A-Za-z0-9_/])((?:src|crates)/[A-Za-z0-9_-]+(?:/[A-Za-z0-9_-]+)*(?:\.rs|\.json|\.toml|/)?)(?![A-Za-z0-9_/.-])",
                arch_txt,
            )
        )
    ):
        target = ROOT / ref.rstrip("/")
        if ref.endswith("/"):
            if not target.is_dir():
                errors.append(f"docs/ARCHITECTURE.md references missing directory `{ref}`")
        else:
            if not target.is_file():
                errors.append(f"docs/ARCHITECTURE.md references stale/missing file `{ref}`")

    # Enforce exact 14-tool weak-mode & 15-tool progressive count across docs & CLI help (prevent 13 drift)
    for rel, bad_pats in [
        ("docs/ARCHITECTURE.md", (r"Weak\s*\(\s*13\s*\)",)),
        ("docs/CONTRIBUTING.md", (r"\b13-tool\b",)),
        ("docs/DESIGN.md", (r"13\s*个核心", r"13\s*工具", r"13-tool")),
        ("docs/MANUAL.md", (r"13\s*工具", r"13-tool", r"13\s*个核心")),
        ("web/manual.html", (r"13\s*工具", r"13-TOOL", r"13\s*个核心")),
        ("src/main.rs", (r"\b13-tool\b",)),
    ]:
        t = (ROOT / rel).read_text(encoding="utf-8", errors="ignore")
        for pat in bad_pats:
            if re.search(pat, t):
                errors.append(f"{rel} contains stale weak-mode tool count matching `{pat}` (expected 14)")

    # Enforce zero stale hype/marketing terms in docs & README
    for clean_rel in ("README.md", "README.zh-CN.md", "docs/MANUAL.md", "docs/ARCHITECTURE.md", "web/manual.html", "web/js/manual.js"):
        ctxt = (ROOT / clean_rel).read_text(encoding="utf-8", errors="ignore")
        for bad_word in ("旗舰", "电影级", "无限尺寸", "drmfree", "Source-Available", "S-tier", "forensic", "Creator Edition"):
            if bad_word in ctxt:
                errors.append(f"{clean_rel} contains banned hype/stale term `{bad_word}`")

    # Enforce zero raw OS emojis in Ouranix Studio & Manual web UI (use bespoke SVG icons instead)
    ui_emoji_re = re.compile(r"[\U0001F300-\U0001FAFF\u2328\u23F3\u2600-\u26FF\u2702\u2705\u270F\u2728\u2744\u274C\u2753\u27A1]")
    for ui_rel in ("web/index.html", "web/js/studio.js", "web/js/i18n.js", "web/js/i18n_en.js", "web/js/client_jar_modal.js", "web/js/parts_history_panel.js", "web/js/task_wizard.js", "web/manual.html", "web/js/manual.js"):
        utxt = (ROOT / ui_rel).read_text(encoding="utf-8", errors="ignore")
        found_em = sorted(set(ui_emoji_re.findall(utxt)))
        if found_em:
            errors.append(f"{ui_rel} contains raw OS emoji(s) {found_em[:6]}; use bespoke SVG icons in #ouranixIconSprite")

    # Enforce valid ES module syntax on all Studio/Manual JS modules (catches template-literal errors that `node --check` skips!)
    import shutil
    if shutil.which("node"):
        for js_path in sorted((ROOT / "web" / "js").glob("*.js")):
            src_bytes = js_path.read_bytes()
            chk = subprocess.run(
                ["node", "--input-type=module", "--check"],
                input=src_bytes,
                capture_output=True,
                check=False,
            )
            if chk.returncode != 0:
                err_msg = chk.stderr.decode("utf-8", errors="replace").strip().splitlines()[:4]
                errors.append(f"JS ESM syntax error in web/js/{js_path.name}: {' | '.join(err_msg)}")


def check_zero_mojang_assets(errors: list[str]) -> None:
    """Enforce zero Mojang copyrighted textures (`assets/atlas.png`) tracked in Git or bundled in packagers."""
    try:
        res = subprocess.run(
            ["git", "-C", str(ROOT), "ls-files", "assets/atlas.png", "assets/.atlas_jar_stamp", "assets/.atlas_diag.json", "client_jars"],
            capture_output=True,
            text=True,
            check=False,
        )
        if res.returncode == 0 and res.stdout.strip():
            errors.append(
                f"Mojang/local texture files MUST NOT be tracked in Git: {res.stdout.strip().splitlines()}"
            )
    except OSError:
        pass

    for rel in ("scripts/package_release.py", "scripts/package_macos.py"):
        txt = (ROOT / rel).read_text(encoding="utf-8", errors="ignore")
        if re.search(r'["\']atlas\.png["\']', txt):
            errors.append(f"{rel} still references bundled 'atlas.png'; releases must not redistribute Mojang textures")

    for req_doc in (
        "THIRD_PARTY_NOTICES.md",
        "licenses/third-party-licenses.json",
        "licenses/THREEJS-LICENSE.txt",
        "docs/PROVENANCE.md",
        "docs/SECURITY.md",
        "docs/CONTRIBUTING.md",
        "docs/VIDEOS.md",
        "deny.toml",
        "showcase/README.md",
        "showcase/TEMPLATE.md",
        "repro/README.md",
        "repro/TEMPLATE.md",
        "tasks/README.md",
        "tasks/_template/TASK_TEMPLATE.json",
        "skills/README.md",
        "skills/_template/SKILL.md",
        "bench/reports/README.md",
        "bench/reports/TEMPLATE.md",
    ):
        p = ROOT / req_doc
        if not p.is_file():
            errors.append(f"Missing required compliance/dev document: {req_doc}")
    lic_json_p = ROOT / "licenses" / "third-party-licenses.json"
    if lic_json_p.is_file():
        try:
            lic_inv = json.loads(lic_json_p.read_text(encoding="utf-8"))
            if not lic_inv.get("rustCrates") or not lic_inv.get("frontendComponents"):
                errors.append("licenses/third-party-licenses.json must include rustCrates and frontendComponents")
        except Exception as exc:
            errors.append(f"Invalid JSON in licenses/third-party-licenses.json: {exc}")
    notices_p = ROOT / "THIRD_PARTY_NOTICES.md"
    if notices_p.is_file():
        ntxt = notices_p.read_text(encoding="utf-8", errors="ignore")
        if "three.js authors" not in ntxt.lower() or "mit" not in ntxt.lower():
            errors.append("THIRD_PARTY_NOTICES.md must preserve the Three.js MIT license notice")

    # Enforce 100% io_guard coverage & zero production `.unwrap()` calls across `src/` & `crates/*/src/`!
    prod_roots = [ROOT / "src"] + sorted((ROOT / "crates").glob("*/src"))
    for scan_root in prod_roots:
        for rs_path in sorted(scan_root.rglob("*.rs")):
            if rs_path.name == "tests.rs" or rs_path.name.startswith("tests_"):
                continue
            rel = rs_path.relative_to(ROOT).as_posix()
            text = rs_path.read_text(encoding="utf-8", errors="ignore")
            prod_text = re.split(r"#\[cfg\((?:test|all\(test\b)", text, maxsplit=1)[0]
            if "image::load_from_memory(" in prod_text:
                errors.append(
                    f"Production code in {rel} calls raw image::load_from_memory(); route through crate::io_guard::decode_image_* instead"
                )
            for ln_no, line in enumerate(prod_text.splitlines(), 1):
                code = line.split("//", 1)[0]
                if ".unwrap()" in code:
                    errors.append(
                        f"Production code in {rel}:{ln_no} calls .unwrap(); use proper error propagation, pattern matching, or unwrap_or*"
                    )


SEMVER_PAT = r"\d+\.\d+\.\d+(?:-[0-9A-Za-z]+(?:\.[0-9A-Za-z]+)*)?"
# Match Ouranix-v<semver> before platform/skill suffixes without swallowing `-win64` / `-linux-x64` / `-macos-universal` / `-Skill`
ARCHIVE_SEMVER_PAT = r"\d+\.\d+\.\d+(?:-(?!win64\b|linux-x64\b|macos-universal\b|Skill)[0-9A-Za-z.]+)*"


def _semver_sort_key(ver: str) -> tuple[int, int, int, int, tuple[tuple[int, int | str], ...]]:
    """SemVer 2.0 comparison key where stable `X.Y.Z` sorts higher than `X.Y.Z-pre.N`."""
    base, sep, pre = ver.lstrip("v").partition("-")
    parts = [int(x) for x in base.split(".")[:3]]
    while len(parts) < 3:
        parts.append(0)
    if not sep:
        return (parts[0], parts[1], parts[2], 1, ())
    pre_key = tuple((0, int(tok)) if tok.isdigit() else (1, tok) for tok in pre.split("."))
    return (parts[0], parts[1], parts[2], 0, pre_key)


def check_version_sync(errors: list[str], allow_untagged: bool = False) -> str:
    """Enforce exact version alignment (including SemVer pre-release tags like `1.6.6-test.1`):
    Cargo.toml == packagers == workflows == README == latest v* Git tag."""
    cargo_txt = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    m_pkg = re.search(rf'(?ms)^\[package\]\s.*?^version\s*=\s*"({SEMVER_PAT})"', cargo_txt)
    if not m_pkg:
        errors.append("Could not parse [package] version from Cargo.toml")
        return "unknown"
    cargo_ver = m_pkg.group(1)

    for crate_toml in sorted((ROOT / "crates").glob("*/Cargo.toml")):
        ct_txt = crate_toml.read_text(encoding="utf-8", errors="ignore")
        m_cv = re.search(rf'(?ms)^\[package\]\s.*?^version\s*=\s*"({SEMVER_PAT})"', ct_txt)
        rel_ct = crate_toml.relative_to(ROOT).as_posix()
        if not m_cv or m_cv.group(1) != cargo_ver:
            errors.append(
                f"Workspace crate version mismatch in {rel_ct}: found {m_cv.group(1) if m_cv else 'missing'}, expected root Cargo.toml version {cargo_ver}"
            )

    script_checks = [
        ("scripts/package_release.py", rf'add_argument\("--version",\s*default="({SEMVER_PAT})"'),
        ("scripts/package_macos.py", rf'add_argument\("--version",\s*default="({SEMVER_PAT})"'),
        ("scripts/build_skills.py", rf'add_argument\("--version",\s*default="({SEMVER_PAT})"'),
        (".github/workflows/build.yml", rf'default:\s*"({SEMVER_PAT})"'),
        (".github/workflows/build.yml", rf"inputs\.version\s*\|\|\s*'({SEMVER_PAT})'"),
    ]
    for rel, pat in script_checks:
        p = ROOT / rel
        if not p.is_file():
            errors.append(f"Missing versioned file: {rel}")
            continue
        found = re.findall(pat, p.read_text(encoding="utf-8", errors="ignore"))
        if not found:
            errors.append(f"Could not locate version declaration ({pat}) in {rel}")
        else:
            for v in found:
                if v != cargo_ver:
                    errors.append(f"Version mismatch in {rel}: found {v}, expected Cargo.toml version {cargo_ver}")

    wf_txt = (ROOT / ".github" / "workflows" / "build.yml").read_text(encoding="utf-8", errors="ignore")
    if "--prerelease" not in wf_txt:
        errors.append(".github/workflows/build.yml must automatically pass --prerelease for hyphenated pre-release tags")

    for readme_rel in ("README.md", "README.zh-CN.md"):
        readme_path = ROOT / readme_rel
        if not readme_path.is_file():
            errors.append(f"Missing required {readme_rel}")
            continue
        readme_txt = readme_path.read_text(encoding="utf-8", errors="ignore")
        readme_vers = re.findall(rf"Ouranix-v({ARCHIVE_SEMVER_PAT})-(?:win64|linux-x64|macos-universal)", readme_txt) + re.findall(
            rf"--version\s+({SEMVER_PAT})", readme_txt
        )
        if not readme_vers:
            errors.append(f"{readme_rel} contains no concrete Ouranix version references (`Ouranix-vX.Y.Z` / `--version X.Y.Z`)")
        else:
            bad_readme = sorted({v for v in readme_vers if v != cargo_ver})
            if bad_readme:
                errors.append(f"Version mismatch in {readme_rel}: found {bad_readme}, expected Cargo.toml version {cargo_ver}")

    if not allow_untagged:
        try:
            tag_res = subprocess.run(
                ["git", "-C", str(ROOT), "tag", "-l", "v[0-9]*.[0-9]*.[0-9]*"],
                capture_output=True,
                text=True,
                check=False,
            )
            tags = [t.strip() for t in tag_res.stdout.splitlines() if t.strip()]
            if tag_res.returncode == 0 and tags:
                latest_tag = max(tags, key=_semver_sort_key)
                if latest_tag != f"v{cargo_ver}":
                    errors.append(
                        f"Git tag version mismatch: Cargo.toml is {cargo_ver} but highest SemVer tag is {latest_tag} "
                        f"(tag v{cargo_ver} or align Cargo.toml before release)"
                    )
        except OSError:
            pass

    return cargo_ver


def check_manifest_quality(errors: list[str]) -> None:
    """Prevent mid-sentence truncated MCP schemas, missing Rhai/subvoxel docs, or hallucinated enum names."""
    p = ROOT / "src" / "mcp" / "manifest.json"
    try:
        tools = json.loads(p.read_text(encoding="utf-8"))
    except Exception as exc:
        errors.append(f"Failed to parse src/mcp/manifest.json: {exc}")
        return

    bad_endings = (
        "|", "(", ":", ",", "/", " -", " —", " e.g.", " to", " for", " in", " on",
        " of", " with", " from", " when", " where", " or", " and", " the", " a",
        " an", " if", " by", " into", " per", " as", " at",
    )
    by_name: dict[str, dict] = {}
    for t in tools:
        tname = t.get("name", "<unknown>")
        by_name[tname] = t
        entries = [("<tool>", t.get("description", ""))]
        for pk, pv in t.get("inputSchema", {}).get("properties", {}).items():
            if isinstance(pv, dict) and isinstance(pv.get("description"), str):
                entries.append((pk, pv["description"]))
        for field, desc in entries:
            if any(desc.endswith(be) for be in bad_endings):
                errors.append(f"Truncated manifest description at {tname}.{field}: ...{desc[-40:]!r}")
            if desc.count("(") != desc.count(")") or desc.count("[") != desc.count("]") or desc.count("{") != desc.count("}") or desc.count("`") % 2 != 0:
                errors.append(f"Unbalanced delimiters in manifest description at {tname}.{field}")

    required_tokens = {
        "ouranix_eval_sculpt": ["set(", "fill(", "sphere(", "arch(", "noise2", "SUBVOXEL_SCALE", "4x4x4"],
        "ouranix_build_structure": [
            "parametric_roof", "parametric_vault", "east_asian_roof", "cruciform_xieshan",
            "macro_massing", "cga_facade", "site_grounding", "interior_structure", "garden_rock", "waterfall",
        ],
        "ouranix_template": ["study_cluster", "perturb_prompt", "search_details", "place_detail", "study_library_cluster"],
        "ouranix_capture_camera": ["closeups", "multiscale", "analyze_ref", "studio_timelapse", "render_block_states", "vanilla", "cinematic"],
        "ouranix_sculpt_terrain": ["eroded_mountains", "alpine_peaks", "archipelago", "floating_realm", "canyon_mesa"],
    }
    for tname, toks in required_tokens.items():
        blob = json.dumps(by_name.get(tname, {}), ensure_ascii=False)
        for tok in toks:
            if tok not in blob:
                errors.append(f"src/mcp/manifest.json missing essential capability doc `{tok}` in {tname}")

    forbidden_hallucinations = {
        "ouranix_capture_camera": ["closeup_grid", "reference_analyze", "multiview_hull"],
        "ouranix_sculpt_terrain": ["rolling_hills", "coastal_bay"],
    }
    for tname, bad_toks in forbidden_hallucinations.items():
        blob = json.dumps(by_name.get(tname, {}), ensure_ascii=False)
        for tok in bad_toks:
            if tok in blob:
                errors.append(f"src/mcp/manifest.json contains non-existent enum `{tok}` in {tname}")


def check_web_i18n_sync(errors: list[str]) -> None:
    """Verify Studio & Manual bilingual dictionary integrity and 100% static HTML CJK coverage."""
    import html.parser

    cjk_re = re.compile(r"[\u3400-\u9fff\uf900-\ufaff]")
    rt_path = ROOT / "web" / "js" / "i18n.js"
    dict_path = ROOT / "web" / "js" / "i18n_en.js"
    if not rt_path.is_file() or not dict_path.is_file():
        errors.append("Missing web/js/i18n.js or web/js/i18n_en.js")
        return

    raw_dict = dict_path.read_text(encoding="utf-8")
    m_json = re.search(r"window\.__OURANIX_I18N_EN__\s*=\s*(\{[\s\S]*\})\s*;\s*$", raw_dict)
    if not m_json:
        errors.append("Could not parse window.__OURANIX_I18N_EN__ JSON object from web/js/i18n_en.js")
        return
    try:
        payload = json.loads(m_json.group(1))
    except Exception as exc:
        errors.append(f"Invalid JSON in web/js/i18n_en.js: {exc}")
        return

    exact = payload.get("exact")
    patterns = payload.get("patterns")
    if not isinstance(exact, dict) or not isinstance(patterns, list) or len(exact) < 500:
        errors.append("web/js/i18n_en.js missing expected exact/patterns dictionaries")
        return

    leaked_cjk = [k for k, v in exact.items() if not isinstance(v, str) or cjk_re.search(v)]
    if leaked_cjk:
        errors.append(f"web/js/i18n_en.js exact dictionary has {len(leaked_cjk)} EN values containing CJK (e.g. {leaked_cjk[:3]})")

    compiled_pats: list[re.Pattern[str]] = []
    for idx, entry in enumerate(patterns):
        if not isinstance(entry, list) or len(entry) < 2 or not isinstance(entry[0], str) or not isinstance(entry[1], str):
            errors.append(f"Malformed pattern entry #{idx} in web/js/i18n_en.js")
            continue
        if cjk_re.search(entry[1]):
            errors.append(f"web/js/i18n_en.js pattern #{idx} EN replacement contains CJK: {entry[1]!r}")
        try:
            compiled_pats.append(re.compile(entry[0]))
        except re.error as exc:
            errors.append(f"Invalid regex in web/js/i18n_en.js pattern #{idx}: {exc}")

    class HtmlCjkScanner(html.parser.HTMLParser):
        def __init__(self) -> None:
            super().__init__(convert_charrefs=True)
            self.skip_stack: list[bool] = []
            self.pre_depth = 0
            self.items: list[str] = []

        @property
        def skipping(self) -> bool:
            return any(self.skip_stack)

        def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
            attr_map = dict(attrs)
            is_void = tag in ("area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr")
            skip_here = tag in ("script", "style", "svg", "noscript") or "data-i18n-skip" in attr_map
            if not self.skipping and not skip_here:
                for k, v in attrs:
                    if k in ("title", "placeholder", "aria-label", "alt") and v and cjk_re.search(v):
                        self.items.append(re.sub(r"\s+", " ", v).strip())
            if not is_void:
                self.skip_stack.append(skip_here)
                if tag == "pre":
                    self.pre_depth += 1

        def handle_startendtag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
            attr_map = dict(attrs)
            skip_here = tag in ("script", "style", "svg", "noscript") or "data-i18n-skip" in attr_map
            if not self.skipping and not skip_here:
                for k, v in attrs:
                    if k in ("title", "placeholder", "aria-label", "alt") and v and cjk_re.search(v):
                        self.items.append(re.sub(r"\s+", " ", v).strip())

        def handle_endtag(self, tag: str) -> None:
            if self.skip_stack:
                self.skip_stack.pop()
            if tag == "pre" and self.pre_depth > 0:
                self.pre_depth -= 1

        def handle_data(self, data: str) -> None:
            if self.skipping or not cjk_re.search(data):
                return
            if self.pre_depth > 0:
                for line in data.splitlines():
                    if not cjk_re.search(line):
                        continue
                    m_c = re.search(r"(#|//).*$", line)
                    if m_c and cjk_re.search(m_c.group(0)):
                        self.items.append(m_c.group(0).strip())
                    else:
                        self.items.append(line.strip())
                return
            s = re.sub(r"\s+", " ", data).strip()
            if s:
                self.items.append(s)

    for rel in ("web/index.html", "web/manual.html"):
        scanner = HtmlCjkScanner()
        scanner.feed((ROOT / rel).read_text(encoding="utf-8"))
        missing = [
            item
            for item in sorted(set(scanner.items))
            if item not in exact and not any(p.match(item) for p in compiled_pats)
        ]
        if missing:
            errors.append(
                f"{rel} has {len(missing)} untranslated CJK string(s) missing from web/js/i18n_en.js (first 5: {missing[:5]})"
            )


def check_prose_number_consistency(errors: list[str], n_flagship: int, n_weak: int) -> None:
    """Prose Number Linter: extract canonical counts from Rust/Python sources of truth and
    verify every user-facing doc and manual HTML has zero numeric contradictions."""
    from build_skills import discover_skills  # noqa: E402

    proto_rs = (ROOT / "src" / "mcp" / "protocol.rs").read_text(encoding="utf-8", errors="ignore")
    m_prog = re.search(r"const PROGRESSIVE_CORE_TOOLS:\s*&\[&str\]\s*=\s*&\[(.*?)\];", proto_rs, flags=re.S)
    if not m_prog:
        errors.append("Could not parse PROGRESSIVE_CORE_TOOLS from src/mcp/protocol.rs")
        return
    prog_core = len(re.findall(r'"ouranix_[a-z0-9_]+"', m_prog.group(1)))
    prog_total = prog_core + 1  # +1 for ouranix_discover_tools

    reg_rs = (ROOT / "crates" / "ouranix-mcp" / "src" / "registry" / "mod.rs").read_text(encoding="utf-8", errors="ignore")
    m_cv = re.search(r'pub const CONTRACT_VERSION:\s*&str\s*=\s*"([^"]+)";', reg_rs)
    if not m_cv:
        errors.append("Could not parse CONTRACT_VERSION from crates/ouranix-mcp/src/registry/mod.rs")
        return
    contract_ver = m_cv.group(1)

    n_skills = len(discover_skills())

    prose_docs = (
        "README.md",
        "README.zh-CN.md",
        "docs/DESIGN.md",
        "docs/MANUAL.md",
        "docs/CONTRIBUTING.md",
        "web/manual.html",
        "llms.txt",
        "configs/README_WORKFLOWS.md",
        ".github/ISSUE_TEMPLATE/bug_report.yml",
    )

    # Patterns catching explicit claims tied to progressive / weak / skills / contract_version
    prog_claim_re = re.compile(
        r"(?:progressive|渐进)[^。\n;]{0,45}?\b(\d+)\s*(?:tools?\b|-tool\b|个?工具)",
        flags=re.I,
    )
    weak_claim_re = re.compile(
        r"(?:weak|弱模型)[^。\n;]{0,35}?\b(\d+)\s*(?:tools?\b|-tool\b|个?(?:精简|核心)?工具)",
        flags=re.I,
    )
    skill_claim_re = re.compile(
        r"\b(\d+)\s*(?:official\s+)?(?:built-in\s+)?skills\b|(\d+)\s*(?:套|个)\s*(?:官方|内置)?\s*Skill",
        flags=re.I,
    )
    contract_re = re.compile(r'contract_version["\']?\s*[:=]\s*["\']?(\d+\.\d+\.\d+)["\']?')
    # Catch ambiguous standalone "14 core + ouranix_discover_tools" without stating total 15
    ambig_prog_re = re.compile(r"\(14\s*(?:core\s*tools?|核心工具)\s*\+\s*`?ouranix_discover_tools`?", flags=re.I)

    for rel in prose_docs:
        p = ROOT / rel
        if not p.is_file():
            errors.append(f"Prose linter missing doc: {rel}")
            continue
        for ln_no, line in enumerate(p.read_text(encoding="utf-8", errors="ignore").splitlines(), 1):
            for m in prog_claim_re.finditer(line):
                val = int(m.group(1))
                # Allow either progressive total (15), progressive core (14) if paired with discover, or full (51) when describing "all 51"
                if val not in (prog_total, n_flagship):
                    errors.append(
                        f"{rel}:{ln_no} progressive tool count '{m.group(0)}' contradicts code truth "
                        f"(PROGRESSIVE_TOTAL={prog_total} = {prog_core} core + discover, FULL={n_flagship})"
                    )
            for m in weak_claim_re.finditer(line):
                val = int(m.group(1))
                if val not in (n_weak, prog_total):
                    errors.append(
                        f"{rel}:{ln_no} weak-mode tool count '{m.group(0)}' contradicts archived fixture ({n_weak}) / progressive ({prog_total})"
                    )
            if "start_ouranix" in line and rel in (
                "README.md",
                "README.zh-CN.md",
                "docs/MANUAL.md",
                "web/manual.html",
                "configs/README_WORKFLOWS.md",
                "llms.txt",
            ):
                errors.append(
                    f"{rel}:{ln_no} still references removed launcher script 'start_ouranix*'"
                )
            for m in skill_claim_re.finditer(line):
                val = int(m.group(1) or m.group(2))
                # Ignore explicit subset counts like "8 style skills" / "11 main/style" when total 12 is stated on the same line
                if val != n_skills and str(n_skills) not in line and "style" not in line.lower() and "风格" not in line:
                    errors.append(
                        f"{rel}:{ln_no} skill count '{m.group(0)}' contradicts scripts/build_skills.py ({n_skills} skills)"
                    )
            for m in contract_re.finditer(line):
                if m.group(1) != contract_ver:
                    errors.append(
                        f"{rel}:{ln_no} contract_version '{m.group(1)}' contradicts src/mcp/registry.rs ({contract_ver})"
                    )
            if ambig_prog_re.search(line) and str(prog_total) not in line:
                errors.append(
                    f"{rel}:{ln_no} uses ambiguous progressive phrasing without total '{prog_total}' "
                    f"(use `{prog_total} tools ({prog_core} core + ouranix_discover_tools)` / `{prog_total} 个工具（{prog_core} 核心 + ouranix_discover_tools）`)"
                )


def check_blind_eval_integrity(errors: list[str]) -> None:
    checklist_path = ROOT / "bench" / "reports" / "BLIND_EVAL_CHECKLIST.md"
    if not checklist_path.is_file():
        errors.append("Missing bench/reports/BLIND_EVAL_CHECKLIST.md (blind_eval_web.py SHA-256 pin & post-edit checklist)")
        return
    txt = checklist_path.read_text(encoding="utf-8")
    pinned_files = (
        "scripts/blind_eval_web.py",
        "bench/test_blind_eval_web.py",
        "examples/eval_runs/deepseek_flash/renders_blind/manifest.json",
        "examples/eval_runs/gemini_4_neon_xhigh/renders_blind/manifest.json",
    )
    for rel in pinned_files:
        fp = ROOT / rel
        if not fp.is_file():
            errors.append(f"Blind-eval integrity check missing file: {rel}")
            continue
        lf_bytes = fp.read_bytes().replace(b"\r\n", b"\n")
        actual_sha = hashlib.sha256(lf_bytes).hexdigest()
        m = re.search(
            rf"\|\s*`{re.escape(rel)}`\s*\|\s*`(\d+)`\s*\|\s*`([0-9a-f]{{64}})`\s*\|",
            txt,
        )
        if not m:
            errors.append(f"bench/reports/BLIND_EVAL_CHECKLIST.md missing pinned SHA-256 row for `{rel}`")
            continue
        pinned_len, pinned_sha = int(m.group(1)), m.group(2)
        if pinned_sha != actual_sha or pinned_len != len(lf_bytes):
            errors.append(
                f"Blind-eval SHA-256 drift for `{rel}`: recorded ({pinned_len}B, {pinned_sha}) != "
                f"actual ({len(lf_bytes)}B, {actual_sha}). Re-run the checklist in "
                "bench/reports/BLIND_EVAL_CHECKLIST.md and update the pinned hash."
            )


def check_cross_checker_manifest(errors: list[str]) -> None:
    bench_dir = str(ROOT / "bench")
    if bench_dir not in sys.path:
        sys.path.insert(0, bench_dir)
    import checksums  # noqa: E402

    errors.extend(checksums.verify_all(ROOT, check_cargo_version=True))


def main() -> int:
    ap = argparse.ArgumentParser(description="Ouranix CI docs, security, asset & version sync guard")
    ap.add_argument(
        "--allow-untagged",
        action="store_true",
        help="Skip comparing Cargo.toml against the latest Git vX.Y.Z tag (for local pre-tag work only)",
    )
    args = ap.parse_args()

    errors: list[str] = []
    n_flagship = check_manifest_and_dispatch(errors)
    check_manifest_quality(errors)
    n_weak = check_weak_manifest(errors)
    check_security_doc_code_alignment(errors)
    check_manuals_and_brand_hygiene(errors)
    check_prose_number_consistency(errors, n_flagship, n_weak)
    check_web_i18n_sync(errors)
    check_zero_mojang_assets(errors)
    check_blind_eval_integrity(errors)
    check_cross_checker_manifest(errors)
    cargo_ver = check_version_sync(errors, allow_untagged=args.allow_untagged)

    if check_skills() != 0:
        errors.append("scripts/build_skills.py --check failed")

    if errors:
        for e in errors:
            print(f"[SYNC FAIL] {e}", file=sys.stderr)
        return 1
    print(
        f"[OK] Docs/Code/Security/Asset/Version sync guard passed "
        f"(version=v{cargo_ver}, flagship={n_flagship}, weak={n_weak}, SECURITY.md<->security.rs aligned, 0 Mojang textures tracked)."
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
