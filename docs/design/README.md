# DeFi trading engine — design plan

A personal-scale engine for experimenting with DeFi trading models: find
arbitrage across DEXs, size the trade properly, and execute it atomically
through Flashbots. Capital comes from one source (the `Vault` in this repo,
funded with own money). The point is to learn the mathematics and the
mechanics, not to compete with industrial searchers.

## How the pieces fit together

Everything is one loop, running once per event (a new block, or a pending
transaction we get told about):

```
  events ──▶ [1] state replica ──▶ [3] search ──▶ [4] decide ──▶ [5] execute
                    │                  │                              │
                    └──▶ [2] simulator ◀┘                             ▼
                                                              on-chain result
                                                                      │
                                                              [6] record it
```

**[1] State replica** — an in-memory copy of every pool we care about
(reserves, or tick/liquidity for concentrated pools), kept current from swap
events. This exists so the search never has to make network calls. It has to
be forkable: "apply this pending transaction on top, then search."

**[2] Simulator** — a local EVM (`revm`) running against that state. It is the
ground truth. The analytic math proposes a trade; the EVM confirms the exact
number of wei that comes out. Nothing gets submitted that has not been executed
locally first.

**[3] Search** — given the state, find profitable trades. Two sub-steps that
are easy to conflate and shouldn't be: *which* route (a graph problem over
tokens and pools) and *how much* to trade on it (a one-dimensional optimisation).

**[4] Decide** — profit is not the objective, expected profit is. Subtract gas,
subtract the bid you have to pay the block builder to get included, weigh by
the probability that you actually win. Then apply spend limits.

**[5] Execute** — build a bundle, send it to Flashbots, sign it with a searcher
key. The bundle either lands atomically or does not land at all.

**[6] Record** — every event, candidate, decision, and outcome goes into a log.
This is what turns the project into a research platform rather than a bot: the
same search core is driven in three modes — replay over historical blocks,
shadow mode (live but submitting nothing), and live — and the recorded output
is how you compare them.

Building the same core for all three modes matters. The classic failure is a
backtest and a live system that are two different programs; here only the event
source and the sink change.

## The math you need to start

**Pools as functions.** A pool takes an input amount and returns an output. For
Uniswap v2 with fee $\gamma = 0.997$ and reserves $(x, y)$:

$$\text{out}(\Delta) = \frac{\gamma \Delta y}{x + \gamma \Delta}$$

**One useful fact makes sizing easy.** Along a fixed route, output is an
increasing, concave function of input. So profit (output − input − gas) is
concave, hence has a single maximum: ternary search or golden-section search
finds the global optimum, with no local minima to worry about. This holds for
any chain of pools, of any type.

**And a closed form for the simple case.** Two constant-product pools in series
behave exactly like one constant-product pool. For pool 1 = $(a_1, b_1)$ and
pool 2 = $(b_2, a_2)$:

$$E_a = \frac{a_1 b_2}{b_2 + \gamma_2 b_1}, \qquad
  E_b = \frac{\gamma_2 a_2 b_1}{b_2 + \gamma_2 b_1}, \qquad
  x^\star = \frac{\sqrt{\gamma_1 E_a E_b} - E_a}{\gamma_1}$$

with a profit existing exactly when $\gamma_1 E_b > E_a$. Implement this first
and use it as the reference to check the generic search against.

**Finding routes: negative cycles.** Build a graph where tokens are nodes and
pool directions are edges weighted $w = -\log(\gamma \cdot p)$, with $p$ the
marginal price. A cycle is profitable at the margin exactly when its weights
sum to something negative. Bellman-Ford finds one. Useful property: this test
is exact for *existence* — if no negative cycle, no trade size is profitable.

**The trap to avoid.** That test says nothing about *how much* profit. A big
price gap across a shallow pool is worth cents; a small gap across a deep pool
is worth real money. So use the marginal test as a filter to shortlist
candidates, then size each one properly, then rank by actual profit.

**The next step up.** Optimal routing across many venues at once (splitting a
trade across parallel pools) is a convex optimisation problem, so it solves to
a global optimum, and arbitrage detection falls out as a special case. This is
the Angeris–Chitra–Evans–Boyd result in the reading list; the follow-up paper
gives a decomposition where you solve one small problem per pool. Worth
building at milestone M4, not before.

## Execution: Flashbots in one page

Atomic arbitrage needs the whole trade in one transaction, included without
being front-run, and not included at all if it would lose money. That is what
a bundle gives you.

- A **bundle** is an ordered list of transactions that execute atomically in a
  block. Submit with `eth_sendBundle` to a builder endpoint; simulate first
  with `eth_callBundle`.
- Requests are signed with an `X-Flashbots-Signature` header using a **searcher
  identity key**. This key holds no funds — it exists so builders can track
  your reputation. Keep it separate from the key that signs transactions.
- If your bundle reverts, it is not included, so you pay nothing. This is the
  main safety property to lean on.
- You pay for inclusion either through priority fee or by sending ETH directly
  to `block.coinbase` inside the trade, conditional on the profit being real.
  The second is how you bid a fraction of realised profit rather than a guess.
- **MEV-Share** is the accessible entry point. Flashbots publishes hints about
  protected transactions, and you submit a bundle that backruns one via
  `mev_sendBundle`. Since flow is hinted rather than broadcast to the public
  mempool, this is less of a raw latency race than top-of-block arbitrage, and
  the originating user gets refunded part of the value. Start here.
- Blocks today are built by **BuilderNet**, which refunds part of the block's
  value back to the parties whose orderflow created it. There is a real
  tradeoff between sending exclusively (higher refunds) and multiplexing to
  many builders (higher chance of landing) — worth measuring rather than
  guessing.

Two practical notes. First, don't expect meaningful testnet orderflow: use
Sepolia to shake out the contracts, then a forked-mainnet replay for realistic
testing, then mainnet with tiny size. Second, keep the submission layer behind
a small interface — Ethereum's move to enshrined proposer-builder separation
(ePBS, targeted for the Glamsterdam fork) changes the endpoints and the timing
even though the bundle model stays.

## On-chain: what the contracts need to do

The existing `Vault` becomes the capital source; a new `Executor` does the
trading. Keep them separate, because their trust assumptions differ.

- **Vault** — holds funds, owner-only deposits and withdrawals, cold key. Its
  only new responsibility is allowing a whitelisted executor to borrow within
  a cap and requiring it to return more than it took.
- **Executor** — takes an encoded route, performs the swaps, and reverts unless
  the final balance exceeds the starting balance by at least `minProfit`.
  Callable only by your hot key.

That revert check is the important part of the whole design: it means a bug in
the off-chain search costs gas, not principal. Add a per-transaction notional
cap, a deadline, a token whitelist, and a pause switch, and the on-chain side
is done for a long while.

Gas is a first-class constraint, not a detail — at small size it decides which
opportunities exist at all. Optimise the route encoding, avoid unnecessary
token approvals and transfers, and measure with `forge snapshot`.

Flash loans are deliberately out of scope at first: they change which
opportunities are profitable, not which are findable, and they add gas and
complexity to the path you are still trying to get correct.

## Build order

Each milestone should produce something measurable before the next one starts.

Everything is historical first. Live ingestion means websockets, reorgs, and no
ground truth to check against; historical data is deterministic, replayable, and
is the dataset the later milestones need anyway.

The data spine is also kept free of protocol knowledge. M0 moves raw logs to
disk and replays them in chain order without knowing what a pool is; pool
semantics start at M1, constant-product first, concentrated liquidity after.

- **M0a — Extraction.** A curated list of ~100 pool addresses, and
  [cryo](https://github.com/paradigmxyz/cryo) pulling their raw logs over a
  fixed historical block range into Parquet. No decoding.
  *Done when:* re-running is idempotent and incremental, a manifest records
  exactly what is on disk, and an independent re-fetch of a sample of blocks
  returns the identical set of logs.
- **M0b — Event spine.** A Rust library that reads those files and yields
  events in canonical chain order — `(block_number, transaction_index,
  log_index)` — plus a driver that walks a block range and hands each event to
  a consumer. Still protocol-agnostic: an event is a pool address, topics, and
  data.
  *Done when:* iterating a range is deterministic and ordered, the event count
  matches the raw files, and you have measured the throughput.
- **M1 — Constant-product replica.** Decode `Sync`/`Swap` for v2-style pairs and
  maintain reserves as the event spine replays. These events carry absolute
  reserves, so the replica is self-correcting and cannot silently drift.
  *Done when:* for random (pool, block) samples, replica state matches an
  `eth_call` to `getReserves` exactly.
- **M2 — Concentrated liquidity replica.** Track `sqrtPriceX96`, `liquidity`
  and `tick` from v3 `Swap` events, with tick data fetched lazily rather than
  backfilling every `Mint`/`Burn` since pool inception.
  *Done when:* replica state matches `slot0` and `liquidity` via `eth_call`,
  and a tick-crossing quote matches on-chain.
- **M3 — Pricing and sizing library.** Analytic quotes for both venue types,
  plus the closed-form and scalar-search sizing above.
  *Done when:* random states and amounts produce quotes matching a revm
  execution of the real pool bytecode to the wei.
- **M4 — Offline finder.** Cycle enumeration over hub tokens (WETH, USDC,
  USDT, WBTC), marginal filter, proper sizing, run over a few thousand
  historical blocks.
  *Done when:* it independently rediscovers arbitrages that actually landed in
  those blocks, and you can explain the ones it missed.
- **M5 — Executor contract.** Solidity executor with the profit invariant,
  tested against forked mainnet at the blocks from M4.
  *Done when:* Foundry replays an M4 opportunity on a fork and it nets a profit
  on-chain.
- **M6 — Convex router.** The multi-venue optimal routing solver, compared
  against the greedy cycle search on the M4 dataset.
  *Done when:* you can quantify what splitting gains you over single routes.
- **M7 — Shadow mode.** Live event ingestion (MEV-Share hint stream), full
  search, bundle built and simulated, nothing submitted.
  *Done when:* you have a week of logged would-be bids to compare against what
  actually landed.
- **M8 — Live, small.** Mainnet backruns, hard daily gas cap, kill switch.
  *Done when:* the realised profit distribution is understood, including the
  revert rate.
- **M9 — Experiments.** L2s (Base's first-come-first-served sequencing versus
  Arbitrum's Timeboost priority auction), bid-shading models, LVR-based pool
  selection, or non-atomic CEX–DEX with inventory. Pick by interest.

## Stack

Rust for the engine from the start (`alloy` for chain types and RPC, `revm` for
simulation), Solidity/Foundry for the contracts (already set up here), Python
later for research and analysis (`cvxpy` for prototyping the convex problems,
DuckDB/pandas over the same Parquet files). Write the pricing math once, in
Rust, and expose it to Python via `pyo3` if needed — two implementations that
"agree" is a bug waiting to happen.

Don't write the data fetching layer. `cryo` already dumps logs to Parquet,
incrementally and idempotently, and ships a Uniswap example that pulls exactly
the events this project needs. That leaves the parts worth owning: decoding,
maintaining state, and verifying it against the chain.

Layout: Foundry stays at the root, with `engine/` as a Rust workspace,
`research/` for notebooks when they appear, and `data/` (gitignored) for
extracted Parquet.

## Reading list

**Start here (before writing code)**

- Uniswap [v2](https://uniswap.org/whitepaper.pdf) and
  [v3](https://uniswap.org/whitepaper-v3.pdf) whitepapers — v3's tick and
  liquidity mechanics are the bit you must actually understand.
- [Flashbots docs](https://docs.flashbots.net/) — the searcher sections on
  bundles, then [MEV-Share](https://docs.flashbots.net/flashbots-mev-share/overview)
  and [BuilderNet](https://buildernet.org/docs).
- Daian et al., *Flash Boys 2.0* ([arXiv:1904.05234](https://arxiv.org/abs/1904.05234))
  — the paper that named the problem.

**The math**

- Angeris, Chitra, Evans, Boyd, *Optimal Routing for Constant Function Market
  Makers* ([arXiv:2204.05238](https://arxiv.org/abs/2204.05238)) — routing and
  arbitrage as one convex problem. The core reference for this project.
- Diamandis, Resnick, Chitra, Angeris, *An Efficient Algorithm for Optimal
  Routing Through CFMMs* ([arXiv:2302.04938](https://arxiv.org/abs/2302.04938))
  — the decomposition that makes the above fast, and how to handle Uniswap v3
  as an aggregate CFMM.
- Angeris, Agrawal, Evans, Chitra, Boyd, *Constant Function Market Makers:
  Multi-Asset Trades via Convex Optimization*
  ([arXiv:2107.12484](https://arxiv.org/abs/2107.12484)) — the general CFMM
  framing everything else builds on.
- Milionis, Moallemi, Roughgarden, Zhang, *Automated Market Making and
  Loss-Versus-Rebalancing* ([arXiv:2208.06046](https://arxiv.org/abs/2208.06046))
  — where arbitrage profit actually comes from, and a way to predict which
  pools generate it.
- Boyd & Vandenberghe, *Convex Optimization*
  ([free PDF](https://web.stanford.edu/~boyd/cvxbook/)) — chapters 4, 5 and 11
  are what the routing papers assume you know.

**When you get to execution and non-atomic strategies**

- Qin, Zhou, Gervais, *Quantifying Blockchain Extractable Value*
  ([arXiv:2101.05511](https://arxiv.org/abs/2101.05511)).
- *The Express Lane to Spam and Centralization: An Empirical Analysis of
  Arbitrum's Timeboost* ([arXiv:2509.22143](https://arxiv.org/abs/2509.22143))
  — what an L2 priority auction does in practice.
- Cartea, Jaimungal, Penalva, *Algorithmic and High-Frequency Trading* — the
  inventory and execution models you need the moment a strategy stops being
  atomic.

**Code worth reading**

- [`revm`](https://github.com/bluealloy/revm) and
  [`alloy`](https://github.com/alloy-rs/alloy) — the engine's foundations.
- [`rbuilder`](https://github.com/flashbots/rbuilder) — a production block
  builder; shows how bundles are actually valued and ordered.
- [`CFMMRouter.jl`](https://github.com/bcc-research/CFMMRouter.jl) — reference
  implementation of the routing papers, useful for checking your solver.
- [`artemis`](https://github.com/paradigmxyz/artemis) — a clean
  collector/strategy/executor skeleton in Rust, close to the architecture above.

## Things to keep in mind

- Expect to lose the races on mainnet top-of-block arbitrage. That is fine —
  it is the cleanest test of whether the pricing code is right, because the
  correct answer is verifiable against what landed on-chain.
- Simulate everything before spending anything, and treat any disagreement
  between the analytic model and the EVM as a bug to investigate, not a
  tolerance to widen.
- Keep sizes small far longer than feels necessary. The live path exists to
  find out what the simulation is lying about, and that lesson costs the same
  at 0.05 ETH as at 5 ETH.
- Sandwiching is out of scope by choice: arbitrage and backruns don't require
  making someone else's execution worse.
