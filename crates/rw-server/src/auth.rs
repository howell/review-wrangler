//! Signing a browser in (D-27).
//!
//! `rw serve` prints a link with a one-time token. Opening it swaps the token
//! for a session cookie that is HttpOnly and SameSite=Strict. The token then
//! stops working, so a link left in a terminal's scrollback or a shell
//! history cannot be reused.

use std::collections::HashSet;
use std::sync::Mutex;

use axum::extract::{Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use serde::Deserialize;

use crate::AppState;

/// Tokens and session IDs are this many random bytes, written as hex.
const SECRET_BYTES: usize = 32;

/// The one-time token and the sessions it has been swapped for.
#[derive(Debug)]
pub(crate) struct Auth {
    cookie_name: String,
    /// `None` once the token has been used.
    token: Mutex<Option<String>>,
    sessions: Mutex<HashSet<String>>,
}

impl Auth {
    /// A fresh one-time token, and the state that will accept it.
    pub fn new(port: u16) -> (Self, String) {
        let token = random_hex();
        let auth = Self {
            cookie_name: format!("rw_session_{port}"),
            token: Mutex::new(Some(token.clone())),
            sessions: Mutex::new(HashSet::new()),
        };
        (auth, token)
    }

    /// Swaps the one-time token for a new session ID. Works once.
    fn redeem(&self, offered: &str) -> Option<String> {
        let mut token = self.token.lock().expect("the token lock is never poisoned");
        let matches = token
            .as_deref()
            .is_some_and(|token| constant_time_eq(token.as_bytes(), offered.as_bytes()));
        if !matches {
            return None;
        }
        *token = None;
        let session = random_hex();
        self.sessions.lock().expect("the session lock is never poisoned").insert(session.clone());
        Some(session)
    }

    /// Whether the request carries the cookie of a live session.
    pub fn has_session(&self, headers: &HeaderMap) -> bool {
        let sessions = self.sessions.lock().expect("the session lock is never poisoned");
        cookies(headers, &self.cookie_name).any(|value| {
            sessions.iter().any(|session| constant_time_eq(session.as_bytes(), value.as_bytes()))
        })
    }

    fn cookie(&self, session: &str) -> HeaderValue {
        // No Max-Age: the session ends with the browser, or with the server.
        let cookie = format!("{}={session}; HttpOnly; SameSite=Strict; Path=/", self.cookie_name);
        HeaderValue::from_str(&cookie).expect("a cookie made of a name and hex is a valid header")
    }
}

/// The values of every cookie with the given name.
fn cookies<'a>(headers: &'a HeaderMap, name: &'a str) -> impl Iterator<Item = &'a str> {
    headers
        .get_all(header::COOKIE)
        .into_iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(move |pair| {
            let (key, value) = pair.trim().split_once('=')?;
            (key == name).then_some(value)
        })
}

#[derive(Debug, Deserialize)]
pub(crate) struct ExchangeQuery {
    #[serde(default)]
    token: String,
}

/// `GET /auth?token=…`: swap the one-time token for a session cookie.
pub(crate) async fn exchange(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ExchangeQuery>,
) -> Response {
    // The page moves on to `/` itself rather than through an HTTP redirect.
    // A browser withholds a SameSite=Strict cookie from a redirect that began
    // on another site, such as a link clicked in a web-based terminal; a
    // navigation this page starts is same-site, so the cookie is sent.
    let signed_in = Html(
        "<!doctype html><meta charset=\"utf-8\"><meta http-equiv=\"refresh\" content=\"0;url=/\">\
         <title>Review Wrangler</title><p>Signed in. <a href=\"/\">Continue to Review Wrangler</a>.</p>",
    );

    if let Some(session) = state.auth.redeem(&query.token) {
        return ([(header::SET_COOKIE, state.auth.cookie(&session))], signed_in).into_response();
    }
    if state.auth.has_session(&headers) {
        // The link was opened again in a browser that is already signed in.
        return signed_in.into_response();
    }
    (
        StatusCode::FORBIDDEN,
        "This link has already been used, or is not valid. Run `rw serve` again for a new one.\n",
    )
        .into_response()
}

fn random_hex() -> String {
    use std::fmt::Write;
    let mut bytes = [0u8; SECRET_BYTES];
    getrandom::fill(&mut bytes).expect("the operating system provides random bytes");
    bytes.iter().fold(String::with_capacity(SECRET_BYTES * 2), |mut hex, byte| {
        write!(hex, "{byte:02x}").expect("writing to a String cannot fail");
        hex
    })
}

/// Compares two secrets without stopping at the first difference, so timing
/// does not reveal how much of a guess was right.
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |difference, (x, y)| difference | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_token_works_once() {
        let (auth, token) = Auth::new(4000);
        assert_eq!(token.len(), SECRET_BYTES * 2);
        assert!(auth.redeem("wrong").is_none());
        assert!(auth.redeem("").is_none());
        let session = auth.redeem(&token).expect("the token is accepted the first time");
        assert_ne!(session, token);
        assert!(auth.redeem(&token).is_none(), "and never again");
    }

    #[test]
    fn a_session_is_found_among_other_cookies() {
        let (auth, token) = Auth::new(4000);
        let session = auth.redeem(&token).expect("accepted");
        let with_cookie = |cookie: &str| {
            let mut headers = HeaderMap::new();
            headers.insert(header::COOKIE, HeaderValue::from_str(cookie).expect("valid"));
            auth.has_session(&headers)
        };
        assert!(with_cookie(&format!("rw_session_4000={session}")));
        assert!(with_cookie(&format!("theme=dark; rw_session_4000={session}; other=1")));
        assert!(!with_cookie("rw_session_4000=not-the-session"));
        assert!(!with_cookie(&format!("rw_session_5000={session}")), "another server's cookie");
        assert!(!auth.has_session(&HeaderMap::new()));
    }

    #[test]
    fn tokens_are_random() {
        assert_ne!(random_hex(), random_hex());
    }

    #[test]
    fn secrets_compare_in_constant_time_and_correctly() {
        assert!(constant_time_eq(b"same", b"same"));
        assert!(!constant_time_eq(b"same", b"sane"));
        assert!(!constant_time_eq(b"short", b"longer"));
        assert!(constant_time_eq(b"", b""));
    }
}
