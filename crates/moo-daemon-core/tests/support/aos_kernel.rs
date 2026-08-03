use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    path::{Path, PathBuf},
};

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct KernelManifest {
    pub schema_version: u32,
    pub aos_specification: String,
    pub files: KernelFiles,
}

#[derive(Debug, Clone, Deserialize)]
pub struct KernelFiles {
    pub plugins: String,
    pub specifications: String,
    pub authorities: String,
    pub registries: String,
    pub scanners: String,
    pub baselines: String,
    pub gates: String,
    pub drifts: String,
    pub acceptance: String,
    pub akg: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PluginRecord {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub owner: String,
    pub status: String,
    pub introduced_phase: String,
    pub charter_specification: String,
    #[serde(default)]
    pub behavioral_specifications: Vec<String>,
    #[serde(default)]
    pub authorities: Vec<String>,
    #[serde(default)]
    pub registries: Vec<String>,
    #[serde(default)]
    pub scanners: Vec<String>,
    #[serde(default)]
    pub baselines: Vec<String>,
    #[serde(default)]
    pub gates: Vec<String>,
    pub runtime_scope: Vec<String>,
    #[serde(default)]
    pub excluded_scope: Vec<String>,
    pub reference_plugin: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SpecificationRecord {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub owner: String,
    pub status: String,
    pub introduced_phase: String,
    pub level: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub governs: Vec<String>,
    #[serde(default)]
    pub conforms_to: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AuthorityRecord {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub owner: String,
    pub status: String,
    pub introduced_phase: String,
    pub plugin: String,
    pub specification: String,
    #[serde(default)]
    pub implementation_symbols: Vec<String>,
    #[serde(default)]
    pub implementation_paths: Vec<String>,
    #[serde(default)]
    pub permitted_callers: Vec<String>,
    #[serde(default)]
    pub prohibited_bypasses: Vec<String>,
    #[serde(default)]
    pub partition_key: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RegistryRecord {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub owner: String,
    pub status: String,
    pub introduced_phase: String,
    #[serde(default)]
    pub plugin: String,
    pub path: String,
    pub schema: String,
    #[serde(default)]
    pub scanner: String,
    pub fact_domain: String,
    pub baseline_relationship: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ScannerRecord {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub owner: String,
    pub status: String,
    pub introduced_phase: String,
    #[serde(default)]
    pub plugin: String,
    pub implementation_path: String,
    pub fact_domain: String,
    pub search_roots: Vec<String>,
    #[serde(default)]
    pub exclusions: Vec<String>,
    pub output_order: String,
    pub validates_registries: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BaselineRecord {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub owner: String,
    pub status: String,
    pub introduced_phase: String,
    pub class: String,
    pub fact_domain: String,
    pub registry: String,
    pub scanner: String,
    #[serde(default)]
    pub repository_revision: String,
    #[serde(default)]
    pub generated_at: String,
    #[serde(default)]
    pub approved_phase: String,
    #[serde(default)]
    pub source_baseline: String,
    #[serde(default)]
    pub values: toml::Table,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DriftRecord {
    pub id: String,
    pub fact_domain: String,
    pub baseline: String,
    pub scanner: String,
    pub repository_revision: String,
    pub observed_at: String,
    pub classification: String,
    pub status: String,
    #[serde(default)]
    pub added: Vec<String>,
    #[serde(default)]
    pub removed: Vec<String>,
    #[serde(default)]
    pub changed: Vec<String>,
    pub rationale: String,
    pub approved_by: String,
    pub approved_phase: String,
    pub resolution: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GateRecord {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub owner: String,
    pub status: String,
    pub introduced_phase: String,
    pub specification: String,
    pub validator: String,
    pub scope: String,
    pub required_for: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct AosKernel {
    pub manifest: KernelManifest,
    pub plugins: Vec<PluginRecord>,
    pub specifications: Vec<SpecificationRecord>,
    pub authorities: Vec<AuthorityRecord>,
    pub registries: Vec<RegistryRecord>,
    pub scanners: Vec<ScannerRecord>,
    pub baselines: Vec<BaselineRecord>,
    pub gates: Vec<GateRecord>,
    pub drifts: Vec<DriftRecord>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum AosValidationCode {
    DuplicateId,
    InvalidKind,
    MissingOwner,
    MissingFile,
    MissingReference,
    InvalidLifecycle,
    DeprecatedWithoutReplacement,
    RetiredStillReferenced,
    SpecificationCycle,
    DuplicateAuthority,
    AuthorityWithoutImplementation,
    RegistryScannerDomainMismatch,
    MissingDeterministicOrdering,
    MultipleCurrentBaselines,
    HistoricalBaselineSelectedAsCurrent,
    InvalidGateValidator,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AosValidationError {
    pub code: AosValidationCode,
    pub object_id: String,
    pub field: String,
    pub message: String,
}

pub fn repo_root() -> PathBuf {
    // 000S.14: the crate's tests live under crates/moo-daemon-core; design/
    // registries are at the workspace root.
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub fn load_aos_kernel(root: &Path) -> Result<AosKernel, String> {
    let manifest: KernelManifest = read_toml(root, "design/aos/kernel.toml")?;
    if manifest.schema_version != 1 {
        return Err("unsupported AOS schema version".into());
    }
    let files = manifest.files.clone();
    Ok(AosKernel {
        manifest,
        plugins: read_records(root, &files.plugins, "plugins")?,
        specifications: read_records(root, &files.specifications, "specifications")?,
        authorities: read_records(root, &files.authorities, "authorities")?,
        registries: read_records(root, &files.registries, "registries")?,
        scanners: read_records(root, &files.scanners, "scanners")?,
        baselines: read_records(root, &files.baselines, "baselines")?,
        gates: read_records(root, &files.gates, "gates")?,
        drifts: read_records(root, &files.drifts, "drifts")?,
    })
}

fn read_toml<T: for<'de> Deserialize<'de>>(root: &Path, relative: &str) -> Result<T, String> {
    let path = root.join(relative);
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

fn read_records<T: for<'de> Deserialize<'de>>(
    root: &Path,
    relative: &str,
    key: &str,
) -> Result<Vec<T>, String> {
    #[derive(Deserialize)]
    struct Wrapper<T> {
        #[serde(rename = "plugins")]
        plugins: Option<Vec<T>>,
        #[serde(rename = "specifications")]
        specifications: Option<Vec<T>>,
        #[serde(rename = "authorities")]
        authorities: Option<Vec<T>>,
        #[serde(rename = "registries")]
        registries: Option<Vec<T>>,
        #[serde(rename = "scanners")]
        scanners: Option<Vec<T>>,
        #[serde(rename = "baselines")]
        baselines: Option<Vec<T>>,
        #[serde(rename = "gates")]
        gates: Option<Vec<T>>,
    }
    let value: toml::Value = read_toml(root, relative)?;
    let array = value
        .get(key)
        .and_then(toml::Value::as_array)
        .ok_or_else(|| format!("{relative} missing [[{key}]]"))?;
    array
        .iter()
        .cloned()
        .map(|v| v.try_into().map_err(|e| format!("{relative}: {e}")))
        .collect()
}

pub fn validate_aos_kernel(root: &Path, kernel: &AosKernel) -> Vec<AosValidationError> {
    let mut errors = Vec::new();
    let mut ids = BTreeMap::<String, String>::new();
    macro_rules! collect_ids {
        ($items:expr, $kind:literal) => {
            for item in $items {
                let id = item.id.clone();
                if ids.insert(id.clone(), $kind.into()).is_some() {
                    errors.push(err(
                        AosValidationCode::DuplicateId,
                        &id,
                        "id",
                        "duplicate global object id",
                    ));
                }
            }
        };
    }
    collect_ids!(&kernel.plugins, "plugin");
    collect_ids!(&kernel.specifications, "specification");
    collect_ids!(&kernel.authorities, "authority");
    collect_ids!(&kernel.registries, "registry");
    collect_ids!(&kernel.scanners, "scanner");
    collect_ids!(&kernel.baselines, "baseline");
    collect_ids!(&kernel.gates, "gate");
    collect_ids!(&kernel.drifts, "drift");
    let specs: HashMap<_, _> = kernel
        .specifications
        .iter()
        .map(|x| (x.id.as_str(), x))
        .collect();
    let plugins: HashMap<_, _> = kernel.plugins.iter().map(|x| (x.id.as_str(), x)).collect();
    let _authorities: HashMap<_, _> = kernel
        .authorities
        .iter()
        .map(|x| (x.id.as_str(), x))
        .collect();
    let registries: HashMap<_, _> = kernel
        .registries
        .iter()
        .map(|x| (x.id.as_str(), x))
        .collect();
    let scanners: HashMap<_, _> = kernel.scanners.iter().map(|x| (x.id.as_str(), x)).collect();
    let gates: HashMap<_, _> = kernel.gates.iter().map(|x| (x.id.as_str(), x)).collect();
    let baselines: HashMap<_, _> = kernel
        .baselines
        .iter()
        .map(|x| (x.id.as_str(), x))
        .collect();
    let active_authority_names: BTreeSet<_> = kernel
        .authorities
        .iter()
        .filter(|x| x.status == "active")
        .map(|x| x.name.as_str())
        .collect();
    if active_authority_names.len()
        != kernel
            .authorities
            .iter()
            .filter(|x| x.status == "active")
            .count()
    {
        errors.push(err(
            AosValidationCode::DuplicateAuthority,
            "authorities",
            "name",
            "duplicate active authority name",
        ));
    }
    for (id, path) in [
        &kernel.manifest.files.plugins,
        &kernel.manifest.files.specifications,
        &kernel.manifest.files.authorities,
        &kernel.manifest.files.registries,
        &kernel.manifest.files.scanners,
        &kernel.manifest.files.baselines,
        &kernel.manifest.files.gates,
        &kernel.manifest.files.drifts,
        &kernel.manifest.files.acceptance,
        &kernel.manifest.files.akg,
    ]
    .iter()
    .map(|x| (*x, *x))
    {
        if !root.join(path).is_file() {
            errors.push(err(
                AosValidationCode::MissingFile,
                id,
                "path",
                "declared kernel file missing",
            ));
        }
    }
    for s in &kernel.specifications {
        // A specification path is optional supporting evidence. The registry
        // record itself (id, title, owner, level, governs/conforms_to) is the
        // authoritative identity; filesystem layout must not be the source of
        // truth for governance. A non-empty path is validated when present.
        if !s.path.is_empty() && !root.join(&s.path).is_file() {
            errors.push(err(
                AosValidationCode::MissingFile,
                &s.id,
                "path",
                "specification path missing",
            ));
        }
        if s.status == "active" && s.owner.is_empty() {
            errors.push(err(
                AosValidationCode::MissingOwner,
                &s.id,
                "owner",
                "active object owner missing",
            ));
        }
        for r in s.conforms_to.iter().chain(s.governs.iter()) {
            if !specs.contains_key(r.as_str()) {
                errors.push(err(
                    AosValidationCode::MissingReference,
                    &s.id,
                    "specification",
                    r,
                ));
            }
        }
    }
    for p in &kernel.plugins {
        for r in p
            .authorities
            .iter()
            .chain(p.registries.iter())
            .chain(p.scanners.iter())
            .chain(p.baselines.iter())
            .chain(p.gates.iter())
        {
            if !ids.contains_key(r) {
                errors.push(err(
                    AosValidationCode::MissingReference,
                    &p.id,
                    "reference",
                    r,
                ));
            }
        }
        if !specs.contains_key(p.charter_specification.as_str()) {
            errors.push(err(
                AosValidationCode::MissingReference,
                &p.id,
                "charter_specification",
                &p.charter_specification,
            ));
        }
        for baseline in &p.baselines {
            if !baselines.contains_key(baseline.as_str()) {
                errors.push(err(
                    AosValidationCode::MissingReference,
                    &p.id,
                    "baselines",
                    baseline,
                ));
            }
        }
        if p.status == "active" && p.runtime_scope.is_empty() {
            errors.push(err(
                AosValidationCode::MissingOwner,
                &p.id,
                "runtime_scope",
                "active plugin scope missing",
            ));
        }
    }
    for a in &kernel.authorities {
        if !plugins.contains_key(a.plugin.as_str()) || !specs.contains_key(a.specification.as_str())
        {
            errors.push(err(
                AosValidationCode::MissingReference,
                &a.id,
                "reference",
                "authority plugin/specification missing",
            ));
        }
        if a.implementation_symbols.is_empty() && a.implementation_paths.is_empty() {
            errors.push(err(
                AosValidationCode::AuthorityWithoutImplementation,
                &a.id,
                "implementation",
                "authority has no implementation",
            ));
        }
    }
    for r in &kernel.registries {
        if !root.join(&r.path).is_file() {
            errors.push(err(
                AosValidationCode::MissingFile,
                &r.id,
                "path",
                "registry path missing",
            ));
        }
        if !r.scanner.is_empty() {
            let Some(s) = scanners.get(r.scanner.as_str()) else {
                errors.push(err(
                    AosValidationCode::MissingReference,
                    &r.id,
                    "scanner",
                    &r.scanner,
                ));
                continue;
            };
            if s.fact_domain != r.fact_domain {
                errors.push(err(
                    AosValidationCode::RegistryScannerDomainMismatch,
                    &r.id,
                    "fact_domain",
                    "registry/scanner domains differ",
                ));
            }
        }
    }
    for s in &kernel.scanners {
        if !root.join(&s.implementation_path).is_file() {
            errors.push(err(
                AosValidationCode::MissingFile,
                &s.id,
                "implementation_path",
                "scanner implementation missing",
            ));
        }
        if s.output_order != "stable" {
            errors.push(err(
                AosValidationCode::MissingDeterministicOrdering,
                &s.id,
                "output_order",
                "scanner output must be stable",
            ));
        }
        for r in &s.validates_registries {
            if !registries.contains_key(r.as_str()) {
                errors.push(err(
                    AosValidationCode::MissingReference,
                    &s.id,
                    "validates_registries",
                    r,
                ));
            }
        }
    }
    let mut current = BTreeSet::new();
    for b in &kernel.baselines {
        if b.class == "current-facts"
            && b.status == "active"
            && !current.insert(b.fact_domain.clone())
        {
            errors.push(err(
                AosValidationCode::MultipleCurrentBaselines,
                &b.id,
                "fact_domain",
                "multiple active current baselines",
            ));
        }
        if b.class == "historical" && b.status == "active" && b.repository_revision.is_empty() {
            errors.push(err(
                AosValidationCode::MissingReference,
                &b.id,
                "repository_revision",
                "historical baseline revision missing",
            ));
        }
    }
    for g in &kernel.gates {
        if !specs.contains_key(g.specification.as_str()) {
            errors.push(err(
                AosValidationCode::MissingReference,
                &g.id,
                "specification",
                &g.specification,
            ));
        }
        if !(g.validator.starts_with("test:")
            || g.validator.starts_with("command:")
            || g.validator.starts_with("report:"))
        {
            errors.push(err(
                AosValidationCode::InvalidGateValidator,
                &g.id,
                "validator",
                &g.validator,
            ));
        }
        if !gates.contains_key(g.id.as_str()) {
            errors.push(err(
                AosValidationCode::MissingReference,
                &g.id,
                "id",
                "gate index failure",
            ));
        }
    }
    errors
        .sort_by(|a, b| (&a.code, &a.object_id, &a.field).cmp(&(&b.code, &b.object_id, &b.field)));
    errors
}

fn err(code: AosValidationCode, id: &str, field: &str, message: &str) -> AosValidationError {
    AosValidationError {
        code,
        object_id: id.into(),
        field: field.into(),
        message: message.into(),
    }
}
