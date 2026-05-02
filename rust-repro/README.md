# rust-repro

Three binaries linking the local `bdk_wallet` checkout via path-dep. They exercise the PR #442 logic end-to-end against a regtest set up by the parent scripts.

## Why path-dep

`bdk-cli` from crates.io pins `bdk_wallet = "2.1.0"`, which doesn't have the PR's changes. To exercise the actual PR code we use:

```toml
[dependencies]
bdk_wallet = { path = "../../bdk_wallet" }
```

This makes Cargo pull from the sibling `bdk_wallet/` checkout. Whichever branch is checked out is what gets compiled into these binaries. To test the PR, check out its branch in `../../bdk_wallet`.

## Binaries

### `pr442-repro` (default)

Default scenario from issue #419. Wallet has confirmed funds plus an unconfirmed v3 parent in mempool. Builds a v2 tx that exceeds the confirmed balance.

With the fix active: returns `InsufficientFunds` and `available == confirmed`, proving the v3 unconfirmed UTXO was filtered out.

```bash
set -a; source ../state.env; set +a
cargo run --release
```

### `inverse_repro`

Inverse direction of BIP-431 Rule 2. Wallet has confirmed funds plus an unconfirmed non-v3 parent. Builds a v3 tx that exceeds the confirmed balance.

With a one-sided filter (the original PR revision): builds a PSBT that includes the non-v3 unconfirmed UTXO. Bitcoind rejects on broadcast with `TRUC-violation, TRUC tx cannot have non-TRUC unconfirmed ancestor`. Run with `TRY_BROADCAST=1` to confirm the rejection.

With the symmetric filter (current PR HEAD): returns `InsufficientFunds`, same way as the original direction.

```bash
set -a; source ../state.env; set +a
cargo run --release --bin inverse_repro                       # build only
TRY_BROADCAST=1 cargo run --release --bin inverse_repro       # build and try broadcast
```

### `txgraph_check`

Diagnostic: walks every outpoint in the SPK index after a full RPC sync and reports how many resolve to whole vs partial `tx_node`s. Used to verify that the permissive-fallback case (`is_none_or` admitting unknown parents) is unreachable through the real sync path.

```bash
set -a; source ../state.env; set +a
cargo run --release --bin txgraph_check
```

Expect `0` partial tx_nodes after a normal sync.

## RPC creds

Default to nigiri (`admin1` / `123`). Override via env vars:

```bash
export RPC_USER=...
export RPC_PASS=...
export RPC_HOST=...
export RPC_PORT=...
```
