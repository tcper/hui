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
        ["run"] => hui::run("."),
        ["run", dir] => hui::run(dir),
        _ => {
            eprintln!("usage:\n  hui create <name>\n  hui run [dir]");
            exit(2);
        }
    }
}
