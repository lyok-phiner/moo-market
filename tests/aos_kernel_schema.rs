mod support;

use std::collections::HashSet;
use support::aos_kernel::{load_aos_kernel, repo_root, validate_aos_kernel};

#[test]
fn kernel_manifest_loads_all_declared_files() {
    let kernel = load_aos_kernel(&repo_root()).expect("AOS kernel must load");
    assert_eq!(kernel.manifest.schema_version, 1);
    assert_eq!(kernel.manifest.aos_specification, "spec.aos.master");
    assert!(!kernel.plugins.is_empty());
    assert!(!kernel.specifications.is_empty());
    assert!(!kernel.authorities.is_empty());
    assert!(!kernel.registries.is_empty());
    assert!(!kernel.scanners.is_empty());
    assert!(!kernel.baselines.is_empty());
    assert!(!kernel.gates.is_empty());
}

#[test]
fn all_kernel_object_ids_are_globally_unique() {
    let kernel = load_aos_kernel(&repo_root()).unwrap();
    let mut ids = HashSet::new();
    for id in kernel
        .plugins
        .iter()
        .map(|x| &x.id)
        .chain(kernel.specifications.iter().map(|x| &x.id))
        .chain(kernel.authorities.iter().map(|x| &x.id))
        .chain(kernel.registries.iter().map(|x| &x.id))
        .chain(kernel.scanners.iter().map(|x| &x.id))
        .chain(kernel.baselines.iter().map(|x| &x.id))
        .chain(kernel.gates.iter().map(|x| &x.id))
    {
        assert!(ids.insert(id), "duplicate AOS object id: {id}");
    }
}

#[test]
fn kernel_references_and_schema_validate() {
    let kernel = load_aos_kernel(&repo_root()).unwrap();
    let errors = validate_aos_kernel(&repo_root(), &kernel);
    assert!(errors.is_empty(), "AOS validation errors: {errors:#?}");
}

#[test]
fn timeline_is_accepted_after_000a5_conformance() {
    let kernel = load_aos_kernel(&repo_root()).unwrap();
    let timeline = kernel
        .plugins
        .iter()
        .find(|p| p.id == "plugin.timeline")
        .unwrap();
    assert_eq!(timeline.status, "accepted");
    assert!(!timeline.reference_plugin);
}

#[test]
fn no_runtime_module_imports_aos_test_support() {
    let root = repo_root();
    let mut files = Vec::new();
    fn visit(path: &std::path::Path, files: &mut Vec<std::path::PathBuf>) {
        if let Ok(entries) = std::fs::read_dir(path) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    visit(&p, files);
                } else if p.extension().is_some_and(|e| e == "rs") {
                    files.push(p);
                }
            }
        }
    }
    visit(&root.join("src"), &mut files);
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(
            !text.contains("aos_kernel"),
            "runtime imports AOS test support: {}",
            file.display()
        );
    }
}
