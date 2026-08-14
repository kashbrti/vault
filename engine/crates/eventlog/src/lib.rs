//! Event spine.
//!
//! Milestone: M0b.
//!
//! Reads the Parquet files produced by `extract` and yields events in canonical
//! chain order: `(block_number, transaction_index, log_index)`. That ordering
//! key is the whole point of the crate. Pool state is a fold over events in
//! exactly this order, and any milestone that gets the order wrong produces
//! numbers that look plausible and are wrong.
//!
//! # Protocol-agnostic by design
//!
//! An event here is an address, a set of topics, and a data blob. This crate
//! does not know what a pool is, which is what keeps M0 free of protocol
//! semantics — decoding starts at M1 and consumes this stream.
//!
//! # Responsibilities
//!
//! - Deterministic, ordered iteration over a block range.
//! - Sensible behaviour at range boundaries and across the file chunks cryo
//!   writes, including ranges that span partitions.
//! - Enough addressability to answer "every event for this pool between A and
//!   B" without scanning everything, since that is the query the replica
//!   verification harness makes constantly.
//!
//! # Acceptance test for M0b
//!
//! Iteration is deterministic and correctly ordered, the event count matches
//! the raw files, and the throughput has been measured rather than assumed —
//! it sets the budget for every replay-based milestone that follows.
//!
//! # Non-goals
//!
//! - No filtering by event type. Callers decide what they care about.
//! - No reorg handling. Historical data is settled; reorgs are a live-path
//!   problem (M7).
