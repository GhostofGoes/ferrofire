//! The JSON API and the live event stream: a thin adapter over `Workspace` and the actions. Every route passes the
//! Host, Origin and token checks first.

use super::actions::{self, Bases, CaseFormat, SimError, SimRequest};
use super::assets::{self, Table};
use super::run::{self, publish_interval, RunError, RunEvent, Runs};
use super::workspace::{
    edit_shared, name_ok, Edited, Event, EventKind, Op, Shared, Workspace, WsError,
};
use crate::bundle::Arch;
use crate::model::diagram::layout;
use crate::model::diagram::{registry, Diagram};
use axum::body::Bytes;
use axum::extract::{Path, Query, Request, State};
use axum::http::{header, HeaderMap, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::sse::{self, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::convert::Infallible;
use std::path::PathBuf;
use std::sync::Arc;
use tokio_stream::wrappers::errors::BroadcastStreamRecvError;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::{Stream, StreamExt};

pub struct Config {
    pub dir: PathBuf,
    pub token: Option<String>,
    /// Host header values accepted besides the loopback names; `*` accepts any (a wildcard listen address).
    pub hosts: Vec<String>,
    pub bases: Bases,
}

#[derive(Clone)]
pub struct AppState {
    pub ws: Shared,
    pub runs: Arc<Runs>,
    pub cfg: Arc<Config>,
}

pub fn router(state: AppState) -> Router {
    router_with(state, Router::new())
}

/// The API plus `extra` routes, all behind the same checks.
pub fn router_with(state: AppState, extra: Router) -> Router {
    let api = Router::new()
        .route("/", get(root))
        .route("/assets/{file}", get(asset))
        .route("/api/blocks", get(|| async { Json(registry()) }))
        .route("/api/diagrams", get(list).post(create))
        .route("/api/diagrams/{name}", get(read).put(put).delete(remove))
        .route("/api/diagrams/{name}/tags", get(tags))
        .route("/api/diagrams/{name}/ops", post(ops))
        .route("/api/diagrams/{name}/validate", post(validate))
        .route("/api/diagrams/{name}/simulate", post(simulate))
        .route("/api/diagrams/{name}/explain", get(explain))
        .route("/api/diagrams/{name}/bundle", post(bundle))
        .route(
            "/api/diagrams/{name}/run",
            get(run_status).post(run_start).delete(run_stop),
        )
        .route("/api/diagrams/{name}/run/writes", post(run_writes))
        .route("/api/diagrams/{name}/run/disarm", post(run_disarm))
        .route("/api/diagrams/{name}/hardware/check", post(hardware_check))
        .route("/api/runs", get(run_list))
        .route("/api/import", post(import))
        .route("/api/bundles/{file}", get(download))
        .route("/api/events", get(events))
        .fallback(spa)
        .with_state(state.clone());
    api.merge(extra)
        .layer(middleware::from_fn_with_state(state, guard))
}

// ---- checks ----------------------------------------------------------------------------------------------------

struct ApiErr(StatusCode, Value);

impl IntoResponse for ApiErr {
    fn into_response(self) -> Response {
        (self.0, Json(self.1)).into_response()
    }
}

fn refuse(code: StatusCode, msg: &str) -> ApiErr {
    ApiErr(code, json!({ "error": msg }))
}

impl From<WsError> for ApiErr {
    fn from(e: WsError) -> ApiErr {
        let code = match &e {
            WsError::BadName(_) | WsError::Invalid(_) => StatusCode::BAD_REQUEST,
            WsError::Layout(_) => StatusCode::UNPROCESSABLE_ENTITY,
            WsError::NotFound(_) => StatusCode::NOT_FOUND,
            WsError::Exists(_) | WsError::Conflict { .. } => StatusCode::CONFLICT,
            WsError::Io(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };
        ApiErr(code, e.json())
    }
}

/// `localhost`, `127.0.0.1` or `[::1]`, with or without a port.
fn loopback(host: &str) -> bool {
    let name = match host.strip_prefix('[') {
        Some(rest) => rest.split(']').next().unwrap_or(""),
        None => host.split(':').next().unwrap_or(""),
    };
    matches!(name, "localhost" | "127.0.0.1" | "::1")
}

fn header_str(h: &HeaderMap, name: header::HeaderName) -> Option<&str> {
    h.get(name)?.to_str().ok()
}

fn token_ok(cfg: &Config, req: &Request) -> bool {
    let Some(want) = cfg.token.as_deref() else {
        return true;
    };
    let bearer =
        header_str(req.headers(), header::AUTHORIZATION).and_then(|v| v.strip_prefix("Bearer "));
    // EventSource cannot set headers
    let query = (req.uri().path() == "/api/events")
        .then(|| req.uri().query())
        .flatten()
        .and_then(|q| q.split('&').find_map(|p| p.strip_prefix("token=")))
        .map(percent_decode);
    bearer
        .map(String::from)
        .or(query)
        .is_some_and(|got| same(&got, want))
}

/// Equal strings, compared without stopping at the first difference (only the length can leak).
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

/// `%XX` escapes decoded; a `%` not followed by two hex digits stays as it is.
fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |k: usize| b.get(k).and_then(|c| (*c as char).to_digit(16));
        match (b[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(h), Some(l)) => {
                out.push((h * 16 + l) as u8);
                i += 3;
            }
            (c, _, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn api_path(p: &str) -> bool {
    ["/api", "/mcp"]
        .iter()
        .any(|d| p == *d || p.strip_prefix(d).is_some_and(|r| r.starts_with('/')))
}

/// A GET for the editor page or its files: they hold no data, so they need no token (Host and Origin still apply).
fn is_static(method: &Method, path: &str) -> bool {
    *method == Method::GET && !api_path(path)
}

fn check(cfg: &Config, req: &Request) -> Result<(), ApiErr> {
    let host = header_str(req.headers(), header::HOST).unwrap_or("");
    if !(loopback(host) || cfg.hosts.iter().any(|h| h == "*" || h == host)) {
        return Err(refuse(StatusCode::FORBIDDEN, "host not allowed"));
    }
    if let Some(origin) = req.headers().get(header::ORIGIN) {
        let same = origin
            .to_str()
            .ok()
            .and_then(|o| o.split_once("://"))
            .map(|(_, a)| a);
        if same != Some(host) {
            return Err(refuse(StatusCode::FORBIDDEN, "origin not allowed"));
        }
    }
    if !is_static(req.method(), req.uri().path()) && !token_ok(cfg, req) {
        return Err(refuse(
            StatusCode::UNAUTHORIZED,
            "a valid token is required",
        ));
    }
    json_ok(req)
}

/// A write must say it is JSON: that forces a CORS preflight no page can pass.
fn json_ok(req: &Request) -> Result<(), ApiErr> {
    let writes = matches!(*req.method(), Method::POST | Method::PUT | Method::DELETE);
    let json = header_str(req.headers(), header::CONTENT_TYPE).is_some_and(|c| {
        (c.split(';').next().unwrap_or("").trim()).eq_ignore_ascii_case("application/json")
    });
    if writes && !json {
        return Err(refuse(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "send Content-Type: application/json",
        ));
    }
    Ok(())
}

async fn guard(State(st): State<AppState>, req: Request, next: Next) -> Response {
    match check(&st.cfg, &req) {
        Ok(()) => next.run(req).await,
        Err(e) => e.into_response(),
    }
}

// ---- handlers --------------------------------------------------------------------------------------------------

type Res = Result<Json<Value>, ApiErr>;

fn body<T: DeserializeOwned>(b: &Bytes) -> Result<T, ApiErr> {
    serde_json::from_slice(b).map_err(|e| refuse(StatusCode::BAD_REQUEST, &e.to_string()))
}

fn ok(v: Value) -> Res {
    Ok(Json(v))
}

const CSP: &str = "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; frame-ancestors 'none'; base-uri 'none'; form-action 'self'";

fn page(ct: &'static str, cache: &'static str, body: Vec<u8>) -> Response {
    let h = [
        (header::CONTENT_TYPE, ct),
        (header::CONTENT_SECURITY_POLICY, CSP),
        (header::CACHE_CONTROL, cache),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::REFERRER_POLICY, "no-referrer"),
    ];
    (h, body).into_response()
}

/// The file at `path` (relative to `dist`) in `table`, or 404. Hashed files under `assets/` never change.
fn serve(table: Table, path: &str) -> Response {
    match assets::get_in(table, path) {
        None => StatusCode::NOT_FOUND.into_response(),
        Some((bytes, ct)) => {
            let cache = if path.starts_with("assets/") {
                "max-age=31536000, immutable"
            } else {
                "no-cache"
            };
            page(ct, cache, bytes.to_vec())
        }
    }
}

const NOTICE: &str = "<!doctype html><title>ferrofire studio</title><p>ferrofire studio is running. This build has no editor (build it with <code>make web</code> first); use the JSON API under /api or the MCP server.</p>";

/// `GET /`: the editor, or a notice when none was embedded.
fn root_from(table: Table) -> Response {
    match serve(table, "index.html") {
        r if r.status() == StatusCode::OK => r,
        _ => page("text/html; charset=utf-8", "no-cache", NOTICE.into()),
    }
}

async fn root() -> Response {
    root_from(assets::ASSETS)
}

async fn asset(Path(file): Path<String>) -> Response {
    serve(assets::ASSETS, &format!("assets/{file}"))
}

/// Any other GET outside `/api` and `/mcp` is a client-side route: the editor page. A path under `/assets/` or
/// one that names a file (a dot in the last segment; diagram names have none) is a missing file, not a route.
fn spa_from(table: Table, method: &Method, path: &str) -> Response {
    let file =
        path.starts_with("/assets/") || path.rsplit('/').next().is_some_and(|s| s.contains('.'));
    if is_static(method, path) && !file {
        serve(table, "index.html")
    } else {
        StatusCode::NOT_FOUND.into_response()
    }
}

async fn spa(req: Request) -> Response {
    spa_from(assets::ASSETS, req.method(), req.uri().path())
}

async fn list(State(st): State<AppState>) -> Res {
    ok(json!(st.ws.lock().unwrap().list()))
}

#[derive(Deserialize)]
struct Create {
    name: String,
    diagram: Option<Diagram>,
}

async fn create(State(st): State<AppState>, b: Bytes) -> Res {
    let r: Create = body(&b)?;
    let rev = with_ws(&st, move |w| w.create(&r.name, r.diagram)).await??;
    ok(json!({ "rev": rev }))
}

async fn read(State(st): State<AppState>, Path(name): Path<String>) -> Res {
    let (diagram, rev) = st.ws.lock().unwrap().get(&name)?;
    ok(json!({ "ports": actions::ports(&diagram), "diagram": diagram, "rev": rev }))
}

#[derive(Deserialize)]
struct Put {
    diagram: Diagram,
    base_rev: Option<u64>,
}

async fn put(State(st): State<AppState>, Path(name): Path<String>, b: Bytes) -> Res {
    let r: Put = body(&b)?;
    let rev = with_ws(&st, move |w| w.replace(&name, r.base_rev, r.diagram)).await??;
    ok(json!({ "rev": rev }))
}

async fn remove(State(st): State<AppState>, Path(name): Path<String>) -> Res {
    with_ws(&st, move |w| w.delete(&name)).await??;
    ok(json!({}))
}

/// `{rev}`, plus `moved` when an arrange ran.
pub(super) fn edited(e: &Edited) -> Value {
    let mut v = json!({ "rev": e.rev });
    if let Some(m) = &e.moved {
        v["moved"] = json!(m);
    }
    v
}

/// An unknown layout is a request the layout cannot satisfy (422), not a malformed body.
pub(super) fn unknown_layout_in(ops: &[Value]) -> Option<String> {
    let arranges = ops.iter().filter(|o| o["op"] == "arrange");
    arranges
        .filter_map(|o| o["layout"].as_str())
        .find_map(layout::unknown_layout)
}

#[derive(Deserialize)]
struct Ops {
    ops: Vec<Op>,
    base_rev: Option<u64>,
}

async fn ops(State(st): State<AppState>, Path(name): Path<String>, b: Bytes) -> Res {
    let v: Value = body(&b)?;
    if let Some(m) = unknown_layout_in(v["ops"].as_array().map_or(&[], |a| a)) {
        return Err(refuse(StatusCode::UNPROCESSABLE_ENTITY, &m));
    }
    let r: Ops =
        serde_json::from_value(v).map_err(|e| refuse(StatusCode::BAD_REQUEST, &e.to_string()))?;
    let ws = st.ws.clone();
    let e = blocking(move || edit_shared(&ws, &name, r.base_rev, &r.ops)).await??;
    ok(edited(&e))
}

fn snapshot(st: &AppState, name: &str) -> Result<Diagram, ApiErr> {
    Ok(st.ws.lock().unwrap().get(name)?.0)
}

/// Run `f` on a blocking thread, outside the workspace lock.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, ApiErr> {
    let busy =
        |e: tokio::task::JoinError| refuse(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string());
    tokio::task::spawn_blocking(f).await.map_err(busy)
}

/// Run `f` on the workspace on a blocking thread: edits write the disk under its lock.
async fn with_ws<T: Send + 'static>(
    st: &AppState,
    f: impl FnOnce(&mut Workspace) -> T + Send + 'static,
) -> Result<T, ApiErr> {
    let ws = st.ws.clone();
    blocking(move || f(&mut ws.lock().unwrap())).await
}

async fn validate(State(st): State<AppState>, Path(name): Path<String>) -> Res {
    let d = snapshot(&st, &name)?;
    let dir = st.cfg.dir.clone();
    ok(json!({ "issues": blocking(move || actions::validate(&d, &dir)).await? }))
}

async fn tags(State(st): State<AppState>, Path(name): Path<String>) -> Res {
    let d = snapshot(&st, &name)?;
    let dir = st.cfg.dir.clone();
    match blocking(move || actions::tags(&d, &dir)).await? {
        Ok(tags) => ok(json!({ "tags": tags })),
        Err(i) => Err(ApiErr(
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({ "issues": [i] }),
        )),
    }
}

async fn simulate(State(st): State<AppState>, Path(name): Path<String>, b: Bytes) -> Res {
    let req: SimRequest = body(&b)?;
    let d = snapshot(&st, &name)?;
    let dir = st.cfg.dir.clone();
    match blocking(move || actions::simulate(&d, &dir, &req)).await? {
        Ok(trace) => ok(json!(trace)),
        Err(SimError::Load(issues)) => Err(ApiErr(
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({ "issues": issues }),
        )),
        Err(SimError::Bad(m)) => Err(refuse(StatusCode::BAD_REQUEST, &m)),
    }
}

async fn explain(
    State(st): State<AppState>,
    Path(name): Path<String>,
    Query(q): Query<HashMap<String, String>>,
) -> Res {
    let d = snapshot(&st, &name)?;
    let tag = q.get("tag").map_or("", String::as_str);
    let (dir, tag) = (st.cfg.dir.clone(), tag.to_string());
    let text = blocking(move || actions::explain(&d, &dir, &tag))
        .await?
        .map_err(|e| refuse(StatusCode::BAD_REQUEST, &e))?;
    ok(json!({ "text": text }))
}

impl From<RunError> for ApiErr {
    fn from(e: RunError) -> ApiErr {
        match e {
            RunError::NotRunning | RunError::Gone => refuse(StatusCode::NOT_FOUND, &e.to_string()),
            RunError::AlreadyRunning | RunError::TooMany => {
                refuse(StatusCode::CONFLICT, &e.to_string())
            }
            RunError::Load(i) => ApiErr(
                StatusCode::UNPROCESSABLE_ENTITY,
                json!({ "error": i.message, "issues": [i] }),
            ),
        }
    }
}

#[derive(Deserialize)]
struct RunStart {
    publish_ms: Option<u64>,
    /// Open and drive the diagram's hardware (the page asks for this only after the arm walk-through).
    #[serde(default)]
    hardware: bool,
}

async fn run_start(State(st): State<AppState>, Path(name): Path<String>, b: Bytes) -> Res {
    let r: RunStart = body(&b)?;
    let (d, rev) = st.ws.lock().unwrap().get(&name)?;
    let (runs, dir) = (st.runs.clone(), st.cfg.dir.clone());
    let (publish, hardware) = (publish_interval(r.publish_ms), r.hardware);
    let ws = st.ws.clone();
    let tags = blocking(move || {
        let alive = || ws.lock().unwrap().get(&name).is_ok();
        runs.start(&name, &d, rev, &dir, publish, hardware, alive)
    })
    .await??;
    ok(json!({ "tags": tags }))
}

#[derive(Deserialize)]
struct RunWrite {
    tag: String,
    value: Value,
}

#[derive(Deserialize)]
struct RunWrites {
    writes: Vec<RunWrite>,
}

async fn run_writes(State(st): State<AppState>, Path(name): Path<String>, b: Bytes) -> Res {
    let r: RunWrites = body(&b)?;
    let writes: Vec<_> = r.writes.into_iter().map(|w| (w.tag, w.value)).collect();
    ok(json!({ "refused": st.runs.write(&name, &writes)? }))
}

async fn run_stop(State(st): State<AppState>, Path(name): Path<String>) -> Res {
    let runs = st.runs.clone();
    blocking(move || runs.stop(&name, "stopped")).await??;
    ok(json!({}))
}

async fn run_disarm(State(st): State<AppState>, Path(name): Path<String>) -> Res {
    let runs = st.runs.clone();
    blocking(move || runs.disarm(&name)).await??;
    ok(json!({}))
}

/// Connect to the diagram's hardware and poll it once; nothing is written.
async fn hardware_check(State(st): State<AppState>, Path(name): Path<String>) -> Res {
    let d = snapshot(&st, &name)?;
    let dir = st.cfg.dir.clone();
    let devices = blocking(move || run::hardware_check(&d, &dir)).await??;
    ok(json!({ "devices": devices }))
}

async fn run_status(State(st): State<AppState>, Path(name): Path<String>) -> Res {
    let e: RunEvent = st.runs.status(&name).ok_or(RunError::NotRunning)?;
    ok(json!(e))
}

async fn run_list(State(st): State<AppState>) -> Res {
    ok(json!(st.runs.list()))
}

#[derive(Deserialize)]
struct BundleReq {
    arch: String,
}

fn arch(s: &str) -> Result<Arch, ApiErr> {
    match s {
        "x86_64" => Ok(Arch::X86_64),
        "aarch64" => Ok(Arch::Aarch64),
        _ => Err(refuse(StatusCode::BAD_REQUEST, "arch is x86_64 or aarch64")),
    }
}

async fn bundle(State(st): State<AppState>, Path(name): Path<String>, b: Bytes) -> Res {
    let arch = arch(&body::<BundleReq>(&b)?.arch)?;
    snapshot(&st, &name)?; // 400 for a bad name, 404 for a diagram we do not hold
    let (dir, bases) = (st.cfg.dir.clone(), st.cfg.bases.clone());
    let out = blocking(move || actions::bundle(&name, &dir, arch, &bases))
        .await?
        .map_err(|e| refuse(StatusCode::BAD_REQUEST, &e))?;
    let file = out.file_name().unwrap_or_default().to_string_lossy();
    ok(json!({ "path": format!("bundles/{file}"), "url": format!("/api/bundles/{file}") }))
}

#[derive(Deserialize)]
struct ImportReq {
    name: String,
    format: CaseFormat,
    text: String,
}

async fn import(State(st): State<AppState>, b: Bytes) -> Res {
    let r: ImportReq = body(&b)?;
    if !name_ok(&r.name) {
        return Err(WsError::BadName(r.name).into());
    }
    let (d, warnings) = blocking(move || actions::import(&r.text, r.format))
        .await?
        .map_err(|e| refuse(StatusCode::BAD_REQUEST, &e))?;
    let rev = with_ws(&st, move |w| w.create(&r.name, Some(d))).await??;
    ok(json!({ "rev": rev, "warnings": warnings }))
}

/// `<name>-<arch>`, the only file names `bundle` writes.
fn bundle_file(file: &str) -> bool {
    file.rsplit_once('-')
        .is_some_and(|(n, a)| name_ok(n) && matches!(a, "x86_64" | "aarch64"))
}

async fn download(
    State(st): State<AppState>,
    Path(file): Path<String>,
) -> Result<Response, ApiErr> {
    if !bundle_file(&file) {
        return Err(refuse(StatusCode::BAD_REQUEST, "not a bundle file name"));
    }
    let bytes = tokio::fs::read(st.cfg.dir.join("bundles").join(&file))
        .await
        .map_err(|_| refuse(StatusCode::NOT_FOUND, "no such bundle"))?;
    Ok(([(header::CONTENT_TYPE, "application/octet-stream")], bytes).into_response())
}

fn run_event(r: Result<RunEvent, BroadcastStreamRecvError>) -> Result<sse::Event, Infallible> {
    let e = sse::Event::default();
    Ok(match r {
        Ok(ev) => e.event("run").json_data(&ev).unwrap_or_default(),
        Err(_) => e.event("resync").data(""),
    })
}

fn sse_event(r: Result<Event, BroadcastStreamRecvError>) -> Result<sse::Event, Infallible> {
    let e = sse::Event::default();
    Ok(match r {
        Ok(ev) => {
            let kind = match ev.kind {
                EventKind::Changed => "change",
                EventKind::Deleted => "deleted",
                EventKind::Error => "error",
            };
            e.event(kind).json_data(&ev).unwrap_or_default()
        }
        // the receiver fell behind: tell the client to reload everything
        Err(_) => e.event("resync").data(""),
    })
}

/// Disarms the armed runs when dropped.
struct Disarmer(Arc<Runs>);

impl Drop for Disarmer {
    fn drop(&mut self) {
        self.0.disarm_all();
    }
}

async fn events(
    State(st): State<AppState>,
) -> Sse<impl Stream<Item = Result<sse::Event, Infallible>>> {
    let rx = st.ws.lock().unwrap().subscribe();
    let runs = BroadcastStream::new(st.runs.subscribe()).map(run_event);
    let guard = Disarmer(st.runs.clone());
    let stream = BroadcastStream::new(rx).map(sse_event).merge(runs);
    // the page's live connection closing (a reload, a closed tab) disarms every armed run
    let stream = stream.map(move |e| {
        let _held = &guard;
        e
    });
    Sse::new(stream).keep_alive(KeepAlive::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: Table = &[("index.html", b"<div id=root>"), ("assets/a.js", b"x=1")];

    fn head(r: &Response, name: header::HeaderName) -> String {
        r.headers()[name].to_str().unwrap().to_string()
    }

    #[test]
    fn files_carry_type_csp_and_cache() {
        let r = serve(T, "assets/a.js");
        assert_eq!(r.status(), StatusCode::OK);
        assert_eq!(
            head(&r, header::CONTENT_TYPE),
            "text/javascript; charset=utf-8"
        );
        assert_eq!(head(&r, header::CONTENT_SECURITY_POLICY), CSP);
        for part in [
            "frame-ancestors 'none'",
            "base-uri 'none'",
            "form-action 'self'",
        ] {
            assert!(CSP.contains(part), "{part}");
        }
        assert_eq!(head(&r, header::X_CONTENT_TYPE_OPTIONS), "nosniff");
        assert_eq!(head(&r, header::REFERRER_POLICY), "no-referrer");
        assert_eq!(
            head(&r, header::CACHE_CONTROL),
            "max-age=31536000, immutable"
        );
        let r = serve(T, "index.html");
        assert_eq!(head(&r, header::CACHE_CONTROL), "no-cache");
        assert_eq!(serve(T, "assets/b.js").status(), StatusCode::NOT_FOUND);
        assert_eq!(serve(&[], "index.html").status(), StatusCode::NOT_FOUND);
    }

    #[test]
    fn root_is_the_index_or_the_notice() {
        let r = root_from(T);
        assert_eq!(head(&r, header::CACHE_CONTROL), "no-cache");
        let r = root_from(&[]);
        assert_eq!(r.status(), StatusCode::OK);
        assert_eq!(head(&r, header::CONTENT_SECURITY_POLICY), CSP);
        assert_eq!(head(&r, header::CONTENT_TYPE), "text/html; charset=utf-8");
    }

    #[test]
    fn spa_serves_index_for_client_routes_only() {
        let g = Method::GET;
        assert_eq!(spa_from(T, &g, "/ieee9").status(), StatusCode::OK);
        assert_eq!(spa_from(&[], &g, "/ieee9").status(), StatusCode::NOT_FOUND);
        assert_eq!(spa_from(T, &g, "/api/x").status(), StatusCode::NOT_FOUND);
        assert_eq!(spa_from(T, &g, "/mcp/x").status(), StatusCode::NOT_FOUND);
        for p in [
            "/assets/x/y.js",
            "/assets/",
            "/assets/nope",
            "/x/favicon.ico",
            "/a.b",
        ] {
            assert_eq!(spa_from(T, &g, p).status(), StatusCode::NOT_FOUND, "{p}");
        }
        assert_eq!(spa_from(T, &g, "/a.b/c").status(), StatusCode::OK);
        assert_eq!(
            spa_from(T, &Method::POST, "/x").status(),
            StatusCode::NOT_FOUND
        );
    }

    #[test]
    fn token_compare_and_decode() {
        assert!(same("abc", "abc") && !same("abc", "abx") && !same("abc", "ab") && !same("", "a"));
        assert!(same("", ""));
        assert_eq!(percent_decode("a%20b%2Fc%25"), "a b/c%");
        assert_eq!(percent_decode("%zz%4"), "%zz%4");
        assert_eq!(percent_decode("a+b"), "a+b");
        assert_eq!(percent_decode("%41%"), "A%");
    }

    #[test]
    fn static_means_a_get_outside_api_and_mcp() {
        let g = Method::GET;
        for p in ["/", "/assets/a.js", "/apix", "/mcpx", "/ap", "/x/api"] {
            assert!(is_static(&g, p), "{p}");
        }
        for p in ["/api", "/api/", "/api/events", "/mcp", "/mcp/x"] {
            assert!(!is_static(&g, p), "{p}");
        }
        assert!(!is_static(&Method::POST, "/"));
    }
}
