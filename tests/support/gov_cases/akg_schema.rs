use crate::support::aos_kernel::{load_aos_kernel, repo_root, validate_aos_kernel};
use std::collections::BTreeSet;
use std::fs;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Edge {
    from: String,
    kind: String,
    to: String,
}

fn edge(from: &str, kind: &str, to: &str) -> Edge {
    Edge {
        from: from.into(),
        kind: kind.into(),
        to: to.into(),
    }
}

fn projected_edges(kernel: &crate::support::aos_kernel::AosKernel) -> BTreeSet<Edge> {
    let mut edges = BTreeSet::new();
    for plugin in &kernel.plugins {
        for id in &plugin.authorities {
            edges.insert(edge(&plugin.id, "owns", id));
        }
        for id in &plugin.registries {
            edges.insert(edge(&plugin.id, "owns", id));
        }
        for id in &plugin.scanners {
            edges.insert(edge(&plugin.id, "owns", id));
        }
        for id in &plugin.baselines {
            edges.insert(edge(&plugin.id, "owns", id));
        }
        for id in &plugin.gates {
            edges.insert(edge(&plugin.id, "owns", id));
        }
    }
    for authority in &kernel.authorities {
        edges.insert(edge(
            &authority.id,
            "specified_by",
            &authority.specification,
        ));
        for path in &authority.implementation_paths {
            edges.insert(edge(&authority.id, "implemented_by", path));
        }
    }
    for registry in &kernel.registries {
        if !registry.scanner.is_empty() {
            edges.insert(edge(&registry.id, "validates", &registry.scanner));
        }
    }
    for baseline in &kernel.baselines {
        edges.insert(edge(&baseline.id, "derives_from", &baseline.scanner));
    }
    edges
}

#[test]
fn akg_manifest_is_declared_read_only_and_kernel_authoritative() {
    let root = repo_root();
    let text = fs::read_to_string(root.join("design/aos/akg.toml")).unwrap();
    assert!(text.contains("read_only = true"));
    assert!(text.contains("source = \"AOS Kernel\""));
    assert!(text.contains("execution_authority = \"AOS Kernel\""));
    let kernel = load_aos_kernel(&root).unwrap();
    assert_eq!(kernel.manifest.files.akg, "design/aos/akg.toml");
}

#[test]
fn akg_projection_has_typed_edges_and_no_orphans() {
    let root = repo_root();
    let kernel = load_aos_kernel(&root).unwrap();
    let edges = projected_edges(&kernel);
    assert!(!edges.is_empty());
    let node_ids: BTreeSet<_> = kernel
        .plugins
        .iter()
        .map(|x| x.id.as_str())
        .chain(kernel.specifications.iter().map(|x| x.id.as_str()))
        .chain(kernel.authorities.iter().map(|x| x.id.as_str()))
        .chain(kernel.registries.iter().map(|x| x.id.as_str()))
        .chain(kernel.scanners.iter().map(|x| x.id.as_str()))
        .chain(kernel.baselines.iter().map(|x| x.id.as_str()))
        .chain(kernel.gates.iter().map(|x| x.id.as_str()))
        .collect();
    for e in &edges {
        assert!(node_ids.contains(e.from.as_str()));
        assert!(node_ids.contains(e.to.as_str()) || e.kind == "implemented_by");
    }
    assert!(edges.contains(&edge(
        "plugin.timeline",
        "owns",
        "authority.timeline.historical-baseline"
    )));
    assert!(edges.contains(&edge(
        "authority.timeline.historical-baseline",
        "specified_by",
        "spec.timeline.behavior"
    )));
}

#[test]
fn akg_projection_is_deterministic_and_kernel_validation_passes() {
    let root = repo_root();
    let kernel = load_aos_kernel(&root).unwrap();
    let first = projected_edges(&kernel);
    let second = projected_edges(&load_aos_kernel(&root).unwrap());
    assert_eq!(first, second);
    assert!(validate_aos_kernel(&root, &kernel).is_empty());
}
