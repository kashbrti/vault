//! Chain access.
//!
//! Milestone: M0a.
//!
//! Everything in the engine that talks to a node goes through this crate. The
//! interface is deliberately narrow — `get_logs`, `eth_call` (`.call`), and
//! `get_block`, and later `send_bundle` — so that moving from a hosted RPC
//! provider to a self-hosted node is a configuration change rather than a
//! rewrite.
//!
//! # Responsibilities
//!
//! - Endpoint configuration: which URL, which chain, archive or not, and the
//!   rate limit to stay under. This is genuinely what this crate owns —
//!   [`connect`] is the only thing defined here. The actual RPC surface
//!   (`get_logs`, `get_block_by_number`, `call`, ...) comes straight from
//!   [`alloy_provider::Provider`], re-exported as [`Provider`]. Duplicating
//!   that trait here would mean re-implementing JSON-RPC request/response
//!   handling that alloy already does well — see git history on this file
//!   for what that looked like and why it was dropped.
//! - Retry and backoff policy in one place, since provider rate limits are
//!   the binding constraint during extraction. Not implemented yet: add a
//!   `tower`/`alloy-transport` layer to [`connect`]'s builder once a real
//!   extraction run shows this is actually the binding constraint.
//!
//! # Non-goals
//!
//! - No caching. State caching belongs with the replica, which knows what is
//!   worth keeping.
//! - No decoding. Callers get bytes; interpreting them is the venue crates'
//!   job.
//! - No websockets or subscriptions until live ingestion (M7). The historical
//!   path is request/response only.

use alloy_provider::{Provider, ProviderBuilder};
use anyhow::Context;

/// Connects to `endpoint` and returns a [`Provider`] configured with alloy's
/// recommended fillers.
///
/// Talking to the node itself — `get_logs`, `get_block_by_number`, `call`,
/// and so on — happens by calling methods from the [`Provider`] trait
/// directly on the result; there is no wrapper type here.
pub fn connect(endpoint: &str) -> anyhow::Result<impl Provider> {
    let url = endpoint.parse().context("parsing RPC endpoint URL")?;
    Ok(ProviderBuilder::new().connect_http(url))
}
