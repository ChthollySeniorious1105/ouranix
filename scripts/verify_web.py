#!/usr/bin/env python3
"""
Standalone Independent Ouranix Verify Web Service (`scripts/verify_web.py`).

Security & Independence Architecture:
  - Runs completely outside the Rust Ouranix engine process — NEVER imports or calls
    `ouranix` audit internals, preserving `bench/verify.py` as an independent oracle.
  - Every uploaded `.litematic` / `.schem` is untrusted input verified inside a fresh
    isolated subprocess (`bench/verify.py`) with strict upload byte cap, zip-bomb cap,
    NBT depth limit, read-only input permissions, and wall-clock execution timeout.
  - Uploaded schematic bytes are deleted immediately after verification; only compact
    JSON / HTML / SVG report artifacts are kept in a TTL-bounded temporary store
    (auto-expired after `--ttl-seconds`, and manually deletable via `DELETE /report/<id>`).
  - SVG badges (`/badge/<id>.svg`) strictly XML-escape all labels and serve:
      Content-Type: image/svg+xml; charset=utf-8
      Content-Security-Policy: default-src 'none'; sandbox
      X-Content-Type-Options: nosniff

Usage:
    python scripts/verify_web.py --host 127.0.0.1 --port 7870 --ttl-seconds 3600
"""

from __future__ import annotations

import argparse
import email.parser
import html
import json
import os
import re
import secrets
import shutil
import stat
import subprocess
import sys
import tempfile
import threading
import time
from dataclasses import dataclass
from http import HTTPStatus
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import Any
from urllib.parse import urlparse

ROOT = Path(__file__).resolve().parent.parent
VERIFY_SCRIPT = ROOT / "bench" / "verify.py"
ALLOWED_EXTS = {".litematic", ".schem"}
REPORT_ID_RE = re.compile(r"^[A-Za-z0-9_-]{6,32}$")
BADGE_CSP = "default-src 'none'; sandbox"


@dataclass
class StoredReport:
    report_id: str
    filename: str
    created_at: float
    expires_at: float
    passed: bool
    report_json: dict[str, Any]
    report_html: str
    badge_svg: str


class VerifyConfig:
    def __init__(
        self,
        *,
        max_upload_bytes: int = 32 * 1024 * 1024,
        ttl_seconds: int = 3600,
        timeout_seconds: int = 30,
        max_stored_reports: int = 256,
        public_base_url: str = "",
    ) -> None:
        self.max_upload_bytes = max_upload_bytes
        self.ttl_seconds = ttl_seconds
        self.timeout_seconds = timeout_seconds
        self.max_stored_reports = max_stored_reports
        self.public_base_url = public_base_url.rstrip("/")
        self._lock = threading.Lock()
        self._store: dict[str, StoredReport] = {}

    def purge_expired(self) -> int:
        now = time.time()
        with self._lock:
            dead = [rid for rid, item in self._store.items() if item.expires_at <= now]
            for rid in dead:
                self._store.pop(rid, None)
            return len(dead)

    def put(self, item: StoredReport) -> None:
        self.purge_expired()
        with self._lock:
            while len(self._store) >= self.max_stored_reports:
                oldest_id = min(self._store, key=lambda k: self._store[k].created_at)
                self._store.pop(oldest_id, None)
            self._store[item.report_id] = item

    def get(self, report_id: str) -> StoredReport | None:
        self.purge_expired()
        with self._lock:
            return self._store.get(report_id)

    def delete(self, report_id: str) -> bool:
        with self._lock:
            return self._store.pop(report_id, None) is not None


def _sanitize_filename(raw_name: str) -> tuple[str, str]:
    base = Path(raw_name.replace("\\", "/")).name
    base = "".join(ch if (32 <= ord(ch) < 127 and ch not in '<>:"/\\|?*') else "_" for ch in base).strip()
    if not base:
        base = "upload.litematic"
    ext = Path(base).suffix.lower()
    if ext not in ALLOWED_EXTS:
        raise ValueError(f"Unsupported file extension '{ext}'. Allowed: .litematic, .schem")
    return base[:96], ext


def _extract_multipart_file(content_type: str, body: bytes) -> tuple[str, bytes]:
    raw_msg = (
        f"Content-Type: {content_type}\r\nMIME-Version: 1.0\r\n\r\n".encode("latin-1")
        + body
    )
    msg = email.parser.BytesParser().parsebytes(raw_msg)
    if not msg.is_multipart():
        raise ValueError("Invalid multipart/form-data payload")
    for part in msg.iter_parts():
        if part.get_content_disposition() != "form-data":
            continue
        fname = part.get_filename()
        if fname:
            payload = part.get_payload(decode=True) or b""
            return fname, payload
    raise ValueError("No schematic file field found in multipart upload")


def run_isolated_verify(
    cfg: VerifyConfig,
    filename: str,
    payload: bytes,
    base_url: str,
) -> StoredReport:
    if not payload:
        raise ValueError("Empty upload payload")
    if len(payload) > cfg.max_upload_bytes:
        raise OverflowError(
            f"Upload size ({len(payload)} bytes) exceeds limit ({cfg.max_upload_bytes} bytes)"
        )
    safe_name, ext = _sanitize_filename(filename)
    report_id = secrets.token_urlsafe(9)
    badge_url = f"{base_url}/badge/{report_id}.svg"
    report_url = f"{base_url}/report/{report_id}"

    tmp_dir = Path(tempfile.mkdtemp(prefix="ouranix_verify_iso_"))
    in_dir = tmp_dir / "input"
    out_dir = tmp_dir / "output"
    in_dir.mkdir()
    out_dir.mkdir()
    in_path = in_dir / f"artifact{ext}"
    badge_path = out_dir / "badge.svg"
    html_path = out_dir / "report.html"
    try:
        in_path.write_bytes(payload)
        try:
            os.chmod(in_path, stat.S_IREAD)
        except OSError:
            pass
        cmd = [
            sys.executable,
            "-I",
            str(VERIFY_SCRIPT),
            str(in_path),
            "--json",
            "--badge-svg",
            str(badge_path),
            "--badge-label",
            "Ouranix Verify",
            "--html-report",
            str(html_path),
            "--report-title",
            safe_name,
            "--badge-url",
            badge_url,
            "--report-url",
            report_url,
        ]
        try:
            proc = subprocess.run(
                cmd,
                cwd=str(in_dir),
                capture_output=True,
                text=True,
                timeout=cfg.timeout_seconds,
                check=False,
            )
        except subprocess.TimeoutExpired as exc:
            raise TimeoutError(f"Verification timed out after {cfg.timeout_seconds}s") from exc
        if proc.returncode != 0:
            err_txt = (proc.stderr or proc.stdout or "Verification failed").strip()
            raise ValueError(err_txt[:500])
        rep = json.loads(proc.stdout)
        badge_svg = badge_path.read_text(encoding="utf-8")
        report_html = html_path.read_text(encoding="utf-8")
        l0_ok = bool((rep.get("l0_physical_gates") or {}).get("passed"))
        fmt_ok = bool(rep.get("formats_all_valid"))
        now = time.time()
        stored = StoredReport(
            report_id=report_id,
            filename=safe_name,
            created_at=now,
            expires_at=now + cfg.ttl_seconds,
            passed=(l0_ok and fmt_ok),
            report_json=rep,
            report_html=report_html,
            badge_svg=badge_svg,
        )
        cfg.put(stored)
        return stored
    finally:
        # Always erase uploaded schematic bytes immediately (restore write bit on Windows before rmtree)
        try:
            if in_path.exists():
                os.chmod(in_path, stat.S_IWRITE | stat.S_IREAD)
        except OSError:
            pass
        shutil.rmtree(tmp_dir, ignore_errors=True)


def _render_index_html(cfg: VerifyConfig) -> str:
    max_mb = cfg.max_upload_bytes // (1024 * 1024)
    ttl_min = max(1, cfg.ttl_seconds // 60)
    return (
        '<!DOCTYPE html><html lang="zh-CN"><head><meta charset="utf-8">'
        "<title>Ouranix Verify · Independent Minecraft Artifact Verifier</title>"
        "<style>"
        "body{font-family:system-ui,-apple-system,Segoe UI,sans-serif;background:#0f141a;color:#e6edf3;margin:0;padding:28px;line-height:1.6;}"
        ".wrap{max-width:760px;margin:0 auto;}.card{background:#161b22;border:1px solid #30363d;border-radius:10px;padding:22px;margin-bottom:18px;}"
        "button{background:#238636;color:#fff;border:none;border-radius:6px;padding:10px 18px;font-weight:700;cursor:pointer;}"
        "input[type=file]{display:block;margin:12px 0;color:#e6edf3;}"
        ".muted{color:#8b949e;font-size:13px;} code{background:#0d1117;padding:2px 5px;border-radius:4px;}"
        "</style></head><body><div class=\"wrap\">"
        '<div class="card"><h1>Ouranix Verify · 独立建筑验收台</h1>'
        "<p>上传任意 <code>.litematic</code> 或 <code>.schem</code> 投影文件，使用零依赖独立解码器 "
        "<code>bench/verify.py</code> 校验格式完整性、浮空块、重力块、屋顶漏洞与室内 0.6×1.8 可达性，"
        "生成可分享报告与 SVG 徽章。</p>"
        '<form method="POST" action="/upload" enctype="multipart/form-data">'
        '<label for="file">选择投影文件（.litematic / .schem）：</label>'
        '<input id="file" name="file" type="file" accept=".litematic,.schem" required>'
        '<button type="submit">独立校验并生成报告与徽章</button>'
        "</form></div>"
        '<div class="card"><h2>隐私、留存与独立性声明</h2><ul>'
        f"<li><strong>文件大小与超时限制</strong>：最大上传 {max_mb} MiB，解压上限 128 MiB，NBT 最大嵌套 64 层，单次隔离进程超时 {cfg.timeout_seconds} 秒。</li>"
        f"<li><strong>原始文件零留存</strong>：上传的投影字节在独立子进程校验结束后立即删除；仅保留脱敏校验报告与 SVG 徽章，默认 {ttl_min} 分钟后自动过期清理（亦可随时发送 <code>DELETE /report/&lt;id&gt;</code> 立即删除）。</li>"
        "<li><strong>零引擎耦合</strong>：本服务不复用 Ouranix 主引擎的 <code>audit_craft</code> 代码，独立运行纯 Python 标准库解码器作为外部对拍基准。</li>"
        "<li><strong>合同下限 ≠ 审美质量</strong>：仅输出客观物理门禁（PASS / FAIL），不打主观审美分或字母评级。</li>"
        "</ul></div></div></body></html>\n"
    )


def make_handler(cfg: VerifyConfig) -> type[BaseHTTPRequestHandler]:
    class VerifyHandler(BaseHTTPRequestHandler):
        server_version = "OuranixVerify/1.6"

        def log_message(self, format: str, *args: Any) -> None:  # noqa: A002
            return

        def _base_url(self) -> str:
            if cfg.public_base_url:
                return cfg.public_base_url
            host = self.headers.get("Host") or "127.0.0.1:7870"
            safe_host = "".join(ch for ch in host if ch.isalnum() or ch in ".:-[]")
            return f"http://{safe_host}"

        def _send_bytes(
            self,
            status: int,
            content_type: str,
            body: bytes,
            extra_headers: dict[str, str] | None = None,
        ) -> None:
            self.send_response(status)
            self.send_header("Content-Type", content_type)
            self.send_header("Content-Length", str(len(body)))
            self.send_header("X-Content-Type-Options", "nosniff")
            self.send_header("Referrer-Policy", "no-referrer")
            if extra_headers:
                for k, v in extra_headers.items():
                    self.send_header(k, v)
            self.end_headers()
            self.wfile.write(body)

        def _send_json(self, status: int, obj: dict[str, Any]) -> None:
            self._send_bytes(
                status,
                "application/json; charset=utf-8",
                json.dumps(obj, ensure_ascii=False).encode("utf-8"),
                {"Cache-Control": "no-store"},
            )

        def do_GET(self) -> None:
            parsed = urlparse(self.path)
            path = parsed.path
            if path in ("/", "/index.html"):
                self._send_bytes(
                    HTTPStatus.OK,
                    "text/html; charset=utf-8",
                    _render_index_html(cfg).encode("utf-8"),
                    {
                        "Content-Security-Policy": "default-src 'self'; style-src 'unsafe-inline'; object-src 'none'; frame-ancestors 'none'",
                        "X-Frame-Options": "DENY",
                    },
                )
                return
            if path == "/health":
                self._send_json(HTTPStatus.OK, {"ok": True, "verifier": "ouranix-verify-web/1.6", "ttl_seconds": cfg.ttl_seconds})
                return
            if path.startswith("/badge/") and path.endswith(".svg"):
                rid = path[len("/badge/") : -len(".svg")]
                if not REPORT_ID_RE.match(rid):
                    self._send_json(HTTPStatus.BAD_REQUEST, {"ok": False, "error": "Invalid badge id"})
                    return
                item = cfg.get(rid)
                if item is None:
                    self._send_json(HTTPStatus.NOT_FOUND, {"ok": False, "error": "Report not found or expired"})
                    return
                self._send_bytes(
                    HTTPStatus.OK,
                    "image/svg+xml; charset=utf-8",
                    item.badge_svg.encode("utf-8"),
                    {
                        "Content-Security-Policy": BADGE_CSP,
                        "Cache-Control": "public, max-age=300",
                    },
                )
                return
            if path.startswith("/report/"):
                rest = path[len("/report/") :]
                as_json = rest.endswith(".json")
                rid = rest[:-5] if as_json else rest
                if not REPORT_ID_RE.match(rid):
                    self._send_json(HTTPStatus.BAD_REQUEST, {"ok": False, "error": "Invalid report id"})
                    return
                item = cfg.get(rid)
                if item is None:
                    self._send_json(HTTPStatus.NOT_FOUND, {"ok": False, "error": "Report not found or expired"})
                    return
                if as_json:
                    self._send_json(
                        HTTPStatus.OK,
                        {
                            "ok": True,
                            "id": item.report_id,
                            "filename": item.filename,
                            "passed": item.passed,
                            "expires_at": int(item.expires_at),
                            "report": item.report_json,
                        },
                    )
                else:
                    self._send_bytes(
                        HTTPStatus.OK,
                        "text/html; charset=utf-8",
                        item.report_html.encode("utf-8"),
                        {
                            "Content-Security-Policy": "default-src 'self'; style-src 'unsafe-inline'; img-src 'self'; object-src 'none'; frame-ancestors 'none'",
                            "X-Frame-Options": "DENY",
                        },
                    )
                return
            self._send_json(HTTPStatus.NOT_FOUND, {"ok": False, "error": "Not found"})

        def do_DELETE(self) -> None:
            parsed = urlparse(self.path)
            if parsed.path.startswith("/report/"):
                rid = parsed.path[len("/report/") :]
                if not REPORT_ID_RE.match(rid):
                    self._send_json(HTTPStatus.BAD_REQUEST, {"ok": False, "error": "Invalid report id"})
                    return
                deleted = cfg.delete(rid)
                if not deleted:
                    self._send_json(HTTPStatus.NOT_FOUND, {"ok": False, "error": "Report not found"})
                    return
                self._send_json(HTTPStatus.OK, {"ok": True, "deleted": rid})
                return
            self._send_json(HTTPStatus.NOT_FOUND, {"ok": False, "error": "Not found"})

        def do_POST(self) -> None:
            parsed = urlparse(self.path)
            if parsed.path not in ("/api/verify", "/upload"):
                self._send_json(HTTPStatus.NOT_FOUND, {"ok": False, "error": "Not found"})
                return
            try:
                content_len = int(self.headers.get("Content-Length", "0"))
            except ValueError:
                self._send_json(HTTPStatus.BAD_REQUEST, {"ok": False, "error": "Invalid Content-Length"})
                return
            if content_len <= 0:
                self._send_json(HTTPStatus.BAD_REQUEST, {"ok": False, "error": "Empty request body"})
                return
            if content_len > cfg.max_upload_bytes + 65536:
                self._send_json(
                    HTTPStatus.REQUEST_ENTITY_TOO_LARGE,
                    {"ok": False, "error": f"Upload exceeds limit ({cfg.max_upload_bytes} bytes)"},
                )
                return
            body = self.rfile.read(content_len)
            ctype = self.headers.get("Content-Type", "")
            try:
                if ctype.lower().startswith("multipart/form-data"):
                    fname, payload = _extract_multipart_file(ctype, body)
                else:
                    fname = self.headers.get("X-Filename") or "upload.litematic"
                    payload = body
                base_url = self._base_url()
                stored = run_isolated_verify(cfg, fname, payload, base_url)
            except OverflowError as exc:
                self._send_json(HTTPStatus.REQUEST_ENTITY_TOO_LARGE, {"ok": False, "error": str(exc)})
                return
            except TimeoutError as exc:
                self._send_json(HTTPStatus.GATEWAY_TIMEOUT, {"ok": False, "error": str(exc)})
                return
            except ValueError as exc:
                self._send_json(HTTPStatus.BAD_REQUEST, {"ok": False, "error": str(exc)})
                return

            if parsed.path == "/upload":
                self.send_response(HTTPStatus.SEE_OTHER)
                self.send_header("Location", f"/report/{stored.report_id}")
                self.send_header("Content-Length", "0")
                self.end_headers()
                return

            self._send_json(
                HTTPStatus.OK,
                {
                    "ok": True,
                    "id": stored.report_id,
                    "filename": stored.filename,
                    "passed": stored.passed,
                    "report_url": f"{base_url}/report/{stored.report_id}",
                    "report_json_url": f"{base_url}/report/{stored.report_id}.json",
                    "badge_url": f"{base_url}/badge/{stored.report_id}.svg",
                    "delete_url": f"{base_url}/report/{stored.report_id}",
                    "expires_in_seconds": cfg.ttl_seconds,
                    "report": stored.report_json,
                },
            )

    return VerifyHandler


def create_server(host: str, port: int, cfg: VerifyConfig) -> ThreadingHTTPServer:
    return ThreadingHTTPServer((host, port), make_handler(cfg))


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="Standalone independent Ouranix Verify web service")
    ap.add_argument("--host", default="127.0.0.1", help="Bind address (default 127.0.0.1)")
    ap.add_argument("--port", type=int, default=7870, help="HTTP port (default 7870)")
    ap.add_argument("--max-upload-mb", type=int, default=32, help="Max upload size in MiB (default 32)")
    ap.add_argument("--ttl-seconds", type=int, default=3600, help="Report retention TTL in seconds (default 3600)")
    ap.add_argument("--timeout-seconds", type=int, default=30, help="Subprocess timeout in seconds (default 30)")
    ap.add_argument("--public-base-url", default="", help="Optional public base URL for badge/report links")
    args = ap.parse_args(argv)

    cfg = VerifyConfig(
        max_upload_bytes=max(1, args.max_upload_mb) * 1024 * 1024,
        ttl_seconds=max(60, args.ttl_seconds),
        timeout_seconds=max(5, args.timeout_seconds),
        public_base_url=args.public_base_url,
    )
    srv = create_server(args.host, args.port, cfg)
    print(f"[Ouranix Verify Web] Listening on http://{args.host}:{args.port} (isolated subprocess, TTL={cfg.ttl_seconds}s)")
    try:
        srv.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        srv.server_close()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
