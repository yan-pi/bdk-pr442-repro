#!/usr/bin/env bash
# Generate a fresh regtest key, derive ext/int descriptors, configure bdk-cli wallet.
# Regenerates keys only if DESCRIPTOR is not already in state.env.

source "$(dirname "$0")/lib.sh"

if [[ -n "${DESCRIPTOR:-}" ]]; then
    log "bdk wallet already configured, skipping keygen"
else
    log "Generating fresh key"
    KEY_JSON=$(bdk key generate)
    XPRV=$(echo "$KEY_JSON" | jq -r '.xprv')
    FINGERPRINT=$(echo "$KEY_JSON" | jq -r '.fingerprint')

    log "Deriving external (m/84h/1h/0h/0)"
    EXT=$(bdk key derive --xprv "$XPRV" --path "m/84h/1h/0h/0" | jq -r '.xprv')
    log "Deriving internal (m/84h/1h/0h/1)"
    INT=$(bdk key derive --xprv "$XPRV" --path "m/84h/1h/0h/1" | jq -r '.xprv')

    DESCRIPTOR="wpkh($EXT)"
    CHANGE_DESCRIPTOR="wpkh($INT)"

    save_state XPRV "$XPRV"
    save_state DESCRIPTOR "$DESCRIPTOR"
    save_state CHANGE_DESCRIPTOR "$CHANGE_DESCRIPTOR"
fi

log "Configuring bdk-cli wallet '$WALLET_NAME' (purging any previous sqlite)"
rm -rf "$HOME/.bdk-bitcoin/$WALLET_NAME"

bdk wallet -w "$WALLET_NAME" config \
    -e "$DESCRIPTOR" \
    -i "$CHANGE_DESCRIPTOR" \
    --client-type rpc \
    --database-type sqlite \
    --url "127.0.0.1:$RPC_PORT" \
    --basic-auth "$RPC_USER:$RPC_PASS" \
    --force >/dev/null

ADDR=$(bdk wallet -w "$WALLET_NAME" new_address | jq -r '.address')
log "bdk first address: $ADDR"

log "Done. Ready for 02-fund-bdk.sh"
