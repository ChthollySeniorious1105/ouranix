use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn collect_web_files(path: &Path, files: &mut Vec<PathBuf>) {
    let kind = fs::symlink_metadata(path)
        .unwrap_or_else(|error| panic!("Missing web asset {path:?}: {error}"))
        .file_type();
    if kind.is_dir() {
        for entry in fs::read_dir(path).expect("read web assets") {
            let entry = entry.expect("read web entry");
            if !entry.file_name().to_string_lossy().starts_with('.') {
                collect_web_files(&entry.path(), files);
            }
        }
    } else if kind.is_file() {
        files.push(path.to_path_buf());
    } else {
        panic!("Web assets must be regular files, not symlinks: {path:?}");
    }
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let mut source =
        String::from("fn embedded_asset(path: &str) -> Option<&'static [u8]> {\nmatch path {\n");
    if env::var_os("CARGO_FEATURE_EMBED_WEB").is_some() {
        let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest directory"));
        let web = root.join("web");
        let mut files = Vec::new();
        // Cargo watches directories recursively. Watch the runtime roots, not TS sources or Vite caches.
        for name in ["index.html", "manual.html", "studio.css", "js", "vendor"] {
            println!("cargo:rerun-if-changed=web/{name}");
            collect_web_files(&web.join(name), &mut files);
        }
        files.sort();
        for file in files {
            let name = file
                .strip_prefix(&web)
                .unwrap()
                .to_str()
                .expect("UTF-8 web filename")
                .replace('\\', "/");
            source.push_str(&format!(
                "{name:?} => Some(include_bytes!(concat!(env!(\"CARGO_MANIFEST_DIR\"), {relative:?}))),\n",
                relative = format!("/web/{name}")
            ));
        }
    }
    source.push_str("_ => None,\n}\n}\n");
    let output = PathBuf::from(env::var_os("OUT_DIR").expect("build output directory"));
    fs::write(output.join("web_assets.rs"), source).expect("generate embedded web assets");
}
