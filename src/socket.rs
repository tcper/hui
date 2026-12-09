//! `WebSocket` and `EventSource` for pages. Each connection runs on its own thread and sends
//! what happens to the page through the bridge, ringing the bell so the window wakes up.

use std::io::{BufRead, BufReader, ErrorKind};
use std::net::TcpStream;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tungstenite::client::IntoClientRequest;
use tungstenite::protocol::CloseFrame;
use tungstenite::protocol::frame::coding::CloseCode;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Error, Message};

use crate::dom::{Inbound, ring};

type Bell = Option<futures::channel::mpsc::UnboundedSender<()>>;

/// Something that happened on a connection, for the page.
pub enum SocketEvent {
    /// Connected, with the subprotocol the server chose.
    Open(String),
    Text(String),
    Binary(Vec<u8>),
    /// A server-sent event: its type, data and id.
    Sse { kind: String, data: String, id: String },
    /// The connection failed or dropped; an `EventSource` tries again after this.
    Error(String),
    Closed { code: u16, reason: String, clean: bool },
}

/// What the page asks a `WebSocket` to do.
pub enum Outgoing {
    Text(String),
    Binary(Vec<u8>),
    Close(u16, String),
}

fn post(tx: &Sender<Inbound>, bell: &Bell, id: u32, event: SocketEvent) {
    let _ = tx.send(Inbound::Socket { id, event });
    ring(bell);
}

/// Opens a WebSocket on a new thread. Dropping the returned sender closes it.
pub fn open_websocket(id: u32, url: String, protocols: Vec<String>, tx: Sender<Inbound>, bell: Bell) -> Sender<Outgoing> {
    let (out_tx, out_rx) = mpsc::channel();
    std::thread::spawn(move || {
        let (code, reason, clean) = match run_websocket(id, &url, &protocols, out_rx, &tx, &bell) {
            Ok(closed) => closed,
            Err(e) => {
                post(&tx, &bell, id, SocketEvent::Error(e));
                (1006, String::new(), false)
            }
        };
        post(&tx, &bell, id, SocketEvent::Closed { code, reason, clean });
    });
    out_tx
}

fn run_websocket(id: u32, url: &str, protocols: &[String], out: Receiver<Outgoing>, tx: &Sender<Inbound>, bell: &Bell) -> Result<(u16, String, bool), String> {
    let mut request = url.into_client_request().map_err(|e| e.to_string())?;
    if !protocols.is_empty() {
        request.headers_mut().insert("Sec-WebSocket-Protocol", protocols.join(", ").parse().map_err(|_| "bad protocol name")?);
    }
    let (mut ws, response) = tungstenite::connect(request).map_err(|e| e.to_string())?;
    // ponytail: reads time out every 10 ms so this one thread can also send; split reader and
    // writer threads if a socket ever needs lower send latency.
    let tcp: &TcpStream = match ws.get_ref() {
        MaybeTlsStream::Plain(s) => s,
        MaybeTlsStream::Rustls(s) => s.get_ref(),
        _ => return Err("unsupported stream".into()),
    };
    tcp.set_read_timeout(Some(Duration::from_millis(10))).map_err(|e| e.to_string())?;
    let protocol = response.headers().get("Sec-WebSocket-Protocol").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    post(tx, bell, id, SocketEvent::Open(protocol));
    // Set once either side starts the closing handshake; after that, the connection
    // dropping (servers often skip the TLS close) still counts as a clean close.
    let mut closing: Option<(u16, String)> = None;
    loop {
        loop {
            let sent = match out.try_recv() {
                Ok(Outgoing::Text(t)) => ws.send(Message::text(t)),
                Ok(Outgoing::Binary(b)) => ws.send(Message::binary(b)),
                Ok(Outgoing::Close(code, reason)) => {
                    closing.get_or_insert((code, reason.clone()));
                    ws.close(Some(CloseFrame { code: CloseCode::from(code), reason: reason.into() }))
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    let _ = ws.close(None);
                    return Ok((1001, String::new(), true));
                }
            };
            match sent {
                Ok(()) | Err(Error::ConnectionClosed | Error::AlreadyClosed) => {}
                Err(e) => return Err(e.to_string()),
            }
        }
        match ws.read() {
            Ok(Message::Text(t)) => post(tx, bell, id, SocketEvent::Text(t.as_str().to_string())),
            Ok(Message::Binary(b)) => post(tx, bell, id, SocketEvent::Binary(b.to_vec())),
            Ok(Message::Close(frame)) => {
                closing = Some(frame.map_or((1005, String::new()), |f| (f.code.into(), f.reason.as_str().to_string())));
            }
            Ok(_) => {}
            Err(Error::Io(e)) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                let _ = ws.flush();
            }
            Err(e) => match closing {
                Some((code, reason)) => return Ok((code, reason, true)),
                None if matches!(e, Error::ConnectionClosed | Error::AlreadyClosed) => return Ok((1005, String::new(), true)),
                None => return Err(e.to_string()),
            },
        }
    }
}

/// Opens an `EventSource` on a new thread. It reconnects after drops until `stop` is set.
pub fn open_event_source(id: u32, url: String, stop: Arc<AtomicBool>, tx: Sender<Inbound>, bell: Bell) {
    std::thread::spawn(move || {
        let mut last_id = String::new();
        let mut retry = Duration::from_secs(3);
        while !stop.load(Ordering::Relaxed) {
            let mut request = ureq::get(&url).header("Accept", "text/event-stream").header("Cache-Control", "no-cache");
            if !last_id.is_empty() {
                request = request.header("Last-Event-ID", &last_id);
            }
            let response = match request.call() {
                Ok(r) => r,
                Err(ureq::Error::StatusCode(code)) => return fail(&tx, &bell, id, format!("HTTP {code}")),
                Err(e) => {
                    post(&tx, &bell, id, SocketEvent::Error(e.to_string()));
                    std::thread::sleep(retry);
                    continue;
                }
            };
            let kind = response.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("");
            if !kind.starts_with("text/event-stream") {
                return fail(&tx, &bell, id, format!("not an event stream: {kind}"));
            }
            post(&tx, &bell, id, SocketEvent::Open(String::new()));
            let (mut kind, mut data) = (String::new(), String::new());
            for line in BufReader::new(response.into_body().into_reader()).lines() {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                let Ok(line) = line else { break };
                if line.is_empty() {
                    if !data.is_empty() {
                        data.pop();
                        let kind = if kind.is_empty() { "message".to_string() } else { std::mem::take(&mut kind) };
                        post(&tx, &bell, id, SocketEvent::Sse { kind, data: std::mem::take(&mut data), id: last_id.clone() });
                    }
                    kind.clear();
                    continue;
                }
                let (field, value) = line.split_once(':').map_or((line.as_str(), ""), |(f, v)| (f, v.strip_prefix(' ').unwrap_or(v)));
                match field {
                    "data" => {
                        data.push_str(value);
                        data.push('\n');
                    }
                    "event" => kind = value.to_string(),
                    "id" if !value.contains('\0') => last_id = value.to_string(),
                    "retry" => retry = value.parse().map(Duration::from_millis).unwrap_or(retry),
                    _ => {}
                }
            }
            if stop.load(Ordering::Relaxed) {
                return;
            }
            post(&tx, &bell, id, SocketEvent::Error("connection lost".into()));
            std::thread::sleep(retry);
        }
    });
}

/// Gives up for good: the page sees `readyState` CLOSED, then an `error` event.
fn fail(tx: &Sender<Inbound>, bell: &Bell, id: u32, why: String) {
    post(tx, bell, id, SocketEvent::Closed { code: 0, reason: why, clean: false });
}
