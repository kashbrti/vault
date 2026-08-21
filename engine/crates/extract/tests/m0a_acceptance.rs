//! M0a acceptance: idempotent extract, manifest ↔ disk, sample re-fetch.
//!
//! Run explicitly (needs cryo, MAINNET_RPC_URL, network):
//!   cargo test -p extract --test m0a_acceptance -- --ignored --nocapture

use std::collections::BTreeSet;

use alloy_primitives::Address;
use alloy_provider::Provider;
use alloy_rpc_types_eth::{BlockNumberOrTag, Filter};
use extract::{
    assert_manifest_matches_disk, diff_log_sets, load_logs_from_parquet, parquet_content_hashes,
    run_extraction, BlockRange, DataPaths, ExtractRequest, LogFingerprint,
};
use registry::Registry;

const REAL_CONFIG: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../config/pools.toml");

/// How many blocks to extract for the acceptance run. Small enough for Alchemy
/// free tier; large enough to almost always contain swaps on these pools.
const WINDOW: u64 = 36;

/// How many non-empty blocks to re-fetch independently via `eth_getLogs`.
const SAMPLE_BLOCKS: usize = 5;

fn rpc_url() -> String {
    let _ = dotenvy::dotenv();
    std::env::var("MAINNET_RPC_URL")
        .expect("MAINNET_RPC_URL must be set (see .env.example) to run this test")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "hits live RPC + cryo; run with cargo test -p extract --test m0a_acceptance -- --ignored"]
async fn extraction_is_idempotent_and_matches_independent_get_logs() {
    let rpc = rpc_url();
    let registry = Registry::load(REAL_CONFIG).expect("registry loads");
    let addresses: Vec<Address> = registry.addresses().collect();

    let provider = chain::connect(&rpc).expect("connect");
    let head = provider.get_block_number().await.expect("eth_blockNumber");
    // Stay a bit below tip so the window is stable across the two cryo runs.
    let end = head.saturating_sub(32);
    let start = end.saturating_sub(WINDOW);
    let blocks = BlockRange::new(start, end).expect("range");

    let tmp = tempfile::tempdir().expect("tempdir");
    let paths = DataPaths::under(tmp.path().join("data"));

    let mut req = ExtractRequest::new(registry.clone(), blocks, rpc.clone(), paths.clone());
    req.cryo.reorg_buffer = 0;
    req.cryo.chunk_size = WINDOW;
    req.cryo.inner_request_size = 9;
    req.cryo.requests_per_second = 5;
    req.cryo.max_concurrent_requests = 1;

    let manifest1 = run_extraction(&req).expect("first extract");
    assert!(
        manifest1.gaps.is_empty(),
        "first extract left gaps: {:?}",
        manifest1.gaps
    );
    assert_manifest_matches_disk(&manifest1, &paths.raw).expect("manifest ↔ disk after first run");

    let hashes1 = parquet_content_hashes(&paths.raw).expect("hash after first run");
    assert!(!hashes1.is_empty(), "expected at least one parquet file");

    let manifest2 = run_extraction(&req).expect("second extract (idempotent)");
    assert!(manifest2.gaps.is_empty(), "second extract left gaps");
    assert_manifest_matches_disk(&manifest2, &paths.raw).expect("manifest ↔ disk after second run");

    let hashes2 = parquet_content_hashes(&paths.raw).expect("hash after second run");
    assert_eq!(
        hashes1, hashes2,
        "re-running extract rewrote parquet contents (not idempotent)"
    );

    let parquet_logs =
        load_logs_from_parquet(&paths.raw, blocks, &addresses).expect("load parquet logs");
    assert!(
        !parquet_logs.is_empty(),
        "expected some logs in window {blocks} for curated pools"
    );

    // Prefer blocks that actually have logs so the sample is meaningful.
    let mut candidate_blocks: Vec<u64> = parquet_logs
        .iter()
        .map(|l| l.block_number)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    if candidate_blocks.len() > SAMPLE_BLOCKS {
        // Spread across the window rather than taking only the first few.
        let step = candidate_blocks.len() / SAMPLE_BLOCKS;
        candidate_blocks = candidate_blocks
            .into_iter()
            .enumerate()
            .filter(|(i, _)| i % step == 0)
            .map(|(_, b)| b)
            .take(SAMPLE_BLOCKS)
            .collect();
    }

    let mut rpc_logs = BTreeSet::new();
    for block in &candidate_blocks {
        let filter = Filter::new()
            .address(addresses.clone())
            .from_block(BlockNumberOrTag::Number(*block))
            .to_block(BlockNumberOrTag::Number(*block));
        let logs = provider.get_logs(&filter).await.expect("get_logs");
        for log in &logs {
            rpc_logs.insert(LogFingerprint::from_alloy_log(log).expect("fingerprint"));
        }
    }

    let sample_range = {
        let min = *candidate_blocks.iter().min().unwrap();
        let max = *candidate_blocks.iter().max().unwrap();
        BlockRange::new(min, max + 1).unwrap()
    };
    let parquet_sample: BTreeSet<_> = parquet_logs
        .into_iter()
        .filter(|l| candidate_blocks.binary_search(&l.block_number).is_ok())
        .collect();

    let (only_parquet, only_rpc) = diff_log_sets(&parquet_sample, &rpc_logs);
    assert!(
        only_parquet.is_empty() && only_rpc.is_empty(),
        "parquet vs eth_getLogs mismatch for blocks {candidate_blocks:?} in {sample_range}:\n  only_in_parquet={}\n  only_in_rpc={}",
        only_parquet.len(),
        only_rpc.len(),
    );
}
