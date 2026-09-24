use std::str::FromStr;
use alloy_primitives::{address, b256, Address, B256};

pub const CHAIN_ID: u64 = 130;
pub const CHAIN_NAME: &str = "Unichain";

/// EIP-712 / salt domain from deployment.json
pub const DOMAIN: B256 = b256!("d38d03374ffe0ab0595a37e26339a924c9bf9d87e54292dabb07b3bddb3cc04e");

/// UNICRED NFT Contract on Unichain
pub const COLLECTION: Address = address!("f60de24F228dc7Ca6fF025958d2eE3A956ED88E5");

/// $CRED Token Contract on Unichain
pub const TOKEN: Address = address!("0FBc2Fc1366D5BA517E6ca5A304c10359F554E0D");

pub const DEFAULT_RPCS: &[&str] = &[
    "https://mainnet.unichain.org",
    "https://unichain-rpc.publicnode.com",
    "https://unichain.drpc.org",
];

pub const ANCHOR_BACK: u64 = 3;
pub const ANCHOR_REFRESH: u64 = 150;
pub const ANCHOR_MAX_SEND: u64 = 240;
pub const TOTAL_SUPPLY: u64 = 4444;

#[derive(Clone, Debug)]
pub struct Config {
    pub chain_id: u64,
    pub collection: Address,
    pub domain: B256,
    pub rpcs: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            chain_id: CHAIN_ID,
            collection: COLLECTION,
            domain: DOMAIN,
            rpcs: DEFAULT_RPCS.iter().map(|s| s.to_string()).collect(),
        }
    }
}

impl Config {
    pub fn from_env() -> Self {
        let mut cfg = Self::default();
        if let Ok(rpc_env) = std::env::var("UNICRED_RPC") {
            let list: Vec<String> = rpc_env
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            if !list.is_empty() {
                cfg.rpcs = list;
            }
        }
        if let Ok(addr_env) = std::env::var("UNICRED_COLLECTION") {
            if let Ok(addr) = Address::from_str(&addr_env) {
                cfg.collection = addr;
            }
        }
        cfg
    }
}
