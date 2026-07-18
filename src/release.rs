//! Build and release identity embedded in every binary.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuildIdentity {
    pub product: &'static str,
    pub package_version: &'static str,
    pub build_commit: &'static str,
    pub build_timestamp: &'static str,
    pub rustc_version: &'static str,
    pub target_triple: &'static str,
}

pub const BUILD_IDENTITY: BuildIdentity = BuildIdentity {
    product: "moo",
    package_version: env!("CARGO_PKG_VERSION"),
    build_commit: env!("MOO_BUILD_COMMIT"),
    build_timestamp: env!("MOO_BUILD_TIMESTAMP"),
    rustc_version: env!("MOO_BUILD_RUSTC"),
    target_triple: env!("MOO_BUILD_TARGET"),
};

pub fn version_line(binary: &str) -> String {
    format!(
        "{binary} {} commit={} timestamp={} rustc={} target={}",
        BUILD_IDENTITY.package_version,
        BUILD_IDENTITY.build_commit,
        BUILD_IDENTITY.build_timestamp,
        BUILD_IDENTITY.rustc_version,
        BUILD_IDENTITY.target_triple,
    )
}
