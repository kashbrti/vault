//! `extract` CLI — invoke cryo for the curated pool list and write a manifest.

use std::path::PathBuf;

use anyhow::{bail, Context};
use clap::Parser;
use extract::{
    default_manifest_path, default_raw_dir, run_extraction, BlockRange, DataPaths, ExtractRequest,
};
use registry::Registry;

/// Orchestrates cryo extraction for the registry's pools.
#[derive(Debug, Parser)]
#[command(name = "extract", about = "Extract pool logs into data/ via cryo")]
struct Args {
    /// Block range as START:END (end exclusive, matching cryo).
    #[arg(long)]
    blocks: String,

    /// Path to pools.toml (defaults to <repo>/engine/config/pools.toml).
    #[arg(long)]
    registry: Option<PathBuf>,

    /// Directory for cryo Parquet output (defaults to <repo>/data/raw).
    #[arg(long)]
    output_dir: Option<PathBuf>,

    /// Manifest path (defaults to <repo>/data/manifest.json).
    #[arg(long)]
    manifest: Option<PathBuf>,

    /// RPC URL. Defaults to MAINNET_RPC_URL from the environment / `.env`.
    #[arg(long, env = "MAINNET_RPC_URL")]
    rpc: Option<String>,

    /// Cryo `--reorg-buffer` (blocks near tip held back). Use 0 when extracting
    /// right up to head in a smoke test.
    #[arg(long, default_value_t = 1000)]
    reorg_buffer: u64,

    /// Cryo `--chunk-size` (blocks per output file).
    #[arg(long, default_value_t = 1000)]
    chunk_size: u64,

    /// Cryo `--inner-request-size`. Alchemy free tier needs 9.
    #[arg(long, default_value_t = 9)]
    inner_request_size: u64,

    /// Repo root override. Otherwise discovered by walking up from cwd.
    #[arg(long)]
    repo_root: Option<PathBuf>,
}

fn main() -> anyhow::Result<()> {
    // Load repo-root `.env` if present; missing file is fine.
    let _ = dotenvy::dotenv();

    let args = Args::parse();
    let repo_root = match args.repo_root {
        Some(p) => p,
        None => find_repo_root().context("finding repo root (pass --repo-root)")?,
    };

    let rpc = args
        .rpc
        .filter(|s| !s.is_empty())
        .or_else(|| std::env::var("MAINNET_RPC_URL").ok())
        .context("MAINNET_RPC_URL must be set (see .env.example) or pass --rpc")?;

    let registry_path = args
        .registry
        .unwrap_or_else(|| repo_root.join("engine/config/pools.toml"));
    let registry = Registry::load(&registry_path)
        .with_context(|| format!("loading registry from {}", registry_path.display()))?;

    let blocks = BlockRange::parse(&args.blocks)?;

    let raw = args
        .output_dir
        .unwrap_or_else(|| default_raw_dir(&repo_root));
    let manifest_path = args
        .manifest
        .unwrap_or_else(|| default_manifest_path(&repo_root));

    let paths = DataPaths {
        root: raw
            .parent()
            .map(PathBuf::from)
            .unwrap_or_else(|| repo_root.join("data")),
        raw: raw.clone(),
        manifest: manifest_path,
    };

    let mut req = ExtractRequest::new(registry, blocks, rpc, paths);
    req.repo_root = Some(repo_root.clone());
    req.cryo.reorg_buffer = args.reorg_buffer;
    req.cryo.chunk_size = args.chunk_size;
    req.cryo.inner_request_size = args.inner_request_size;

    eprintln!(
        "extract: blocks {} ({} blocks), {} pools → {}",
        req.blocks,
        req.blocks.len(),
        req.registry.pools().len(),
        req.paths.raw.display()
    );

    let manifest = run_extraction(&req)?;

    eprintln!(
        "extract: wrote {} file(s); {} gap(s); manifest {}",
        manifest.files.len(),
        manifest.gaps.len(),
        req.paths.manifest.display()
    );
    if !manifest.gaps.is_empty() {
        eprintln!("extract: gaps within requested range:");
        for g in &manifest.gaps {
            eprintln!("  - {g} ({} blocks)", g.len());
        }
        // Near-tip extractions with a non-zero reorg buffer will report a gap
        // by design; only fail if the gap is unexpected for a historical run.
        if args.reorg_buffer == 0 {
            bail!("extraction left gaps with --reorg-buffer 0");
        }
    }

    Ok(())
}

fn find_repo_root() -> anyhow::Result<PathBuf> {
    let mut dir = std::env::current_dir().context("reading current directory")?;
    loop {
        if dir.join("engine/Cargo.toml").is_file() && dir.join("engine/config/pools.toml").is_file()
        {
            return Ok(dir);
        }
        if !dir.pop() {
            bail!("reached filesystem root without finding engine/Cargo.toml");
        }
    }
}
