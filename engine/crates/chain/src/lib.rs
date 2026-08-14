//! Chain access.
//!
//! Milestone: M0a.
//!
//! Everything in the engine that talks to a node goes through this crate. The
//! interface is deliberately narrow — roughly `get_logs`, `eth_call`,
//! `get_block`, and later `send_bundle` — so that moving from a hosted RPC
//! provider to a self-hosted node is a configuration change rather than a
//! rewrite.
//!
//! # Responsibilities
//!
//! - Endpoint configuration: which URL, which chain, archive or not, and the
//!   rate limit to stay under.
//! - A provider trait that the rest of the workspace depends on, so tests can
//!   substitute a recorded fixture for a live node.
//! - Retry and backoff policy in one place, since provider rate limits are the
//!   binding constraint during extraction.
//!
//! # Non-goals
//!
//! - No caching. State caching belongs with the replica, which knows what is
//!   worth keeping.
//! - No decoding. Callers get bytes; interpreting them is the venue crates'
//!   job.
//! - No websockets or subscriptions until live ingestion (M7). The historical
//!   path is request/response only.
