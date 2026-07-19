use std::{env, fs, path::PathBuf};

fn main() {
    emit_build_metadata();
    copy_generated_protos();
}

fn copy_generated_protos() {
    let generated_dir = PathBuf::from("generated");
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    for entry in fs::read_dir(&generated_dir).expect("read committed generated proto dir") {
        let path = entry.expect("generated proto entry").path();
        if path.extension().and_then(|value| value.to_str()) != Some("rs") {
            continue;
        }
        println!("cargo:rerun-if-changed={}", path.display());
        let destination = out_dir.join(path.file_name().expect("generated proto file name"));
        fs::copy(&path, destination).expect("copy committed generated proto");
    }
    println!("cargo:rerun-if-changed=build.rs");
}

fn emit_build_metadata() {
    let commit = command_output("git", &["rev-parse", "HEAD"]).unwrap_or_else(|| "unknown".into());
    let timestamp = command_output("git", &["show", "-s", "--format=%ct", "HEAD"])
        .or_else(|| env::var("SOURCE_DATE_EPOCH").ok())
        .unwrap_or_else(|| "unknown".into());
    let rustc = env::var("RUSTC")
        .ok()
        .and_then(|rustc| command_output(&rustc, &["--version"]))
        .unwrap_or_else(|| "unknown".into());
    let target = env::var("TARGET").unwrap_or_else(|_| "unknown".into());
    println!("cargo:rustc-env=MOO_BUILD_COMMIT={commit}");
    println!("cargo:rustc-env=MOO_BUILD_TIMESTAMP={timestamp}");
    println!("cargo:rustc-env=MOO_BUILD_RUSTC={rustc}");
    println!("cargo:rustc-env=MOO_BUILD_TARGET={target}");
    println!("cargo:rerun-if-env-changed=SOURCE_DATE_EPOCH");
    println!("cargo:rerun-if-changed=.git/HEAD");
    println!("cargo:rerun-if-changed=.git/refs/heads/master");
}

fn command_output(command: &str, arguments: &[&str]) -> Option<String> {
    std::process::Command::new(command)
        .args(arguments)
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}
