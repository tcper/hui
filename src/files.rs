use blitz_traits::net::{Bytes, NetHandler, NetProvider, Request};
use rquickjs::loader::{ImportAttributes, Loader, Resolver};
use rquickjs::{Ctx, Error, Module, module::Declared};
use std::{fs, path::PathBuf, sync::Arc};

pub const BASE_URL: &str = "hui://app/";

pub enum Files {
    Dir(PathBuf),
    Embedded(Vec<(String, String)>),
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
        }
    }
}

/// Resolves `name` against the directory of `base`, both relative to the app root.
pub fn normalize(base: &str, name: &str) -> String {
    let name = name.strip_prefix(BASE_URL).unwrap_or(name);
    let name = name.split(['?', '#']).next().unwrap_or("");
    let mut parts: Vec<&str> = if name.starts_with('/') {
        vec![]
    } else {
        base.split('/').collect::<Vec<_>>()[..base.split('/').count().saturating_sub(1)].to_vec()
    };
    for seg in name.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

pub struct FileProvider(pub Arc<Files>);

impl NetProvider for FileProvider {
    fn fetch(&self, _doc_id: usize, request: Request, handler: Box<dyn NetHandler>) {
        let url = request.url.to_string();
        match url.strip_prefix(BASE_URL) {
            Some(path) => match self.0.read_bytes(path) {
                Ok(bytes) => handler.bytes(url, Bytes::from(bytes)),
                Err(e) => handler.error(url, e),
            },
            None => handler.error(url, "only files inside the app can be loaded".into()),
        }
    }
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
    fn normalize_resolves_relative_root_and_url_paths() {
        assert_eq!(normalize("", "main.js"), "main.js");
        assert_eq!(normalize("src/app.js", "./util.js"), "src/util.js");
        assert_eq!(normalize("src/app.js", "../lib/x.js"), "lib/x.js");
        assert_eq!(normalize("src/app.js", "/assets/i.js"), "assets/i.js");
        assert_eq!(normalize("", "hui://app/assets/index.css?v=2"), "assets/index.css");
    }
}
