//! The checks every request passes, and the headers every response carries (D-27).
//!
//! Web pages can attack servers on localhost in two ways. With DNS rebinding,
//! a hostile site makes its own name resolve to 127.0.0.1, so the browser
//! treats this server as part of that site; the request then carries the
//! hostile name in its Host header. With a cross-site request, a page asks
//! the browser to call this server directly; the request then carries the
//! page's Origin. The guard refuses both, and requires a session cookie that
//! only a browser opened from `rw serve`'s one-time link can have.

use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::AppState;

/// What the embedded app may load and run: its own scripts, styles, images
/// and fonts, and requests back to this server. Nothing from anywhere else,
/// no `data:` URLs, no inline scripts, no `eval`, no WebAssembly, and no framing.
///
/// `style-src 'unsafe-inline'` is the one relaxation, and it was found
/// necessary by loading the page in a browser. The diff renderer,
/// @pierre/diffs, writes `<style>` elements into the shadow roots it draws in
/// and sets `style` attributes on highlighted tokens; it offers no nonce, and
/// its theme styles vary, so hashes cannot cover them. Inline styles cannot
/// run code, and with `default-src 'none'` they cannot load anything from
/// another origin either.
pub const CONTENT_SECURITY_POLICY: &str = "default-src 'none'; script-src 'self'; \
     style-src 'self' 'unsafe-inline'; img-src 'self'; font-src 'self'; connect-src 'self'; \
     worker-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// The only names this server answers to. It binds to 127.0.0.1; `localhost`
/// and `[::1]` cover a browser on the far end of an SSH port forward.
const LOOPBACK_HOSTS: [&str; 3] = ["127.0.0.1", "localhost", "[::1]"];

/// Checks the Host header, the Origin header and the session cookie, then
/// adds the security headers to whatever response results.
pub(crate) async fn guard(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let response = match check(&state, &request) {
        Ok(()) => next.run(request).await,
        Err(refusal) => refusal,
    };
    with_security_headers(response)
}

fn check(state: &AppState, request: &Request) -> Result<(), Response> {
    let headers = request.headers();
    let refuse = |status: StatusCode, message: &'static str| Err((status, message).into_response());

    // DNS rebinding: the Host must be a loopback name. The port is not
    // compared, so an SSH forward to another local port still works.
    let Some(host) = single_header(headers, header::HOST) else {
        return refuse(StatusCode::BAD_REQUEST, "A request needs exactly one Host header.\n");
    };
    if !LOOPBACK_HOSTS.contains(&hostname(host).to_ascii_lowercase().as_str()) {
        return refuse(
            StatusCode::FORBIDDEN,
            "This server answers only to 127.0.0.1 and localhost.\n",
        );
    }

    // Cross-site requests: an Origin, when a browser sends one, must be this
    // server. `null` and every other site are refused.
    if let Some(origin) = headers.get(header::ORIGIN) {
        let same_origin = origin
            .to_str()
            .ok()
            .and_then(|origin| origin.strip_prefix("http://"))
            .is_some_and(|origin| origin.eq_ignore_ascii_case(host));
        if !same_origin || headers.get_all(header::ORIGIN).iter().count() != 1 {
            return refuse(StatusCode::FORBIDDEN, "Requests from other origins are refused.\n");
        }
    }

    // Signing in is the one thing a request may do without a session.
    if request.uri().path() == "/auth" {
        return Ok(());
    }

    // Browsers say where a request came from. Anything but this server's own
    // pages, or the user's own navigation, is refused.
    if let Some(site) = headers.get("sec-fetch-site")
        && !matches!(site.as_bytes(), b"same-origin" | b"none")
    {
        return refuse(StatusCode::FORBIDDEN, "Requests from other sites are refused.\n");
    }

    if !state.auth.has_session(headers) {
        return refuse(
            StatusCode::UNAUTHORIZED,
            "Not signed in. Open the link that `rw serve` printed; it works once.\n",
        );
    }
    Ok(())
}

/// The value of a header that must appear exactly once.
fn single_header(headers: &HeaderMap, name: header::HeaderName) -> Option<&str> {
    let mut values = headers.get_all(name).iter();
    let value = values.next()?;
    if values.next().is_some() {
        return None;
    }
    value.to_str().ok()
}

/// The host part of a Host header: `localhost:4000` → `localhost`,
/// `[::1]:4000` → `[::1]`.
fn hostname(host: &str) -> &str {
    if host.starts_with('[') {
        return host.find(']').map_or(host, |end| &host[..=end]);
    }
    host.rsplit_once(':').map_or(host, |(name, _port)| name)
}

fn with_security_headers(mut response: Response) -> Response {
    let headers = response.headers_mut();
    let set = |headers: &mut HeaderMap, name: &'static str, value: &'static str| {
        headers.insert(name, HeaderValue::from_static(value));
    };
    set(headers, "content-security-policy", CONTENT_SECURITY_POLICY);
    set(headers, "x-content-type-options", "nosniff");
    set(headers, "x-frame-options", "DENY");
    set(headers, "referrer-policy", "no-referrer");
    set(headers, "cross-origin-opener-policy", "same-origin");
    set(headers, "cross-origin-resource-policy", "same-origin");
    // Diffs are of private code. Only content-hashed assets say otherwise.
    if !headers.contains_key(header::CACHE_CONTROL) {
        set(headers, "cache-control", "no-store");
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hostnames_are_read_without_their_port() {
        assert_eq!(hostname("127.0.0.1:4000"), "127.0.0.1");
        assert_eq!(hostname("localhost"), "localhost");
        assert_eq!(hostname("LOCALHOST:80"), "LOCALHOST");
        assert_eq!(hostname("[::1]:4000"), "[::1]");
        assert_eq!(hostname("[::1]"), "[::1]");
        assert_eq!(hostname("evil.example:4000"), "evil.example");
        // A name that merely contains a loopback name is not one.
        assert_eq!(hostname("127.0.0.1.evil.example"), "127.0.0.1.evil.example");
        assert_eq!(hostname("localhost.evil.example:80"), "localhost.evil.example");
    }

    #[test]
    fn the_policy_allows_no_script_but_the_apps_own() {
        let policy = CONTENT_SECURITY_POLICY;
        assert!(policy.starts_with("default-src 'none';"));
        assert!(policy.contains("script-src 'self';"));
        assert!(policy.contains("frame-ancestors 'none'"));
        for forbidden in ["unsafe-eval", "wasm-unsafe-eval", "http:", "https:", "*"] {
            assert!(!policy.contains(forbidden), "the policy must not contain {forbidden}");
        }
        // Inline is allowed for styles only, never for scripts.
        for directive in policy.split(';').map(str::trim) {
            let inline = directive.contains("unsafe-inline");
            assert_eq!(inline, directive.starts_with("style-src "), "{directive}");
        }
    }
}
