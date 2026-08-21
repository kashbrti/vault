//! On-disk layout under `data/`.

use std::path::{Path, PathBuf};

/// Relative (to the repo root) locations this crate owns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataPaths {
    /// Root of extracted artefacts, usually `<repo>/data`.
    pub root: PathBuf,
    /// Raw cryo Parquet output, usually `<repo>/data/raw`.
    pub raw: PathBuf,
    /// Extraction manifest, usually `<repo>/data/manifest.json`.
    pub manifest: PathBuf,
}

impl DataPaths {
    /// Builds paths under `data_root` (typically `<repo>/data`).
    pub fn under(data_root: impl Into<PathBuf>) -> Self {
        let root = data_root.into();
        Self {
            raw: root.join("raw"),
            manifest: root.join("manifest.json"),
            root,
        }
    }

    /// Ensures `raw/` exists.
    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.raw)
    }
}

/// Default raw output directory relative to the repo root.
pub fn default_raw_dir(repo_root: impl AsRef<Path>) -> PathBuf {
    DataPaths::under(repo_root.as_ref().join("data")).raw
}

/// Default manifest path relative to the repo root.
pub fn default_manifest_path(repo_root: impl AsRef<Path>) -> PathBuf {
    DataPaths::under(repo_root.as_ref().join("data")).manifest
}
