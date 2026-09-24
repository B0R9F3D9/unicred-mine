use alloy_primitives::{Address, B256, U256};
use anyhow::{Context, Result};
use serde_json::json;

use crate::codec::{self, ContractState};
use crate::config::{Config, ANCHOR_BACK};
use crate::rpc::Rpc;
use crate::work;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoundInfo {
    pub minted: U256,
    pub price: U256,
    pub prev_work: B256,
    pub base_target: U256,
    pub your_target: U256,
    pub block_number: U256,
    pub anchor_block: U256,
    pub anchor_hash: B256,
    pub challenge: B256,
    pub minted_this_block: bool,
}

#[derive(Clone)]
pub struct Unicred {
    pub cfg: Config,
    pub rpc: Rpc,
}

impl Unicred {
    pub fn new(cfg: Config) -> Result<Self> {
        let rpc = Rpc::new(cfg.rpcs.clone())?;
        Ok(Self { cfg, rpc })
    }

    pub fn state(&self, who: Address) -> Result<ContractState> {
        let data = codec::to_hex(&codec::encode_state(who));
        let to = format!("{:#x}", self.cfg.collection);
        let res = self.rpc.call("eth_call", json!([{"to": to, "data": data}, "latest"]))?;
        let res_hex = res.as_str().context("expected hex string result from eth_call")?;
        let bytes = codec::from_hex(res_hex)?;
        codec::decode_state(&bytes)
    }

    pub fn get_block_hash(&self, block_num: U256) -> Result<B256> {
        let tag = format!("{block_num:#x}");
        let res = self.rpc.call("eth_getBlockByNumber", json!([tag, false]))?;
        let hash_str = res
            .get("hash")
            .and_then(|v| v.as_str())
            .context("missing block hash in response")?;
        let bytes = codec::from_hex(hash_str)?;
        anyhow::ensure!(bytes.len() == 32, "block hash must be 32 bytes");
        Ok(B256::from_slice(&bytes))
    }

    pub fn current_round(&self, miner: Address) -> Result<RoundInfo> {
        let st = self.state(miner)?;
        let anchor_block = st.block_number.saturating_sub(U256::from(ANCHOR_BACK));
        let anchor_hash = self.get_block_hash(anchor_block)?;
        let challenge = work::compute_challenge(anchor_hash, st.prev);

        Ok(RoundInfo {
            minted: st.minted,
            price: st.price,
            prev_work: st.prev,
            base_target: st.base_target,
            your_target: st.your_target,
            block_number: st.block_number,
            anchor_block,
            anchor_hash,
            challenge,
            minted_this_block: st.minted_this_block,
        })
    }

    /// Simulate mine call locally with eth_call to verify validity before broadcasting
    pub fn simulate_mine(
        &self,
        anchor_block: U256,
        nonce: U256,
        max_price: U256,
        from: Address,
    ) -> Result<()> {
        let data = codec::to_hex(&codec::encode_mine(anchor_block, nonce, max_price));
        let to = format!("{:#x}", self.cfg.collection);
        let from_hex = format!("{:#x}", from);
        let val_hex = format!("{:#x}", max_price);

        let tx_obj = json!({
            "from": from_hex,
            "to": to,
            "data": data,
            "value": val_hex,
        });

        let res = self.rpc.call("eth_call", json!([tx_obj, "latest"]))?;
        if let Some(err) = res.get("error") {
            anyhow::bail!("simulation reverted: {}", err);
        }
        Ok(())
    }
}
