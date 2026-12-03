//! The web app, embedded in the binary at build time (D-07).
//!
//! `web/dist/app/` is what `pnpm build` writes. When it is missing at compile
//! time, the binary carries a page that says how to build the app, so that
//! `cargo build` and the Rust tests work without Node.

use axum::http::{HeaderValue, Method, StatusCode, Uri, header};
use axum::response::{Html, IntoResponse, Response};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "../../web/dist/app"]
#[allow_missing = true]
struct WebApp;

const INDEX: &str = "index.html";

const PLACEHOLDER: &str = "<!doctype html>
<html lang=\"en\">
<meta charset=\"utf-8\">
<title>Review Wrangler</title>
<h1>Review Wrangler</h1>
<p>This <code>rw</code> was built without its web app.</p>
<p>From a checkout, run <code>mise run build</code>, or <code>mise run install</code> to install
<code>rw</code> with the app embedded. The command line works either way: try <code>rw diff</code>.</p>
</html>
";

/// Whether this binary carries the web app, or only the placeholder page.
pub fn web_app_is_embedded() -> bool {
    WebApp::get(INDEX).is_some()
}

/// Serves an embedded file. `/` is the app's `index.html`.
pub(crate) async fn serve(method: Method, uri: Uri) -> Response {
    if method != Method::GET && method != Method::HEAD {
        return (StatusCode::METHOD_NOT_ALLOWED, "Only GET is allowed here.\n").into_response();
    }
    let path = uri.path().trim_start_matches('/');
    let path = if path.is_empty() { INDEX } else { path };

    match WebApp::get(path) {
        Some(file) => {
            let mut response = file.data.into_owned().into_response();
            let headers = response.headers_mut();
            headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type(path)));
            // Vite names everything under assets/ by a hash of its content.
            if path.starts_with("assets/") {
                headers.insert(
                    header::CACHE_CONTROL,
                    HeaderValue::from_static("private, max-age=31536000, immutable"),
                );
            }
            response
        }
        None if path == INDEX => Html(PLACEHOLDER).into_response(),
        None => (StatusCode::NOT_FOUND, "Not found.\n").into_response(),
    }
}

/// The content type of a built file, from its extension.
fn content_type(path: &str) -> &'static str {
    match path.rsplit_once('.').map(|(_, extension)| extension) {
        Some("html") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json" | "map") => "application/json",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("wasm") => "application/wasm",
        Some("txt") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_types_cover_what_vite_emits() {
        assert_eq!(content_type("index.html"), "text/html; charset=utf-8");
        assert_eq!(content_type("assets/index-abc123.js"), "text/javascript; charset=utf-8");
        assert_eq!(content_type("assets/index-abc123.css"), "text/css; charset=utf-8");
        assert_eq!(content_type("assets/font.woff2"), "font/woff2");
        assert_eq!(content_type("no-extension"), "application/octet-stream");
    }

    #[test]
    fn the_placeholder_says_how_to_build_the_app() {
        assert!(PLACEHOLDER.contains("mise run build"));
        // It must load under the same policy as the app: no scripts, no styles.
        assert!(!PLACEHOLDER.contains("<script"));
        assert!(!PLACEHOLDER.contains("style"));
    }
}
