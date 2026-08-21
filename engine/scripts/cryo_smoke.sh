#!/usr/bin/env bash
# Smoke-test cryo against Alchemy: last N blocks for Uniswap v2 USDC/WETH.
#
# Usage (from anywhere):
#   ./engine/scripts/cryo_smoke.sh
#   BLOCKS=200 ./engine/scripts/cryo_smoke.sh
#
# Requires MAINNET_RPC_URL (repo-root .env or the environment). See .env.example.
# Cryo needs numeric --blocks; it does not accept HEAD.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"

if [[ -f "$ROOT/.env" ]]; then
  set -a
  # shellcheck disable=SC1091
  source "$ROOT/.env"
  set +a
fi

: "${MAINNET_RPC_URL:?MAINNET_RPC_URL must be set (see .env.example)}"

if ! command -v cryo >/dev/null 2>&1; then
  echo "error: cryo not found on PATH (install from https://github.com/paradigmxyz/cryo)" >&2
  exit 1
fi

BLOCKS="${BLOCKS:-100}"
# Alchemy free tier: eth_getLogs span must be at most 10 blocks inclusive → inner size 9.
INNER_REQUEST_SIZE="${INNER_REQUEST_SIZE:-9}"
# USDC/WETH v2 — registry pool id 0 in engine/config/pools.toml
CONTRACT="${CONTRACT:-0xB4e16d0168e52d35CaCD2c6185b44281Ec28C9Dc}"
OUTPUT_DIR="${OUTPUT_DIR:-data/raw}"

HEAD="$(
  curl -sS -X POST "$MAINNET_RPC_URL" \
    -H 'content-type: application/json' \
    --data '{"jsonrpc":"2.0","id":1,"method":"eth_blockNumber","params":[]}' \
    | python3 -c 'import sys, json; print(int(json.load(sys.stdin)["result"], 16))'
)"
START=$((HEAD - BLOCKS))

echo "smoke: blocks ${START}:${HEAD} (${BLOCKS} blocks) → ${OUTPUT_DIR}"
echo "smoke: contract ${CONTRACT}"
# Do not print MAINNET_RPC_URL — cryo itself may echo it; avoid duplicating the key here.

mkdir -p "$OUTPUT_DIR"

cryo logs \
  --blocks "${START}:${HEAD}" \
  --contract "$CONTRACT" \
  --inner-request-size "$INNER_REQUEST_SIZE" \
  --chunk-size "$BLOCKS" \
  --subdirs datatype \
  --label pools \
  --reorg-buffer 0 \
  --output-dir "$OUTPUT_DIR" \
  --rpc "$MAINNET_RPC_URL" \
  --max-concurrent-requests 1 \
  --requests-per-second 5

echo "smoke: done"
