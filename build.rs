use std::{env, fs, path::PathBuf};

fn main() {
    emit_build_metadata();
    let proto_dir = PathBuf::from("proto");
    let wanted = [
        "Common.proto",
        "Qot_Common.proto",
        "InitConnect.proto",
        "KeepAlive.proto",
        "Qot_GetMarketState.proto",
        "Qot_GetBasicQot.proto",
        "Qot_GetSecuritySnapshot.proto",
        "Qot_GetOrderBook.proto",
        "Qot_GetPeriodChangeRank.proto",
        "Qot_OptionCommon.proto",
        "Qot_GetKL.proto",
        "Qot_GetRT.proto",
        "Qot_GetTicker.proto",
        "Qot_Sub.proto",
        "Qot_GetSubInfo.proto",
        "Qot_UpdateBasicQot.proto",
        "Qot_UpdateOrderBook.proto",
        "Qot_UpdateKL.proto",
        "Qot_UpdateRT.proto",
        "Qot_UpdateTicker.proto",
        "Qot_RequestHistoryKL.proto",
        "Qot_GetUserSecurityGroup.proto",
        "Qot_GetUserSecurity.proto",
        "Qot_ModifyUserSecurity.proto",
        "Qot_GetRiseFallDistribution.proto",
        "Qot_GetPlateSet.proto",
        "Qot_GetPlateSecurity.proto",
    ];

    for entry in fs::read_dir(&proto_dir).expect("read proto dir") {
        let path = entry.expect("proto dir entry").path();
        if path.extension().and_then(|s| s.to_str()) == Some("proto") {
            println!("cargo:rerun-if-changed={}", path.display());
        }
    }
    println!("cargo:rerun-if-changed=build.rs");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let generated_mod = out_dir.join("generated_protos.rs");
    let modules = [
        ("common", "common.rs"),
        ("qot_common", "qot_common.rs"),
        ("init_connect", "init_connect.rs"),
        ("keep_alive", "keep_alive.rs"),
        ("qot_get_market_state", "qot_get_market_state.rs"),
        ("qot_get_basic_qot", "qot_get_basic_qot.rs"),
        ("qot_get_security_snapshot", "qot_get_security_snapshot.rs"),
        ("qot_get_order_book", "qot_get_order_book.rs"),
        (
            "qot_get_period_change_rank",
            "qot_get_period_change_rank.rs",
        ),
        ("qot_option_common", "qot_option_common.rs"),
        ("qot_get_ticker", "qot_get_ticker.rs"),
        ("qot_get_kl", "qot_get_kl.rs"),
        ("qot_get_rt", "qot_get_rt.rs"),
        ("qot_sub", "qot_sub.rs"),
        ("qot_get_sub_info", "qot_get_sub_info.rs"),
        ("qot_update_basic_qot", "qot_update_basic_qot.rs"),
        ("qot_update_order_book", "qot_update_order_book.rs"),
        ("qot_update_ticker", "qot_update_ticker.rs"),
        ("qot_update_kl", "qot_update_kl.rs"),
        ("qot_update_rt", "qot_update_rt.rs"),
        ("qot_request_history_kl", "qot_request_history_kl.rs"),
        (
            "qot_get_user_security_group",
            "qot_get_user_security_group.rs",
        ),
        ("qot_get_user_security", "qot_get_user_security.rs"),
        ("qot_modify_user_security", "qot_modify_user_security.rs"),
        (
            "qot_get_rise_fall_distribution",
            "qot_get_rise_fall_distribution.rs",
        ),
        ("qot_get_plate_set", "qot_get_plate_set.rs"),
        ("qot_get_plate_security", "qot_get_plate_security.rs"),
    ];
    let mut mod_file = String::new();
    for (module, file) in modules {
        mod_file.push_str(&format!(
            "pub mod {module} {{ #![allow(clippy::empty_docs, clippy::tabs_in_doc_comments)] include!(concat!(env!(\"OUT_DIR\"), \"/{file}\")); }}\n"
        ));
    }
    write_if_changed(&generated_mod, mod_file.as_bytes());

    let protos: Vec<PathBuf> = wanted.iter().map(|name| proto_dir.join(name)).collect();
    prost_build::Config::new()
        .compile_protos(&protos, &[proto_dir])
        .expect("compile OpenD protos");
}

fn write_if_changed(path: &std::path::Path, content: &[u8]) {
    if fs::read(path).ok().as_deref() == Some(content) {
        return;
    }
    fs::write(path, content).expect("write generated module list");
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
