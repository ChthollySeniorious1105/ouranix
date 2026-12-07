use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn collect_web_files(dir: &Path, dirs: &mut Vec<PathBuf>, files: &mut Vec<PathBuf>) {
    dirs.push(dir.to_path_buf());
    for entry in fs::read_dir(dir).expect("read web assets") {
        let entry = entry.expect("read web entry");
        let kind = entry.file_type().expect("read web file type");
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if kind.is_dir() {
            collect_web_files(&entry.path(), dirs, files);
        } else if kind.is_file() {
            files.push(entry.path());
        } else {
            panic!(
                "Web assets must be regular files, not symlinks: {:?}",
                entry.path()
            );
        }
    }
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let mut source =
        String::from("fn embedded_asset(path: &str) -> Option<&'static [u8]> {\nmatch path {\n");
    if env::var_os("CARGO_FEATURE_EMBED_WEB").is_some() {
        let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest directory"));
        let web = root.join("web");
        let mut dirs = Vec::new();
        let mut files = Vec::new();
        collect_web_files(&web, &mut dirs, &mut files);
        dirs.sort();
        files.sort();
        for dir in dirs {
            let rel = dir
                .strip_prefix(&root)
                .unwrap()
                .to_str()
                .expect("UTF-8 web dir")
                .replace('\\', "/");
            println!("cargo:rerun-if-changed={rel}");
        }
        for file in files {
            let name = file
                .strip_prefix(&web)
                .unwrap()
                .to_str()
                .expect("UTF-8 web filename")
                .replace('\\', "/");
            println!("cargo:rerun-if-changed=web/{name}");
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
