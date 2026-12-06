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
mod events;
mod rpc;
mod security;

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;

use axum::Router;
use axum::middleware;
use axum::routing::{get, post};
use rw_core::Git;
use rw_core::config::Sources;
use rw_protocol::SubjectSpec;
use rw_protocol::event::EVENTS_PATH;

pub use assets::web_app_is_embedded;
pub use security::CONTENT_SECURITY_POLICY;

/// What `rw serve` was asked to show.
#[derive(Debug, Clone)]
pub struct ServeOptions {
    pub git: Git,
    /// The subject requests get when they name none.
    pub spec: SubjectSpec,
    /// The command line's settings and the environment's. Each request's
    /// subject is resolved under them by `rw_core::resolve_under_settings`.
    pub sources: Sources,
    /// The `--base` the server was started with, if any.
    pub base: Option<String>,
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
    pub sources: Sources,
    pub base: Option<String>,
    pub auth: auth::Auth,
    /// Becomes true when the server is asked to stop. Whatever stays open
    /// for as long as a page does, as the events socket does, ends on it.
    pub stopping: tokio::sync::watch::Sender<bool>,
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
    router: Guarded,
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
        self.router.serve(self.listener, shutdown).await
    }
}

/// Every route the server has. Add new ones here: whatever this returns is
/// served only through [`Guarded`], so it is behind the guard.
fn routes() -> Router<AppState> {
    Router::new()
        .route("/auth", get(auth::exchange))
        .route("/rpc", post(rpc::handle))
        .route(EVENTS_PATH, get(events::upgrade))
        .fallback(assets::serve)
}

/// The server's routes with the guard around every one of them, the fallback
/// and any 405 included (D-27).
///
/// It deliberately has no way to add a route. A route added to an axum router
/// after its `layer` call is outside that layer, and nothing would fail; here
/// the only way in is [`routes`], and the only way out is to be served.
#[derive(Debug, Clone)]
pub(crate) struct Guarded {
    router: Router,
    state: AppState,
}

impl Guarded {
    fn new(routes: Router<AppState>, state: AppState) -> Self {
        let guard = middleware::from_fn_with_state(state.clone(), security::guard);
        Self { router: routes.layer(guard).with_state(state.clone()), state }
    }

    async fn serve(
        self,
        listener: tokio::net::TcpListener,
        shutdown: impl Future<Output = ()> + Send + 'static,
    ) -> std::io::Result<()> {
        let state = self.state;
        axum::serve(listener, self.router)
            .with_graceful_shutdown(async move {
                shutdown.await;
                // A graceful stop waits for open connections. An events
                // socket stays open as long as its page, so it is told.
                state.stopping.send_replace(true);
            })
            .await
    }

    /// The router itself, for tests that send it requests without a socket.
    #[cfg(test)]
    pub(crate) fn into_router(self) -> Router {
        self.router
    }
}

/// Builds the router and the one-time token that signs the first browser in.
///
/// `port` names the session cookie, so two servers on one machine do not
/// overwrite each other's cookies.
fn router(options: ServeOptions, port: u16) -> (Guarded, String) {
    let (auth, token) = auth::Auth::new(port);
    let state = AppState(Arc::new(Inner {
        git: options.git,
        spec: options.spec,
        sources: options.sources,
        base: options.base,
        auth,
        stopping: tokio::sync::watch::Sender::new(false),
    }));
    (Guarded::new(routes(), state), token)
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
