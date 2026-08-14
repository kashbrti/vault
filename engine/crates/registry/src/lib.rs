//! Pool registry.
//!
//! Milestone: M0a.
//!
//! The set of pools the engine watches, and the metadata about them that never
//! changes: address, venue type, token pair, token decimals, fee tier, tick
//! spacing where it applies, and creation block.
//!
//! # Scope
//!
//! Roughly a hundred high-liquidity pools, curated by hand into a checked-in
//! config file. This is a deliberate shortcut: discovery by crawling factory
//! `PairCreated` / `PoolCreated` events is a breadth problem, and the data
//! spine is a correctness problem. Breadth can come later, and when it does it
//! slots in behind the same types.
//!
//! Venue type is recorded here but not interpreted. Knowing that a pool is a
//! constant-product pair is metadata; knowing what its `Sync` event means is
//! protocol semantics, and that starts at M1.
//!
//! # Responsibilities
//!
//! - Load and validate the pool config, failing loudly on a malformed entry
//!   rather than silently skipping it.
//! - Assign the stable small-integer ids that the graph search will use, so
//!   that hot-path code never handles addresses.
//! - Expose the address list that `extract` feeds to `cryo`.
//!
//! # Non-goals
//!
//! - No mutable state. Reserves, prices, and liquidity belong to the replica.
//! - No token vetting yet. Fee-on-transfer and rebasing tokens are excluded by
//!   curation for now; automated screening arrives with the search milestones.
