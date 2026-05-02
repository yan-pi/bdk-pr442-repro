//! Diagnostic: do partial tx_nodes ever exist after a real RPC sync?
//!
//! The TRUC filter falls back to a permissive default when `get_tx`
//! returns None (parent tx not in graph). A unit test
//! (`poc_partial_tx_outpoint_does_not_reach_filter` in `bdk_wallet`)
//! shows `wallet.insert_txout` creates partial nodes that don't reach
//! the filter, but that's an artificial scenario.
//!
//! This binary checks the real path: after syncing the wallet via
//! `bdk_bitcoind_rpc::Emitter` against nigiri (blocks + mempool,
//! including v2 and v3 unconfirmed), are any tx_graph nodes partial?
//!
//! If `get_tx` returns Some for every txid associated with a wallet
//! outpoint, the permissive fallback is unreachable in practice via
//! this path too.

use std::sync::Arc;

use anyhow::Result;
use bdk_bitcoind_rpc::{
    bitcoincore_rpc::{Auth, Client, RpcApi},
    Emitter,
};
use bdk_wallet::{
    bitcoin::{Network, Transaction},
    Wallet,
};

fn main() -> Result<()> {
    let descriptor = std::env::var("DESCRIPTOR")?;
    let change_descriptor = std::env::var("CHANGE_DESCRIPTOR")?;

    println!("=== pr442-repro :: txgraph check (partial tx_nodes after RPC sync) ===\n");

    let rpc_host = std::env::var("RPC_HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let rpc_port = std::env::var("RPC_PORT").unwrap_or_else(|_| "18443".into());
    let rpc_user = std::env::var("RPC_USER").unwrap_or_else(|_| "admin1".into());
    let rpc_pass = std::env::var("RPC_PASS").unwrap_or_else(|_| "123".into());
    let rpc = Arc::new(Client::new(
        &format!("{rpc_host}:{rpc_port}"),
        Auth::UserPass(rpc_user, rpc_pass),
    )?);

    let mut wallet = Wallet::create(descriptor, change_descriptor)
        .network(Network::Regtest)
        .create_wallet_no_persist()?;

    let mut emitter = Emitter::new(
        rpc.clone(),
        wallet.latest_checkpoint(),
        0,
        std::iter::empty::<Arc<Transaction>>(),
    );
    while let Some(ev) = emitter.next_block()? {
        wallet.apply_block_connected_to(&ev.block, ev.block_height(), ev.connected_to())?;
    }
    let mempool = emitter.mempool()?;
    wallet.apply_evicted_txs(mempool.evicted);
    wallet.apply_unconfirmed_txs(mempool.update);

    let balance = wallet.balance();
    println!(
        "Synced. confirmed={}, untrusted_pending={}, trusted_pending={}",
        balance.confirmed, balance.untrusted_pending, balance.trusted_pending
    );

    // Iterate every outpoint the wallet knows about (via SPK index) and check
    // whether `get_tx` returns Some for the parent txid.
    let graph = wallet.tx_graph();
    let mut total = 0usize;
    let mut whole = 0usize;
    let mut partial = 0usize;

    for (_, outpoint) in wallet.spk_index().outpoints().iter() {
        total += 1;
        match graph.get_tx(outpoint.txid) {
            Some(_) => whole += 1,
            None => {
                partial += 1;
                println!("  partial node found for outpoint {outpoint:?}");
            }
        }
    }

    println!("\nTotal outpoints in SPK index: {total}");
    println!("  with Whole tx_node (get_tx Some):   {whole}");
    println!("  with Partial tx_node (get_tx None): {partial}");

    if partial == 0 {
        println!(
            "\nResult: real RPC sync path does not produce partial tx_nodes. \
             The permissive fallback is unreachable in practice."
        );
    } else {
        println!(
            "\nResult: {partial} partial tx_node(s) found. \
             The permissive fallback may be reachable, investigate further."
        );
    }

    Ok(())
}
