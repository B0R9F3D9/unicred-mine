use std::io::BufReader;
use std::net::TcpStream;
use std::str::FromStr;
use std::time::Instant;

use alloy_primitives::{Address, B256, U256};
use anyhow::{Context, Result};

use crate::codec;
use crate::protocol::{self, MessageReader, Msg};
use crate::work::{self, Midstate};

pub fn run_cpu_worker(coord_addr: &str, worker_name: &str) -> Result<()> {
    eprintln!("[worker] Connecting to coordinator at {coord_addr}...");
    let mut stream = TcpStream::connect(coord_addr)
        .with_context(|| format!("failed to connect to coordinator at {coord_addr}"))?;

    let mut reader = MessageReader::new(BufReader::new(stream.try_clone()?));

    // Read Hello
    let hello = reader.read()?.context("server closed before Hello")?;
    match hello {
        Msg::Hello { protocol } => {
            eprintln!("[worker] Connected to coordinator (protocol v{protocol})");
        }
        other => anyhow::bail!("expected Hello, got {:?}", other),
    }

    // Send Ready
    protocol::send(
        &mut stream,
        &Msg::Ready {
            name: worker_name.to_string(),
            device: "CPU".to_string(),
            backend: "rust-cpu".to_string(),
        },
    )?;
    eprintln!("[worker] Registered as '{worker_name}', waiting for jobs...");

    loop {
        let msg = match reader.read()? {
            Some(m) => m,
            None => {
                eprintln!("[worker] Coordinator closed connection.");
                break;
            }
        };

        match msg {
            Msg::Job {
                id,
                domain,
                chain_id,
                contract,
                challenge,
                miner,
                nonce_high,
                hi_word,
                base,
                count,
                target,
                ..
            } => {
                let domain_b256 = B256::from_str(&domain)?;
                let contract_addr = Address::from_str(&contract)?;
                let challenge_b256 = B256::from_str(&challenge)?;
                let miner_addr = Address::from_str(&miner)?;
                let target_u256 = U256::from_str(&target)?;

                let nonce_high_bytes = codec::from_hex(&nonce_high)?;
                let mut nonce_high_arr = [0u8; 24];
                nonce_high_arr.copy_from_slice(&nonce_high_bytes[..24]);

                let midstate = Midstate::new(
                    domain_b256,
                    chain_id,
                    contract_addr,
                    challenge_b256,
                    miner_addr,
                    nonce_high_arr,
                );

                let t0 = Instant::now();
                let mut found_hit = false;

                for i in 0..count {
                    let ctr = base.wrapping_add(i);
                    let hash = midstate.digest(hi_word, ctr);

                    if work::meets_target(&hash, target_u256) {
                        let nonce = work::make_nonce(nonce_high_arr, hi_word, ctr);
                        eprintln!("[worker] 🦄 HIT FOUND for job #{id}! Nonce={nonce:#x}");

                        protocol::send(
                            &mut stream,
                            &Msg::Hit {
                                id,
                                nonce: format!("{nonce:#x}"),
                                hash: format!("0x{}", hex::encode(hash)),
                                hi_word,
                                ctr,
                            },
                        )?;
                        found_hit = true;
                        break;
                    }
                }

                let elapsed = t0.elapsed().as_secs_f64();
                let mhps = if elapsed > 0.0 {
                    (count as f64) / elapsed / 1_000_000.0
                } else {
                    0.0
                };

                if !found_hit {
                    protocol::send(
                        &mut stream,
                        &Msg::Progress {
                            id,
                            hashes: count as u64,
                            mhps,
                            best_depth: 0,
                        },
                    )?;
                    protocol::send(&mut stream, &Msg::Done { id, hashes: count as u64 })?;
                }
            }
            Msg::Abort { id: _ } => {
                // Current job aborted
            }
            Msg::Ping => {
                protocol::send(&mut stream, &Msg::Pong)?;
            }
            _ => {}
        }
    }

    Ok(())
}
