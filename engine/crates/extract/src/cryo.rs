//! Build and invoke the `cryo` CLI.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{bail, Context};
use registry::Registry;

use crate::manifest::BlockRange;

/// Alchemy free-tier `eth_getLogs` allows at most 10 blocks inclusive, so the
/// inclusive span is ≤ 9. Cryo's `--inner-request-size` is blocks per request.
pub const DEFAULT_INNER_REQUEST_SIZE: u64 = 9;

/// Default label baked into cryo output filenames.
pub const DEFAULT_LABEL: &str = "pools";

/// Arguments we pass to `cryo logs`.
#[derive(Debug, Clone)]
pub struct CryoArgs {
    pub cryo_bin: PathBuf,
    pub blocks: BlockRange,
    pub contracts: Vec<String>,
    pub output_dir: PathBuf,
    pub rpc_url: String,
    pub label: String,
    pub inner_request_size: u64,
    pub chunk_size: u64,
    pub reorg_buffer: u64,
    pub requests_per_second: u32,
    pub max_concurrent_requests: u32,
}

impl CryoArgs {
    /// Builds args for extracting every pool in `registry`.
    pub fn for_registry(
        registry: &Registry,
        blocks: BlockRange,
        output_dir: impl Into<PathBuf>,
        rpc_url: impl Into<String>,
    ) -> Self {
        let contracts = registry
            .addresses()
            .map(|a| format!("{a}"))
            .collect::<Vec<_>>();

        Self {
            cryo_bin: PathBuf::from("cryo"),
            blocks,
            contracts,
            output_dir: output_dir.into(),
            rpc_url: rpc_url.into(),
            label: DEFAULT_LABEL.into(),
            inner_request_size: DEFAULT_INNER_REQUEST_SIZE,
            chunk_size: 1_000,
            reorg_buffer: 1_000,
            requests_per_second: 5,
            max_concurrent_requests: 1,
        }
    }

    /// Argv passed to `cryo` after the binary name.
    pub fn argv(&self) -> Vec<String> {
        let mut args = vec!["logs".into(), "--blocks".into(), self.blocks.to_string()];
        for c in &self.contracts {
            args.push("--contract".into());
            args.push(c.clone());
        }
        args.extend([
            "--inner-request-size".into(),
            self.inner_request_size.to_string(),
            "--chunk-size".into(),
            self.chunk_size.to_string(),
            "--subdirs".into(),
            "datatype".into(),
            "--label".into(),
            self.label.clone(),
            "--reorg-buffer".into(),
            self.reorg_buffer.to_string(),
            "--output-dir".into(),
            self.output_dir.display().to_string(),
            "--rpc".into(),
            self.rpc_url.clone(),
            "--max-concurrent-requests".into(),
            self.max_concurrent_requests.to_string(),
            "--requests-per-second".into(),
            self.requests_per_second.to_string(),
        ]);
        args
    }

    /// Runs cryo; returns on success (exit status 0).
    pub fn run(&self) -> anyhow::Result<()> {
        let argv = self.argv();
        let status = Command::new(&self.cryo_bin)
            .args(&argv)
            .stdin(Stdio::null())
            .status()
            .with_context(|| {
                format!(
                    "spawning {} (is cryo installed and on PATH?)",
                    self.cryo_bin.display()
                )
            })?;
        if !status.success() {
            bail!(
                "cryo exited with {} while extracting blocks {}",
                status,
                self.blocks
            );
        }
        Ok(())
    }
}

/// `cryo --version` stdout, trimmed.
pub fn cryo_version(cryo_bin: impl AsRef<Path>) -> anyhow::Result<String> {
    let output = Command::new(cryo_bin.as_ref())
        .arg("--version")
        .output()
        .context("running cryo --version")?;
    if !output.status.success() {
        bail!("cryo --version failed with {}", output.status);
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use registry::Registry;

    const REAL_CONFIG: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../config/pools.toml");

    #[test]
    fn argv_includes_all_registry_contracts_and_alchemy_safe_inner_size() {
        let registry = Registry::load(REAL_CONFIG).unwrap();
        let args = CryoArgs::for_registry(
            &registry,
            BlockRange::new(100, 200).unwrap(),
            "data/raw",
            "http://example.invalid",
        );
        let argv = args.argv();
        assert_eq!(argv[0], "logs");
        assert!(argv.contains(&"--inner-request-size".into()));
        let inner_idx = argv
            .iter()
            .position(|a| a == "--inner-request-size")
            .unwrap();
        assert_eq!(argv[inner_idx + 1], "9");

        let contracts: Vec<_> = argv
            .windows(2)
            .filter(|w| w[0] == "--contract")
            .map(|w| w[1].clone())
            .collect();
        assert_eq!(contracts.len(), 3);
        assert!(contracts
            .iter()
            .any(|c| { c.eq_ignore_ascii_case("0xB4e16d0168e52d35CaCD2c6185b44281Ec28C9Dc") }));
    }
}
