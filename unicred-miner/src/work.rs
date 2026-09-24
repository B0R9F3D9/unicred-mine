use alloy_primitives::{Address, B256, U256};
use crate::codec;

pub const MSG_LEN: usize = 192;
pub const RATE: usize = 136;

/// Calculate challenge = keccak256(abi.encode(blockHash, prevWork))
pub fn compute_challenge(block_hash: B256, prev_work: B256) -> B256 {
    let mut buf = [0u8; 64];
    buf[0..32].copy_from_slice(block_hash.as_slice());
    buf[32..64].copy_from_slice(prev_work.as_slice());
    B256::from(codec::keccak256(&buf))
}

/// Pack 192-byte ABI encoded message:
/// abi.encode(DOMAIN, chainId, contract, challenge, miner, nonce)
pub fn pack_message(
    domain: B256,
    chain_id: u64,
    contract: Address,
    challenge: B256,
    miner: Address,
    nonce: U256,
) -> [u8; MSG_LEN] {
    let mut msg = [0u8; MSG_LEN];
    msg[0..32].copy_from_slice(domain.as_slice());
    msg[32..64].copy_from_slice(&codec::pad_u256(U256::from(chain_id)));
    msg[64..96].copy_from_slice(&codec::pad_address(contract));
    msg[96..128].copy_from_slice(challenge.as_slice());
    msg[128..160].copy_from_slice(&codec::pad_address(miner));
    msg[160..192].copy_from_slice(&nonce.to_be_bytes::<32>());
    msg
}

/// Reference full Keccak-256 over the 192-byte preimage
pub fn full_hash(
    domain: B256,
    chain_id: u64,
    contract: Address,
    challenge: B256,
    miner: Address,
    nonce: U256,
) -> [u8; 32] {
    let msg = pack_message(domain, chain_id, contract, challenge, miner, nonce);
    codec::keccak256(&msg)
}

pub fn full_hash_u256(
    domain: B256,
    chain_id: u64,
    contract: Address,
    challenge: B256,
    miner: Address,
    nonce: U256,
) -> U256 {
    U256::from_be_bytes(full_hash(domain, chain_id, contract, challenge, miner, nonce))
}

pub fn leading_zero_bits(hash: &[u8; 32]) -> u32 {
    let mut bits = 0u32;
    for &b in hash {
        if b == 0 {
            bits += 8;
        } else {
            return bits + b.leading_zeros();
        }
    }
    256
}

pub fn meets_target(hash: &[u8; 32], target: U256) -> bool {
    let h = U256::from_be_slice(hash);
    h < target
}

/// Construct 32-byte nonce from 24-byte prefix + hi_word (u32) + counter (u32)
pub fn make_nonce(nonce_high: [u8; 24], hi_word: u32, ctr: u32) -> U256 {
    let mut buf = [0u8; 32];
    buf[0..24].copy_from_slice(&nonce_high);
    buf[24..28].copy_from_slice(&hi_word.to_be_bytes());
    buf[28..32].copy_from_slice(&ctr.to_be_bytes());
    U256::from_be_bytes(buf)
}

// ------------------------------------------------------------------ Midstate calculation

const RC: [u64; 24] = [
    0x0000000000000001, 0x0000000000008082, 0x800000000000808a, 0x8000000080008000,
    0x000000000000808b, 0x0000000080000001, 0x8000000080008081, 0x8000000000008009,
    0x000000000000008a, 0x0000000000000088, 0x0000000080008009, 0x000000008000000a,
    0x000000008000808b, 0x800000000000008b, 0x8000000000008089, 0x8000000000008003,
    0x8000000000008002, 0x8000000000000080, 0x000000000000800a, 0x800000008000000a,
    0x8000000080008081, 0x8000000000008080, 0x0000000080000001, 0x8000000080008008,
];

const ROT: [u32; 25] = [
    0, 1, 62, 28, 27, 36, 44, 6, 55, 20, 3, 10, 43, 25, 39, 41, 45, 15, 21, 8, 18, 2, 61, 56, 14,
];

#[inline(always)]
fn rotl64(x: u64, n: u32) -> u64 {
    (x << n) | (x >> (64 - n))
}

pub fn keccak_f1600(s: &mut [u64; 25]) {
    for r in 0..24 {
        // Theta
        let mut c = [0u64; 5];
        for x in 0..5 {
            c[x] = s[x] ^ s[x + 5] ^ s[x + 10] ^ s[x + 15] ^ s[x + 20];
        }
        for x in 0..5 {
            let d = c[(x + 4) % 5] ^ rotl64(c[(x + 1) % 5], 1);
            for y in (0..25).step_by(5) {
                s[x + y] ^= d;
            }
        }
        // Rho & Pi
        let mut b = [0u64; 25];
        for x in 0..5 {
            for y in 0..5 {
                let i = x + 5 * y;
                let j = y + 5 * ((2 * x + 3 * y) % 5);
                b[j] = if ROT[i] == 0 { s[i] } else { rotl64(s[i], ROT[i]) };
            }
        }
        // Chi
        for y in (0..25).step_by(5) {
            for x in 0..5 {
                let a = x + y;
                s[a] = b[a] ^ ((!b[((x + 1) % 5) + y]) & b[((x + 2) % 5) + y]);
            }
        }
        // Iota
        s[0] ^= RC[r];
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Midstate {
    pub mid: [u64; 25],
    pub tail: [u64; 25],
}

impl Midstate {
    pub fn new(
        domain: B256,
        chain_id: u64,
        contract: Address,
        challenge: B256,
        miner: Address,
        nonce_high: [u8; 24],
    ) -> Self {
        let mut msg = [0u8; 192];
        msg[0..32].copy_from_slice(domain.as_slice());
        msg[32..64].copy_from_slice(&codec::pad_u256(U256::from(chain_id)));
        msg[64..96].copy_from_slice(&codec::pad_address(contract));
        msg[96..128].copy_from_slice(challenge.as_slice());
        msg[128..160].copy_from_slice(&codec::pad_address(miner));
        msg[160..184].copy_from_slice(&nonce_high);
        // Low 8 bytes of nonce (184..192) remain 0

        // Block 1 (bytes 0..136)
        let mut mid = [0u64; 25];
        for i in 0..17 {
            mid[i] = u64::from_le_bytes(msg[i * 8..(i + 1) * 8].try_into().unwrap());
        }
        keccak_f1600(&mut mid);

        // Block 2 (bytes 136..192 + padding)
        let mut tail_bytes = [0u8; 136];
        tail_bytes[0..56].copy_from_slice(&msg[136..192]);
        tail_bytes[56] ^= 0x01; // keccak padding start
        tail_bytes[135] ^= 0x80; // keccak padding end

        let mut tail = [0u64; 25];
        for i in 0..17 {
            tail[i] = u64::from_le_bytes(tail_bytes[i * 8..(i + 1) * 8].try_into().unwrap());
        }

        Self { mid, tail }
    }

    /// Compute digest for given hi_word and ctr using precomputed midstate
    pub fn digest(&self, hi_word: u32, ctr: u32) -> [u8; 32] {
        let mut s = [0u64; 25];
        for i in 0..25 {
            s[i] = self.mid[i] ^ self.tail[i];
        }
        // Nonce low 8 bytes live at block 2 offset 48..55 (lane 6)
        // Big-endian uint32 words: hi_word then ctr
        let nonce_low64 = ((hi_word as u64) << 32) | (ctr as u64);
        s[6] ^= nonce_low64.swap_bytes();

        keccak_f1600(&mut s);

        let mut out = [0u8; 32];
        for i in 0..4 {
            out[i * 8..(i + 1) * 8].copy_from_slice(&s[i].to_le_bytes());
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[test]
    fn test_midstate_matches_full_keccak() {
        let domain = B256::from_str("0xd38d03374ffe0ab0595a37e26339a924c9bf9d87e54292dabb07b3bddb3cc04e").unwrap();
        let chain_id = 130u64;
        let contract = Address::from_str("0xf60de24F228dc7Ca6fF025958d2eE3A956ED88E5").unwrap();
        let challenge = B256::from_str("0x11223344556677889900aabbccddeeff11223344556677889900aabbccddeeff").unwrap();
        let miner = Address::from_str("0x1111111111111111111111111111111111111111").unwrap();
        let nonce_high = [0x5au8; 24];
        let hi_word = 0x12345678u32;
        let ctr = 0x9abcdef0u32;

        let nonce = make_nonce(nonce_high, hi_word, ctr);
        let expected = full_hash(domain, chain_id, contract, challenge, miner, nonce);

        let midstate = Midstate::new(domain, chain_id, contract, challenge, miner, nonce_high);
        let actual = midstate.digest(hi_word, ctr);

        assert_eq!(actual, expected, "Midstate digest must match full Keccak-256!");
    }
}
