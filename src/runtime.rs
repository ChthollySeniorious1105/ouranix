//! Portable runtime data is independent of the caller's working directory.
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const BUNDLED_DATA: &[(&str, &[u8])] = &[
    (
        "atlas_meta.json",
        include_bytes!("../assets/atlas_meta.json"),
    ),
    (
        "overworld_1.21.11_template.json",
        include_bytes!("../assets/overworld_1.21.11_template.json"),
    ),
    (
        "block_affordances.json",
        include_bytes!("../assets/block_affordances.json"),
    ),
    (
        "builtin_details_pack.json",
        include_bytes!("../assets/builtin_details_pack.json"),
    ),
];

fn source_root(path: &Path) -> bool {
    path.join("Cargo.toml").is_file()
        && path.join("src/main.rs").is_file()
        && path.join("assets/atlas_meta.json").is_file()
}

fn select_data_dir(
    exe: &Path,
    cwd: &Path,
    explicit: Option<PathBuf>,
    development: bool,
) -> PathBuf {
    if let Some(path) = explicit {
        return if path.is_absolute() {
            path
        } else {
            cwd.join(path)
        };
    }
    if development && let Some(root) = exe.ancestors().skip(1).find(|path| source_root(path)) {
        return root.to_path_buf();
    }
    exe.parent().unwrap_or(cwd).to_path_buf()
}

pub fn resolve_data_dir(explicit: Option<PathBuf>) -> io::Result<PathBuf> {
    let explicit = explicit.or_else(|| {
        std::env::var_os("OURANIX_DATA_DIR")
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
    });
    Ok(select_data_dir(
        &std::env::current_exe()?,
        &std::env::current_dir()?,
        explicit,
        cfg!(debug_assertions),
    ))
}

/// Seed only missing clean-room metadata; never overwrite local data or cache.
pub fn prepare_data_dir(root: &Path) -> io::Result<()> {
    for dir in [
        "assets",
        "projects",
        "exports",
        "mods",
        "library",
        "resourcepacks",
        "client_jars",
    ] {
        fs::create_dir_all(root.join(dir))?;
    }
    for (name, bytes) in BUNDLED_DATA {
        let path = root.join("assets").join(name);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                if let Err(error) = file.write_all(bytes) {
                    drop(file);
                    let _ = fs::remove_file(path);
                    return Err(error);
                }
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists && path.is_file() => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_root_never_follows_the_launch_directory() {
        let base = std::env::temp_dir().join("ouranix_path_selection");
        let exe = base.join("portable/ouranix");
        let cwd = base.join("unrelated");
        assert_eq!(
            select_data_dir(&exe, &cwd, None, false),
            base.join("portable")
        );
        assert_eq!(
            select_data_dir(&exe, &cwd, Some("data".into()), false),
            cwd.join("data")
        );
        let explicit = base.join("custom data");
        assert_eq!(
            select_data_dir(&exe, &cwd, Some(explicit.clone()), true),
            explicit
        );
    }

    #[test]
    fn metadata_is_seeded_without_overwriting_existing_files() {
        let root = std::env::temp_dir().join(format!(
            "ouranix_runtime_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        prepare_data_dir(&root).unwrap();
        for (name, bytes) in BUNDLED_DATA {
            assert_eq!(fs::read(root.join("assets").join(name)).unwrap(), *bytes);
        }
        fs::write(root.join("assets/atlas_meta.json"), "custom metadata").unwrap();
        prepare_data_dir(&root).unwrap();
        assert_eq!(
            fs::read_to_string(root.join("assets/atlas_meta.json")).unwrap(),
            "custom metadata"
        );
        assert!(!root.join("web").exists());
        fs::remove_dir_all(root).unwrap();
    }
}
