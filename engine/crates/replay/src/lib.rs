//! Replay driver.
//!
//! Milestone: M0b.
//!
//! Walks a block range through `eventlog` and hands each event to a consumer,
//! signalling block boundaries so that consumers can act once per block rather
//! than once per event.
//!
//! # Why this exists this early
//!
//! This is the seam between the three modes the engine eventually runs in:
//! replay over history, shadow mode, and live. All three drive the same search
//! core; only the event source and the sink differ. Building the seam now,
//! while there is nothing behind it, keeps the backtest and the live system
//! from becoming two programs that agree on paper and diverge in production.
//!
//! The consumer interface should therefore not assume it is offline. No
//! consumer should be able to tell whether an event arrived from a Parquet file
//! or a websocket.
//!
//! # Responsibilities
//!
//! - Consumer trait: per-event and per-block-boundary callbacks.
//! - Progress reporting and resumability over long ranges.
//! - Deterministic replay: the same range must produce the same call sequence
//!   every time, which is what makes regression testing the search possible.
//!
//! # Later
//!
//! Becomes the workspace binary once there is something to run. Keeping it a
//! library for now means the skeleton has no entry point to mislead anyone into
//! thinking it does something.
