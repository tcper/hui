use super::tests::js;
use super::*;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::Receiver;

struct Got {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

/// A one-thread HTTP server: records each request and answers `/bytes` with bytes 0..=255,
/// `/pic.svg` with a 37x11 picture, and anything else with `{"size": <request body length>}`.
fn server() -> (String, Receiver<Got>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let mut parts = line.split_whitespace();
            let (method, path) = (parts.next().unwrap_or("").to_string(), parts.next().unwrap_or("").to_string());
            let mut headers = HashMap::new();
            loop {
                let mut h = String::new();
                reader.read_line(&mut h).unwrap();
                let h = h.trim_end();
                if h.is_empty() {
                    break;
                }
                let (k, v) = h.split_once(':').unwrap();
                headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
            }
            let mut body = vec![];
            if let Some(n) = headers.get("content-length") {
                body.resize(n.parse().unwrap(), 0);
                reader.read_exact(&mut body).unwrap();
            } else if headers.get("transfer-encoding").is_some_and(|t| t.contains("chunked")) {
                loop {
                    let mut size = String::new();
                    reader.read_line(&mut size).unwrap();
                    let n = usize::from_str_radix(size.trim(), 16).unwrap();
                    let mut chunk = vec![0; n + 2];
                    reader.read_exact(&mut chunk).unwrap();
                    if n == 0 {
                        break;
                    }
                    body.extend_from_slice(&chunk[..n]);
                }
            }
            let (kind, reply): (&str, Vec<u8>) = if path == "/bytes" {
                ("application/octet-stream", (0..=255u8).collect())
            } else if path == "/pic.svg" {
                ("image/svg+xml", br#"<svg xmlns="http://www.w3.org/2000/svg" width="37" height="11"><rect width="37" height="11" fill="red"/></svg>"#.to_vec())
            } else {
                ("application/json", format!(r#"{{"size":{}}}"#, body.len()).into_bytes())
            };
            let head = format!("HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", reply.len());
            stream.write_all(head.as_bytes()).unwrap();
            stream.write_all(&reply).unwrap();
            tx.send(Got { method, path, headers, body }).unwrap();
        }
    });
    (url, rx)
}

fn wait(page: &mut Page, expr: &str) -> String {
    let end = Instant::now() + Duration::from_secs(10);
    while js(page, &format!("String({expr} !== undefined)")) != "true" && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(5));
        page.tick();
    }
    assert!(page.errors.is_empty(), "{:?}", page.errors);
    js(page, &format!("JSON.stringify({expr})"))
}

/// The parts of a multipart body: (headers block, content).
fn multipart(body: &[u8], boundary: &str) -> Vec<(String, Vec<u8>)> {
    let delim = format!("--{boundary}");
    let mut out = vec![];
    let mut rest = body;
    let find = |hay: &[u8], needle: &[u8]| hay.windows(needle.len()).position(|w| w == needle);
    assert!(rest.starts_with(delim.as_bytes()), "body starts with the boundary");
    loop {
        rest = &rest[delim.len()..];
        if rest.starts_with(b"--") {
            assert_eq!(&rest[2..], b"\r\n", "body ends with the closing boundary");
            return out;
        }
        rest = &rest[2..];
        let end = find(rest, format!("\r\n{delim}").as_bytes()).expect("part ends with a boundary");
        let part = &rest[..end];
        let split = find(part, b"\r\n\r\n").unwrap();
        out.push((String::from_utf8(part[..split].to_vec()).unwrap(), part[split + 4..].to_vec()));
        rest = &rest[end + 2..];
    }
}

fn pattern(n: usize) -> Vec<u8> {
    (0..n).map(|i| (i * 7 % 256) as u8).collect()
}

#[test]
fn fetch_uploads_form_data_as_multipart_with_files() {
    let (url, rx) = server();
    let dir = std::env::temp_dir().join(format!("hui-upload-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let big = dir.join("big.bin");
    std::fs::write(&big, pattern(300_000)).unwrap();
    let mut page = Page::load(r#"<input type="file" id="f">"#, Files::Embedded(vec![]), "test").unwrap();
    let input = page.doc.borrow().get_element_by_id("f").unwrap();
    page.choose_files(input, vec![big.clone()]);
    page.eval(
        "up",
        &format!(
            r#"const fd = new FormData();
            fd.append("title", "héllo");
            fd.append("raw", new Blob([new Uint8Array([0, 1, 2, 255])], {{ type: "application/octet-stream" }}), "raw.bin");
            fd.append("note", new File(["hi"], "n.txt", {{ type: "text/plain" }}));
            fd.append("doc", document.getElementById("f").files[0]);
            fetch("{url}/up", {{ method: "POST", body: fd }}).then((r) => r.json()).then((j) => (window.done = j.size));"#
        ),
    );
    let size = wait(&mut page, "window.done");
    let got = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!((got.method.as_str(), got.path.as_str()), ("POST", "/up"));
    let kind = &got.headers["content-type"];
    let boundary = kind.strip_prefix("multipart/form-data; boundary=").unwrap_or_else(|| panic!("content-type {kind}"));
    assert_eq!(got.headers.get("content-length").map(String::as_str), Some(got.body.len().to_string().as_str()));
    assert_eq!(size, got.body.len().to_string());
    let parts = multipart(&got.body, boundary);
    assert_eq!(parts.len(), 4);
    assert_eq!(parts[0], ("Content-Disposition: form-data; name=\"title\"".into(), "héllo".as_bytes().to_vec()));
    assert_eq!(
        parts[1],
        ("Content-Disposition: form-data; name=\"raw\"; filename=\"raw.bin\"\r\nContent-Type: application/octet-stream".into(), vec![0, 1, 2, 255])
    );
    assert_eq!(parts[2], ("Content-Disposition: form-data; name=\"note\"; filename=\"n.txt\"\r\nContent-Type: text/plain".into(), b"hi".to_vec()));
    assert_eq!(parts[3].0, "Content-Disposition: form-data; name=\"doc\"; filename=\"big.bin\"\r\nContent-Type: application/octet-stream");
    assert!(parts[3].1 == pattern(300_000), "the picked file arrives byte for byte");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn fetch_sends_blobs_buffers_and_text_with_their_types() {
    let (url, rx) = server();
    let mut page = Page::load("<p></p>", Files::Embedded(vec![]), "test").unwrap();
    page.eval(
        "up",
        &format!(
            r#"window.n = 0;
            const send = (body, headers) => fetch("{url}/up", {{ method: "PUT", body, headers }}).then(() => window.n++);
            (async () => {{
              await send(new Blob([new Uint8Array([137, 80, 78, 71, 0, 255])], {{ type: "image/png" }}));
              await send(new Uint8Array([9, 8, 7, 6]).buffer);
              await send(new Uint8Array([1, 2, 3, 4, 5]).subarray(1, 3));
              await send("héllo");
              await send(new URLSearchParams({{ a: "1 2", b: "é" }}));
              await send(new Blob(["x"], {{ type: "image/png" }}), {{ "Content-Type": "application/x-mine" }});
              window.done = n;
            }})();"#
        ),
    );
    assert_eq!(wait(&mut page, "window.done"), "6");
    let got: Vec<Got> = (0..6).map(|_| rx.recv_timeout(Duration::from_secs(5)).unwrap()).collect();
    let kind = |g: &Got| g.headers.get("content-type").cloned().unwrap_or_default();
    assert_eq!((kind(&got[0]), got[0].body.clone()), ("image/png".into(), vec![137, 80, 78, 71, 0, 255]));
    assert_eq!((kind(&got[1]), got[1].body.clone()), ("".into(), vec![9, 8, 7, 6]));
    assert_eq!(got[2].body, vec![2, 3], "a view sends only its own bytes");
    assert_eq!((kind(&got[3]), got[3].body.clone()), ("text/plain;charset=UTF-8".into(), "héllo".as_bytes().to_vec()));
    assert_eq!((kind(&got[4]), got[4].body.clone()), ("application/x-www-form-urlencoded;charset=UTF-8".into(), b"a=1+2&b=%C3%A9".to_vec()));
    assert_eq!(kind(&got[5]), "application/x-mine", "the page's own content type wins");
}

#[test]
fn fetch_reads_binary_responses_as_bytes() {
    let (url, _rx) = server();
    let mut page = Page::load("<p></p>", Files::Embedded(vec![]), "test").unwrap();
    page.eval(
        "get",
        &format!(
            r#"(async () => {{
              const a = new Uint8Array(await (await fetch("{url}/bytes")).arrayBuffer());
              const b = await (await fetch("{url}/bytes")).blob();
              const c = await (await fetch("{url}/bytes")).bytes();
              window.done = [a.length, a[0], a[128], a[255], b.size, b.type, (await b.bytes())[200], c[255]];
            }})();"#
        ),
    );
    assert_eq!(wait(&mut page, "window.done"), r#"[256,0,128,255,256,"application/octet-stream",200,255]"#);
}

#[test]
fn xhr_uploads_with_progress_and_reads_typed_responses() {
    let (url, rx) = server();
    let mut page = Page::load("<p></p>", Files::Embedded(vec![]), "test").unwrap();
    page.eval(
        "xhr",
        &format!(
            r#"window.progress = [];
            window.events = [];
            const xhr = new XMLHttpRequest();
            xhr.upload.onprogress = (e) => progress.push([e.loaded, e.total, e.lengthComputable]);
            xhr.upload.addEventListener("load", () => events.push("upload load"));
            xhr.onreadystatechange = () => events.push("state " + xhr.readyState);
            xhr.onload = () => {{
              events.push("load");
              const bin = new XMLHttpRequest();
              bin.open("GET", "{url}/bytes");
              bin.responseType = "arraybuffer";
              bin.onload = () => (window.done = [xhr.status, xhr.response.size, xhr.getResponseHeader("Content-Type"), new Uint8Array(bin.response)[255], bin.response.byteLength]);
              bin.send();
            }};
            xhr.open("POST", "{url}/up");
            xhr.responseType = "json";
            xhr.setRequestHeader("X-Test", "1");
            xhr.send(new Blob([new Uint8Array(2000000)]));"#
        ),
    );
    assert_eq!(wait(&mut page, "window.done"), r#"[200,2000000,"application/json",255,256]"#);
    let got = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!((got.body.len(), got.headers.get("x-test").map(String::as_str)), (2_000_000, Some("1")));
    let progress: Vec<(u64, u64, bool)> = serde_json::from_str(&js(&page, "JSON.stringify(progress)")).unwrap();
    assert!(progress.len() >= 2, "progress is reported while uploading: {progress:?}");
    assert!(progress.windows(2).all(|w| w[0].0 <= w[1].0), "{progress:?}");
    assert!(progress.iter().all(|p| p.1 == 2_000_000 && p.2), "{progress:?}");
    assert_eq!(progress.last().unwrap().0, 2_000_000);
    let events = js(&page, "events.join(',')");
    assert!(events.starts_with("state 1,"), "{events}");
    assert!(events.ends_with("upload load,state 2,state 3,state 4,load"), "{events}");
}

#[test]
fn images_load_from_http_urls() {
    let (url, _rx) = server();
    let mut page = Page::load(&format!(r#"<img id="pic" src="{url}/pic.svg">"#), Files::Embedded(vec![]), "test").unwrap();
    let end = Instant::now() + Duration::from_secs(10);
    while js(&page, "document.getElementById('pic').getBoundingClientRect().width") != "37" && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(5));
        page.tick();
        page.resolve();
    }
    assert_eq!(js(&page, "document.getElementById('pic').getBoundingClientRect().width"), "37");
}
