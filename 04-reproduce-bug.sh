#!/usr/bin/env bash
# Reproduce bdk_wallet#419. See README.md for full flow description.

source "$(dirname "$0")/lib.sh"

[[ -n "${DESCRIPTOR:-}" ]] || fail "Run 01-init-bdk.sh first"

CONFIRMED=$(bdk wallet -w "$WALLET_NAME" balance | jq -r '.satoshi.confirmed')
log "bdk confirmed balance: $CONFIRMED sats"
(( CONFIRMED > 50000000 )) || fail "Need >0.5 BTC confirmed in bdk. Run 02 first."

log "Generating fresh bdk address for v3 payment"
BDK_ADDR_V3=$(bdk wallet -w "$WALLET_NAME" new_address | jq -r '.address')

# Find a large UTXO in nigiri's internal wallet
log "Picking a large UTXO from nigiri wallet"
UTXO=$(btc listunspent | jq '[.[] | select(.amount > 10)] | .[0]')
TXID=$(echo "$UTXO" | jq -r '.txid')
VOUT=$(echo "$UTXO" | jq -r '.vout')
AMOUNT=$(echo "$UTXO" | jq -r '.amount')
[[ "$TXID" != "null" ]] || fail "No UTXO > 10 BTC in nigiri wallet. Run 'btc -generate 101' first."
log "Input: $TXID:$VOUT ($AMOUNT BTC)"

CHANGE=$(btc getrawchangeaddress)
CHANGE_AMOUNT=$(echo "$AMOUNT - 0.5 - 0.0001" | bc -l)
log "Creating raw v3 tx (change: $CHANGE_AMOUNT BTC)"

RAW=$(btc createrawtransaction \
    "[{\"txid\":\"$TXID\",\"vout\":$VOUT}]" \
    "[{\"$BDK_ADDR_V3\":0.5},{\"$CHANGE\":$CHANGE_AMOUNT}]" \
    0 false 3)

VERSION=$(btc decoderawtransaction "$RAW" | jq '.version')
[[ "$VERSION" == "3" ]] || fail "Expected raw tx version=3, got $VERSION"

SIGNED=$(btc signrawtransactionwithwallet "$RAW" | jq -r '.hex')
V3_TXID=$(btc sendrawtransaction "$SIGNED")
save_state V3_TXID "$V3_TXID"
log "V3 parent in mempool: $V3_TXID"

log "Syncing bdk"
bdk wallet -w "$WALLET_NAME" sync >/dev/null

UNTRUSTED=$(bdk wallet -w "$WALLET_NAME" balance | jq -r '.satoshi.untrusted_pending')
log "bdk untrusted_pending: $UNTRUSTED sats"
(( UNTRUSTED == 50000000 )) || fail "Expected 50_000_000 sats untrusted_pending, got $UNTRUSTED"

TARGET_SATS=$(( CONFIRMED + 10000000 ))
DEST=$(btc getnewaddress)
log "Building v2 tx for $TARGET_SATS sats (> confirmed, forces v3 UTXO)"

UNSIGNED=$(bdk wallet -w "$WALLET_NAME" create_tx --to "$DEST:$TARGET_SATS" -f 2 | jq -r '.psbt')
SIGNED_PSBT=$(bdk wallet -w "$WALLET_NAME" sign "$UNSIGNED" | jq -r '.psbt')

log "Broadcasting, expecting TRUC-violation"
set +e
BROADCAST_OUT=$(bdk wallet -w "$WALLET_NAME" broadcast --psbt "$SIGNED_PSBT" 2>&1)
BROADCAST_RC=$?
set -e

printf '%s\n' "$BROADCAST_OUT"

if [[ $BROADCAST_RC -ne 0 && "$BROADCAST_OUT" == *"TRUC-violation"* ]]; then
    log "[OK] Bug reproduced: bitcoind rejected with TRUC-violation"
    log "Now cd rust-repro && cargo run --release  (to see the fix behavior)"
    exit 0
elif [[ $BROADCAST_RC -eq 0 ]]; then
    fail "Broadcast succeeded! Either bdk_wallet has the fix or scenario changed."
else
    fail "Broadcast failed but not with TRUC-violation. Output above."
fi
