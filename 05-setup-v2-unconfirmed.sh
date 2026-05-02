#!/usr/bin/env bash
# Setup for the F8 (bidirectional Rule 2) edge case:
#
# 1. Confirm any pending v3 from 04 by mining blocks (so it becomes ordinary
#    confirmed output, no longer subject to TRUC cross-version rules).
# 2. Send an *unconfirmed v2* payment from nigiri to bdk (just don't mine).
#
# After this, the bdk wallet has:
#   confirmed balance (from 02 + the now-confirmed 04 v3)
#   untrusted_pending v2  (the new unconfirmed payment)
#
# Then run `cargo run --release --bin f8` in rust-repro/ to exercise F8.

source "$(dirname "$0")/lib.sh"

[[ -n "${DESCRIPTOR:-}" ]] || fail "Run 01-init-bdk.sh first"

log "Mining 2 blocks to confirm any pending v3 in mempool"
NIGIRI_ADDR=$(btc getnewaddress)
btc generatetoaddress 2 "$NIGIRI_ADDR" >/dev/null

bdk wallet -w "$WALLET_NAME" sync >/dev/null
BALANCE=$(bdk wallet -w "$WALLET_NAME" balance)
echo "$BALANCE" | jq

CONFIRMED=$(echo "$BALANCE" | jq -r '.satoshi.confirmed')
UNTRUSTED=$(echo "$BALANCE" | jq -r '.satoshi.untrusted_pending')
(( UNTRUSTED == 0 )) || fail "Expected 0 untrusted_pending after mining, got $UNTRUSTED"
log "bdk confirmed: $CONFIRMED sats, untrusted_pending: $UNTRUSTED"

# Now send a v2 unconfirmed payment to bdk
BDK_ADDR_V2=$(bdk wallet -w "$WALLET_NAME" new_address | jq -r '.address')
save_state BDK_ADDR_V2 "$BDK_ADDR_V2"
log "Sending v2 unconfirmed 0.3 BTC to $BDK_ADDR_V2"

V2_TXID=$(btc sendtoaddress "$BDK_ADDR_V2" 0.3)
save_state V2_TXID "$V2_TXID"
log "v2 txid (unconfirmed in mempool): $V2_TXID"

# Verify it's actually v2
V2_VERSION=$(btc getrawtransaction "$V2_TXID" 1 | jq -r '.version')
(( V2_VERSION == 2 )) || fail "Expected sendtoaddress to produce v2, got v$V2_VERSION"

log "Syncing bdk"
bdk wallet -w "$WALLET_NAME" sync >/dev/null

NEW_UNTRUSTED=$(bdk wallet -w "$WALLET_NAME" balance | jq -r '.satoshi.untrusted_pending')
(( NEW_UNTRUSTED == 30000000 )) || fail "Expected 30_000_000 untrusted_pending, got $NEW_UNTRUSTED"

log "Ready. cd rust-repro && cargo run --release --bin f8"
