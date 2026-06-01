//! End-to-end reproducer for BIP-431 Rules 4 and 5 vsize caps.
//!
//! Rule 4: any TRUC (v3) transaction cannot exceed 10,000 vB.
//! Rule 5: a TRUC transaction with an unconfirmed TRUC ancestor cannot exceed 1,000 vB.
//!
//! Environment variables:
//!   DESCRIPTOR, CHANGE_DESCRIPTOR  -- wallet descriptors (required)
//!   RPC_HOST, RPC_PORT, RPC_USER, RPC_PASS  -- bitcoind connection (defaults: nigiri)
//!   SELF_FUND=1  -- send 20 UTXOs to the wallet and mine 6 blocks before the demo
//!   TRY_BROADCAST=1  -- also broadcast the successful child tx at the end
//!
//! Expected output (Rules 4 and 5 enforced):
//!   Step 2: TrucSizeExceeded: estimated N vB > cap 1000 vB  (Rule 5 rejected)
//!   Step 3: PSBT built (v3) + broadcast succeeded           (Rule 5 accepted small tx)

use std::sync::Arc;

use anyhow::{anyhow, bail, Result};
use bdk_bitcoind_rpc::{
    bitcoincore_rpc::{Auth, Client, RpcApi},
    Emitter,
};
use bdk_wallet::{
    bitcoin::{
        consensus::encode::serialize_hex, Address, Amount, FeeRate, Network, Transaction,
    },
    error::CreateTxError,
    signer::SignOptions,
    KeychainKind, Wallet,
};

fn main() -> Result<()> {
    let descriptor = std::env::var("DESCRIPTOR")?;
    let change_descriptor = std::env::var("CHANGE_DESCRIPTOR")?;

    println!("=== pr442-repro :: BIP-431 Rules 4 and 5 vsize caps ===\n");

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
        "Connected: chain={}, blocks={}, mempool={}",
        info.chain,
        info.blocks,
        rpc.get_mempool_info()?.size
    );

    let mut wallet = Wallet::create(descriptor, change_descriptor)
        .network(Network::Regtest)
        .create_wallet_no_persist()?;

    // Optional: fund the wallet directly via bitcoind RPC so the demo is self-contained.
    // Sends 160 P2WPKH UTXOs of 10_000 sat each and mines 6 blocks to confirm them.
    // 160 inputs * ~68 vB = ~10,880 vB > Rule 4 cap (10,000 vB).
    // The same set also exceeds Rule 5 cap (1,000 vB) once a TRUC parent is in the mempool.
    if std::env::var("SELF_FUND").is_ok() {
        println!("\n--- Pre-funding: sending 160 UTXOs of 10_000 sat each ---");
        let recv_addr = wallet.next_unused_address(KeychainKind::External).address;
        for i in 1u8..=160 {
            rpc.send_to_address(&recv_addr, Amount::from_sat(10_000), None, None, None, None, None, None)?;
            print!("  sent {i:3}/160\r");
        }
        println!();
        let miner_addr_str: String = rpc.call("getnewaddress", &[])?;
        let miner_addr = miner_addr_str
            .parse::<Address<_>>()?
            .require_network(Network::Regtest)?;
        rpc.generate_to_address(6, &miner_addr)?;
        println!("  mined 6 blocks to confirm");
    }

    sync_wallet(&mut wallet, rpc.clone())?;

    let balance = wallet.balance();
    println!("\nWallet balance:");
    println!("  confirmed:         {}", balance.confirmed);
    println!("  untrusted_pending: {}", balance.untrusted_pending);

    let utxo_count = wallet.list_unspent().count();
    println!("  confirmed UTXOs:   {utxo_count}");

    if balance.confirmed == Amount::ZERO {
        bail!("wallet has no confirmed balance; run with SELF_FUND=1 or fund manually first");
    }

    // --- Step 0: Rule 4 rejection ---
    // All UTXOs are confirmed: no unconfirmed TRUC ancestor. Rule 5 does not apply.
    // With ~160+ inputs the tx exceeds 10,000 vB, so Rule 4 fires.
    println!("\n--- Step 0: Rule 4 rejection (drain_wallet v3, all confirmed, no TRUC ancestor) ---");
    let drain_dest_str: String = rpc.call("getnewaddress", &[])?;
    let drain_dest = drain_dest_str
        .parse::<Address<_>>()?
        .require_network(Network::Regtest)?;

    let mut builder = wallet.build_tx();
    builder
        .version(3)
        .drain_wallet()
        .drain_to(drain_dest.script_pubkey())
        .fee_rate(FeeRate::from_sat_per_vb(1).unwrap());

    match builder.finish() {
        Err(CreateTxError::TrucSizeExceeded { cap_vb, actual_vb }) => {
            println!("  TrucSizeExceeded: estimated {actual_vb} vB > cap {cap_vb} vB");
            println!("  Rule 4 enforced correctly.");
        }
        Ok(_) => println!("  PSBT built -- Rule 4 NOT enforced (fix missing or not enough UTXOs)."),
        Err(e) => println!("  Unexpected error: {e}"),
    }

    // --- Step 1: broadcast a small v3 parent ---
    // Puts a TRUC tx in the mempool. Any v3 child spending its outputs now has
    // an unconfirmed TRUC ancestor, which switches the cap from 10,000 vB to 1,000 vB.
    println!("\n--- Step 1: broadcast v3 parent ---");
    let parent_recv = wallet.next_unused_address(KeychainKind::External);
    let mut builder = wallet.build_tx();
    builder
        .version(3)
        .add_recipient(parent_recv.script_pubkey(), Amount::from_sat(30_000))
        .fee_rate(FeeRate::from_sat_per_vb(2).unwrap());
    let mut psbt = builder.finish().map_err(|e| anyhow!("build v3 parent: {e}"))?;
    wallet.sign(&mut psbt, SignOptions::default())?;
    let parent_tx = psbt.extract_tx()?;
    let parent_raw = serialize_hex(&parent_tx);
    let parent_txid = rpc.call::<String>("sendrawtransaction", &[parent_raw.into()])?;
    println!("  parent txid: {parent_txid}");

    sync_wallet(&mut wallet, rpc.clone())?;

    let unconf_count = wallet
        .list_unspent()
        .filter(|u| !u.chain_position.is_confirmed())
        .count();
    println!("  unconfirmed UTXOs after parent: {unconf_count}");

    // --- Step 2: Rule 5 rejection ---
    // drain_wallet + v3 selects all UTXOs (~20+ inputs * 68 vB ~ 1,360+ vB).
    // Because one of those inputs is an unconfirmed TRUC UTXO, Rule 5 applies
    // and the wallet must reject the transaction before returning a PSBT.
    println!("\n--- Step 2: Rule 5 rejection (drain_wallet v3 with unconf TRUC ancestor) ---");
    let mut builder = wallet.build_tx();
    builder
        .version(3)
        .drain_wallet()
        .drain_to(drain_dest.script_pubkey())
        .fee_rate(FeeRate::from_sat_per_vb(1).unwrap());

    match builder.finish() {
        Err(CreateTxError::TrucSizeExceeded { cap_vb, actual_vb }) => {
            println!("  TrucSizeExceeded: estimated {actual_vb} vB > cap {cap_vb} vB");
            println!("  Rule 5 enforced correctly.");
        }
        Ok(_) => println!("  PSBT built -- Rule 5 NOT enforced (fix missing)."),
        Err(e) => println!("  Unexpected error: {e}"),
    }

    // --- Step 3: Rule 5 success ---
    // Spend only the unconfirmed TRUC UTXO. One P2WPKH input ~ 68 vB,
    // well under 1,000 vB. The wallet must accept this and bitcoind must accept
    // the broadcast (the tx is a valid TRUC child of a TRUC parent).
    println!("\n--- Step 3: Rule 5 success (single unconf TRUC input) ---");
    let unconf_outpoint = wallet
        .list_unspent()
        .find(|u| !u.chain_position.is_confirmed())
        .ok_or_else(|| anyhow!("no unconfirmed UTXO found after parent broadcast"))?
        .outpoint;

    println!("  spending: {unconf_outpoint}");

    let mut builder = wallet.build_tx();
    builder
        .version(3)
        .add_utxo(unconf_outpoint)?
        .manually_selected_only()
        .drain_to(drain_dest.script_pubkey())
        .fee_rate(FeeRate::from_sat_per_vb(2).unwrap());

    match builder.finish() {
        Ok(mut psbt) => {
            println!("  PSBT built (v{})", psbt.unsigned_tx.version.0);
            if std::env::var("TRY_BROADCAST").is_ok() {
                wallet.sign(&mut psbt, SignOptions::default())?;
                let child_tx = psbt.extract_tx()?;
                let child_raw = serialize_hex(&child_tx);
                match rpc.call::<String>("sendrawtransaction", &[child_raw.into()]) {
                    Ok(txid) => println!("  broadcast succeeded: {txid}"),
                    Err(e) => println!("  broadcast failed: {e}"),
                }
            } else {
                println!("  (set TRY_BROADCAST=1 to also broadcast)");
            }
        }
        Err(e) => println!("  Unexpected error: {e} (Rule 5 fix missing?)"),
    }

    Ok(())
}

fn sync_wallet(wallet: &mut Wallet, rpc: Arc<Client>) -> Result<()> {
    let mut emitter = Emitter::new(
        rpc,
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
    Ok(())
}
