//! The server's security checks and its JSON-RPC methods, exercised through
//! the router (Testing RW itself → Security: "Server rejects bad Host, Origin
//! or token").

#[path = "../../rw-core/tests/support/mod.rs"]
mod support;

use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use http_body_util::BodyExt;
use rw_core::Git;
use rw_core::config::Sources;
use rw_protocol::SubjectSpec;
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::{CONTENT_SECURITY_POLICY, ServeOptions, Server, router};

const PORT: u16 = 4000;
const HOST: &str = "127.0.0.1:4000";
const ORIGIN: &str = "http://127.0.0.1:4000";

/// A router over a fixture repository, and the one-time token for it.
struct Harness {
    router: Router,
    token: String,
    _built: support::Built,
}

struct Reply {
    status: StatusCode,
    headers: HeaderMap,
    body: String,
}

impl Reply {
    fn json(&self) -> Value {
        serde_json::from_str(&self.body)
            .unwrap_or_else(|error| panic!("not JSON ({error}): {}", self.body))
    }
}

impl Harness {
    fn new(fixture: &str, repository: &str, spec: SubjectSpec) -> Self {
        let built = support::build(fixture);
        let git = Git::discover(built.root.join(repository)).expect("the fixture is a repository");
        let options =
            ServeOptions { git, spec, sources: Sources::default(), base: None, port: PORT };
        let (router, token) = router(options, PORT);
        Self { router: router.into_router(), token, _built: built }
    }

    fn worktree() -> Self {
        Self::new("worktree", "", SubjectSpec::Worktree)
    }

    /// The repository of the map conformance suite, serving its one change.
    fn conformance() -> Self {
        let built = support::build_conformance();
        let git = Git::discover(&built.root).expect("the script made a repository");
        let spec = SubjectSpec::Range { base: "spec-base".into(), head: "spec-head".into() };
        let options =
            ServeOptions { git, spec, sources: Sources::default(), base: None, port: PORT };
        let (router, token) = router(options, PORT);
        Self { router: router.into_router(), token, _built: built }
    }

    /// Calls a method and returns its result, which must not be an error.
    async fn result(&self, cookie: &str, method: &str, params: Value) -> Value {
        let response = self.rpc(cookie, call(1, method, params)).await.json();
        assert!(response.get("error").is_none(), "{method} failed: {response}");
        response["result"].clone()
    }

    async fn send(&self, request: Request<Body>) -> Reply {
        let response = self.router.clone().oneshot(request).await.expect("the router never fails");
        let (parts, body) = response.into_parts();
        let bytes = body.collect().await.expect("the body can be read").to_bytes();
        Reply {
            status: parts.status,
            headers: parts.headers,
            body: String::from_utf8_lossy(&bytes).into_owned(),
        }
    }

    /// Opens the one-time link and returns the session cookie it sets.
    async fn sign_in(&self) -> String {
        let reply = self
            .send(get(&format!("/auth?token={}", self.token)).body(Body::empty()).expect("valid"))
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        let cookie = reply.headers[header::SET_COOKIE].to_str().expect("an ASCII cookie");
        cookie.split(';').next().expect("a name=value pair").to_owned()
    }

    /// Calls a JSON-RPC method the way the web app does.
    async fn rpc(&self, cookie: &str, body: Value) -> Reply {
        self.send(post_json(cookie, &body.to_string())).await
    }
}

/// A GET with a good Host header.
fn get(uri: &str) -> axum::http::request::Builder {
    Request::builder().method(Method::GET).uri(uri).header(header::HOST, HOST)
}

fn post_json(cookie: &str, body: &str) -> Request<Body> {
    Request::builder()
        .method(Method::POST)
        .uri("/rpc")
        .header(header::HOST, HOST)
        .header(header::ORIGIN, ORIGIN)
        .header("sec-fetch-site", "same-origin")
        .header(header::COOKIE, cookie)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_owned()))
        .expect("a valid request")
}

fn call(id: u64, method: &str, params: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
}

// --- Signing in ------------------------------------------------------------

#[tokio::test]
async fn the_one_time_link_sets_a_strict_http_only_cookie() {
    let harness = Harness::worktree();
    let reply = harness
        .send(get(&format!("/auth?token={}", harness.token)).body(Body::empty()).expect("valid"))
        .await;

    assert_eq!(reply.status, StatusCode::OK);
    let cookie = reply.headers[header::SET_COOKIE].to_str().expect("ASCII");
    assert!(cookie.starts_with("rw_session_4000="), "{cookie}");
    for attribute in ["HttpOnly", "SameSite=Strict", "Path=/"] {
        assert!(cookie.split("; ").any(|part| part == attribute), "{cookie} lacks {attribute}");
    }
    // The page moves on by itself, so the cookie is sent even when the link
    // was clicked on another site.
    assert!(reply.body.contains("http-equiv=\"refresh\" content=\"0;url=/\""), "{}", reply.body);
    // The token must not leak onward in a Referer header.
    assert_eq!(reply.headers["referrer-policy"], "no-referrer");
}

#[tokio::test]
async fn the_token_works_once() {
    let harness = Harness::worktree();
    let link = format!("/auth?token={}", harness.token);
    let cookie = harness.sign_in().await;

    // Someone who finds the link later gets nothing.
    let replay = harness.send(get(&link).body(Body::empty()).expect("valid")).await;
    assert_eq!(replay.status, StatusCode::FORBIDDEN);
    assert!(!replay.headers.contains_key(header::SET_COOKIE));

    // The browser that is already signed in can open it again harmlessly.
    let again = harness
        .send(get(&link).header(header::COOKIE, &cookie).body(Body::empty()).expect("valid"))
        .await;
    assert_eq!(again.status, StatusCode::OK);
    assert!(!again.headers.contains_key(header::SET_COOKIE));
}

#[tokio::test]
async fn a_wrong_or_missing_token_is_refused_and_does_not_use_up_the_real_one() {
    let harness = Harness::worktree();
    for uri in ["/auth?token=0000", "/auth?token=", "/auth", "/auth?other=1"] {
        let reply = harness.send(get(uri).body(Body::empty()).expect("valid")).await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{uri}");
        assert!(!reply.headers.contains_key(header::SET_COOKIE), "{uri}");
    }
    harness.sign_in().await;
}

#[tokio::test]
async fn nothing_is_served_without_a_session() {
    let harness = Harness::worktree();
    for request in [
        get("/").body(Body::empty()).expect("valid"),
        get("/assets/anything.js").body(Body::empty()).expect("valid"),
        post_json("", &call(1, "subject.hunks", json!({})).to_string()),
        post_json("rw_session_4000=made-up", &call(1, "subject.hunks", json!({})).to_string()),
    ] {
        let uri = request.uri().clone();
        let reply = harness.send(request).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{uri}");
        assert!(reply.body.contains("rw serve"), "the refusal says what to do: {}", reply.body);
    }

    // Whatever the method and whether or not the path exists: the guard runs
    // before routing, so nothing about the server shows without a session.
    for method in [
        Method::GET,
        Method::HEAD,
        Method::POST,
        Method::PUT,
        Method::PATCH,
        Method::DELETE,
        Method::OPTIONS,
    ] {
        for path in ["/", "/rpc", "/events", "/no-such-route", "/auth/extra"] {
            let request = Request::builder()
                .method(method.clone())
                .uri(path)
                .header(header::HOST, HOST)
                .body(Body::empty())
                .expect("valid");
            let reply = harness.send(request).await;
            assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{method} {path}");
        }
    }
}

/// D-27: no route can be outside the guard. `Guarded` wraps whatever routes it
/// is given, so a route added tomorrow is refused without a session too.
#[tokio::test]
async fn a_route_added_later_is_behind_the_guard() {
    let built = support::build("worktree");
    let git = Git::discover(&built.root).expect("the fixture is a repository");
    let (auth, _token) = crate::auth::Auth::new(PORT);
    let state = crate::AppState(std::sync::Arc::new(crate::Inner {
        git,
        spec: SubjectSpec::Worktree,
        sources: Sources::default(),
        base: None,
        auth,
        stopping: tokio::sync::watch::Sender::new(false),
    }));
    let with_a_new_route =
        crate::routes().route("/added-in-m1", axum::routing::get(|| async { "wide open" }));
    let router = crate::Guarded::new(with_a_new_route, state).into_router();

    let request = get("/added-in-m1").body(Body::empty()).expect("valid");
    let response = router.oneshot(request).await.expect("the router never fails");
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

// --- Host and Origin -------------------------------------------------------

#[tokio::test]
async fn a_host_that_is_not_loopback_is_refused_even_with_a_session() {
    // DNS rebinding: the browser thinks it is talking to the attacker's name.
    let harness = Harness::worktree();
    let cookie = harness.sign_in().await;
    for host in [
        "evil.example",
        "evil.example:4000",
        "127.0.0.1.evil.example",
        "localhost.evil.example:4000",
        "",
    ] {
        let request = Request::builder()
            .uri("/")
            .header(header::HOST, host)
            .header(header::COOKIE, &cookie)
            .body(Body::empty())
            .expect("valid");
        let reply = harness.send(request).await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "Host: {host}");
    }

    let no_host = Request::builder()
        .uri("/")
        .header(header::COOKIE, &cookie)
        .body(Body::empty())
        .expect("valid");
    assert_eq!(harness.send(no_host).await.status, StatusCode::BAD_REQUEST);

    let two_hosts = Request::builder()
        .uri("/")
        .header(header::HOST, HOST)
        .header(header::HOST, "evil.example")
        .header(header::COOKIE, &cookie)
        .body(Body::empty())
        .expect("valid");
    assert_eq!(harness.send(two_hosts).await.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn loopback_names_are_accepted_on_any_port() {
    // An SSH port forward reaches the server as localhost on another port.
    let harness = Harness::worktree();
    let cookie = harness.sign_in().await;
    for host in ["127.0.0.1:4000", "127.0.0.1", "localhost:9999", "LocalHost:4000", "[::1]:4000"] {
        let request = Request::builder()
            .uri("/")
            .header(header::HOST, host)
            .header(header::COOKIE, &cookie)
            .body(Body::empty())
            .expect("valid");
        assert_eq!(harness.send(request).await.status, StatusCode::OK, "Host: {host}");
    }
}

#[tokio::test]
async fn requests_from_another_origin_are_refused_even_with_a_session() {
    let harness = Harness::worktree();
    let cookie = harness.sign_in().await;
    let with_origin = |origin: &str| {
        Request::builder()
            .method(Method::POST)
            .uri("/rpc")
            .header(header::HOST, HOST)
            .header(header::ORIGIN, origin)
            .header(header::COOKIE, &cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(call(1, "subject.resolve", json!({})).to_string()))
            .expect("valid")
    };

    for origin in [
        "http://evil.example",
        "https://evil.example",
        "null",
        "https://127.0.0.1:4000", // another scheme
        "http://127.0.0.1:4001",  // another port: another origin
        "http://localhost:4000",  // not the name this request used
        "http://127.0.0.1:4000.evil.example",
    ] {
        let reply = harness.send(with_origin(origin)).await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "Origin: {origin}");
    }
    assert_eq!(harness.send(with_origin(ORIGIN)).await.status, StatusCode::OK);
}

#[tokio::test]
async fn requests_the_browser_marks_as_cross_site_are_refused() {
    let harness = Harness::worktree();
    let cookie = harness.sign_in().await;
    let from_site = |site: &str, uri: &str| {
        get(uri)
            .header("sec-fetch-site", site)
            .header(header::COOKIE, &cookie)
            .body(Body::empty())
            .expect("valid")
    };

    for site in ["cross-site", "same-site"] {
        assert_eq!(
            harness.send(from_site(site, "/")).await.status,
            StatusCode::FORBIDDEN,
            "{site}"
        );
    }
    for site in ["same-origin", "none"] {
        assert_eq!(harness.send(from_site(site, "/")).await.status, StatusCode::OK, "{site}");
    }
    // The sign-in link may be clicked anywhere; the token is what protects it.
    let harness = Harness::worktree();
    let link = format!("/auth?token={}", harness.token);
    assert_eq!(harness.send(from_site("cross-site", &link)).await.status, StatusCode::OK);
}

#[tokio::test]
async fn there_is_no_cors() {
    let harness = Harness::worktree();
    let cookie = harness.sign_in().await;

    // A preflight is never answered with permission.
    let preflight = Request::builder()
        .method(Method::OPTIONS)
        .uri("/rpc")
        .header(header::HOST, HOST)
        .header(header::ORIGIN, "http://evil.example")
        .header("access-control-request-method", "POST")
        .body(Body::empty())
        .expect("valid");
    let reply = harness.send(preflight).await;
    assert!(!reply.status.is_success(), "{}", reply.status);
    assert!(!reply.headers.keys().any(|name| name.as_str().starts_with("access-control-")));

    // Nor does any ordinary response carry CORS headers.
    let reply = harness.rpc(&cookie, call(1, "subject.resolve", json!({}))).await;
    assert_eq!(reply.status, StatusCode::OK);
    assert!(!reply.headers.keys().any(|name| name.as_str().starts_with("access-control-")));
}

#[tokio::test]
async fn every_response_carries_the_security_headers() {
    let harness = Harness::worktree();
    let cookie = harness.sign_in().await;
    let replies = [
        harness
            .send(get("/").header(header::COOKIE, &cookie).body(Body::empty()).expect("valid"))
            .await,
        harness.send(get("/").body(Body::empty()).expect("valid")).await, // 401
        harness
            .send(
                get("/missing.js")
                    .header(header::COOKIE, &cookie)
                    .body(Body::empty())
                    .expect("valid"),
            )
            .await,
        harness.send(get("/auth?token=wrong").body(Body::empty()).expect("valid")).await, // 403
        harness.rpc(&cookie, call(1, "subject.resolve", json!({}))).await,
    ];
    for reply in &replies {
        assert_eq!(
            reply.headers["content-security-policy"], CONTENT_SECURITY_POLICY,
            "{}",
            reply.status
        );
        assert_eq!(reply.headers["x-content-type-options"], "nosniff");
        assert_eq!(reply.headers["x-frame-options"], "DENY");
        assert_eq!(reply.headers["referrer-policy"], "no-referrer");
        assert_eq!(reply.headers["cache-control"], "no-store");
    }
}

// --- JSON-RPC --------------------------------------------------------------

#[tokio::test]
async fn subject_hunks_returns_the_served_subjects_diff() {
    let harness = Harness::worktree();
    let cookie = harness.sign_in().await;

    let reply = harness.rpc(&cookie, call(7, "subject.hunks", Value::Null)).await;
    assert_eq!(reply.status, StatusCode::OK);
    assert!(
        reply.headers[header::CONTENT_TYPE]
            .to_str()
            .expect("ASCII")
            .starts_with("application/json")
    );
    let response = reply.json();
    assert_eq!(response["jsonrpc"], "2.0");
    assert_eq!(response["id"], 7);
    assert!(response.get("error").is_none(), "{response}");

    // The result is the same document `rw diff --json` prints, pinned in the golden corpus.
    let golden =
        std::fs::read_to_string(support::fixtures_dir().join("worktree/golden/worktree.json"))
            .expect("the golden file exists");
    let golden: Value = serde_json::from_str(&golden).expect("JSON");
    assert_eq!(response["result"], golden);
}

#[tokio::test]
async fn subject_resolve_returns_revisions_without_hunks() {
    let harness = Harness::worktree();
    let cookie = harness.sign_in().await;
    let response = harness.rpc(&cookie, call(1, "subject.resolve", json!({}))).await.json();
    let subject = &response["result"];
    assert_eq!(subject["kind"], "worktree");
    assert_eq!(subject["head"]["kind"], "tree");
    assert_eq!(subject["base"]["name"], "main");
    assert!(subject.get("files").is_none());
}

#[tokio::test]
async fn a_request_can_name_another_subject_and_base() {
    let harness = Harness::new("subjects", "work", SubjectSpec::Worktree);
    let cookie = harness.sign_in().await;
    let paths = |response: &Value| -> Vec<String> {
        response["result"]["files"]
            .as_array()
            .unwrap_or_else(|| panic!("no files in {response}"))
            .iter()
            .map(|file| file["newPath"].as_str().expect("a path").to_owned())
            .collect()
    };

    let spec = json!({ "spec": { "kind": "branch", "name": "feature" } });
    let response = harness.rpc(&cookie, call(1, "subject.hunks", spec)).await.json();
    assert_eq!(paths(&response), ["app.txt", "feature.txt"]);

    let spec = json!({ "spec": { "kind": "branch", "name": "main" }, "base": "feature" });
    let response = harness.rpc(&cookie, call(2, "subject.hunks", spec)).await.json();
    assert_eq!(paths(&response), ["shared.txt"]);

    let spec = json!({ "spec": { "kind": "range", "base": "feature", "head": "main" } });
    let response = harness.rpc(&cookie, call(3, "subject.hunks", spec)).await.json();
    assert_eq!(paths(&response), ["shared.txt"]);
}

#[tokio::test]
async fn protocol_errors_are_json_rpc_errors() {
    let harness = Harness::worktree();
    let cookie = harness.sign_in().await;
    let error = |reply: Reply| -> (i64, Value, String) {
        assert_eq!(reply.status, StatusCode::OK, "JSON-RPC errors travel in a 200 response");
        let response = reply.json();
        assert!(response.get("result").is_none(), "{response}");
        let code = response["error"]["code"].as_i64().expect("a code");
        let message = response["error"]["message"].as_str().expect("a message").to_owned();
        (code, response["id"].clone(), message)
    };

    let (code, id, _) = error(harness.send(post_json(&cookie, "{not json")).await);
    assert_eq!((code, id), (-32700, Value::Null));

    let (code, id, message) =
        error(harness.rpc(&cookie, json!([call(1, "subject.resolve", json!({}))])).await);
    assert_eq!((code, id), (-32600, Value::Null));
    assert!(message.contains("batch"));

    let (code, id, _) = error(harness.rpc(&cookie, json!({ "jsonrpc": "2.0", "id": 5 })).await);
    assert_eq!(
        (code, id),
        (-32600, json!(5)),
        "the ID is echoed even when the request is malformed"
    );

    let (code, _, _) = error(
        harness
            .rpc(&cookie, json!({ "jsonrpc": "1.0", "id": 1, "method": "subject.resolve" }))
            .await,
    );
    assert_eq!(code, -32600);

    let (code, id, message) = error(harness.rpc(&cookie, call(9, "tests.run", json!({}))).await);
    assert_eq!((code, id), (-32601, json!(9)));
    assert!(message.contains("tests.run"));

    let (code, _, _) = error(
        harness
            .rpc(&cookie, call(1, "subject.hunks", json!({ "spec": { "kind": "telepathy" } })))
            .await,
    );
    assert_eq!(code, -32602);

    let unknown = json!({ "spec": { "kind": "branch", "name": "no-such-branch" } });
    let (code, id, message) =
        error(harness.rpc(&cookie, call("abc".len() as u64, "subject.hunks", unknown)).await);
    assert_eq!((code, id), (-32000, json!(3)));
    assert_eq!(message, "no branch or revision named `no-such-branch`");
}

#[tokio::test]
async fn string_ids_are_echoed() {
    let harness = Harness::worktree();
    let cookie = harness.sign_in().await;
    let request = json!({ "jsonrpc": "2.0", "id": "req-1", "method": "subject.resolve" });
    assert_eq!(harness.rpc(&cookie, request).await.json()["id"], "req-1");
}

#[tokio::test]
async fn rpc_accepts_only_json_posts() {
    let harness = Harness::worktree();
    let cookie = harness.sign_in().await;

    // A cross-site form can send text/plain without a preflight. It gets nowhere.
    let form = Request::builder()
        .method(Method::POST)
        .uri("/rpc")
        .header(header::HOST, HOST)
        .header(header::COOKIE, &cookie)
        .header(header::CONTENT_TYPE, "text/plain")
        .body(Body::from(call(1, "subject.resolve", json!({})).to_string()))
        .expect("valid");
    assert_eq!(harness.send(form).await.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);

    let get_rpc = get("/rpc").header(header::COOKIE, &cookie).body(Body::empty()).expect("valid");
    assert_eq!(harness.send(get_rpc).await.status, StatusCode::METHOD_NOT_ALLOWED);
}

// --- The web app -----------------------------------------------------------

#[tokio::test]
async fn the_app_or_its_placeholder_is_served_at_the_root() {
    let harness = Harness::worktree();
    let cookie = harness.sign_in().await;

    let reply = harness
        .send(get("/").header(header::COOKIE, &cookie).body(Body::empty()).expect("valid"))
        .await;
    assert_eq!(reply.status, StatusCode::OK);
    assert!(reply.headers[header::CONTENT_TYPE].to_str().expect("ASCII").starts_with("text/html"));
    if crate::web_app_is_embedded() {
        assert!(reply.body.contains("<div id=\"root\">"), "{}", reply.body);
        // The policy allows no inline script, so every script must come from
        // a file: a `src`, and nothing between the tags.
        let mut rest = reply.body.as_str();
        let mut scripts = 0;
        while let Some(start) = rest.find("<script") {
            let tag_end = start + rest[start..].find('>').expect("the tag closes");
            let tag = &rest[start..=tag_end];
            assert!(tag.contains(" src="), "a script with no src: {tag}");
            assert!(rest[tag_end + 1..].starts_with("</script>"), "an inline script after {tag}");
            rest = &rest[tag_end + 1..];
            scripts += 1;
        }
        assert!(scripts > 0, "the page loads its script: {}", reply.body);
    } else {
        assert!(reply.body.contains("built without its web app"), "{}", reply.body);
    }

    let missing =
        get("/no-such-file.js").header(header::COOKIE, &cookie).body(Body::empty()).expect("valid");
    assert_eq!(harness.send(missing).await.status, StatusCode::NOT_FOUND);

    let post_root = Request::builder()
        .method(Method::POST)
        .uri("/")
        .header(header::HOST, HOST)
        .header(header::COOKIE, &cookie)
        .body(Body::empty())
        .expect("valid");
    assert_eq!(harness.send(post_root).await.status, StatusCode::METHOD_NOT_ALLOWED);
}

/// A misspelt param must not quietly become "the subject the server was
/// started with": the caller would be shown the wrong diff.
#[tokio::test]
async fn params_the_method_does_not_name_are_refused() {
    let harness = Harness::worktree();
    let cookie = harness.sign_in().await;
    for params in [
        json!({ "specc": { "kind": "pr", "number": 1 } }),
        json!({ "spec": { "kind": "worktree" }, "extra": true }),
        json!([]),
        json!([{ "kind": "worktree" }]),
        json!("worktree"),
    ] {
        let body = call(1, "subject.hunks", params.clone()).to_string();
        let reply = harness.send(post_json(&cookie, &body)).await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.json()["error"]["code"], -32602, "params {params}: {}", reply.body);
    }
}

// --- Over a real socket ----------------------------------------------------

#[tokio::test]
async fn the_server_listens_on_loopback_and_speaks_http() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let built = support::build("worktree");
    let git = Git::discover(&built.root).expect("a repository");
    let options = ServeOptions {
        git,
        spec: SubjectSpec::Worktree,
        sources: Sources::default(),
        base: None,
        port: 0,
    };
    let server = Server::bind(options).await.expect("a free port");
    let address = server.address();
    assert!(address.ip().is_loopback(), "D-27: bind to 127.0.0.1, got {address}");
    assert_ne!(address.port(), 0);
    let link = server.open_url();
    assert!(link.starts_with(&format!("http://{address}/auth?token=")), "{link}");

    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let running = tokio::spawn(server.run(async {
        let _ = stopped.await;
    }));

    let path = link.strip_prefix(&format!("http://{address}")).expect("a path");
    let mut stream =
        tokio::net::TcpStream::connect(address).await.expect("the server accepts connections");
    let request = format!("GET {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).await.expect("writable");
    let mut response = String::new();
    stream.read_to_string(&mut response).await.expect("readable");
    assert!(response.starts_with("HTTP/1.1 200 OK\r\n"), "{response}");
    assert!(
        response
            .to_ascii_lowercase()
            .contains(&format!("set-cookie: rw_session_{}=", address.port()))
    );

    stop.send(()).expect("the server is still running");
    running.await.expect("the server task finishes").expect("the server stops cleanly");
}

// --- Maps ------------------------------------------------------------------

/// The fully valid map of the conformance suite.
fn full_map() -> Value {
    let path = support::spec_dir().join("conformance/maps/full.json");
    serde_json::from_str(&std::fs::read_to_string(path).expect("the map")).expect("JSON")
}

const FULL_REVISION: &str = "m1_5e5494f8efe6be0ec477cd5b4a42bfae";

#[tokio::test]
async fn the_working_tree_has_no_map_and_the_answer_says_why() {
    let harness = Harness::worktree();
    let cookie = harness.sign_in().await;
    let view = harness.result(&cookie, "map.get", json!({})).await;
    assert_eq!(view["source"], "none");
    assert!(view.get("map").is_none() && view.get("revision").is_none(), "{view}");
    assert!(view["reason"].as_str().expect("a reason").contains("`rw snapshot`"), "{view}");
    assert_eq!(view["subject"]["kind"], "worktree");

    // Storing or listing a map for it is refused in words.
    for (method, params) in [
        ("map.revisions", json!({})),
        ("map.validate", json!({ "map": {} })),
        ("map.putDraft", json!({ "map": {} })),
    ] {
        let response = harness.rpc(&cookie, call(1, method, params)).await.json();
        assert_eq!(response["error"]["code"], -32000, "{method}: {response}");
        let message = response["error"]["message"].as_str().expect("a message");
        assert!(message.contains("the working tree has no map"), "{method}: {message}");
    }
}

#[tokio::test]
async fn a_change_nobody_has_mapped_gets_the_starting_map() {
    let harness = Harness::conformance();
    let cookie = harness.sign_in().await;
    let view = harness.result(&cookie, "map.get", json!({})).await;
    assert_eq!(view["source"], "starting");
    assert_eq!(view["map"]["provenance"]["authors"], json!([{ "kind": "rw" }]));
    assert_eq!(view["map"]["unmapped"].as_array().expect("a list").len(), 11);
    assert!(view.get("report").is_none(), "RW's own map is not checked as a draft: {view}");
    // It is for the trees of the subject in the same answer.
    assert_eq!(view["map"]["subject"]["headTree"], view["subject"]["head"]["tree"]);

    // Asked again, it is the same revision, and the one `map.revisions` lists.
    let again = harness.result(&cookie, "map.get", json!({})).await;
    assert_eq!(again["revision"], view["revision"]);
    let listed = harness.result(&cookie, "map.revisions", json!({})).await;
    assert_eq!(listed["revisions"].as_array().expect("a list").len(), 1);
    assert_eq!(listed["revisions"][0]["revision"], view["revision"]);
    assert_eq!(listed["revisions"][0]["canonical"], true);
}

#[tokio::test]
async fn a_draft_put_through_the_server_becomes_the_map() {
    let harness = Harness::conformance();
    let cookie = harness.sign_in().await;

    // Checking stores nothing.
    let report = harness.result(&cookie, "map.validate", json!({ "map": full_map() })).await;
    assert_eq!((&report["valid"], &report["revision"]), (&json!(true), &json!(FULL_REVISION)));
    assert!(report.get("stored").is_none(), "{report}");
    let listed = harness.result(&cookie, "map.revisions", json!({})).await;
    assert_eq!(listed["revisions"], json!([]));

    let report = harness.result(&cookie, "map.putDraft", json!({ "map": full_map() })).await;
    assert_eq!((&report["valid"], &report["stored"]), (&json!(true), &json!(true)));
    assert_eq!(report["coverage"], json!({ "hunks": 11, "covered": 10, "unmapped": 1 }));

    let view = harness.result(&cookie, "map.get", json!({})).await;
    assert_eq!((&view["source"], &view["revision"]), (&json!("written"), &json!(FULL_REVISION)));
    assert_eq!(view["map"], full_map(), "the map comes back as it was written");
    assert_eq!(view["report"]["valid"], true);

    // The same subject named in the request gives the same answer.
    let named = json!({ "spec": { "kind": "range", "base": "spec-base", "head": "spec-head" } });
    assert_eq!(harness.result(&cookie, "map.get", named).await["revision"], FULL_REVISION);
    // Held against another subject, it is a map of another change.
    let other = json!({ "spec": { "kind": "range", "base": "spec-head", "head": "spec-base" } });
    let elsewhere = harness.result(&cookie, "map.get", other).await;
    assert_eq!(elsewhere["source"], "starting");
}

#[tokio::test]
async fn a_draft_that_breaks_a_rule_is_reported_and_not_stored() {
    let harness = Harness::conformance();
    let cookie = harness.sign_in().await;
    let mut broken = full_map();
    broken["unmapped"] = json!([]);
    let report = harness.result(&cookie, "map.putDraft", json!({ "map": broken })).await;
    assert_eq!(report["valid"], false);
    assert!(report.get("stored").is_none(), "{report}");
    assert_eq!(report["problems"][0]["rule"], 2);
    assert_eq!(report["problems"][0]["code"], "hunk-not-placed");
    let listed = harness.result(&cookie, "map.revisions", json!({})).await;
    assert_eq!(listed["revisions"], json!([]));

    // Anything may be sent as a map. What is not one is a report, not a crash.
    for not_a_map in [json!(null), json!("text"), json!([1, 2]), json!({ "format": "rw-map/9" })] {
        let report = harness.result(&cookie, "map.validate", json!({ "map": not_a_map })).await;
        assert_eq!(report["valid"], false);
        assert_eq!(report["problems"][0]["rule"], 1, "{report}");
    }
}

#[tokio::test]
async fn the_map_methods_take_named_params_and_nothing_else() {
    let harness = Harness::conformance();
    let cookie = harness.sign_in().await;
    for (method, params) in [
        ("map.validate", json!({})),
        ("map.putDraft", json!({ "spec": { "kind": "worktree" } })),
        ("map.validate", json!({ "map": {}, "mapp": {} })),
        ("map.get", json!({ "revision": "latest" })),
        ("map.revisions", json!([])),
        ("map.putDraft", Value::Null),
    ] {
        let response = harness.rpc(&cookie, call(1, method, params.clone())).await.json();
        assert_eq!(response["error"]["code"], -32602, "{method} {params}: {response}");
    }
}

// --- Brains ----------------------------------------------------------------

#[tokio::test]
async fn hunks_are_accepted_and_forgotten_through_the_server() {
    let harness = Harness::conformance();
    let cookie = harness.sign_in().await;
    let before = harness.result(&cookie, "brain.status", json!({})).await;
    assert_eq!((&before["accepted"], &before["unmatched"]), (&json!(0), &json!(0)));
    let total = before["total"].as_u64().expect("a count");
    let hunks: Vec<Value> =
        before["hunks"].as_array().expect("a list").iter().map(|hunk| hunk["id"].clone()).collect();
    assert_eq!(hunks.len(), 11);
    // Each changed line counts one, and so does each of the three hunks with no lines.
    assert!(total > 11, "{before}");

    let some = json!({ "hunks": [hunks[0], hunks[1]], "scrutiny": 3 });
    let after = harness.result(&cookie, "brain.accept", some.clone()).await;
    assert!(after["accepted"].as_u64().expect("a count") > 0);
    assert_eq!(after["hunks"][0]["scrutiny"], 3);
    assert_eq!(after["hunks"][0]["accepted"], after["hunks"][0]["total"]);
    assert_eq!(after["hunks"][2]["accepted"], 0);
    // It is kept: asking again gives the same answer.
    assert_eq!(harness.result(&cookie, "brain.status", json!({})).await, after);

    let all = harness.result(&cookie, "brain.accept", json!({ "hunks": hunks })).await;
    assert_eq!(all["accepted"].as_u64(), Some(total));
    // Read is the scrutiny when none is given, and it does not lower what was read with care.
    assert_eq!(
        (&all["hunks"][0]["scrutiny"], &all["hunks"][5]["scrutiny"]),
        (&json!(3), &json!(2))
    );

    let forgotten = harness.result(&cookie, "brain.forget", some).await;
    assert_eq!(forgotten["hunks"][0]["accepted"], 0);
    assert_eq!(forgotten["hunks"][5]["accepted"], forgotten["hunks"][5]["total"]);
}

#[tokio::test]
async fn the_brain_methods_refuse_what_they_cannot_do() {
    let harness = Harness::conformance();
    let cookie = harness.sign_in().await;
    let stranger = format!("h1_{}", "0".repeat(32));
    for (method, params, code, said) in [
        ("brain.accept", json!({ "hunks": [stranger] }), -32000, "is not a hunk of this subject"),
        (
            "brain.accept",
            json!({ "hunks": [], "scrutiny": 9 }),
            -32000,
            "1 (skim), 2 (read) or 3 (careful)",
        ),
        ("brain.accept", json!({}), -32602, "invalid params"),
        ("brain.forget", json!({ "hunks": ["not-an-id"] }), -32602, "is not a hunk ID"),
        ("brain.accept", json!({ "hunks": [], "extra": true }), -32602, "invalid params"),
    ] {
        let response = harness.rpc(&cookie, call(1, method, params.clone())).await.json();
        assert_eq!(response["error"]["code"], code, "{method} {params}: {response}");
        let message = response["error"]["message"].as_str().expect("a message");
        assert!(message.contains(said), "{method} {params}: {message}");
    }
    // The working tree changes under a brain, so it has none.
    let worktree = Harness::worktree();
    let cookie = worktree.sign_in().await;
    let response = worktree.rpc(&cookie, call(1, "brain.status", json!({}))).await.json();
    assert_eq!(response["error"]["code"], -32000);
}

// --- Comments --------------------------------------------------------------

#[tokio::test]
async fn comments_are_written_answered_and_resolved_through_the_server() {
    let harness = Harness::conformance();
    let cookie = harness.sign_in().await;
    harness.result(&cookie, "map.putDraft", json!({ "map": full_map() })).await;
    let none = harness.result(&cookie, "comments.list", json!({})).await;
    assert_eq!(none["comments"], json!([]));

    // About lines of code: the anchor is a citation, as a map makes one.
    let anchor = full_map()["root"]["cites"][0].clone();
    let on_code = harness
        .result(&cookie, "comments.create", json!({ "body": "  Why three?  ", "anchor": anchor }))
        .await;
    assert_eq!((&on_code["body"], &on_code["state"]), (&json!("Why three?"), &json!("pending")));
    assert_eq!(on_code["anchors"], json!([anchor]));
    assert!(on_code["id"].as_str().expect("an ID").starts_with("c_"));

    // About a chapter: RW records the map revision it was written against.
    let on_chapter = harness
        .result(
            &cookie,
            "comments.create",
            json!({ "body": "Say what happens on failure.", "anchor": { "node": "retry" } }),
        )
        .await;
    assert_eq!(on_chapter["anchors"], json!([{ "node": "retry", "map": FULL_REVISION }]));

    let id = on_code["id"].clone();
    let reply =
        harness.result(&cookie, "comments.reply", json!({ "id": id, "body": "Agreed." })).await;
    assert_eq!((&reply["replyTo"], &reply["anchors"]), (&id, &json!([])));
    let edited = harness
        .result(&cookie, "comments.update", json!({ "id": id, "body": "Why three tries?" }))
        .await;
    assert_eq!(edited["body"], "Why three tries?");
    let resolved = harness.result(&cookie, "comments.resolve", json!({ "id": id })).await;
    assert_eq!(resolved["state"], "resolved");
    let reopened =
        harness.result(&cookie, "comments.resolve", json!({ "id": id, "resolved": false })).await;
    assert_eq!(reopened["state"], "pending");

    // Listed with a reply straight after what it answers, each placed in this revision.
    let listed = harness.result(&cookie, "comments.list", json!({})).await;
    let listed = listed["comments"].as_array().expect("a list");
    assert_eq!(listed.len(), 3);
    let at = listed
        .iter()
        .position(|placed| placed["comment"]["id"] == reply["id"])
        .expect("the reply is listed");
    assert_eq!(listed[at - 1]["comment"]["id"], id);
    assert!(listed.iter().all(|placed| placed["placed"] == true));
}

/// A map is as deep as its change needs (D-19), and a comment may be about a
/// chapter or a snippet at any level of it. The map here has chapters and
/// snippets, so a wrong ID is one among right ones.
#[tokio::test]
async fn a_comment_is_about_a_chapter_or_a_snippet_at_any_level_and_none_the_map_lacks() {
    let harness = Harness::conformance();
    let cookie = harness.sign_in().await;
    let path = support::spec_dir().join("conformance/maps/deep.json");
    let deep: Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("the map")).expect("JSON");
    let stored = harness.result(&cookie, "map.putDraft", json!({ "map": deep })).await;
    let revision = stored["revision"].clone();

    // A chapter at level 3, and a snippet in it.
    let on_chapter = harness
        .result(
            &cookie,
            "comments.create",
            json!({ "body": "Does it ever give up?", "anchor": { "node": "call-helper" } }),
        )
        .await;
    assert_eq!(on_chapter["anchors"], json!([{ "node": "call-helper", "map": revision }]));
    let on_snippet = harness
        .result(
            &cookie,
            "comments.create",
            json!({ "body": "Three in all, or three more?", "anchor": { "snippet": "example-request" } }),
        )
        .await;
    assert_eq!(on_snippet["anchors"], json!([{ "snippet": "example-request" }]));

    for (anchor, said) in [
        (json!({ "node": "no-such-chapter" }), "has no chapter with the id `no-such-chapter`"),
        (json!({ "snippet": "no-such-snippet" }), "has no snippet with the id `no-such-snippet`"),
        // The overview is not a chapter.
        (json!({ "node": "root" }), "has no chapter with the id `root`"),
    ] {
        let response = harness
            .rpc(&cookie, call(1, "comments.create", json!({ "body": "x", "anchor": anchor })))
            .await
            .json();
        assert_eq!(response["error"]["code"], -32000, "{anchor}: {response}");
        let message = response["error"]["message"].as_str().expect("a message");
        assert!(message.contains(said), "{anchor}: {message}");
    }
    let listed = harness.result(&cookie, "comments.list", json!({})).await;
    assert_eq!(listed["comments"].as_array().expect("a list").len(), 2);
}

#[tokio::test]
async fn a_comment_must_be_about_something_that_is_there() {
    let harness = Harness::conformance();
    let cookie = harness.sign_in().await;
    let mut wrong_quote = full_map()["root"]["cites"][0].clone();
    wrong_quote["quote"] = json!("not the text");
    for (method, params, code, said) in [
        (
            "comments.create",
            json!({ "body": "x", "anchor": wrong_quote }),
            -32000,
            "the comment's anchor does not hold",
        ),
        (
            "comments.create",
            json!({ "body": "x", "anchor": { "node": "no-such-chapter" } }),
            -32000,
            "has no chapter with the id",
        ),
        (
            "comments.create",
            json!({ "body": "   ", "anchor": { "node": "retry" } }),
            -32000,
            "the comment is empty",
        ),
        ("comments.create", json!({ "body": "x" }), -32602, "invalid params"),
        (
            "comments.create",
            json!({ "body": "x", "anchor": { "line": 3 } }),
            -32602,
            "invalid params",
        ),
        (
            "comments.reply",
            json!({ "id": "c_0000000000000000", "body": "x" }),
            -32000,
            "there is no comment",
        ),
        ("comments.resolve", json!({ "id": "../../HEAD" }), -32000, "there is no comment"),
        ("comments.update", json!({ "id": "c_0000000000000000" }), -32602, "invalid params"),
    ] {
        let response = harness.rpc(&cookie, call(1, method, params.clone())).await.json();
        assert_eq!(response["error"]["code"], code, "{method} {params}: {response}");
        let message = response["error"]["message"].as_str().expect("a message");
        assert!(message.contains(said), "{method} {params}: {message}");
    }
    assert_eq!(harness.result(&cookie, "comments.list", json!({})).await["comments"], json!([]));
}

// --- Snippets --------------------------------------------------------------

#[tokio::test]
async fn the_snippets_of_the_map_are_listed_with_where_they_are() {
    let harness = Harness::conformance();
    let cookie = harness.sign_in().await;
    // The starting map has none.
    let none = harness.result(&cookie, "snippets.list", json!({})).await;
    assert_eq!(none["snippets"], json!([]));

    let path = support::spec_dir().join("conformance/maps/snippets.json");
    let map: Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("the map")).expect("JSON");
    let report = harness.result(&cookie, "map.putDraft", json!({ "map": map })).await;
    assert_eq!(report["stored"], true, "{report}");

    let listed = harness.result(&cookie, "snippets.list", json!({})).await;
    let found: Vec<(&str, &str, bool)> = listed["snippets"]
        .as_array()
        .expect("a list")
        .iter()
        .map(|listed| {
            (
                listed["node"].as_str().expect("a node"),
                listed["snippet"]["kind"].as_str().expect("a kind"),
                listed["known"] == true,
            )
        })
        .collect();
    // In map order. RW has a view for its own five kinds and for no other.
    assert_eq!(
        found,
        [
            ("retry-call", "rw/example", true),
            ("retry-call", "rw/diff", true),
            ("retry-call", "rw/context", true),
            ("retry-limit", "rw/test", true),
            ("retry-limit", "rw/finding", true),
            ("files", "linear/issue", false),
        ]
    );
    // Of one chapter: its own and its sketches'. Of one sketch: its own.
    let kinds_under = |listed: &Value| -> Vec<String> {
        listed["snippets"]
            .as_array()
            .expect("a list")
            .iter()
            .map(|listed| listed["snippet"]["kind"].as_str().expect("a kind").to_owned())
            .collect()
    };
    let chapter = harness.result(&cookie, "snippets.list", json!({ "node": "retry" })).await;
    assert_eq!(
        kinds_under(&chapter),
        ["rw/example", "rw/diff", "rw/context", "rw/test", "rw/finding"]
    );
    let sketch = harness.result(&cookie, "snippets.list", json!({ "node": "retry-limit" })).await;
    assert_eq!(kinds_under(&sketch), ["rw/test", "rw/finding"]);
    // A node the map does not have is an error that names it, not an empty list.
    let missing =
        harness.rpc(&cookie, call(1, "snippets.list", json!({ "node": "nowhere" }))).await;
    let error = &missing.json()["error"];
    assert!(
        error["message"].as_str().is_some_and(|message| message.contains("no node `nowhere`")),
        "{error}"
    );

    // The working tree has no map, and so no snippets: an empty list, not an error.
    let worktree = Harness::worktree();
    let cookie = worktree.sign_in().await;
    assert_eq!(worktree.result(&cookie, "snippets.list", json!({})).await["snippets"], json!([]));
    assert_eq!(
        worktree.result(&cookie, "snippets.list", json!({ "node": "any" })).await["snippets"],
        json!([])
    );
}

// --- Events ----------------------------------------------------------------

/// A server on a real socket over the conformance repository, a session
/// with it, and what stops it.
struct Running {
    address: std::net::SocketAddr,
    cookie: String,
    stop: tokio::sync::oneshot::Sender<()>,
    running: tokio::task::JoinHandle<std::io::Result<()>>,
    _built: support::Built,
}

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

impl Running {
    async fn start() -> Self {
        let built = support::build_conformance();
        let git = Git::discover(&built.root).expect("the script made a repository");
        let spec = SubjectSpec::Range { base: "spec-base".into(), head: "spec-head".into() };
        let options = ServeOptions { git, spec, sources: Sources::default(), base: None, port: 0 };
        let server = Server::bind(options).await.expect("a free port");
        let address = server.address();
        let link = server.open_url();
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let running = tokio::spawn(server.run(async {
            let _ = stopped.await;
        }));
        let path = link.strip_prefix(&format!("http://{address}")).expect("a path").to_owned();
        let mut running = Self { address, cookie: String::new(), stop, running, _built: built };
        let signed_in = running.http(&format!("GET {path} HTTP/1.1"), "").await;
        let cookie = signed_in
            .lines()
            .find(|line| line.to_ascii_lowercase().starts_with("set-cookie:"))
            .and_then(|line| line.split_once(':'))
            .and_then(|(_, value)| value.split(';').next())
            .expect("signing in sets a cookie")
            .trim()
            .to_owned();
        running.cookie = cookie;
        running
    }

    fn origin(&self) -> String {
        format!("http://{}", self.address)
    }

    /// One HTTP request on its own connection, as a browser on this origin
    /// would send it. Returns the whole response as text.
    async fn http(&self, request_line: &str, body: &str) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut stream = tokio::net::TcpStream::connect(self.address).await.expect("listening");
        let request = format!(
            "{request_line}\r\nHost: {}\r\nOrigin: {}\r\nCookie: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            self.address,
            self.origin(),
            self.cookie,
            body.len()
        );
        stream.write_all(request.as_bytes()).await.expect("writable");
        let mut response = String::new();
        stream.read_to_string(&mut response).await.expect("readable");
        response
    }

    /// Calls a method over HTTP, as a second page would, and returns its result.
    async fn result(&self, method: &str, params: Value) -> Value {
        let response = self.http("POST /rpc HTTP/1.1", &call(1, method, params).to_string()).await;
        let (_, body) = response.split_once("\r\n\r\n").expect("a response has a body");
        let answer: Value = serde_json::from_str(body)
            .unwrap_or_else(|error| panic!("not JSON ({error}): {response}"));
        assert!(answer.get("error").is_none(), "{method} failed: {answer}");
        answer["result"].clone()
    }

    /// Asks for the events socket with these headers.
    async fn events(
        &self,
        cookie: Option<&str>,
        origin: Option<&str>,
    ) -> Result<Socket, tokio_tungstenite::tungstenite::Error> {
        use tokio_tungstenite::tungstenite::client::IntoClientRequest;
        let mut request =
            format!("ws://{}/events", self.address).into_client_request().expect("a URL");
        for (name, value) in [("cookie", cookie), ("origin", origin)] {
            if let Some(value) = value {
                request.headers_mut().insert(name, value.parse().expect("a header value"));
            }
        }
        tokio_tungstenite::connect_async(request).await.map(|(socket, _)| socket)
    }

    /// Stops the server, which must not take long whatever is still open.
    async fn stop(self) {
        self.stop.send(()).expect("the server is still running");
        tokio::time::timeout(std::time::Duration::from_secs(5), self.running)
            .await
            .expect("the server stops promptly")
            .expect("the server task finishes")
            .expect("the server stops cleanly");
    }
}

/// The next event on a socket, which must come soon.
async fn next_event(socket: &mut Socket) -> Value {
    use futures_util::StreamExt;
    use tokio_tungstenite::tungstenite::Message;
    let message = tokio::time::timeout(std::time::Duration::from_secs(5), socket.next())
        .await
        .expect("an event arrives within five seconds")
        .expect("the socket is open")
        .expect("a WebSocket message");
    match message {
        Message::Text(text) => serde_json::from_str(text.as_str()).expect("an event is JSON"),
        other => panic!("an event is text, not {other:?}"),
    }
}

/// Whether anything arrives on a socket in the time of two looks.
async fn stays_quiet(socket: &mut Socket) -> bool {
    use futures_util::StreamExt;
    tokio::time::timeout(std::time::Duration::from_millis(1200), socket.next()).await.is_err()
}

#[tokio::test]
async fn a_page_is_told_when_a_map_acceptance_or_comments_change() {
    let server = Running::start().await;
    let origin = server.origin();
    let mut socket =
        server.events(Some(&server.cookie), Some(&origin)).await.expect("the socket opens");
    // A second page, to show that every page that is open is told.
    let mut other =
        server.events(Some(&server.cookie), Some(&origin)).await.expect("the socket opens");

    // Nothing changes, so nothing is said.
    assert!(stays_quiet(&mut socket).await);

    // Each change is made through `/rpc`, which writes the same files `rw`
    // does from a terminal. The socket is told by the files.
    let report = server.result("map.putDraft", json!({ "map": full_map() })).await;
    assert_eq!(report["stored"], true, "{report}");
    let event = next_event(&mut socket).await;
    assert_eq!(event, json!({ "jsonrpc": "2.0", "method": "map.updated" }));
    assert_eq!(next_event(&mut other).await["method"], "map.updated");

    let hunks = server.result("subject.hunks", json!({})).await;
    let hunk = hunks["files"][0]["hunks"][0]["id"].as_str().expect("a hunk").to_owned();
    server.result("brain.accept", json!({ "hunks": [hunk] })).await;
    assert_eq!(next_event(&mut socket).await["method"], "brain.updated");
    assert_eq!(next_event(&mut other).await["method"], "brain.updated");

    server
        .result("comments.create", json!({ "anchor": { "node": "retry" }, "body": "Why three?" }))
        .await;
    assert_eq!(next_event(&mut socket).await["method"], "comments.updated");
    assert_eq!(next_event(&mut other).await["method"], "comments.updated");

    // One event for one change, and only of its kind.
    assert!(stays_quiet(&mut socket).await);
    // Reading changes nothing.
    server.result("map.get", json!({})).await;
    server.result("brain.status", json!({})).await;
    server.result("comments.list", json!({})).await;
    assert!(stays_quiet(&mut socket).await);

    server.stop().await;
}

#[tokio::test]
async fn the_events_socket_is_behind_the_guard() {
    use tokio_tungstenite::tungstenite::Error;
    let server = Running::start().await;
    let origin = server.origin();
    let status = |refused: Result<Socket, Error>| match refused {
        Err(Error::Http(response)) => response.status().as_u16(),
        Err(other) => panic!("refused, but not by an HTTP answer: {other}"),
        Ok(_) => panic!("the socket opened"),
    };

    // No session, or one that was made up.
    assert_eq!(status(server.events(None, Some(&origin)).await), 401);
    let made_up = format!("rw_session_{}=made-up", server.address.port());
    assert_eq!(status(server.events(Some(&made_up), Some(&origin)).await), 401);
    // Another site's page, with the browser's cookie for this one. A
    // WebSocket is not held to the same-origin policy, so only this check
    // stands between that page and the events.
    for other in ["http://evil.example", "null", "http://127.0.0.1:1"] {
        assert_eq!(
            status(server.events(Some(&server.cookie), Some(other)).await),
            403,
            "Origin: {other}"
        );
    }
    // A request that is not a WebSocket handshake gets no events.
    let plain = server.http("GET /events HTTP/1.1", "").await;
    assert!(!plain.starts_with("HTTP/1.1 101"), "{plain}");
    assert!(!plain.starts_with("HTTP/1.1 200"), "{plain}");
    assert!(plain.to_ascii_lowercase().contains("content-security-policy:"), "{plain}");

    // With its own origin and a session, it opens.
    assert!(server.events(Some(&server.cookie), Some(&origin)).await.is_ok());
    server.stop().await;
}

#[tokio::test]
async fn an_open_events_socket_does_not_keep_the_server_running() {
    use futures_util::StreamExt;
    use tokio_tungstenite::tungstenite::Message;
    let server = Running::start().await;
    let origin = server.origin();
    let mut socket =
        server.events(Some(&server.cookie), Some(&origin)).await.expect("the socket opens");
    // What the page sends is not acted on, and does not end the socket.
    {
        use futures_util::SinkExt;
        socket
            .send(Message::text("{\"jsonrpc\":\"2.0\",\"method\":\"map.updated\"}"))
            .await
            .expect("sendable");
    }
    assert!(stays_quiet(&mut socket).await);

    // `stop` fails the test if the server takes more than five seconds.
    server.stop().await;
    // The page is told the socket is closing, and then it ends.
    let last = tokio::time::timeout(std::time::Duration::from_secs(5), socket.next())
        .await
        .expect("the socket ends when the server stops");
    assert!(matches!(last, None | Some(Ok(Message::Close(_)) | Err(_))), "{last:?}");
}
