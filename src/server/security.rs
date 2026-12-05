#![allow(unused_imports)]
use crate::export_mca::{
    export_legacy_schematic, export_litematic_with_version, export_schem_v3, export_world_mc12111,
    patch_world_mc_inplace,
};
use crate::import_world::{
    apply_parsed_ovox, apply_parsed_schematic, inspect_schematic_header, parse_ovox_bytes,
    parse_schematic_bytes_offlock, ImportOptions,
};
use crate::mapart::{build_mapart_in_world, preview_mapart, MapArtConfig};
use crate::mc_version::{normalize_mod_loader, McVersion};
use crate::mcp::{execute_tool, handle_mcp_payload_with_profile};
use crate::mesher::{mesh_chunks_parallel, mesh_lod_superchunk_binary, render_minimap_png};
use crate::projects::{now_unix, sanitize_world_id, WorkflowEntry, WorkflowManager};
use crate::resolve::resolve_world;
use axum::body::Bytes;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{DefaultBodyLimit, Path as AxumPath, Query, Request, State};
use axum::http::{header, HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use futures_util::{FutureExt, SinkExt, StreamExt};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::convert::Infallible;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use super::AppState;


/// Extract bare hostname from a `Host` header value (handles `127.0.0.1:7860`, `localhost`, `[::1]:7860`).
pub(crate) fn extract_host_name(raw_host: &str) -> String {
    let trimmed = raw_host.trim();
    if let Some(rest) = trimmed.strip_prefix('[') {
        if let Some(end) = rest.find(']') {
            return rest[..end].to_ascii_lowercase();
        }
    }
    trimmed
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

/// Extract bare hostname from an HTTP `Origin` header value (`http://localhost:7860` -> `localhost`).
pub(crate) fn extract_origin_host(raw_origin: &str) -> Option<String> {
    let trimmed = raw_origin.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("null") {
        return None;
    }
    let after_scheme = trimmed
        .strip_prefix("http://")
        .or_else(|| trimmed.strip_prefix("https://"))?;
    let authority = after_scheme.split('/').next().unwrap_or("");
    let host = extract_host_name(authority);
    if host.is_empty() {
        None
    } else {
        Some(host)
    }
}

pub(crate) fn is_local_hostname(host: &str) -> bool {
    matches!(host, "127.0.0.1" | "localhost" | "::1")
}

pub(super) fn constant_time_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (&x, &y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub(super) fn extract_query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key && !v.is_empty() {
                return Some(v.to_string());
            }
        }
    }
    None
}

pub(super) fn extract_cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    let raw = headers.get(header::COOKIE)?.to_str().ok()?;
    for part in raw.split(';') {
        if let Some((k, v)) = part.trim().split_once('=') {
            if k.trim() == name && !v.trim().is_empty() {
                return Some(v.trim().to_string());
            }
        }
    }
    None
}

pub(super) fn request_has_valid_token(headers: &HeaderMap, query: Option<&str>, expected: &str) -> bool {
    if let Some(auth) = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) {
        if let Some(tok) = auth.trim().strip_prefix("Bearer ").or_else(|| auth.trim().strip_prefix("bearer ")) {
            if constant_time_eq(tok.trim(), expected) {
                return true;
            }
        }
    }
    if let Some(tok) = headers
        .get("x-ouranix-token")
        .or_else(|| headers.get("x-ouranos-token"))
        .and_then(|v| v.to_str().ok())
    {
        if constant_time_eq(tok.trim(), expected) {
            return true;
        }
    }
    if let Some(q) = query {
        if let Some(tok) = extract_query_param(q, "token") {
            if constant_time_eq(&tok, expected) {
                return true;
            }
        }
    }
    if let Some(tok) = extract_cookie_value(headers, "ouranix_token")
        .or_else(|| extract_cookie_value(headers, "ouranos_token"))
    {
        if constant_time_eq(&tok, expected) {
            return true;
        }
    }
    false
}

/// Global panic-isolation middleware: converts any unexpected handler panic into HTTP 500 JSON
/// instead of terminating the entire Ouranix server process.
pub(super) async fn catch_panic_middleware(req: Request, next: Next) -> Response {
    let path = req.uri().path().to_string();
    match std::panic::AssertUnwindSafe(next.run(req)).catch_unwind().await {
        Ok(resp) => resp,
        Err(payload) => {
            let msg = if let Some(s) = payload.downcast_ref::<&str>() {
                (*s).to_string()
            } else if let Some(s) = payload.downcast_ref::<String>() {
                s.clone()
            } else {
                "unknown panic payload".to_string()
            };
            eprintln!("[Ouranix HTTP PANIC] recovered on {}: {}", path, msg);
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({
                    "ok": false,
                    "error": format!("Internal server error (recovered from panic): {}", msg)
                })),
            )
                .into_response()
        }
    }
}

pub(super) async fn drain_small_body(req: Request) {
    // Drain small request bodies (up to 4 KiB) before returning an early 401/403 so Hyper closes
    // cleanly with TCP FIN instead of TCP RST on Windows (which can drop the error payload).
    let _ = axum::body::to_bytes(req.into_body(), 4096).await;
}

/// Local-only security guard (Host anti-DNS-rebinding + Origin anti-CSRF + dynamic non-wildcard CORS
/// + optional `--auth-token` gate). Remote access is ONLY permitted when `--allow-remote` is enabled.
pub(super) async fn security_and_cors_middleware(
    State(st): State<Arc<AppState>>,
    req: Request,
    next: Next,
) -> Response {
    let method = req.method().clone();
    let path = req.uri().path().to_string();
    let query = req.uri().query().map(|s| s.to_string());
    let headers = req.headers().clone();

    // 1. Host header check (prevents DNS rebinding attacks against local 127.0.0.1 engine)
    if !st.allow_remote {
        if let Some(raw_host) = headers.get(header::HOST).and_then(|v| v.to_str().ok()) {
            let host = extract_host_name(raw_host);
            if !host.is_empty() && !is_local_hostname(&host) {
                drain_small_body(req).await;
                return (
                    StatusCode::FORBIDDEN,
                    Json(json!({
                        "ok": false,
                        "error": format!(
                            "Blocked non-local Host '{}'. Ouranix defaults to local-only mode; restart with `--allow-remote` to permit remote access.",
                            raw_host
                        )
                    })),
                )
                    .into_response();
            }
        }
    }

    // 2. Origin header check (blocks arbitrary external websites from calling local /mcp or /api/*)
    let incoming_origin = headers
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string());
    if let Some(ref orig) = incoming_origin {
        if !st.allow_remote {
            let ok_local = extract_origin_host(orig)
                .map(|h| is_local_hostname(&h))
                .unwrap_or(false);
            if !ok_local {
                drain_small_body(req).await;
                return (
                    StatusCode::FORBIDDEN,
                    Json(json!({
                        "ok": false,
                        "error": format!(
                            "Blocked cross-origin browser request from '{}'. Restart with `--allow-remote` to allow non-local origins.",
                            orig
                        )
                    })),
                )
                    .into_response();
            }
        }
    }

    // 3. Optional `--auth-token` enforcement on protected routes (preflight OPTIONS passes cleanly)
    let mut set_auth_cookie: Option<String> = None;
    if let Some(ref expected_token) = st.auth_token {
        if !expected_token.is_empty() && method != Method::OPTIONS {
            let is_public_static = path == "/"
                || path == "/manual"
                || path == "/studio.css"
                || path.starts_with("/js/")
                || path.starts_with("/vendor/")
                || path.starts_with("/assets/");
            if is_public_static {
                if let Some(ref q) = query {
                    if let Some(tok) = extract_query_param(q, "token") {
                        if constant_time_eq(&tok, expected_token) {
                            set_auth_cookie = Some(tok);
                        }
                    }
                }
            } else if !request_has_valid_token(&headers, query.as_deref(), expected_token) {
                drain_small_body(req).await;
                return (
                    StatusCode::UNAUTHORIZED,
                    Json(json!({
                        "ok": false,
                        "error": "Unauthorized: missing or invalid Ouranix auth token (supply `Authorization: Bearer <token>`, `X-Ouranix-Token`, or `?token=<token>`)."
                    })),
                )
                    .into_response();
            }
        }
    }

    let mut resp = next.run(req).await;
    if let Some(tok) = set_auth_cookie {
        let cookie_val = format!("ouranix_token={}; Path=/; HttpOnly; SameSite=Lax", tok);
        if let Ok(hv) = HeaderValue::from_str(&cookie_val) {
            resp.headers_mut().append(header::SET_COOKIE, hv);
        }
    }
    resp
}


pub(super) fn cors_headers_for(st: &AppState, req_headers: &HeaderMap) -> HeaderMap {
    let mut h = HeaderMap::new();
    let incoming_origin = req_headers
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty());

    if let Some(orig) = incoming_origin {
        let allowed = st.allow_remote
            || extract_origin_host(orig)
                .map(|host| is_local_hostname(&host))
                .unwrap_or(false);
        if allowed {
            if let Ok(hv) = HeaderValue::from_str(orig) {
                h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, hv);
                h.insert(header::VARY, HeaderValue::from_static("Origin"));
            }
        }
    }
    h.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET, POST, DELETE, OPTIONS"),
    );
    h.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static("Content-Type, Accept, Mcp-Session-Id, MCP-Protocol-Version, Last-Event-ID, Authorization, X-Ouranix-Token, X-Ouranos-Token"),
    );
    h.insert(
        header::ACCESS_CONTROL_EXPOSE_HEADERS,
        HeaderValue::from_static("Mcp-Session-Id, MCP-Protocol-Version"),
    );
    h
}

