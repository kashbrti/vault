# engine

Rust workspace for the trading engine. See [`docs/design`](../docs/design/README.md)
for the plan this implements and the milestone definitions.

**Status: skeleton.** The crates exist with their responsibilities documented;
none of them are implemented yet. Current milestone is M0a.

## Crates

Only the M0 crates exist so far. Later milestones add their own (`venues` for
pricing, `sim` for revm, `search`, `strategy`, `exec`); they are deliberately
not stubbed out ahead of time.

| Crate | Milestone | Responsibility |
| --- | --- | --- |
| `chain` | M0a | Narrow interface over an RPC provider, plus endpoint config. Everything that talks to a node goes through here, so swapping hosted RPC for a local node is a config change. |
| `registry` | M0a | The curated pool list and its immutable metadata. Address, venue, token pair, decimals, fee, creation block. No discovery crawl. |
| `extract` | M0a | Orchestrates `cryo` and records what has been extracted. Owns the on-disk layout under `data/` and the manifest that describes it. |
| `eventlog` | M0b | Reads the extracted Parquet and yields events in canonical chain order. Protocol-agnostic: an event is an address, topics, and data. |
| `replay` | M0b | Walks a block range through `eventlog` and hands each event to a consumer. The future home of the search loop, so its interface should not assume it is offline. |

## Intended dependencies

Recorded here rather than in the manifests so that the skeleton stays empty
until each piece is actually built.

- `alloy` — chain primitives, RPC client, and typed event decoding via the
  `sol!` macro. Needed from M1 onwards for decoding, and later for `revm`.
- `polars` or `arrow` + `parquet` — reading the extracted files. Polars is the
  more ergonomic option and matches what `cryo` itself uses.
- `serde` + `toml` — registry and config files.
- `tokio` — async RPC. Not needed for the offline path; add it when `chain`
  gets a real implementation.
- `tracing` — structured logs, which become the evaluation dataset later.
- `eyre` or `anyhow` — error handling at the binary boundary.

## Conventions

- Data lives in `data/` at the repo root and is gitignored. Raw extracted files
  are never modified in place; decoded output is written alongside them so that
  re-decoding never requires re-fetching.
- Nothing that builds a transaction may use floating point. Floats are for
  scoring and search only.
- Each milestone lands with its acceptance test, and the test is what the
  milestone is judged on, not the feature.

## Commands

```shell
cargo check      # from this directory
cargo test
cargo fmt --all
cargo clippy --all-targets
```
