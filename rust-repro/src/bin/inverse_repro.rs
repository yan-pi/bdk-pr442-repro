//! Inverse direction of BIP-431 Rule 2 (v3 target spending non-v3 unconfirmed parent).
//!
//! Rule 2 has two clauses:
//!   - Any TRUC (v3) tx's unconfirmed ancestors must all be TRUC.
//!   - Any unconfirmed TRUC's descendants must be TRUC.
//!
//! This binary exercises the first clause. With a one-sided filter (only
//! excluding v3 unconfirmed parents from non-v3 targets), a v3 target can
//! freely select non-v3 unconfirmed UTXOs, which bitcoind rejects at
//! broadcast time with "TRUC tx cannot have non-TRUC unconfirmed ancestor".
//!
//! With a symmetric filter (both clauses enforced), the same scenario
//! returns `InsufficientFunds` from `create_tx`, mirroring the original
//! direction's behavior.
//!
//! Run after `05-setup-v2-unconfirmed.sh`. Set `TRY_BROADCAST=1` to also
//! attempt the broadcast and observe the bitcoind rejection.

use std::sync::Arc;

use anyhow::{anyhow, Result};
use bdk_bitcoind_rpc::{
    bitcoincore_rpc::{Auth, Client, RpcApi},
    Emitter,
};
use bdk_wallet::{
    bitcoin::{Address, Amount, FeeRate, Network, Transaction},
    Wallet,
};

fn main() -> Result<()> {
    let descriptor = std::env::var("DESCRIPTOR")?;
    let change_descriptor = std::env::var("CHANGE_DESCRIPTOR")?;

    println!("=== pr442-repro :: inverse direction (BIP-431 Rule 2 first clause) ===\n");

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
    println!("\nWallet balance:");
    println!("  confirmed:         {}", balance.confirmed);
    println!("  untrusted_pending: {}", balance.untrusted_pending);

    // Find the non-v3 unconfirmed txid we expect to be (incorrectly) selectable.
    let v2_txid_hex =
        std::env::var("V2_TXID").map_err(|_| anyhow!("V2_TXID not set, run 05 first"))?;
    let v2_txid: bdk_wallet::bitcoin::Txid = v2_txid_hex.parse()?;
    println!("\nNon-v3 unconfirmed parent: {v2_txid}");

    // Target slightly larger than confirmed so coin selection must reach for the
    // non-v3 unconfirmed UTXO.
    let target_sats = balance.confirmed.to_sat() + 10_000_000;
    let dest_str: String = rpc.call("getnewaddress", &[])?;
    let dest: Address = dest_str
        .parse::<Address<_>>()?
        .require_network(Network::Regtest)?;

    println!(
        "\nBuilding v3 tx for {target_sats} sats to {dest}",
    );
    println!(
        "(confirmed alone is {} sats, so coin selection needs the unconfirmed v2 UTXO)",
        balance.confirmed.to_sat()
    );

    let mut builder = wallet.build_tx();
    builder
        .version(3)
        .add_recipient(dest.script_pubkey(), Amount::from_sat(target_sats))
        .fee_rate(FeeRate::from_sat_per_vb(2).unwrap());

    match builder.finish() {
        Ok(psbt) => {
            println!("  PSBT built successfully (version={})", psbt.unsigned_tx.version.0);
            let mut selected_non_v3 = false;
            for input in &psbt.unsigned_tx.input {
                let tag = if input.previous_output.txid == v2_txid {
                    selected_non_v3 = true;
                    "  (non-v3 unconfirmed)"
                } else {
                    ""
                };
                println!(
                    "    input: {}:{}{}",
                    input.previous_output.txid, input.previous_output.vout, tag
                );
            }
            if selected_non_v3 {
                println!(
                    "\nGap detected: a v3 transaction was built including a non-v3 unconfirmed \
                     UTXO as input.\n   bitcoind would reject this with TRUC-violation \
                     (non-TRUC ancestor).\n   BIP-431 Rule 2 first clause is not enforced by \
                     the filter."
                );
                if std::env::var("TRY_BROADCAST").is_ok() {
                    println!("\nAttempting broadcast (expected: TRUC-violation)...");
                    let mut psbt = psbt;
                    wallet.sign(&mut psbt, Default::default())?;
                    let tx = psbt.extract_tx()?;
                    let raw = bdk_wallet::bitcoin::consensus::encode::serialize_hex(&tx);
                    match rpc.call::<String>("sendrawtransaction", &[raw.into()]) {
                        Ok(txid) => println!("  (unexpected) broadcast succeeded: {txid}"),
                        Err(e) => println!("  bitcoind rejected: {e}"),
                    }
                }
                Ok(())
            } else {
                Err(anyhow!(
                    "PSBT built without the non-v3 UTXO. Coin selection may have found a \
                     different path. Test inconclusive."
                ))
            }
        }
        Err(e) => Err(anyhow!(
            "build_tx failed: {e}. With a symmetric filter active (current PR HEAD), \
             this is the expected outcome: confirmed alone doesn't cover target and the \
             non-v3 unconfirmed UTXO was filtered out."
        )),
    }
}
