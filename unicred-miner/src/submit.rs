use std::str::FromStr;
use std::thread;
use std::time::Duration;

use alloy_consensus::{SignableTransaction, TxEip1559, TxEnvelope};
use alloy_eips::eip2718::Encodable2718;
use alloy_network::TxSignerSync;
use alloy_primitives::{Bytes, TxKind, B256, U256};
use alloy_signer_local::PrivateKeySigner;
use anyhow::{Context, Result};
use serde_json::{json, Value};

use crate::api::Unicred;
use crate::codec;

pub fn signer_from_key(key: &str) -> Result<PrivateKeySigner> {
    PrivateKeySigner::from_str(key.trim()).map_err(|e| anyhow::anyhow!("bad private key: {e}"))
}

pub fn send_mine(
    unicred: &Unicred,
    signer: &PrivateKeySigner,
    anchor_block: U256,
    nonce: U256,
    max_price: U256,
) -> Result<B256> {
    let from = signer.address();
    let data = codec::encode_mine(anchor_block, nonce, max_price);
    let to = unicred.cfg.collection;
    let rpc = &unicred.rpc;
    let chain_id = unicred.cfg.chain_id;

    // Simulate first via eth_call
    if let Err(e) = unicred.simulate_mine(anchor_block, nonce, max_price, from) {
        eprintln!("[submit] staticCall failed: {e}. Solution might be stale or price moved. Aborting send.");
        return Err(e);
    }
    eprintln!("[submit] staticCall passed ✓ Solution is valid on-chain.");

    let from_hex = format!("{from:#x}");
    let batch = rpc.batch(&[
        json!({"jsonrpc": "2.0", "id": 0, "method": "eth_getTransactionCount", "params": [from_hex, "pending"]}),
        json!({"jsonrpc": "2.0", "id": 1, "method": "eth_gasPrice", "params": []}),
    ])?;
    let tx_nonce = hex_u64(batch[0].get("result").context("nonce")?)?;
    let gas_price = hex_u128(batch[1].get("result").context("gasPrice")?)?;
    let max_priority = 1_000_000u128.max(gas_price / 10);
    let max_fee = gas_price.saturating_mul(2).saturating_add(max_priority);
    let gas = 450_000u64;

    let mut tx = TxEip1559 {
        chain_id,
        nonce: tx_nonce,
        gas_limit: gas,
        max_fee_per_gas: max_fee,
        max_priority_fee_per_gas: max_priority,
        to: TxKind::Call(to),
        value: max_price,
        input: Bytes::from(data),
        access_list: Default::default(),
    };

    let sig = signer.sign_transaction_sync(&mut tx)?;
    let env = TxEnvelope::from(tx.into_signed(sig));
    let raw = codec::to_hex(&env.encoded_2718());
    let sent = rpc.call("eth_sendRawTransaction", json!([raw]))?;
    let hash = parse_b256(&sent)?;
    eprintln!("[submit] >>> MINE TRANSACTION BROADCAST: {hash:#x} (nonce={tx_nonce}, val={max_price} wei)");

    for i in 0..30 {
        thread::sleep(Duration::from_millis(500));
        if let Ok(v) = rpc.call("eth_getTransactionReceipt", json!([format!("{hash:#x}")])) {
            if v.is_null() {
                continue;
            }
            let status = v.get("status").and_then(|s| s.as_str()).unwrap_or("?");
            let block = v.get("blockNumber").and_then(|s| s.as_str()).unwrap_or("?");
            eprintln!("[submit] Receipt received! Status={status}, block={block} (poll {i})");
            anyhow::ensure!(status != "0x0", "mine transaction reverted on-chain");

            // Look for Mined event log
            if let Some(logs) = v.get("logs").and_then(|l| l.as_array()) {
                for log in logs {
                    if let Some(topics) = log.get("topics").and_then(|t| t.as_array()) {
                        // Mined(uint256 indexed id, address indexed miner, uint256 price)
                        // topic[0] is keccak256("Mined(uint256,address,uint256)")
                        if !topics.is_empty() {
                            if let Some(id_hex) = topics.get(1).and_then(|t| t.as_str()) {
                                if let Ok(id_u256) = U256::from_str(id_hex) {
                                    eprintln!("[submit] 🦄 SUCCESS! YOU MINED UNICRED #{id_u256}!");
                                }
                            }
                        }
                    }
                }
            }
            return Ok(hash);
        }
    }
    eprintln!("[submit] Transaction {hash:#x} sent and still in flight");
    Ok(hash)
}

fn hex_u64(v: &Value) -> Result<u64> {
    Ok(u64::try_from(hex_u256(v)?).context("u64 overflow")?)
}

fn hex_u128(v: &Value) -> Result<u128> {
    Ok(u128::try_from(hex_u256(v)?).context("u128 overflow")?)
}

fn hex_u256(v: &Value) -> Result<U256> {
    let s = v.as_str().context("expected hex")?;
    let t = s.trim().trim_start_matches("0x");
    U256::from_str_radix(if t.is_empty() { "0" } else { t }, 16).map_err(|e| anyhow::anyhow!("{e}"))
}

fn parse_b256(v: &Value) -> Result<B256> {
    let s = v.as_str().context("expected hash")?;
    let b = codec::from_hex(s)?;
    anyhow::ensure!(b.len() == 32, "tx hash");
    Ok(B256::from_slice(&b))
}
