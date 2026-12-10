use blitz_traits::net::{Bytes, NetHandler, NetProvider, Request};
use rquickjs::loader::{ImportAttributes, Loader, Resolver};
use rquickjs::{Ctx, Error, Module, module::Declared};
use std::{fs, path::PathBuf, sync::Arc};

pub const BASE_URL: &str = "hui://app/";

pub enum Files {
    Dir(PathBuf),
    Embedded(Vec<(String, String)>),
    Static(&'static include_dir::Dir<'static>),
}

impl Files {
    pub fn read(&self, path: &str) -> Result<String, String> {
        String::from_utf8(self.read_bytes(path)?).map_err(|e| format!("{path}: {e}"))
    }

    pub fn read_bytes(&self, path: &str) -> Result<Vec<u8>, String> {
        let path = normalize("", path);
        match self {
            Files::Dir(dir) => fs::read(dir.join(&path)).map_err(|e| format!("{}: {e}", dir.join(&path).display())),
            Files::Embedded(files) => files
                .iter()
                .find(|(name, _)| normalize("", name) == path)
                .map(|(_, code)| code.clone().into_bytes())
                .ok_or_else(|| format!("{path}: not embedded; add it with App::file")),
            Files::Static(dir) => dir
                .get_file(&path)
                .map(|f| f.contents().to_vec())
                .ok_or_else(|| format!("{path}: not in the embedded folder")),
        }
    }
}

/// Resolves `name` against the directory of `base`, both relative to the app root. The
/// result never leaves the app folder: `\` counts as a separator and a segment with a `:`
/// (a Windows drive) is dropped, so `C:/…` and `..\..` cannot reach other files.
pub fn normalize(base: &str, name: &str) -> String {
    let name = name.strip_prefix(BASE_URL).unwrap_or(name);
    let name = name.split(['?', '#']).next().unwrap_or("");
    let mut parts: Vec<&str> = if name.starts_with(['/', '\\']) {
        vec![]
    } else {
        base.split('/').collect::<Vec<_>>()[..base.split('/').count().saturating_sub(1)].to_vec()
    };
    for seg in name.split(['/', '\\']) {
        match seg {
            s if s.contains(':') => {}
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

/// Loads what the page asks for (images, stylesheets): app files, `data:` URLs, and `http(s)`
/// URLs, fetched on a thread that rings `bell` so the window draws what arrived.
pub struct FileProvider(pub Arc<Files>, pub Option<futures::channel::mpsc::UnboundedSender<()>>);

impl NetProvider for FileProvider {
    fn fetch(&self, _doc_id: usize, request: Request, handler: Box<dyn NetHandler>) {
        let url = request.url.to_string();
        if let Some(rest) = url.strip_prefix("data:") {
            return match decode_data_url(rest) {
                Some(bytes) => handler.bytes(url, Bytes::from(bytes)),
                None => handler.error(url, "bad data: URL".into()),
            };
        }
        if url.starts_with("http://") || url.starts_with("https://") {
            let bell = self.1.clone();
            std::thread::spawn(move || {
                let got = ureq::get(&url).call().map_err(|e| e.to_string()).and_then(|mut r| {
                    r.body_mut().with_config().limit(64 << 20).read_to_vec().map_err(|e| e.to_string())
                });
                match got {
                    Ok(bytes) => handler.bytes(url, Bytes::from(bytes)),
                    Err(e) => handler.error(url, e),
                }
                crate::dom::ring(&bell);
            });
            return;
        }
        match url.strip_prefix(BASE_URL) {
            Some(path) => match self.0.read_bytes(path) {
                Ok(bytes) => handler.bytes(url, Bytes::from(bytes)),
                Err(e) => handler.error(url, e),
            },
            None => handler.error(url, "only files inside the app can be loaded".into()),
        }
    }
}

fn decode_data_url(rest: &str) -> Option<Vec<u8>> {
    let (meta, data) = rest.split_once(',')?;
    if !meta.ends_with(";base64") {
        return Some(percent_decode(data));
    }
    let val = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' | b'-' => Some(62),
        b'/' | b'_' => Some(63),
        _ => None,
    };
    let digits: Vec<u8> = data.bytes().filter_map(val).collect();
    let mut out = Vec::with_capacity(digits.len() * 3 / 4);
    for chunk in digits.chunks(4) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, d)| n | (*d as u32) << (18 - 6 * i));
        out.extend_from_slice(&n.to_be_bytes()[1..chunk.len()]);
    }
    Some(out)
}

fn percent_decode(s: &str) -> Vec<u8> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
        match (bytes[i], hex) {
            (b'%', Some(b)) => {
                out.push(b);
                i += 3;
            }
            (b, _) => {
                out.push(b);
                i += 1;
            }
        }
    }
    out
}

pub struct ModuleLoader(pub Arc<Files>);

impl Resolver for ModuleLoader {
    fn resolve<'js>(&mut self, _: &Ctx<'js>, base: &str, name: &str, _: Option<ImportAttributes<'js>>) -> rquickjs::Result<String> {
        if !(name.starts_with("./") || name.starts_with("../") || name.starts_with('/') || name.starts_with(BASE_URL)) {
            return Err(Error::new_resolving_message(base, name, "bare imports need a bundler; use a relative path"));
        }
        Ok(normalize(base, name))
    }
}

impl Loader for ModuleLoader {
    fn load<'js>(&mut self, ctx: &Ctx<'js>, name: &str, _: Option<ImportAttributes<'js>>) -> rquickjs::Result<Module<'js, Declared>> {
        let source = self.0.read(name).map_err(|e| Error::new_loading_message(name, e))?;
        Module::declare(ctx.clone(), name, source)
    }
}

#[cfg(test)]
mod tests {
    use super::normalize;

    #[test]
    fn data_urls_decode_base64_and_plain() {
        assert_eq!(super::decode_data_url("text/plain;base64,aHVpIQ==").unwrap(), b"hui!");
        assert_eq!(super::decode_data_url("text/plain;base64,aHU=").unwrap(), b"hu");
        assert_eq!(super::decode_data_url("text/plain,abc").unwrap(), b"abc");
        assert_eq!(super::decode_data_url("image/svg+xml,%3csvg%20a='1'%3e%").unwrap(), b"<svg a='1'>%");
    }

    #[test]
    fn normalize_resolves_relative_root_and_url_paths() {
        assert_eq!(normalize("", "main.js"), "main.js");
        assert_eq!(normalize("src/app.js", "./util.js"), "src/util.js");
        assert_eq!(normalize("src/app.js", "../lib/x.js"), "lib/x.js");
        assert_eq!(normalize("src/app.js", "/assets/i.js"), "assets/i.js");
        assert_eq!(normalize("", "hui://app/assets/index.css?v=2"), "assets/index.css");
    }

    #[test]
    fn normalize_keeps_windows_paths_inside_the_app_folder() {
        assert_eq!(normalize("", "C:/Users/me/.ssh/id_rsa"), "Users/me/.ssh/id_rsa");
        assert_eq!(normalize("", r"..\..\Users\me\secret.txt"), "Users/me/secret.txt");
        assert_eq!(normalize("", r"\\server\share\x"), "server/share/x");
        assert_eq!(normalize("src/app.js", r"img\logo.png"), "src/img/logo.png");
    }
}
