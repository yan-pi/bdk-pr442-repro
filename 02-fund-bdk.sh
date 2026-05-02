#!/usr/bin/env bash
# Fund bdk wallet using nigiri faucet (sends 1 BTC and mines a block).

source "$(dirname "$0")/lib.sh"

[[ -n "${DESCRIPTOR:-}" ]] || fail "Run 01-init-bdk.sh first"

BDK_ADDR=$(bdk wallet -w "$WALLET_NAME" new_address | jq -r '.address')
save_state BDK_ADDR_FUND "$BDK_ADDR"
log "Funding via nigiri faucet to $BDK_ADDR"

nigiri faucet "$BDK_ADDR" 1

log "Running bdk full_scan"
bdk wallet -w "$WALLET_NAME" full_scan >/dev/null

log "Balance:"
bdk --pretty wallet -w "$WALLET_NAME" balance

log "Done. Ready for 03-send-v2-baseline.sh or 04-reproduce-bug.sh"
