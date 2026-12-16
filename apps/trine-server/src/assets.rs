use crate::AppState;
use axum::{http::header, response::Html, routing::get, Router};
use std::sync::Arc;

pub fn routes() -> Router<Arc<AppState>> {
    let mut app = Router::new().route(
        "/",
        get(|| async { Html(include_str!("../../web/index.html")) }),
    );
    let assets: &[(&str, &str, &[u8])] = &[
        (
            "/assets/controls.webp",
            "image/webp",
            include_bytes!("../../web/assets/controls.webp"),
        ),
        (
            "/brands.js",
            "text/javascript; charset=utf-8",
            include_bytes!("../../web/src/brands.js"),
        ),
        (
            "/catalog.js",
            "text/javascript; charset=utf-8",
            include_bytes!("../../web/src/catalog.js"),
        ),
        (
            "/dock.js",
            "text/javascript; charset=utf-8",
            include_bytes!("../../web/src/dock.js"),
        ),
        (
            "/workflow.js",
            "text/javascript; charset=utf-8",
            include_bytes!("../../web/src/workflow.js"),
        ),
        (
            "/src/workflow.css",
            "text/css; charset=utf-8",
            include_bytes!("../../web/src/workflow.css"),
        ),
        (
            "/skills/trine/SKILL.md",
            "text/markdown; charset=utf-8",
            include_bytes!("../../../skills/trine/SKILL.md"),
        ),
        (
            "/src/styles.css",
            "text/css; charset=utf-8",
            include_bytes!("../../web/src/styles.css"),
        ),
        (
            "/styles.css",
            "text/css; charset=utf-8",
            include_bytes!("../../web/src/styles.css"),
        ),
        (
            "/orbit.js",
            "text/javascript; charset=utf-8",
            include_bytes!("../../web/src/orbit/orbit.js"),
        ),
        (
            "/assets/trine.svg",
            "image/svg+xml",
            include_bytes!("../../web/assets/trine.svg"),
        ),
        (
            "/planets.js",
            "text/javascript; charset=utf-8",
            include_bytes!("../../web/src/orbit/planets.js"),
        ),
        (
            "/views.js",
            "text/javascript; charset=utf-8",
            include_bytes!("../../web/src/views.js"),
        ),
        (
            "/app.js",
            "text/javascript; charset=utf-8",
            include_bytes!("../../web/src/app.js"),
        ),
        (
            "/manifest.webmanifest",
            "application/manifest+json",
            include_bytes!("../../web/manifest.webmanifest"),
        ),
        (
            "/assets/nebula.webp",
            "image/webp",
            include_bytes!("../../web/assets/nebula.webp"),
        ),
    ];
    for &(path, mime, data) in assets {
        app = app.route(
            path,
            get(move || async move { ([(header::CONTENT_TYPE, mime)], data) }),
        );
    }
    app
}
