//! Exercises `chain::connect(..).get_logs(..)` against a live RPC endpoint.
//!
//! Marked `#[ignore]` and run explicitly with `cargo test -p chain --
//! --ignored`, same reasoning as `registry`'s live verification test: this
//! needs network access, so it should not slow down or flake the default
//! `cargo test` run.
//!
//! Requires `MAINNET_RPC_URL` to be set (see `.env.example` at the repo
//! root) — free keyless endpoints turned out to be both range-capped and
//! flaky enough in practice (see the `defi-engine` skill for specifics) that
//! this test uses the same Alchemy free tier already set up for Sepolia.
//! Never hardcode the URL/key here: it would end up in plaintext in a
//! tracked file.

use alloy_primitives::address;
use alloy_provider::Provider;
use alloy_rpc_types_eth::{BlockNumberOrTag, Filter};

// Alchemy's free tier caps eth_getLogs at a 10 block range, and `from_block`/
// `to_block` are both inclusive, so the difference between them must be at
// most 9 to stay within 10 blocks total.
const MAX_BLOCK_RANGE: u64 = 9;

fn rpc_url() -> String {
    // Ignores a missing `.env` file — CI or a shell with the var already
    // exported both work without one.
    let _ = dotenvy::dotenv();
    std::env::var("MAINNET_RPC_URL")
        .expect("MAINNET_RPC_URL must be set (see .env.example) to run this test")
}

/// Uniswap v2 USDC/WETH — one of the most actively traded pools on mainnet,
/// see `config/pools.toml` (pool id 0). Used here only as "a pool that is
/// certain to have emitted a log recently", not for anything registry-related.
const USDC_WETH_V2: alloy_primitives::Address =
    address!("B4e16d0168e52d35CaCD2c6185b44281Ec28C9Dc");

#[tokio::test]
#[ignore = "hits a live public RPC endpoint; run explicitly with `cargo test -- --ignored`"]
async fn get_logs_returns_recent_swaps_for_an_active_pool() {
    let provider = chain::connect(&rpc_url()).expect("connect should succeed");

    let head = provider
        .get_block_number()
        .await
        .expect("get_block_number should succeed");
    // This pool trades multiple times per block on average, so even a
    // window this small (bounded by the provider's per-call range limit)
    // should never come up empty.
    let from_block = head.saturating_sub(MAX_BLOCK_RANGE);

    let filter = Filter::new()
        .address(USDC_WETH_V2)
        .from_block(BlockNumberOrTag::Number(from_block))
        .to_block(BlockNumberOrTag::Number(head));

    let logs = provider
        .get_logs(&filter)
        .await
        .expect("get_logs should succeed");

    assert!(
        !logs.is_empty(),
        "expected at least one log for USDC/WETH in the last {MAX_BLOCK_RANGE} blocks"
    );
    for log in &logs {
        assert_eq!(log.address(), USDC_WETH_V2);
    }
}
