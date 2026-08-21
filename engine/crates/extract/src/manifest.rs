//! Extraction manifest: what was requested and what landed on disk.

use std::path::{Path, PathBuf};

use anyhow::{bail, Context};
use registry::PoolId;
use serde::{Deserialize, Serialize};

/// Inclusive-start, exclusive-end block range, matching cryo's `start:end`
/// interpretation (`--blocks 100:200` covers 100..=199).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockRange {
    pub start: u64,
    pub end: u64,
}

impl BlockRange {
    pub fn new(start: u64, end: u64) -> anyhow::Result<Self> {
        if end <= start {
            bail!("block range end ({end}) must be greater than start ({start})");
        }
        Ok(Self { start, end })
    }

    pub fn len(&self) -> u64 {
        self.end - self.start
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Parses cryo's `START:END` form.
    pub fn parse(s: &str) -> anyhow::Result<Self> {
        let (start, end) = s
            .split_once(':')
            .with_context(|| format!("expected START:END block range, got {s:?}"))?;
        let start: u64 = start
            .trim()
            .parse()
            .with_context(|| format!("parsing block range start in {s:?}"))?;
        let end: u64 = end
            .trim()
            .parse()
            .with_context(|| format!("parsing block range end in {s:?}"))?;
        Self::new(start, end)
    }
}

impl std::fmt::Display for BlockRange {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.start, self.end)
    }
}

/// One pool recorded in the manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestPool {
    pub id: PoolId,
    /// Checksummed hex address, as alloy formats it.
    pub address: String,
}

/// Written after each successful extraction so the contents of `data/` are
/// self-describing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub schema_version: u32,
    /// RFC 3339 UTC timestamp.
    pub extracted_at: String,
    pub cryo_version: String,
    /// RPC URL with API key / path secret redacted.
    pub rpc_endpoint: String,
    pub blocks: BlockRange,
    pub pools: Vec<ManifestPool>,
    pub label: String,
    /// Directory cryo wrote into (usually `data/raw`), relative to repo root
    /// when possible.
    pub output_dir: String,
    /// Parquet files present under `output_dir` after the run, relative to
    /// `output_dir`.
    pub files: Vec<String>,
    /// Sub-ranges of `blocks` not covered by any on-disk Parquet chunk.
    pub gaps: Vec<BlockRange>,
}

impl Manifest {
    pub const SCHEMA_VERSION: u32 = 1;

    pub fn write_to(&self, path: impl AsRef<Path>) -> anyhow::Result<()> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating manifest parent {}", parent.display()))?;
        }
        let json = serde_json::to_string_pretty(self).context("serializing manifest")?;
        std::fs::write(path, json)
            .with_context(|| format!("writing manifest to {}", path.display()))?;
        Ok(())
    }

    pub fn read_from(path: impl AsRef<Path>) -> anyhow::Result<Self> {
        let path = path.as_ref();
        let contents = std::fs::read_to_string(path)
            .with_context(|| format!("reading manifest at {}", path.display()))?;
        serde_json::from_str(&contents)
            .with_context(|| format!("parsing manifest at {}", path.display()))
    }
}

/// Parses a cryo logs filename like
/// `ethereum__logs__pools__25802588_to_25802687.parquet` into an inclusive
/// block span, returned as a half-open [`BlockRange`].
pub fn range_from_parquet_name(name: &str) -> Option<BlockRange> {
    let stem = name.strip_suffix(".parquet")?;
    let (_, span) = stem.rsplit_once("__")?;
    let (start, end_incl) = span.split_once("_to_")?;
    let start: u64 = start.parse().ok()?;
    let end_incl: u64 = end_incl.parse().ok()?;
    // Filename end is inclusive; convert to exclusive.
    BlockRange::new(start, end_incl.checked_add(1)?).ok()
}

/// Lists `.parquet` files under `dir` (non-recursive into `.cryo`), returning
/// paths relative to `dir`.
pub fn list_parquet_files(dir: impl AsRef<Path>) -> anyhow::Result<Vec<PathBuf>> {
    let dir = dir.as_ref();
    let mut out = Vec::new();
    if !dir.exists() {
        return Ok(out);
    }
    for entry in walk_parquet(dir)? {
        let rel = entry
            .strip_prefix(dir)
            .with_context(|| {
                format!(
                    "stripping prefix {} from {}",
                    dir.display(),
                    entry.display()
                )
            })?
            .to_path_buf();
        out.push(rel);
    }
    out.sort();
    Ok(out)
}

fn walk_parquet(dir: &Path) -> anyhow::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    for entry in
        std::fs::read_dir(dir).with_context(|| format!("reading directory {}", dir.display()))?
    {
        let entry = entry?;
        let path = entry.path();
        let name = entry.file_name();
        if name == ".cryo" {
            continue;
        }
        if path.is_dir() {
            out.extend(walk_parquet(&path)?);
        } else if path.extension().and_then(|e| e.to_str()) == Some("parquet") {
            out.push(path);
        }
    }
    Ok(out)
}

/// Merges overlapping/adjacent half-open ranges.
pub fn merge_ranges(mut ranges: Vec<BlockRange>) -> Vec<BlockRange> {
    if ranges.is_empty() {
        return ranges;
    }
    ranges.sort_by_key(|r| r.start);
    let mut merged = vec![ranges[0]];
    for r in ranges.into_iter().skip(1) {
        let last = merged.last_mut().expect("merged non-empty");
        if r.start <= last.end {
            last.end = last.end.max(r.end);
        } else {
            merged.push(r);
        }
    }
    merged
}

/// Returns the sub-ranges of `requested` not covered by `covered`.
pub fn find_gaps(requested: BlockRange, covered: &[BlockRange]) -> Vec<BlockRange> {
    let covered = merge_ranges(covered.to_vec());
    let mut gaps = Vec::new();
    let mut cursor = requested.start;
    for c in covered {
        if c.end <= cursor {
            continue;
        }
        if c.start > cursor {
            let gap_end = c.start.min(requested.end);
            if gap_end > cursor {
                gaps.push(BlockRange {
                    start: cursor,
                    end: gap_end,
                });
            }
        }
        cursor = cursor.max(c.end);
        if cursor >= requested.end {
            break;
        }
    }
    if cursor < requested.end {
        gaps.push(BlockRange {
            start: cursor,
            end: requested.end,
        });
    }
    gaps
}

/// Collects block ranges covered by Parquet files under `output_dir`.
pub fn covered_ranges(output_dir: impl AsRef<Path>) -> anyhow::Result<Vec<BlockRange>> {
    let files = list_parquet_files(output_dir)?;
    let mut ranges = Vec::new();
    for rel in files {
        let name = rel
            .file_name()
            .and_then(|n| n.to_str())
            .with_context(|| format!("non-utf8 parquet name {}", rel.display()))?;
        if let Some(range) = range_from_parquet_name(name) {
            ranges.push(range);
        }
    }
    Ok(merge_ranges(ranges))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_block_range() {
        let r = BlockRange::parse("100:200").unwrap();
        assert_eq!(
            r,
            BlockRange {
                start: 100,
                end: 200
            }
        );
        assert_eq!(r.len(), 100);
        assert_eq!(r.to_string(), "100:200");
    }

    #[test]
    fn rejects_empty_or_inverted_range() {
        assert!(BlockRange::parse("10:10").is_err());
        assert!(BlockRange::parse("20:10").is_err());
    }

    #[test]
    fn parses_cryo_parquet_filename() {
        let r =
            range_from_parquet_name("ethereum__logs__pools__25802588_to_25802687.parquet").unwrap();
        assert_eq!(
            r,
            BlockRange {
                start: 25_802_588,
                end: 25_802_688
            }
        );
    }

    #[test]
    fn find_gaps_detects_holes() {
        let requested = BlockRange::new(100, 200).unwrap();
        let covered = vec![
            BlockRange::new(100, 130).unwrap(),
            BlockRange::new(150, 200).unwrap(),
        ];
        assert_eq!(
            find_gaps(requested, &covered),
            vec![BlockRange {
                start: 130,
                end: 150
            }]
        );
    }

    #[test]
    fn find_gaps_empty_when_fully_covered() {
        let requested = BlockRange::new(100, 200).unwrap();
        let covered = vec![BlockRange::new(100, 200).unwrap()];
        assert!(find_gaps(requested, &covered).is_empty());
    }

    #[test]
    fn manifest_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("manifest.json");
        let m = Manifest {
            schema_version: Manifest::SCHEMA_VERSION,
            extracted_at: "2026-08-21T00:00:00Z".into(),
            cryo_version: "cryo 0.3.2".into(),
            rpc_endpoint: "https://eth-mainnet.g.alchemy.com/v2/REDACTED".into(),
            blocks: BlockRange { start: 1, end: 100 },
            pools: vec![ManifestPool {
                id: 0,
                address: "0xB4e16d0168e52d35CaCD2c6185b44281Ec28C9Dc".into(),
            }],
            label: "pools".into(),
            output_dir: "data/raw".into(),
            files: vec!["logs__pools/x.parquet".into()],
            gaps: vec![],
        };
        m.write_to(&path).unwrap();
        let loaded = Manifest::read_from(&path).unwrap();
        assert_eq!(loaded, m);
    }
}
