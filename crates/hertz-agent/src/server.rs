//! The MCP server, reachable only from this computer and only with the key of the user.

use crate::{Agents, Remote};
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::{header, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
    ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::{RequestContext, RoleServer};
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use rmcp::{ErrorData, ServerHandler};
use serde_json::Value;
use std::net::{Ipv4Addr, TcpListener};
use std::sync::{Arc, LazyLock};
use std::thread::{self, JoinHandle};
use tokio::sync::oneshot;

const INSTRUCTIONS: &str = "Hertz controls stage lights. These tools read and edit the show that the user has open, while they watch. Start with get_show, and read_guide before the first change. The user can undo everything you do, and saves the project themselves.";
/// A large show with every scene in one call stays far below this.
const LARGEST: usize = 16 * 1024 * 1024;

pub(crate) static TOOLS: LazyLock<Vec<Tool>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("tools.json")).expect("tools.json is valid")
});

/// Runs a tool by its name for an agent, which can say who it is.
type Run = dyn Fn(&str, Value, Option<String>) -> Result<Value, String> + Send + Sync;

/// Speaks MCP. What the tools do is up to `run`.
#[derive(Clone)]
pub(crate) struct Handler {
    run: Arc<Run>,
}

impl Handler {
    pub fn new(
        run: impl Fn(&str, Value, Option<String>) -> Result<Value, String> + Send + Sync + 'static,
    ) -> Self {
        Self { run: Arc::new(run) }
    }
}

impl ServerHandler for Handler {
    fn get_info(&self) -> ServerConfig {
        let me = Implementation::new("hertz", env!("CARGO_PKG_VERSION")).with_title("Hertz");
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(me)
            .with_instructions(INSTRUCTIONS)
    }

    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(TOOLS.clone()))
    }

    fn get_tool(&self, name: &str) -> Option<Tool> {
        TOOLS.iter().find(|tool| tool.name == name).cloned()
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let agent = context.client_info().map(|c| c.title.unwrap_or(c.name));
        let args = Value::Object(request.arguments.unwrap_or_default());
        let run = self.run.clone();
        // Autoscript and previews take a moment, and must not hold up other calls.
        let work = tokio::task::spawn_blocking(move || run(&request.name, args, agent));
        let result = work
            .await
            .unwrap_or_else(|_| Err("Hertz could not do that.".into()));
        // Agents read an error like any other answer, and can then try something else.
        Ok(match result {
            Ok(Value::String(text)) => CallToolResult::success(vec![ContentBlock::text(text)]),
            Ok(value) => CallToolResult::success(vec![ContentBlock::text(value.to_string())]),
            Err(error) => CallToolResult::error(vec![ContentBlock::text(error)]),
        }
        .into())
    }
}

/// Stops when it is dropped.
pub(crate) struct Server {
    stop: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
    pub port: u16,
}

impl Server {
    pub fn start(agents: Agents, port: u16, key: String) -> Result<Self, String> {
        let failed = |e: std::io::Error| match e.kind() {
            std::io::ErrorKind::AddrInUse => {
                format!("Another program uses port {port}. Is Hertz open twice?")
            }
            _ => format!("Agents cannot connect: {e}"),
        };
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).map_err(failed)?;
        listener.set_nonblocking(true).map_err(failed)?;
        let port = listener.local_addr().map_err(failed)?.port();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(failed)?;
        let (stop, stopped) = oneshot::channel();
        let thread = thread::Builder::new()
            .name("hertz-agents".into())
            .spawn(move || {
                runtime.block_on(async {
                    let Ok(listener) = tokio::net::TcpListener::from_std(listener) else {
                        return;
                    };
                    tokio::select! {
                        _ = axum::serve(listener, router(agents, key)) => {}
                        _ = stopped => {}
                    }
                });
                runtime.shutdown_background();
            })
            .map_err(failed)?;
        Ok(Self {
            stop: Some(stop),
            thread: Some(thread),
            port,
        })
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        drop(self.stop.take());
        // The port is free again after this.
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn router(agents: Agents, key: String) -> Router {
    let desk = agents.clone();
    let handler = Handler::new(move |tool, args, agent| desk.call(tool, args, agent));
    // Every request stands on its own, so agents go on when Hertz was closed for a moment.
    let config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .with_max_request_body_bytes(LARGEST);
    let mcp: StreamableHttpService<_, LocalSessionManager> =
        StreamableHttpService::new(move || Ok(handler.clone()), Arc::default(), config);
    Router::new()
        .route_service("/mcp", mcp)
        .route("/tool", post(tool))
        .layer(DefaultBodyLimit::max(LARGEST))
        .layer(middleware::from_fn_with_state(Arc::new(key), only_the_user))
        .with_state(agents)
}

/// For the bridge, which has spoken MCP already.
async fn tool(State(agents): State<Agents>, Json(remote): Json<Remote>) -> Response {
    let work = move || agents.call(&remote.tool, remote.args, remote.agent);
    match tokio::task::spawn_blocking(work).await {
        Ok(result) => Json(result).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/// Web pages can reach this port too, but they do not have the key, and a browser always says where
/// a request comes from.
async fn only_the_user(State(key): State<Arc<String>>, request: Request, next: Next) -> Response {
    let headers = request.headers();
    if headers.contains_key(header::ORIGIN) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let sent = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok());
    let sent = sent.and_then(|v| v.strip_prefix("Bearer "));
    if !sent.is_some_and(|sent| same(sent, &key)) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    next.run(request).await
}

/// Takes as long for a key that is almost right as for any other.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0, |all, (a, b)| all | (a ^ b))
            == 0
}
