//! Desktop-only Streamable HTTP. One rmcp session manager per authenticated
//! session prevents cross-client stream resumption, including GET and DELETE.
use super::{Engine, Server, Session, ipc::LocalControl};
use http_body_util::{BodyExt, Full, Limited, combinators::BoxBody};
use hyper::{
    Method, Request, Response, StatusCode,
    body::{Bytes, Incoming},
    header::{self, HeaderMap},
    server::conn::http1,
    service::service_fn,
};
use hyper_util::rt::{TokioIo, TokioTimer};
use rmcp::transport::streamable_http_server::{
    SessionId, SessionManager, StreamableHttpServerConfig, StreamableHttpService,
    session::local::LocalSessionManager,
};
use std::{
    collections::HashMap,
    convert::Infallible,
    net::Ipv4Addr,
    sync::{Arc, Mutex},
    time::Duration,
};
use terust_vault::Vault;
use tokio::{net::TcpListener, runtime::Handle, task::JoinSet, time::timeout};
use tokio_util::sync::CancellationToken;

pub const PORT: u16 = 47861;
pub fn endpoint() -> String {
    format!("http://127.0.0.1:{PORT}/mcp")
}
const SESSION: &str = "mcp-session-id";
const BODY_LIMIT: usize = 1024 * 1024;
const DEADLINE: Duration = Duration::from_secs(10);
type Reply = Response<BoxBody<Bytes, Infallible>>;

pub struct Listener {
    stop: CancellationToken,
    task: tokio::task::JoinHandle<()>,
    port: u16,
}
impl Listener {
    /// Only a port can be chosen (zero for ephemeral test fixtures).
    pub fn start(
        vault: Vault,
        control: LocalControl,
        port: u16,
        runtime: &Handle,
    ) -> anyhow::Result<Self> {
        anyhow::ensure!(vault.mcp_http_enabled()?, "Local HTTP is disabled.");
        let _enter = runtime.enter();
        let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
        let port = listener.local_addr()?.port();
        listener.set_nonblocking(true)?;
        let listener = TcpListener::from_std(listener)?;
        let stop = CancellationToken::new();
        let state = Arc::new(State {
            host: format!("127.0.0.1:{port}"),
            engine: Arc::new(Engine::new(vault.clone())),
            vault,
            control,
            stop: stop.clone(),
            routes: Default::default(),
        });
        let task = runtime.spawn(state.run(listener));
        Ok(Self { stop, task, port })
    }
    pub fn running(&self) -> bool {
        !self.stop.is_cancelled() && !self.task.is_finished()
    }
    pub fn port(&self) -> u16 {
        self.port
    }
    pub async fn shutdown(mut self) {
        self.stop.cancel();
        let _ = (&mut self.task).await;
    }
}
impl Drop for Listener {
    fn drop(&mut self) {
        self.stop.cancel();
    }
}

struct State {
    host: String,
    vault: Vault,
    engine: Arc<Engine>,
    control: LocalControl,
    stop: CancellationToken,
    routes: Mutex<HashMap<SessionId, Arc<Route>>>,
}
struct Route {
    engine: Arc<Engine>,
    session: Arc<Session>,
    manager: Arc<LocalSessionManager>,
    service: StreamableHttpService<Server, LocalSessionManager>,
}
impl Route {
    fn close(&self) {
        self.service.config.cancellation_token.cancel();
        self.engine.close_session(&self.session);
    }
}
impl Drop for Route {
    fn drop(&mut self) {
        self.close();
    }
}

fn reject(status: StatusCode) -> Reply {
    let mut r = Response::builder().status(status);
    if status == StatusCode::UNAUTHORIZED {
        r = r.header(header::WWW_AUTHENTICATE, "Bearer");
    }
    r.body(Full::new(Bytes::new()).boxed()).unwrap()
}

fn single<'a>(headers: &'a HeaderMap, key: &'static str) -> Result<Option<&'a str>, StatusCode> {
    let mut values = headers.get_all(key).iter();
    let value = values
        .next()
        .map(|v| v.to_str())
        .transpose()
        .map_err(|_| StatusCode::BAD_REQUEST)?;
    if values.next().is_some() {
        return Err(StatusCode::BAD_REQUEST);
    }
    Ok(value)
}

impl State {
    async fn run(self: Arc<Self>, listener: TcpListener) {
        let mut connections = JoinSet::new();
        let mut tick = tokio::time::interval(Duration::from_millis(500));
        let maintain = self.engine.maintain();
        tokio::pin!(maintain);
        loop {
            tokio::select! {
                biased;
                _ = self.stop.cancelled() => break,
                _ = &mut maintain => break,
                _ = tick.tick() => {
                    if !self.vault.mcp_http_enabled().unwrap_or(false) { break; }
                }
                Some(_) = connections.join_next(), if !connections.is_empty() => {}
                result = listener.accept() => {
                    let Ok((stream, peer)) = result else { break };
                    if connections.len() >= 128 || !peer.ip().is_loopback() { continue; }
                    let state = self.clone();
                    connections.spawn(async move {
                        let service = service_fn(move |request| {
                            let state = state.clone();
                            async move {
                                let response = state.handle(request).await.unwrap_or_else(reject);
                                Ok::<_, Infallible>(response)
                            }
                        });
                        let _ = http1::Builder::new()
                            .timer(TokioTimer::new())
                            .header_read_timeout(DEADLINE)
                            .max_buf_size(32 * 1024)
                            .serve_connection(TokioIo::new(stream), service).await;
                    });
                }
            }
        }
        self.stop.cancel();
        drop(listener);
        connections.shutdown().await;
        let routes = std::mem::take(&mut *self.routes.lock().unwrap());
        for route in routes.values() {
            route.close();
        }
        for route in routes.values() {
            route.session.drained().await;
        }
    }

    async fn handle(self: &Arc<Self>, mut req: Request<Incoming>) -> Result<Reply, StatusCode> {
        if req.uri().authority().is_some() || req.uri() != "/mcp" {
            return Err(StatusCode::NOT_FOUND);
        }
        if single(req.headers(), "host")? != Some(&self.host)
            || single(req.headers(), "origin")?
                .is_some_and(|v| v != format!("http://{}", self.host))
        {
            return Err(StatusCode::FORBIDDEN);
        }
        if !matches!(*req.method(), Method::GET | Method::DELETE | Method::POST) {
            return Err(StatusCode::METHOD_NOT_ALLOWED);
        }
        single(req.headers(), "authorization")?;
        // Never pass credentials on to the SDK, request extensions or errors.
        let auth = req
            .headers_mut()
            .remove(header::AUTHORIZATION)
            .ok_or(StatusCode::UNAUTHORIZED)?;
        let token = auth
            .to_str()
            .ok()
            .and_then(|s| s.split_once(' '))
            .filter(|(k, _)| k.eq_ignore_ascii_case("bearer"))
            .map(|(_, v)| v)
            .ok_or(StatusCode::UNAUTHORIZED)?;
        let id = single(req.headers(), SESSION)?.map(SessionId::from);
        let (parts, body) = req.into_parts();
        let bytes = timeout(DEADLINE, Limited::new(body, BODY_LIMIT).collect())
            .await
            .map_err(|_| StatusCode::REQUEST_TIMEOUT)?
            .map_err(|_| StatusCode::PAYLOAD_TOO_LARGE)?
            .to_bytes();
        if self.stop.is_cancelled() || !self.vault.mcp_http_enabled().unwrap_or(false) {
            return Err(StatusCode::SERVICE_UNAVAILABLE);
        }
        self.vault
            .authenticate_mcp_session(token)
            .map_err(|_| StatusCode::UNAUTHORIZED)?;
        let delete = parts.method == Method::DELETE;
        // No sessionless execution or implicit retry. Only the stateful MCP
        // handshake may allocate an engine session.
        if id.is_none()
            && (parts.method != Method::POST
                || !matches!(serde_json::from_slice::<rmcp::model::ClientJsonRpcMessage>(&bytes),
                Ok(rmcp::model::ClientJsonRpcMessage::Request(r)) if matches!(r.request, rmcp::model::ClientRequest::InitializeRequest(_))))
        {
            return Err(StatusCode::BAD_REQUEST);
        }
        let req = Request::from_parts(parts, Full::new(bytes));
        if let Some(id) = id {
            let route = self
                .routes
                .lock()
                .unwrap()
                .get(&id)
                .cloned()
                .ok_or(StatusCode::NOT_FOUND)?;
            self.engine
                .session(token, route.session.id())
                .map_err(|_| StatusCode::NOT_FOUND)?;
            let reply = route.service.handle(req).await;
            if delete && reply.status().is_success() {
                self.routes.lock().unwrap().remove(&id);
                route.close();
            }
            return Ok(reply);
        }

        let session = self
            .engine
            .open_session(token)
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        let manager = Arc::new(LocalSessionManager::default());
        let handler = session.clone();
        let service = StreamableHttpService::new(
            move || Ok(Server(handler.clone())),
            manager.clone(),
            StreamableHttpServerConfig::default()
                .with_max_request_body_bytes(BODY_LIMIT)
                .with_cancellation_token(self.stop.child_token()),
        );
        let route = Arc::new(Route {
            engine: self.engine.clone(),
            session,
            manager,
            service,
        });
        let reply = timeout(DEADLINE, route.service.handle(req))
            .await
            .map_err(|_| StatusCode::REQUEST_TIMEOUT)?;
        if reply.status().is_success() {
            let id =
                SessionId::from(single(reply.headers(), SESSION)?.ok_or(StatusCode::BAD_REQUEST)?);
            self.routes
                .lock()
                .unwrap()
                .insert(id.clone(), route.clone());
            let state = Arc::downgrade(self);
            let control = self.control.clone();
            let stop = self.stop.clone();
            tokio::spawn(async move {
                tokio::select! {
                    // Leave shutdown ownership with run(), which waits for
                    // cancellation and audit writes before returning.
                    biased;
                    _ = stop.cancelled() => return,
                    _ = control.publish(&route.session) => {},
                    _ = async {
                        while route.manager.has_session(&id).await.unwrap_or(false) {
                            tokio::time::sleep(Duration::from_secs(1)).await;
                        }
                    } => {}
                }
                route.close();
                route.session.drained().await;
                if let Some(state) = state.upgrade() {
                    state.routes.lock().unwrap().remove(&id);
                }
            });
        }
        Ok(reply)
    }
}
