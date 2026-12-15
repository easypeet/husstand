//! Husk: felles gjøremål og kalender, som Home Assistant-app.
//!
//! Tilgang:
//! * Kall fra Ingress (Supervisor, 172.30.32.2) identifiseres med X-Remote-User-*.
//! * Alle andre kall må ha API-token. Integrasjonen oppgir da hvem som handler med X-Husk-User.

mod db;
mod parse;
mod recur;

use axum::{
    body::Body,
    extract::{ConnectInfo, DefaultBodyLimit, FromRequestParts, Path, Query, State},
    http::{header, request::Parts, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, patch, post},
    Json, Router,
};
use db::{now, Db, Error, ListIn, TaskIn, Who};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr},
    sync::{Arc, Mutex, MutexGuard},
};

struct Ctx {
    db: Mutex<Db>,
    token: String,
    /// Lokal utvikling: behandler alle som denne brukeren.
    dev_user: Option<String>,
}
type App = Arc<Ctx>;

impl Ctx {
    fn db(&self) -> MutexGuard<'_, Db> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }
}

const INGRESS: IpAddr = IpAddr::V4(Ipv4Addr::new(172, 30, 32, 2));

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let (code, msg) = match self {
            Error::Bad(m) => (StatusCode::BAD_REQUEST, m),
            Error::NotFound(m) => (StatusCode::NOT_FOUND, m.into()),
            Error::Forbidden => (StatusCode::FORBIDDEN, "Ingen tilgang".into()),
            Error::Db(e) => {
                eprintln!("databasefeil: {e}");
                (StatusCode::INTERNAL_SERVER_ERROR, "Noe gikk galt i databasen".into())
            }
        };
        (code, Json(json!({ "error": msg }))).into_response()
    }
}

fn text(h: &HeaderMap, k: &str) -> Option<String> {
    h.get(k).map(|v| String::from_utf8_lossy(v.as_bytes()).trim().to_string()).filter(|s| !s.is_empty())
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            if let Some(v) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |x, (p, q)| x | (p ^ q)) == 0
}

/// Hvem som spør. Avviser kall uten gyldig identitet.
struct Auth(Who);

impl FromRequestParts<App> for Auth {
    type Rejection = Response;
    async fn from_request_parts(p: &mut Parts, s: &App) -> Result<Self, Response> {
        let ip = p.extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip().to_canonical());
        let h = &p.headers;
        let deny = |m: &str| (StatusCode::UNAUTHORIZED, Json(json!({ "error": m }))).into_response();
        let (id, name) = if let Some(u) = &s.dev_user {
            (Some(u.clone()), u.clone())
        } else if ip == Some(INGRESS) {
            let Some(id) = text(h, "x-remote-user-id") else { return Err(deny("Mangler bruker fra Home Assistant")) };
            let name = text(h, "x-remote-user-display-name").or_else(|| text(h, "x-remote-user-name"));
            (Some(id), name.unwrap_or_default())
        } else {
            let t = text(h, "authorization").unwrap_or_default();
            if !same(t.strip_prefix("Bearer ").unwrap_or(""), &s.token) {
                return Err(deny("Ugyldig token"));
            }
            (text(h, "x-husk-user"), percent_decode(&text(h, "x-husk-user-name").unwrap_or_default()))
        };
        let user = match id {
            Some(id) => Some(s.db().user(&id, &name).map_err(|e| e.into_response())?),
            None => None,
        };
        Ok(Auth(Who { user }))
    }
}

type Out = Result<Json<Value>, Error>;
fn ok<T: serde::Serialize>(v: T) -> Out {
    Ok(Json(serde_json::to_value(v).map_err(|e| Error::Bad(e.to_string()))?))
}

async fn state(State(s): State<App>, Auth(w): Auth) -> Out {
    let mut d = s.db();
    let mut v = d.state(&w, now())?;
    v["users"] = json!(d.users()?);
    v["me"] = json!(w.user);
    Ok(Json(v))
}
async fn rev(State(s): State<App>, _a: Auth) -> Out {
    ok(json!({ "rev": s.db().rev }))
}

#[derive(Deserialize)]
struct HistoryQ {
    limit: Option<i64>,
}
async fn history(State(s): State<App>, Auth(w): Auth, Query(q): Query<HistoryQ>) -> Out {
    ok(s.db().history(&w, q.limit.unwrap_or(100))?)
}
async fn year(State(s): State<App>, Auth(w): Auth) -> Out {
    ok(s.db().year(&w, now())?)
}

#[derive(Deserialize)]
struct CalQ {
    from: String,
    to: String,
}
async fn calendar(State(s): State<App>, Auth(w): Auth, Query(q): Query<CalQ>) -> Out {
    let d = |x: &str| x.parse().map_err(|_| Error::Bad("Ugyldig dato".into()));
    let mut db = s.db();
    db.roll_events(now())?;
    ok(db.calendar(&w, d(&q.from)?, d(&q.to)?, now())?)
}

async fn list_new(State(s): State<App>, Auth(w): Auth, Json(i): Json<ListIn>) -> Out {
    ok(s.db().save_list(&w, None, i)?)
}
async fn list_edit(State(s): State<App>, Auth(w): Auth, Path(id): Path<i64>, Json(i): Json<ListIn>) -> Out {
    ok(s.db().save_list(&w, Some(id), i)?)
}
async fn list_del(State(s): State<App>, Auth(w): Auth, Path(id): Path<i64>) -> Out {
    s.db().delete_list(&w, id)?;
    ok(json!({}))
}

async fn task_new(State(s): State<App>, Auth(w): Auth, Json(i): Json<TaskIn>) -> Out {
    ok(s.db().save_task(&w, None, i, now())?)
}
async fn task_get(State(s): State<App>, Auth(w): Auth, Path(id): Path<i64>) -> Out {
    ok(s.db().task(&w, id, now())?)
}
async fn task_edit(State(s): State<App>, Auth(w): Auth, Path(id): Path<i64>, Json(i): Json<TaskIn>) -> Out {
    ok(s.db().save_task(&w, Some(id), i, now())?)
}
async fn task_del(State(s): State<App>, Auth(w): Auth, Path(id): Path<i64>) -> Out {
    s.db().delete_task(&w, id)?;
    ok(json!({}))
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct DoneIn {
    /// Fristen klienten så da brukeren trykket.
    due: Option<String>,
    /// Hvem som faktisk gjorde det (bruker-id), for felles skjermer.
    by: Option<i64>,
}
async fn act(State(s): State<App>, Auth(w): Auth, Path((id, what)): Path<(i64, String)>, body: Option<Json<DoneIn>>) -> Out {
    let b = body.map(|b| b.0).unwrap_or_default();
    let mut d = s.db();
    if what == "undo" {
        return ok(d.undo(&w, id, now())?);
    }
    if what != "done" && what != "skip" {
        return Err(Error::NotFound("Ukjent handling"));
    }
    let mut actor = w.clone();
    if let Some(by) = b.by {
        if !d.users()?.iter().any(|u| u["id"] == by) {
            return Err(Error::Bad("Ukjent person".into()));
        }
        // Kontrollér tilgangen som den som spør, men før på den som gjorde det.
        let t = d.task(&w, id, now())?;
        if !t.shared && w.user != Some(by) {
            return Err(Error::Forbidden);
        }
        actor.user = Some(by);
    }
    ok(d.complete(&actor, id, &what, b.due.as_deref(), now())?)
}

#[derive(Deserialize)]
struct QuickIn {
    text: String,
    list_id: Option<i64>,
    #[serde(default)]
    dry: bool,
}
async fn quick(State(s): State<App>, Auth(w): Auth, Json(i): Json<QuickIn>) -> Out {
    ok(s.db().quick(&w, &i.text, i.list_id, i.dry, now())?)
}
async fn voice_done(State(s): State<App>, Auth(w): Auth, Json(i): Json<QuickIn>) -> Out {
    ok(s.db().done_by_text(&w, &i.text, now())?)
}
#[derive(Deserialize)]
struct AgendaQ {
    period: Option<String>,
}
async fn agenda(State(s): State<App>, Auth(w): Auth, Query(q): Query<AgendaQ>) -> Out {
    let mut d = s.db();
    d.roll_events(now())?;
    ok(d.agenda(&w, q.period.as_deref().unwrap_or("idag"), now())?)
}

// ---- Nettsiden ----

const INDEX: &str = include_str!("../dist/index.html");
const JS: &[u8] = include_bytes!("../dist/app.js");
const CSS: &[u8] = include_bytes!("../dist/app.css");
const ICON: &[u8] = include_bytes!("../icon.png");

fn file(ctype: &'static str, cache: &'static str, b: impl Into<Body>) -> Response {
    (
        [
            (header::CONTENT_TYPE, ctype),
            (header::CACHE_CONTROL, cache),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::REFERRER_POLICY, "same-origin"),
        ],
        b.into(),
    )
        .into_response()
}
/// Endrer seg når filene endrer seg, så nettleseren henter nye etter en oppdatering.
fn asset_hash() -> String {
    let h = JS.iter().chain(CSS).fold(0xcbf29ce484222325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x100000001b3));
    format!("{h:016x}")
}
async fn index(_a: Auth) -> Response {
    file("text/html; charset=utf-8", "no-store", INDEX.replace("{{v}}", &asset_hash()))
}

fn random_token() -> String {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).expect("mangler tilfeldighet fra systemet");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Minimal helsesjekk, så vi slipper curl i containeren.
fn health(port: u16) -> i32 {
    use std::io::{Read, Write};
    let go = || -> std::io::Result<bool> {
        let mut c = std::net::TcpStream::connect(("127.0.0.1", port))?;
        c.set_read_timeout(Some(std::time::Duration::from_secs(5)))?;
        c.write_all(b"GET /health HTTP/1.0\r\n\r\n")?;
        let mut s = String::new();
        c.read_to_string(&mut s)?;
        Ok(s.contains(" 200 "))
    };
    !go().unwrap_or(false) as i32
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let port: u16 = std::env::var("HUSK_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(8099);
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("health") {
        std::process::exit(health(port));
    }
    let path = std::env::var("HUSK_DB").unwrap_or("/data/husk.db".into());
    let db = Db::open(&path).unwrap_or_else(|e| {
        eprintln!("Kan ikke åpne databasen {path}: {e:?}");
        std::process::exit(1);
    });
    let token = match std::env::var("HUSK_TOKEN").ok().filter(|t| !t.is_empty()) {
        Some(t) => t,
        None => match db.setting("token").ok().flatten() {
            Some(t) => t,
            None => {
                let t = random_token();
                db.set_setting("token", &t).expect("kan ikke lagre token");
                t
            }
        },
    };
    // `husk token` brukes av oppstartsskriptet for å melde appen til Home Assistant.
    if args.get(1).map(String::as_str) == Some("token") {
        println!("{token}");
        return;
    }
    let ctx: App = Arc::new(Ctx { db: Mutex::new(db), token, dev_user: std::env::var("HUSK_DEV_USER").ok() });

    let app = Router::new()
        .route("/", get(index))
        .route("/app.js", get(|| async { file("text/javascript; charset=utf-8", "max-age=31536000, immutable", JS) }))
        .route("/app.css", get(|| async { file("text/css; charset=utf-8", "max-age=31536000, immutable", CSS) }))
        .route("/icon.png", get(|| async { file("image/png", "max-age=86400", ICON) }))
        .route("/health", get(|| async { "ok" }))
        .route("/api/state", get(state))
        .route("/api/rev", get(rev))
        .route("/api/history", get(history))
        .route("/api/year", get(year))
        .route("/api/calendar", get(calendar))
        .route("/api/lists", post(list_new))
        .route("/api/lists/{id}", patch(list_edit).delete(list_del))
        .route("/api/tasks", post(task_new))
        .route("/api/tasks/{id}", get(task_get).patch(task_edit).delete(task_del))
        .route("/api/tasks/{id}/{what}", post(act))
        .route("/api/quick", post(quick))
        .route("/api/voice/done", post(voice_done))
        .route("/api/voice/agenda", get(agenda))
        .layer(DefaultBodyLimit::max(64 * 1024))
        .with_state(ctx);

    let l = tokio::net::TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)).await.expect("porten er opptatt");
    println!("Husk lytter på port {port}");
    let stop = async {
        let mut t = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).unwrap();
        tokio::select! { _ = t.recv() => {}, _ = tokio::signal::ctrl_c() => {} }
    };
    axum::serve(l, app.into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(stop)
        .await
        .unwrap();
}
