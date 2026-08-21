//! Verifies the checked-in `config/pools.toml` against live chain state.
//!
//! This is deliberately not part of `registry`'s own unit tests: it needs
//! network access, so it is marked `#[ignore]` and must be run explicitly
//! with `cargo test -p registry -- --ignored`. It exists because the pool
//! list was assembled by hand from block explorers, and the cheapest way to
//! catch a transcription mistake is to ask the chain itself what each pool's
//! `token0`/`token1` actually are.
//!
//! Uses a plain synchronous HTTP client against a free public RPC endpoint,
//! not the `chain` crate: that crate doesn't exist yet, and a one-shot
//! verification script is not a reason to build it early.

use alloy_primitives::Address;
use registry::Registry;
use serde_json::{json, Value};

const RPC_URL: &str = "https://ethereum-rpc.publicnode.com";
const REAL_CONFIG: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../config/pools.toml");

/// Uniswap v2 pair selectors: `token0()` and `token1()`.
const TOKEN0_SELECTOR: &str = "0x0dfe1681";
const TOKEN1_SELECTOR: &str = "0xd21220a7";

fn eth_call(to: Address, selector: &str) -> anyhow::Result<Address> {
    let body: Value = ureq::post(RPC_URL)
        .send_json(json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "eth_call",
            "params": [{"to": to.to_string(), "data": selector}, "latest"],
        }))?
        .body_mut()
        .read_json()?;

    let result = body
        .get("result")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow::anyhow!("eth_call for {to} returned no result: {body}"))?;

    // Result is a left-zero-padded 32-byte word; the address is the last 20
    // bytes (40 hex chars).
    let hex = result.trim_start_matches("0x");
    anyhow::ensure!(hex.len() >= 40, "eth_call result too short: {result}");
    let addr_hex = &hex[hex.len() - 40..];
    Ok(format!("0x{addr_hex}").parse()?)
}

#[test]
#[ignore = "hits a live public RPC endpoint; run explicitly with `cargo test -- --ignored`"]
fn every_pool_matches_its_on_chain_token0_and_token1() {
    let registry = Registry::load(REAL_CONFIG).expect("real config should load");

    for pool in &registry {
        let on_chain_token0 =
            eth_call(pool.address, TOKEN0_SELECTOR).expect("token0() call should succeed");
        let on_chain_token1 =
            eth_call(pool.address, TOKEN1_SELECTOR).expect("token1() call should succeed");

        assert_eq!(
            on_chain_token0, pool.token0.address,
            "pool {} ({}): config token0 does not match on-chain token0()",
            pool.id, pool.token0.symbol
        );
        assert_eq!(
            on_chain_token1, pool.token1.address,
            "pool {} ({}): config token1 does not match on-chain token1()",
            pool.id, pool.token1.symbol
        );
    }
}
