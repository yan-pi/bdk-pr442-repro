#!/usr/bin/env bash
# Baseline: build, sign, broadcast a normal v2 tx via bdk-cli.

source "$(dirname "$0")/lib.sh"

[[ -n "${DESCRIPTOR:-}" ]] || fail "Run 01-init-bdk.sh first"

# Use a fresh nigiri-owned address as destination
DEST=$(btc getnewaddress)
AMOUNT_SATS=1000000
log "create_tx to $DEST for $AMOUNT_SATS sats"

UNSIGNED=$(bdk wallet -w "$WALLET_NAME" create_tx --to "$DEST:$AMOUNT_SATS" -f 2 | jq -r '.psbt')
log "Unsigned PSBT: ${#UNSIGNED} bytes"

SIGNED_JSON=$(bdk wallet -w "$WALLET_NAME" sign "$UNSIGNED")
FINALIZED=$(echo "$SIGNED_JSON" | jq -r '.is_finalized')
SIGNED=$(echo "$SIGNED_JSON" | jq -r '.psbt')
[[ "$FINALIZED" == "true" ]] || fail "PSBT not finalized after sign"

log "Broadcasting"
BROADCAST_TXID=$(bdk wallet -w "$WALLET_NAME" broadcast --psbt "$SIGNED" | jq -r '.txid')
log "Broadcast txid: $BROADCAST_TXID"

log "Confirming (nigiri mines 1 block)"
btc -generate 1 >/dev/null
bdk wallet -w "$WALLET_NAME" sync >/dev/null
bdk --pretty wallet -w "$WALLET_NAME" balance

log "v2 baseline works"
