//! The local service: receives the hooks' events, serves the configuration page and sends the layer of colours
//! to the SignalRGB plugin over UDP. It listens on 127.0.0.1 only.
//!
//! Nothing runs while nothing plays: the lights' clock (40 ms) exists only while an effect is on, and a
//! configuration edited by hand is noticed when the next request arrives, not by a timer.

use std::io::{self, BufReader, Read};
use std::net::UdpSocket;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime};

use serde_json::{json, Value};
use tiny_http::{Header, Method, Request, Response, Server};

use crate::clock::{local_minutes, now_ms};
use crate::config::{
    defaults, load_config, merge_config, save_config, validate_config, Config, Loaded, EVENTS, REPEATABLE, TOOL_EVENTS,
};
use crate::engine::Engine;
use crate::event::Event;
use crate::frame::{encode, render, View, ViewItem};
use crate::seen::Seen;
use crate::summarize::{summarize, HookInput};
use crate::update;
use crate::update::options::{load_options, save_options, Options as UpdateOptions};

const TICK: Duration = Duration::from_millis(40);
const TTL_MS: u32 = 500;
const MAX_BODY: u64 = 256 * 1024;
/// A hook carries the tool's result along (files read, screenshots); what passes this is read and thrown away.
const MAX_HOOK: u64 = 64 * 1024 * 1024;
const WORKERS: usize = 4;
const PAGE: &str = include_str!("../web/index.html");

pub struct Options {
    pub home: PathBuf,
    pub http_port: u16,
    pub udp_port: u16,
    /// Called after `POST /shutdown` has been answered.
    pub on_shutdown: Option<Box<dyn Fn() + Send + Sync>>,
    /// Called after the update options were saved, so the tray rereads them.
    pub on_update_changed: Option<Box<dyn Fn() + Send + Sync>>,
}

struct Preview {
    effect: String,
    since: i64,
    until: i64,
    /// The unsaved settings being tried, when the page sent them.
    config: Option<Config>,
}

struct State {
    engine: Engine,
    loaded: Loaded,
    /// What the file looked like when it was read.
    stamp: Option<(SystemTime, u64)>,
    preview: Option<Preview>,
    seen: Seen,
    received_command: u64,
    received_http: u64,
}

struct Shared {
    state: Mutex<State>,
    file: PathBuf,
    http_port: u16,
    udp: UdpSocket,
    udp_port: u16,
    stop: AtomicBool,
    /// Whether the clock should be running; the condvar wakes it.
    awake: (Mutex<bool>, Condvar),
    /// The clock is inside a run of frames.
    ticking: AtomicBool,
    on_shutdown: Option<Box<dyn Fn() + Send + Sync>>,
    on_update_changed: Option<Box<dyn Fn() + Send + Sync>>,
    home: PathBuf,
    /// Two saves of the update options at once would be one file written by two threads.
    update_lock: Mutex<()>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn stamp_of(file: &Path) -> Option<(SystemTime, u64)> {
    std::fs::metadata(file).ok().and_then(|m| Some((m.modified().ok()?, m.len())))
}

/// Identifies the file's content, to refuse overwriting a change made elsewhere. FNV-1a, stable across runs.
fn revision(file: &Path) -> String {
    match std::fs::read(file) {
        Err(_) => "none".into(),
        Ok(bytes) => {
            let hash = bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3));
            format!("{hash:016x}")
        }
    }
}

impl Shared {
    fn wake(&self) {
        *lock(&self.awake.0) = true;
        self.awake.1.notify_all();
    }

    /// Reads the file again when it changed. A file with an error does not take down the working configuration.
    fn refresh(&self, state: &mut State, force: bool) {
        let stamp = stamp_of(&self.file);
        if !force && stamp == state.stamp {
            return;
        }
        state.stamp = stamp;
        let next = load_config(&self.file);
        state.loaded = if next.errors.is_empty() { next } else { Loaded { errors: next.errors, ..state.loaded.clone() } };
        self.wake();
    }

    fn accept(&self, event: Event) {
        let now = now_ms();
        let mut state = lock(&self.state);
        self.refresh(&mut state, false);
        let event = event.resolved(now);
        let config = state.loaded.config.clone();
        state.engine.handle(&config, &event, now);
        state.seen.record(&event);
        drop(state);
        self.wake();
    }

    /// One frame of the lights; true while something is playing.
    fn tick(&self) -> bool {
        let now = now_ms();
        let mut state = lock(&self.state);
        let mut config = state.loaded.config.clone();
        let mut view = state.engine.view(&config, now);
        if let Some(preview) = state.preview.as_ref().filter(|p| now < p.until) {
            // A test shows alone, even with the alerts off or in quiet hours.
            config = preview.config.clone().unwrap_or(config);
            config.enabled = true;
            config.quiet_hours = None;
            config.sessions.mode = "priority".into();
            view = View { items: vec![ViewItem { session: "teste".into(), effect: preview.effect.clone(), since: preview.since, slot: 0, project: String::new() }] };
        }
        drop(state);
        if let Some(leds) = render(&view, now, local_minutes(), &config) {
            if leds.iter().any(|c| c != "00000000") {
                let _ = self.udp.send_to(encode(&leds, TTL_MS).as_bytes(), ("127.0.0.1", self.udp_port));
            }
        }
        !view.items.is_empty()
    }

    /// The lights' clock: asleep until an event, test or configuration change wakes it, and back to sleep
    /// when nothing plays.
    fn run_clock(&self) {
        loop {
            {
                let mut awake = lock(&self.awake.0);
                while !*awake && !self.stop.load(Ordering::SeqCst) {
                    awake = self.awake.1.wait(awake).unwrap_or_else(|p| p.into_inner());
                }
                if self.stop.load(Ordering::SeqCst) {
                    return;
                }
                // Cleared before looking: whoever wakes us after this is seen by the next frame.
                *awake = false;
                self.ticking.store(true, Ordering::SeqCst);
            }
            while self.tick() {
                let awake = lock(&self.awake.0);
                let (_awake, _) = self.awake.1.wait_timeout(awake, TICK).unwrap_or_else(|p| p.into_inner());
                if self.stop.load(Ordering::SeqCst) {
                    return;
                }
            }
            self.ticking.store(false, Ordering::SeqCst);
        }
    }

    /// Nothing is playing and nothing is about to.
    fn idle(&self) -> bool {
        !self.ticking.load(Ordering::SeqCst) && !*lock(&self.awake.0)
    }
}

pub struct Service {
    shared: Arc<Shared>,
    server: Arc<Server>,
    threads: Vec<JoinHandle<()>>,
}

impl Service {
    /// Starts listening; fails with `AddrInUse` when the port is taken.
    pub fn start(options: Options) -> io::Result<Service> {
        std::fs::create_dir_all(&options.home)?;
        let file = options.home.join("config.json");
        let server = Server::http(("127.0.0.1", options.http_port)).map_err(|e| {
            let in_use = e.downcast_ref::<io::Error>().is_some_and(|e| e.kind() == io::ErrorKind::AddrInUse);
            io::Error::new(if in_use { io::ErrorKind::AddrInUse } else { io::ErrorKind::Other }, e.to_string())
        })?;
        let server = Arc::new(server);
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                engine: Engine::new(),
                loaded: load_config(&file),
                stamp: stamp_of(&file),
                preview: None,
                seen: Seen::open(options.home.join("seen.json")),
                received_command: 0,
                received_http: 0,
            }),
            file,
            http_port: options.http_port,
            udp: UdpSocket::bind(("127.0.0.1", 0))?,
            udp_port: options.udp_port,
            stop: AtomicBool::new(false),
            awake: (Mutex::new(false), Condvar::new()),
            ticking: AtomicBool::new(false),
            on_shutdown: options.on_shutdown,
            on_update_changed: options.on_update_changed,
            home: options.home.clone(),
            update_lock: Mutex::new(()),
        });
        let mut threads = Vec::new();
        {
            let shared = shared.clone();
            threads.push(std::thread::Builder::new().name("lights".into()).spawn(move || shared.run_clock())?);
        }
        for number in 0..WORKERS {
            let (shared, server) = (shared.clone(), server.clone());
            threads.push(std::thread::Builder::new().name(format!("http-{number}")).spawn(move || {
                while !shared.stop.load(Ordering::SeqCst) {
                    match server.recv() {
                        Ok(request) => handle(&shared, request),
                        Err(_) => break,
                    }
                }
            })?);
        }
        Ok(Service { shared, server, threads })
    }

    /// Stops answering and waits for the threads.
    pub fn close(self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        self.shared.awake.1.notify_all();
        for _ in 0..WORKERS {
            self.server.unblock();
        }
        for thread in self.threads {
            let _ = thread.join();
        }
    }
}

// ---------- HTTP ----------

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).expect("ascii header")
}

fn find<'a>(request: &'a Request, name: &str) -> Option<&'a str> {
    request.headers().iter().find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name)).map(|h| h.value.as_str())
}

fn reply(request: Request, status: u16, body: &Value) {
    let response = Response::from_string(body.to_string())
        .with_status_code(status)
        .with_header(header("Content-Type", "application/json; charset=utf-8"))
        .with_header(header("Cache-Control", "no-store"));
    let _ = request.respond(response);
}

fn empty(request: Request) {
    let _ = request.respond(Response::empty(204));
}

/// What a body can go wrong with; the status the caller answers.
enum BodyError {
    Invalid(String),
    TooLarge,
}

/// Reads the whole body up to `limit`; what passes it is read and thrown away, so the client never sees a reset.
fn read_body(reader: &mut dyn Read, limit: u64) -> Result<Vec<u8>, BodyError> {
    let mut body = Vec::new();
    Read::take(&mut *reader, limit + 1).read_to_end(&mut body).map_err(|e| BodyError::Invalid(e.to_string()))?;
    if body.len() as u64 > limit {
        let _ = io::copy(reader, &mut io::sink());
        return Err(BodyError::TooLarge);
    }
    Ok(body)
}

fn read_object(request: &mut Request) -> Result<Value, BodyError> {
    let body = read_body(request.as_reader(), MAX_BODY)?;
    match serde_json::from_slice::<Value>(&body) {
        Ok(value) if value.is_object() => Ok(value),
        Ok(_) => Err(BodyError::Invalid("esperado um objeto".into())),
        Err(e) => Err(BodyError::Invalid(e.to_string())),
    }
}

fn body_error(request: Request, error: BodyError) {
    match error {
        BodyError::TooLarge => reply(request, 413, &json!({ "error": "corpo grande demais" })),
        BodyError::Invalid(message) => reply(request, 400, &json!({ "error": message })),
    }
}

fn session_json(s: &crate::engine::SessionInfo) -> Value {
    json!({ "session": s.session, "project": s.project, "slot": s.slot, "effect": s.effect, "lastSeen": s.last_seen })
}

/// Whether this build can look for updates: a release knows its own version, a local build has nothing to compare.
/// Only the Windows build has the `--update` process.
fn can_check() -> bool {
    cfg!(windows) && update::release::current().is_some()
}

fn update_json(options: &UpdateOptions) -> Value {
    json!({ "version": crate::version(), "canCheck": can_check(), "checkUpdates": options.check_updates, "autoUpdate": options.auto_update })
}

/// Both switches, each a real boolean: a page that sends less or something else is wrong, and guessing the rest
/// would overwrite what the person chose.
fn parse_update_options(body: &Value) -> Option<UpdateOptions> {
    Some(UpdateOptions { check_updates: body.get("checkUpdates")?.as_bool()?, auto_update: body.get("autoUpdate")?.as_bool()? })
}

/// Starts `--update --now` and does not wait: it answers the person with a window of its own, and takes the
/// update lock, so a second press while it runs does nothing.
fn start_manual_check() -> io::Result<()> {
    let exe = std::env::current_exe()?;
    let mut command = std::process::Command::new(exe);
    command.args(["--update", "--now"]).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    // Dropping the handle does not stop the child.
    command.spawn().map(drop)
}

fn handle(shared: &Arc<Shared>, mut request: Request) {
    // Refuses pages from other sites, including by DNS rebinding.
    let hosts = [format!("127.0.0.1:{}", shared.http_port), format!("localhost:{}", shared.http_port)];
    if !find(&request, "Host").is_some_and(|h| hosts.iter().any(|own| own == h)) {
        return reply(request, 403, &json!({ "error": "host nao permitido" }));
    }
    if *request.method() != Method::Get {
        if find(&request, "Origin").is_some_and(|o| !hosts.iter().any(|own| o == format!("http://{own}"))) {
            return reply(request, 403, &json!({ "error": "origem nao permitida" }));
        }
        if !find(&request, "Content-Type").is_some_and(|t| t.starts_with("application/json")) {
            return reply(request, 415, &json!({ "error": "use application/json" }));
        }
    }
    let path = request.url().split('?').next().unwrap_or("").to_string();
    let route = format!("{} {path}", request.method());

    match route.as_str() {
        "GET /" => {
            let response = Response::from_string(PAGE)
                .with_header(header("Content-Type", "text/html; charset=utf-8"))
                .with_header(header("Cache-Control", "no-store"));
            let _ = request.respond(response);
        }
        "GET /health" => reply(request, 200, &json!({ "ok": true, "app": "argb-status", "runtime": "rust", "version": crate::version(), "canUpdate": can_check() })),
        "GET /update" => reply(request, 200, &update_json(&load_options(&shared.home))),
        "PUT /update" => {
            let body = match read_object(&mut request) {
                Ok(body) => body,
                Err(e) => return body_error(request, e),
            };
            let Some(options) = parse_update_options(&body) else {
                return reply(request, 400, &json!({ "error": "esperado checkUpdates e autoUpdate, ambos verdadeiro ou falso" }));
            };
            let saved = {
                let _one_at_a_time = lock(&shared.update_lock);
                save_options(&shared.home, &options)
            };
            if let Err(e) = saved {
                return reply(request, 500, &json!({ "error": format!("{e:#}") }));
            }
            if let Some(callback) = &shared.on_update_changed {
                callback();
            }
            reply(request, 200, &update_json(&options));
        }
        "POST /update/check" => {
            if !can_check() {
                return reply(request, 409, &json!({ "error": "esta versao nao consulta atualizacoes" }));
            }
            match start_manual_check() {
                Ok(()) => empty(request),
                Err(e) => reply(request, 500, &json!({ "error": e.to_string() })),
            }
        }
        "GET /state" => {
            let now = now_ms();
            let mut state = lock(&shared.state);
            shared.refresh(&mut state, false);
            let config = state.loaded.config.clone();
            let sessions: Vec<Value> = state.engine.sessions(&config, now).iter().map(session_json).collect();
            let items: Vec<Value> = state
                .engine
                .view(&config, now)
                .items
                .iter()
                .map(|i| json!({ "session": i.session, "effect": i.effect, "since": i.since, "slot": i.slot, "project": i.project }))
                .collect();
            let body = json!({
                "sessions": sessions, "view": { "items": items }, "errors": state.loaded.errors, "file": shared.file,
                "idle": shared.idle(), "received": { "command": state.received_command, "http": state.received_http },
            });
            drop(state);
            reply(request, 200, &body);
        }
        "GET /config" => {
            let mut state = lock(&shared.state);
            shared.refresh(&mut state, true);
            let body = json!({
                "version": crate::version(), "config": state.loaded.value, "defaults": defaults(), "errors": state.loaded.errors, "file": shared.file,
                "revision": revision(&shared.file), "seen": state.seen.lists(),
                "meta": { "events": EVENTS, "toolEvents": TOOL_EVENTS, "repeatable": REPEATABLE },
            });
            drop(state);
            reply(request, 200, &body);
        }
        "PUT /config" => {
            let body = match read_object(&mut request) {
                Ok(body) => body,
                Err(e) => return body_error(request, e),
            };
            let broken = load_config(&shared.file).errors;
            if !broken.is_empty() {
                return reply(request, 409, &json!({ "errors": [format!("corrija o arquivo antes de salvar: {}", broken.join("; "))] }));
            }
            if find(&request, "If-Match").is_some_and(|expected| expected != revision(&shared.file)) {
                return reply(request, 409, &json!({ "errors": ["o arquivo mudou fora desta pagina; recarregue antes de salvar"] }));
            }
            let errors = validate_config(&merge_config(&body));
            if !errors.is_empty() {
                return reply(request, 400, &json!({ "errors": errors }));
            }
            if shared.file.exists() {
                let _ = std::fs::copy(&shared.file, shared.file.with_extension("json.bak"));
            }
            let errors = save_config(&shared.file, &body);
            let mut state = lock(&shared.state);
            shared.refresh(&mut state, true);
            drop(state);
            reply(request, if errors.is_empty() { 200 } else { 500 }, &json!({ "errors": errors, "revision": revision(&shared.file) }));
        }
        "POST /event" => match read_object(&mut request) {
            Ok(body) => match serde_json::from_value::<Event>(body) {
                Ok(event) => {
                    shared.accept(event);
                    lock(&shared.state).received_command += 1;
                    empty(request);
                }
                Err(e) => body_error(request, BodyError::Invalid(e.to_string())),
            },
            Err(e) => body_error(request, e),
        },
        "POST /hook" => {
            // Always answers with nothing: an error would become a notice in the conversation, and any text
            // could be taken as a decision. The JSON is read as a stream, so a huge result is never held.
            let mut reader = Read::take(request.as_reader(), MAX_HOOK);
            let parsed = serde_json::from_reader::<_, HookInput>(BufReader::new(&mut reader));
            let _ = io::copy(&mut reader, &mut io::sink());
            let _ = io::copy(request.as_reader(), &mut io::sink());
            if let Ok(input) = parsed {
                let event = summarize(&input, now_ms());
                if event.is_hook() {
                    shared.accept(event);
                    lock(&shared.state).received_http += 1;
                }
            }
            empty(request);
        }
        "POST /test" => {
            let body = match read_object(&mut request) {
                Ok(body) => body,
                Err(e) => return body_error(request, e),
            };
            let tried = body.get("config").map(merge_config);
            if let Some(tried) = &tried {
                let errors = validate_config(tried);
                if !errors.is_empty() {
                    return reply(request, 400, &json!({ "errors": errors }));
                }
            }
            let mut state = lock(&shared.state);
            shared.refresh(&mut state, false);
            let config = match &tried {
                Some(value) => Config::from_value(value).ok(),
                None => None,
            };
            let effects = config.as_ref().map_or_else(|| state.loaded.config.effects.clone(), |c| c.effects.clone());
            let wanted = body.get("effect").and_then(Value::as_str).unwrap_or_default();
            let Some(definition) = effects.iter().find(|e| e.id == wanted) else {
                drop(state);
                return reply(request, 404, &json!({ "error": "efeito desconhecido" }));
            };
            let now = now_ms();
            state.preview = Some(Preview {
                effect: wanted.to_string(),
                since: now,
                until: now + (definition.times * definition.period_ms).round() as i64,
                config,
            });
            drop(state);
            shared.wake();
            empty(request);
        }
        "POST /shutdown" => {
            empty(request);
            if let Some(callback) = &shared.on_shutdown {
                callback();
            }
        }
        _ => reply(request, 404, &json!({ "error": "nao encontrado" })),
    }
}
