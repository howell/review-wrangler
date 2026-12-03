//! The local HTTP server: JSON-RPC, the embedded web UI and its hardening.
//!
//! See `docs/bible.md`: D-07, D-08, D-27, and Specifications → Local protocol.
//!
//! The server binds to 127.0.0.1 only. Every request passes [`guard`], which
//! checks the Host and Origin headers and the session cookie before anything
//! else runs. A browser gets its cookie by opening a link that carries a
//! one-time token. There are no CORS headers, and every response carries a
//! strict Content Security Policy. Don't add a route that skips the guard.
//!
//! [`guard`]: security::guard

mod assets;
mod auth;
mod rpc;
mod security;

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;

use axum::Router;
use axum::middleware;
use axum::routing::{get, post};
use rw_core::Git;
use rw_core::subject::ResolveOptions;
use rw_protocol::SubjectSpec;

pub use assets::web_app_is_embedded;
pub use security::CONTENT_SECURITY_POLICY;

/// What `rw serve` was asked to show.
#[derive(Debug, Clone)]
pub struct ServeOptions {
    pub git: Git,
    /// The subject requests get when they name none.
    pub spec: SubjectSpec,
    /// Settings for resolving subjects, including any `--base`.
    pub resolve: ResolveOptions,
    /// The port to listen on. 0 means any free port.
    pub port: u16,
}

/// Everything a request handler can reach.
#[derive(Debug, Clone)]
pub(crate) struct AppState(Arc<Inner>);

#[derive(Debug)]
pub(crate) struct Inner {
    pub git: Git,
    pub spec: SubjectSpec,
    pub resolve: ResolveOptions,
    pub auth: auth::Auth,
}

impl std::ops::Deref for AppState {
    type Target = Inner;

    fn deref(&self) -> &Inner {
        &self.0
    }
}

/// A server that is bound to its port and ready to run.
#[derive(Debug)]
pub struct Server {
    listener: tokio::net::TcpListener,
    address: SocketAddr,
    token: String,
    router: Router,
}

impl Server {
    /// Binds to 127.0.0.1 and prepares the one-time token.
    pub async fn bind(options: ServeOptions) -> std::io::Result<Self> {
        let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, options.port)).await?;
        let address = listener.local_addr()?;
        let (router, token) = router(options, address.port());
        Ok(Self { listener, address, token, router })
    }

    /// The address the server listens on.
    pub fn address(&self) -> SocketAddr {
        self.address
    }

    /// The link that signs a browser in. It works once.
    pub fn open_url(&self) -> String {
        format!("http://{}/auth?token={}", self.address, self.token)
    }

    /// Serves until `shutdown` completes.
    pub async fn run(
        self,
        shutdown: impl Future<Output = ()> + Send + 'static,
    ) -> std::io::Result<()> {
        axum::serve(self.listener, self.router).with_graceful_shutdown(shutdown).await
    }
}

/// Builds the router and the one-time token that signs the first browser in.
///
/// `port` names the session cookie, so two servers on one machine do not
/// overwrite each other's cookies.
fn router(options: ServeOptions, port: u16) -> (Router, String) {
    let (auth, token) = auth::Auth::new(port);
    let state = AppState(Arc::new(Inner {
        git: options.git,
        spec: options.spec,
        resolve: options.resolve,
        auth,
    }));
    let router = Router::new()
        .route("/auth", get(auth::exchange))
        .route("/rpc", post(rpc::handle))
        .fallback(assets::serve)
        // The guard wraps every route, including the fallback and any 405.
        .layer(middleware::from_fn_with_state(state.clone(), security::guard))
        .with_state(state);
    (router, token)
}

/// Runs the server on its own runtime until Ctrl-C.
///
/// `ready` is called once the server is listening, with the address and the
/// one-time link.
pub fn serve_blocking(
    options: ServeOptions,
    ready: impl FnOnce(SocketAddr, &str),
) -> std::io::Result<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    runtime.block_on(async move {
        let server = Server::bind(options).await?;
        ready(server.address(), &server.open_url());
        server
            .run(async {
                // If the signal handler cannot be installed, keep serving.
                if tokio::signal::ctrl_c().await.is_err() {
                    std::future::pending::<()>().await;
                }
            })
            .await
    })
}

#[cfg(test)]
mod tests;
