use axum::body::Bytes;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use std::path::Path;

include!(concat!(env!("OUT_DIR"), "/web_assets.rs"));

fn disk_asset(web_dir: &Path, path: &str) -> Option<std::path::PathBuf> {
    if web_dir.as_os_str().is_empty() {
        return None;
    }
    let (dir, filename) = path.rsplit_once('/').unwrap_or(("", path));
    if !matches!(dir, "" | "js" | "vendor") {
        return None;
    }
    let root = web_dir.canonicalize().ok()?;
    let file =
        crate::io_guard::resolve_confined_existing_file(&web_dir.join(dir), filename).ok()?;
    let file = file.canonicalize().ok()?;
    file.starts_with(root).then_some(file)
}

/// An empty web directory selects embedded-only mode. Disk overrides stay confined
/// to their explicit root and fall back to embedded assets when a file is absent.
pub(super) async fn serve(web_dir: &Path, path: &str, content_type: &'static str) -> Response {
    let bytes = if let Some(file) = disk_asset(web_dir, path)
        && let Ok(bytes) = tokio::fs::read(file).await
    {
        Some(Bytes::from(bytes))
    } else {
        embedded_asset(path).map(Bytes::from_static)
    };
    match bytes {
        Some(bytes) => (
            [
                (header::CONTENT_TYPE, content_type),
                (header::CACHE_CONTROL, "no-cache"),
            ],
            bytes,
        )
            .into_response(),
        None => (StatusCode::NOT_FOUND, "Web asset not found").into_response(),
    }
}

#[cfg(all(test, feature = "embed-web"))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn serves_embedded_assets_without_a_web_directory() {
        for (path, content_type) in [
            ("index.html", "text/html; charset=utf-8"),
            ("manual.html", "text/html; charset=utf-8"),
            ("studio.css", "text/css; charset=utf-8"),
            ("js/studio.js", "application/javascript; charset=utf-8"),
            ("js/ui_bindings.js", "application/javascript; charset=utf-8"),
            ("js/i18n.js", "application/javascript; charset=utf-8"),
            ("js/i18n_en.js", "application/javascript; charset=utf-8"),
            ("js/manual.js", "application/javascript; charset=utf-8"),
            (
                "js/client_jar_modal.js",
                "application/javascript; charset=utf-8",
            ),
            (
                "js/parts_history_panel.js",
                "application/javascript; charset=utf-8",
            ),
            ("js/task_wizard.js", "application/javascript; charset=utf-8"),
            (
                "vendor/three.module.min.js",
                "application/javascript; charset=utf-8",
            ),
            (
                "vendor/OrbitControls.js",
                "application/javascript; charset=utf-8",
            ),
        ] {
            let response = serve(Path::new(""), path, content_type).await;
            assert_eq!(response.status(), StatusCode::OK, "{path}");
            assert_eq!(response.headers()[header::CONTENT_TYPE], content_type);
            assert_eq!(response.headers()[header::CACHE_CONTROL], "no-cache");
            let body = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .unwrap();
            assert_eq!(body.as_ref(), embedded_asset(path).unwrap());
        }
        assert!(embedded_asset("../Cargo.toml").is_none());
        assert!(embedded_asset("missing.js").is_none());
    }
}
