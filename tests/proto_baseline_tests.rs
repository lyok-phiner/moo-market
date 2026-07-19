use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}
fn proto_names() -> HashSet<String> {
    fs::read_dir(root().join("proto"))
        .unwrap()
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            (path.extension()?.to_str()? == "proto")
                .then(|| path.file_name().unwrap().to_string_lossy().into_owned())
        })
        .collect()
}

#[test]
fn full_proto_manifest_contains_period_rank() {
    let manifest = fs::read_to_string(root().join("docs/moomoo-proto-sha256.txt")).unwrap();
    assert!(manifest.contains("proto/Qot_GetPeriodChangeRank.proto"));
    assert!(manifest.contains("228386f81edce703cb2283c5d6bbd66a6358b30404fa23087fce2f4925e01b49"));
}

#[test]
fn full_proto_manifest_file_count_matches_repository() {
    let files = proto_names();
    let lines = fs::read_to_string(root().join("docs/moomoo-proto-sha256.txt"))
        .unwrap()
        .lines()
        .count();
    assert_eq!(files.len(), 164);
    assert_eq!(lines, files.len());
}

#[test]
fn full_proto_imports_resolve() {
    let files = proto_names();
    for name in &files {
        let text = fs::read_to_string(root().join("proto").join(name)).unwrap();
        for line in text
            .lines()
            .map(str::trim)
            .filter(|line| line.starts_with("import \""))
        {
            let imported = line.split('"').nth(1).unwrap();
            assert!(
                files.contains(imported),
                "{name} imports missing {imported}"
            );
        }
    }
}

#[test]
fn official_proto_hash_manifest_is_current() {
    verify_hash_manifest("docs/moomoo-proto-sha256.txt");
}

#[test]
fn committed_generated_rust_hash_manifest_is_current() {
    verify_hash_manifest("docs/moomoo-generated-rust-sha256.txt");
    let generated_count = fs::read_dir(root().join("generated"))
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| entry.path().extension().and_then(|value| value.to_str()) == Some("rs"))
        .count();
    assert_eq!(generated_count, 28);
}

fn verify_hash_manifest(path: &str) {
    let output = std::process::Command::new("sha256sum")
        .args(["--check", path])
        .current_dir(root())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn opend_runtime_version_is_documented() {
    let manifest = fs::read_to_string(root().join("docs/moomoo-proto-baseline.md")).unwrap();
    assert!(manifest.contains("10.8.6818"));
    assert!(manifest.contains("raw_proto_version: 1008"));
    assert!(Path::new(&root().join("docs/opend_protocol_ids.md")).exists());
}
