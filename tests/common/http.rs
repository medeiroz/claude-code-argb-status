//! A tiny HTTP client and a UDP receiver standing in for the SignalRGB plugin.
#![allow(dead_code)]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use argb_status::server::{Options, Service};
use serde_json::{json, Value};

pub struct Reply {
    pub status: u16,
    pub text: String,
}

impl Reply {
    pub fn json(&self) -> Value {
        serde_json::from_str(&self.text).unwrap_or(Value::Null)
    }
}

pub fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// One request; `headers` replace the defaults of the same name.
pub fn request(port: u16, method: &str, path: &str, body: Option<&[u8]>, headers: &[(&str, &str)]) -> std::io::Result<Reply> {
    let mut stream = TcpStream::connect(("127.0.0.1", port))?;
    stream.set_read_timeout(Some(Duration::from_secs(30)))?;
    let has = |name: &str| headers.iter().any(|(k, _)| k.eq_ignore_ascii_case(name));
    let mut head = format!("{method} {path} HTTP/1.1\r\n");
    if !has("host") {
        head += &format!("Host: 127.0.0.1:{port}\r\n");
    }
    if body.is_some() && !has("content-type") {
        head += "Content-Type: application/json\r\n";
    }
    if let Some(body) = body {
        head += &format!("Content-Length: {}\r\n", body.len());
    }
    for (name, value) in headers {
        head += &format!("{name}: {value}\r\n");
    }
    head += "Connection: close\r\n\r\n";
    stream.write_all(head.as_bytes())?;
    if let Some(body) = body {
        stream.write_all(body)?;
    }
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw)?;
    let text = String::from_utf8_lossy(&raw).to_string();
    let status = text.split_whitespace().nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
    let body = text.split_once("\r\n\r\n").map(|(_, b)| b.to_string()).unwrap_or_default();
    Ok(Reply { status, text: body })
}

pub fn get(port: u16, path: &str) -> Reply {
    request(port, "GET", path, None, &[]).unwrap()
}

pub fn post(port: u16, path: &str, body: &Value) -> Reply {
    request(port, "POST", path, Some(body.to_string().as_bytes()), &[]).unwrap()
}

pub fn put(port: u16, path: &str, body: &Value, headers: &[(&str, &str)]) -> Reply {
    request(port, "PUT", path, Some(body.to_string().as_bytes()), headers).unwrap()
}

/// Polls until `check` is true.
pub fn until(mut check: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while Instant::now() < end {
        if check() {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("the expected condition did not happen in time");
}

/// Collects the packets the service sends to the plugin.
pub struct Receiver {
    pub port: u16,
    packets: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
}

impl Receiver {
    pub fn new() -> Receiver {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        socket.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
        let port = socket.local_addr().unwrap().port();
        let (packets, stop) = (Arc::new(Mutex::new(Vec::new())), Arc::new(AtomicBool::new(false)));
        let (p, s) = (packets.clone(), stop.clone());
        std::thread::spawn(move || {
            let mut buffer = [0u8; 2048];
            while !s.load(Ordering::SeqCst) {
                if let Ok(n) = socket.recv(&mut buffer) {
                    p.lock().unwrap().push(String::from_utf8_lossy(&buffer[..n]).to_string());
                }
            }
        });
        Receiver { port, packets, stop }
    }

    pub fn packets(&self) -> Vec<String> {
        self.packets.lock().unwrap().clone()
    }

    pub fn count(&self) -> usize {
        self.packets.lock().unwrap().len()
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

/// A service on free ports with its own home; stopped when dropped.
pub struct Running {
    pub service: Option<Service>,
    pub home: std::path::PathBuf,
    pub port: u16,
    pub lights: Receiver,
}

impl Running {
    pub fn start(home: std::path::PathBuf, config: Option<&Value>) -> Running {
        if let Some(config) = config {
            std::fs::write(home.join("config.json"), config.to_string()).unwrap();
        }
        let lights = Receiver::new();
        let port = free_port();
        let service = Service::start(Options { home: home.clone(), http_port: port, udp_port: lights.port, on_shutdown: None, on_update_changed: None }).unwrap();
        Running { service: Some(service), home, port, lights }
    }

    /// An event as the command hook sends it.
    pub fn send(&self, event: &str, extra: Value) -> Reply {
        let mut base = json!({ "event": event, "session": "s1", "agent": "", "tool": "", "sub": "", "cwd": "C:/a" });
        base.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        post(self.port, "/event", &base)
    }

    pub fn state(&self) -> Value {
        get(self.port, "/state").json()
    }

    pub fn idle(&self) -> bool {
        self.state()["idle"] == true
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(service) = self.service.take() {
            service.close();
        }
    }
}
