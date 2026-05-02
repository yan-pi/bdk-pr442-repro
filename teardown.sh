#!/usr/bin/env bash
# Stop nigiri and remove state.env.

source "$(dirname "$0")/lib.sh"

log "Stopping nigiri"
if [[ "${1:-}" == "--purge" ]]; then
    nigiri stop --delete
else
    nigiri stop
fi

log "Removing state.env"
rm -f "$STATE_FILE"

log "Done"
