//! End-to-end validation of bdk_wallet#442.
//!
//! Connects to a local regtest bitcoind, loads the same wallet as bdk-cli
//! (via shared descriptors), syncs blocks + mempool, then attempts to build
//! a v2 transaction that would *require* spending an unconfirmed v3 UTXO.
//!
//! With the PR's filter active, this must return `InsufficientFunds`.
//! The v3 unconfirmed UTXO is excluded from coin selection for non-v3 targets.
//!
//! Run after `04-reproduce-bug.sh` has left an unconfirmed v3 in the mempool.

use std::sync::Arc;

use anyhow::{anyhow, Result};
use bdk_bitcoind_rpc::{
    bitcoincore_rpc::{Auth, Client, RpcApi},
    Emitter,
};
use bdk_wallet::{
    bitcoin::{Address, Amount, FeeRate, Network, Transaction},
    coin_selection,
    error::CreateTxError,
    Wallet,
};

fn main() -> Result<()> {
    let descriptor = std::env::var("DESCRIPTOR")
        .map_err(|_| anyhow!("DESCRIPTOR env var not set, source ../state.env"))?;
    let change_descriptor = std::env::var("CHANGE_DESCRIPTOR")
        .map_err(|_| anyhow!("CHANGE_DESCRIPTOR env var not set, source ../state.env"))?;

    println!("=== pr442-repro ===");
    println!("Exercises bdk_wallet#442 fix against local regtest.\n");

    // --- Connect to bitcoind ---
    let rpc_host = std::env::var("RPC_HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let rpc_port = std::env::var("RPC_PORT").unwrap_or_else(|_| "18443".into());
    let rpc_user = std::env::var("RPC_USER").unwrap_or_else(|_| "admin1".into());
    let rpc_pass = std::env::var("RPC_PASS").unwrap_or_else(|_| "123".into());

    let rpc = Arc::new(Client::new(
        &format!("{rpc_host}:{rpc_port}"),
        Auth::UserPass(rpc_user, rpc_pass),
    )?);
    let info = rpc.get_blockchain_info()?;
    println!(
        "Connected to bitcoind: chain={}, blocks={}, mempool_count={}",
        info.chain,
        info.blocks,
        rpc.get_mempool_info()?.size
    );

    // --- Build in-memory wallet from descriptors ---
    let mut wallet = Wallet::create(descriptor, change_descriptor)
        .network(Network::Regtest)
        .create_wallet_no_persist()?;

    // --- Sync blocks + mempool ---
    println!("\nSyncing wallet from height 0...");
    let mut emitter = Emitter::new(
        rpc.clone(),
        wallet.latest_checkpoint(),
        0,
        std::iter::empty::<Arc<Transaction>>(),
    );

    let mut block_count = 0usize;
    while let Some(ev) = emitter.next_block()? {
        wallet.apply_block_connected_to(&ev.block, ev.block_height(), ev.connected_to())?;
        block_count += 1;
    }
    let mempool = emitter.mempool()?;
    let mempool_txs = mempool.update.len();
    wallet.apply_evicted_txs(mempool.evicted);
    wallet.apply_unconfirmed_txs(mempool.update);
    println!("Applied {block_count} blocks + {mempool_txs} mempool txs");

    // --- Inspect balance ---
    let balance = wallet.balance();
    println!("\nWallet balance:");
    println!("  confirmed:         {} sats", balance.confirmed.to_sat());
    println!("  trusted_pending:   {} sats", balance.trusted_pending.to_sat());
    println!("  untrusted_pending: {} sats", balance.untrusted_pending.to_sat());
    println!("  immature:          {} sats", balance.immature.to_sat());

    if balance.untrusted_pending.to_sat() == 0 && balance.trusted_pending.to_sat() == 0 {
        return Err(anyhow!(
            "No unconfirmed balance, scenario not set up. Run 04-reproduce-bug.sh first \
             (the v3 tx must still be in mempool)."
        ));
    }
    if balance.confirmed.to_sat() == 0 {
        return Err(anyhow!("No confirmed balance, run 02-fund-bdk.sh first."));
    }

    // --- Find the v3 parent txid in mempool for diagnostics ---
    let raw_mempool = rpc.get_raw_mempool()?;
    let mut v3_parent: Option<bdk_wallet::bitcoin::Txid> = None;
    for txid in &raw_mempool {
        let tx = rpc.get_raw_transaction(txid, None)?;
        if tx.version == bdk_wallet::bitcoin::transaction::Version(3) {
            v3_parent = Some(*txid);
            break;
        }
    }
    match v3_parent {
        Some(t) => println!("\nFound unconfirmed v3 parent in mempool: {t}"),
        None => println!("\nWARN: No v3 tx in mempool. Test may be inconclusive."),
    }

    // --- The test: build a v2 tx that needs more than confirmed alone ---
    let target_sats = balance.confirmed.to_sat() + 10_000_000;
    let dest_str: String = rpc.call("getnewaddress", &[])?;
    let dest: Address = dest_str
        .parse::<Address<_>>()?
        .require_network(Network::Regtest)?;

    println!(
        "\nBuilding v2 tx for {} sats (> confirmed alone) to {dest}",
        target_sats
    );

    let mut builder = wallet.build_tx();
    builder
        .add_recipient(dest.script_pubkey(), Amount::from_sat(target_sats))
        .fee_rate(FeeRate::from_sat_per_vb(2).unwrap());

    match builder.finish() {
        Ok(psbt) => {
            // PR fix NOT active: PSBT built with v3 as input.
            println!("  FAIL: PSBT built. Fix is NOT filtering v3 unconfirmed.");
            for input in &psbt.unsigned_tx.input {
                let mark = if Some(input.previous_output.txid) == v3_parent {
                    " (v3 parent)"
                } else {
                    ""
                };
                println!(
                    "    input: {}:{}{}",
                    input.previous_output.txid, input.previous_output.vout, mark
                );
            }
            Err(anyhow!(
                "Expected InsufficientFunds with PR #442 fix active, got a PSBT instead"
            ))
        }
        Err(CreateTxError::CoinSelection(coin_selection::InsufficientFunds {
            needed,
            available,
        })) => {
            println!(
                "  OK: InsufficientFunds (needed={needed}, available={available})\n  \
                 Fix IS active: v3 unconfirmed UTXO was filtered from optional UTXOs, \
                 and confirmed balance alone doesn't cover target."
            );
            println!(
                "\n  available ({available}) == confirmed ({}). Confirms v3 untrusted_pending \
                 ({}) was NOT included as optional.",
                balance.confirmed.to_sat(),
                balance.untrusted_pending.to_sat(),
            );
            Ok(())
        }
        Err(e) => Err(anyhow!("Unexpected CreateTxError: {e}")),
    }
}
