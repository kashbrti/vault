# engine

Rust workspace for the trading engine. See [`docs/design`](../docs/design/README.md)
for the plan this implements and the milestone definitions.

**Status: M0a done.** `chain`, `registry`, and `extract` are implemented with
the M0a acceptance test. Next is M0b (`eventlog` / `replay`).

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

Recorded here rather than in the manifests so that crates stay empty until
built. Entries below reflect what has landed.

- `alloy-*` (`registry`: `alloy-primitives`; `chain`: `alloy-provider`,
  `alloy-rpc-types-eth`) — chain primitives, the RPC provider/client, and
  typed event decoding via the `sol!` macro. Full event decoding is needed
  from M1 onwards, and later for `revm`.
- `extract` — invokes the `cryo` CLI (not a Rust crate dependency); uses
  `clap`, `serde_json`, `chrono`, `dotenvy`, `url`, and `registry`.
- `polars` or `arrow` + `parquet` — reading the extracted files (M0b). Polars
  is the more ergonomic option and matches what `cryo` itself uses.
- `serde` + `toml` — registry and config files. In use by `registry`.
- `tokio` — async RPC for `alloy-provider`. Currently a `chain` dev-dependency
  (live tests); used on the hot path once live ingestion arrives.
- `tracing` — structured logs, which become the evaluation dataset later.
- `anyhow` — error handling at the binary boundary (`registry`, `chain`,
  `extract`).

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

# Extract curated pool logs (needs cryo on PATH + MAINNET_RPC_URL).
# END is exclusive. Use --reorg-buffer 0 when pulling right up to head.
cargo run -p extract -- --blocks START:END --reorg-buffer 0

# M0a acceptance (live RPC + cryo):
cargo test -p extract --test m0a_acceptance -- --ignored --nocapture

# Tiny smoke without the Rust binary:
./scripts/cryo_smoke.sh
```
