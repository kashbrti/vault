//! M0a verification helpers: manifest ↔ disk, and Parquet ↔ independent RPC.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use alloy_primitives::{Address, Bytes, B256};
use anyhow::{bail, Context};
use polars::prelude::*;
use sha2::{Digest, Sha256};

use crate::manifest::{list_parquet_files, BlockRange, Manifest};

/// Canonical fingerprint of one raw log, used to compare cryo Parquet against
/// an independent `eth_getLogs` re-fetch without caring about presentation.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct LogFingerprint {
    pub block_number: u64,
    pub transaction_index: u64,
    pub log_index: u64,
    pub address: Address,
    pub topics: Vec<B256>,
    pub data: Bytes,
}

impl LogFingerprint {
    pub fn from_alloy_log(log: &alloy_rpc_types_eth::Log) -> anyhow::Result<Self> {
        let block_number = log.block_number.context("log missing block_number")?;
        let transaction_index = log
            .transaction_index
            .context("log missing transaction_index")?;
        let log_index = log.log_index.context("log missing log_index")?;
        Ok(Self {
            block_number,
            transaction_index,
            log_index,
            address: log.address(),
            topics: log.topics().to_vec(),
            data: log.data().data.clone(),
        })
    }
}

/// Asserts every file listed in the manifest exists under `raw_dir`, and that
/// every Parquet file on disk is listed (relative paths).
pub fn assert_manifest_matches_disk(
    manifest: &Manifest,
    raw_dir: impl AsRef<Path>,
) -> anyhow::Result<()> {
    let raw_dir = raw_dir.as_ref();
    let on_disk: BTreeSet<String> = list_parquet_files(raw_dir)?
        .into_iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    let listed: BTreeSet<String> = manifest.files.iter().cloned().collect();

    let missing: Vec<_> = listed.difference(&on_disk).cloned().collect();
    let extra: Vec<_> = on_disk.difference(&listed).cloned().collect();
    if !missing.is_empty() || !extra.is_empty() {
        bail!(
            "manifest does not match disk under {}: missing_from_disk={missing:?} extra_on_disk={extra:?}",
            raw_dir.display()
        );
    }
    Ok(())
}

/// SHA-256 of every Parquet file under `raw_dir`, keyed by relative path.
/// Used to prove a re-run did not rewrite existing chunks.
pub fn parquet_content_hashes(
    raw_dir: impl AsRef<Path>,
) -> anyhow::Result<BTreeMap<String, String>> {
    let raw_dir = raw_dir.as_ref();
    let mut out = BTreeMap::new();
    for rel in list_parquet_files(raw_dir)? {
        let abs = raw_dir.join(&rel);
        let bytes = std::fs::read(&abs).with_context(|| format!("reading {}", abs.display()))?;
        let digest = Sha256::digest(&bytes);
        out.insert(rel.to_string_lossy().into_owned(), hex::encode(digest));
    }
    Ok(out)
}

/// Loads raw logs from cryo Parquet under `raw_dir` for the given half-open
/// block range and contract address set. Duplicate rows across overlapping
/// files are collapsed via [`BTreeSet`].
pub fn load_logs_from_parquet(
    raw_dir: impl AsRef<Path>,
    blocks: BlockRange,
    addresses: &[Address],
) -> anyhow::Result<BTreeSet<LogFingerprint>> {
    let raw_dir = raw_dir.as_ref();
    let files = list_parquet_files(raw_dir)?;
    if files.is_empty() {
        bail!("no parquet files under {}", raw_dir.display());
    }

    let abs_files: Vec<PathBuf> = files.iter().map(|r| raw_dir.join(r)).collect();
    let frames = abs_files
        .iter()
        .map(|path| {
            let pl_path = PlRefPath::try_from_path(path)
                .map_err(|e| anyhow::anyhow!("parquet path {}: {e}", path.display()))?;
            LazyFrame::scan_parquet(pl_path, ScanArgsParquet::default())
                .map_err(|e| anyhow::anyhow!("scanning {}: {e}", path.display()))
        })
        .collect::<anyhow::Result<Vec<_>>>()?;

    let lazy = concat(&frames, UnionArgs::default())
        .map_err(|e| anyhow::anyhow!("concatenating parquet scans: {e}"))?;
    let df = lazy
        .filter(
            col("block_number")
                .gt_eq(lit(blocks.start as u32))
                .and(col("block_number").lt(lit(blocks.end as u32))),
        )
        .collect()
        .map_err(|e| anyhow::anyhow!("collecting parquet logs: {e}"))?;

    let allow: BTreeSet<[u8; 20]> = addresses.iter().map(|a| *a.as_ref()).collect();

    let mut out = BTreeSet::new();
    let n = df.height();
    let block_numbers = df.column("block_number")?.u32()?;
    let tx_indices = df.column("transaction_index")?.u32()?;
    let log_indices = df.column("log_index")?.u32()?;
    let addrs = df.column("address")?.binary()?;
    let data_col = df.column("data")?.binary()?;
    let topic_bins = (0..4)
        .map(|i| df.column(&format!("topic{i}"))?.binary())
        .collect::<PolarsResult<Vec<_>>>()?;

    for i in 0..n {
        let addr_bytes = addrs.get(i).context("null address in parquet")?;
        if addr_bytes.len() != 20 {
            bail!("address column length {} at row {i}", addr_bytes.len());
        }
        let mut addr_arr = [0u8; 20];
        addr_arr.copy_from_slice(addr_bytes);
        if !allow.is_empty() && !allow.contains(&addr_arr) {
            continue;
        }

        let mut topics = Vec::new();
        for tb in &topic_bins {
            if let Some(bytes) = tb.get(i) {
                if bytes.len() == 32 {
                    topics.push(B256::from_slice(bytes));
                } else if !bytes.is_empty() {
                    bail!("topic length {} at row {i}", bytes.len());
                }
            }
        }

        let data = data_col.get(i).unwrap_or_default();
        out.insert(LogFingerprint {
            block_number: block_numbers.get(i).context("null block_number")? as u64,
            transaction_index: tx_indices.get(i).context("null transaction_index")? as u64,
            log_index: log_indices.get(i).context("null log_index")? as u64,
            address: Address::from(addr_arr),
            topics,
            data: Bytes::copy_from_slice(data),
        });
    }

    Ok(out)
}

/// Symmetric difference for assertion messages.
pub fn diff_log_sets(
    parquet: &BTreeSet<LogFingerprint>,
    rpc: &BTreeSet<LogFingerprint>,
) -> (Vec<LogFingerprint>, Vec<LogFingerprint>) {
    let only_parquet: Vec<_> = parquet.difference(rpc).cloned().collect();
    let only_rpc: Vec<_> = rpc.difference(parquet).cloned().collect();
    (only_parquet, only_rpc)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::range_from_parquet_name;

    #[test]
    fn fingerprint_ord_is_by_chain_order_key() {
        let a = LogFingerprint {
            block_number: 1,
            transaction_index: 0,
            log_index: 0,
            address: Address::ZERO,
            topics: vec![],
            data: Bytes::new(),
        };
        let b = LogFingerprint {
            block_number: 1,
            transaction_index: 0,
            log_index: 1,
            address: Address::ZERO,
            topics: vec![],
            data: Bytes::new(),
        };
        assert!(a < b);
    }

    #[test]
    fn range_helper_still_parses_smoke_filename() {
        let r =
            range_from_parquet_name("ethereum__logs__pools__25802668_to_25802717.parquet").unwrap();
        assert_eq!(r.start, 25_802_668);
        assert_eq!(r.end, 25_802_718);
    }
}
