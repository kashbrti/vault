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
//! The shape of the invocation, from cryo's own Uniswap example:
//!
//! ```text
//! cryo logs \
//!     --label <name> \
//!     --blocks <start>:<end> \
//!     --contract <pool address>... \
//!     --subdirs datatype \
//!     --reorg-buffer 1000 \
//!     --output-dir data/raw \
//!     --rpc $MAINNET_RPC_URL
//! ```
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
//! identical set of logs.
//!
//! # Non-goals
//!
//! - No decoding, and no knowledge of what any event means.
//! - Raw files are never rewritten in place. Decoded output goes alongside
//!   them, so that re-decoding never costs another fetch.
