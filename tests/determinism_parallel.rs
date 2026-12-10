//! Parallel Determinism Integration Proof (`RAYON_NUM_THREADS=1` vs `16`).
//!
//! Spawns two isolated `ouranix replay` child processes with 1 Rayon thread vs 16 Rayon threads
//! on the exact same `.recipe.json` and verifies:
//!   1. Identical `voxel_sha256` (order-independent cryptographic digest of every voxel spec,
//!      biome, block entity, and named part).
//!   2. Identical exported `.litematic` and `.schem` decoded worlds (re-imported & re-hashed).
//!   3. Identical deterministic `audit_craft` verdicts and metrics.

use ouranix::import_world::{ImportOptions, import_schematic_bytes};
use ouranix::recipe::compute_world_voxel_sha256;
use ouranix::world::World;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn run_replay_with_threads(
    recipe_path: &Path,
    out_dir: &Path,
    data_dir: &Path,
    rayon_threads: usize,
) -> Value {
    let bin = env!("CARGO_BIN_EXE_ouranix");
    let out = Command::new(bin)
        .env("RAYON_NUM_THREADS", rayon_threads.to_string())
        .env("OURANIX_NO_AUTO_MC_JAR", "1")
        .env("OURANIX_DATA_DIR", data_dir)
        .args([
            "replay",
            &recipe_path.to_string_lossy(),
            "--audit",
            "--no-gpu",
            "--export",
            "litematic",
            "--export",
            "schem",
            "--out",
            &out_dir.to_string_lossy(),
            "--json",
        ])
        .output()
        .expect("spawn ouranix replay");

    assert!(
        out.status.success(),
        "ouranix replay (RAYON_NUM_THREADS={rayon_threads}) failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    serde_json::from_str(&stdout).unwrap_or_else(|e| {
        panic!("Invalid JSON from replay ({rayon_threads}t): {e}\nraw:\n{stdout}")
    })
}

fn exported_path(rep: &Value, fmt: &str) -> PathBuf {
    let files = rep["exported_files"]
        .as_array()
        .expect("exported_files array");
    for entry in files {
        if entry["format"].as_str() == Some(fmt)
            && let Some(p) = entry["result"]["saved_path"]
                .as_str()
                .or_else(|| entry["result"]["path"].as_str())
                .or_else(|| entry["path"].as_str())
        {
            return PathBuf::from(p);
        }
    }
    panic!("Could not locate exported '{fmt}' path in {rep}");
}

fn hash_reimported_schematic(path: &Path, fmt_hint: &str) -> (usize, String) {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let bytes = fs::read(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let mut w = World::new_with_auto_mc_jar(&assets, false);
    let _rep = import_schematic_bytes(&mut w, &bytes, fmt_hint, &ImportOptions::default())
        .unwrap_or_else(|e| panic!("re-import {} ({fmt_hint}): {e}", path.display()));
    let nb = w.info().non_air_blocks;
    (nb, compute_world_voxel_sha256(&w))
}

#[test]
fn rayon_1_vs_16_threads_produces_bit_identical_world_and_exports() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let recipe = root.join("examples").join("jiangnan_pavilion.recipe.json");
    assert!(recipe.is_file(), "Missing {}", recipe.display());

    let tmp = std::env::temp_dir().join(format!(
        "ouranix_det_parallel_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let dir_1t = tmp.join("run_1t");
    let dir_16t = tmp.join("run_16t");
    let data_1t = tmp.join("data_1t");
    let data_16t = tmp.join("data_16t");
    for d in [&dir_1t, &dir_16t, &data_1t, &data_16t] {
        fs::create_dir_all(d).expect("mkdir");
    }

    let rep_1 = run_replay_with_threads(&recipe, &dir_1t, &data_1t, 1);
    let rep_16 = run_replay_with_threads(&recipe, &dir_16t, &data_16t, 16);

    assert_eq!(rep_1["ok"], Value::Bool(true), "1t replay: {rep_1}");
    assert_eq!(rep_16["ok"], Value::Bool(true), "16t replay: {rep_16}");
    assert_eq!(rep_1["audit"]["verdict"], Value::String("PASS".to_string()));
    assert_eq!(
        rep_16["audit"]["verdict"],
        Value::String("PASS".to_string())
    );
    assert_eq!(rep_1["non_air_blocks"], rep_16["non_air_blocks"]);
    assert_eq!(rep_1["chunk_count"], rep_16["chunk_count"]);
    assert_eq!(rep_1["unique_states"], rep_16["unique_states"]);
    assert_eq!(rep_1["parts_count"], rep_16["parts_count"]);

    let sha_1 = rep_1["voxel_sha256"].as_str().expect("1t voxel_sha256");
    let sha_16 = rep_16["voxel_sha256"].as_str().expect("16t voxel_sha256");
    assert_eq!(sha_1.len(), 64);
    assert_eq!(
        sha_1, sha_16,
        "Parallel determinism violation: RAYON_NUM_THREADS=1 ({sha_1}) != RAYON_NUM_THREADS=16 ({sha_16})"
    );

    // Re-import exported `.litematic` and `.schem` from BOTH runs and verify identical decoded SHA-256!
    for (fmt, ext) in [("litematic", "litematic"), ("schem", "schem")] {
        let p1 = exported_path(&rep_1, fmt);
        let p16 = exported_path(&rep_16, fmt);
        let (nb1, h1) = hash_reimported_schematic(&p1, ext);
        let (nb16, h16) = hash_reimported_schematic(&p16, ext);
        assert!(nb1 > 10_000, "unexpectedly small {fmt} export: {nb1}");
        assert_eq!(nb1, nb16, "{fmt} block count diverged between 1t and 16t");
        assert_eq!(
            h1, h16,
            "{fmt} decoded voxel SHA-256 diverged between RAYON_NUM_THREADS=1 ({h1}) and 16 ({h16})"
        );
    }

    let _ = fs::remove_dir_all(&tmp);
}
