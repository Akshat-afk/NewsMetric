//! The website: the pages, which are part of the program, and the questions they ask.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::{ConnectInfo, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::response::Response;
use flate2::{Compression, read::GzEncoder};
use include_dir::{Dir, File, include_dir};

use crate::api::{Answer, Api, MAX_BODY, refuse};
use crate::digest::short_hash;
use crate::embed::Failure;
use crate::log;
use crate::pipeline::Pipeline;
use crate::settings::Settings;
use crate::store::Store;

static PAGES: Dir = include_dir!("$CARGO_MANIFEST_DIR/../newsmetric/static");
const SECURITY: &str = "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; font-src 'self'; connect-src 'self'; img-src 'self' data:; \
                        manifest-src 'self'; worker-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";
/// The phone app carries its own copy of the page, so its requests come from these addresses instead of from the site.
const PHONE_APP: [&str; 3] = ["capacitor://localhost", "https://localhost", "http://localhost"];

struct Page {
    kind: &'static str,
    content: Answer,
}

fn kind_of(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "webmanifest" => "application/manifest+json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/vnd.microsoft.icon",
        "woff2" => "font/woff2",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn pack(content: &[u8]) -> Option<Arc<Vec<u8>>> {
    let mut packed = vec![];
    std::io::Read::read_to_end(&mut GzEncoder::new(content, Compression::new(6)), &mut packed).ok()?;
    Some(Arc::new(packed))
}

/// Every file by its address, compressed once.
static FILES: LazyLock<HashMap<String, Page>> = LazyLock::new(|| {
    fn all<'a>(folder: &'a Dir, out: &mut Vec<&'a File<'a>>) {
        out.extend(folder.files());
        folder.dirs().for_each(|d| all(d, out));
    }
    let mut files = vec![];
    all(&PAGES, &mut files);
    files.into_iter().filter_map(|f| {
        let (path, content) = (f.path().to_str()?.replace('\\', "/"), f.contents());
        let kind = kind_of(&path);
        let small = kind.starts_with("image/png") || kind.starts_with("font/") || content.len() < 1000;
        let tag = short_hash(&content.iter().map(|b| *b as char).collect::<String>());
        let content = Answer { status: 200, body: Arc::new(content.to_vec()), packed: if small { None } else { pack(content) }, tag: Some(format!("\"{tag}\"")) };
        Some((format!("/static/{path}"), Page { kind, content }))
    }).collect()
});

pub struct Site {
    pub api: Api,
    /// Machines in front of the site whose word on the reader's address counts
    pub trusted: Vec<String>,
}

impl Site {
    /// The reader's address. Behind a proxy the connection is the proxy's own, and the header says for whom.
    fn reader(&self, connection: IpAddr, headers: &HeaderMap) -> String {
        let trusts = |address: &str| self.trusted.iter().any(|t| t == "*" || t == address);
        let mut address = connection.to_canonical().to_string();
        let named: Vec<&str> = headers.get_all("x-forwarded-for").iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(',')).map(str::trim).collect();
        for next in named.into_iter().rev() {
            if !trusts(&address) {
                break;
            }
            address = next.into();
        }
        address
    }
}

async fn serve_one(State(site): State<Arc<Site>>, ConnectInfo(from): ConnectInfo<SocketAddr>, request: Request) -> Response {
    let (head, body) = request.into_parts();
    let text = |name: header::HeaderName| head.headers.get(name).and_then(|v| v.to_str().ok()).unwrap_or("");
    let path = head.uri.path().to_string();
    let origin = PHONE_APP.iter().find(|o| **o == text(header::ORIGIN));
    let mut kind = "application/json";
    let answer = match (&head.method, FILES.get(match path.as_str() { "/" => "/static/index.html", "/sw.js" => "/static/sw.js", other => other })) {
        (&Method::GET | &Method::HEAD, Some(page)) => { kind = page.kind; page.content.clone() }
        (&Method::OPTIONS, _) => Answer { status: if origin.is_some() { 204 } else { 400 }, ..Answer::default() },
        (&Method::GET | &Method::HEAD | &Method::POST, _) => {
            let size = text(header::CONTENT_LENGTH).parse::<usize>();
            let body = match head.method {
                Method::POST if !size.is_ok_and(|s| s <= MAX_BODY) => Err(refuse(413, "Body missing or too large.")),
                Method::POST => tokio::time::timeout(Duration::from_secs(20), to_bytes(body, MAX_BODY)).await.ok().and_then(Result::ok).map(Some).ok_or_else(|| refuse(413, "Body missing or too large.")),
                _ => Ok(None),
            };
            match body {
                Err(answer) => answer,
                Ok(body) => {
                    let reader = site.reader(from.ip(), &head.headers);
                    // The database is read on a thread of its own, so that it never holds up other readers
                    tokio::task::spawn_blocking(move || site.api.answer(&path, body.as_deref(), &reader)).await.unwrap_or_else(|_| refuse(500, "Something went wrong."))
                }
            }
        }
        _ => refuse(405, "Method Not Allowed"),
    };
    let known = answer.tag.as_deref().is_some_and(|tag| text(header::IF_NONE_MATCH).split(',').any(|t| t.trim().trim_start_matches("W/") == tag));
    let packed = if text(header::ACCEPT_ENCODING).contains("gzip") { answer.packed.clone().or_else(|| if answer.packed.is_none() && kind == "application/json" && answer.body.len() >= 1000 { pack(&answer.body) } else { None }) } else { None };
    let fixed = head.uri.path().starts_with("/static/fonts/") && answer.status == 200;
    let mut response = Response::builder().status(if known { StatusCode::NOT_MODIFIED } else { StatusCode::from_u16(answer.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR) });
    let headers = response.headers_mut().expect("a new answer has headers");
    let mut set = |name: header::HeaderName, value: &str| { if let Ok(value) = HeaderValue::from_str(value) { headers.append(name, value); } };
    set(header::CONTENT_SECURITY_POLICY, SECURITY);
    set(header::X_CONTENT_TYPE_OPTIONS, "nosniff");
    set(header::REFERRER_POLICY, "no-referrer");
    // The scripts import each other, so an old one next to a new one would break the page: always ask if it changed.
    set(header::CACHE_CONTROL, if fixed { "public, max-age=31536000, immutable" } else { "no-cache" });
    set(header::VARY, "Accept-Encoding, Origin");
    if let Some(tag) = &answer.tag {
        set(header::ETAG, tag);
    }
    if let Some(origin) = origin {
        set(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin);
        if head.method == Method::OPTIONS {
            set(header::ACCESS_CONTROL_ALLOW_METHODS, "GET, POST");
            set(header::ACCESS_CONTROL_ALLOW_HEADERS, "Content-Type");
            set(header::ACCESS_CONTROL_MAX_AGE, "600");
        }
    }
    if known || answer.status == 204 {
        return response.body(Body::empty()).expect("the headers are valid");
    }
    set(header::CONTENT_TYPE, kind);
    if packed.is_some() {
        set(header::CONTENT_ENCODING, "gzip");
    }
    response.body(Body::from(packed.map_or_else(|| answer.body.to_vec(), |p| p.to_vec()))).expect("the headers are valid")
}

pub fn router(site: Site) -> Router {
    Router::new().fallback(serve_one).with_state(Arc::new(site))
}

/// Runs the website until it is stopped. `minutes` of 0 turns the refresh in the background off: run `newsmetric refresh` from cron instead.
pub fn serve(db: PathBuf, host: &str, port: u16, minutes: f64) -> Result<(), Failure> {
    let trusted = std::env::var("FORWARDED_ALLOW_IPS").unwrap_or_else(|_| "127.0.0.1".into()).split(',').map(|a| a.trim().to_string()).collect();
    let site = Site { api: Api::open(&db)?, trusted };
    let (host, app) = (host.to_string(), router(site));
    tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build()?.block_on(async move {
        let listener = tokio::net::TcpListener::bind((host.as_str(), port)).await.map_err(|e| format!("{host}:{port} cannot be used: {e}"))?;
        log(format!("NewsMetric runs at http://{}", listener.local_addr()?));
        if minutes > 0.0 {
            std::thread::Builder::new().name("refresh".into()).spawn(move || keep_fresh(&db, minutes))?;
        }
        let stop = async {
            #[cfg(unix)]
            if let Ok(mut ended) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
                tokio::select! { _ = ended.recv() => {}, _ = tokio::signal::ctrl_c() => {} }
                return;
            }
            tokio::signal::ctrl_c().await.ok();
        };
        // Waiting for open connections to end could take forever
        tokio::select! { result = axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()) => result?, _ = stop => {} }
        Ok(())
    })
}

fn keep_fresh(db: &std::path::Path, minutes: f64) {
    let mut pipeline = Pipeline::new(Settings::from_env());
    loop {
        let work = std::panic::AssertUnwindSafe(|| Store::open(db).and_then(|mut store| pipeline.refresh(&mut store)));
        match std::panic::catch_unwind(work) { // the site keeps serving the last digest
            Ok(Ok(_)) => {}
            Ok(Err(error)) => log(format!("Refresh failed: {error}")),
            Err(_) => log("Refresh failed"),
        }
        std::thread::sleep(Duration::from_secs_f64(minutes * 60.0));
    }
}
