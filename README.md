# bdk-pr442-repro

Reproduction infrastructure for [bdk_wallet#442](https://github.com/bitcoindevkit/bdk_wallet/pull/442) (TRUC / BIP-431 coin selection fix for [issue #419](https://github.com/bitcoindevkit/bdk_wallet/issues/419)).

Two-sided validation:

- Bash scripts demonstrate the bug end-to-end against pre-fix `bdk-cli` (`bdk_wallet 2.1.0` from crates.io). Bitcoind rejects the broadcast with TRUC-violation.
- Rust binaries with a path-dep on local `bdk_wallet` exercise the PR's fix on the actual branch and assert the expected behavior (`InsufficientFunds` instead of a broken PSBT).

## Prerequisites

- [nigiri](https://github.com/vulpemventures/nigiri) and Docker
- `bdk-cli` in PATH, built with the right features:
  ```bash
  cargo install bdk-cli --features="rpc,sqlite,compiler"
  ```
- `jq`, `bc`, stable Rust toolchain
- A local checkout of [bdk_wallet](https://github.com/bitcoindevkit/bdk_wallet) at `../bdk_wallet` (sibling directory), with the PR branch checked out

## Expected layout

```
parent/
bdk-pr442-repro/         # this repo
  README.md
  lib.sh
  00-setup-bitcoind.sh ...
  rust-repro/
    Cargo.toml             # path = "../../bdk_wallet"
bdk_wallet/                # bdk_wallet repo, on the PR branch
```

If your `bdk-cli` lives elsewhere or you want non-default paths, override via env vars before running any script:

```bash
export BDK_BIN=/path/to/bdk-cli
```

## Scripts

Run in order. Each writes/reads `state.env` (gitignored).

| # | Script | Purpose |
|---|---|---|
| 00 | `00-setup-bitcoind.sh` | Start nigiri (`--ci`, headless), wait for RPC |
| 01 | `01-init-bdk.sh` | Generate key, derive descriptors, configure bdk-cli wallet |
| 02 | `02-fund-bdk.sh` | `nigiri faucet` 1 BTC into bdk wallet, sync, show balance |
| 03 | `03-send-v2-baseline.sh` | Build, sign, broadcast a normal v2 tx (sanity check, optional) |
| 04 | `04-reproduce-bug.sh` | Craft an unconfirmed v3 parent via `nigiri rpc`, sync bdk, attempt v2 spend, expect TRUC-violation |
| 05 | `05-setup-v2-unconfirmed.sh` | Confirm any pending v3, send a non-v3 unconfirmed payment to bdk (used by `inverse_repro` binary) |
| -- | `teardown.sh [--purge]` | Stop nigiri, optionally `--delete` to wipe data |

## rust-repro/

Three Rust binaries that link `bdk_wallet` via local path. See `rust-repro/README.md`.

| Binary | Purpose |
|---|---|
| `pr442-repro` (default) | Validates the fix in the covered direction (non-v3 target spending v3 unconfirmed) |
| `inverse_repro` | Reproduces the original bidirectional gap (v3 target spending non-v3 unconfirmed). Now passes after the author's update |
| `txgraph_check` | Sanity check that the real RPC sync path doesn't produce partial tx_nodes |

## Quick start

```bash
./00-setup-bitcoind.sh
./01-init-bdk.sh
./02-fund-bdk.sh
./04-reproduce-bug.sh

cd rust-repro
set -a; source ../state.env; set +a
cargo run --release                    # validate fix, covered direction
cargo run --release --bin txgraph_check     # sanity check on tx_graph state

# Inverse direction setup (originally exposed the gap, now confirms the symmetric fix)
cd ..
./05-setup-v2-unconfirmed.sh

cd rust-repro
cargo run --release --bin inverse_repro
```

## Safety

- Regtest only. Nigiri runs everything in Docker, isolated.
- `state.env` contains a regtest xprv. Harmless, but kept in `.gitignore` regardless.

## License

MIT. See `LICENSE`.
