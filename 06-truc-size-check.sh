#!/usr/bin/env bash
# Run the BIP-431 Rule 5 vsize cap reproducer end-to-end.
#
# Requires: state.env with DESCRIPTOR and CHANGE_DESCRIPTOR set.
# Those are written by 01-init-bdk.sh. If bdk-cli is not available,
# export them manually:
#   export DESCRIPTOR="wpkh(...)"
#   export CHANGE_DESCRIPTOR="wpkh(...)"
#
# SELF_FUND=1 sends 20 UTXOs of 50_000 sat each via bitcoind RPC and mines
# 6 blocks to confirm them. No external tooling required.

source "$(dirname "$0")/lib.sh"

[[ -n "${DESCRIPTOR:-}" ]] || fail "DESCRIPTOR not set. Run 01-init-bdk.sh or export manually."

log "Running truc_size_check (SELF_FUND=1 TRY_BROADCAST=1)"

DESCRIPTOR="$DESCRIPTOR" \
CHANGE_DESCRIPTOR="$CHANGE_DESCRIPTOR" \
RPC_HOST="$RPC_HOST" \
RPC_PORT="$RPC_PORT" \
RPC_USER="$RPC_USER" \
RPC_PASS="$RPC_PASS" \
SELF_FUND=1 \
TRY_BROADCAST=1 \
    cargo run --manifest-path "$(dirname "$0")/rust-repro/Cargo.toml" \
        --bin truc_size_check

log "Done."
