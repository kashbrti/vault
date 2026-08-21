//! Extraction.
//!
//! Milestone: M0a.
//!
//! Pulls raw logs for the registry's pools over a fixed historical block range
//! and lands them in `data/` as Parquet.
//!
//! # Why this crate is thin
//!
//! It does not fetch anything itself. [`cryo`](https://github.com/paradigmxyz/cryo)
//! already extracts logs to Parquet, incrementally and idempotently, and can be
//! interrupted and resumed without corrupting what it has written. Reproducing
//! that is work with no learning in it. This crate invokes it, passes the right
//! filters, and records what happened.
//!
//! # Responsibilities
//!
//! - Own the on-disk layout under `data/` so that no other crate hardcodes a
//!   path.
//! - Write a manifest describing every extraction: block range, pool set, cryo
//!   version, the RPC endpoint used, and when it ran. Without this, six weeks
//!   later nobody knows what is in the directory.
//! - Report gaps, so that "extract the range I asked for" is verifiable rather
//!   than assumed.
//!
//! # Acceptance test for M0a
//!
//! Re-running is idempotent and incremental, the manifest matches what is on
//! disk, and an independent re-fetch of a random sample of blocks returns the
//! identical set of logs. Covered by `tests/m0a_acceptance.rs` (ignored by
//! default; needs cryo + `MAINNET_RPC_URL`).
//!
//! # Non-goals
//!
//! - No decoding, and no knowledge of what any event means.
//! - Raw files are never rewritten in place. Decoded output goes alongside
//!   them, so that re-decoding never costs another fetch.

mod cryo;
mod layout;
mod manifest;
mod run;
pub mod verify;

pub use cryo::{cryo_version, CryoArgs};
pub use layout::{default_manifest_path, default_raw_dir, DataPaths};
pub use manifest::{BlockRange, Manifest, ManifestPool};
pub use run::{redact_rpc_url, run_extraction, ExtractRequest};
pub use verify::{
    assert_manifest_matches_disk, diff_log_sets, load_logs_from_parquet, parquet_content_hashes,
    LogFingerprint,
};
