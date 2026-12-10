//! A small chat server for the example: channels with history, and a user "ana" who answers
//! when someone mentions her. Messages are JSON over WebSocket.
//!
//! The client sends `{"type":"history","channel":"general","before":<id or null>}` for up
//! to 50 messages older than `before`, and `{"type":"send","channel":..,"text":..,"blocks":..,"file":..}`
//! (`blocks` is the composer's value and `file` is `{name,size,type,url}`, both kept as is).
//! Files go over plain HTTP on the same port: `PUT /files` stores the body (up to 10 MB) and
//! answers `{"url":..}`, and `GET` on that URL serves it back.
//! The server sends `{"type":"channels",..}` on connect, `{"type":"history",..}` in answer,
//! and `{"type":"message",..}` to everyone for each new message.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};
use tungstenite::Message;

const PAGE: usize = 50;
const MAX_FILE: usize = 10 << 20;
const PEOPLE: [&str; 6] = ["ana", "ben", "chen", "dara", "eli", "fay"];
const WORDS: &str = "the build is green again can someone review the new sidebar I pushed a fix for \
    scrolling lunch at noon does anyone know why the tests are slow today let's ship it on friday \
    the design review moved to three looks good to me";

struct Channel {
    id: &'static str,
    messages: Vec<Value>,
}

#[derive(Default)]
struct State {
    channels: Vec<Channel>,
    clients: Vec<Sender<String>>,
    next_id: u64,
    /// Uploaded files: content type and bytes, by index.
    files: Vec<(String, Vec<u8>)>,
}

impl State {
    fn post(&mut self, channel: &str, user: &str, text: &str, file: Option<&Value>, blocks: Option<&Value>) {
        self.next_id += 1;
        let message = json!({ "id": self.next_id, "user": user, "text": text, "file": file, "blocks": blocks, "time": self.next_id * 61 });
        if let Some(c) = self.channels.iter_mut().find(|c| c.id == channel) {
            c.messages.push(message.clone());
        }
        let event = json!({ "type": "message", "channel": channel, "message": message }).to_string();
        self.clients.retain(|c| c.send(event.clone()).is_ok());
    }
}

/// Seeded text, the same on every run.
fn sentence(n: usize) -> String {
    let words: Vec<&str> = WORDS.split(' ').filter(|w| !w.is_empty()).collect();
    let len = 4 + n * 7 % 14;
    (0..len).map(|i| words[(n * 13 + i * 5) % words.len()]).collect::<Vec<_>>().join(" ")
}

/// Starts the server on a free local port and returns its `ws://` URL.
pub fn start() -> String {
    let mut state = State::default();
    for (id, count) in [("general", 10_000), ("random", 200), ("design", 30)] {
        state.channels.push(Channel { id, messages: vec![] });
        for n in 0..count {
            state.post(id, PEOPLE[n % PEOPLE.len()], &format!("{} #{n}", sentence(n)), None, None);
        }
    }
    let state = Arc::new(Mutex::new(state));
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind a local port");
    let addr = listener.local_addr().unwrap();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let state = state.clone();
            thread::spawn(move || serve(stream, &state, &format!("http://{addr}")));
        }
    });
    format!("ws://{addr}")
}

fn serve(stream: TcpStream, state: &Arc<Mutex<State>>, origin: &str) {
    let mut head = [0u8; 2048];
    let n = stream.peek(&mut head).unwrap_or(0);
    // ponytail: a client sends its whole upgrade request at once, so one peek tells WebSocket from HTTP
    if !String::from_utf8_lossy(&head[..n]).to_ascii_lowercase().contains("upgrade: websocket") {
        return http(stream, state, origin);
    }
    let Ok(mut ws) = tungstenite::accept(stream) else { return };
    // ponytail: reads time out every 10 ms so one thread can also send broadcasts
    let _ = ws.get_ref().set_read_timeout(Some(Duration::from_millis(10)));
    let (tx, rx) = mpsc::channel();
    {
        let mut s = state.lock().unwrap();
        s.clients.push(tx);
        let channels: Vec<Value> = s.channels.iter().map(|c| json!({ "id": c.id, "count": c.messages.len() })).collect();
        let people: Vec<&str> = PEOPLE.to_vec();
        let _ = ws.send(Message::text(json!({ "type": "channels", "channels": channels, "people": people }).to_string()));
    }
    loop {
        while let Ok(text) = rx.try_recv() {
            if ws.send(Message::text(text)).is_err() {
                return;
            }
        }
        match ws.read() {
            Ok(Message::Text(text)) => {
                let Ok(request) = serde_json::from_str::<Value>(text.as_str()) else { continue };
                if let Some(reply) = answer(&request, state) {
                    let _ = ws.send(Message::text(reply));
                }
            }
            Ok(Message::Close(_)) => return,
            Ok(_) => {}
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {
                let _ = ws.flush();
            }
            Err(_) => return,
        }
    }
}

fn answer(request: &Value, state: &Arc<Mutex<State>>) -> Option<String> {
    let channel = request["channel"].as_str().unwrap_or("general").to_string();
    match request["type"].as_str()? {
        "history" => {
            let s = state.lock().unwrap();
            let messages = &s.channels.iter().find(|c| c.id == channel)?.messages;
            let before = request["before"].as_u64().unwrap_or(u64::MAX);
            let end = messages.partition_point(|m| m["id"].as_u64().unwrap_or(0) < before);
            let start = end.saturating_sub(PAGE);
            Some(json!({ "type": "history", "channel": channel, "messages": &messages[start..end], "more": start > 0 }).to_string())
        }
        "send" => {
            let text = request["text"].as_str().unwrap_or("").to_string();
            let blocks = request.get("blocks").filter(|b| b.is_array());
            let file = request.get("file").filter(|f| f["url"].is_string());
            state.lock().unwrap().post(&channel, "you", &text, file, blocks);
            if text.contains("@ana") {
                let state = state.clone();
                thread::spawn(move || {
                    thread::sleep(Duration::from_millis(300));
                    state.lock().unwrap().post(&channel, "ana", "On it! I'll take a look after lunch.", None, None);
                });
            }
            None
        }
        _ => None,
    }
}

/// `PUT /files` stores a file; `GET /files/<n>` serves it.
fn http(mut stream: TcpStream, state: &Arc<Mutex<State>>, origin: &str) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut line = String::new();
    let _ = reader.read_line(&mut line);
    let mut parts = line.split_whitespace();
    let (method, path) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let (mut length, mut kind) = (0, String::from("application/octet-stream"));
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h).unwrap_or(0) == 0 || h.trim().is_empty() {
            break;
        }
        let (k, v) = h.split_once(':').unwrap_or((&h, ""));
        match k.trim().to_ascii_lowercase().as_str() {
            "content-length" => length = v.trim().parse().unwrap_or(0),
            "content-type" => kind = v.trim().to_string(),
            _ => {}
        }
    }
    let (status, kind, body) = match (method, path) {
        ("PUT" | "POST", "/files") if length > MAX_FILE => ("413 Payload Too Large", "application/json".into(), br#"{"error":"Files can be up to 10 MB."}"#.to_vec()),
        ("PUT" | "POST", "/files") => {
            let mut bytes = vec![0; length];
            if reader.read_exact(&mut bytes).is_err() {
                return;
            }
            let mut s = state.lock().unwrap();
            s.files.push((kind, bytes));
            let url = format!("{origin}/files/{}", s.files.len() - 1);
            ("200 OK", "application/json".into(), json!({ "url": url }).to_string().into_bytes())
        }
        ("GET", _) => {
            let n = path.strip_prefix("/files/").and_then(|n| n.parse::<usize>().ok());
            match n.and_then(|n| state.lock().unwrap().files.get(n).cloned()) {
                Some((kind, bytes)) => ("200 OK", kind, bytes),
                None => ("404 Not Found", "text/plain".into(), b"not found".to_vec()),
            }
        }
        _ => ("405 Method Not Allowed", "text/plain".into(), vec![]),
    };
    let head = format!("HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
    let _ = stream.write_all(head.as_bytes()).and_then(|_| stream.write_all(&body));
}
