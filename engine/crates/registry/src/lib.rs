//! Pool registry.
//!
//! Milestone: M0a.
//!
//! The set of pools the engine watches, and the metadata about them that never
//! changes: address, venue type, token pair, token decimals, fee tier, tick
//! spacing where it applies, and creation block.
//!
//! # Scope
//!
//! Roughly a hundred high-liquidity pools, curated by hand into a checked-in
//! config file. This is a deliberate shortcut: discovery by crawling factory
//! `PairCreated` / `PoolCreated` events is a breadth problem, and the data
//! spine is a correctness problem. Breadth can come later, and when it does it
//! slots in behind the same types.
//!
//! Venue type is recorded here but not interpreted. Knowing that a pool is a
//! constant-product pair is metadata; knowing what its `Sync` event means is
//! protocol semantics, and that starts at M1.
//!
//! # Responsibilities
//!
//! - Load and validate the pool config, failing loudly on a malformed entry
//!   rather than silently skipping it.
//! - Assign the stable small-integer ids that the graph search will use, so
//!   that hot-path code never handles addresses.
//! - Expose the address list that `extract` feeds to `cryo`.
//!
//! # Non-goals
//!
//! - No mutable state. Reserves, prices, and liquidity belong to the replica.
//! - No token vetting yet. Fee-on-transfer and rebasing tokens are excluded by
//!   curation for now; automated screening arrives with the search milestones.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::str::FromStr;

use alloy_primitives::Address;
use anyhow::{bail, Context};
use serde::Deserialize;

/// The stable small-integer id assigned to a pool in the config file.
///
/// Assigned by hand, not by position: reordering or removing entries must
/// never change another pool's id, since the hot path and any logged output
/// refer to pools by id rather than address.
pub type PoolId = u32;

/// Named ids for pools worth referring to by name — in tests, in debugging,
/// in anything else that would otherwise hardcode a bare integer that only
/// means something by cross-referencing `config/pools.toml`.
///
/// Not every curated pool needs an entry here as the list grows toward ~100;
/// add one when code actually wants to say "the USDC/WETH pool" rather than
/// "pool 0". These must be kept in sync with the config by hand — there is
/// no macro tying them together — so `loads_the_real_config` below checks
/// each one still resolves to the pool its name claims.
pub mod pool_id {
    use super::PoolId;

    /// Uniswap v2 USDC/WETH, 0xB4e1...C9Dc.
    pub const USDC_WETH_V2: PoolId = 0;
    /// Uniswap v2 WETH/USDT, 0x0d4a...1852.
    pub const WETH_USDT_V2: PoolId = 1;
    /// Uniswap v2 PEPE/WETH, 0xA43f...Ec9f.
    pub const PEPE_WETH_V2: PoolId = 2;
}

/// A venue a pool belongs to.
///
/// One variant for now because only Uniswap v2 pools are curated at M0a.
/// Deliberately not a `String`: an unrecognised venue in the config should
/// fail to parse rather than load as an opaque value nothing can act on.
/// Concentrated-liquidity venues (Uniswap v3 and forks) are added at M2, when
/// there is code that actually interprets them differently.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Venue {
    UniswapV2,
}

/// Immutable metadata about one side of a pool's token pair.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Token {
    pub address: Address,
    pub symbol: String,
    pub decimals: u8,
}

/// Immutable metadata about a single curated pool, as loaded from the config
/// file.
///
/// `token0`/`token1` follow the pool's actual on-chain ordering (lower
/// address first), not an arbitrary or alphabetical one, since that ordering
/// is what `Sync`/`Swap` events and `getReserves` are indexed by from M1
/// onwards.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Pool {
    pub id: PoolId,
    pub address: Address,
    pub venue: Venue,
    pub fee_bps: u32,
    pub creation_block: u64,
    pub token0: Token,
    pub token1: Token,
}

/// The raw, unvalidated shape of the config file. Only `Registry`'s
/// `TryFrom` impl sees this type; nothing else should read a pool list
/// without going through validation.
#[derive(Debug, Deserialize)]
struct RawConfig {
    pools: Vec<Pool>,
}

/// The loaded, validated set of curated pools.
///
/// There is no way to construct a `Registry` from unchecked data — the only
/// paths in are [`Registry::load`] and its [`FromStr`] impl, both of which
/// route through validation. Anything holding a `Registry` can therefore
/// trust that pool ids are unique, pool addresses are unique, and no pool
/// pairs a token with itself.
#[derive(Debug, Clone)]
pub struct Registry {
    pools: Vec<Pool>,
    by_id: HashMap<PoolId, usize>,
}

impl Registry {
    /// Loads and validates the registry from a TOML file at `path`.
    pub fn load(path: impl AsRef<Path>) -> anyhow::Result<Self> {
        let path = path.as_ref();
        let contents = fs::read_to_string(path)
            .with_context(|| format!("reading registry config at {}", path.display()))?;
        contents
            .parse()
            .with_context(|| format!("loading registry config from {}", path.display()))
    }

    /// All curated pools, in the order they appear in the config.
    pub fn pools(&self) -> &[Pool] {
        &self.pools
    }

    /// Looks up a pool by its stable id.
    pub fn get(&self, id: PoolId) -> Option<&Pool> {
        self.by_id.get(&id).map(|&idx| &self.pools[idx])
    }

    /// The address of every curated pool, in config order. This is what
    /// `extract` hands to `cryo`.
    pub fn addresses(&self) -> impl Iterator<Item = Address> + '_ {
        self.pools.iter().map(|pool| pool.address)
    }
}

impl FromStr for Registry {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let raw: RawConfig = toml::from_str(s).context("parsing registry config as TOML")?;
        Registry::try_from(raw)
    }
}

impl TryFrom<RawConfig> for Registry {
    type Error = anyhow::Error;

    fn try_from(raw: RawConfig) -> Result<Self, Self::Error> {
        let mut by_id = HashMap::with_capacity(raw.pools.len());
        let mut seen_addresses = HashSet::with_capacity(raw.pools.len());

        for (idx, pool) in raw.pools.iter().enumerate() {
            if by_id.insert(pool.id, idx).is_some() {
                bail!("duplicate pool id {} (address {})", pool.id, pool.address);
            }
            if !seen_addresses.insert(pool.address) {
                bail!("duplicate pool address {}", pool.address);
            }
            if pool.token0.address == pool.token1.address {
                bail!(
                    "pool {} pairs token {} with itself",
                    pool.id,
                    pool.token0.address
                );
            }
            if pool.venue == Venue::UniswapV2 && pool.fee_bps != 30 {
                bail!(
                    "pool {} is uniswap_v2 but fee_bps is {} (uniswap v2's fee is fixed at 30)",
                    pool.id,
                    pool.fee_bps
                );
            }
        }

        Ok(Registry {
            pools: raw.pools,
            by_id,
        })
    }
}

impl<'a> IntoIterator for &'a Registry {
    type Item = &'a Pool;
    type IntoIter = std::slice::Iter<'a, Pool>;

    fn into_iter(self) -> Self::IntoIter {
        self.pools.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Path to the real, checked-in config — resolved relative to this
    /// crate's manifest so the test works regardless of the caller's CWD.
    const REAL_CONFIG: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../config/pools.toml");

    fn sample(pools_toml: &str) -> anyhow::Result<Registry> {
        pools_toml.parse()
    }

    #[test]
    fn loads_the_real_config() {
        let registry = Registry::load(REAL_CONFIG).expect("real config should load");
        assert_eq!(registry.pools().len(), 3);

        let usdc_weth = registry
            .get(pool_id::USDC_WETH_V2)
            .expect("USDC_WETH_V2 should exist");
        assert_eq!(usdc_weth.token0.symbol, "USDC");
        assert_eq!(usdc_weth.token1.symbol, "WETH");
        assert_eq!(usdc_weth.venue, Venue::UniswapV2);
        assert_eq!(usdc_weth.fee_bps, 30);
    }

    #[test]
    fn named_pool_ids_match_the_real_config() {
        let registry = Registry::load(REAL_CONFIG).expect("real config should load");

        let weth_usdt = registry
            .get(pool_id::WETH_USDT_V2)
            .expect("WETH_USDT_V2 should exist");
        assert_eq!(weth_usdt.token0.symbol, "WETH");
        assert_eq!(weth_usdt.token1.symbol, "USDT");

        let pepe_weth = registry
            .get(pool_id::PEPE_WETH_V2)
            .expect("PEPE_WETH_V2 should exist");
        assert_eq!(pepe_weth.token0.symbol, "PEPE");
        assert_eq!(pepe_weth.token1.symbol, "WETH");
    }

    #[test]
    fn addresses_are_returned_in_config_order() {
        let registry = Registry::load(REAL_CONFIG).expect("real config should load");
        let addresses: Vec<_> = registry.addresses().collect();
        let pool_addresses: Vec<_> = registry.pools().iter().map(|p| p.address).collect();
        assert_eq!(addresses, pool_addresses);
    }

    #[test]
    fn into_iterator_visits_every_pool() {
        let registry = Registry::load(REAL_CONFIG).expect("real config should load");
        let count = (&registry).into_iter().count();
        assert_eq!(count, registry.pools().len());
    }

    #[test]
    fn get_returns_none_for_an_id_that_does_not_exist() {
        let registry = Registry::load(REAL_CONFIG).expect("real config should load");
        assert!(registry.get(9999).is_none());
    }

    #[test]
    fn get_maps_by_id_not_by_position() {
        // Two pools whose ids are deliberately out of order and non-zero-based,
        // to prove `get` indexes by the `id` field rather than position.
        let registry = sample(
            r#"
            [[pools]]
            id = 7
            address = "0xB4e16d0168e52d35CaCD2c6185b44281Ec28C9Dc"
            venue = "uniswap_v2"
            fee_bps = 30
            creation_block = 10008351
            [pools.token0]
            address = "0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48"
            symbol = "USDC"
            decimals = 6
            [pools.token1]
            address = "0xC02aaA39b223FE8D0A0e5C4F27eAD9083C756Cc2"
            symbol = "WETH"
            decimals = 18

            [[pools]]
            id = 3
            address = "0x0d4a11d5EEaaC28EC3F61d100daF4d40471f1852"
            venue = "uniswap_v2"
            fee_bps = 30
            creation_block = 10008355
            [pools.token0]
            address = "0xC02aaA39b223FE8D0A0e5C4F27eAD9083C756Cc2"
            symbol = "WETH"
            decimals = 18
            [pools.token1]
            address = "0xdAC17F958D2ee523a2206206994597C13D831ec7"
            symbol = "USDT"
            decimals = 6
            "#,
        )
        .expect("valid config should load");

        assert_eq!(registry.get(7).unwrap().token0.symbol, "USDC");
        assert_eq!(registry.get(3).unwrap().token0.symbol, "WETH");
        assert!(registry.get(0).is_none());
    }

    #[test]
    fn rejects_duplicate_pool_id() {
        let err = sample(
            r#"
            [[pools]]
            id = 0
            address = "0xB4e16d0168e52d35CaCD2c6185b44281Ec28C9Dc"
            venue = "uniswap_v2"
            fee_bps = 30
            creation_block = 10008351
            [pools.token0]
            address = "0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48"
            symbol = "USDC"
            decimals = 6
            [pools.token1]
            address = "0xC02aaA39b223FE8D0A0e5C4F27eAD9083C756Cc2"
            symbol = "WETH"
            decimals = 18

            [[pools]]
            id = 0
            address = "0x0d4a11d5EEaaC28EC3F61d100daF4d40471f1852"
            venue = "uniswap_v2"
            fee_bps = 30
            creation_block = 10008355
            [pools.token0]
            address = "0xC02aaA39b223FE8D0A0e5C4F27eAD9083C756Cc2"
            symbol = "WETH"
            decimals = 18
            [pools.token1]
            address = "0xdAC17F958D2ee523a2206206994597C13D831ec7"
            symbol = "USDT"
            decimals = 6
            "#,
        )
        .expect_err("duplicate id should be rejected");
        assert!(err.to_string().contains("duplicate pool id"));
    }

    #[test]
    fn rejects_duplicate_pool_address() {
        let err = sample(
            r#"
            [[pools]]
            id = 0
            address = "0xB4e16d0168e52d35CaCD2c6185b44281Ec28C9Dc"
            venue = "uniswap_v2"
            fee_bps = 30
            creation_block = 10008351
            [pools.token0]
            address = "0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48"
            symbol = "USDC"
            decimals = 6
            [pools.token1]
            address = "0xC02aaA39b223FE8D0A0e5C4F27eAD9083C756Cc2"
            symbol = "WETH"
            decimals = 18

            [[pools]]
            id = 1
            address = "0xB4e16d0168e52d35CaCD2c6185b44281Ec28C9Dc"
            venue = "uniswap_v2"
            fee_bps = 30
            creation_block = 10008351
            [pools.token0]
            address = "0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48"
            symbol = "USDC"
            decimals = 6
            [pools.token1]
            address = "0xC02aaA39b223FE8D0A0e5C4F27eAD9083C756Cc2"
            symbol = "WETH"
            decimals = 18
            "#,
        )
        .expect_err("duplicate address should be rejected");
        assert!(err.to_string().contains("duplicate pool address"));
    }

    #[test]
    fn rejects_a_pool_that_pairs_a_token_with_itself() {
        let err = sample(
            r#"
            [[pools]]
            id = 0
            address = "0xB4e16d0168e52d35CaCD2c6185b44281Ec28C9Dc"
            venue = "uniswap_v2"
            fee_bps = 30
            creation_block = 10008351
            [pools.token0]
            address = "0xC02aaA39b223FE8D0A0e5C4F27eAD9083C756Cc2"
            symbol = "WETH"
            decimals = 18
            [pools.token1]
            address = "0xC02aaA39b223FE8D0A0e5C4F27eAD9083C756Cc2"
            symbol = "WETH"
            decimals = 18
            "#,
        )
        .expect_err("self-paired token should be rejected");
        assert!(err.to_string().contains("pairs token"));
    }

    #[test]
    fn rejects_a_uniswap_v2_pool_with_the_wrong_fee() {
        let err = sample(
            r#"
            [[pools]]
            id = 0
            address = "0xB4e16d0168e52d35CaCD2c6185b44281Ec28C9Dc"
            venue = "uniswap_v2"
            fee_bps = 25
            creation_block = 10008351
            [pools.token0]
            address = "0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48"
            symbol = "USDC"
            decimals = 6
            [pools.token1]
            address = "0xC02aaA39b223FE8D0A0e5C4F27eAD9083C756Cc2"
            symbol = "WETH"
            decimals = 18
            "#,
        )
        .expect_err("wrong v2 fee should be rejected");
        assert!(err.to_string().contains("fee_bps"));
    }

    #[test]
    fn rejects_an_unknown_venue() {
        let err = sample(
            r#"
            [[pools]]
            id = 0
            address = "0xB4e16d0168e52d35CaCD2c6185b44281Ec28C9Dc"
            venue = "sushiswap_v2"
            fee_bps = 30
            creation_block = 10008351
            [pools.token0]
            address = "0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48"
            symbol = "USDC"
            decimals = 6
            [pools.token1]
            address = "0xC02aaA39b223FE8D0A0e5C4F27eAD9083C756Cc2"
            symbol = "WETH"
            decimals = 18
            "#,
        )
        .expect_err("unknown venue should fail to parse");
        // This fails during TOML deserialization, before validation even runs.
        assert!(err.to_string().contains("parsing registry config as TOML"));
    }

    #[test]
    fn rejects_malformed_toml() {
        let err = sample("this is not [ valid toml").expect_err("garbage should fail to parse");
        assert!(err.to_string().contains("parsing registry config as TOML"));
    }
}

