use alloy_primitives::{Address, B256, U256};
use anyhow::{ensure, Context, Result};
use tiny_keccak::{Hasher, Keccak};

pub fn keccak256(data: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    let mut k = Keccak::v256();
    k.update(data);
    k.finalize(&mut out);
    out
}

pub fn selector(sig: &str) -> [u8; 4] {
    let h = keccak256(sig.as_bytes());
    [h[0], h[1], h[2], h[3]]
}

pub const SEL_MINE: [u8; 4] = [0x10, 0x6c, 0x9d, 0xa1]; // mine(uint256,uint256,uint256)
pub const SEL_STATE: [u8; 4] = [0x31, 0xe6, 0x58, 0xa5]; // state(address)
pub const SEL_PRICE_OF: [u8; 4] = [0xb9, 0x18, 0x6d, 0x7d]; // priceOf(uint256)
pub const SEL_TOTAL_MINTED: [u8; 4] = [0xa2, 0x30, 0x9f, 0xf8]; // totalMinted()
pub const SEL_DIGEST_OF: [u8; 4] = [0x3a, 0x39, 0xa7, 0x03]; // digestOf(bytes32,bytes32,address,uint256)

pub fn pad_address(addr: Address) -> [u8; 32] {
    let mut w = [0u8; 32];
    w[12..32].copy_from_slice(addr.as_slice());
    w
}

pub fn pad_u256(val: U256) -> [u8; 32] {
    val.to_be_bytes::<32>()
}

pub fn pad_b256(val: B256) -> [u8; 32] {
    val.0
}

/// mine(uint256 anchorBlock, uint256 nonce, uint256 maxPrice)
pub fn encode_mine(anchor_block: U256, nonce: U256, max_price: U256) -> Vec<u8> {
    let mut buf = Vec::with_capacity(4 + 32 * 3);
    buf.extend_from_slice(&SEL_MINE);
    buf.extend_from_slice(&pad_u256(anchor_block));
    buf.extend_from_slice(&pad_u256(nonce));
    buf.extend_from_slice(&pad_u256(max_price));
    buf
}

/// state(address who)
pub fn encode_state(who: Address) -> Vec<u8> {
    let mut buf = Vec::with_capacity(4 + 32);
    buf.extend_from_slice(&SEL_STATE);
    buf.extend_from_slice(&pad_address(who));
    buf
}

/// priceOf(uint256 id)
pub fn encode_price_of(id: U256) -> Vec<u8> {
    let mut buf = Vec::with_capacity(4 + 32);
    buf.extend_from_slice(&SEL_PRICE_OF);
    buf.extend_from_slice(&pad_u256(id));
    buf
}

/// totalMinted()
pub fn encode_total_minted() -> Vec<u8> {
    SEL_TOTAL_MINTED.to_vec()
}

/// digestOf(bytes32 anchorHash, bytes32 prev, address miner, uint256 nonce)
pub fn encode_digest_of(anchor_hash: B256, prev: B256, miner: Address, nonce: U256) -> Vec<u8> {
    let mut buf = Vec::with_capacity(4 + 32 * 4);
    buf.extend_from_slice(&SEL_DIGEST_OF);
    buf.extend_from_slice(&pad_b256(anchor_hash));
    buf.extend_from_slice(&pad_b256(prev));
    buf.extend_from_slice(&pad_address(miner));
    buf.extend_from_slice(&pad_u256(nonce));
    buf
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContractState {
    pub minted: U256,
    pub price: U256,
    pub prev: B256,
    pub base_target: U256,
    pub your_target: U256,
    pub field: U256,
    pub yours: U256,
    pub block_number: U256,
    pub minted_this_block: bool,
}

pub fn decode_state(data: &[u8]) -> Result<ContractState> {
    ensure!(data.len() >= 288, "state return data too short: {} bytes", data.len());
    let word = |idx: usize| -> &[u8] { &data[idx * 32..(idx + 1) * 32] };
    let u256_word = |idx: usize| -> U256 { U256::from_be_slice(word(idx)) };
    let b256_word = |idx: usize| -> B256 { B256::from_slice(word(idx)) };

    Ok(ContractState {
        minted: u256_word(0),
        price: u256_word(1),
        prev: b256_word(2),
        base_target: u256_word(3),
        your_target: u256_word(4),
        field: u256_word(5),
        yours: u256_word(6),
        block_number: u256_word(7),
        minted_this_block: !u256_word(8).is_zero(),
    })
}

pub fn to_hex(bytes: &[u8]) -> String {
    format!("0x{}", hex::encode(bytes))
}

pub fn from_hex(s: &str) -> Result<Vec<u8>> {
    let clean = s.trim().trim_start_matches("0x").trim_start_matches("0X");
    hex::decode(clean).context("invalid hex string")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_selectors() {
        assert_eq!(selector("mine(uint256,uint256,uint256)"), SEL_MINE);
        assert_eq!(selector("state(address)"), SEL_STATE);
        assert_eq!(selector("priceOf(uint256)"), SEL_PRICE_OF);
        assert_eq!(selector("totalMinted()"), SEL_TOTAL_MINTED);
        assert_eq!(selector("digestOf(bytes32,bytes32,address,uint256)"), SEL_DIGEST_OF);
    }
}
