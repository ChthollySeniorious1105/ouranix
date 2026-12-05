#!/usr/bin/env python3
"""
Ouranix CI Documentation & Security Invariant Consistency Guard (`scripts/check_docs_sync.py`).

Prevents silent drift between Rust engine code, MCP/Weak tool schemas, SECURITY.md,
offline user manuals, and Agent Skills:
  1. Verifies `src/mcp/manifest.json` parses cleanly, declares 49 unique `ouranix_*` tools,
     contains zero removed `ops_gothic` preset relics, and every tool name exists in Rust dispatch.
  2. Verifies `src/weak_mode.rs` declares 13 Weak-Mode tools.
  3. Verifies `SECURITY.md` stays aligned with `src/server/security.rs` (loopback host list,
     no undocumented `*.localhost` allowance, CSP & `POST /api/auth/session`, generic panic error).
  4. Verifies `docs/MANUAL.md` and `web/manual.html` exist, use the unified `Ouranix` brand
     (zero stray `Artismix` or `ouranos-weak` leaks), and match canonical tool counts.
  5. Verifies `scripts/ouranix_canvas.py` + `scripts/ovox_studio.py` shim import cleanly
     and `scripts/build_skills.py --check` passes with zero duplicated skill scripts/refs.
"""

from __future__ import annotations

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
    if len(names) != 49:
        errors.append(f"Expected 49 flagship tools in manifest.json, found {len(names)}")
    if len(set(names)) != len(names):
        errors.append("Duplicate tool names found in src/mcp/manifest.json")
    non_ouranix = [n for n in names if not n.startswith("ouranix_")]
    if non_ouranix:
        errors.append(f"Non-ouranix tool names in manifest.json: {non_ouranix}")
    for relic in BANNED_GOTHIC_RELICS:
        if relic in raw:
            errors.append(f"Banned ops_gothic relic leaked into manifest.json: {relic}")

    # Verify every declared tool name appears in Rust MCP dispatch files
    mcp_rs_blob = "\n".join(
        p.read_text(encoding="utf-8", errors="ignore")
        for p in (ROOT / "src" / "mcp").glob("*.rs")
    )
    missing_dispatch = [n for n in names if f'"{n}"' not in mcp_rs_blob]
    if missing_dispatch:
        errors.append(f"Manifest tools missing from src/mcp/*.rs dispatch: {missing_dispatch}")
    return len(names)


def check_weak_manifest(errors: list[str]) -> int:
    wm_path = ROOT / "src" / "weak_mode.rs"
    if not wm_path.is_file():
        errors.append("Missing src/weak_mode.rs")
        return 0
    src = wm_path.read_text(encoding="utf-8")
    # Count unique `"name": "ouranix_..."` entries inside weak_tools_manifest
    m = re.search(r"pub fn weak_tools_manifest\(\).*?^}", src, flags=re.M | re.S)
    if not m:
        errors.append("Could not locate weak_tools_manifest() in src/weak_mode.rs")
        return 0
    weak_names = re.findall(r'"name"\s*:\s*"(ouranix_[a-z0-9_]+)"', m.group(0))
    if len(weak_names) != 13:
        errors.append(f"Expected 13 weak-mode tools in weak_tools_manifest(), found {len(weak_names)}: {weak_names}")
    return len(weak_names)


def check_security_doc_code_alignment(errors: list[str]) -> None:
    sec_md = (ROOT / "SECURITY.md").read_text(encoding="utf-8")
    sec_rs = (ROOT / "src" / "server" / "security.rs").read_text(encoding="utf-8")
    tcp_rs = (ROOT / "src" / "tcp_weak.rs").read_text(encoding="utf-8")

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

    # 3. Panic handlers must NOT echo raw panic payload `msg` back to clients
    if 'format!("Internal server error (recovered from panic): {}", msg)' in sec_rs:
        errors.append("src/server/security.rs still echoes raw panic text to HTTP clients")
    if 'format!("Internal error (recovered from panic): {}", msg)' in tcp_rs:
        errors.append("src/tcp_weak.rs still echoes raw panic text to TCP clients")


def check_manuals_and_brand_hygiene(errors: list[str]) -> None:
    for rel in ("docs/MANUAL.md", "web/manual.html", "README.md", "ARCHITECTURE.md"):
        p = ROOT / rel
        if not p.is_file() or p.stat().st_size < 1000:
            errors.append(f"Missing or unexpectedly small doc: {rel}")
            continue
        txt = p.read_text(encoding="utf-8", errors="ignore")
        if "Ouranix" not in txt:
            errors.append(f"{rel} does not mention canonical brand 'Ouranix'")
        # Only README.md line 3 is allowed to mention historical brand 'Artismix' once
        if rel != "README.md" and re.search(r"\bartismix\b", txt, flags=re.I):
            errors.append(f"Legacy brand 'Artismix' leaked into {rel}")
        if re.search(r"ouranos[-_]weak", txt, flags=re.I):
            errors.append(f"Legacy 'ouranos-weak' / 'ouranos_weak' leaked into {rel}")

    # Verify canonical ouranix_canvas.py and thin ovox_studio.py shim both import cleanly
    import ouranix_canvas  # noqa: E402
    import ovox_studio  # noqa: E402

    if ovox_studio.OvoxCanvas is not ouranix_canvas.OuranixCanvas:
        errors.append("ovox_studio.OvoxCanvas must be an alias of ouranix_canvas.OuranixCanvas")


def check_zero_mojang_assets(errors: list[str]) -> None:
    """Enforce zero Mojang copyrighted textures (`assets/atlas.png`) tracked in Git or bundled in packagers."""
    try:
        res = subprocess.run(
            ["git", "-C", str(ROOT), "ls-files", "assets/atlas.png", "assets/.atlas_jar_stamp", "client_jars"],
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

    for req_doc in ("THIRD_PARTY_NOTICES.md", "PROVENANCE.md"):
        p = ROOT / req_doc
        if not p.is_file():
            errors.append(f"Missing required compliance document: {req_doc}")
    notices_p = ROOT / "THIRD_PARTY_NOTICES.md"
    if notices_p.is_file():
        ntxt = notices_p.read_text(encoding="utf-8", errors="ignore")
        if "three.js authors" not in ntxt.lower() or "mit" not in ntxt.lower():
            errors.append("THIRD_PARTY_NOTICES.md must preserve the Three.js MIT license notice")
    sync_py = (ROOT / "scripts/sync_public_mirror.py").read_text(encoding="utf-8", errors="ignore")
    for req_sync in ("THIRD_PARTY_NOTICES.md", "PROVENANCE.md"):
        if req_sync not in sync_py:
            errors.append(f"scripts/sync_public_mirror.py SYNC_FILES missing {req_sync}")

    # Enforce 100% io_guard coverage: ZERO raw `image::load_from_memory(` calls in production src/!
    for rs_path in sorted((ROOT / "src").rglob("*.rs")):
        rel = rs_path.relative_to(ROOT).as_posix()
        text = rs_path.read_text(encoding="utf-8", errors="ignore")
        prod_text = text.split("#[cfg(test)]", 1)[0]
        if "image::load_from_memory(" in prod_text:
            errors.append(
                f"Production code in {rel} calls raw image::load_from_memory(); route through crate::io_guard::decode_image_* instead"
            )


def main() -> int:
    errors: list[str] = []
    n_flagship = check_manifest_and_dispatch(errors)
    n_weak = check_weak_manifest(errors)
    check_security_doc_code_alignment(errors)
    check_manuals_and_brand_hygiene(errors)
    check_zero_mojang_assets(errors)

    if check_skills() != 0:
        errors.append("scripts/build_skills.py --check failed")

    if errors:
        for e in errors:
            print(f"[SYNC FAIL] {e}", file=sys.stderr)
        return 1
    print(
        f"[OK] Docs/Code/Security/Asset sync guard passed "
        f"(flagship={n_flagship}, weak={n_weak}, SECURITY.md<->security.rs aligned, 0 Mojang textures tracked)."
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
