//! A hui app that calls Rust: `cargo run --example native`.

use std::{thread, time::Duration};

#[derive(serde::Serialize)]
struct System {
    os: &'static str,
    arch: &'static str,
    cpus: usize,
    dir: String,
}

fn main() {
    let app = hui::App::new(include_str!("ui/index.html")).file("main.js", include_str!("ui/main.js"));
    let events = app.emitter();
    app.command("system", |_: ()| {
        hui::Json(System {
            os: std::env::consts::OS,
            arch: std::env::consts::ARCH,
            cpus: thread::available_parallelism().map_or(1, |n| n.get()),
            dir: std::env::current_dir().map(|d| d.display().to_string()).unwrap_or_default(),
        })
    })
    .command("list", |dir: String| {
        let mut names: Vec<String> = std::fs::read_dir(dir)?.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        Ok::<_, std::io::Error>(names)
    })
    .command("work", move |steps: u32| {
        for done in 1..=steps {
            thread::sleep(Duration::from_millis(150));
            events.emit("progress", (done, steps));
        }
        format!("Finished {steps} steps on a Rust thread")
    })
    .run();
}
