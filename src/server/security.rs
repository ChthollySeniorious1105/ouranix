use super::AppState;
use crate::audit_log::{AuditRecord, now_unix_ms, sanitize_query_for_audit};
use axum::Json;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use futures_util::FutureExt;
use serde_json::json;
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Default TTL (seconds) for single-use browser login exchange codes minted by `POST /api/auth/exchange`.
pub const DEFAULT_EXCHANGE_CODE_TTL_SECS: u64 = 60;
const MAX_EXCHANGE_CODES: usize = 128;
static EXCHANGE_NONCE_COUNTER: AtomicU64 = AtomicU64::new(1);

/// Bounded, short-TTL, single-use nonce store for browser first-login cookie exchange (`POST /api/auth/exchange`
/// -> `GET /?code=<nonce>` or `POST /api/auth/session` with `{"code":"..."}`).
#[derive(Debug, Default)]
pub struct AuthExchangeStore {
    entries: Vec<(String, Instant)>,
}

impl AuthExchangeStore {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    fn prune_expired(&mut self, now: Instant) {
        self.entries.retain(|(_, exp)| *exp > now);
    }

    fn generate_nonce() -> String {
        use std::collections::hash_map::RandomState;
        use std::hash::{BuildHasher, Hasher};
        use std::time::{SystemTime, UNIX_EPOCH};

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let pid = std::process::id();
        let seq = EXCHANGE_NONCE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let mut out = String::with_capacity(48);
        for round in 0u64..3 {
            let mut h = RandomState::new().build_hasher();
            h.write_u64(round);
            h.write_u64(seq);
            h.write_u128(nanos);
            h.write_u32(pid);
            out.push_str(&format!("{:016x}", h.finish()));
        }
        out
    }

    /// Mint a new single-use exchange code valid for `ttl_secs` (clamped to `5..=300` seconds).
    pub fn mint(&mut self, ttl_secs: u64) -> (String, u64) {
        let now = Instant::now();
        self.prune_expired(now);
        while self.entries.len() >= MAX_EXCHANGE_CODES {
            self.entries.remove(0);
        }
        let clamped_ttl = ttl_secs.clamp(5, 300);
        let code = Self::generate_nonce();
        self.entries
            .push((code.clone(), now + Duration::from_secs(clamped_ttl)));
        (code, clamped_ttl)
    }

    /// Atomically validate and consume `candidate` using constant-time comparison across all active entries.
    /// Returns `true` at most once per minted code; expired or replayed codes always return `false`.
    pub fn consume(&mut self, candidate: &str) -> bool {
        let trimmed = candidate.trim();
        if trimmed.is_empty() {
            return false;
        }
        let now = Instant::now();
        self.prune_expired(now);
        let mut matched_idx: Option<usize> = None;
        for (idx, (stored, _)) in self.entries.iter().enumerate() {
            if constant_time_eq(stored, trimmed) {
                matched_idx = Some(idx);
            }
        }
        if let Some(idx) = matched_idx {
            self.entries.remove(idx);
            true
        } else {
            false
        }
    }

    #[cfg(test)]
    pub(crate) fn insert_with_expiry_for_test(&mut self, code: String, expires_at: Instant) {
        self.entries.push((code, expires_at));
    }
}

/// Default maximum concurrent in-flight HTTP requests on `/api/*`, `/mcp`, `/sse`, `/messages`
/// (matches Pure-TCP `MAX_TCP_CONNECTIONS = 64`).
pub const DEFAULT_HTTP_MAX_CONCURRENT: usize = 64;
/// Default token-bucket rate limit in local-only mode (high enough that Studio parallel chunk
/// fetches never throttle while still bounding runaway scripts).
pub const DEFAULT_HTTP_RATE_LOCAL_RPS: f64 = 240.0;
pub const DEFAULT_HTTP_RATE_LOCAL_BURST: f64 = 480.0;
/// Tighter token-bucket rate limit when `--allow-remote` is enabled.
pub const DEFAULT_HTTP_RATE_REMOTE_RPS: f64 = 60.0;
pub const DEFAULT_HTTP_RATE_REMOTE_BURST: f64 = 120.0;
const MAX_RATE_BUCKETS: usize = 1024;

#[derive(Clone, Debug)]
struct TokenBucket {
    tokens: f64,
    last_refill: Instant,
}

/// Bounded in-memory token-bucket rate limiter keyed by client identity.
#[derive(Debug)]
pub struct HttpRateLimiter {
    refill_per_sec: f64,
    burst: f64,
    buckets: HashMap<String, TokenBucket>,
}

impl HttpRateLimiter {
    pub fn new(refill_per_sec: f64, burst: f64) -> Self {
        Self {
            refill_per_sec: refill_per_sec.max(0.01),
            burst: burst.max(1.0),
            buckets: HashMap::new(),
        }
    }

    pub fn for_mode(allow_remote: bool) -> Self {
        if allow_remote {
            Self::new(DEFAULT_HTTP_RATE_REMOTE_RPS, DEFAULT_HTTP_RATE_REMOTE_BURST)
        } else {
            Self::new(DEFAULT_HTTP_RATE_LOCAL_RPS, DEFAULT_HTTP_RATE_LOCAL_BURST)
        }
    }

    /// Consume one token for `client_key`. Returns `Ok(())` or `Err(retry_after_secs)`.
    pub fn check(&mut self, client_key: &str) -> Result<(), u64> {
        let now = Instant::now();
        if !self.buckets.contains_key(client_key) && self.buckets.len() >= MAX_RATE_BUCKETS {
            // Only evict idle buckets that have already refilled to full `burst` so rotating
            // keys/IPs can NEVER evict an actively-throttled client and reset its rate limit.
            let full_threshold = self.burst - 1e-6;
            let evict_idle = self
                .buckets
                .iter()
                .filter(|(_, b)| {
                    let elapsed = now.saturating_duration_since(b.last_refill).as_secs_f64();
                    (b.tokens + elapsed * self.refill_per_sec).min(self.burst) >= full_threshold
                })
                .min_by_key(|(_, b)| b.last_refill)
                .map(|(k, _)| k.clone());
            match evict_idle {
                Some(k) => {
                    self.buckets.remove(&k);
                }
                None => {
                    // All MAX_RATE_BUCKETS slots belong to actively-consuming clients: reject overflow.
                    return Err(1);
                }
            }
        }
        let b = self
            .buckets
            .entry(client_key.to_string())
            .or_insert_with(|| TokenBucket {
                tokens: self.burst,
                last_refill: now,
            });
        let elapsed = now.saturating_duration_since(b.last_refill).as_secs_f64();
        b.tokens = (b.tokens + elapsed * self.refill_per_sec).min(self.burst);
        b.last_refill = now;
        if b.tokens >= 1.0 {
            b.tokens -= 1.0;
            Ok(())
        } else {
            let needed = (1.0 - b.tokens) / self.refill_per_sec;
            Err(needed.ceil().max(1.0) as u64)
        }
    }
}

fn is_trusted_proxy_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
        IpAddr::V6(v6) => {
            v6.is_loopback()
                || (v6.segments()[0] & 0xfe00) == 0xfc00
                || v6
                    .to_ipv4_mapped()
                    .is_some_and(|v4| v4.is_loopback() || v4.is_private() || v4.is_link_local())
        }
    }
}

/// Resolve the rate-limit bucket key & audit actor IP for an HTTP request.
///
/// - By default (`trusted_proxy == false`), strictly uses the real TCP socket peer IP so remote
///   callers cannot bypass rate limiting by forging `X-Forwarded-For` or rotating session headers.
/// - When `--trusted-proxy` is enabled AND the direct TCP socket peer is a loopback/private proxy,
///   takes the **rightmost** valid IP in `X-Forwarded-For` (the hop appended by the immediate
///   reverse proxy), neutralizing attacker-prepended fake leading XFF entries.
pub(crate) fn rate_limit_client_key(
    st: &AppState,
    headers: &HeaderMap,
    peer: Option<SocketAddr>,
) -> String {
    if st.trusted_proxy
        && let Some(peer_addr) = peer
        && is_trusted_proxy_ip(peer_addr.ip())
        && let Some(xff) = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok())
        && let Some(last_hop) = xff.rsplit(',').map(str::trim).find(|s| !s.is_empty())
        && let Ok(parsed_ip) = last_hop.parse::<IpAddr>()
    {
        return parsed_ip.to_string();
    }
    peer.map(|p| p.ip().to_string())
        .unwrap_or_else(|| "local".to_string())
}

fn is_rate_and_concurrency_guarded(path: &str) -> bool {
    path.starts_with("/api/") || path == "/mcp" || path == "/sse" || path == "/messages"
}

/// Extract bare hostname from a `Host` header value (handles `127.0.0.1:7860`, `localhost`, `[::1]:7860`).
pub(crate) fn extract_host_name(raw_host: &str) -> String {
    let trimmed = raw_host.trim();
    if let Some(rest) = trimmed.strip_prefix('[')
        && let Some(end) = rest.find(']')
    {
        return rest[..end].to_ascii_lowercase();
    }
    trimmed.split(':').next().unwrap_or("").to_ascii_lowercase()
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
    if host.is_empty() { None } else { Some(host) }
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
        if let Some((k, v)) = pair.split_once('=')
            && k == key
            && !v.is_empty()
        {
            return Some(v.to_string());
        }
    }
    None
}

pub(super) fn extract_cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    let raw = headers.get(header::COOKIE)?.to_str().ok()?;
    for part in raw.split(';') {
        if let Some((k, v)) = part.trim().split_once('=')
            && k.trim() == name
            && !v.trim().is_empty()
        {
            return Some(v.trim().to_string());
        }
    }
    None
}

/// Header/cookie-only token validator (`Authorization: Bearer`, `X-Ouranix-Token`, or `HttpOnly`
/// `ouranix_token` cookie). Deliberately ignores `?token=` query parameters so credentials never
/// leak into reverse-proxy access logs, browser history, or `Referer` headers.
pub(super) fn request_has_valid_token(
    headers: &HeaderMap,
    _query: Option<&str>,
    expected: &str,
) -> bool {
    if let Some(auth) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        && let Some(tok) = auth
            .trim()
            .strip_prefix("Bearer ")
            .or_else(|| auth.trim().strip_prefix("bearer "))
        && constant_time_eq(tok.trim(), expected)
    {
        return true;
    }
    if let Some(tok) = headers
        .get("x-ouranix-token")
        .or_else(|| headers.get("x-ouranos-token"))
        .and_then(|v| v.to_str().ok())
        && constant_time_eq(tok.trim(), expected)
    {
        return true;
    }
    if let Some(tok) = extract_cookie_value(headers, "ouranix_token")
        .or_else(|| extract_cookie_value(headers, "ouranos_token"))
        && constant_time_eq(&tok, expected)
    {
        return true;
    }
    false
}

/// Global panic-isolation middleware: converts any unexpected handler panic into HTTP 500 JSON
/// instead of terminating the entire Ouranix server process, and rolls back any dangling
/// uncommitted world transactions left behind by the unwound task.
pub(super) async fn catch_panic_middleware(
    State(st): State<Arc<AppState>>,
    req: Request,
    next: Next,
) -> Response {
    let path = req.uri().path().to_string();
    match std::panic::AssertUnwindSafe(next.run(req))
        .catch_unwind()
        .await
    {
        Ok(resp) => resp,
        Err(payload) => {
            let msg = if let Some(s) = payload.downcast_ref::<&str>() {
                (*s).to_string()
            } else if let Some(s) = payload.downcast_ref::<String>() {
                s.clone()
            } else {
                "unknown panic payload".to_string()
            };
            let rolled = st.workflows.rollback_dangling_transactions();
            eprintln!(
                "[Ouranix HTTP PANIC] recovered on {} (rolled_back_tx={}): {}",
                path, rolled, msg
            );
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({
                    "ok": false,
                    "error": "Internal server error (request recovered safely; see server logs for details)."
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
    let t0 = Instant::now();
    let method = req.method().clone();
    let path = req.uri().path().to_string();
    let query = req.uri().query().map(|s| s.to_string());
    let headers = req.headers().clone();
    let peer_addr = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ci| ci.0);
    let client_key = rate_limit_client_key(&st, &headers, peer_addr);
    let op_label = format!("{} {}", method.as_str(), path);

    // 1. Host header check (prevents DNS rebinding attacks against local 127.0.0.1 engine)
    if !st.allow_remote
        && let Some(raw_host_val) = headers.get(header::HOST)
    {
        let raw_host_opt = raw_host_val.to_str().ok();
        let is_valid_local = raw_host_opt
            .map(|s| {
                let host = extract_host_name(s);
                !host.is_empty() && is_local_hostname(&host)
            })
            .unwrap_or(false);
        if !is_valid_local {
            let raw_disp = raw_host_opt.unwrap_or("<non-utf8>");
            drain_small_body(req).await;
            st.audit_log.record(AuditRecord {
                ts_unix_ms: now_unix_ms(),
                channel: "http",
                actor: client_key,
                world_id: None,
                op: op_label,
                profile: None,
                status: "blocked",
                duration_ms: t0.elapsed().as_millis() as u64,
                args_summary: sanitize_query_for_audit(query.as_deref()),
                error: Some(format!("Blocked non-local Host '{}'", raw_disp)),
                ..Default::default()
            });
            return (
                StatusCode::FORBIDDEN,
                Json(json!({
                    "ok": false,
                    "error": format!(
                        "Blocked non-local Host '{}'. Ouranix defaults to local-only mode (127.0.0.1 / localhost / ::1); restart with `--allow-remote` to permit remote access.",
                        raw_disp
                    )
                })),
            )
                .into_response();
        }
    }

    // 2. Origin header check (blocks arbitrary external websites from calling /mcp or /api/*)
    // Even with `--allow-remote`, if no `--auth-token` is set we STILL block arbitrary third-party
    // cross-origin browser requests (allowing only loopback or same-origin Host requests).
    let req_host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .map(extract_host_name)
        .unwrap_or_default();
    let has_auth_token = st
        .auth_token
        .as_deref()
        .map(|t| !t.is_empty())
        .unwrap_or(false);
    if let Some(raw_orig_val) = headers.get(header::ORIGIN) {
        let raw_orig_opt = raw_orig_val.to_str().ok().map(str::trim);
        let orig_host = raw_orig_opt.and_then(extract_origin_host);
        let origin_allowed = match orig_host.as_deref() {
            Some(oh) if is_local_hostname(oh) => true,
            Some(_oh) if st.allow_remote && has_auth_token => true,
            Some(oh) if st.allow_remote && !req_host.is_empty() && oh == req_host => true,
            _ => false,
        };
        if !origin_allowed {
            let orig_disp = raw_orig_opt.unwrap_or("<non-utf8>");
            drain_small_body(req).await;
            let hint = if st.allow_remote {
                "Configure `--auth-token` to allow cross-origin remote browser requests."
            } else {
                "Restart with `--allow-remote --auth-token <SECRET>` to allow non-local origins."
            };
            st.audit_log.record(AuditRecord {
                ts_unix_ms: now_unix_ms(),
                channel: "http",
                actor: client_key,
                world_id: None,
                op: op_label,
                profile: None,
                status: "blocked",
                duration_ms: t0.elapsed().as_millis() as u64,
                args_summary: sanitize_query_for_audit(query.as_deref()),
                error: Some(format!("Blocked cross-origin request from '{}'", orig_disp)),
                ..Default::default()
            });
            let mut resp = (
                StatusCode::FORBIDDEN,
                Json(json!({
                    "ok": false,
                    "error": format!(
                        "Blocked cross-origin browser request from '{}'. {}",
                        orig_disp, hint
                    )
                })),
            )
                .into_response();
            apply_security_headers(resp.headers_mut());
            return resp;
        }
    }

    // 3. Optional `--auth-token` enforcement on protected routes (preflight OPTIONS passes cleanly)
    if let Some(ref expected_token) = st.auth_token
        && !expected_token.is_empty()
        && method != Method::OPTIONS
    {
        let is_public_static = path == "/"
            || path == "/manual"
            || path == "/studio.css"
            || path == "/api/auth/session"
            || path.starts_with("/js/")
            || path.starts_with("/vendor/")
            || path.starts_with("/assets/");
        if is_public_static {
            // 3a. Completely removed legacy `?token=` login on `/` and `/manual` — never allow
            // long-lived secrets in URL query strings (access logs / browser history / Referer).
            if (path == "/" || path == "/manual")
                && let Some(ref q) = query
                && extract_query_param(q, "token").is_some()
            {
                drain_small_body(req).await;
                st.audit_log.record(AuditRecord {
                    ts_unix_ms: now_unix_ms(),
                    channel: "http",
                    actor: client_key,
                    world_id: None,
                    op: op_label,
                    profile: None,
                    status: "unauthorized",
                    duration_ms: t0.elapsed().as_millis() as u64,
                    args_summary: sanitize_query_for_audit(query.as_deref()),
                    error: Some("Rejected removed query ?token= login on UI route".to_string()),
                    ..Default::default()
                });
                let mut resp = (
                    StatusCode::UNAUTHORIZED,
                    Json(json!({
                        "ok": false,
                        "code": "QUERY_TOKEN_REMOVED",
                        "error": "Query `?token=` browser login has been removed (URL credentials leak into access logs, history, and Referer). Mint a short-TTL one-time code via `POST /api/auth/exchange` and open `/?code=<one_time_nonce>`, or authenticate via `POST /api/auth/session` / `Authorization: Bearer <token>`."
                    })),
                )
                    .into_response();
                resp.headers_mut()
                    .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
                apply_security_headers(resp.headers_mut());
                return resp;
            }
            // 3b. Short-TTL single-use exchange code redemption (`GET /?code=<nonce>` or `/manual?code=<nonce>`):
            // atomically consumes the nonce, sets the `HttpOnly; SameSite=Lax` cookie, and 303-redirects
            // to strip `?code=` from the URL bar.
            if (path == "/" || path == "/manual")
                && method == Method::GET
                && let Some(ref q) = query
                && let Some(code) = extract_query_param(q, "code")
            {
                let consumed = st.auth_exchange.lock().consume(&code);
                if consumed {
                    let cookie_val = format!(
                        "ouranix_token={}; Path=/; HttpOnly; SameSite=Lax",
                        expected_token
                    );
                    let mut resp = StatusCode::SEE_OTHER.into_response();
                    if let Ok(loc) = HeaderValue::from_str(&path) {
                        resp.headers_mut().insert(header::LOCATION, loc);
                    }
                    if let Ok(hv) = HeaderValue::from_str(&cookie_val) {
                        resp.headers_mut().append(header::SET_COOKIE, hv);
                    }
                    resp.headers_mut()
                        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
                    apply_security_headers(resp.headers_mut());
                    return resp;
                } else {
                    drain_small_body(req).await;
                    st.audit_log.record(AuditRecord {
                        ts_unix_ms: now_unix_ms(),
                        channel: "http",
                        actor: client_key,
                        world_id: None,
                        op: op_label,
                        profile: None,
                        status: "unauthorized",
                        duration_ms: t0.elapsed().as_millis() as u64,
                        args_summary: sanitize_query_for_audit(query.as_deref()),
                        error: Some(
                            "Invalid, expired, or already-consumed one-time auth exchange code"
                                .to_string(),
                        ),
                        ..Default::default()
                    });
                    let mut resp = (
                        StatusCode::UNAUTHORIZED,
                        Json(json!({
                            "ok": false,
                            "code": "INVALID_OR_EXPIRED_EXCHANGE_CODE",
                            "error": "One-time auth exchange code is invalid, expired, or already used. Mint a fresh code via `POST /api/auth/exchange`."
                        })),
                    )
                        .into_response();
                    resp.headers_mut()
                        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
                    apply_security_headers(resp.headers_mut());
                    return resp;
                }
            }
        } else if !request_has_valid_token(&headers, query.as_deref(), expected_token) {
            let supplied_query_token = query
                .as_deref()
                .and_then(|q| extract_query_param(q, "token"))
                .is_some();
            drain_small_body(req).await;
            let err_msg = if supplied_query_token {
                "Query `?token=` authentication has been removed (credentials leak into access logs & Referer). Send `Authorization: Bearer <token>`, `X-Ouranix-Token`, mint a one-time browser code via `POST /api/auth/exchange`, or login via `POST /api/auth/session`."
            } else {
                "Unauthorized: missing or invalid Ouranix auth token (supply `Authorization: Bearer <token>`, `X-Ouranix-Token`, `POST /api/auth/exchange`, or `POST /api/auth/session`)."
            };
            st.audit_log.record(AuditRecord {
                ts_unix_ms: now_unix_ms(),
                channel: "http",
                actor: client_key,
                world_id: None,
                op: op_label,
                profile: None,
                status: "unauthorized",
                duration_ms: t0.elapsed().as_millis() as u64,
                args_summary: sanitize_query_for_audit(query.as_deref()),
                error: Some(if supplied_query_token {
                    "Rejected removed query ?token= on API/MCP/SSE/WS endpoint".to_string()
                } else {
                    "Missing or invalid Ouranix auth token".to_string()
                }),
                ..Default::default()
            });
            let body = if supplied_query_token {
                json!({
                    "ok": false,
                    "code": "QUERY_TOKEN_REMOVED",
                    "error": err_msg,
                })
            } else {
                json!({
                    "ok": false,
                    "error": err_msg,
                })
            };
            let mut resp = (StatusCode::UNAUTHORIZED, Json(body)).into_response();
            if supplied_query_token {
                resp.headers_mut().insert(
                    header::HeaderName::from_static("deprecation"),
                    HeaderValue::from_static("true"),
                );
                resp.headers_mut().insert(
                    header::WARNING,
                    HeaderValue::from_static(
                        r#"299 - "Query ?token= has been removed; use Authorization: Bearer <token>, X-Ouranix-Token, POST /api/auth/exchange, or POST /api/auth/session""#,
                    ),
                );
            }
            apply_security_headers(resp.headers_mut());
            return resp;
        }
    }

    // 4. Token-bucket rate limit + bounded in-flight concurrency semaphore on API / MCP / SSE routes
    let _inflight_permit = if is_rate_and_concurrency_guarded(&path) && method != Method::OPTIONS {
        let rate_res = st.http_rate_limiter.lock().check(&client_key);
        if let Err(retry_after) = rate_res {
            drain_small_body(req).await;
            st.audit_log.record(AuditRecord {
                ts_unix_ms: now_unix_ms(),
                channel: "http",
                actor: client_key,
                world_id: None,
                op: op_label,
                profile: None,
                status: "rate_limited",
                duration_ms: t0.elapsed().as_millis() as u64,
                args_summary: sanitize_query_for_audit(query.as_deref()),
                error: Some(format!(
                    "HTTP rate limit exceeded (retry_after={}s)",
                    retry_after
                )),
                ..Default::default()
            });
            let mut resp = (
                StatusCode::TOO_MANY_REQUESTS,
                Json(json!({
                    "ok": false,
                    "error": format!("Rate limit exceeded; retry after {}s.", retry_after),
                    "retry_after": retry_after
                })),
            )
                .into_response();
            if let Ok(hv) = HeaderValue::from_str(&retry_after.to_string()) {
                resp.headers_mut().insert(header::RETRY_AFTER, hv);
            }
            apply_security_headers(resp.headers_mut());
            return resp;
        }
        match st.http_inflight_sem.clone().try_acquire_owned() {
            Ok(permit) => Some(permit),
            Err(_) => {
                drain_small_body(req).await;
                st.audit_log.record(AuditRecord {
                    ts_unix_ms: now_unix_ms(),
                    channel: "http",
                    actor: client_key,
                    world_id: None,
                    op: op_label,
                    profile: None,
                    status: "busy",
                    duration_ms: t0.elapsed().as_millis() as u64,
                    args_summary: sanitize_query_for_audit(query.as_deref()),
                    error: Some("HTTP concurrency limit saturated".to_string()),
                    ..Default::default()
                });
                let mut resp = (
                    StatusCode::SERVICE_UNAVAILABLE,
                    Json(json!({
                        "ok": false,
                        "error": "Server busy: too many concurrent HTTP requests in flight; retry shortly."
                    })),
                )
                    .into_response();
                resp.headers_mut()
                    .insert(header::RETRY_AFTER, HeaderValue::from_static("1"));
                apply_security_headers(resp.headers_mut());
                return resp;
            }
        }
    } else {
        None
    };

    let mut resp = next.run(req).await;
    apply_security_headers(resp.headers_mut());

    // 5. Audit mutating HTTP API endpoints (`/mcp` logs per-tool inside `mcp::protocol`)
    let is_mutating_api = path.starts_with("/api/")
        && matches!(
            method,
            Method::POST | Method::DELETE | Method::PUT | Method::PATCH
        );
    if is_mutating_api {
        let code = resp.status().as_u16();
        let status_label = if resp.status().is_success() {
            "ok"
        } else {
            "error"
        };
        let world_id = query.as_deref().and_then(|q| {
            extract_query_param(q, "world").or_else(|| extract_query_param(q, "world_id"))
        });
        st.audit_log.record(AuditRecord {
            ts_unix_ms: now_unix_ms(),
            channel: "http",
            actor: client_key,
            world_id,
            op: op_label,
            profile: None,
            status: status_label,
            duration_ms: t0.elapsed().as_millis() as u64,
            args_summary: json!({
                "http_status": code,
                "query": sanitize_query_for_audit(query.as_deref()),
            }),
            error: if resp.status().is_success() {
                None
            } else {
                Some(format!("HTTP {}", code))
            },
            ..Default::default()
        });
    }
    resp
}

pub(super) fn apply_security_headers(headers: &mut HeaderMap) {
    headers
        .entry(header::X_CONTENT_TYPE_OPTIONS)
        .or_insert_with(|| HeaderValue::from_static("nosniff"));
    headers
        .entry(header::REFERRER_POLICY)
        .or_insert_with(|| HeaderValue::from_static("no-referrer"));
    headers
        .entry(header::X_FRAME_OPTIONS)
        .or_insert_with(|| HeaderValue::from_static("DENY"));
    headers.entry(header::CONTENT_SECURITY_POLICY).or_insert_with(|| {
        // Strict zero-`'unsafe-inline'` script-src: all UI events use declarative delegation (`web/js/ui_bindings.js`),
        // and the single static `<script type="importmap">` in `web/index.html` is pinned by exact SHA-256 hash.
        HeaderValue::from_static(
            "default-src 'self'; script-src 'self' 'sha256-OjW5HPEawbSWwouwjBRCk15ahWz5oueXYX3a28k+sYo='; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; media-src 'self' blob:; connect-src 'self' ws: wss:; font-src 'self' data:; object-src 'none'; base-uri 'self'; frame-ancestors 'none'"
        )
    });
}

pub(super) fn cors_headers_for(st: &AppState, req_headers: &HeaderMap) -> HeaderMap {
    let mut h = HeaderMap::new();
    let incoming_origin = req_headers
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let req_host = req_headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .map(extract_host_name)
        .unwrap_or_default();
    let has_auth_token = st
        .auth_token
        .as_deref()
        .map(|t| !t.is_empty())
        .unwrap_or(false);

    if let Some(orig) = incoming_origin {
        let allowed = extract_origin_host(orig)
            .map(|orig_host| {
                is_local_hostname(&orig_host)
                    || (st.allow_remote && has_auth_token)
                    || (st.allow_remote && !req_host.is_empty() && orig_host == req_host)
            })
            .unwrap_or(false);
        if allowed && let Ok(hv) = HeaderValue::from_str(orig) {
            h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, hv);
            h.insert(header::VARY, HeaderValue::from_static("Origin"));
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
