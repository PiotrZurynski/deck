#![windows_subsystem = "windows"] // no console window: status lives in the small window / tray icon

#[macro_use]
mod i18n; // must stay first: defines the tr!/trf! macros used by the modules below
mod cpusensor;
mod gui;
mod settings;
mod sprites;
mod status;
mod sys;
mod vcam;
mod winnotif;

use axum::{
    Json, Router,
    extract::{ConnectInfo, Path, Request, State, ws::{Message, WebSocket, WebSocketUpgrade}},
    http::{HeaderMap, Method, StatusCode, header},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response, Sse, sse::Event, sse::KeepAlive},
    routing::{get, post},
};
use futures_util::{StreamExt, stream};
use serde::{Deserialize, Serialize};
use status::{CAM_CONNECTING, CAM_LIVE, CAM_OFF, ST, data_path, say, write_atomic};
use std::{
    collections::{HashMap, VecDeque},
    convert::Infallible,
    net::{IpAddr, SocketAddr},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    time::{Duration, Instant, SystemTime},
};
use tokio::sync::{broadcast, watch};
use tokio_stream::wrappers::{BroadcastStream, WatchStream};

const CONFIG_FILE: &str = "config.toml";
const TOKENS_FILE: &str = "tokens.json";
/// Token nieużywany tak długo wygasa (telefon trzeba sparować od nowa).
const TOKEN_TTL: u64 = 180 * 86400;
/// Zapis "ostatnio widziany" najwyżej raz na godzinę (bez zapisu na dysk przy każdym żądaniu).
const SEEN_EVERY: u64 = 3600;
/// Globalny limit błędnych kodów: tyle w oknie 10 minut -> parowanie wyłączone na 10 minut.
const PAIR_FAILS_MAX: usize = 20;
const PAIR_WINDOW: Duration = Duration::from_secs(600);

#[derive(Deserialize, Serialize, Clone)]
struct Config {
    /// Interface to listen on. Best: your PC's LAN IP. "0.0.0.0" = all interfaces.
    bind: String,
    port: u16,
    /// Devices (client IPs) that may talk to the server (loopback is always allowed).
    /// New devices are added here automatically after you confirm them on the PC.
    allowed_ips: Vec<String>,
    /// Extra names/IPs put in the self-signed certificate (delete cert.pem/key.pem to regenerate).
    cert_hosts: Vec<String>,
    /// Apps the volume buttons can target (process names, e.g. "Spotify", "Firefox"), besides the whole system.
    #[serde(default = "default_volume_apps")]
    volume_apps: Vec<String>,
}

fn default_volume_apps() -> Vec<String> {
    vec!["Spotify".into(), "Firefox".into()]
}

impl Default for Config {
    fn default() -> Self {
        Config {
            bind: "0.0.0.0".into(),
            port: 8443,
            allowed_ips: vec![],
            cert_hosts: vec![],
            volume_apps: default_volume_apps(),
        }
    }
}

struct CfgCache {
    cfg: Config,
    mtime: Option<SystemTime>,
    checked: Instant,
}

#[derive(Serialize, Clone, Default, PartialEq)]
struct Snapshot {
    now: sys::Now,
    stats: sys::Stats,
    apps: Vec<sys::AppVol>,
    /// Default microphone mute state (None if there is no microphone).
    mic: Option<bool>,
    // Ustawień tu nie ma: telefon dostaje je osobnym eventem SSE `settings` (na starcie strumienia i po każdej zmianie),
    // więc migawka co 2 s jest ~3× mniejsza i telefon nie przelicza przy niej układu.
}

struct Pairing {
    code: String,
    /// Błędne próby dla bieżącego kodu (po 5 nowy kod).
    fails: u32,
    /// Czasy błędnych prób ze wszystkich urządzeń (globalny limit).
    recent: VecDeque<Instant>,
    /// Parowanie wyłączone do tej chwili (za dużo błędnych kodów).
    locked: Option<Instant>,
    /// Parowanie otwarte przyciskiem „Dodaj telefon” do tej chwili (None = zamknięte: kod nie działa).
    open_until: Option<Instant>,
}

impl Pairing {
    fn new() -> Pairing {
        Pairing { code: new_code(), fails: 0, recent: VecDeque::new(), locked: None, open_until: None }
    }

    fn is_open(&self, now: Instant) -> bool {
        self.open_until.is_some_and(|u| now < u)
    }

    fn close(&mut self) {
        self.open_until = None;
        self.code = new_code(); // stary kod (np. widoczny w udostępnianym ekranie) przestaje działać
        self.fails = 0;
        ST.pair_until.store(0, Ordering::Relaxed);
    }
}

/// Jak długo parowanie jest otwarte po kliknięciu „Dodaj telefon”.
const PAIR_OPEN_SECS: u64 = 120;

/// Okno: „Dodaj telefon” otwiera parowanie na 2 minuty z nowym kodem (kod QR i kod do wpisania).
pub fn open_pairing() {
    let Some(app) = APP.get() else { return };
    let mut p = app.pairing.lock().unwrap();
    p.code = new_code();
    p.fails = 0;
    p.open_until = Some(Instant::now() + Duration::from_secs(PAIR_OPEN_SECS));
    ST.pair_until.store(status::now_secs() + PAIR_OPEN_SECS, Ordering::Relaxed);
    say("Pairing open for 2 minutes (“Add phone” button)");
}

/// Okno: „Anuluj” zamyka parowanie od razu.
pub fn close_pairing() {
    if let Some(app) = APP.get() {
        app.pairing.lock().unwrap().close();
    }
}

/// Per-IP pairing abuse control: wrong codes and devices rejected on the PC.
#[derive(Default)]
struct Block {
    fails: u32,
    until: Option<Instant>,
}

/// Sparowane urządzenie: w pliku jest tylko skrót SHA-256 tokenu, nie sam token.
#[derive(Serialize, Deserialize, Clone)]
struct TokenRec {
    hash: String,
    /// IP urządzenia ("" = token z dawnej wersji; przypisywany przy pierwszym użyciu).
    ip: String,
    created: u64,
    last_seen: u64,
}

#[derive(Clone)]
struct App {
    cfg: Arc<Mutex<CfgCache>>,
    tokens: Arc<Mutex<Vec<TokenRec>>>,
    pairing: Arc<Mutex<Pairing>>,
    clients: Arc<AtomicUsize>,
    snap: watch::Sender<Snapshot>,
    notif: broadcast::Sender<String>,
    /// A "is this your device?" question is open on the PC.
    asking: Arc<AtomicBool>,
    blocked: Arc<Mutex<HashMap<IpAddr, Block>>>,
}

fn mtime() -> Option<SystemTime> {
    std::fs::metadata(data_path(CONFIG_FILE)).and_then(|m| m.modified()).ok()
}

fn load_config() -> Option<Config> {
    toml::from_str(&std::fs::read_to_string(data_path(CONFIG_FILE)).ok()?).ok()
}

/// Serwer (do zakładki "Urządzenia" w oknie: usuwanie urządzeń).
static APP: std::sync::OnceLock<App> = std::sync::OnceLock::new();

/// Usuwa urządzenie z allowed_ips (wołane z okna).
pub fn remove_device(ip: &str) {
    if let (Some(app), Ok(ip)) = (APP.get(), ip.trim().parse::<IpAddr>()) {
        app.remove_allowed(ip.to_canonical());
    }
}

fn publish_devices(cfg: &Config) {
    *ST.devices.lock().unwrap() = cfg.allowed_ips.clone();
}

fn parse_ip(s: &str) -> Option<IpAddr> {
    s.trim().parse::<IpAddr>().ok().map(|i| i.to_canonical())
}

fn ip_listed(cfg: &Config, ip: IpAddr) -> bool {
    cfg.allowed_ips.iter().any(|a| parse_ip(a) == Some(ip))
}

/// Porównanie w stałym czasie (czas odpowiedzi nie zdradza, ile znaków się zgadza).
fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn sha256_hex(s: &str) -> String {
    ring::digest::digest(&ring::digest::SHA256, s.as_bytes()).as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

fn save_tokens(t: &[TokenRec]) {
    if let Ok(s) = serde_json::to_string(t) {
        let _ = write_atomic(&data_path(TOKENS_FILE), s.as_bytes());
    }
    ST.paired.store(t.len(), Ordering::Relaxed);
}

/// tokens.json: lista rekordów; stary format (lista surowych tokenów) jest zamieniany na skróty.
fn load_tokens() -> Vec<TokenRec> {
    let Ok(text) = std::fs::read_to_string(data_path(TOKENS_FILE)) else { return Vec::new() };
    let now = status::now_secs();
    let mut list: Vec<TokenRec> = match serde_json::from_str::<Vec<TokenRec>>(&text) {
        Ok(l) => l,
        Err(_) => match serde_json::from_str::<Vec<String>>(&text) {
            Ok(raw) => {
                let l: Vec<TokenRec> = raw.iter().map(|t| TokenRec { hash: sha256_hex(t), ip: String::new(), created: now, last_seen: now }).collect();
                save_tokens(&l);
                say(&format!("tokens.json: {} tokens converted to SHA-256 hashes", l.len()));
                l
            }
            Err(_) => Vec::new(),
        },
    };
    let before = list.len();
    list.retain(|r| r.last_seen + TOKEN_TTL > now);
    if list.len() != before {
        save_tokens(&list);
        say(&format!("tokens.json: removed {} unused for 180 days", before - list.len()));
    }
    ST.paired.store(list.len(), Ordering::Relaxed);
    list
}

impl App {
    /// Current config; re-read from disk when the file changed (checked at most once a second).
    fn config(&self) -> Config {
        let mut c = self.cfg.lock().unwrap();
        if c.checked.elapsed() > Duration::from_secs(1) {
            c.checked = Instant::now();
            let m = mtime();
            if m != c.mtime {
                if let Some(new) = load_config() {
                    say("config.toml reloaded");
                    publish_devices(&new);
                    c.cfg = new;
                }
                c.mtime = m;
            }
        }
        c.cfg.clone()
    }

    /// Writes the config back to disk (keeps the in-memory copy in sync so it is not "reloaded" right after).
    /// Nothing is written if serialization fails (never an empty config).
    fn save_config(c: &mut CfgCache) {
        if let Ok(t) = toml::to_string_pretty(&c.cfg) {
            let _ = write_atomic(&data_path(CONFIG_FILE), t.as_bytes());
        }
        c.mtime = mtime();
        publish_devices(&c.cfg);
    }

    fn add_allowed(&self, ip: IpAddr) {
        let mut c = self.cfg.lock().unwrap();
        if !ip_listed(&c.cfg, ip) {
            c.cfg.allowed_ips.push(ip.to_string());
            Self::save_config(&mut c);
            say(&format!("Added device {ip} to allowed_ips (approved on the computer)"));
        }
    }

    /// Usuwa urządzenie i jego tokeny (telefon musi sparować się od nowa).
    fn remove_allowed(&self, ip: IpAddr) {
        {
            let mut c = self.cfg.lock().unwrap();
            let before = c.cfg.allowed_ips.len();
            c.cfg.allowed_ips.retain(|a| parse_ip(a) != Some(ip));
            if c.cfg.allowed_ips.len() != before {
                Self::save_config(&mut c);
                say(&format!("Removed device {ip} from allowed_ips (Deck window)"));
            }
        }
        let mut t = self.tokens.lock().unwrap();
        let before = t.len();
        t.retain(|r| parse_ip(&r.ip) != Some(ip));
        if t.len() != before {
            save_tokens(&t);
        }
    }

    /// Sprawdza token z ciasteczka (skrót, stały czas porównania); odświeża "ostatnio widziany" i przypisuje IP starym tokenom.
    fn check_token(&self, token: &str, ip: IpAddr) -> bool {
        let h = sha256_hex(token);
        let now = status::now_secs();
        let mut t = self.tokens.lock().unwrap();
        let mut found = None;
        for (i, r) in t.iter().enumerate() {
            if ct_eq(r.hash.as_bytes(), h.as_bytes()) {
                found = Some(i);
            }
        }
        let Some(i) = found else { return false };
        if t[i].last_seen + TOKEN_TTL <= now {
            t.remove(i);
            save_tokens(&t);
            return false;
        }
        let mut dirty = false;
        if t[i].ip.is_empty() {
            t[i].ip = ip.to_string();
            dirty = true;
        }
        if now.saturating_sub(t[i].last_seen) >= SEEN_EVERY {
            t[i].last_seen = now;
            dirty = true;
        }
        if dirty {
            save_tokens(&t);
        }
        true
    }
}

fn rand_hex(bytes: usize) -> String {
    (0..bytes).map(|_| format!("{:02x}", rand::random::<u8>())).collect()
}

/// Nowy jednorazowy kod (widać go w oknie; celowo nie trafia do deck.log).
fn new_code() -> String {
    let code = format!("{:06}", rand::random::<u32>() % 1_000_000);
    *ST.code.lock().unwrap() = code.clone();
    code
}

/// Cookies are shared between ports of the same host, so a second instance (e.g. a test copy on another port)
/// needs its own cookie name, otherwise pairing it would overwrite the production pairing on the phone.
/// Port 8443 keeps the original name so existing pairings stay valid.
fn cookie_name(port: u16) -> String {
    if port == 8443 { "deck_token".into() } else { format!("deck_token_{port}") }
}

fn token_from(headers: &HeaderMap, port: u16) -> Option<String> {
    let cookies = headers.get(header::COOKIE)?.to_str().ok()?;
    let prefix = format!("{}=", cookie_name(port));
    cookies.split(';').filter_map(|p| p.trim().strip_prefix(prefix.as_str())).next().map(String::from)
}

/// Żądanie zmieniające stan (albo WebSocket) z cudzej strony: nagłówek Origin musi wskazywać ten serwer.
fn foreign_origin(req: &Request) -> bool {
    let h = req.headers();
    let changes = !matches!(*req.method(), Method::GET | Method::HEAD) || h.contains_key(header::UPGRADE);
    let Some(origin) = h.get(header::ORIGIN) else { return false };
    if !changes {
        return false;
    }
    let host = h.get(header::HOST).and_then(|v| v.to_str().ok()).or_else(|| req.uri().authority().map(|a| a.as_str()));
    let ok = match (origin.to_str(), host) {
        (Ok(o), Some(host)) => o.eq_ignore_ascii_case(&format!("https://{host}")),
        _ => false,
    };
    !ok
}

/// Gatekeeper: foreign Origin -> loopback-only /notify -> unknown devices only see the pairing page -> pairing token.
async fn guard(
    State(app): State<App>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    req: Request,
    next: Next,
) -> Response {
    if foreign_origin(&req) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let cfg = app.config();
    let ip = peer.ip().to_canonical();
    let known = ip.is_loopback() || ip_listed(&cfg, ip);
    let path = req.uri().path();
    if path == "/api/notify" {
        return if ip.is_loopback() { next.run(req).await } else { StatusCode::NOT_FOUND.into_response() };
    }
    let public = matches!(path, "/" | "/api/pair" | "/cert.crt" | "/manifest.webmanifest" | "/icon.png");
    if !known {
        // A device we do not know yet may only open the page and try to pair (the PC then asks the owner).
        if path == "/api/me" {
            return StatusCode::UNAUTHORIZED.into_response();
        }
        if !public {
            return StatusCode::NOT_FOUND.into_response();
        }
        static SEEN: std::sync::OnceLock<Mutex<std::collections::HashSet<IpAddr>>> = std::sync::OnceLock::new();
        if path == "/" {
            let mut seen = SEEN.get_or_init(Default::default).lock().unwrap();
            if seen.len() >= 256 {
                seen.clear(); // ograniczona pamięć: najwyżej ponowny wpis w logu
            }
            if seen.insert(ip) {
                say(&format!("Unknown device {ip} opened the pairing page (code and approval on the computer needed)"));
            }
        }
        return next.run(req).await;
    }
    if public {
        return next.run(req).await;
    }
    let ok = token_from(req.headers(), cfg.port).is_some_and(|t| app.check_token(&t, ip));
    if ok { next.run(req).await } else { StatusCode::UNAUTHORIZED.into_response() }
}

/// Short fingerprint of a page. Pages embed it and the server announces it on the event stream,
/// so a page that was loaded before an update notices it is stale and reloads itself.
fn fingerprint(s: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

static UI_VER: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| fingerprint(include_str!("ui.html")));
/// Strona z podstawioną wersją: składana raz, nie przy każdym żądaniu.
static UI_HTML: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| include_str!("ui.html").replace("__VER__", &UI_VER));

// no-cache + ETag (= odcisk strony): telefon za każdym razem pyta serwer, czy strona jest aktualna (nigdy nie
// pokaże starej z pamięci), ale gdy się nie zmieniła, dostaje 304 bez treści zamiast ~80 KB.
// Minimalne nagłówki bezpieczeństwa (strona używa skryptów i stylów w treści, więc bez ostrego CSP).
async fn index(headers: HeaderMap) -> Response {
    let etag = format!("\"{}\"", UI_VER.as_str());
    let fresh = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.split(',').any(|t| t.trim().trim_start_matches("W/") == etag));
    let head = [
        (header::CACHE_CONTROL, "no-cache".to_string()),
        (header::ETAG, etag),
        (header::CONTENT_SECURITY_POLICY, "frame-ancestors 'none'".to_string()),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_string()),
        (header::REFERRER_POLICY, "no-referrer".to_string()),
    ];
    if fresh {
        return (StatusCode::NOT_MODIFIED, head).into_response();
    }
    (head, Html(UI_HTML.as_str())).into_response()
}

/// Public certificate, so the iPhone can install and trust it (needed for standalone app mode + camera).
async fn cert_crt() -> Response {
    match std::fs::read(data_path(CA_FILE)) {
        Ok(b) => ([(header::CONTENT_TYPE, "application/x-x509-ca-cert")], b).into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Dekoder base64 (treść PEM certyfikatu); None przy złym znaku.
fn b64_decode(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s.bytes().filter(|c| !c.is_ascii_whitespace() && *c != b'=') {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32;
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

/// Certyfikat: (treść base64 z PEM, skrót SHA-256 DER jako hex).
/// (Telefon instaluje certyfikat główny Decka, nie certyfikat serwera.)
fn cert_b64_and_hash() -> Option<(String, String)> {
    let pem = std::fs::read_to_string(data_path(CA_FILE)).ok()?;
    let b64: String = pem.lines().filter(|l| !l.starts_with("-----")).map(str::trim).collect();
    let der = b64_decode(&b64)?;
    let hash = ring::digest::digest(&ring::digest::SHA256, &der).as_ref().iter().map(|b| format!("{b:02X}")).collect();
    Some((b64, hash))
}

/// Początek odcisku w formie, jaką pokazuje iPhone w szczegółach certyfikatu: "A7 3F 9C 12".
fn short_fp(hash: &str) -> String {
    hash.as_bytes().chunks(2).take(4).map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>().join(" ")
}

/// Strona startowa po zwykłym http:// (bez ostrzeżenia Safari): instalacja certyfikatu krok po kroku.
/// Sama sprawdza, czy telefon już ufa certyfikatowi, i wtedy przechodzi na https:// z kodem parowania.
fn setup_page() -> String {
    let fp = ST.cert_fp.lock().unwrap().clone();
    include_str!("setup.html").replace("__FP__", &fp).replace("__LANG__", i18n::code())
}

/// Odpowiedź na zwykłe HTTP na porcie TLS: strona startowa, profil iOS albo przekierowanie na https://.
fn plain_http_response(head: &str) -> Vec<u8> {
    let host = head
        .lines()
        .find_map(|l| l.strip_prefix("Host:").or_else(|| l.strip_prefix("host:")))
        .map(str::trim)
        .filter(|h| !h.is_empty() && h.chars().all(|c| c.is_ascii_alphanumeric() || ".:-[]".contains(c)))
        .unwrap_or("localhost");
    let mut parts = head.lines().next().unwrap_or("").split(' ');
    let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or("/"));
    let path = target.split('?').next().unwrap_or("/");
    let ok = |ctype: &str, body: Vec<u8>| {
        let mut r = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .into_bytes();
        if method != "HEAD" {
            r.extend(body);
        }
        r
    };
    match (method, path) {
        ("GET" | "HEAD", "/" | "/setup") => ok("text/html; charset=utf-8", setup_page().into_bytes()),
        // certyfikat główny Decka (jak /cert.crt po https): iOS instaluje go jako profil; zaufanie włącza się osobno
        ("GET" | "HEAD", "/cert.crt") => match std::fs::read(data_path(CA_FILE)) {
            Ok(c) => ok("application/x-x509-ca-cert", c),
            Err(_) => b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
        },
        _ => format!("HTTP/1.1 301 Moved Permanently\r\nLocation: https://{host}/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").into_bytes(),
    }
}

async fn manifest() -> Response {
    let m = r##"{"name":"Deck","short_name":"Deck","start_url":"/","display":"standalone","orientation":"landscape","background_color":"#07080c","theme_color":"#07080c","icons":[{"src":"/icon.png","sizes":"512x512","type":"image/png"}]}"##;
    ([(header::CONTENT_TYPE, "application/manifest+json")], m).into_response()
}

async fn icon() -> Response {
    // ikona jest wkompilowana: telefon może ją trzymać w pamięci przez dobę
    ([(header::CONTENT_TYPE, "image/png"), (header::CACHE_CONTROL, "max-age=86400")], include_bytes!("icon.png").as_slice()).into_response()
}

async fn me() -> StatusCode {
    StatusCode::NO_CONTENT
}

#[derive(Deserialize)]
struct PairReq {
    code: String,
}

enum Ask {
    Yes,
    No,
    Busy,
    Timeout,
}

/// Asks the owner on the PC whether the device is theirs (every new token, also from known IPs and loopback).
/// A "yes" is saved to allowed_ips straight away (even if the phone gave up waiting, it can simply try again).
async fn confirm_device(app: &App, ip: IpAddr) -> Ask {
    if app.asking.swap(true, Ordering::SeqCst) {
        return Ask::Busy;
    }
    let (tx, rx) = tokio::sync::oneshot::channel();
    let app2 = app.clone();
    std::thread::spawn(move || {
        let yes = gui::ask_device(&ip.to_string());
        if yes {
            app2.add_allowed(ip);
        }
        app2.asking.store(false, Ordering::SeqCst);
        let _ = tx.send(yes);
    });
    match tokio::time::timeout(Duration::from_secs(90), rx).await {
        Ok(Ok(true)) => Ask::Yes,
        Ok(Ok(false)) => Ask::No,
        _ => Ask::Timeout,
    }
}

/// Pairing answers: 204 ok (cookie set) · 403 wrong code · 423 pairing closed (no „Dodaj telefon”) · 429 too many tries / another question open ·
/// 451 refused on the PC · 408 nobody answered on the PC.
async fn pair(State(app): State<App>, ConnectInfo(peer): ConnectInfo<SocketAddr>, Json(req): Json<PairReq>) -> Response {
    let ip = peer.ip().to_canonical();
    let now = Instant::now();
    {
        let mut m = app.blocked.lock().unwrap();
        m.retain(|_, b| b.fails > 0 || b.until.is_some_and(|u| now < u)); // wygasłe blokady nie zostają w pamięci
        if m.get(&ip).and_then(|b| b.until).is_some_and(|u| now < u) {
            return StatusCode::TOO_MANY_REQUESTS.into_response();
        }
    }
    let code_ok = {
        let mut p = app.pairing.lock().unwrap();
        if p.locked.is_some_and(|u| now < u) {
            return StatusCode::TOO_MANY_REQUESTS.into_response();
        }
        if !p.is_open(now) {
            return StatusCode::LOCKED.into_response(); // 423: najpierw „Dodaj telefon” w oknie Decka
        }
        if ct_eq(req.code.trim().as_bytes(), p.code.as_bytes()) {
            true
        } else {
            p.fails += 1;
            if p.fails >= 5 {
                p.code = new_code();
                p.fails = 0;
            }
            // globalny limit (wiele urządzeń / adresów naraz)
            while p.recent.front().is_some_and(|t| now.duration_since(*t) > PAIR_WINDOW) {
                p.recent.pop_front();
            }
            p.recent.push_back(now);
            if p.recent.len() >= PAIR_FAILS_MAX {
                p.recent.clear();
                p.locked = Some(now + PAIR_WINDOW);
                p.code = new_code();
                p.fails = 0;
                say(&format!("Pairing paused for 10 minutes: {PAIR_FAILS_MAX} wrong codes in 10 minutes"));
            }
            false
        }
    };
    if !code_ok {
        let mut m = app.blocked.lock().unwrap();
        if m.len() > 1024 {
            m.retain(|_, b| b.until.is_some()); // dużo różnych adresów: zostają tylko aktywne blokady
        }
        let b = m.entry(ip).or_default();
        b.fails += 1;
        if b.fails >= 5 {
            b.fails = 0;
            b.until = Some(now + Duration::from_secs(600));
            say(&format!("Device {ip}: 5 wrong codes, blocked for 10 minutes"));
        }
        return StatusCode::FORBIDDEN.into_response();
    }
    // każdy nowy token wymaga zgody na komputerze (także znane IP i localhost)
    match confirm_device(&app, ip).await {
        Ask::Yes => {}
        Ask::No => {
            app.blocked.lock().unwrap().entry(ip).or_default().until = Some(Instant::now() + Duration::from_secs(600));
            app.pairing.lock().unwrap().code = new_code(); // kod widział ktoś obcy: nowy
            say(&format!("Device {ip} rejected on the computer (blocked for 10 minutes)"));
            return StatusCode::UNAVAILABLE_FOR_LEGAL_REASONS.into_response();
        }
        Ask::Busy => return StatusCode::TOO_MANY_REQUESTS.into_response(),
        Ask::Timeout => {
            app.pairing.lock().unwrap().code = new_code();
            return StatusCode::REQUEST_TIMEOUT.into_response();
        }
    }
    let token = rand_hex(32);
    {
        let now = status::now_secs();
        let mut t = app.tokens.lock().unwrap();
        t.retain(|r| parse_ip(&r.ip) != Some(ip)); // to samo urządzenie sparowane ponownie: stary token przestaje działać
        t.push(TokenRec { hash: sha256_hex(&token), ip: ip.to_string(), created: now, last_seen: now });
        save_tokens(&t);
    }
    app.pairing.lock().unwrap().close(); // kod jednorazowy: po udanym parowaniu parowanie się zamyka
    app.blocked.lock().unwrap().remove(&ip);
    let cfg = app.config();
    let cookie = format!("{}={token}; HttpOnly; Secure; SameSite=Strict; Path=/; Max-Age=31536000", cookie_name(cfg.port));
    ([(header::SET_COOKIE, cookie)], StatusCode::NO_CONTENT).into_response()
}

async fn key(Path(name): Path<String>) -> StatusCode {
    if sys::press(&name) { StatusCode::NO_CONTENT } else { StatusCode::BAD_REQUEST }
}

/// Per-app volume: POST /api/appvol/{app}/{up|down|mute}
async fn app_volume(Path((app, action)): Path<(String, String)>) -> Response {
    match tokio::task::spawn_blocking(move || sys::adjust_app(&app, &action)).await {
        Ok(Some(v)) => Json(v).into_response(),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Toggle the default microphone's mute.
async fn mic_toggle() -> Response {
    match tokio::task::spawn_blocking(sys::mic_toggle).await {
        Ok(Some(muted)) => Json(serde_json::json!({ "muted": muted })).into_response(),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

#[derive(Deserialize)]
struct Screen {
    w: f32,
    h: f32,
    l: f32,
    r: f32,
    t: f32,
    b: f32,
}

/// Telefon zgłasza rozmiar ekranu i bezpieczne marginesy; edytor układu w oknie rysuje go w tych proporcjach.
async fn screen(Json(s): Json<Screen>) -> StatusCode {
    let v = [s.w, s.h, s.l, s.r, s.t, s.b];
    if v.iter().all(|x| x.is_finite() && *x >= 0.0 && *x < 10000.0) && s.w > 100.0 && s.h > 100.0 {
        *ST.screen.lock().unwrap() = Some(v);
    }
    StatusCode::NO_CONTENT
}

async fn theme_get() -> String {
    ST.theme.lock().unwrap().clone()
}

/// Ustawia motyw (z telefonu albo z okna na komputerze); obie strony się synchronizują. Zapis w theme.txt.
pub fn set_theme(t: &str) -> bool {
    if !status::valid_theme(t) {
        return false;
    }
    let base = status::split_theme(t).0; // tryb jasny/ciemny nie zmienia ozdób: liczy się sam motyw
    let changed = {
        let mut cur = ST.theme.lock().unwrap();
        let ch = *cur != t;
        if ch {
            *cur = t.to_string();
            let _ = write_atomic(&data_path("theme.txt"), t.as_bytes());
        }
        ch
    };
    if changed {
        // motyw Święta zawiesza lampki u góry obrazu kamery; inny motyw zdejmuje je, jeśli włączył je motyw
        settings::update(|s| {
            if base == "swieta" && s.cam.deco == "none" {
                s.cam.deco = "lights".into();
                s.cam.deco_auto = true;
            } else if base != "swieta" && s.cam.deco_auto {
                s.cam.deco = "none".into();
                s.cam.deco_auto = false;
            }
        });
        settings::touch(); // telefon dostaje event "settings" z nowym motywem
    }
    true
}

/// The phone tells which theme is selected; the PC window follows it.
async fn theme_set(body: String) -> StatusCode {
    if set_theme(body.trim()) { StatusCode::NO_CONTENT } else { StatusCode::BAD_REQUEST }
}

/// Jasność programu z telefonu (procent, 30..100); okno na komputerze i inne telefony dostają ją ze zwykłej migawki ustawień.
async fn brightness_set(body: String) -> StatusCode {
    match body.trim().parse::<u8>() {
        Ok(v) => {
            settings::update(|s| s.brightness = v);
            StatusCode::NO_CONTENT
        }
        Err(_) => StatusCode::BAD_REQUEST,
    }
}

/// Treść powiadomienia do strumienia SSE: bez znaków nowej linii (Event::data panikuje na '\r') i najwyżej 200 znaków.
fn clean_notify(body: &str) -> String {
    body.chars().map(|c| if c == '\r' || c == '\n' { ' ' } else { c }).take(200).collect()
}

async fn notify(State(app): State<App>, body: String) -> StatusCode {
    let _ = app.notif.send(clean_notify(&body));
    StatusCode::NO_CONTENT
}

/// Camera: the phone sends JPEG frames (binary WebSocket messages); they go to "Deck Virtual Camera".
async fn cam_ws(ws: WebSocketUpgrade) -> Response {
    ws.max_message_size(4 * 1024 * 1024).on_upgrade(cam_socket)
}

/// Otwarte połączenia kamery: zamknięcie starego nie zwalnia kamery, z której korzysta nowsze.
static CAM_SOCKS: AtomicUsize = AtomicUsize::new(0);

async fn cam_socket(mut socket: WebSocket) {
    CAM_SOCKS.fetch_add(1, Ordering::SeqCst);
    say("camera: phone connected (WebSocket)");
    ST.cam.store(CAM_CONNECTING, Ordering::Relaxed);
    ST.cam_at.store(status::now_secs(), Ordering::Relaxed);
    // parametry kamery (obrót, powiększenie, przesunięcie…) idą do telefonu od razu po każdej zmianie w oknie
    let mut changes = settings::subscribe();
    let cfg_msg = || Message::Text(format!("cfg:{}", serde_json::to_string(&settings::get().cam).unwrap_or_default()).into());
    let _ = socket.send(cfg_msg()).await;
    let mut no_cam = false;
    loop {
        tokio::select! {
            r = changes.changed() => {
                if r.is_err() || socket.send(cfg_msg()).await.is_err() {
                    break;
                }
            }
            m = socket.recv() => {
                let Some(Ok(msg)) = m else { break };
                if let Message::Binary(b) = msg {
                    match tokio::task::spawn_blocking(move || vcam::push_jpeg(&b)).await {
                        Ok(vcam::Push::Ok) => {
                            ST.cam.store(CAM_LIVE, Ordering::Relaxed);
                            ST.cam_at.store(status::now_secs(), Ordering::Relaxed);
                            if no_cam {
                                no_cam = false;
                                let _ = socket.send(Message::Text("vcam-ok".into())).await;
                            }
                        }
                        Ok(vcam::Push::NoCam) if !no_cam => {
                            no_cam = true;
                            let _ = socket.send(Message::Text("no-vcam".into())).await;
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    if CAM_SOCKS.fetch_sub(1, Ordering::SeqCst) == 1 {
        let _ = tokio::task::spawn_blocking(vcam::close).await;
        ST.cam.store(CAM_OFF, Ordering::Relaxed);
    }
    say("camera: phone disconnected");
}

/// The custom image/GIF chosen in the Deck window (phone: widget "obraz").
async fn image_get() -> Response {
    let Some(p) = settings::served_image() else { return StatusCode::NOT_FOUND.into_response() };
    match std::fs::read(&p) {
        Ok(b) => ([(header::CONTENT_TYPE, settings::image_mime(&p)), (header::CACHE_CONTROL, "max-age=31536000")], b).into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

struct ClientGuard(Arc<AtomicUsize>);
impl ClientGuard {
    fn new(c: Arc<AtomicUsize>) -> Self {
        c.fetch_add(1, Ordering::Relaxed);
        ClientGuard(c)
    }
}
impl Drop for ClientGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

async fn events(State(app): State<App>) -> Sse<impl futures_util::Stream<Item = Result<Event, Infallible>>> {
    let guard = ClientGuard::new(app.clients.clone());
    let snaps = WatchStream::new(app.snap.subscribe())
        .map(|s| Ok::<_, Infallible>(Event::default().event("snap").json_data(&s).unwrap_or_default()));
    let notes = BroadcastStream::new(app.notif.subscribe())
        .filter_map(|r| async move { r.ok().map(|m| Ok::<_, Infallible>(Event::default().event("notify").data(clean_notify(&m)))) });
    // zmiana ustawień w oknie -> telefon od razu przebudowuje układ (bez czekania na migawkę co 2 s)
    let sets = WatchStream::new(settings::subscribe()).map(|_| {
        let mut v = serde_json::to_value(settings::get()).unwrap_or_default();
        v["theme"] = serde_json::Value::String(ST.theme.lock().unwrap().clone()); // motyw wybrany w oknie na komputerze
        v["lang"] = serde_json::Value::String(i18n::code().into()); // język (też gdy ustawiony automatycznie)
        Ok::<_, Infallible>(Event::default().event("settings").json_data(v).unwrap_or_default())
    });
    let merged = stream::select(stream::select(snaps, notes), sets).map(move |e| {
        let _keep = &guard; // decrement client count when the stream is dropped
        e
    });
    let ver = stream::once(async { Ok::<_, Infallible>(Event::default().event("ver").data(UI_VER.as_str())) });
    Sse::new(ver.chain(merged)).keep_alive(KeepAlive::default())
}

/// Background sampler: only works while at least one client is connected.
fn spawn_sampler(app: App) {
    std::thread::spawn(move || {
        sys::init_winrt();
        let mut sampler = sys::Sampler::new();
        loop {
            std::thread::sleep(Duration::from_secs(2));
            if app.clients.load(Ordering::Relaxed) == 0 {
                continue;
            }
            let targets = app.config().volume_apps;
            let snap = Snapshot {
                now: sys::now_playing(&mut sampler.media),
                stats: sampler.sample(),
                apps: sys::apps(&targets),
                mic: sys::mic_muted(),
            };
            app.snap.send_if_modified(|cur| {
                if *cur != snap {
                    *cur = snap;
                    true
                } else {
                    false
                }
            });
        }
    });
}

/// The LAN IP this PC would use to reach the internet (no packet is actually sent).
fn local_ip() -> Option<String> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("8.8.8.8:80").ok()?;
    Some(s.local_addr().ok()?.ip().to_string())
}

/// Dni od 1970-01-01 -> (rok, miesiąc, dzień) (kalendarz gregoriański).
fn civil(days: i64) -> (i32, u8, u8) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    ((yoe + era * 400 + i64::from(m <= 2)) as i32, m as u8, d as u8)
}

/// Data wygaśnięcia certyfikatów z dawnych wersji (stała w kodzie): 2028-11-01.
const OLD_CERT_EXPIRY: u64 = 1_856_649_600;
/// Ważność nowego certyfikatu (iOS odrzuca dłuższą niż 825 dni).
const CERT_DAYS: i64 = 800;

/// Certyfikat główny Decka (to jego telefon instaluje i włącza w „Ustawieniach zaufania certyfikatów”) i jego klucz.
const CA_FILE: &str = "ca.pem";
const CA_KEY_FILE: &str = "ca-key.pem";
/// Nazwa certyfikatu głównego (widoczna na iPhonie przy przełączniku zaufania).
const CA_NAME_FILE: &str = "ca.name";
const CA_DAYS: i64 = 3650;

/// Parametry certyfikatu głównego, odtwarzane identycznie przy każdym starcie (nazwa z ca.name), żeby podpisywać
/// nowe certyfikaty serwera bez parsowania ca.pem. Ograniczenia nazw: może poświadczać tylko adresy sieci lokalnych
/// i nazwy lokalne, więc nawet skradziony klucz nie pozwoli podszyć się na telefonie pod strony w internecie.
fn ca_params(name: &str, cfg: &Config, today: i64) -> rcgen::CertificateParams {
    use rcgen::{BasicConstraints, CidrSubnet, GeneralSubtree, IsCa, KeyUsagePurpose, NameConstraints};
    let mut p = rcgen::CertificateParams::default();
    p.distinguished_name = rcgen::DistinguishedName::new();
    p.distinguished_name.push(rcgen::DnType::CommonName, name);
    p.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
    p.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign, KeyUsagePurpose::DigitalSignature];
    let (nb, na) = (civil(today - 1), civil(today - 1 + CA_DAYS));
    p.not_before = rcgen::date_time_ymd(nb.0, nb.1, nb.2);
    p.not_after = rcgen::date_time_ymd(na.0, na.1, na.2);
    let mut permitted = vec![
        GeneralSubtree::IpAddress(CidrSubnet::from_v4_prefix([10, 0, 0, 0], 8)),
        GeneralSubtree::IpAddress(CidrSubnet::from_v4_prefix([172, 16, 0, 0], 12)),
        GeneralSubtree::IpAddress(CidrSubnet::from_v4_prefix([192, 168, 0, 0], 16)),
        GeneralSubtree::IpAddress(CidrSubnet::from_v4_prefix([127, 0, 0, 0], 8)),
        GeneralSubtree::IpAddress(CidrSubnet::from_v4_prefix([100, 64, 0, 0], 10)), // CGNAT / Tailscale
        GeneralSubtree::IpAddress(CidrSubnet::from_v6_prefix(std::net::Ipv6Addr::LOCALHOST.octets(), 128)),
        GeneralSubtree::IpAddress(CidrSubnet::from_v6_prefix([0xfc, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], 7)),
        GeneralSubtree::IpAddress(CidrSubnet::from_v6_prefix([0xfe, 0x80, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], 10)),
        GeneralSubtree::DnsName("localhost".into()),
        GeneralSubtree::DnsName("local".into()),
        GeneralSubtree::DnsName("lan".into()),
        GeneralSubtree::DnsName("home.arpa".into()),
    ];
    for h in &cfg.cert_hosts {
        if h.parse::<IpAddr>().is_err() {
            permitted.push(GeneralSubtree::DnsName(h.clone()));
        }
    }
    p.name_constraints = Some(NameConstraints { permitted_subtrees: permitted, excluded_subtrees: Vec::new() });
    p
}

/// Wczytuje albo tworzy certyfikat główny: (PEM, klucz, parametry do podpisywania).
fn load_or_create_ca(cfg: &Config, today: i64) -> (String, rcgen::KeyPair, rcgen::CertificateParams) {
    let saved = (
        std::fs::read_to_string(data_path(CA_FILE)),
        std::fs::read_to_string(data_path(CA_KEY_FILE)).ok().and_then(|k| rcgen::KeyPair::from_pem(&k).ok()),
        std::fs::read_to_string(data_path(CA_NAME_FILE)),
    );
    if let (Ok(pem), Some(key), Ok(name)) = saved {
        return (pem, key, ca_params(name.trim(), cfg, today));
    }
    // Nazwa widoczna na telefonie. Celowo BEZ nazwy użytkownika i komputera: certyfikat podaje strona
    // startowa po zwykłym HTTP, więc każdy w sieci lokalnej mógłby je odczytać. Losowy sufiks pozwala
    // rozróżnić kilka komputerów (kilka CA „Deck” na jednym telefonie).
    let name = format!("Deck CA {}", rand_hex(3));
    let params = ca_params(&name, cfg, today);
    let (key, cert) = match rcgen::KeyPair::generate().and_then(|k| params.self_signed(&k).map(|c| (k, c))) {
        Ok(kc) => kc,
        Err(e) => fail(&trf!("Nie można wygenerować certyfikatu głównego: {e}", "Could not generate the root certificate: {e}")),
    };
    let pem = cert.pem();
    let _ = write_atomic(&data_path(CA_KEY_FILE), key.serialize_pem().as_bytes());
    let _ = write_atomic(&data_path(CA_FILE), pem.as_bytes());
    let _ = write_atomic(&data_path(CA_NAME_FILE), name.as_bytes());
    say(&format!("Created root certificate “{name}”: phones must install it once and enable trust (Add phone → QR code)."));
    (pem, key, params)
}

fn load_or_create_cert(cfg: &Config) -> (Vec<u8>, Vec<u8>) {
    let mut names = vec!["localhost".to_string(), "127.0.0.1".to_string()];
    names.extend(local_ip());
    names.extend(cfg.cert_hosts.iter().cloned());
    if cfg.bind != "0.0.0.0" {
        names.push(cfg.bind.clone());
    }
    names.sort();
    names.dedup();
    let sig = names.join(",");

    // cert.names: 1. wiersz = nazwy, 2. wiersz = koniec ważności (sekundy unixowe)
    let now = status::now_secs();
    let saved = std::fs::read_to_string(data_path("cert.names")).unwrap_or_default();
    let mut lines = saved.lines();
    let same_names = lines.next().map(str::trim) == Some(sig.as_str());
    let expiry = lines.next().and_then(|l| l.trim().parse::<u64>().ok()).unwrap_or(OLD_CERT_EXPIRY);
    let fresh = expiry > now + 30 * 86400;
    // Reuse the certificate only if it was made for exactly these names, is not about to expire
    // and is signed by Deck's own root (ca.pem; older versions made a self-signed one, which iOS does not trust).
    if same_names && fresh && data_path(CA_FILE).exists() && data_path(CA_KEY_FILE).exists() {
        if let (Ok(c), Ok(k)) = (std::fs::read(data_path("cert.pem")), std::fs::read(data_path("key.pem"))) {
            return (c, k);
        }
    }
    if same_names && !fresh {
        say("Certificate expires in under 30 days: generating a new one. Phones must install and trust it again (see README).");
    }
    let today = (now / 86400) as i64;
    let (nb, na) = (civil(today - 1), civil(today - 1 + CERT_DAYS));
    let not_after_secs = ((today - 1 + CERT_DAYS) * 86400) as u64;
    let mut params = match rcgen::CertificateParams::new(names) {
        Ok(p) => p,
        Err(e) => fail(&format!("Certificate: bad names in cert_hosts/bind: {e}")),
    };
    // iOS rejects overly long validity (> 825 days).
    params.not_before = rcgen::date_time_ymd(nb.0, nb.1, nb.2);
    params.not_after = rcgen::date_time_ymd(na.0, na.1, na.2);
    params.extended_key_usages = vec![rcgen::ExtendedKeyUsagePurpose::ServerAuth];
    params.key_usages = vec![rcgen::KeyUsagePurpose::DigitalSignature];
    params.distinguished_name.push(rcgen::DnType::CommonName, "Deck");
    // iOS ufa ręcznie zainstalowanemu certyfikatowi tylko wtedy, gdy jest certyfikatem głównym (CA) z włączonym
    // zaufaniem; samopodpisany certyfikat serwera z profilu odrzuca (CertificateUnknown — sprawdzone na iPadzie).
    let (ca_pem, ca_key, ca_params) = load_or_create_ca(cfg, today);
    let issuer = rcgen::Issuer::new(ca_params, ca_key);
    let (key, cert) = match rcgen::KeyPair::generate().and_then(|k| params.signed_by(&k, &issuer).map(|c| (k, c))) {
        Ok(kc) => kc,
        Err(e) => fail(&trf!("Nie można wygenerować certyfikatu: {e}", "Could not generate the certificate: {e}")),
    };
    // łańcuch dla TLS: certyfikat serwera + certyfikat główny Decka
    let (c, k) = (format!("{}{}", cert.pem(), ca_pem).into_bytes(), key.serialize_pem().into_bytes());
    let _ = write_atomic(&data_path("key.pem"), &k);
    let _ = write_atomic(&data_path("cert.pem"), &c);
    let _ = write_atomic(&data_path("cert.names"), format!("{sig}\n{not_after_secs}").as_bytes());
    say(&format!("Generated certificate for: {sig} (valid until {}-{:02}-{:02})", na.0, na.1, na.2));
    (c, k)
}

/// Inner acceptor: if a client talks plain HTTP on the TLS port (e.g. Safari defaulting to http://),
/// answer with a redirect to https:// instead of binary TLS garbage.
#[derive(Clone)]
struct Sniff;

impl<S: Send + 'static> axum_server::accept::Accept<tokio::net::TcpStream, S> for Sniff {
    type Stream = tokio::net::TcpStream;
    type Service = S;
    type Future = std::pin::Pin<Box<dyn std::future::Future<Output = std::io::Result<(Self::Stream, S)>> + Send>>;

    fn accept(&self, mut stream: tokio::net::TcpStream, service: S) -> Self::Future {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        Box::pin(async move {
            let mut first = [0u8; 1];
            let n = tokio::time::timeout(Duration::from_secs(5), stream.peek(&mut first))
                .await
                .map_err(|_| std::io::Error::other("timeout"))??;
            if n == 0 || first[0] == 0x16 {
                return Ok((stream, service)); // TLS ClientHello
            }
            let mut buf = [0u8; 2048];
            let n = stream.read(&mut buf).await?;
            let head = String::from_utf8_lossy(&buf[..n]);
            let target = head.lines().next().and_then(|l| l.split(' ').nth(1)).unwrap_or("?");
            let what = match target.split('?').next() {
                Some("/" | "/setup") => "setup page",
                Some("/cert.crt") => "certificate download",
                _ => "redirect to https",
            };
            let peer = stream.peer_addr().map(|a| a.ip().to_canonical().to_string()).unwrap_or_default();
            say(&format!("http from {peer}: {what}"));
            let resp = plain_http_response(&head);
            let _ = stream.write_all(&resp).await;
            let _ = stream.shutdown().await;
            Err(std::io::Error::other("plain http (setup page / redirect)"))
        })
    }
}

/// TLS z zapisem nieudanych połączeń w logu (np. telefon odrzuca certyfikat), najwyżej raz na 10 s na adres.
#[derive(Clone)]
struct LogTls(axum_server::tls_rustls::RustlsAcceptor<Sniff>);

impl<S: Send + 'static> axum_server::accept::Accept<tokio::net::TcpStream, S> for LogTls {
    type Stream = <axum_server::tls_rustls::RustlsAcceptor<Sniff> as axum_server::accept::Accept<tokio::net::TcpStream, S>>::Stream;
    type Service = <axum_server::tls_rustls::RustlsAcceptor<Sniff> as axum_server::accept::Accept<tokio::net::TcpStream, S>>::Service;
    type Future = std::pin::Pin<Box<dyn std::future::Future<Output = std::io::Result<(Self::Stream, Self::Service)>> + Send>>;

    fn accept(&self, stream: tokio::net::TcpStream, service: S) -> Self::Future {
        let peer = stream.peer_addr().map(|a| a.ip().to_canonical()).ok();
        let fut = self.0.accept(stream, service);
        Box::pin(async move {
            let r = fut.await;
            if let (Err(e), Some(ip)) = (&r, peer) {
                let msg = e.to_string();
                if !msg.contains("plain http") {
                    static LAST: std::sync::OnceLock<Mutex<HashMap<IpAddr, Instant>>> = std::sync::OnceLock::new();
                    let mut m = LAST.get_or_init(Default::default).lock().unwrap();
                    if m.len() > 256 {
                        m.clear();
                    }
                    if m.get(&ip).is_none_or(|t| t.elapsed() > Duration::from_secs(10)) {
                        m.insert(ip, Instant::now());
                        say(&format!("TLS from {ip}: failed connection: {msg}"));
                    }
                }
            }
            r
        })
    }
}

/// Report a fatal error (there is no console: message box + log) and exit.
fn fail(msg: &str) -> ! {
    say(msg);
    gui::msgbox(tr!("Deck — błąd", "Deck — error"), msg);
    std::process::exit(1)
}

/// Wątek okna (panika tutaj kończy program; w innych wątkach tylko log i komunikat).
static MAIN_THREAD: std::sync::OnceLock<std::thread::ThreadId> = std::sync::OnceLock::new();

fn panic_hook(info: &std::panic::PanicHookInfo) {
    let msg = trf!("Błąd: {info}", "Error: {info}");
    if status::catching() {
        // panika przechwycona przez status::catch (dekodowanie obrazu): tylko wpis w logu
        say(&format!("{msg} (caught; the program keeps running)"));
        return;
    }
    if MAIN_THREAD.get() == Some(&std::thread::current().id()) {
        fail(&msg);
    }
    say(&format!("{msg} (worker thread {:?}; the program keeps running)", std::thread::current().name().unwrap_or("?")));
    // komunikat najwyżej raz na minutę, w osobnym wątku (nie blokuje wątku serwera)
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = status::now_secs();
    if now.saturating_sub(LAST.swap(now, Ordering::Relaxed)) >= 60 {
        std::thread::spawn(move || gui::msgbox(tr!("Deck — błąd", "Deck — error"), &trf!("{msg}\n\nDeck działa dalej; szczegóły w deck.log.", "{msg}\n\nDeck keeps running; details are in deck.log.")));
    }
}

/// Biblioteki DLL tylko z System32 (i folderu programu w trybie z oknem), nigdy z bieżącego folderu ani PATH.
fn restrict_dll_search(elevated: bool) {
    use windows::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_APPLICATION_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories};
    let flags = if elevated { LOAD_LIBRARY_SEARCH_SYSTEM32 } else { LOAD_LIBRARY_SEARCH_SYSTEM32 | LOAD_LIBRARY_SEARCH_APPLICATION_DIR };
    unsafe {
        let _ = SetDefaultDllDirectories(flags);
    }
}

fn main() {
    let arg = |a: &str| std::env::args().any(|x| x == a);
    // tryby pomocnicze (bez okna, uruchamiane z uprawnieniami administratora): czujnik CPU, jego konfiguracja, kamera
    let elevated_mode = arg("--sensor") || arg("--setup-sensor") || arg("--install-vcam") || arg("--install-elevated") || arg("--uninstall-elevated");
    restrict_dll_search(elevated_mode);
    if arg("--sensor") {
        cpusensor::sensor_main();
        return;
    }
    // instalator (DeckSetup.exe): jedno okno UAC na zaporę, kamerę i czujnik / na ich usunięcie
    if arg("--install-elevated") {
        let steps = std::env::args().skip_while(|a| a != "--install-elevated").nth(1).unwrap_or_default();
        std::process::exit(cpusensor::install_elevated(&steps));
    }
    if arg("--uninstall-elevated") {
        std::process::exit(cpusensor::uninstall_elevated());
    }
    if arg("--setup-sensor") {
        std::process::exit(cpusensor::setup());
    }
    if arg("--install-vcam") {
        std::process::exit(cpusensor::install_vcam());
    }
    // dane w %LOCALAPPDATA%\Deck (a nie obok exe, który może leżeć gdziekolwiek)
    status::init_data_dir();
    if arg("--dialog-test") {
        // podgląd okna dialogowego (do sprawdzania wyglądu)
        let _ = gui::ask_device("192.168.1.77");
        return;
    }
    let _ = MAIN_THREAD.set(std::thread::current().id());
    std::panic::set_hook(Box::new(panic_hook));
    // `--pair` (instalator, „Uruchom Deck”): okno od razu z kodem QR; działająca instancja dostaje to samo polecenie
    let pair = arg("--pair");
    if gui::already_running(pair) {
        return;
    }
    // czujnik temperatury CPU: jeśli był skonfigurowany, uruchom go (zadanie Harmonogramu, bez okna UAC)
    std::thread::spawn(|| {
        if cpusensor::task_exists() {
            cpusensor::start_task();
        }
    });
    // The server runs on its own small runtime; the main thread owns the window + tray icon.
    std::thread::spawn(|| {
        let rt = match tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build() {
            Ok(rt) => rt,
            Err(e) => fail(&trf!("Nie można uruchomić serwera: {e}", "Cannot start the server: {e}")),
        };
        rt.block_on(server());
    });
    gui::run(arg("--hidden") && !pair, pair);
}

async fn server() {
    rustls::crypto::ring::default_provider().install_default().ok();

    let cfg_path = data_path(CONFIG_FILE);
    if !cfg_path.exists() {
        if let Ok(t) = toml::to_string_pretty(&Config::default()) {
            let _ = write_atomic(&cfg_path, t.as_bytes());
        }
        say(&format!("Created {}. New devices are approved on the computer during pairing.", cfg_path.display()));
    }
    let cfg = match std::fs::read_to_string(&cfg_path).map(|s| toml::from_str::<Config>(&s)) {
        Ok(Ok(c)) => c,
        Ok(Err(e)) => fail(&trf!(
            "Błąd w {}:\n{e}\nPodpowiedź: adresy IP muszą być w cudzysłowie, np. allowed_ips = [\"192.168.1.50\"]",
            "Error in {}:\n{e}\nHint: IP addresses must be in quotes, e.g. allowed_ips = [\"192.168.1.50\"]",
            cfg_path.display()
        )),
        Err(e) => fail(&trf!("Nie można odczytać {}: {e}", "Cannot read {}: {e}", cfg_path.display())),
    };
    let tokens = load_tokens();
    let app = App {
        cfg: Arc::new(Mutex::new(CfgCache { cfg: cfg.clone(), mtime: mtime(), checked: Instant::now() })),
        tokens: Arc::new(Mutex::new(tokens)),
        pairing: Arc::new(Mutex::new(Pairing::new())),
        clients: ST.phones.clone(),
        snap: watch::channel(Snapshot::default()).0,
        notif: broadcast::channel(16).0,
        asking: Arc::new(AtomicBool::new(false)),
        blocked: Arc::new(Mutex::new(HashMap::new())),
    };
    spawn_sampler(app.clone());
    winnotif::spawn(app.notif.clone()); // Discord / Messenger z powiadomień Windows

    publish_devices(&cfg);
    let _ = APP.set(app.clone());

    let router = Router::new()
        .route("/", get(index))
        .route("/cert.crt", get(cert_crt))
        .route("/manifest.webmanifest", get(manifest))
        .route("/icon.png", get(icon))
        .route("/api/me", get(me))
        .route("/api/pair", post(pair))
        .route("/api/key/{name}", post(key))
        .route("/api/cam/ws", get(cam_ws))
        .route("/api/image", get(image_get))
        .route("/api/mic/toggle", post(mic_toggle))
        .route("/api/screen", post(screen))
        .route("/api/theme", get(theme_get).post(theme_set))
        .route("/api/brightness", post(brightness_set))
        .route("/api/appvol/{app}/{action}", post(app_volume))
        .route("/api/notify", post(notify))
        .route("/api/events", get(events))
        .layer(middleware::from_fn_with_state(app.clone(), guard))
        .with_state(app);

    let (cert, key) = load_or_create_cert(&cfg);
    if let Some((_, hash)) = cert_b64_and_hash() {
        *ST.cert_fp.lock().unwrap() = short_fp(&hash);
    }
    let tls = match axum_server::tls_rustls::RustlsConfig::from_pem(cert, key).await {
        Ok(t) => t,
        Err(e) => fail(&trf!("Certyfikat TLS nie działa (usuń cert.pem i key.pem z {}): {e}", "The TLS certificate does not work (delete cert.pem and key.pem from {}): {e}", status::data_dir().display())),
    };
    let addr: SocketAddr = match format!("{}:{}", cfg.bind, cfg.port).parse() {
        Ok(a) => a,
        Err(e) => fail(&trf!("Zły adres bind/port w config.toml: {e}", "Bad bind address/port in config.toml: {e}")),
    };
    let shown = format!("https://{}:{}", local_ip().unwrap_or_else(|| "localhost".into()), cfg.port);
    *ST.addr.lock().unwrap() = shown.clone();
    say(&format!("Deck running: {shown} (listening on {addr}, allowed IPs: {:?}, data: {})", cfg.allowed_ips, status::data_dir().display()));
    let acceptor = LogTls(axum_server::tls_rustls::RustlsAcceptor::new(tls).acceptor(Sniff));
    if let Err(e) = axum_server::bind(addr).acceptor(acceptor).serve(router.into_make_service_with_connect_info::<SocketAddr>()).await {
        fail(&trf!("Serwer nie może działać na {addr} (port zajęty?): {e}", "The server cannot run on {addr} (port in use?): {e}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_and_helpers() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil((OLD_CERT_EXPIRY / 86400) as i64), (2028, 11, 1));
        assert_eq!(civil(20_515), (2026, 3, 3));
        assert!(ct_eq(b"123456", b"123456"));
        assert!(!ct_eq(b"123456", b"123457"));
        assert!(!ct_eq(b"12345", b"123456"));
        assert_eq!(clean_notify("a\r\nb"), "a  b");
        assert_eq!(sha256_hex("abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(b64_decode("TWFu").unwrap(), b"Man");
        assert_eq!(b64_decode("TWE=").unwrap(), b"Ma");
        assert_eq!(b64_decode("TQ==\n").unwrap(), b"M");
        assert!(b64_decode("T*E=").is_none());
        assert_eq!(short_fp("A73F9C12FFEE"), "A7 3F 9C 12");
    }

    #[test]
    fn plain_http_routes() {
        let get = |path: &str| String::from_utf8_lossy(&plain_http_response(&format!("GET {path} HTTP/1.1\r\nHost: 192.168.1.5:8443\r\n\r\n"))).into_owned();
        // strona startowa (także z kodem w adresie) i przekierowanie reszty na https
        assert!(get("/?c=123456").starts_with("HTTP/1.1 200 OK"));
        assert!(get("/?c=123456").contains("Pobierz certyfikat"));
        assert!(get("/api/events").contains("Location: https://192.168.1.5:8443/"));
        // nagłówek Host z niedozwolonymi znakami nie trafia do odpowiedzi
        let r = String::from_utf8_lossy(&plain_http_response("GET /x HTTP/1.1\r\nHost: evil\r\nX: 1\"<>\r\n\r\n")).into_owned();
        assert!(r.contains("Location: https://evil/"));
        let bad = String::from_utf8_lossy(&plain_http_response("GET /x HTTP/1.1\r\nHost: a b<script>\r\n\r\n")).into_owned();
        assert!(bad.contains("Location: https://localhost/"));
        // HEAD: same nagłówki
        let head = String::from_utf8_lossy(&plain_http_response("HEAD / HTTP/1.1\r\nHost: x\r\n\r\n")).into_owned();
        assert!(head.ends_with("\r\n\r\n"));
    }
}
