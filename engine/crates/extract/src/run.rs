//! Orchestrate one extraction run and write the manifest.

use std::path::{Path, PathBuf};

use anyhow::Context;
use chrono::Utc;
use registry::Registry;

use crate::cryo::{cryo_version, CryoArgs};
use crate::layout::DataPaths;
use crate::manifest::{
    covered_ranges, find_gaps, list_parquet_files, BlockRange, Manifest, ManifestPool,
};

/// Inputs for a single extraction.
#[derive(Debug, Clone)]
pub struct ExtractRequest {
    pub registry: Registry,
    pub blocks: BlockRange,
    pub rpc_url: String,
    pub paths: DataPaths,
    pub cryo: CryoArgs,
    /// Optional path relative to which `output_dir` is stored in the manifest.
    pub repo_root: Option<PathBuf>,
}

impl ExtractRequest {
    pub fn new(
        registry: Registry,
        blocks: BlockRange,
        rpc_url: impl Into<String>,
        paths: DataPaths,
    ) -> Self {
        let rpc_url = rpc_url.into();
        let cryo = CryoArgs::for_registry(&registry, blocks, paths.raw.clone(), rpc_url.clone());
        Self {
            registry,
            blocks,
            rpc_url,
            paths,
            cryo,
            repo_root: None,
        }
    }
}

/// Redacts secrets from an RPC URL for the manifest.
///
/// Alchemy-style `/v2/<key>` paths become `/v2/<redacted>`; query strings are
/// stripped.
pub fn redact_rpc_url(rpc_url: &str) -> String {
    match url::Url::parse(rpc_url) {
        Ok(mut u) => {
            u.set_query(None);
            u.set_fragment(None);
            let mut path = u.path().to_string();
            if let Some(rest) = path.strip_prefix("/v2/") {
                if !rest.is_empty() {
                    // Avoid `<...>` — `Url` percent-encodes those characters.
                    path = "/v2/REDACTED".into();
                }
            } else if path.contains('/') && path != "/" {
                // Generic: keep first segment, redact the rest of the path.
                let parts: Vec<_> = path.split('/').filter(|p| !p.is_empty()).collect();
                if parts.len() >= 2 {
                    path = format!("/{}/REDACTED", parts[0]);
                }
            }
            u.set_path(&path);
            u.to_string()
        }
        Err(_) => "<unparseable-rpc-url>".into(),
    }
}

/// Runs cryo, then writes `paths.manifest` describing what is on disk.
pub fn run_extraction(req: &ExtractRequest) -> anyhow::Result<Manifest> {
    req.paths
        .ensure_dirs()
        .with_context(|| format!("creating {}", req.paths.raw.display()))?;

    req.cryo.run()?;

    let version = cryo_version(&req.cryo.cryo_bin).unwrap_or_else(|_| "unknown".into());
    let files = list_parquet_files(&req.paths.raw)?;
    let file_strings: Vec<String> = files
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();

    let covered = covered_ranges(&req.paths.raw)?;
    // Gaps only within the requested window (other files on disk from earlier
    // runs may cover more).
    let gaps = find_gaps(req.blocks, &covered);

    let output_dir = display_path(&req.paths.raw, req.repo_root.as_deref());

    let pools: Vec<ManifestPool> = req
        .registry
        .pools()
        .iter()
        .map(|p| ManifestPool {
            id: p.id,
            address: format!("{}", p.address),
        })
        .collect();

    let manifest = Manifest {
        schema_version: Manifest::SCHEMA_VERSION,
        extracted_at: Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        cryo_version: version,
        rpc_endpoint: redact_rpc_url(&req.rpc_url),
        blocks: req.blocks,
        pools,
        label: req.cryo.label.clone(),
        output_dir,
        files: file_strings,
        gaps,
    };

    manifest.write_to(&req.paths.manifest)?;
    Ok(manifest)
}

fn display_path(path: &Path, repo_root: Option<&Path>) -> String {
    if let Some(root) = repo_root {
        if let Ok(rel) = path.strip_prefix(root) {
            return rel.display().to_string();
        }
    }
    path.display().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_alchemy_api_key() {
        let redacted = redact_rpc_url("https://eth-mainnet.g.alchemy.com/v2/super-secret-key");
        assert_eq!(redacted, "https://eth-mainnet.g.alchemy.com/v2/REDACTED");
        assert!(!redacted.contains("super-secret"));
    }
}
