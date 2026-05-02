# shellcheck shell=bash
# Common helpers, env, aliases. Source from each script.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
STATE_FILE="$SCRIPT_DIR/state.env"

# Load previous state if it exists
if [[ -f "$STATE_FILE" ]]; then
    # shellcheck disable=SC1090
    source "$STATE_FILE"
fi

# Defaults. Override via env vars before sourcing if your setup differs.
# BDK_BIN expects bdk-cli in PATH. Install with:
#   cargo install bdk-cli --features="rpc,sqlite,compiler"
: "${BDK_BIN:=bdk-cli}"
: "${RPC_HOST:=127.0.0.1}"
: "${RPC_PORT:=18443}"
: "${RPC_USER:=admin1}"
: "${RPC_PASS:=123}"
: "${WALLET_NAME:=demo}"

# nigiri rpc injects ANSI color escapes even when piped, strip them so
# downstream tools (jq, bc) don't choke.
btc() {
    nigiri rpc "$@" | sed $'s/\x1b\\[[0-9;]*m//g'
}

bdk() {
    "$BDK_BIN" -n regtest "$@"
}

save_state() {
    local key="$1"
    local val="$2"
    if [[ -f "$STATE_FILE" ]]; then
        grep -v "^export ${key}=" "$STATE_FILE" > "$STATE_FILE.tmp" || true
        mv "$STATE_FILE.tmp" "$STATE_FILE"
    fi
    printf 'export %s=%q\n' "$key" "$val" >> "$STATE_FILE"
    export "$key=$val"
}

log() {
    printf '\033[1;36m[%s]\033[0m %s\n' "$(basename "${BASH_SOURCE[1]:-?}")" "$*"
}

fail() {
    printf '\033[1;31m[FAIL]\033[0m %s\n' "$*" >&2
    exit 1
}
