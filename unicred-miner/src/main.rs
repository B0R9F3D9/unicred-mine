use std::str::FromStr;
use std::time::Instant;

use alloy_primitives::{Address, B256, U256};
use clap::{Parser, Subcommand};

use unicred_miner::api::Unicred;
use unicred_miner::config::{Config, CHAIN_NAME};
use unicred_miner::coord::run_coordinator;
use unicred_miner::submit;
use unicred_miner::work::{self, Midstate};
use unicred_miner::worker::run_cpu_worker;

#[derive(Parser)]
#[command(name = "unicred-miner", about = "UNICRED distributed GPU cluster miner for Unichain")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Start cluster coordinator on local PC
    Coord {
        /// Miner wallet address that receives minted NFTs
        #[arg(long, env = "UNICRED_MINER")]
        miner: String,

        /// Bind TCP address and port
        #[arg(long, default_value = "127.0.0.1:9333", env = "UNICRED_BIND")]
        bind: String,

        /// Private key for auto-submitting mint transactions
        #[arg(long, env = "UNICRED_KEY")]
        key: Option<String>,

        /// Target job duration in milliseconds per worker
        #[arg(long, default_value = "500")]
        job_ms: f64,
    },

    /// Run local CPU worker
    Worker {
        /// Coordinator address:port
        #[arg(long, default_value = "127.0.0.1:9333")]
        coord: String,

        /// Worker display name
        #[arg(long, default_value = "local-cpu")]
        name: String,
    },

    /// Query current on-chain state and difficulty
    Status {
        /// Miner address to query streak for (optional)
        #[arg(long, env = "UNICRED_MINER")]
        miner: Option<String>,
    },

    /// Benchmark local CPU hashing rate
    Bench {
        #[arg(long, default_value = "3")]
        seconds: u64,
    },

    /// Test cryptographic vectors against live on-chain digestOf
    TestVector,
}

fn main() -> anyhow::Result<()> {
    load_dotenv();

    let cli = Cli::parse();
    let cfg = Config::from_env();

    match cli.command {
        Commands::Coord { miner, bind, key, job_ms } => {
            let miner_addr = Address::from_str(&miner)
                .map_err(|e| anyhow::anyhow!("invalid miner address: {e}"))?;
            let unicred = Unicred::new(cfg)?;

            let signer = if let Some(k) = key {
                if !k.trim().is_empty() {
                    let s = submit::signer_from_key(&k)?;
                    eprintln!("[main] Wallet signer loaded for address: {:#x}", s.address());
                    if s.address() != miner_addr {
                        eprintln!("[main] NOTE: Signer address ({:#x}) differs from miner address ({:#x})", s.address(), miner_addr);
                    }
                    Some(s)
                } else {
                    None
                }
            } else {
                eprintln!("[main] No private key provided. Running in DRY-RUN mode (transactions will NOT be sent).");
                None
            };

            run_coordinator(unicred, miner_addr, &bind, signer, job_ms)?;
        }

        Commands::Worker { coord, name } => {
            run_cpu_worker(&coord, &name)?;
        }

        Commands::Status { miner } => {
            let unicred = Unicred::new(cfg)?;
            let who = miner
                .and_then(|m| Address::from_str(&m).ok())
                .unwrap_or(Address::ZERO);

            let round = unicred.current_round(who)?;
            let diff_bits = 256.0 - (round.your_target.approx_log2() as f64);

            println!("==================================================");
            println!("  UNICRED on {CHAIN_NAME} (Chain ID: 130)");
            println!("==================================================");
            println!("Total Minted  : {} / 4,444", round.minted);
            println!("Current Block : {}", round.block_number);
            println!("Anchor Block  : {} (hash: {:#x})", round.anchor_block, round.anchor_hash);
            println!("Mint Price    : {} wei", round.price);
            println!("Difficulty    : {:.2} bits", diff_bits);
            println!("Target        : 0x{:064x}", round.your_target);
            println!("PrevWork      : {:#x}", round.prev_work);
            println!("Challenge     : {:#x}", round.challenge);
            println!("Minted in Blk : {}", round.minted_this_block);
            println!("==================================================");
        }

        Commands::Bench { seconds } => {
            println!("Benchmarking local CPU Keccak midstate hasher for {seconds}s...");
            let midstate = Midstate::new(
                B256::ZERO,
                130,
                Address::ZERO,
                B256::ZERO,
                Address::ZERO,
                [0u8; 24],
            );

            let t0 = Instant::now();
            let mut hashes = 0u64;
            while t0.elapsed().as_secs() < seconds {
                for i in 0..10_000 {
                    let _ = midstate.digest(1, i);
                }
                hashes += 10_000;
            }
            let elapsed = t0.elapsed().as_secs_f64();
            let mhps = (hashes as f64) / elapsed / 1_000_000.0;
            println!("Done: {hashes} hashes in {elapsed:.2}s ({mhps:.2} MH/s)");
        }

        Commands::TestVector => {
            println!("Running cryptographic test vector verification against Unichain RPC...");
            let unicred = Unicred::new(cfg)?;
            let st = unicred.state(Address::ZERO)?;
            let anchor_block = st.block_number.saturating_sub(U256::from(3));
            let anchor_hash = unicred.get_block_hash(anchor_block)?;
            let challenge = work::compute_challenge(anchor_hash, st.prev);

            let test_miner = Address::from_str("0x1111111111111111111111111111111111111111")?;
            let nonce_high = [0x42u8; 24];
            let hi_word = 0x1337c0de;
            let ctr = 0x00000001;
            let nonce = work::make_nonce(nonce_high, hi_word, ctr);

            println!("Querying contract digestOf on-chain...");
            let data = unicred_miner::codec::to_hex(&unicred_miner::codec::encode_digest_of(
                anchor_hash,
                st.prev,
                test_miner,
                nonce,
            ));
            let to = format!("{:#x}", unicred.cfg.collection);
            let res = unicred.rpc.call("eth_call", serde_json::json!([{"to": to, "data": data}, "latest"]))?;
            let on_chain_digest = res.as_str().unwrap().to_lowercase();

            println!("Calculating local midstate digest...");
            let midstate = Midstate::new(
                unicred.cfg.domain,
                unicred.cfg.chain_id,
                unicred.cfg.collection,
                challenge,
                test_miner,
                nonce_high,
            );
            let local_hash = midstate.digest(hi_word, ctr);
            let local_digest = format!("0x{}", hex::encode(local_hash)).to_lowercase();

            println!("On-chain digest: {on_chain_digest}");
            println!("Local digest   : {local_digest}");

            if on_chain_digest == local_digest {
                println!("✓ MATCH CONFIRMED! Cryptographic implementation is 100% accurate.");
            } else {
                anyhow::bail!("MISMATCH between on-chain and local digest!");
            }
        }
    }

    Ok(())
}

fn load_dotenv() {
    if let Ok(content) = std::fs::read_to_string(".env") {
        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = trimmed.split_once('=') {
                let key = k.trim();
                let val = v.trim().trim_matches('"').trim_matches('\'');
                if std::env::var(key).is_err() {
                    unsafe {
                        std::env::set_var(key, val);
                    }
                }
            }
        }
    }
}
