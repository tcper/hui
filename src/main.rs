use std::process::exit;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[1..] {
        ["create", name] => match hui::create(name) {
            Ok(()) => println!("Created {name}\n\n  cd {name}\n  hui run"),
            Err(e) => {
                eprintln!("{e}");
                exit(1);
            }
        },
        #[cfg(feature = "screenshot")]
        ["shot", input, output] | ["shot", input, output, _] => {
            let (w, h) = args.get(4).and_then(|s| s.split_once('x')).map_or((1024.0, 768.0), |(w, h)| {
                (w.parse().unwrap_or(1024.0), h.parse().unwrap_or(768.0))
            });
            match hui::screenshot(input, w, h).and_then(|img| img.save(output).map_err(|e| e.to_string())) {
                Ok(()) => println!("Saved {output}"),
                Err(e) => {
                    eprintln!("{e}");
                    exit(1);
                }
            }
        }
        [] if hui::run_bundled() => {}
        ["bundle", dir] | ["bundle", dir, _] => match hui::bundle(dir, args.get(3).copied().unwrap_or(".")) {
            Ok(app) => println!("Created {}", app.display()),
            Err(e) => {
                eprintln!("{e}");
                exit(1);
            }
        },
        ["dev"] => hui::dev("."),
        ["dev", dir] => hui::dev(dir),
        ["run"] => hui::run("."),
        ["run", dir] => hui::run(dir),
        _ => {
            eprintln!("usage:\n  hui create <name>\n  hui run [dir]\n  hui dev [dir]                                      (reloads on change, F12 inspects)\n  hui bundle <dir> [out]                             (makes <title>.app from a built front end)\n  hui shot <dir|file.html> <out.png> [WIDTHxHEIGHT]   (with --features screenshot)");
            exit(2);
        }
    }
}
