//! A Slack-style chat client: `cargo run --example chat`.
//!
//! It starts a small chat server on this machine (`server.rs`) and connects to it over
//! WebSocket: channels with long histories, a user who answers mentions, pasted and dropped
//! images, and notifications.
//!
//! Files upload to the chat server. Set `CHAT_UPLOAD_URL` to send them to another endpoint
//! instead, such as `https://httpbin.org/anything`, which echoes the bytes it received.

mod server;

fn main() {
    let url = server::start();
    hui::App::new(include_str!("ui/index.html"))
        .file("app.js", include_str!("ui/app.js"))
        .file("style.css", include_str!("ui/style.css"))
        .command("server", move |_: ()| url.clone())
        .command("upload", |_: ()| std::env::var("CHAT_UPLOAD_URL").ok())
        .run();
}
