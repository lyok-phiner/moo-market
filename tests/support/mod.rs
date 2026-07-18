#![allow(dead_code)]

use std::{
    fs,
    path::{Component, Path, PathBuf},
};

pub const FIXTURE_ROOT: &str = "tests/fixtures";

#[derive(Debug, Clone)]
pub struct FixtureLoader {
    root: PathBuf,
}

impl FixtureLoader {
    pub fn new() -> Self {
        Self {
            root: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(FIXTURE_ROOT),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn path(&self, relative: impl AsRef<Path>) -> PathBuf {
        let relative = relative.as_ref();
        assert!(
            !relative.is_absolute(),
            "fixture path must be relative to {FIXTURE_ROOT}: {}",
            relative.display()
        );
        assert!(
            relative
                .components()
                .all(|component| !matches!(component, Component::ParentDir)),
            "fixture path must not escape {FIXTURE_ROOT}: {}",
            relative.display()
        );
        self.root.join(relative)
    }

    pub fn require(&self, relative: impl AsRef<Path>) -> PathBuf {
        let path = self.path(relative);
        assert!(
            path.is_file(),
            "required fixture is missing: {}",
            path.display()
        );
        path
    }

    pub fn read_to_string(&self, relative: impl AsRef<Path>) -> String {
        let path = self.require(relative);
        fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("failed to read fixture {}: {error}", path.display()))
    }
}
