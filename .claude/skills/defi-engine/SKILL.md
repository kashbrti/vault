---
name: defi-engine
description: Architecture decisions, milestone scope, and working conventions for the DeFi arbitrage trading engine in this repo. Use when working on anything under engine/, planning or implementing a milestone, choosing tools or dependencies, or deciding what belongs in which crate.
---

# DeFi trading engine — decisions and conventions

A personal-scale engine that finds arbitrage across DEXs, sizes trades
properly, and executes atomically through Flashbots. Capital comes from one
source (personal funds). The purpose is learning the mathematics and the
mechanics, not competing with industrial searchers.

The full plan is in [`docs/design/README.md`](../../../docs/design/README.md).
This file records the decisions behind it and the rules for working on it, so
they do not have to be rediscovered or re-argued.

**Current status: skeleton only. Milestone M0a, not started.** The crates under
`engine/` contain documented responsibilities and no implementation.

## Decisions

Each of these was a real fork in the road. Revisit them deliberately, not by
accident.

**Historical before live.** Live ingestion means websockets, reorg handling,
and no ground truth to check against. Historical data is deterministic,
replayable, testable, and is the dataset the later milestones need anyway. Live
ingestion is M7, and nothing before it should assume a live connection.

**The data spine carries no protocol knowledge.** M0 moves raw logs to disk and
replays them in chain order without knowing what a pool is. An event is an
address, topics, and data. Pool semantics start at M1 with constant-product
pairs (Uniswap v2 and forks), and concentrated liquidity (Uniswap v3) follows
in M2. This keeps the pipeline correct before it is clever.

**Rust from the beginning, for the whole engine.** The state replica and the
decoders run in the live loop later, so writing them twice buys nothing, and
`alloy` is needed anyway for `revm` at M3. Python arrives later for research and
analysis over the same Parquet files, not as a first implementation to be
thrown away.

**Use `cryo` for extraction; do not write a fetching layer.**
[cryo](https://github.com/paradigmxyz/cryo) already extracts logs to Parquet
incrementally and idempotently, and ships a Uniswap example pulling exactly
these events. The parts worth owning are decoding, maintaining state, and
verifying it against the chain.

**Parquet is the interchange format.** Rust writes and reads it; Python reads
it later with DuckDB or Polars. Neither side has to call the other.

**Mainnet, not an L2.** Counterintuitive given L2s are cheaper to trade on, but
12-second blocks mean ~7,200 blocks/day against ~43,000 for Base and ~345,000
for Arbitrum. For a data spine, mainnet is by far the easier target. L2s are an
M9 experiment.

**A curated pool list, not factory discovery.** ~100 high-liquidity pools in a
checked-in config. Discovery by crawling `PairCreated` / `PoolCreated` is a
breadth problem; the data spine is a correctness problem. Breadth comes later.

**No database.** At this scale it is Parquet files plus a config file, queried
with DuckDB when needed. Introduce a database only when there is a query that
genuinely needs one.

**Keep the raw logs, always.** Re-fetching is the expensive part; re-decoding
should be free. Raw extracted files are never modified in place, and decoded
output is written alongside them.

**Verification is the deliverable, not the data.** The point of the data spine
is proving the off-chain view of state is exactly what the chain thinks it is.
If the replica drifts by one event, every profit number downstream is fiction,
and it will not surface until real money is at risk.

**Constant-product first because it is self-correcting.** A v2 `Sync` event
carries absolute reserves, so every event resets state to truth and drift is
impossible. Uniswap v3's `Swap` gives absolute `sqrtPriceX96`, `liquidity` and
`tick` — self-correcting for the current range — but the tick map needs every
`Mint`/`Burn` since pool inception, or storage reads. When M2 arrives, fetch
tick data lazily on demand rather than backfilling it.

## Milestones

Implement in order. Each lands with its acceptance test, and the test is what
the milestone is judged on.

| ID | Milestone | Done when |
| --- | --- | --- |
| M0a | Extraction: curated pool list, cryo pulling raw logs into Parquet | Re-running is idempotent and incremental, a manifest records what is on disk, and an independent re-fetch of sampled blocks returns the identical logs |
| M0b | Event spine: ordered, protocol-agnostic event stream plus replay driver | Iteration is deterministic and ordered by `(block, tx_index, log_index)`, counts match the raw files, throughput measured |
| M1 | Constant-product replica: decode `Sync`/`Swap`, maintain reserves | Replica state matches `eth_call` to `getReserves` exactly, over random (pool, block) samples |
| M2 | Concentrated liquidity replica: `sqrtPriceX96`, `liquidity`, `tick`, lazy tick fetch | Matches `slot0` and `liquidity` via `eth_call`, and a tick-crossing quote matches on-chain |
| M3 | Pricing and sizing library | Quotes match a `revm` execution of the real pool bytecode to the wei |
| M4 | Offline arbitrage finder | Independently rediscovers arbitrages that actually landed, misses explained |
| M5 | Executor contract | Foundry replays an M4 opportunity on a fork and it nets a profit on-chain |
| M6 | Convex router | Can quantify what splitting gains over single routes |
| M7 | Shadow mode (first live code) | A week of logged would-be bids to compare against what landed |
| M8 | Live, small | Realised profit distribution understood, including revert rate |
| M9 | Experiments: L2s, bid shading, LVR-based pool selection, CEX–DEX | By interest |

## Layout

Foundry stays at the repo root (`src/`, `test/`, `script/`). The Rust workspace
is `engine/`. Extracted data goes in `data/`, gitignored.

Crates that exist (M0 only — later crates are added when their milestone
starts, not stubbed ahead of time):

- `chain` — narrow interface over an RPC provider; everything that talks to a
  node goes through it
- `registry` — curated pool list and immutable metadata; assigns the stable
  integer ids the hot path uses
- `extract` — invokes cryo, owns the `data/` layout and the extraction manifest
- `eventlog` — ordered, protocol-agnostic event stream over the Parquet
- `replay` — walks a block range and feeds a consumer

Later: `venues` (pricing math), `state` (replica), `sim` (revm), `search`,
`strategy`, `exec`.

## Conventions

- **Do not implement ahead of the current milestone.** The skeleton is empty on
  purpose. Stubs for future work rot before they are used.
- **Every milestone lands with its acceptance test.** A milestone without its
  test is not done, regardless of how much code exists.
- **No floating point in anything that builds a transaction.** Floats are for
  scoring and search; final amounts are integers, validated in the EVM.
- **Analytic math needs a differential test against the EVM.** Any disagreement
  above a tight tolerance is a bug to investigate, not a threshold to widen.
- **One implementation of the pricing math.** If Python needs it later, bind to
  the Rust via `pyo3`. Two implementations that "agree" is a bug waiting to
  happen.
- **The replica must be addressable by `(block, tx_index)`,** not just by
  block. Backruns need the state after a specific pending transaction.
- **Secrets follow the existing pattern:** `.env` locally, `.env.example`
  committed with placeholder names, `.env` gitignored. The searcher identity
  key holds no funds and stays separate from any key that signs transactions.

## Do not reach for

- A general indexing framework (Ponder, Subsquid, Envio). They are built for
  serving app queries and hide precisely the decode-and-apply logic this
  project exists to get right.
- Postgres, or any database, before there is a query that needs one.
- Backfilling every `Mint`/`Burn` to build v3 tick maps. Fetch lazily.
- Websockets or reorg handling before M7.
- Flash loans. They change which opportunities are profitable, not which are
  findable, and add gas and complexity to a path still being made correct.
- Sandwiching. Out of scope by choice: arbitrage and backruns do not require
  making someone else's execution worse.

## Useful commands

```shell
# Engine
cd engine && cargo check && cargo test
cargo fmt --all && cargo clippy --all-targets

# Contracts (repo root)
forge build && forge test

# Extraction, roughly (see cryo's examples/uniswap.sh for the real thing)
cryo logs \
    --label pools \
    --blocks <start>:<end> \
    --contract <address>... \
    --subdirs datatype \
    --reorg-buffer 1000 \
    --output-dir data/raw \
    --rpc $MAINNET_RPC_URL
```

## Open questions

Not yet decided; ask before assuming an answer.

- RPC provider and budget. `eth_getLogs` range limits and compute-unit costs
  are the binding constraint during extraction.
- How much history to keep. A week is ~50k blocks and enough for M4; a month
  costs 4x and makes volatility-regime comparisons possible.
- Which specific ~100 pools, and how they were chosen.
