#!/usr/bin/env bash
# Start nigiri (bitcoind regtest + electrs + faucet in Docker).

source "$(dirname "$0")/lib.sh"

command -v nigiri >/dev/null || fail "nigiri not in PATH"
command -v docker >/dev/null || fail "docker not in PATH"
docker info >/dev/null 2>&1 || fail "Docker daemon not running, start Docker Desktop"

if btc getblockchaininfo >/dev/null 2>&1; then
    log "nigiri already running"
else
    log "Starting nigiri (--ci, skips esplora to avoid port 5000)"
    nigiri start --ci
fi

# Wait for RPC to be responsive
for _ in {1..30}; do
    btc getblockchaininfo >/dev/null 2>&1 && break
    sleep 0.5
done
btc getblockchaininfo >/dev/null 2>&1 || fail "nigiri RPC not responding"

INFO=$(btc getblockchaininfo)
CHAIN=$(echo "$INFO" | jq -r '.chain')
BLOCKS=$(echo "$INFO" | jq -r '.blocks')
log "Chain: $CHAIN, blocks: $BLOCKS"

log "Done. Ready for 01-init-bdk.sh"
