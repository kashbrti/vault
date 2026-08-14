This is a simple project for building a vault on Sepolia to try out some trading strategies

## Design plan

[`docs/design`](docs/design/README.md) sketches where this is going: a small DeFi trading
engine that searches for arbitrage across DEXs, sizes trades properly, and executes them
atomically through Flashbots, with the vault as the capital source. It covers how the
components fit together, the minimum math to get started, a build order, and reading
materials.

## Dev Container

This repo ships a [dev container](.devcontainer) (Ubuntu 22.04) with `git`, `curl`, and the full Foundry toolchain (`forge`, `cast`, `anvil`, `chisel`) preinstalled, so you don't need anything set up on your host machine besides Docker and a dev-container-capable editor.

### Opening it

- **Cursor / VS Code**: open this folder, then run `Dev Containers: Reopen in Container` from the command palette (you'll usually get a popup prompting this automatically). The first build takes a minute or two since it installs Foundry from scratch; subsequent opens reuse the cached image.
- **CLI**: if you have the [Dev Containers CLI](https://github.com/devcontainers/cli) installed, `devcontainer up --workspace-folder .` builds and starts the same container.

On first creation, `postCreateCommand` automatically runs `forge install && forge build`, so dependencies (`lib/forge-std`) and the contracts are ready to go as soon as the container starts.

### Working inside the container

```shell
forge build   # compile
forge test    # run the test suite
```

To deploy or interact with Sepolia from inside the container, copy `.env.example` to `.env` and fill in `SEPOLIA_RPC_URL`, `PRIVATE_KEY`, and `ETHERSCAN_API_KEY` — Foundry automatically loads `.env` from the project root, no manual `source` needed. Keep `.env` out of git (it's already in `.gitignore`).

To run against a local chain instead, start `anvil` in one terminal; port `8545` is forwarded automatically (see `forwardPorts` in `devcontainer.json`), so you can also point host tools (e.g. MetaMask) at `http://localhost:8545`.

The container has no git credentials baked in. If you need to `git push`/`pull` from inside it, authenticate once per container with:

```shell
gh auth login --hostname github.com --git-protocol https --web
```

This opens a device-code flow — no keys or tokens need to be created or copied manually, and `git` will use the resulting `gh` credential helper automatically.

## Foundry

**Foundry is a blazing fast, portable and modular toolkit for Ethereum application development written in Rust.**

Foundry consists of:

- **Forge**: Ethereum testing framework (like Truffle, Hardhat and DappTools).
- **Cast**: Swiss army knife for interacting with EVM smart contracts, sending transactions and getting chain data.
- **Anvil**: Local Ethereum node, akin to Ganache, Hardhat Network.
- **Chisel**: Fast, utilitarian, and verbose solidity REPL.

## Documentation

https://book.getfoundry.sh/

## Usage

### Build

```shell
$ forge build
```

### Test

```shell
$ forge test
```

### Format

```shell
$ forge fmt
```

### Gas Snapshots

```shell
$ forge snapshot
```

### Anvil

```shell
$ anvil
```

### Deploy

Local (Anvil):

```shell
$ anvil
$ forge script script/Deploy.s.sol:DeployScript --rpc-url localhost --broadcast --private-key <anvil_private_key>
```

Sepolia (reads `SEPOLIA_RPC_URL`, `PRIVATE_KEY`, `ETHERSCAN_API_KEY` from `.env`):

```shell
$ forge script script/Deploy.s.sol:DeployScript --rpc-url sepolia --broadcast --verify
```

### Cast

```shell
$ cast <subcommand>
```

### Help

```shell
$ forge --help
$ anvil --help
$ cast --help
```
